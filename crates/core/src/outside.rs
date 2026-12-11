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
//! only names, in the limb's one watch row ([`crate::limb::LimbRow::Watch`]),
//! the things it wants watched, each at the version it holds.
//!
//! Serves: list 5.1 (nobody types state), 5.2 (every stated fact shows
//! when it was last read and from where), 5.3 (done means something to
//! look at), 5.4 to 5.4.3 (picked up soon and cheaply by code; only what
//! changed read again; an agent only for judgement), 5.6 (a regular check
//! lists mismatches), 5.7 (what it cannot see, it says); the vision's
//! "waiting on the outside world is code"; Underview's "each fact has one
//! writer" and "never write state the source owns".

use std::collections::{BTreeMap, BTreeSet};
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
/// transcripts), `harness.local` (a brain's own chats, [`Source::here`]). The name is the
/// system's, never the limb's or the reader's, so a thing keeps its
/// identity when its reader moves to another limb (software concern 31).
/// Lower case, with a `.`, and no `/`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Source(pub String);

impl Source {
    /// The brain itself, as the source of the words Max said to its chats:
    /// `harness.local` in every brain, since a brain does not know its own
    /// name and no brain's sayings reach another.
    pub fn here() -> Source {
        Source("harness.local".into())
    }
}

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
/// results are never mixed unseen. A reader whose `rules` change states
/// a reading wherever its new rules make a different [`Says`], and its
/// next [`Sweep`] says which rules confirmed the rest; an importer whose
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
/// that thing. The brain owns that rule, and restating is safe to repeat:
/// a reading whose `says` is the one held, or whose `changed_at` is
/// earlier than the held one's, is skipped, not refused. The fold leaves
/// that thing as it is (no `read_at` moved, nothing kept) and the rest of
/// its batch lands, sweep included, so one stale or repeated reading never
/// costs a pass. Skips are counted per source in [`Health::skipped`];
/// refusal is kept for what is malformed or not the writer's to state.
/// Kept for ever, so an item that
/// rests on a reading can cite it by its [`EventId`] and still find it
/// after the thing has moved on.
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
    /// record's own time: the limb's clock when it stated it, never later
    /// than the brain took it in. A reading whose `changed_at` is before the
    /// held reading's is skipped; an equal one is taken.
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
/// **Fact.** Stated by the reader after every pass that confirms things (a
/// projection) and after every pass that fails. The record keeps the newest
/// per source and outcome kind: the newest `Read` and the newest `Unseen`,
/// two rows per source however long it polls. The schema decides this from
/// the fact alone, so no writer flags anything and the brain trusts no
/// writer's claim about the sweep before.
///
/// **Derived from it**, from exactly those two kept rows, so the answer is
/// the same live and after a restart:
/// - whether the source is seen now: whichever of the two is newer;
/// - a thing's "unchanged as of": the newest `Read` sweep, if it confirmed the held version of
///   the thing. Because an `Unseen` sweep never replaces it, the day the
///   GitHub login expires every PR still shows the last time it was really
///   confirmed;
/// - while unseen, when it was last read ([`Stale::Unseen`]).
///
/// The record keeps no outage history: when a source went dark is not
/// shown, only when it was last read and that it still fails. Nothing on
/// list heading 5 asks for more, and keeping it would need either a flag
/// written by the reader or a row per poll.
///
/// A thing is fresh only where the newest `Read` sweep lists it at the
/// version held. One that leaves its confirmed set shows the `as_of` of its
/// newest reading, marked [`Stale::Unread`] if the sweep asked for it and
/// could not read it, else [`Stale::Unwatched`].
///
/// A fault is contained to what it concerns: one thing the source will not
/// show is that thing's `unread` entry, never the whole source's `Unseen`.
/// `Unseen` is only for a pass that read nothing.
///
/// A sweep's time, like a reading's, is when the reader saw it: the limb's
/// own clock, never later than the brain took it in.
///
/// Serves: list 5.2 (as of when), 5.7 (what it cannot see, it says).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sweep {
    pub source: Source,
    pub outcome: Outcome,
    pub by: Performer,
    /// Who the reader read as: Max's handle on this source, where it has
    /// one, so "others waiting on him" knows which handle is his.
    #[serde(default)]
    pub account: Option<Handle>,
}

