//! What a limb says, and how: its records, stored in its own log and then
//! shipped; the brain's rows for it, as they stand; and its tool sets.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use harness_core::call::{Call, CallEvent, Outcome, Output, Owner, SUMMARY};
use harness_core::fact::{Batch, Fact, Refusal};
use harness_core::id::Digest;
use harness_core::id::{CallId, LimbId, ReplicaId, Timestamp, ValueId};
use harness_core::limb;
use harness_core::limb::{
    CarriedSet, Defined, Description, Instruction, LimbDown, LimbKey, LimbRow, Offer,
};
use harness_core::live::Live;
use harness_core::outside::{Tail, Thing};
use harness_core::resource::{Change, Observation, ResourceKey, Version};
use harness_core::schema::{Harness, Record};
use harness_core::value::Bytes;
use harness_store::Store;
use harness_substrate::{Log, Mirror, Missed, Restored, Up, View, What};
use serde_json::json;

use crate::calls::{Moving, Run, Tool};
use crate::set::{Kind, Opening, Ran, Running};
use crate::{Calls, Out, ToolSet, guard};

/// The brain's rows for a limb, as they stand.
pub type Rows = View<LimbKey, LimbRow, Refusal>;

/// A limb's records: what its tool sets say, each stored, then shipped.
pub struct Voice {
    limb: LimbId,
    /// The limb's state.
    state: PathBuf,
    log: Mutex<Log<Harness, Store>>,
    out: Out,
    /// What it last described: what a set that changes describes itself
    /// into, and the tools calls are dispatched to.
    described: Mutex<Option<Description>>,
    /// What its sets said before it first described itself, said right
    /// after that: `None` once it has. So whatever a set says, however
    /// early it starts, comes after the description that offers it, on
    /// every connection.
    early: Mutex<Option<Vec<Batch>>>,
}

impl Voice {
    pub fn limb(&self) -> LimbId {
        self.limb
    }

    /// [`crate::State::name`].
    pub fn name(&self, id: impl Display) -> String {
        crate::name(&self.state, id)
    }

    /// The replica its records are of, the same across instances on one
    /// state.
    pub fn here(&self) -> ReplicaId {
        lock(&self.log).here()
    }

    /// Say a batch at the limb's replica: stored, then shipped, or, before
    /// the limb has first described itself, held until it has.
    pub fn say(&self, batch: Batch) {
        if let Some(early) = lock(&self.early).as_mut() {
            early.push(batch);
            return;
        }
        self.store(batch);
    }

    /// The log is held until the record is on its way, so records leave in
    /// the order of their times: the brain takes one that follows a gap,
    /// and would skip one that came after a later one.
    fn store(&self, batch: Batch) {
        let mut log = lock(&self.log);
        match log.say(now(), |_| batch) {
            Ok(record) => (self.out)(Up::Record(record)),
            // Going on, it could settle no call, and each would run for
            // ever. The next instance ends what they left running, finds
            // them started and cut off, and says so.
            Err(e) => {
                errln!("harness-limb: cannot write its records, so it ends: {e}");
                std::process::exit(1);
            }
        }
    }

    /// Describe the limb: what a new link hears first.
    pub fn describe(&self, description: Description) {
        // Held while it says, so a set describing itself again says its
        // change after this, not before.
        let mut described = lock(&self.described);
        self.store(Batch {
            values: Vec::new(),
            facts: vec![Fact::Described {
                limb: self.limb,
                description: description.clone(),
            }],
        });
        *described = Some(description);
        let mut early = lock(&self.early);
        for batch in early.take().unwrap_or_default() {
            self.store(batch);
        }
    }

    /// Say `then`, after describing the limb again if `set` now describes
    /// itself otherwise than the limb last said: a set whose instructions
    /// change says so, and a root built on hearing of the change renders
    /// them. It compares with what was said, so a description of the whole
    /// limb made before an edit and said after this is corrected the next
    /// time the set says how it is.
    pub fn redescribe(&self, set: limb::ToolSet, then: Vec<Fact>) {
        let mut described = lock(&self.described);
        let mut facts = Vec::new();
        if let Some(description) = described.as_mut()
            && let Some(old) = description.sets.iter_mut().find(|s| s.name == set.name)
            && *old != set
        {
            *old = set;
            facts.push(Fact::Described {
                limb: self.limb,
                description: description.clone(),
            });
        }
        facts.extend(then);
        if !facts.is_empty() {
            self.say(Batch {
                values: Vec::new(),
                facts,
            });
        }
    }

