//! Max's intent as items: every goal, value, ruling of his, guess and ask is
//! one item, a short statement that says how it is known and what it rests
//! on.
//!
//! **Concept.** What Max wants lives beside what runs, not inside it. A task
//! is one attempt at a goal ([`crate::goal::Goal`]): the goal was there
//! before the task and outlives it, a goal can be attempted many times, and
//! a goal that is later or parked has no task at all. So intent is a graph
//! of items, not a second task tree. Each item is replaced, never edited
//! ([`ItemEvent::Stated`] carries the whole new version), so what any reader
//! was shown can always be found again. One envelope ([`Version`]) carries
//! five kinds today ([`Body`]); knowledge (a rule, a fact, a reaction, a
//! person) joins later as more kinds of the same envelope, read by the same
//! fold, never as a second store.
//!
//! **Fact.** One: `Fact::Item(ItemId, ItemEvent)`, which build task 1 adds
//! to [`crate::fact::Fact`] with its fold. An item is named by the event of
//! its first [`ItemEvent::Stated`]. Who stated each event is derived from
//! the record's author and the call that carried it ([`Stater`]), never
//! written in it, so it cannot be forged.
//!
//! **Derived, never stored.** A goal's standing and position
//! ([`crate::goal::Signals::standing`], [`crate::goal::position`]), the
//! order over what needs Max ([`crate::order::Order`]), how each guess
//! scored once what it guessed is known, and which items are stale because
//! something they rest on was replaced.
//!
//! Serves: the staff list's item envelope (one statement each; said, seen,
//! worked out or assumed; what it rests on; who may read it; replaced, not
//! edited); a wish kept as asked with the want behind it (2.1, 2.1.1); the
//! harness's "facts and views only" and "each concept built once".

use serde::{Deserialize, Serialize};

use crate::gate::{Ask, Settlement};
use crate::goal::{Goal, Guess, Value};
use crate::id::{EventId, ItemId, TaskId, ValueId};
use crate::ruling::Ruling;

/// One thing that happened to an item: the payload of `Fact::Item`.
///
/// **Concept.** The whole life of a statement in five events. The fold
/// (build task 1) refuses in band, with the reason, an event that breaks
/// these rules:
///
/// - A later version names the version it replaces ([`Version::prev`]); a
///   stale `prev` is refused, so two agents restating one goal at once
///   cannot lose each other's change: the second sees the refusal and
///   restates on the new version. The brain is the one decider, so this is
///   a compare-and-set, not a lock.
/// - An item's kind ([`Body`]'s variant) is fixed for its life.
/// - A goal's `serves` and `needs` stay acyclic.
/// - A version of an item that rests on his words keeps them: a goal's
///   `asked` cannot be dropped by a restatement.
/// - A [`Ruling`] is stated only by Max, or by a task citing his words that
///   reached that task ([`Known::Heard`]); an agent's own inference is never
///   a ruling. This is how his yes travels with a relayed ask: the relayer
///   passes the item, whose words the harness quotes, not its own say-so.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemEvent {
    /// The whole current version. The first names the item.
    Stated(Box<Version>),
    /// Its stater takes it back: no longer meant, or a mistake. A withdrawn
    /// goal stands [`crate::ruling::DropWhy::Withdrawn`]. Refused for an
    /// item that rests on his words ([`Known::Said`], [`Known::Heard`]):
    /// those leave only by his ruling, so no agent drops something he wants.
    Withdrawn { why: String },
    /// The same as another item, or merged into it: the duplicate found when
    /// two dictations name one thing. An item resting on his words is
    /// replaced only by one that cites the same words, so the merge keeps
    /// them. Lines and guesses that named it are read as naming `by`.
    Replaced { by: ItemId, why: String },
    /// A task other than its stater, and not one of its attempts, checked
    /// whether a goal is met. Refused otherwise: no agent verifies its own
    /// work (AGENTS.md).
    Checked(Check),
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
    Goal(Goal),
    Value(Value),
    Ruling(Ruling),
    Guess(Guess),
    Ask(Ask),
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
    /// Max's own act: stated in his face, or a read-back of a heard item
    /// that he confirmed.
    Said,
    /// A model took it from his words, which it cites ([`Ground::Words`]).
    /// A guess at what he meant until he confirms it: it shows as heard,
    /// with an undo, and a ruling that lets an agent do something new waits
    /// for his read-back ([`crate::ruling::Ruling::grants`]), so "don't
    /// merge" heard as "do merge" does nothing.
    Heard,
    /// Read from an outside thing by code ([`Ground::Reading`]).
    Seen,
    /// Reasoned from other items, which it cites.
    WorkedOut,
    /// Taken without grounds, to be checked or replaced.
    Assumed,
}

/// One thing a statement rests on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ground {
    /// Max's words.
    Words(Words),
    /// A reading of an outside thing: what was seen, when, by the outside
    /// evidence model (branch `MC-staff-outside`), cited by its event.
    Reading(EventId),
    /// A task's result.
    Result(TaskId),
    /// Another item.
    Item(ItemId),
    /// A record brought in from a system the harness replaces.
    Imported(Imported),
}

/// A range of Max's words: a value [`crate::state::State::said`] knows as
/// his, and where in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Words {
    pub text: ValueId,
    /// `None`: all of it.
    pub span: Option<Span>,
}

/// A byte range of a value's text, start inclusive, end exclusive, on
/// character boundaries. Parsed where it enters: the fold refuses a span
/// outside its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

/// Where an imported record came from: the importer is idempotent by it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Imported {
    /// The source: `underview now.json`, `underview decisions.jsonl`.
    pub from: String,
    /// Its key there: `gta-mcp-ticket-intake/pr162`.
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
/// assembly decides that, not this model. Outward is also how far an act
/// reaches ([`crate::ruling::Stake::Outward`]).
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
/// another task checks against the goal's `done_when` and cites what it
/// saw.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    pub met: bool,
    pub grounds: Vec<Ground>,
}
