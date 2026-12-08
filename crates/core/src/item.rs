//! Max's intent as items: every goal, value, ruling of his, guess, ask,
//! hand-back and dispute is one item, a short statement that says how it is
//! known and what it rests on.
//!
//! **Concept.** What Max wants lives beside what runs, not inside it. A task
//! is one attempt at a goal ([`crate::goal::Goal`]): the goal was there
//! before the task and outlives it, a goal can be attempted many times, and
//! a goal that is later or parked has no task at all. So intent is a graph
//! of items, not a second task tree. Each item is replaced, never edited
//! ([`ItemEvent::Stated`] carries the whole new version), so what any reader
//! was shown can always be found again. One envelope ([`Version`]) carries
//! seven kinds today ([`Body`]); knowledge (a rule, a fact, a reaction, a
//! person) joins later as more kinds of the same envelope, read by the same
//! fold, never as a second store.
//!
//! **Fact.** One: `Fact::Item(ItemId, ItemEvent)`, which build task 1 adds
//! to [`crate::fact::Fact`] with its fold. An item is named by the event of
//! its first [`ItemEvent::Stated`]. Who stated each event is derived from
//! the record's author and the call that carried it ([`Stater`]), never
//! written in it, so it cannot be forged.
//!
//! **Prose is values.** Every word of prose in an item (a title, a why, a
//! note, his words as imported) is a [`ValueId`], never an inline string, so
//! a redaction reaches it. Inline strings are names only: a handle, a
//! source, a unit, the name of a kind of decision.
//!
//! **Derived, never stored.** A goal's standing and position
//! ([`crate::goal::Signals::standing`], [`crate::goal::position`]), its next
//! look ([`crate::goal::Position::look`]), the clashes that need settling
//! ([`crate::gate::Clash`]), the order over what needs Max
//! ([`crate::order::Order`]), how each guess scored once what it guessed is
//! known, and which items are stale because something they rest on was
//! replaced.
//!
//! **Until the join.** [`Thing`], [`Handle`], [`Party`], [`SayingId`] and
//! [`Span`] at the end of this module copy the shapes of the outside
//! model's types on branch `MC-staff-outside` (`crate::outside`,
//! `crate::words`), so that joining the branches deletes them here and
//! changes `use` lines, nothing else.
//!
//! Serves: the staff list's item envelope (one statement each; said, seen,
//! worked out or assumed; what it rests on; who may read it; replaced, not
//! edited); a wish kept as asked with the want behind it (2.1, 2.1.1); his
//! hedges kept (1.2.3); a remark told apart from a decision (1.3.3); the
//! harness's "facts and views only" and "each concept built once".

use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::gate::{Ask, Dispute, HandBack, Settlement};
use crate::goal::{Goal, Guess, Refusal, Value};
use crate::id::{EventId, ItemId, TaskId, Timestamp, ValueId};
use crate::ruling::Ruling;