    /// Whether the tool `tool` of the set `set`, or of one that is part of
    /// it, as last described, is held; `None` when they have no such tool.
    fn held(&self, set: &str, tool: &str) -> Option<bool> {
        let described = lock(&self.described);
        let sets = (described.as_ref()?.sets.iter())
            .filter(|s| s.name == set || limb::part_of(&s.name) == Some(set));
        let tool = sets.flat_map(|s| &s.tools).find(|t| t.name == tool)?;
        Some(tool.held)
    }

    /// Ship what a running call has output so far.
    pub fn live(&self, live: Live) {
        let after = lock(&self.log).records().last().map(|r| r.at);
        if let Some(after) = after {
            (self.out)(Up::Live(harness_substrate::Live { after, live }));
        }
    }

    /// Whether the limb has said how the call ended and the brain has not
    /// yet included it.
    pub fn settled(&self, call: CallId) -> bool {
        lock(&self.log).records().any(|r| match &r.what {
            What::Said(batch) => batch
                .facts
                .iter()
                .any(|f| matches!(f, Fact::Call(id, CallEvent::Settled(_)) if *id == call)),
            What::Included(_) | What::Unread(_) => false,
        })
    }

    /// What the limb has said that the brain standing at `rows` has not
    /// included, in order: on its way, or held for the next link. What the
    /// brain refused it included, so it is not here.
    pub fn unincluded(&self, rows: &Rows) -> Vec<Batch> {
        let upto = rows.standing.upto;
        (lock(&self.log).records())
            .filter(|r| r.at.n > upto)
            .filter_map(|r| match &r.what {
                What::Said(batch) => Some(batch.clone()),
                What::Included(_) | What::Unread(_) => None,
            })
            .collect()
    }

    /// Where the brain's record holds each log this limb reads, as it will
    /// once what the limb has said is in: the brain's `Tail` rows (each
    /// log's watermark), each overtaken by a newer watermark the limb has
    /// said and the brain has not included. Those will land or be refused,
    /// and a refusal counts as included, so this never runs ahead of the
    /// record. An importer takes its rows through this, so no log is read
    /// again from behind what is on its way. It shares the rows, so it
    /// costs what is on its way.
    pub fn outside(&self, rows: &Rows) -> Outside {
        let mut said = BTreeMap::new();
        for batch in self.unincluded(rows) {
            for fact in batch.facts {
                if let Fact::Tail(tail) = fact {
                    said.insert(tail.thing.clone(), tail);
                }
            }
        }
        Outside {
            rows: rows.clone(),
            said,
        }
    }

    /// Say how the report's call ended: failed, if what it gave is more
    /// than a record can hold, since the brain would refuse that record and
    /// the call would never settle.
    pub fn settle(&self, mut report: Report, mut outcome: Outcome) {
        let most = report.values.iter().map(|v| v.0.len()).max();
        if let Some(most) = most.filter(|&n| n > Bytes::LIMIT) {
            report.values.clear();
            outcome = report.failed(&format!(
                "It ran, but its result is {} MiB, and a call can give at most {} MiB: ask for less of it.",
                most.div_ceil(1 << 20),
                Bytes::LIMIT >> 20,
            ));
        }
        match report.call {
            Some(call) => {
                self.say(report.batch(vec![Fact::Call(call, CallEvent::Settled(outcome))]))
            }
            None => errln!("a settlement of no call: {outcome:?}"),
        }
    }

    /// The call rows among `rows`.
    pub fn calls<'a>(&self, rows: &'a Rows) -> Vec<CallRow<'a>> {
        let here = self.here();
        let row = |key: &LimbKey, row: &'a LimbRow| match (key, row) {
            (
                LimbKey::Call(id),
                LimbRow::Call {
                    call,
                    stopping,
                    first_sent_to,
                    owner,
                    dir,
                    set,
                    backgrounded,
                },
            ) => Some(CallRow {
                id: *id,
                call,
                input: match rows.rows.get(&LimbKey::Value(call.input)) {
                    Some(LimbRow::Value(bytes)) => Some(bytes),
                    _ => None,
                },
                stopping: *stopping,
                owner: *owner,
                dir: dir.as_deref(),
                set: set.as_deref(),
                backgrounded: *backgrounded,
                earlier: *first_sent_to != here,
            }),
            _ => None,
        };
        rows.rows.iter().filter_map(|(k, r)| row(k, r)).collect()
    }
}