/// What one pass found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    /// The source answered. `confirmed` maps each watched thing this pass
    /// looked at to the version of [`Says`] it found; a watched thing
    /// missing from it was not looked at this time. Only a pass that read
    /// each thing's state (a projection) lists it: a cheap "nothing
    /// changed" answer about a whole list (an ETag 304) is no look at any
    /// one thing.
    ///
    /// The brain counts a thing confirmed only where the version found is
    /// the one it holds. Where they differ, the reading of the new state
    /// was refused or lost, and the thing shows [`Stale::Untaken`] rather
    /// than fresh.
    ///
    /// `unread` maps each watched thing the pass asked for and could not
    /// read to why. Unread is never ended: the thing keeps its held
    /// reading, shows [`Stale::Unread`], and stays watched, so it is asked
    /// for again. Letting go of a thing nobody can read is a person's act,
    /// not the reader's.
    ///
    /// `withheld` is what the pass could not read and cannot name: results
    /// a list or search said exist but would not show this account. It
    /// makes the source partly seen (see [`Health`]), because a thing that
    /// waits on Max may be among them, but marks no thing.
    ///
    /// What the reader leaves out by its rules (a tool result, an injected
    /// block, a peer's message in a transcript) is not here: the bytes and
    /// `by.rules` decide it again on every re-read, so recording it says
    /// nothing new. Counts of it, if wanted, belong in the limb's log.
    ///
    /// `complete_since` is the moment since which the source's readings, as
    /// of this pass, hold every thing that named the account (for GitHub,
    /// every pull request that asked its review by name or that it
    /// reviewed), closed ones included; `None`: the reader cannot say, so
    /// no history from it is complete, and none is dated from.
    Read {
        #[serde(with = "pairs")]
        confirmed: BTreeMap<Thing, ValueId>,
        #[serde(default, with = "pairs")]
        unread: BTreeMap<Thing, Unread>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        withheld: Vec<Withheld>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        complete_since: Option<Timestamp>,
    },
    Unseen(Unseen),
}

/// Why one thing could not be read in a pass that read its source.
///
/// The source cannot tell deleted from hidden (GitHub answers both with
/// null or `NOT_FOUND`), so neither may the record: both say "cannot see
/// it", with the cause the source gave.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unread {
    /// The source says there is no such thing for this account: deleted,
    /// access lost, a mistyped name, or a transient miss.
    NotFound,
    /// The source refused this account for this thing, with its message
    /// ("Resource protected by organization SAML enforcement").
    Forbidden(String),
    /// The reader got the thing but could not take all of it: parts that
    /// did not parse, in counts by reason ("a line that is not an entry:
    /// 2; an entry with no readable time: 1"). What it did take stands;
    /// the thing shows doubt until a pass takes it whole. A last line
    /// still being written is not malformed until a later pass finds it
    /// unchanged and unfinished.
    Malformed(String),
    /// The part of the source that holds it could not be read this pass:
    /// a file that is gone or does not parse, while the rest of the source
    /// read ("streams/garden.json: no such file"). Not "no such thing":
    /// the source has not said so.
    Unreachable(String),
}

/// Results a pass could not read and the source would not name.
///
/// `asked` is the reader's own name for the list it asked for ("review
/// requested of the account"), `count` how many results were withheld,
/// and `why` the source's message, never the reader's command line. "2
/// results of 'review requested' withheld: SAML enforcement".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Withheld {
    pub asked: String,
    pub count: u32,
    pub why: String,
}

