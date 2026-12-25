//! A browser tab as a replica on the substrate.
//!
//! Each tab of Max's face is a follower of the brain: a [`ReplicaId`] with a
//! timeline of its own. What he does there is a record at the tab, written
//! to the tab's own storage first and shipped to the brain until the
//! brain's standing covers it; what he sees is a [`Mirror`] of the rows the
//! brain derives for the tab. This crate is that tab, the same code in the
//! page (built for `wasm32`, [`wasm`]) and in anything else that speaks for
//! Max over the link (a demo's script, [`Tab`] natively).
//!
//! - **Rows.** [`FaceKey`] and [`FaceRow`] are what the brain's face derives
//!   per tab and what the tab holds: one row per object, so a step ships
//!   only what changed, each row the bytes the brain wrote. The face's
//!   server derives them, as [`RowValue`]s; nothing else does.
//! - **Acts.** A tab's record is parsed into core's [`Batch`] here, at the
//!   boundary, and refused before it is stored if it does not parse: the
//!   page cannot ship a malformed fact. Whether the brain accepts it is the
//!   brain's to say, in the tab's [`Standing`].
//! - **Storage.** The page's storage is IndexedDB, which is asynchronous,
//!   and [`Storage`] is not. So a tab's storage is [`TabStore`]: the records
//!   in memory, and every change also queued as a [`Write`] for the
//!   embedding to make durable. The page stores the writes, waits for the
//!   transaction, and only then ships the record.
//!
//! **Vision.** "The browser is a replica"; "probably the shared
//! implementation is wise if we can make it low cost or zero cost";
//! "ideally, we only need to implement something once".

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;
use std::fmt;
use std::rc::Rc;
use std::str::FromStr;
use std::sync::Arc;

use harness_core::attention::Focus;
use harness_core::fact::{Batch, Refusal};
use harness_core::id::{CallId, DeliveryId, ModelCallId, ParseError, TaskId, Timestamp};
use harness_core::live::Live;
use harness_core::schema::{Harness, Record};
use harness_substrate::{
    Digested, Hold, Log, Mirror, Missed, ReplicaId, Restored, RowDigest, Standing, Status, Storage,
    Time,
};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use serde_json::value::RawValue;

pub mod deflate;
#[cfg(target_arch = "wasm32")]
pub mod wasm;

/// Which row of a tab's view: one per object the page draws.
///
/// Written as a string (`task:{id}`), since a JSON object's keys are.
///
/// **Where a field goes.** Every tab holds every row, and a step resends a
/// row whole when any of it changes. So a field is on a row when the map,
/// the hover or the chrome reads it for many tasks at once. What only a
/// task's card reads is on its detail row. Text read for one task or call
/// at a time (a mandate, a call's input) is behind an endpoint the page
/// fetches when it shows it. No row reads the clock: what flips with time
/// alone is the instant it flips. A list that grows for as long as its task
/// lives is a row for each few of its items ([`FaceKey::Trail`]), so what a
/// step costs doesn't grow with it. What no tab reads (what the harness knows of
/// outside things) is on no row: it is behind an endpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FaceKey {
    /// The harness as a whole: its build, its roles and working directories.
    Harness,
    /// The subscription's use: its windows as last read, and whether it
    /// holds every task.
    Usage,
    /// Max's queue, in order.
    Queue,
    Task(TaskId),
    /// What only the task's card shows of it: its sheet, the replies Max's
    /// Stop cut, what was delivered that it has not read, and the round's
    /// calls that settled. Absent while there is none of it.
    Detail(TaskId),
    /// The map's graph of the task, a run at a time: the `n`th few of its
    /// legs (how its context began, compacted, joined and was edited) and of
    /// the background calls it made. A run whose calls have all settled and
    /// been read doesn't change again, so a chat of weeks costs a step what a
    /// new one does.
    Trail(TaskId, u32),
    /// A task's legs whole, for a tab of a build before [`FaceKey::Trail`],
    /// whose task row holds its background calls. Both go once no brain or tab
    /// of such a build is left.
    Legs(TaskId),
    Draft(DeliveryId),
}

