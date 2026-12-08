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
//! **Identity.** A saying is its words and its time: `(at, words)`. Not
//! the tool's id for the message, which a fork copies under a new id and
//! which another brain would never share. So importing a transcript twice,
//! the second time longer, adds only the new sayings; a forked OpenCode
//! session adds a place, not a saying; and the home brain and the work
//! brain, holding the same words, agree on what was said. The fold is a
//! union keyed by `(at, words)` whose places only grow: it needs no
//! decider, and any order of import gives the same set.
//!
//! **Corrections.** A dictation fix is a [`Fix`] of the words' value, range
//! for range, so the fixed version is the one passed around and every span
//! of it maps back to what was said ([`Fix::back`]). A redaction
//! ([`Redacted`]) removes a value's bytes and keeps the saying.
//!
//! Serves: list 1.2 (kept exactly as said, with the time), 1.2.1 (what is
//! written from them points back to a range of them), 1.2.2 (his words win
//! over a rewrite), 1.2.3 (hedges kept), 12.2 (the dictation-fixed version
//! is the one passed around, with a link and a range back).

use std::collections::BTreeSet;
use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::id::{TaskId, Timestamp, ValueId};
use crate::outside::Performer;

/// Max said these words, then, there.
///
/// **Fact.** Stated by an importer for each message he typed in another
/// tool, and only those: in Claude Code a `user` entry whose
/// `origin.kind` is `human` and that is not a sidechain, never a peer
/// message, a task notification, a compaction summary or an SDK prompt.
/// Stated in the same batch as the [`crate::outside::Tail`] that passes
/// it, so a restored record re-imports exactly what it lost. Kept.
///
/// **Derived from it.** The sayings view ([`Saying`]), which today's
/// `State::said` becomes: find, context, labels, and whether an agent has
/// heard words it quotes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    /// The exact words, in the record's value table.
    pub words: ValueId,
    /// When he said them, on the source's clock, to the millisecond.
    pub at: Timestamp,
    pub place: Place,
    pub by: Performer,
}

/// Where Max said something.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Place {
    /// A Claude Code session on a machine.
    ClaudeCode {
        machine: String,
        session: String,
        /// The entry's `uuid`.
        entry: String,
        cwd: String,
    },
    /// An OpenCode session: its `session_message` row.
    OpenCode {
        machine: String,
        session: String,
        message: String,
    },
    /// A chat in a harness brain, by the brain's name: words the home
    /// brain heard, as the work brain knows them, or this brain's own.
    Brain { brain: String, task: TaskId },
}

/// One thing Max said, and every place it is recorded: derived, never
/// stored.
///
/// **View.** The union of [`Said`] facts and this brain's own deliveries,
/// keyed by `(at, words)`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saying {
    pub words: ValueId,
    pub at: Timestamp,
    pub places: BTreeSet<Place>,
}

/// A range of some words: what a quote, a summary or an item points back
/// to.
///
/// **Concept.** The link from anything written to what Max said. It names
/// the value, not a saying, so it survives the same words said twice; the
/// sayings of that value say when and where.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Span {
    pub words: ValueId,
    /// Byte offsets, on char boundaries.
    pub range: Range<u32>,
}

/// A correction of some words, range for range.
///
/// **Fact.** Stated by whatever fixed the words (a model fixing dictation,
/// Max editing), naming both values. Kept. The newest fix of a value is
/// the version passed around; the original is never lost, and any span of
/// the fixed words maps back to the original's range.
///
/// Serves: list 12.2; list 1.2.2 (his words win: the original is one step
/// away from every quote).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fix {
    pub of: ValueId,
    pub to: ValueId,
    /// Sorted, not overlapping, in the original's byte offsets.
    pub edits: Vec<Edit>,
    pub by: Performer,
}

/// One replaced range of the original.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edit {
    pub was: Range<u32>,
    pub with: String,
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

/// Edits that do not describe a fix of these words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BadFix {
    /// Out of order, overlapping, past the end, or not on char boundaries.
    Edit(usize),
}

impl std::fmt::Display for BadFix {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let BadFix::Edit(i) = self;
        write!(
            f,
            "edit {i} is out of order, overlaps the one before, runs past the end, or splits a character"
        )
    }
}

impl std::error::Error for BadFix {}

impl Fix {
    /// The fix of `original` by `edits`, and the fixed text, checked.
    pub fn new(original: &str, edits: Vec<Edit>, by: Performer) -> Result<(Fix, String), BadFix> {
        let mut fixed = String::with_capacity(original.len());
        let mut at = 0usize;
        for (i, edit) in edits.iter().enumerate() {
            let (start, end) = (edit.was.start as usize, edit.was.end as usize);
            let fits = at <= start && start <= end && end <= original.len();
            if !fits || !original.is_char_boundary(start) || !original.is_char_boundary(end) {
                return Err(BadFix::Edit(i));
            }
            fixed.push_str(&original[at..start]);
            fixed.push_str(&edit.with);
            at = end;
        }
        fixed.push_str(&original[at..]);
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
        let touched = self.fixed().any(|(_, fixed)| {
            let overlaps = fixed.start < range.end && fixed.end > range.start;
            let deleted_inside =
                fixed.is_empty() && range.start < fixed.start && fixed.start < range.end;
            overlaps || deleted_inside
        });
        let (start, end) = (self.map(range.start, true), self.map(range.end, false));
        if touched {
            Back::Touches(start..end)
        } else {
            Back::Exact(start..end)
        }
    }

    /// Each edit with the range its replacement occupies in the fixed words.
    fn fixed(&self) -> impl Iterator<Item = (&Edit, Range<u32>)> {
        let mut shift: i64 = 0;
        self.edits.iter().map(move |edit| {
            let start = (edit.was.start as i64 + shift) as u32;
            let end = start + edit.with.len() as u32;
            shift += edit.with.len() as i64 - (edit.was.end - edit.was.start) as i64;
            (edit, start..end)
        })
    }

    /// One offset of the fixed words in the original: inside a replacement
    /// it widens to the replaced range's start (for a start) or end.
    fn map(&self, at: u32, is_start: bool) -> u32 {
        let mut shift: i64 = 0;
        for (edit, fixed) in self.fixed() {
            if at <= fixed.start {
                return (at as i64 - shift) as u32;
            }
            if at < fixed.end {
                return if is_start {
                    edit.was.start
                } else {
                    edit.was.end
                };
            }
            shift = fixed.end as i64 - edit.was.end as i64;
        }
        (at as i64 - shift) as u32
    }
}

/// A value's bytes are removed from the record, for a stated reason.
///
/// **Fact.** Kept, and replicated, so every replica purges its own copy of
/// the bytes, from the value table and from each record's payload. The
/// value's id stays valid (a purged value leaves every id that names it
/// valid), so every [`Said`] of it still says that something was said then
/// and there, and every [`Span`] into it resolves to "redacted" rather than
/// to nothing. To redact part of some words (a password inside a long
/// dictation), first state a [`Fix`] that replaces that range with
/// "[redacted]", then redact the original: spans into the fixed words keep
/// working, and mapping one back lands on a redacted range.
///
/// Serves: the attack on the ideal's "one named redaction", without making
/// the record anything but append-only for every other fact.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Redacted {
    pub value: ValueId,
    pub why: String,
    /// The task that asked, or `None` for Max himself.
    pub by: Option<TaskId>,
}