/// Where the record holds, or will, each log a limb reads
/// ([`Voice::outside`]).
#[derive(Clone, Debug)]
pub struct Outside {
    rows: Rows,
    /// Each watermark on its way, neither included nor refused yet.
    said: BTreeMap<Thing, Tail>,
}

impl Outside {
    /// `log`'s watermark.
    pub fn tail(&self, log: &Thing) -> Option<&Tail> {
        self.said
            .get(log)
            .or_else(|| match self.rows.rows.get(&LimbKey::Tail(log.clone()))? {
                LimbRow::Tail(tail) => Some(tail),
                _ => None,
            })
    }

    /// Whether a watermark of `log` is on its way.
    pub fn pending(&self, log: &Thing) -> bool {
        self.said.contains_key(log)
    }
}

/// One call row, as a kind runs it.
pub struct CallRow<'a> {
    pub id: CallId,
    pub call: &'a Call,
    /// Its input's bytes, if the brain shipped them.
    pub input: Option<&'a Bytes>,
    /// Stop it, gone by then.
    pub stopping: Option<Timestamp>,
    pub owner: Option<Owner>,
    /// The caller's working directory, as the brain named it.
    pub dir: Option<&'a Path>,
    /// The set that runs it, if the brain said.
    pub set: Option<&'a str>,
    /// The brain's record at which its round stopped waiting on it, if any.
    pub backgrounded: Option<u64>,
    /// It was first sent to an instance of this limb whose state is lost,
    /// which may have run it.
    pub earlier: bool,
}

/// What one call, or one report of changes, says: the bytes its output
/// names and the resources that changed.
pub struct Report {
    call: Option<CallId>,
    values: Vec<Bytes>,
    changes: Vec<Change>,
}

impl Report {
    pub fn new(call: Option<CallId>) -> Report {
        Report {
            call,
            values: Vec::new(),
            changes: Vec::new(),
        }
    }

    pub fn call(&self) -> Option<CallId> {
        self.call
    }

    pub fn value(&mut self, bytes: Vec<u8>) -> ValueId {
        let bytes = Bytes::from(bytes);
        let id = bytes.id();
        self.values.push(bytes);
        id
    }

    /// A tool result's content: one text block.
    pub fn text(&mut self, text: &str) -> ValueId {
        self.value(
            json!([{ "type": "text", "text": text }])
                .to_string()
                .into_bytes(),
        )
    }

    pub fn output(&mut self, said: &str, observes: Vec<Observation>) -> Output {
        Output {
            model: self.text(said),
            full: None,
            value: None,
            observes,
        }
    }

    pub fn completed(&mut self, said: &str, observes: Vec<Observation>) -> Outcome {
        Outcome::Completed(self.output(said, observes))
    }

    pub fn failed(&mut self, message: &str) -> Outcome {
        Outcome::Failed(self.output(message, Vec::new()))
    }

    /// `resource` is now at `version`, which the call `by` made.
    pub fn changed(&mut self, resource: ResourceKey, version: Version, by: Option<CallId>) {
        self.changes.retain(|c| c.resource != resource);
        self.changes.push(Change {
            resource,
            version,
            by,
            content: None,
            wakes: false,
        });
    }

    pub fn changes(&self) -> &[Change] {
        &self.changes
    }

    /// The facts, led by the settlement when there is one.
    pub fn batch(self, settled: Vec<Fact>) -> Batch {
        Batch {
            values: self.values,
            facts: settled
                .into_iter()
                .chain(self.changes.into_iter().map(Fact::Change))
                .collect(),
        }
    }
}

/// Why what the brain shipped was not taken in.
#[derive(Debug)]
pub enum Unapplied {
    /// The brain holds more of this limb's records than its state does.
    Restored(Restored),
    /// A step followed other rows than those held.
    Missed(Missed),
}

