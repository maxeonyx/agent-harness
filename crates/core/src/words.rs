//! Max's words, wherever he said them.
//!
//! **Concept.** Everything Max has typed or dictated to an agent, in the
//! harness or in another tool, as one set of sayings: the exact words, when
//! he said them, and where. Words typed in Claude Code or OpenCode reach
//! the record as [`Said`] facts stated by an importer on the limb where the
//! transcripts are; words said in the harness are already in the record as
//! the deliveries that carried them. Both fold into one view, so `find`,
//! `context` and quoting by label (`max-` and the words' digest) cover all
//! of it.
//!
//! **Identity.** A saying is its words and its time, `(at, words)`: a
//! [`SayingId`], which a [`Span`] names, so anything written from his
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
//! **Corrections.** A dictation fix is a [`Fix`] of the words' value, range
//! for range, so the fixed version is the one passed around and every span
//! of it maps back to what was said ([`Fix::back`]). A redaction
//! ([`Redacted`]) removes a value's bytes and keeps the saying.
//!
//! Serves: list 1.2 (kept exactly as said, with the time), 1.2.1 (what is
//! written from them points back to a range of them), 1.2.2 (his words win
//! over a rewrite), 1.2.3 (hedges kept), 12.2 (the dictation-fixed version
//! is the one passed around, with a link and a range back), 14.4 (no
//! harness baked into the record: a place is data, not a variant per tool).

use std::collections::BTreeSet;
use std::ops::Range;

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

/// A range of one thing Max said: what a quote, a summary, a task or an
/// item points back to.
///
/// **Concept.** The link from anything written to what Max said: which
/// saying, in which version of its words (the words as said, or a fixed
/// version reached from them by [`Fix`]es), and which range of that
/// version. Mapping it back through the fixes gives the range of what he
/// actually said.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Span {
    pub saying: SayingId,
    /// The text the range is in: `saying.words`, or the `to` of a fix
    /// reached from it.
    pub version: ValueId,
    /// Byte offsets, on char boundaries.
    pub range: Range<u32>,
}

/// A correction of some words, range for range.
///
/// **Fact.** Stated by whatever fixed the words (a model fixing dictation,
/// Max editing), naming both values. Kept. Holds only ranges: every word
/// of the correction is in the `to` value, so a [`Redacted`] of that value
/// removes it. The original is never lost, and any span of the fixed words
/// maps back to the original's range.
///
/// Serves: list 12.2; list 1.2.2 (his words win: the original is one step
/// away from every quote).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fix {
    pub of: ValueId,
    pub to: ValueId,
    /// Sorted, not overlapping, in both texts' byte offsets.
    pub edits: Vec<Edit>,
    pub by: Performer,
}

/// One replaced range: `was` in the original, `now` in the fixed words.
/// Between edits the two texts are the same.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edit {
    pub was: Range<u32>,
    pub now: Range<u32>,
}

/// Where a range of fixed words came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Back {
    /// Untouched by any edit: the same text, at this range of the original.
    Exact(Range<u32>),
    /// It overlaps edits: the smallest range of the original that covers
    /// what it was made from.
    Touches(Range<u32>),
}

/// Replacements that do not describe a fix of these words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BadFix {
    /// Out of order, overlapping, past the end, or not on char boundaries.
    Edit(usize),
    /// The original or the fixed words are 4 GiB or more, past what a
    /// `u32` offset can name.
    TooLong,
}

impl std::fmt::Display for BadFix {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BadFix::Edit(i) => write!(
                f,
                "replacement {i} is out of order, overlaps the one before, runs past the end, or splits a character"
            ),
            BadFix::TooLong => f.write_str("the words are too long for u32 offsets"),
        }
    }
}

impl std::error::Error for BadFix {}

impl Fix {
    /// The fix of `original` that replaces each range with its text, and
    /// the fixed words, checked.
    pub fn new(
        original: &str,
        replacements: &[(Range<u32>, &str)],
        by: Performer,
    ) -> Result<(Fix, String), BadFix> {
        u32::try_from(original.len()).map_err(|_| BadFix::TooLong)?;
        let offset = |text: &str| u32::try_from(text.len()).map_err(|_| BadFix::TooLong);
        let mut fixed = String::with_capacity(original.len());
        let mut edits = Vec::with_capacity(replacements.len());
        let mut at = 0usize;
        for (i, (was, with)) in replacements.iter().enumerate() {
            let (start, end) = (was.start as usize, was.end as usize);
            let fits = at <= start && start <= end && end <= original.len();
            if !fits || !original.is_char_boundary(start) || !original.is_char_boundary(end) {
                return Err(BadFix::Edit(i));
            }
            fixed.push_str(&original[at..start]);
            let now_start = offset(&fixed)?;
            fixed.push_str(with);
            edits.push(Edit {
                was: was.clone(),
                now: now_start..offset(&fixed)?,
            });
            at = end;
        }
        fixed.push_str(&original[at..]);
        offset(&fixed)?;
        let fix = Fix {
            of: ValueId::of(original.as_bytes()),
            to: ValueId::of(fixed.as_bytes()),
            edits,
            by,
        };
        Ok((fix, fixed))
    }

    /// Maps a range of the fixed words back to the original.
    pub fn back(&self, range: Range<u32>) -> Back {
        let touched = self.edits.iter().any(|edit| {
            let now = &edit.now;
            let overlaps = now.start < range.end && now.end > range.start;
            let deleted_inside = now.is_empty() && range.start < now.start && now.start < range.end;
            overlaps || deleted_inside
        });
        let (start, end) = (self.map(range.start, true), self.map(range.end, false));
        if touched {
            Back::Touches(start..end)
        } else {
            Back::Exact(start..end)
        }
    }

    /// One offset of the fixed words in the original: inside a replacement
    /// it widens to the replaced range's start (for a start) or end, and at
    /// a deletion a start lands after what was deleted, an end before it.
    /// Between edits the texts are the same, so an offset there keeps its
    /// distance from the next edit.
    fn map(&self, at: u32, is_start: bool) -> u32 {
        for edit in &self.edits {
            let past_deletion = is_start && edit.now.is_empty();
            if at < edit.now.start || (at == edit.now.start && !past_deletion) {
                return edit.was.start.saturating_sub(edit.now.start - at);
            }
            if at < edit.now.end {
                return if is_start {
                    edit.was.start
                } else {
                    edit.was.end
                };
            }
        }
        match self.edits.last() {
            Some(edit) => edit.was.end.saturating_add(at - edit.now.end),
            None => at,
        }
    }
}

/// A value's bytes are removed from the record, for a stated reason.
///
/// **Fact.** Kept, and replicated, so every replica purges its own copy of
/// the bytes, from the value table and from each record's payload, and
/// refuses those bytes for ever after. The value's id stays valid (a
/// purged value leaves every id that names it valid), so every [`Said`] of
/// it still says that something was said then and there, and every
/// [`Span`] into it resolves to "redacted" rather than to nothing. To
/// redact part of some words (a password inside a long dictation), first
/// state a [`Fix`] that replaces that range with "[redacted]", then redact
/// the original: spans into the fixed words keep working, and mapping one
/// back lands on a redacted range.
///
/// Serves: the attack on the ideal's "one named redaction", without making
/// the record anything but append-only for every other fact.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Redacted {
    pub value: ValueId,
    pub why: String,
    pub by: Performer,
}
