//! Max's words, wherever he said them.
//!
//! **Concept.** Everything Max has typed or dictated to an agent, in the
//! harness or in another tool, as one set of sayings: the exact words, when
//! he said them, and where. Words typed in Claude Code or OpenCode reach
//! the record as [`Said`] facts stated by an importer on the limb where the
//! transcripts are; words said in the harness are already in the record as
//! the deliveries that carried them. Both fold into one view, so `find`,
//! `read` and quoting by label (`max:` and the words' digest) cover all
//! of it.
//!
//! **Identity.** A saying is its words and its time, `(at, words)`: a
//! [`SayingId`], so anything written from his
//! words says which message it came from even when he said the same words
//! twice ("Try again"). Not the tool's id for the message, which a fork
//! copies under a new id and which another brain would never share. So
//! importing a transcript twice, the second time longer, adds only the new
//! sayings; a copy of a session (a fork, a resumed session) adds a place
//! marked as a copy ([`Place::copy`]), not a saying; and the
//! home brain and the work brain, holding the same words, agree on what
//! was said. The fold is a union keyed by `(at, words)` whose places only
//! grow: it needs no decider, and any order of import gives the same set.
//!
//! **Whose.** Every send an importer finds in a session is recorded,
//! with whose words its store says they are ([`Whose`]): his, a
//! program's that started the session, an agent's, or not known. Which
//! are his is a view over the record, never a refusal at import, so a
//! wrong call is corrected by a later fact, both ways, with nothing read
//! again. A send is his when what the store says, what the record shows
//! across sessions, and what Max said ([`Attributed`]) all leave it his:
//! his word on any place of it is final, a send's over its session's; a
//! program's or an agent's send per the store stays theirs; and of the
//! rest, a send that opens a session with words that open [`OPENS`] or
//! more sessions of one source (a program's prompt, or a greeting typed
//! each time) is not known to be his, nor is a send whose first [`HEAD`]
//! bytes begin sends in that many sessions (a template he did not write
//! the words of, with his argument after it). Only that send: what
//! follows it in its session is judged on its own. A saying is judged at
//! its original places, or at its copies where no original is left, and
//! is his if any of those is.
//!
//! **Held.** Every send not his is listed ([`Held`]), with what says so
//! and since when: a send of his that a later send moved out (a third
//! session opened by the same words) names the session that moved it.
//!
//! **Readings.** A [`Said`] names the code that read it and the version
//! of its rules. A newer version's statement of a send replaces the older
//! version's places of it, so an importer whose rules changed reads its
//! logs again once and the record holds what the new rules make of them;
//! an older statement after a newer one (a rollback) is not taken.
//!
//! The replacing is per send, not per log: once any log still holding a
//! send is read again, the send's older places all go, those in logs
//! since deleted too. A send every one of whose logs is gone keeps its
//! older places, read as the older rules read them. An older importer
//! that marked no copies left each place an original, so a send of his
//! copied into sessions whose transcripts are all gone still counts as
//! typed in each, and can open three sessions and be held out as not
//! known. And what the newer rules read as other words, or do not state
//! at all, is never replaced, its log present or gone: a slash command
//! an older importer took as its argument (`the keel`) and the newer as
//! typed (`/explain the keel`) is two sayings; a Claude Code command's own
//! arguments, his to the older rules and stated by none of the newer,
//! stay his. Max's word ([`Attributed`]) corrects any one of them; none is
//! listed as doubtful.
//!
//! Serves: list 1.2 (kept exactly as said, with the time), 1.2.3 (hedges
//! kept), 14.4 (no harness baked into the record: a place is data, not a variant per tool).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::id::{Timestamp, ValueId};
use crate::outside::{Performer, Thing};