/// Why a source could not be read, typed so the harness can act on it.
///
/// **Concept.** The difference between "nothing changed" and "we don't
/// know". Each variant says what the reader does next and what Max is
/// shown: `SignedOut` is his to fix and is asked once, not on every poll;
/// `Limited` waits for the reset by itself.
///
/// Each string is the source's own message (status and text), never the
/// reader's command line, arguments or environment: a sweep is kept, and a
/// credential echoed into it would stay in the record.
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
/// **Concept.** The coverage statement of one limb's reader set: what it
/// offers to read. What nothing reads is not here but in the brain, as
/// [`Blind`], so it is said even when no limb is connected.
///
/// **The one writer.** Offering is not writing. Among the connected limbs
/// that offer a source, the brain grants it to one, the incumbent: the
/// first to offer it, kept until it disconnects or describes itself
/// without the source, then passed to the longest-connected other offer.
/// A reader fact is accepted only from the limb that holds the grant when
/// it arrives. A description is never refused for offering a source
/// someone else holds: its other sets work, its offer waits, and the face
/// shows the source with every limb offering it and which one is used.
/// The grant is a live gate on acceptance; replaying the record does not
/// re-run it (what the record holds was accepted), and only the
/// order-free part, a limb's fact made by code, is checked again.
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

/// One source a reader set offers to read, and how often it sweeps it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reads {
    pub source: Source,
    /// The longest the reader goes between sweeps when all is well, in
    /// milliseconds. A granted source with no sweep for longer is
    /// [`Stale::Late`].
    pub every: u64,
    /// The source's names ignore case (`github.com`'s owners, repos and
    /// logins), so a link to one of its things is folded to lower case,
    /// the reader's canonical spelling, without the brain knowing the
    /// source.
    #[serde(default)]
    pub folds_case: bool,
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
    /// requested reviewer, each reviewer with their verdict. Once it has
    /// ended, the party whose relation is the state it ended in ended it:
    /// "merged" by whom, and when ([`Says::ended_by`]).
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
    /// The thing of another source this one stands for: a tracker's item
    /// about a pull request. What Max owes is keyed by it, so the two are
    /// one line, and once the harness holds a reading of it, that reading
    /// decides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<Thing>,
    /// The people blocked until whoever's move it is moves, by the
    /// source's rules: the author of a pull request whose review is
    /// requested of Max by name. A team or an agent is not a person.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waits: Vec<Handle>,
    /// When the current move began, on the source's clock: when his review
    /// was requested, when his pull request was approved. Where the source
    /// does not say, `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<Timestamp>,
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

    /// Whether it is a thing Max owes at `now`: open, and his move.
    pub fn his_at(&self, now: Timestamp) -> bool {
        self.ended.is_none() && self.whose_at(now) == Party::Max
    }

    /// Who ended it, and when, where the source names them: the party
    /// whose relation is the state it ended in ("merged").
    pub fn ended_by(&self) -> Option<&Involved> {
        (self.ended.as_ref())?;
        self.parties.iter().find(|p| p.relation == self.state)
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
    /// It stopped without that: closed unmerged, cancelled. Never "the
    /// source no longer shows it": that is [`Unread`], not an ending.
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
/// handle maps to the person who holds it. The lookup reads only each
/// person's newest statement, the same rows a restart keeps, so it answers
/// the same live and after one: of the people whose newest statement
/// holds a handle, the one stated most recently. A handle two people hold
/// is a mistake shown on the face for Max or an agent to correct, never
/// resolved by which statement happened to be collected.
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
/// two kept [`Sweep`]s. Every page, ask and item that shows a thing shows it
/// through this, so the age and the doubt travel with the state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Known {
    /// The newest reading, for citing.
    pub reading: EventId,
    pub says: Says,
    /// When it was read: the limb's clock when it stated the reading, or
    /// when the brain took it in, whichever is earlier.
    pub read_at: Timestamp,
    /// When the source last changed it, on the source's clock.
    pub changed_at: Option<Timestamp>,
    /// When the brain first read it (this life of it, if an earlier one
    /// ended): the brain's own record, which no source can move.
    pub first_read: Timestamp,
    /// Unchanged as of: the newest `Read` sweep, if it confirmed the held version of this
    /// thing, else `read_at`. "Not read since T" is this. It never moves
    /// back when the source goes dark.
    pub as_of: Timestamp,
    /// Why it may be out of date, if it may.
    pub stale: Option<Stale>,
    /// When a reading took it off what Max owes, on the brain's record,
    /// while it is still not his: the reading before said it was his move
    /// (or a thing standing for it did), this one or a later one does not.
    pub left: Option<Timestamp>,
}