/// Delete the values of the records the brain has included, for as long as
/// `voice` is held. A record said meanwhile waits for one step at most, and
/// goes before the next.
fn collect(voice: Weak<Voice>) {
    thread::spawn(move || {
        while let Some(voice) = voice.upgrade() {
            let more = lock(&voice.log).storage().collect();
            drop(voice);
            thread::sleep(match more {
                Ok(true) => Duration::from_millis(100),
                Ok(false) => Duration::from_secs(60),
                Err(e) => {
                    errln!("cannot delete values it no longer needs, and tries later: {e}");
                    Duration::from_secs(60)
                }
            });
        }
    });
}

/// One running instance of a limb: its records, the brain's rows for it,
/// its tool sets, and its calls.
pub struct Instance {
    voice: Arc<Voice>,
    calls: Calls,
    state: PathBuf,
    /// The kinds of tool set it can open.
    known: &'static [Kind],
    /// Each set its definition offers, by name.
    sets: Mutex<BTreeMap<String, Opened>>,
    rows: Mutex<Mirror<LimbKey, LimbRow, Refusal>>,
}

/// A tool set opened from its offer, or why it could not be.
struct Opened {
    config: String,
    set: Result<Arc<dyn ToolSet>, String>,
}

impl Instance {
    /// An instance of `limb` on its records `log`, kept in `state`, which
    /// ships what it says through `out` and opens the sets `known`.
    pub fn open(
        limb: LimbId,
        log: Log<Harness, Store>,
        state: &Path,
        out: Out,
        known: &'static [Kind],
    ) -> std::io::Result<Instance> {
        let voice = Arc::new(Voice {
            limb,
            state: state.to_path_buf(),
            log: Mutex::new(log),
            out,
            described: Mutex::default(),
            early: Mutex::new(Some(Vec::new())),
        });
        collect(Arc::downgrade(&voice));
        Ok(Instance {
            calls: Calls::open(voice.clone(), &state.join("calls/started"))?,
            voice,
            state: state.to_path_buf(),
            known,
            sets: Mutex::default(),
            rows: Mutex::default(),
        })
    }

    pub fn replica(&self) -> ReplicaId {
        self.voice.here()
    }

    /// Take in what the brain shipped, and act on the rows, returning the
    /// records to ship that the brain's standing does not cover. A whole
    /// view begins a link: the records it lacks are shipped first, and the
    /// limb describes its sets. Its standing past the log means the state
    /// was lost; a step that follows other rows than those held, that one
    /// was missed.
    pub fn apply(&self, down: LimbDown) -> Result<Vec<Record>, Unapplied> {
        let connected = matches!(down, LimbDown::View(_));
        let mut rows = lock(&self.rows);
        rows.apply(down).map_err(Unapplied::Missed)?;
        let Some(view) = rows.view() else {
            return Ok(Vec::new());
        };
        let mut ship = Vec::new();
        {
            let mut log = lock(&self.voice.log);
            if connected {
                ship = log.unsent(&view.standing).map_err(Unapplied::Restored)?;
            }
            for (n, why) in &view.standing.refused {
                errln!("the brain refused this limb's record {n}: {why}");
            }
            if let Err(e) = log.cover(&view.standing) {
                errln!("cannot collect the log: {e}");
            }
        }
        let changed = match view.rows.get(&LimbKey::Definition) {
            Some(LimbRow::Definition(definition)) => self.define(definition, connected),
            _ => false,
        };
        // Described on every connection before any set acts on the rows,
        // and before anything a set said since it opened ([`Voice::say`]):
        // the description offers the sources a reader set states about.
        if connected || changed {
            self.describe();
        }
        let sets = self.opened();
        for (name, set) in &sets {
            if let Err(why) = guard(|| set.apply(view, connected)) {
                errln!("the tool set `{name}`, taking the brain's rows: {why}");
            }
        }
        for row in self.voice.calls(view) {
            self.dispatch(row, &sets);
        }
        self.calls.forget(view);
        Ok(ship)
    }

