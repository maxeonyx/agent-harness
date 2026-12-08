//! The world outside the harness, as code reads it.
//!
//! **Concept.** The read side of the outside world. A [`Thing`] is
//! something an outside [`Source`] holds (a pull request, a ticket, a
//! calendar event, a deploy, the usage meter, a transcript), named the way
//! the source names it. Code on a limb looks at the source and states what
//! it found as facts in the brain's one record: a [`Reading`] when what the
//! source says about a thing has changed, and a [`Sweep`] after every pass,
//! saying whether the source could be read at all and which things it
//! confirmed unchanged. Everything Max sees is a view over those facts:
//! [`Known`] (what a thing is, read when, unchanged as of when, and why it
//! may be stale) and [`Mismatch`] (what the harness holds to be so against
//! what the source says).
//!
//! The outside world is not a replica. GitHub, a calendar and the meter
//! keep no log in the harness's order, so the harness holds only what it
//! read, when, and from where, and says so wherever it shows it. Silence
//! from a source is never taken as "nothing changed": a pass that could not
//! read says why ([`Unseen`]), and a source no code reads is held as a
//! known gap ([`Blind`]).
//!
//! ```mermaid
//! flowchart LR
//!   gh[GitHub] -->|ETag poll, GraphQL projection| set[reader set on the work limb]
//!   cc[Claude Code transcript] -->|tail of new lines| set
//!   set -->|Reading on change; Sweep every pass| rec[(the brain's record)]
//!   set -->|Said per typed message; Tail| rec
//!   max[Max or an agent] -->|Blind: what nothing reads| rec
//!   rec --> known[Known: says, read at, as of, stale]
//!   rec --> sayings[sayings: find, context, labels]
//!   known --> face[page marks, queue, can't-see list]
//!   items[items that rest on readings] --> mm[Mismatch]
//!   known --> mm
//! ```
//!
//! **Who states these.** A limb, through a tool set whose description reads
//! the source ([`Sight::reads`]): one writer per source, so the newest
//! reading of a thing is newest in that writer's own order. No agent
//! states a reading. The brain opens no file and calls no outside API: it
//! only names, in the limb's rows, the things it wants watched
//! ([`Watched`]).
//!
//! Serves: list 5.1 (nobody types state), 5.2 (every stated fact shows
//! when it was last read and from where), 5.3 (done means something to
//! look at), 5.4 to 5.4.3 (picked up soon and cheaply by code; only what
//! changed read again; an agent only for judgement), 5.6 (a regular check
//! lists mismatches), 5.7 (what it cannot see, it says); the vision's
//! "waiting on the outside world is code"; Underview's "each fact has one
//! writer" and "never write state the source owns".

use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::build::BuildId;
use crate::design::Tone;
use crate::id::{EventId, TaskId, Timestamp, ValueId};

/// An outside system, as reached from the harness.
///
/// **Concept.** The unit a reader reads and that can be signed out, rate
/// limited or blind as a whole: `github.com`, `tickets.example` (the ticket
/// system through Max's MCP server), `calendar.example`, `claude.ai` (the
/// usage meter), `claude-code.mc-wsl-fd` (one machine's Claude Code
/// transcripts), `harness.home` (a brain's own chats). The name is the
/// system's, never the limb's or the reader's, so a thing keeps its
/// identity when its reader moves to another limb (software concern 31).
/// Lower case, with a `.`, and no `/`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Source(pub String);

/// A thing an outside source holds, by the source's own name for it.
///
/// **Concept.** The identity a reading is about, and what a page, an ask
/// or an item names: `github.com/pr:octo-org/widgets#12` is pull request
/// 12 in `octo-org/widgets`. `kind` is the source's kind of thing (`pr`,
/// `ticket`, `event`, `session`, `meter`), and `name` is whatever the
/// source uses to find it again, so a reader can look it up from the name
/// alone; the reader that owns the source decides its canonical spelling.
/// Two readings name the same thing exactly when they come from the same
/// source with the same kind and name; nothing about who read it is in
/// its identity.
///
/// Its text form, `<source>/<kind>:<name>`, is how page markdown links to
/// it ([`crate::page::Ref::Thing`]).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Thing {
    pub source: Source,
    pub kind: String,
    pub name: String,
}

impl fmt::Display for Thing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}:{}", self.source.0, self.kind, self.name)
    }
}

impl FromStr for Thing {
    type Err = ParseThing;