/// One row of a tab's view as the brain wrote it: its JSON bytes, verbatim,
/// and their digest.
///
/// **Concept.** A row of the face's derived relation (its [`FaceKey`] says
/// which), kept as bytes, so that the brain, each link's publisher, the
/// wire, the tab's mirror and the page's storage all hold the same thing,
/// and nothing parses a row it does not read. A clone is an [`Arc`]'s, and
/// two rows are equal when their digests are, so the brain's folds and
/// links compare and copy rows without looking inside. The digest is taken
/// of the bytes held, whoever wrote them: bytes damaged in storage name
/// another row than the brain's. A reader that looks inside parses on read
/// ([`FaceRow::read`]); the page parses what it draws.
#[derive(Clone, Debug)]
pub struct FaceRow {
    json: Arc<RawValue>,
    digest: RowDigest,
}

impl FaceRow {
    /// A row the face derived, serialised once, with its digest.
    pub fn new(row: &RowValue) -> FaceRow {
        let json = serde_json::value::to_raw_value(row)
            .expect("a row is JSON values and strings, which always serialise");
        FaceRow::of(json)
    }

    fn of(json: Box<RawValue>) -> FaceRow {
        let digest = RowDigest::of(json.get().as_bytes());
        FaceRow {
            json: json.into(),
            digest,
        }
    }

    /// What the row says, for a reader that looks inside.
    pub fn read(&self) -> Result<RowValue, serde_json::Error> {
        serde_json::from_str(self.json.get())
    }

    /// The row's bytes, as the brain wrote them.
    pub fn json(&self) -> &str {
        self.json.get()
    }
}

impl Digested for FaceRow {
    fn digest(&self) -> RowDigest {
        self.digest
    }
}

impl PartialEq for FaceRow {
    fn eq(&self, other: &FaceRow) -> bool {
        self.digest == other.digest
    }
}

impl Eq for FaceRow {}

impl Serialize for FaceRow {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.json.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for FaceRow {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Box::<RawValue>::deserialize(deserializer).map(FaceRow::of)
    }
}

/// What a row says, before it is bytes: the face derives one per key, and a
/// reader that looks inside gets one back from [`FaceRow::read`].
///
/// The rows the page only draws are JSON, as the page reads them: nothing
/// in the tab looks inside. A [`DraftRow`] is typed, since the tab reasons
/// about drafts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum RowValue {
    Harness(Value),
    Usage(Value),
    Queue(Value),
    Task(Value),
    Detail(Value),
    Trail(Value),
    Legs(Value),
    Draft(DraftRow),
}

/// A draft of Max's beside a session, as every one of his tabs sees it.
///
/// **Concept.** The brain's [`harness_core::draft::Draft`], with its words.
/// A tab shows a draft while it can still be sent or has been held: once
/// sent, its words are a delivery in the session, and the row is gone.
/// Whether a Send of the tab's delivered, was held, or opened a new draft
/// is read off these rows and the tab's standing, the same on every device.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DraftRow {
    pub session: TaskId,
    /// The newest text, in the brain's order: the content blocks, as JSON.
    pub text: Option<String>,
    /// Why its newest Send did not deliver, with its words kept.
    pub held: Option<String>,
    /// The draft whose Send, or concurrent edit, opened this one.
    pub from: Option<DeliveryId>,
    /// For an edit, the entry its Send moves the session back to.
    pub at: Option<harness_core::context::EntryId>,
}

/// What a [`Live`] is the progress of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Running {
    Model(ModelCallId),
    Call(CallId),
}

impl Running {
    pub fn of(live: &Live) -> Running {
        match live {
            Live::Model { call, .. } => Running::Model(*call),
            Live::Call { call, .. } => Running::Call(*call),
        }
    }
}

/// One run of a running thing's live progress: what a byte offset in it
/// counts from.
///
/// **Concept.** A stream's identity. The brain keeps live progress in
/// memory only, so a restarted brain, or a request sent again, starts its
/// text afresh: a new attempt, so no offset into the old one is read as an
/// offset into the new.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Stream {
    pub running: Running,
    /// Unique to one run of the brain's feed, across restarts.
    pub attempt: u64,
}

