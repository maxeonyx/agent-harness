//! `redact`: an agent takes a secret out of the harness's history
//! ([`harness_core::redaction`], and [`harness_program::redact`] for what an
//! agent is told).
//!
//! The first call is a look-up like any other ([`crate::looks`]). The second
//! states [`RedactionEvent::Made`], which shuts the door, and stays open
//! while the sweep runs: a thread that takes the texts of every redaction
//! not yet swept out of the files, from the start, and ends with
//! [`RedactionEvent::Swept`]. What keeps it from its end is said, to the
//! call and in the log, and it is run again [`RETRY`] later and at each
//! launch until it gets there.
//!
//! ```mermaid
//! ---
//! title: "One sweep: each step may be cut short anywhere, and run again"
//! ---
//! flowchart TD
//!   mask["Mask the values and records in the brain's database,<br/>a row at a time, beside the brain's own commits"]
//!   mask --> clear["Cut its log, and overwrite what is left<br/>in space it no longer uses"]
//!   clear --> limbs["The same for the store of each limb on this machine, made anew,<br/>and mask the whole outputs it keeps"]
//!   limbs --> said["Forget the masked texts in the search's index,<br/>and delete its file if it holds one: it is a cache"]
//!   said --> seeds["Delete the seeds that hold one: the next is written soon"]
//!   seeds --> search["Search all the other files beside these"]
//!   search --> Swept["RedactionEvent::Swept, with what still holds one"]
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use harness_core::call::Call;
use harness_core::fact::{Batch, Fact};
use harness_core::id::{CallId, LimbId};
use harness_core::limb::Host;
use harness_core::redaction::{Mask, Matcher, Print, Redaction, RedactionEvent};
use harness_core::task::Task;
use harness_program::history::Index;
use harness_program::redact::{self, Asked, Left};
use harness_store::{Cleared, Error, Shelf, Store, Sweep};

use crate::attempt::Acted;
use crate::brain::{Brain, Event, settled, today, words};
use crate::texts;

/// How long after a sweep that could not end the next begins.
const RETRY: Duration = Duration::from_secs(30 * 60);

/// How long after a limb said what was redacted its store is swept.
const SETTLED: Duration = Duration::from_secs(5);

/// The secrets looked at since the launch, by the label each was given: what
/// may be taken out.
pub type Seen = Arc<Mutex<BTreeMap<String, Vec<Print>>>>;

/// How a sweep ended: what still holds a text, or what kept it from its end.
pub type Ended = Result<Vec<Left>, Error>;

#[derive(Default)]
pub struct Redacting {
    pub seen: Seen,
    /// The stop of the sweep running now.
    sweep: Option<Arc<AtomicBool>>,
    /// When the last one that could not end did.
    failed: Option<Instant>,
    /// When a limb last sent something that was redacted, which its own
    /// store still holds, if it hasn't been swept since.
    pub limbs: Option<Instant>,
}

impl Redacting {
    /// Have the sweep running now stop where it is: what is to be swept has
    /// changed, or the brain shuts down.
    pub fn stop(&mut self) {
        if let Some(stop) = &self.sweep {
            stop.store(true, Ordering::Relaxed);
        }
        self.failed = None;
    }
}

impl Brain {
    /// An agent's `redact`.
    pub(crate) fn redact_call(&mut self, id: CallId, call: &Call, task: &Task) -> Acted {
        match redact::asked(self.state(), &self.arguments(call.input)) {
            Err(why) => self.fail_call(id, &format!("Nothing is changed. {why}")),
            Ok(Asked::Named(_) | Asked::Found(..)) => self.look_up(id, call, task),
            Ok(Asked::Take { label, .. })
                if let Some(already) = redact::labelled(self.state(), &label) =>
            {
                self.answer_now(id, &already, None)
            }
            Ok(Asked::Take { label, what }) => match self.redaction(id, task, &label, &what) {
                Ok(redaction) => {
                    let made = RedactionEvent::Made(redaction);
                    let mut batch = crate::brain::dispatched(id);
                    batch.facts.push(Fact::Redaction(id, made));
                    self.answer(id, batch)?;
                    self.redacting.stop();
                    self.seeding.redacted();
                    Ok(())
                }
                Err(why) => self.fail_call(id, &format!("Nothing is changed. {why}")),
            },
            Ok(Asked::Lift(of)) => {
                let lifted = Fact::Redaction(of, RedactionEvent::Lifted { by: id });
                self.answer_now(id, redact::LIFTED, Some(lifted))?;
                self.redacting.stop();
                Ok(())
            }
        }
    }

    /// Settle a call never sent anywhere with `said`, saying `fact`.
    fn answer_now(&mut self, id: CallId, said: &str, fact: Option<Fact>) -> Acted {
        let mut batch = crate::brain::dispatched(id);
        batch.facts.extend(fact);
        settled(id, Ok(words(said)), None, &mut batch);
        self.answer(id, batch)
    }