    /// Parses `<source>/<kind>:<name>`. The source must look like a
    /// domain (it has a `.` and does not start with one), so relative
    /// links and URL schemes are never taken for things; it is folded to
    /// lower case, as domains are. Whitespace anywhere is refused.
    fn from_str(s: &str) -> Result<Thing, ParseThing> {
        if s.chars().any(char::is_whitespace) {
            return Err(ParseThing);
        }
        let (source, rest) = s.split_once('/').ok_or(ParseThing)?;
        let (kind, name) = rest.split_once(':').ok_or(ParseThing)?;
        let domain = source.contains('.') && !source.starts_with('.');
        if !domain || source.contains(':') || kind.is_empty() || name.is_empty() {
            return Err(ParseThing);
        }
        Ok(Thing {
            source: Source(source.to_ascii_lowercase()),
            kind: kind.to_owned(),
            name: name.to_owned(),
        })
    }
}

/// Text that is not `<source>/<kind>:<name>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseThing;

impl fmt::Display for ParseThing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("expected <source>/<kind>:<name>, such as github.com/pr:octo-org/widgets#12")
    }
}

impl std::error::Error for ParseThing {}

/// Who or what produced a fact from its input: Max, code and its rules, or
/// a model.
///
/// **Concept.** The one way to say who performed a reading, an import, a
/// fix or a redaction. An input of each of those facts, so a change of
/// reader, importer or model is visible in the record and old and new
/// results are never mixed unseen. A reader whose `rules` change reads
/// every watched thing again on its next pass (the brain's rows carry the
/// rules each known reading was made by, [`Watched`]); an importer whose
/// rules change imports again from the start of each transcript, and a
/// saying the current rules no longer find after a full pass is shown as
/// not confirmed by them. Max's own edit is `Max`, so "his words win over
/// a rewrite" (list 1.2.2) can be decided from the fact alone.
///
/// Serves: the attack on the ideal's "what performed a reading is an
/// input of the fact"; software concern 45 (a version change is visible).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Performer {
    /// Max himself: an edit of his words, a redaction he asked for.
    Max,
    /// Code the harness runs: `github`, `claude-code`.
    Code {
        name: String,
        /// Bumped by hand whenever what the code makes of the same input
        /// changes: a new field read, a changed rule for whose move it is.
        rules: u32,
        /// The build it ran in.
        build: BuildId,
    },
    /// A model, where the result needs judgement: the dictation fix, an
    /// agent's redaction.
    Model {
        /// The model and its version, as the provider names it.
        model: String,
        /// The fixed instructions it was given, where there are some (the
        /// dictation fixer's prompt); `None` for an agent acting in its
        /// own chat, whose record says what it saw.
        prompt: Option<ValueId>,
        /// The task whose model call made it.
        task: TaskId,
    },
}

impl Performer {
    /// The values it names, which must be stored with its fact.
    pub fn values(&self, values: &mut Vec<ValueId>) {
        if let Performer::Model {
            prompt: Some(prompt),
            ..
        } = self
        {
            values.push(*prompt);
        }
    }
}

/// What a source says about a thing, as stated once when it changed.
///
/// **Fact.** Stated by the limb that reads the source, only when the
/// canonical [`Says`] differs from the newest reading the brain holds of
/// that thing (or the performer's rules changed). Kept for ever, so an
/// item that rests on a reading can cite it by its [`EventId`] and still
/// find it after the thing has moved on.
///
/// **Derived from it.** [`Known`], the age marks on every page, and
/// [`Mismatch`].
///
/// Serves: list 5.2 (when it was last read and from where), 5.4.2 (only
/// what changed is read again, and only what changed is written).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reading {
    pub thing: Thing,
    /// The canonical bytes of the [`Says`], in the record's value table:
    /// the same state is the same id, so the id is the version.
    pub says: ValueId,
    /// When the source last changed anything about the thing, on the
    /// source's clock: GitHub's `updatedAt`. Not when any one part of it
    /// became so (a review request's time is its [`Involved::since`]).
    /// `None` where the source does not say. When it was read is the
    /// record's own time.
    pub changed_at: Option<Timestamp>,
    pub by: Performer,
}