/// A stream's text from byte offset `at`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    pub stream: Stream,
    pub at: u64,
    pub chunk: String,
}

/// Live progress as a link carries it: a [`Piece`] to a tab that stated
/// what it shows, and a [`Live`] chunk, which a tab appends, from a brain
/// before pieces (a rollback, for one relaunch: the first PR after a
/// relaunch of `home` on this build deletes it).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Progress {
    Piece(Piece),
    Chunk(Live),
}

/// What a tab wants of its view: what it shows Max, and how far into each
/// stream it shows it already holds, so a relink resends none of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Want {
    pub focus: Focus,
    /// Bytes held of each stream, for the streams its open card shows.
    pub held: Vec<(Stream, u64)>,
}

/// What the brain ships a tab.
pub type Down = harness_substrate::Down<FaceKey, FaceRow, Refusal, Progress>;
/// What a tab ships the brain.
pub type Up = harness_substrate::Up<Harness, Live, Want>;
/// A tab's whole view.
pub type View = harness_substrate::View<FaceKey, FaceRow, Refusal>;

/// One change a tab's storage must make durable.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Write {
    Put(Record),
    Drop(Time),
}

/// A tab's storage: its records in memory, each change queued for the
/// embedding to make durable before it ships anything.
#[derive(Clone, Default)]
pub struct TabStore {
    records: BTreeMap<Time, Record>,
    writes: Rc<RefCell<Vec<Write>>>,
}

impl TabStore {
    /// Storage holding what the embedding loaded.
    pub fn of(records: Vec<Record>) -> TabStore {
        TabStore {
            records: records.into_iter().map(|r| (r.at, r)).collect(),
            writes: Rc::default(),
        }
    }
}

impl Storage<Harness> for TabStore {
    type Error = Infallible;

    fn load(&self) -> Result<Vec<Record>, Infallible> {
        Ok(self.records.values().cloned().collect())
    }

    fn commit(&mut self, put: &[Record], drop: &[Time]) -> Result<(), Infallible> {
        let mut writes = self.writes.borrow_mut();
        for time in drop {
            self.records.remove(time);
            writes.push(Write::Drop(*time));
        }
        for record in put {
            self.records.insert(record.at, record.clone());
            writes.push(Write::Put(record.clone()));
        }
        Ok(())
    }
}

/// The rows that changed since the embedding last asked: each row's
/// current value, or that it is gone, as of `as_of`.
#[derive(Serialize)]
pub struct Changed<'a> {
    pub as_of: Time,
    pub set: Vec<(&'a FaceKey, &'a FaceRow)>,
    pub gone: Vec<FaceKey>,
}

/// The rows the page kept on the device, as of `as_of`, to open with again.
///
/// **Concept.** The rows alone, without the standing, which is the brain's
/// to say: the Step that answers the tab's [`Hold`] always brings it. The
/// rows are the brain's bytes, so a page of any build can hold them, and
/// a row whose bytes differ from the brain's is sent again. The page keeps
/// them a row at a time, as they change ([`Tab::to_keep`]), and every row
/// but a detail row: a detail row is one card's, and agent output, which
/// never reaches a disk.
#[derive(Deserialize)]
pub struct Kept {
    pub as_of: Time,
    pub rows: BTreeMap<FaceKey, FaceRow>,
}

/// The rows to keep on the device since the page last asked: each row's
/// current value, or that it is gone, as of `as_of`. With `fresh`, the tab
/// did not open on what the device keeps, so this replaces all of it.
pub struct ToKeep<'a> {
    pub as_of: Time,
    pub fresh: bool,
    pub set: Vec<(&'a FaceKey, &'a FaceRow)>,
    pub gone: Vec<FaceKey>,
}