/// One thing that happened to an item: the payload of `Fact::Item`.
///
/// **Concept.** The whole life of a statement in five events. The fold
/// (build task 1) parses each one where it enters and refuses, in band and
/// with the reason, an event that breaks these rules:
///
/// - Every event after the first names the version it follows (`prev`); a
///   stale `prev` is refused, so two agents restating one goal at once
///   cannot lose each other's change: the second sees the refusal and
///   restates on the new version. The brain is the one decider, so this is
///   a compare-and-set, not a lock.
/// - Nothing follows [`ItemEvent::Withdrawn`] or [`ItemEvent::Replaced`]:
///   to say it again is a new item, which may rest on the old one.
/// - An item's kind ([`Body`]'s variant) is fixed for its life.
/// - A goal's `serves` names only goals and values, and its `needs` only
///   goals; both stay acyclic.
/// - A version of an item that rests on his words keeps them: a goal's
///   `asked` cannot be dropped by a restatement.
/// - A [`Ruling`] is stated by Max, by a task citing his words that reached
///   that task ([`Known::Heard`]), or by an importer ([`Known::Imported`]);
///   an agent's own inference is never a ruling. How much of it acts before
///   he confirms is [`Ruling::acts`]. This is how his yes travels with a
///   relayed ask: the relayer passes the item, whose words the harness
///   quotes, not its own say-so.
/// - A stated performer (`Goal::by`) is never a task: an attempt names its
///   goal. An `Outside` performer, or a clock's holder, is a handle some
///   reading has named (the change board, by the change system that names it), never
///   any string: an event's description is a goal of its own.
/// - Every date rests on a reading, his words or an import line
///   ([`crate::goal::Date`]): there is no way to write one that does not.
/// - A guess's numbers are in range (`sure_percent` to 100, a month day 1
///   to 28), and a predicted answer is stated before his answer, by a task
///   other than the asker.
/// - An ask's default is refused where his tier for its stakes says wait.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemEvent {
    /// The whole current version. The first names the item.
    Stated(Box<Version>),
    /// Its stater takes it back: no longer meant, or a mistake. A withdrawn
    /// goal stands [`crate::ruling::DropWhy::Withdrawn`]. Refused for an
    /// item that rests on his words ([`Known::Said`], [`Known::Heard`],
    /// [`Known::Imported`]): those leave only by his ruling
    /// ([`Ruling::Retire`], [`Ruling::Drop`]), so no agent drops something
    /// he wants.
    Withdrawn { prev: EventId, why: ValueId },
    /// The same as another item, or merged into it: the duplicate found when
    /// two dictations name one thing. An item resting on his words is
    /// replaced only by one that cites the same words, so the merge keeps
    /// them. Lines and guesses that named it are read as naming `by`.
    Replaced {
        prev: EventId,
        by: ItemId,
        why: ValueId,
    },
    /// Whether a goal is met, as another task checked it ([`Check`]).
    Checked(Check),
    /// An act an attempt at this goal tried was refused outside: stated by
    /// code from the call's result or a transcript's reading, never by the
    /// attempt's say-so alone ([`Refusal`]).
    Refused(Refusal),
    /// An ask closed by something other than his press
    /// ([`crate::gate::Settlement`]).
    Settled(Settlement),
}

/// One version of an item: its statement, how it is known, and who may read
/// it.
///
/// **Concept.** The envelope every kind shares. Rich capture: a goal heard
/// in a dictation is stated at once with most of its fields empty, and
/// "unrefined" means exactly that it has nulls (Max, 2 Dec); refining it is
/// stating a fuller version.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    /// The event of the version this replaces; `None` for the first.
    pub prev: Option<EventId>,
    pub basis: Basis,
    pub readers: Circle,
    pub body: Body,
}

/// What an item says, by kind.
///
/// **Concept.** The kinds of statement intent needs. A rule, a fact, a
/// reaction and a person become more variants here when knowledge is built,
/// so an agent's brief can cite a goal and a rule the same way.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Body {
    Goal(Box<Goal>),
    Value(Value),
    Ruling(Ruling),
    Guess(Guess),
    Ask(Box<Ask>),
    HandBack(HandBack),
    Dispute(Dispute),
}

/// How a statement is known, and what it rests on.
///
/// **Concept.** Provenance as data, so a reader can tell what Max said from
/// what an agent assumed, and an item whose ground was replaced shows as
/// stale rather than as true.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Basis {
    pub known: Known,
    pub rests_on: Vec<Ground>,
}

/// How a statement came to be held.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Known {
    /// Max's own act: a press in his face, words he typed as the statement,
    /// or a read-back of a heard item that he confirmed, and how he did it.
    Said(How),
    /// A model took it from his words, which it cites ([`Ground::Words`]).
    /// A guess at what he meant until he confirms it: it shows as heard,
    /// with an undo, and only what can be undone acts before his read-back
    /// ([`Ruling::acts`], [`crate::gate::Settlement::Heard`]), so "don't
    /// merge" heard as "do merge" merges nothing. `hedged`: his words carry
    /// a hedge ("probably park X"); the hedge stays in the words cited, and
    /// a hedged statement is a remark until he confirms it: nothing of it
    /// acts (1.2.3, 1.3.3).
    Heard { how: How, hedged: bool },
    /// Read from an outside thing by code ([`Ground::Reading`]).
    Seen,
    /// Reasoned from other items, which it cites.
    WorkedOut,
    /// Taken without grounds, to be checked or replaced.
    Assumed,
    /// Brought in from a system the harness replaces
    /// ([`Ground::Imported`]): an agent's paraphrase of something he
    /// decided at `decided`, never his words. It acts as heard: only what
    /// can be undone acts before his read-back.
    Imported { decided: Timestamp },
}

impl Known {
    /// His own words as he saw them: the only basis on which a ruling or an
    /// answer lets something go ahead without a read-back.
    pub fn confirmed(&self) -> bool {
        matches!(self, Known::Said(how) if how.seen())
    }
}