    /// Open each set its definition offers that is not open, give each
    /// open one its offer's settings, and close those no longer offered.
    /// One that is part of another opens with it.
    /// Whether any of that changed what it offers.
    fn define(&self, definition: &Defined, connected: bool) -> bool {
        let offers: &[Offer] = match definition {
            Defined::Limb(limb) => &limb.offers,
            Defined::Legacy(_) => {
                if connected {
                    errln!(
                        "the brain defines this limb as one from before limbs were per machine, \
                         which this build cannot run: it offers nothing"
                    );
                }
                &[]
            }
        };
        let mut sets = lock(&self.sets);
        let before = sets.len();
        sets.retain(|name, _| offers.iter().any(|o| o.set == *name));
        let mut changed = sets.len() != before;
        for offer in offers.iter().filter(|o| limb::part_of(&o.set).is_none()) {
            match sets.get_mut(&offer.set) {
                Some(opened) if opened.config == offer.config => {}
                Some(opened) => {
                    changed = true;
                    opened.config = offer.config.clone();
                    match &opened.set {
                        Ok(set) => {
                            if let Err(why) = guard(|| set.define(&offer.config)).and_then(|r| r) {
                                errln!("the tool set `{}`, taking new settings: {why}", offer.set);
                            }
                        }
                        Err(_) => *opened = self.open_set(offer, None, Vec::new()),
                    }
                }
                None => {
                    changed = true;
                    sets.insert(offer.set.clone(), self.open_set(offer, None, Vec::new()));
                }
            }
        }
        changed
    }

    /// Open the set `offer` offers, on what it `carried` from the image the
    /// limb moved from, with the calls `moved` that moved with it.
    fn open_set(&self, offer: &Offer, carried: Option<String>, moved: Vec<CallId>) -> Opened {
        let state = self.state.join(&offer.set);
        // An instance (`browser:max`) opens as its kind, with its own
        // settings and state.
        let kind = limb::kind(&offer.set);
        let set = match self.known.iter().find(|k| k.name == kind) {
            None => Err(format!(
                "this build of the limb has no tool set `{}`",
                offer.set
            )),
            Some(known) => std::fs::create_dir_all(&state)
                .map_err(|e| format!("{}: {e}", state.display()))
                .and_then(|()| {
                    let opening = Opening {
                        voice: self.voice.clone(),
                        state,
                        carried,
                        moved,
                    };
                    guard(|| (known.open)(offer, &opening)).and_then(|r| r)
                }),
        };
        if let Err(why) = &set {
            errln!("the tool set `{}` cannot open: {why}", offer.set);
        }
        Opened {
            config: offer.config.clone(),
            set,
        }
    }

    /// The sets that opened.
    fn opened(&self) -> Vec<(String, Arc<dyn ToolSet>)> {
        lock(&self.sets)
            .iter()
            .filter_map(|(name, o)| Some((name.clone(), o.set.clone().ok()?)))
            .collect()
    }