/// One tab: its log, its replica of the brain's rows, and which of those
/// rows changed since the embedding last asked.
pub struct Tab {
    log: Log<Harness, TabStore>,
    mirror: Mirror<FaceKey, FaceRow, Refusal>,
    unseen: BTreeSet<FaceKey>,
    /// The rows to keep that changed since the page last asked.
    unkept: BTreeSet<FaceKey>,
    /// Whether what the device keeps is other than what this tab opened on.
    fresh: bool,
    writes: Rc<RefCell<Vec<Write>>>,
}

impl Tab {
    /// The tab at `here`, from what its storage held, holding the rows it
    /// `kept` (see [`Tab::kept`]), with an empty standing until the brain's
    /// first Step brings its own.
    pub fn open(here: ReplicaId, records: Vec<Record>, kept: Option<Kept>) -> Tab {
        let storage = TabStore::of(records);
        let writes = Rc::clone(&storage.writes);
        let Ok(log) = Log::open(here, storage);
        let mut mirror = Mirror::default();
        let fresh = kept.is_none();
        let unseen = kept.map_or_else(BTreeSet::new, |Kept { as_of, rows }| {
            let view = View {
                as_of,
                standing: Standing::default(),
                rows: rows.into(),
            };
            mirror
                .apply::<Progress>(Down::View(view))
                .expect("a whole view applies whatever rows are held")
                .into_iter()
                .collect()
        });
        Tab {
            log,
            mirror,
            unseen,
            unkept: BTreeSet::new(),
            fresh,
            writes,
        }
    }

    pub fn here(&self) -> ReplicaId {
        self.log.here()
    }

    /// The time the next record will have: what the facts it creates are
    /// named by.
    pub fn next(&self) -> Time {
        let n = self.log.records().last().map_or(0, |r| r.at.n);
        Time {
            replica: self.here(),
            n: n + 1,
        }
    }

    /// Say `batch`, as Max, having seen the view this tab holds: the
    /// record to ship once its writes are durable. `batch` is JSON in
    /// core's encoding; a [`harness_core::fact::Fact::Seen`] is added.
    pub fn say(&mut self, clock: Timestamp, batch: &str) -> Result<Record, serde_json::Error> {
        let mut batch: Batch = serde_json::from_str(batch)?;
        if let Some(view) = self.mirror.view() {
            batch.facts.push(harness_core::fact::Fact::Seen(view.as_of));
        }
        let Ok(record) = self.log.say(clock, |_| batch);
        Ok(record)
    }

    /// Take in what the brain shipped, and collect what its standing now
    /// covers. Live progress is handed back for the page to show. A step
    /// that follows rows other than those held is not taken in: the tab
    /// links again. One as of the brain's origin brings a hidden tab a few
    /// rows and leaves the others behind, so what he types is still said to
    /// have seen the time of the rows held: said to have seen now, it would
    /// replace words of another device's that he never saw.
    pub fn down(&mut self, mut down: Down) -> Result<Option<Progress>, Missed> {
        if let harness_substrate::Down::Step(step) = &mut down
            && let Some(held) = self.mirror.view().map(|view| view.as_of)
            && step.as_of == held.replica.origin()
        {
            step.as_of = held;
        }
        if let harness_substrate::Down::Live(live) = down {
            return Ok(Some(live.live));
        }
        let changed = self.mirror.apply::<Progress>(down)?;
        let kept = changed.iter().filter(|k| !matches!(k, FaceKey::Detail(_)));
        self.unkept.extend(kept.copied());
        self.unseen.extend(changed);
        if let Some(view) = self.mirror.view() {
            let standing = view.standing.clone();
            let Ok(()) = self.log.cover(&standing);
        }
        Ok(None)
    }

    /// What to say first on (re)linking, to a brain that resumes links:
    /// every row held, by digest, so the brain ships only what differs.
    /// Nothing, before any rows are held.
    pub fn hold(&self) -> Hold<FaceKey> {
        self.mirror.hold()
    }

    /// What to ship on (re)connecting: every record the brain's standing,
    /// as of the view held, does not include.
    pub fn unsent(&self) -> Result<Vec<Record>, Restored> {
        let standing = self
            .mirror
            .view()
            .map_or_else(Standing::default, |v| v.standing.clone());
        self.log.unsent(&standing)
    }