/// The end of what has been imported from an append-only outside log: a
/// transcript.
///
/// **Fact.** Stated by the importer with the sayings it found up to this
/// point, in the same batch, so a cursor can never run ahead of what the
/// record holds: after a restore from an old backup, the watermark is as
/// old as the words, and the next pass imports the rest again. Kept when
/// its batch carries sayings, otherwise only the newest per thing.
///
/// Serves: list 1.2 (every word kept), and the rule that an import of the
/// same transcript twice, the second time longer, changes nothing but the
/// new words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tail {
    /// The log, the same thing a [`crate::words::Place`] names:
    /// `claude-code.mc-wsl-fd/session:<session id>`. A session id, not a
    /// path, since Claude Code moves files.
    pub thing: Thing,
    pub upto: Prefix,
    pub by: Performer,
}

/// How much of an append-only log has been read, checkably.
///
/// The importer resumes at `len` only if the bytes just before it still
/// digest to `last`; otherwise the log was rewritten, and it imports from
/// the start, which is safe because importing is idempotent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prefix {
    /// Bytes read, up to the end of the last complete line.
    pub len: u64,
    /// The digest of the last (up to) 64 KiB before `len`.
    pub last: crate::id::Digest,
}

/// One pass of a reader over a source, and what came of it.
///
/// **Fact.** Stated by the reader after every pass, read or not. Only the
/// newest per source is kept, except a sweep whose outcome is of another
/// kind than the one before (`turned`), which is kept: so the record holds
/// when the source went dark and when it came back (the GitHub login that
/// expired for a day), without a row per poll.
///
/// **Derived from it.** A thing's "unchanged as of" (the newest sweep that
/// confirmed it), whether a source is being seen at all, and since when it
/// has not been ([`Stale`]).
///
/// Serves: list 5.2 (as of when), 5.7 (what it cannot see, it says).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sweep {
    pub source: Source,
    pub outcome: Outcome,
    /// This outcome is of another kind than the previous sweep's: the
    /// source has gone dark or come back. Since when an outcome has held
    /// is the time of the newest turned sweep.
    pub turned: bool,
    pub by: Performer,
}

/// What one pass found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    /// The source answered. `confirmed` are the watched things whose state
    /// this pass looked at, found unchanged or stated a reading of; a
    /// watched thing missing from it was not looked at this time. A
    /// cheap "nothing changed" answer about a whole list (an ETag 304 on
    /// the notifications) confirms only what that answer covers.
    Read {
        confirmed: BTreeSet<Thing>,
    },
    Unseen(Unseen),
}

/// Why a source could not be read, typed so the harness can act on it.
///
/// **Concept.** The difference between "nothing changed" and "we don't
/// know". Each variant says what the reader does next and what Max is
/// shown: `SignedOut` is his to fix and is asked once, not on every poll;
/// `Limited` waits for the reset by itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unseen {
    /// The credentials are missing, expired or refused (`gh: Bad
    /// credentials (HTTP 401)`), or sign-in is a barrier. The reader tries
    /// again every ten minutes; signing in is Max's move.
    SignedOut(String),
    /// The source asked us to wait: a rate limit, until its reset.
    Limited { until: Timestamp },
    /// The source did not answer: network, DNS, a 5xx.
    Unreachable(String),
    /// It answered with something the reader's rules cannot parse: a bug
    /// to fix in the reader, never guessed around.
    Malformed(String),
}

/// What a reader set reads, as its description says.
///
/// **Concept.** The coverage statement of one limb's reader set: `reads`
/// makes the limb the one writer of those sources' facts, and the brain
/// refuses the description of a second connected limb that reads one of
/// them. What nothing reads is not here but in the brain, as [`Blind`], so
/// it is said even when no limb is connected.
///
/// Serves: software concern 18 (one writer per fact).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sight {
    pub reads: Vec<Reads>,
}

impl Sight {
    pub fn is_empty(&self) -> bool {
        self.reads.is_empty()
    }

    pub fn of(&self, source: &Source) -> Option<&Reads> {
        self.reads.iter().find(|r| &r.source == source)
    }
}

/// One source a reader set reads, and how often it sweeps it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reads {
    pub source: Source,
    /// The longest the reader goes between sweeps when all is well, in
    /// milliseconds. A connected source with no sweep for longer is
    /// [`Stale::Late`]: a reader that has gone quiet without saying why.
    pub every: u64,
}

/// A source no code reads, and why: a known gap in what the harness sees.
///
/// **Fact.** Knowledge, stated by Max or an agent on his word, and seeded
/// with list 5.7's cases: calls, the hallway, Teams while sign-in is a
/// barrier. The newest per source holds; `why: None` says it is no longer
/// a gap (a reader for it now exists).
///
/// **Derived from it.** The "can't see" list on the face, held by the
/// brain, so it does not vanish when no limb is connected.
///
/// Serves: list 5.7 (what it cannot see, it says).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blind {
    pub source: Source,
    pub why: Option<String>,
}