    /// Say what the limb offers: each set as it describes itself, and a set
    /// that could not open or describe itself with why, and no tools.
    fn describe(&self) {
        let sets = lock(&self.sets);
        let mut described = Vec::new();
        for (name, opened) in sets.iter() {
            let set = opened
                .set
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|set| guard(|| (set.describe(), set.parts())));
            match set {
                Ok((set, parts)) => {
                    described.push(set);
                    described.extend(parts);
                }
                Err(why) => {
                    described.push(self.unavailable(name, &why));
                    if limb::part_of(limb::SHELL) == Some(name) {
                        described.push(self.unavailable(limb::SHELL, &why));
                    }
                }
            }
        }
        drop(sets);
        self.voice.describe(Description { sets: described });
    }

    /// A set that cannot be used here, described by why.
    fn unavailable(&self, name: &str, why: &str) -> limb::ToolSet {
        let text = format!("The tool set `{name}` is not available here: {why}");
        limb::ToolSet {
            sight: Default::default(),
            name: name.into(),
            instructions: vec![Instruction {
                with: None,
                fault: true,
                observes: Observation {
                    resource: ResourceKey::Limb {
                        limb: self.voice.limb(),
                        kind: "instructions".into(),
                        name: name.into(),
                    },
                    version: Version::Is(Digest::of(text.as_bytes())),
                },
                text,
            }],
            tools: Vec::new(),
        }
    }

    /// Run a call row with the set that has its tool.
    fn dispatch(&self, row: CallRow<'_>, sets: &[(String, Arc<dyn ToolSet>)]) {
        let tool = row.call.tool.clone();
        // The set the brain named, or the one set that has the tool: of
        // several (instances of a kind), none is guessed.
        let named = row.set.map(|s| limb::part_of(s).unwrap_or(s));
        let found: Vec<_> = (sets.iter())
            .filter(|(name, _)| named.is_none_or(|s| s == name))
            .filter_map(|(name, set)| Some((name, set, self.voice.held(name, &tool)?)))
            .collect();
        let (name, set, held) = match found.as_slice() {
            [(name, set, held)] => (*name, *set, *held),
            [] => {
                let named = (row.set)
                    .map(|s| format!(" in the set `{s}`"))
                    .unwrap_or_default();
                let why = format!("this limb offers no tool `{tool}`{named}");
                return self.calls.call(row, unrun(), failed(why));
            }
            several => {
                let names: Vec<_> = several.iter().map(|(n, _, _)| format!("`{n}`")).collect();
                let why = format!(
                    "the brain did not say which set runs `{tool}`, and {} all have it",
                    names.join(", ")
                );
                return self.calls.call(row, unrun(), failed(why));
            }
        };
        let set = set.clone();
        let tool = Tool {
            set: name.clone(),
            rerun: guard(|| set.rerun(&tool)).unwrap_or(false),
            held,
            moves: guard(|| set.moves(&tool)).unwrap_or(false),
            line: (row.input).and_then(|i| guard(|| set.line(&tool, &i.0)).ok()?),
        };
        let (id, call, owner) = (row.id, row.call.clone(), row.owner);
        let dir = row.dir.map(Path::to_path_buf);
        let shutting_down = self.calls.shutting_down_flag();
        let run: Run = Box::new(move |input, cancel, limit, moving, report| {
            let arguments = arguments(&input.0);
            let running = Running {
                id,
                call: &call,
                input: &arguments,
                owner,
                dir: dir.as_deref(),
                cancel,
                moving,
                limit,
                shutting_down: &shutting_down,
            };
            set.run(&running, report)
        });
        self.calls.call(row, tool, run);
    }

    /// Why the limb must stay on its build for now, if a set says it must.
    pub fn stays(&self) -> Option<String> {
        self.opened().iter().find_map(|(name, set)| {
            guard(|| set.stays())
                .unwrap_or_else(|why| Some(format!("it cannot say whether it can move: {why}")))
                .map(|why| format!("the set `{name}`: {why}"))
        })
    }

    /// Stop to move onto another build, if nothing it runs must stay: move
    /// out every call ([`Calls::move_out`]), then have each set carry what
    /// it holds in memory. Otherwise why it stays, and nothing changes. A
    /// set that cannot carry is as it was, and the rest are opened again on
    /// what they carried, with every call run on ([`Instance::carried`]).
    pub fn move_out(&self) -> Result<Carrying, String> {
        if let Some(why) = self.stays() {
            return Err(why);
        }
        let calls = self.calls.move_out()?;
        let mut carrying = Carrying {
            sets: Vec::new(),
            calls,
        };
        let opened: Vec<_> = lock(&self.sets)
            .iter()
            .map(|(name, o)| {
                let offer = Offer {
                    set: name.clone(),
                    config: o.config.clone(),
                };
                (offer, o.set.clone())
            })
            .collect();
        for (offer, set) in opened {
            // A set that could not open carries nothing: it opens again.
            let carried = match set {
                Ok(set) => guard(|| set.carry()).and_then(|r| r),
                Err(_) => Ok(String::new()),
            };
            match carried {
                Ok(state) => carrying.sets.push(CarriedSet { offer, state }),
                Err(why) => {
                    let why = format!("the set `{}` cannot carry what it holds: {why}", offer.set);
                    self.carried(carrying);
                    return Err(why);
                }
            }
        }
        Ok(carrying)
    }

    /// Open each set on what it carried from the image the limb moved
    /// from, or from this one when the move failed, and run on each call
    /// that moved. A call whose set cannot take it settles as failed,
    /// saying why. Then run the calls of the brain's rows, if it has them,
    /// that a move held back.
    pub fn carried(&self, carrying: Carrying) {
        let Carrying { sets, calls } = carrying;
        {
            let mut opened = lock(&self.sets);
            // An older build carries a part it could not open.
            let whole = |s: &CarriedSet| limb::part_of(&s.offer.set).is_none();
            for CarriedSet { offer, state } in sets.into_iter().filter(whole) {
                let moved = (calls.iter())
                    .filter(|m| m.moved.set == offer.set)
                    .map(|m| m.moved.id)
                    .collect();
                let set = self.open_set(&offer, Some(state), moved);
                opened.insert(offer.set.clone(), set);
            }
        }
        let sets = self.opened();
        let mut resumed = Vec::new();
        for mut moving in calls {
            let Some((_, set)) = sets.iter().find(|(n, _)| *n == moving.moved.set) else {
                let mut report = Report::new(Some(moving.moved.id));
                let outcome = report.failed(&format!(
                    "The limb moved onto another build, whose set `{}` could not open to run \
                     this call on.",
                    moving.moved.set
                ));
                self.voice.settle(report, outcome);
                continue;
            };
            let set = set.clone();
            let tool = moving.moved.call.tool.clone();
            let held = guard(|| set.describe())
                .ok()
                .and_then(|d| d.tools.into_iter().find(|t| t.name == tool))
                .is_some_and(|t| t.held);
            let (id, call, owner) = (
                moving.moved.id,
                moving.moved.call.clone(),
                moving.moved.owner,
            );
            let dir = moving.moved.dir.clone();
            let state = moving.moved.state.clone();
            let fds = std::mem::take(&mut moving.fds);
            let shutting_down = self.calls.shutting_down_flag();
            let run: Run = Box::new(move |input, cancel, limit, moving, report| {
                let arguments = arguments(&input.0);
                let running = Running {
                    id,
                    call: &call,
                    input: &arguments,
                    owner,
                    dir: dir.as_deref(),
                    cancel,
                    moving,
                    limit,
                    shutting_down: &shutting_down,
                };
                set.resume(&running, &state, fds, report)
            });
            resumed.push((moving, held, run));
        }
        self.calls.resume(resumed);
        let rows = lock(&self.rows);
        if let Some(view) = rows.view() {
            let sets = self.opened();
            for row in self.voice.calls(view) {
                self.dispatch(row, &sets);
            }
        }
    }

    /// Settle a call that moved and cannot run on, saying why.
    pub fn fail(&self, call: CallId, why: &str) {
        let mut report = Report::new(Some(call));
        let outcome = report.failed(why);
        self.voice.settle(report, outcome);
    }

    /// Run `f` while nothing can write the limb's records: an `execve`,
    /// which no write may be cut off by.
    pub fn quiet<T>(&self, f: impl FnOnce() -> T) -> T {
        let _log = lock(&self.voice.log);
        f()
    }

    /// Stop every call, each to be gone `within` from now, and start
    /// nothing new. Asked again with less time, stop harder.
    pub fn stop_all(&self, within: Duration) {
        self.calls.stop_all(within);
    }

    /// Wait until every call has settled, then close every set.
    pub fn join(&self) {
        self.calls.join();
        for (name, set) in self.opened() {
            if let Err(why) = guard(|| set.close()) {
                errln!("the tool set `{name}`, closing: {why}");
            }
        }
    }
}