/// These words were sent to an agent, then, there, by whoever its store
/// says.
///
/// **Fact.** Stated by an importer for each message typed into a session
/// as its user: in Claude Code the text of a `user` entry whose
/// `origin.kind` is `human` and that is not a sidechain, never a peer
/// message, a task notification, a compaction summary, an SDK prompt, or
/// a `<system-reminder>` block injected into his entry; in OpenCode a user
/// message's typed text, in any session. A tool's own turns are not sends
/// and are not stated. Stated in the same batch as the
/// [`crate::outside::Tail`] that passes it, so a restored record
/// re-imports exactly what it lost. Kept.
///
/// **Derived from it.** The sayings view ([`Saying`]): find, context,
/// labels, and whether an agent has heard words it quotes; only his
/// ([`Whose`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    /// The exact words, in the record's value table.
    pub words: ValueId,
    /// When they were sent, on the source's clock, to the millisecond.
    pub at: Timestamp,
    pub place: Place,
    pub by: Performer,
    /// Whose the store says they are. Absent in a record stated before
    /// importers recorded anything but his: his.
    #[serde(default, skip_serializing_if = "Whose::is_default")]
    pub whose: Whose,
}

/// Whose words a send is, and what says so.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Whose {
    pub who: Who,
    /// What in the store, the record or Max's words says so, in a line:
    /// "its session's permission denies `question`, as `opencode run` sets
    /// it". Empty for his, by the store's rule for him.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub evidence: String,
}

impl Whose {
    fn is_default(&self) -> bool {
        *self == Whose::default()
    }
}

/// Who typed a send.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Who {
    #[default]
    Max,
    /// A program that started the session: `opencode run`.
    Program(String),
    /// An agent: a sub-agent's prompt, a session another agent started.
    Agent,
    /// Nothing says, or what does says it may not be him.
    Unknown,
}

/// How many sessions of one source the same words open, or the same head
/// begins sends in, before they are not known to be his. A guess.
pub const OPENS: usize = 3;
/// How many bytes of a send its head is: a send shorter has none. A guess.
pub const HEAD: usize = 120;

/// Max says whose a session's sends, or one send's, are: "that session was
/// me".
///
/// **Fact.** Stated by Max. Kept; his newest for a session or a send wins
/// over what any store or the record says ([`Whose`]). A script that writes
/// to a chat through his tab states it too, of what it sends, so its words
/// are not taken for his ([`crate::state::State::script`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attributed {
    pub session: Thing,
    /// One send of it, by the source's id for the entry; `None` for every
    /// send in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
    pub whose: Whose,
    pub by: Performer,
}

/// Where Max said something: an entry in a session some source holds.
///
/// **Concept.** Data, not a variant per tool, so a new tool needs no change
/// to the record. The session is a [`Thing`], the same one the importer's
/// [`crate::outside::Tail`] names: `claude-code.HOST/session:0f1e2d3c-…`,
/// `opencode.HOST/session:ses_…`, or a brain's own chat,
/// `harness.home/chat:<task id>`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Place {
    pub thing: Thing,
    /// The source's id for the entry: a Claude Code `uuid`, an OpenCode
    /// message id, a brain's event id.
    pub entry: String,
    /// The directory the session ran in, where the source says.
    pub cwd: Option<String>,
    /// The entry is a copy of what he said in another session (a fork, a
    /// continuation): a place he never typed in, which anything counting
    /// his time or his places leaves out. A saying whose only places are
    /// copies is still his, since its original may be gone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub copy: bool,
}

/// Which time Max said which words: the one key of a saying.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SayingId {
    /// When, on the clock of the place that first recorded it.
    pub at: Timestamp,
    /// What, exactly as said: never a fixed version.
    pub words: ValueId,
}

/// A send found in another tool that is not his words: derived, never
/// stored.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Held {
    pub saying: Saying,
    /// When the record held it out: when it was found, or when it moved
    /// out of his words.
    pub since: Timestamp,
    /// The session whose send moved it out of his words, where one did.
    pub because: Option<Thing>,
    /// It was his words before.
    pub was_his: bool,
}

/// One thing sent, every place it is recorded, and whose it is: derived,
/// never stored.
///
/// **View.** The union of [`Said`] facts and this brain's own deliveries
/// of his words, keyed by [`SayingId`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saying {
    pub id: SayingId,
    pub places: BTreeSet<Place>,
    pub whose: Whose,
}