/// How well a source is seen now: its line on the face's source health
/// list, and its row in `/view`.
///
/// **View.** Folded from the source's two kept [`Sweep`]s, its grant and
/// the brain's own skips; the same live and after a restart, except
/// `skipped`, which counts what this run of the brain has folded.
///
/// - `unseen`: the newest sweep read nothing. The source is dark.
/// - `withheld`: from the newest `Read` sweep. Non-empty means the source
///   is partly seen, shown as doubt on the source, not on any thing.
/// - `unread`: how many things the newest `Read` sweep could not read;
///   each also carries its own [`Stale::Unread`].
/// - `skipped`: readings the brain set aside because they restated the
///   held version or were older than it. Harmless and never doubt: a
///   restatement changes nothing, and an older reading already shows its
///   thing as [`Stale::Untaken`]. A diagnostic count, nothing more.
///
/// Serves: list 5.2, 5.7 (what it cannot see, it says).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Health {
    pub source: Source,
    pub last_read: Option<Timestamp>,
    pub unseen: Option<Unseen>,
    pub withheld: Vec<Withheld>,
    pub unread: u32,
    pub skipped: u64,
}

/// Why a known thing may no longer be so.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stale {
    /// Its source's newest sweep could not read it. `last_read` is the
    /// newest `Read` sweep of that source (none if it was never read):
    /// "GitHub: signed out; last read 10:02".
    Unseen {
        why: Unseen,
        last_read: Option<Timestamp>,
    },
    /// The limb that reads its source has been disconnected since `since`,
    /// or no limb that reads it has connected since the brain launched.
    Unconnected { since: Timestamp },
    /// The source holds a newer state than the brain took: its newest
    /// `Read` sweep found version `seen`, not the held reading's. The
    /// reading of it was refused (it did not parse in this build, was too
    /// large, came from a reader build ahead of the brain) or lost. Shown
    /// as "GitHub has changed since 20:38; this harness could not take the
    /// change", never as fresh. It clears when a reading of `seen` lands.
    Untaken { seen: ValueId },
    /// Its reader has the grant but has not swept the source for longer
    /// than the `expected` milliseconds its [`Reads`] declares. Judged from
    /// `last_swept` alone, the newest kept sweep of either kind, which a
    /// restart or reconnect does not move: a sweep due while the brain was
    /// down shows late until the next lands. "GitHub: no sweep since
    /// 20:38:08"; `None` is a source never swept, late from the start:
    /// "GitHub: not swept yet".
    Late {
        expected: u64,
        last_swept: Option<Timestamp>,
    },
    /// Its source reads fine, but the newest `Read` sweep asked for it and
    /// could not read it. `last_read` is the held reading's `read_at`: a
    /// lower bound, never fresher than the truth (the sweeps that later
    /// confirmed it are replaced, and keeping each thing's last
    /// confirmation would cost a row per thing per pass). "Cannot see
    /// #12: not found for this account; last read 09:14". `since` is when
    /// a sweep first could not read it, since it was last read: "gone from
    /// the old list on Tuesday".
    Unread {
        why: Unread,
        last_read: Timestamp,
        since: Timestamp,
    },
    /// Its source reads fine, but the newest `Read` sweep did not look at
    /// the version held: the reader no longer watches it, or has not swept
    /// since this reading.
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

/// A map keyed by [`Thing`], kept as a list of pairs, since JSON keys are
/// strings and a thing is a struct.
mod pairs {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer, Serializer};

    use super::Thing;

    pub fn serialize<S: Serializer, V: serde::Serialize>(
        map: &BTreeMap<Thing, V>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        s.collect_seq(map.iter())
    }

    pub fn deserialize<'de, D: Deserializer<'de>, V: Deserialize<'de>>(
        d: D,
    ) -> Result<BTreeMap<Thing, V>, D::Error> {
        Ok(Vec::<(Thing, V)>::deserialize(d)?.into_iter().collect())
    }
}