    /// Where this tab's record `n` stands with the brain.
    pub fn status(&self, n: u64) -> Status<'_, Refusal> {
        match self.mirror.view() {
            Some(view) => view.standing.status(n),
            None => Status::Pending,
        }
    }

    /// The records held: those not yet included, and the newest.
    pub fn records(&self) -> impl Iterator<Item = &Record> {
        self.log.records()
    }

    pub fn view(&self) -> Option<&View> {
        self.mirror.view()
    }

    /// The rows that changed since the last call, or since the tab opened:
    /// `None` until a view has arrived. Taking them empties the set, so a
    /// row that changes again is handed out again, with its newest value.
    pub fn changed(&mut self) -> Option<Changed<'_>> {
        let view = self.mirror.view()?;
        let (set, gone) = rows_of(view, std::mem::take(&mut self.unseen));
        Some(Changed {
            as_of: view.as_of,
            set,
            gone,
        })
    }

    /// The rows to keep on the device that changed since the last call:
    /// `None` while there are none. Taking them empties the set.
    pub fn to_keep(&mut self) -> Option<ToKeep<'_>> {
        let view = self.mirror.view()?;
        if self.unkept.is_empty() && !self.fresh {
            return None;
        }
        let (set, gone) = rows_of(view, std::mem::take(&mut self.unkept));
        Some(ToKeep {
            as_of: view.as_of,
            fresh: std::mem::take(&mut self.fresh),
            set,
            gone,
        })
    }

    /// The writes made since the last call, for the embedding to make
    /// durable, in order.
    pub fn writes(&mut self) -> Vec<Write> {
        std::mem::take(&mut self.writes.borrow_mut())
    }

    /// Whether every record this tab said is included: a tab taken over
    /// from a closed one is retired once it is.
    pub fn settled(&self) -> bool {
        let newest = self.next().n - 1;
        matches!(self.mirror.view(), Some(v) if v.standing.upto >= newest)
    }
}

/// Each of `keys`' row in `view`, or that it is gone.
fn rows_of(view: &View, keys: BTreeSet<FaceKey>) -> (Vec<(&FaceKey, &FaceRow)>, Vec<FaceKey>) {
    let (mut set, mut gone) = (Vec::new(), Vec::new());
    for key in keys {
        match view.rows.get_key_value(&key) {
            Some(row) => set.push(row),
            None => gone.push(key),
        }
    }
    (set, gone)
}

impl fmt::Display for FaceKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FaceKey::Harness => f.write_str("harness"),
            FaceKey::Usage => f.write_str("usage"),
            FaceKey::Queue => f.write_str("queue"),
            FaceKey::Task(id) => write!(f, "task:{id}"),
            FaceKey::Detail(id) => write!(f, "detail:{id}"),
            FaceKey::Trail(id, n) => write!(f, "trail:{id}/{n}"),
            FaceKey::Legs(id) => write!(f, "legs:{id}"),
            FaceKey::Draft(id) => write!(f, "draft:{id}"),
        }
    }
}

impl FromStr for FaceKey {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<FaceKey, ParseError> {
        let invalid = ParseError {
            expected: "a row: harness, usage, queue, task:{id}, detail:{id}, trail:{id}/{n}, legs:{id} or draft:{id}",
        };
        Ok(match text.split_once(':') {
            None if text == "harness" => FaceKey::Harness,
            None if text == "usage" => FaceKey::Usage,
            None if text == "queue" => FaceKey::Queue,
            Some(("task", id)) => FaceKey::Task(id.parse()?),
            Some(("detail", id)) => FaceKey::Detail(id.parse()?),
            Some(("trail", run)) => {
                let Some((id, Ok(n))) = run.split_once('/').map(|(id, n)| (id, n.parse())) else {
                    return Err(invalid);
                };
                FaceKey::Trail(id.parse()?, n)
            }
            Some(("legs", id)) => FaceKey::Legs(id.parse()?),
            Some(("draft", id)) => FaceKey::Draft(id.parse()?),
            _ => return Err(invalid),
        })
    }
}

impl Serialize for FaceKey {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for FaceKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}