/// What a limb moving onto another build carries besides its own
/// descriptors: each set's memory and each call that moved.
pub struct Carrying {
    pub sets: Vec<CarriedSet>,
    pub calls: Vec<Moving>,
}

/// A call that failed before its set ran it: the brain's call names no tool
/// this limb has, or one several sets have.
fn unrun() -> Tool {
    Tool {
        set: String::new(),
        rerun: true,
        held: false,
        moves: false,
        line: None,
    }
}

fn failed(why: String) -> Run {
    Box::new(move |_, _, _, _, report| Ran::Settled(report.failed(&why)))
}

/// The wall clock, as records carry it.
pub fn now() -> Timestamp {
    Timestamp(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX)),
    )
}

/// The moment a record's clock names.
pub fn instant(at: Timestamp) -> Instant {
    Instant::now() + Duration::from_millis(u64::try_from(at.0.saturating_sub(now().0)).unwrap_or(0))
}

/// A mutex's guard, whether or not a holder panicked.
pub fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// A call's input as its tool reads it: without the [`SUMMARY`] beside its
/// arguments.
fn arguments(input: &[u8]) -> Cow<'_, [u8]> {
    let Ok(mut object) =
        serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(input)
    else {
        return Cow::Borrowed(input);
    };
    match object.shift_remove(SUMMARY) {
        Some(_) => Cow::Owned(serde_json::Value::Object(object).to_string().into_bytes()),
        None => Cow::Borrowed(input),
    }
}