    /// The redaction that `task` asks for in `call`, or why there is none.
    fn redaction(
        &self,
        call: CallId,
        task: &Task,
        label: &str,
        what: &str,
    ) -> Result<Redaction, String> {
        let seen = self.redacting.seen.lock();
        let seen = seen.unwrap_or_else(|e| e.into_inner()).get(label).cloned();
        let texts = seen.ok_or(
            "No look since the harness last started gave that label: call `redact` with only what \
             points at the secret, and use the label it gives.",
        )?;
        if what.is_empty() {
            return Err("Say `what` it is too: that stands in its place.".into());
        }
        let matcher = Matcher::new(texts.iter().map(|text| (*text, ())));
        let holds = |text: &str| matcher.matches(text.as_bytes()).next().is_some();
        if holds(what) {
            return Err("`what` holds the secret itself: say what it is instead.".into());
        }
        if self.state().takes_a_name(&matcher) {
            return Err(format!("It can't be taken out: {}", redact::NAMES));
        }
        let who = match holds(&task.name) {
            true => "a chat whose name held it",
            false => &task.name,
        };
        let mask = Mask::new(&today(), who, call, what);
        Ok(Redaction { texts, mask })
    }

    /// Start a sweep if one is due, and let go of a call that was stopped
    /// while it waited for one.
    pub(crate) fn sweep_redactions(&mut self) {
        let unswept: Vec<CallId> = self.state().unswept().map(|(id, _)| id).collect();
        for id in &unswept {
            if self.state().stopped(*id) && self.waits(*id) {
                let _ = self.settle_redaction(*id, redact::LET_GO, None);
            }
        }
        let waits = (self.redacting.failed).is_some_and(|at| at.elapsed() < RETRY);
        let limbs = (self.redacting.limbs).is_some_and(|at| at.elapsed() > SETTLED);
        let all = !unswept.is_empty() && !waits;
        if self.redacting.sweep.is_some() || !(all || limbs) {
            return;
        }
        self.redacting.limbs = None;
        let state = self.state();
        let Some(matcher) = state.keeps_out() else {
            return;
        };
        let mut elsewhere = Vec::new();
        let mut limbs = Vec::new();
        for limb in state.limbs() {
            match &limb.host {
                Host::Brain => {}
                Host::Local => limbs.push(limb.id),
                Host::Ssh { destination } => elsewhere.push(Left::Machine(destination.clone())),
            }
        }
        // One from before that ran elsewhere has nothing here.
        limbs.extend(state.legacies().map(|limb| limb.id));
        let store = self.decider.storage();
        let files = Files {
            db: store.path().to_owned(),
            shelf: store.shelf(),
            limbs,
            index: Arc::clone(&self.face.index),
        };
        let stop = Arc::new(AtomicBool::new(false));
        self.redacting.sweep = Some(Arc::clone(&stop));
        let events = self.events.clone();
        thread::spawn(move || {
            crate::yield_this_thread();
            let started = Instant::now();
            let sweep = Sweep {
                matcher: &matcher,
                stop: &stop,
            };
            if !all {
                if let Err(why) = files.limbs(&sweep, &mut Searched::default()) {
                    errln!(
                        "harness-brain: what was redacted may still be in its limb's store: {why}"
                    );
                }
                let _ = events.send(Event::Swept(Vec::new(), Err(Error::Stopped)));
                return;
            }
            let ended = files.sweep(&sweep);
            let ended = ended.map(|left| [left, elsewhere].concat());
            let took = started.elapsed().as_secs_f64();
            match &ended {
                Ok(left) if left.is_empty() => {
                    outln!("harness-brain: swept in {took:.1}s: nothing holds what was redacted");
                }
                Ok(left) => outln!(
                    "harness-brain: swept in {took:.1}s: what was redacted may still be in {}",
                    redact::places(left)
                ),
                Err(Error::Stopped) => {}
                Err(why) => errln!(
                    "harness-brain: what was redacted may still be in its files, and it sweeps them \
                     again {} minutes on: {why}",
                    RETRY.as_secs() / 60
                ),
            }
            let _ = events.send(Event::Swept(unswept, ended));
        });
    }

    /// Take in how a sweep of the redactions `of` ended.
    pub(crate) fn swept(&mut self, of: &[CallId], ended: &Ended) {
        self.redacting.sweep = None;
        let (said, done) = match ended {
            Ok(left) => (redact::swept(left), true),
            // Another begins at once, or the next launch's.
            Err(Error::Stopped) => return,
            Err(why) => {
                self.redacting.failed = Some(Instant::now());
                (redact::unswept(&why.to_string()), false)
            }
        };
        for id in of {
            let swept = done.then_some(Fact::Redaction(*id, RedactionEvent::Swept));
            let _ = self.settle_redaction(*id, &said, swept);
        }
    }

    /// Whether the call that made redaction `id` still waits for its sweep.
    fn waits(&self, id: CallId) -> bool {
        (self.state().call(id)).is_some_and(|c| c.settled.is_none())
    }