/// A thing the brain wants read, as it tells the reading limb.
///
/// **Concept.** The brain's half of "only what changed is read again": a
/// row in the limb's view, never a fact. The watch list is derived: the
/// reader's configured queries (review requested of Max, authored by him)
/// plus every thing a live item, page or ask names. `known` lets the
/// reader skip writing an unchanged reading, and re-read when its rules
/// moved on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Watched {
    pub thing: Thing,
    /// The newest reading's version and the code that made it.
    pub known: Option<Held>,
}

/// The version of a thing the brain holds, and which reader's rules made
/// it: a reader re-reads a thing whose `reader` or `rules` are not its own,
/// so a different reader starting at rules 1 still reads it again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Held {
    pub says: ValueId,
    pub reader: String,
    pub rules: u32,
}

/// What a source says about one thing, in the harness's terms.
///
/// **Concept.** One envelope for every kind, so the face draws any thing
/// and an ask or an item follows any thing without knowing the source's
/// words. The reader encodes the source's rules (an approval stands
/// through new commits; a PR with checks running is CI's move), so
/// `whose` is read, not guessed, and an action reaches Max when it is
/// ready to do. Canonical: the reader fills it in a fixed order, so the
/// same state is the same bytes and [`Reading::says`] is its version.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Says {
    /// What it is called in a line of text: "#12", "OPS-88".
    pub name: String,
    pub title: String,
    pub url: Option<String>,
    /// The source's own word for its state: "review requested",
    /// "approved, yours to merge".
    pub state: String,
    /// Whose move it is once it can start. Never [`Party::Time`]: a
    /// thing that cannot start yet says so in `not_before`, and
    /// [`Says::whose_at`] derives the wait.
    pub whose: Party,
    /// Who is involved, as the source names them: the author, each
    /// requested reviewer, each reviewer with their verdict.
    pub parties: Vec<Involved>,
    /// Something on it is broken: checks failed, a deploy errored.
    pub failing: bool,
    /// It is over, and how.
    pub ended: Option<Ended>,
    /// When it is due.
    pub due: Option<Timestamp>,
    /// When it cannot start before: an event's start, a ticket's start
    /// date. The one home of "not yet".
    pub not_before: Option<Timestamp>,
    /// What else Max sees when he looks closer: "checks 14/14".
    pub details: Vec<Detail>,
}

impl Says {
    /// Whose move it is at `now`: nobody's until `not_before`, then
    /// `whose`.
    pub fn whose_at(&self, now: Timestamp) -> Party {
        match self.not_before {
            Some(start) if self.ended.is_none() && now < start => Party::Time(start),
            _ => self.whose.clone(),
        }
    }

    /// Its mark at `now`: done, then Max's move, then failing, then
    /// whoever else's move it is. One that ended without being done is
    /// quiet.
    pub fn tone(&self, now: Timestamp) -> Tone {
        match (&self.ended, self.whose_at(now)) {
            (Some(Ended::Done(_)), _) => Tone::Done,
            (Some(Ended::Dropped), _) => Tone::Quiet,
            (None, Party::Max) => Tone::Yours,
            (None, _) if self.failing => Tone::Failed,
            (None, Party::Task(_)) => Tone::Working,
            (None, Party::Person(_) | Party::Outside(_)) => Tone::Others,
            (None, Party::Time(_) | Party::Nobody) => Tone::Quiet,
        }
    }
}

/// How a thing ended.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Ended {
    /// What it was for happened: merged, resolved, deployed. With what
    /// shows it, where the source gives one: the merge commit, the
    /// deployed page.
    Done(Option<Shown>),
    /// It stopped without that: closed unmerged, cancelled.
    Dropped,
}

/// Something Max can look at that shows a thing is done (list 5.3).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Shown {
    Url(String),
    Thing(Thing),
}

/// One labelled fact about a thing, drawn when Max looks closer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Detail {
    pub label: String,
    pub value: String,
    pub tone: Option<Tone>,
}

/// Someone a reading names, and how they are involved.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Involved {
    pub who: Handle,
    /// The source's word: "author", "review requested", "approved".
    pub relation: String,
    /// When this relation began, on the source's clock: the review
    /// request's `createdAt`, the review's `submittedAt`.
    pub since: Option<Timestamp>,
}