/// How words of his reached the record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum How {
    /// A press in his face: a pill, a button.
    Pressed,
    /// Words he typed.
    Typed,
    /// Words he dictated and saw as text before they were sent.
    SeenDictation,
    /// Dictated words sent without his seeing them, or words from a source
    /// that does not say which: a Claude Code transcript.
    Unseen,
}

impl How {
    /// He saw the exact words.
    pub fn seen(&self) -> bool {
        !matches!(self, How::Unseen)
    }
}

/// One thing a statement rests on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ground {
    /// A range of Max's words, in one particular saying.
    Words(Span),
    /// A reading of an outside thing: what was seen, when, by the outside
    /// evidence model, cited by its event.
    Reading(EventId),
    /// A task's result.
    Result(TaskId),
    /// Another item.
    Item(ItemId),
    /// A record brought in from a system the harness replaces.
    Imported(Imported),
}

/// Where an imported record came from: the importer is idempotent by it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Imported {
    /// The source: `underview now.json`, `underview decisions.jsonl`.
    pub from: String,
    /// Its key there: `gta-mcp-ticket-intake/pr162`, a decision's `at`.
    pub key: String,
}

/// Who stated an event: derived by the fold from the record's author and
/// the call that carried it, never stated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Stater {
    Max,
    Task(TaskId),
    /// The brain's own code: an importer, a reader of outside things, the
    /// clock stating a recurring goal's next occurrence.
    Code,
}

/// Who may read an item, widening outward.
///
/// **Concept.** The domain is the brain: these are circles of people Max
/// works with. An agent reads what the circle its task works for may read;
/// assembly decides that, not this model. It is also what an exported page
/// for his boss may show (6.14).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Circle {
    /// Max alone.
    Own,
    /// His team.
    Team,
    /// The company.
    Org,
    /// Anyone.
    World,
}

/// Whether a goal is met, as checked by a task that did not attempt it.
///
/// **Concept.** "Done" observed, not declared. Where code can see it, a
/// reading settles it ([`crate::goal::Sight::Reading`]); where it cannot,
/// another task checks. What a task is asked decides what it does, so a
/// check is asked a different question from the work (12.7): `question` is
/// that question, and `of` the goal's version it checked against, so
/// anyone can see whether it only re-asked the brief. "Done means there is
/// something to look at" (5.3): `grounds` is never empty. The fold refuses
/// a check by a task that attempts the goal (AGENTS.md: no agent verifies
/// its own work).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    /// The goal's version checked: its `done_when` is what was checked.
    pub of: EventId,
    /// What the checker was asked.
    pub question: ValueId,
    pub met: bool,
    pub grounds: Vec<Ground>,
}

/// Something an outside source holds, by the source's name: a pull request,
/// a ticket, a change request, a session in another harness.
///
/// Copies `crate::outside::Thing` on `MC-staff-outside`, whose `source` is
/// a `Source` newtype; the join deletes this.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Thing {
    pub source: String,
    pub kind: String,
    pub name: String,
}

/// Someone as one source names them: `github.com/alex-example`.
///
/// Copies `crate::outside::Handle`; the join deletes this.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Handle {
    pub source: String,
    pub name: String,
}

/// Whose move: the one way to say who holds something.
///
/// Copies `crate::outside::Party` exactly; the join deletes this. A goal's
/// stated performer is [`crate::goal::By`], which maps onto it; `Task`,
/// `Time` and `Nobody` are positions, derived.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Party {
    Max,
    /// A task in the tree, whatever performs it: an agent, or code the
    /// harness runs as a task.
    Task(TaskId),
    /// A colleague, by their handle on the source that named them.
    Person(Handle),
    /// A team, a machine or an outside body some source names: the change board, CI,
    /// a vendor. Not an event: the fold refuses a handle no reading has
    /// named.
    Outside(Handle),
    /// Nobody's move until then: a date, an event's start, a window.
    Time(Timestamp),
    /// Nobody's move, with no end known.
    Nobody,
}

/// Which time Max said which words: the key of a saying.
///
/// Copies `crate::words::SayingId`; the join deletes this.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SayingId {
    pub at: Timestamp,
    /// What, exactly as said.
    pub words: ValueId,
}

/// A range of one saying of his: what an item points back to when it rests
/// on his words.
///
/// Copies `crate::words::Span`; the join deletes this.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Span {
    pub saying: SayingId,
    /// The text the range is in: the words as said, or a fix of them.
    pub version: ValueId,
    /// Byte offsets, on char boundaries.
    pub range: Range<u32>,
}