    /// Say `fact`, and answer the call that made redaction `id` if it still
    /// waits.
    fn settle_redaction(&mut self, id: CallId, said: &str, fact: Option<Fact>) -> Acted {
        let mut batch = Batch {
            values: Vec::new(),
            facts: fact.into_iter().collect(),
        };
        if self.waits(id) {
            settled(id, Ok(words(said)), None, &mut batch);
        }
        self.append(batch)
    }
}

/// All the files that the harness keeps beside its database and its limbs.
struct Files {
    db: PathBuf,
    shelf: Shelf,
    /// Those whose state is on this machine, if it is still there.
    limbs: Vec<LimbId>,
    index: Arc<Index>,
}

/// The databases searched already, and what still holds a text.
#[derive(Default)]
struct Searched {
    files: Vec<PathBuf>,
    left: Vec<Left>,
}

impl Searched {
    /// `file`, `cleared` so, with `kept` records that can't lose a text.
    fn add(&mut self, file: PathBuf, cleared: Cleared, kept: usize) {
        match cleared {
            Cleared::Clean => {}
            Cleared::Row => self.left.push(Left::Kept(file.clone(), kept)),
            Cleared::Held => self.left.push(Left::File(file.clone())),
        }
        self.files.push(file);
    }
}

impl Files {
    fn sweep(&self, sweep: &Sweep<Mask>) -> Ended {
        let mut masked = sweep.mask(&self.db)?;
        let mut searched = Searched::default();
        let cleared = sweep.clear(&self.db, &mut masked)?;
        searched.add(self.db.clone(), cleared, masked.left);
        let dirs = self.limbs(sweep, &mut searched)?;
        // A look-up may add what it had read before it was masked, so not
        // until the long steps are done.
        self.index.flush();
        let mut gone = texts::forget(&self.db, sweep)?;
        gone.extend(masked.values);
        self.index.forget(&gone);
        let named = Store::read(&self.db)?.named()?;
        self.shelf.sweep(&named, Some(sweep.matcher), sweep.stop)?;

        let beside = self.db.parent().unwrap_or(Path::new("."));
        let mut name = self.db.file_name().unwrap_or_default().to_owned();
        name.push("-");
        let ours = files(beside).into_iter().filter(|file| {
            let own = file.strip_prefix(beside).unwrap_or(file).as_os_str();
            own.as_encoded_bytes().starts_with(name.as_encoded_bytes())
        });
        // A limb's state may be beside the database too.
        let ours: BTreeSet<PathBuf> =
            (ours.chain(dirs.iter().flat_map(|dir| files(dir)))).collect();
        for file in ours {
            if !searched.files.contains(&file) && !sweep.find(&file)?.is_empty() {
                searched.left.push(Left::File(file));
            }
        }
        Ok(searched.left)
    }

    /// Sweep the state of each limb on this machine, and return where they are.
    fn limbs(&self, sweep: &Sweep<Mask>, searched: &mut Searched) -> Result<Vec<PathBuf>, Error> {
        let failed = |e| Error::File(self.db.clone(), e);
        let brain = self.db.canonicalize().map_err(failed)?;
        let mut dirs = Vec::new();
        for limb in &self.limbs {
            let state = harness_limb::State::of(*limb, &brain)
                .map_err(|e| Error::File(limb.to_string().into(), e))?;
            dirs.push(state.dir().to_owned());
            for output in files(&state.dir().join("workspace/outputs")) {
                mask(&output, sweep)?;
            }
            let records = state.records();
            if !records.exists() {
                continue;
            }
            match sweep.mask(&records) {
                Ok(masked) => {
                    let cleared = sweep.rebuild(&records, &masked)?;
                    searched.add(records, cleared, masked.left);
                }
                // One of another layout is a build's from before, which the
                // search after says of.
                Err(Error::Version { .. }) => {}
                Err(why) => return Err(why),
            }
        }
        Ok(dirs)
    }
}

/// Mask the file at `path`, whole or not at all.
fn mask(path: &Path, sweep: &Sweep<Mask>) -> Result<(), Error> {
    sweep.go_on()?;
    let mask = || {
        let Some(masked) = sweep.matcher.mask(&std::fs::read(path)?) else {
            return Ok(());
        };
        let written = path.with_extension("masked");
        // For its permissions.
        std::fs::copy(path, &written)?;
        std::fs::write(&written, masked)?;
        std::fs::rename(&written, path)
    };
    match mask() {
        // The oldest go as new ones come.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        done => done.map_err(|e| Error::File(path.to_owned(), e)),
    }
}

/// Every file under `dir`, or `dir` itself if it is one. What can't be
/// listed has gone meanwhile.
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut dirs = vec![dir.to_owned()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => dirs.push(entry.path()),
                Ok(kind) if kind.is_file() => found.push(entry.path()),
                _ => {}
            }
        }
    }
    found
}