/// Whose move something is: one mark per party.
///
/// **Concept.** The field the harness acts on: it derives Max's queue (a
/// thing or ask is his only when it says so), hands an ask on and brings
/// it back, and draws a node's mark. The one performer concept for a
/// step, an ask and a thing alike. Max is a party of his own, decided by
/// the reader (his login on that source), never a [`Handle`] to look up.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Party {
    Max,
    /// A task in the tree, whatever performs it: an agent, or code the
    /// harness runs as a task.
    Task(TaskId),
    /// A colleague, by their handle on the source that named them.
    Person(Handle),
    /// A team, a machine or an outside party: a review team, CI, a vendor.
    Outside(Handle),
    /// Nobody's move until then: a date, an event's start.
    Time(Timestamp),
    /// Nobody's move, with no end known.
    Nobody,
}

/// Someone as one source names them: `sam-example` on `github.com`.
///
/// **Concept.** The least identity of another person: enough for a
/// reading to say who it waits on, and checkable against the source,
/// without making people a second kind of user. Other people never open a
/// face.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Handle {
    pub source: Source,
    pub name: String,
}

/// A person, named by the fact that first stated them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PersonId(pub EventId);

/// One person across sources: Sam is `sam-example` on GitHub and
/// `sam.example` in the ticket system.
///
/// **Fact.** Knowledge, stated by Max or an agent and corrected by a
/// newer statement with the same id; never stated by a reader, which
/// knows only handles. Today's `people.json` in Underview is the seed.
///
/// **Derived from it.** "This waits on Sam" across sources: a party's
/// handle maps to the person who holds it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub id: PersonId,
    /// What Max calls them.
    pub name: String,
    pub handles: BTreeSet<Handle>,
}

/// What the harness knows about a thing now: derived, never stored.
///
/// **View.** Folded from the thing's newest [`Reading`] and its source's
/// newest [`Sweep`]. Every page, ask and item that shows a thing shows it
/// through this, so the age and the doubt travel with the state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Known {
    /// The newest reading, for citing.
    pub reading: EventId,
    pub says: Says,
    /// When it was read, by the record's clock.
    pub read_at: Timestamp,
    /// When the source last changed it, on the source's clock.
    pub changed_at: Option<Timestamp>,
    /// Unchanged as of: the newest sweep that confirmed it, or `read_at`.
    /// "Not read since T" is this.
    pub as_of: Timestamp,
    /// Why it may be out of date, if it may.
    pub stale: Option<Stale>,
}

/// Why a known thing may no longer be so.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stale {
    /// Its source has not been readable since `since`.
    Unseen { why: Unseen, since: Timestamp },
    /// The limb that reads its source has been disconnected since `since`,
    /// or no limb that reads it has connected since the brain launched.
    Unconnected { since: Timestamp },
    /// Its reader is connected but has not swept the source since `since`,
    /// more than the `expected` milliseconds its sight declares.
    Late { expected: u64, since: Timestamp },
    /// Its source reads fine, but no longer watches it: nothing names it.
    Unwatched,
}

/// What the harness holds to be so about a thing, in terms a reading can
/// check.
///
/// **Concept.** The seam to the intent model: an item that rests on an
/// outside thing states what it expects of it, and the regular check
/// compares that with the newest reading. A predicate only: what shows a
/// thing done is the reading's [`Ended::Done`], and why the item believes
/// it is what the item rests on (a span of Max's words).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Expect {
    /// It has ended, done ("that's done").
    Done,
    /// It is still open.
    Open,
    /// It is this party's move.
    Whose(Party),
}

impl Expect {
    /// Whether what the source says bears this out at `now`.
    pub fn holds(&self, says: &Says, now: Timestamp) -> bool {
        match self {
            Expect::Done => matches!(says.ended, Some(Ended::Done(_))),
            Expect::Open => says.ended.is_none(),
            Expect::Whose(party) => says.ended.is_none() && &says.whose_at(now) == party,
        }
    }
}

/// A belief the outside world contradicts, or cannot confirm.
///
/// **View.** For each claim an item makes about a thing, the newest
/// reading's [`Says`] does not bear out the [`Expect`], or there is no
/// reading. Generic over the claim's id, which the intent model owns.
///
/// Serves: list 5.6 (a regular check lists the mismatches), and the
/// episode where Max says "that's done" of a PR GitHub says is open.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mismatch<C> {
    pub claim: C,
    pub thing: Thing,
    pub expected: Expect,
    /// The reading that contradicts it; `None` when it has never been read.
    pub found: Option<EventId>,
}
