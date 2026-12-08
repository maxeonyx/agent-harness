//! The order over everything that needs Max: made away from the
//! conversation, numbered, never renumbered within a day.
//!
//! **Concept.** The scheduler remakes the plan ([`Remake`]), away from his
//! conversation (6.8, 11.3): each morning before he arrives, at a planning
//! sitting he holds, and on a change (a piece finished or slipped, a
//! request arrived, an estimate was wrong, a goal changed, he came back:
//! 6.7.1). The brain gives each batch placed today that is his a number
//! ([`Ticket`]), dense from 1 each day and never reused, so number 4 is
//! number 4 all day. He sees the nine lowest open numbers; as he finishes,
//! 10, 11, 12 come into view (13.3). Above them, unnumbered and uncapped,
//! is the band: what other people wait on him for, and what he ruled
//! urgent today, aimed at zero (6.9.1).
//!
//! **Facts and weights.** His rulings apply at once
//! ([`crate::ruling::Ruling`]): urgent today goes in the band now. His
//! weights ("X matters more than Y") are guesses
//! ([`crate::goal::Quantity::is_weight`]) read at the next planning remake
//! only, so the order never argues with him mid-day. There is no hand
//! reorder: doing something out of order is just doing it (6.10). The
//! arithmetic is code over recorded inputs; every judgement in it is a
//! recorded guess.
//!
//! **Facts.** `Fact::Remake(Remake)`, and `Fact::Ticket(Ticket)` for each
//! number, in the same batch as the remake that placed it, so a remake
//! becomes current all at once or not at all (build task 3). [`Order`] is
//! derived. This replaces [`crate::attention::Ranking`].

use serde::{Deserialize, Serialize};

use crate::goal::Party;
use crate::id::{ItemId, Seq, TaskId};

/// At most this many numbers are shown.
pub const SHOWN: usize = 9;

/// The scheduler's plan for what needs Max, as one fact.
///
/// **Concept.** Each place carries its why. `moved` says in a sentence what
/// changed since the last remake, so he reads the difference, not the whole.
/// It is stated by the scheduler's task, read from the record's author.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Remake {
    pub sitting: Sitting,
    /// The brain's position the scheduler read: every guess before it was
    /// in view, every weight after it waits for the next planning remake.
    pub read: Seq,
    pub placed: Vec<Placed>,
    pub moved: String,
}

/// Which kind of remake.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Sitting {
    /// Reads every weight stated before it: each morning before he
    /// arrives, or a planning sitting he holds.
    Planning,
    /// On a change, mid-day: keeps the last planning remake's weights, and
    /// only adds numbers after the ones already issued today.
    Refit,
}

/// One batch's place in a remake, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placed {
    pub batch: Batch,
    pub window: Window,
    /// Why here: "blocks the most: #7 must merge before the change can be
    /// submitted for tomorrow's 10:00 release". Every remake also places
    /// the later and parked goals and says why each stayed (2.4).
    pub why: String,
}

/// When a placed batch is to be done.
///
/// **Concept.** Admission. A goal is started only once placed `Today` or
/// `Next` (where work is admitted, 8.6's rewrite); at the limit of a
/// scarce thing, the scheduler asks him to park something before something
/// new starts (2.6.2). Both are the scheduler's policy over this; which one
/// he wants is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Window {
    Today,
    Next,
    Later,
}

/// What one number covers: similar work done in one go (13.4).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Batch {
    /// One goal.
    One(ItemId),
    /// Every ask one agent has open: answered as one block.
    Asker(TaskId),
    /// His steps under one goal.
    Under(ItemId),
}

/// A number for a batch, for the day.
///
/// **Concept.** Stated by the brain, the one decider: in the batch of the
/// remake that placed it `Today`, or later in the day when a placed batch
/// becomes his. The fold refuses a number that is not the day's next, so
/// numbers are dense, never reused and never renumbered. A ticket is open
/// while any goal in its batch is held by Max and not in the band; it
/// closes by itself when they are done or move to someone else, and opens
/// again with the same number if one comes back that day. None is issued
/// while he is away.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ticket {
    pub day: Day,
    pub number: u16,
    pub batch: Batch,
}

/// A date in Max's zone, stated in the fact so the fold needs no zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Day {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

/// What needs Max now: derived from today's open tickets, the band and the
/// latest remake.
///
/// **Concept.** What the face draws as his list: the band first, then the
/// numbers in order, then how many more are open.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Order {
    /// Goals held by Max that another person waits on (a promise to them,
    /// or a goal they hold that needs it, directly or through goals waiting
    /// on it), and goals he ruled urgent today. Unnumbered and uncapped.
    pub band: Vec<Line>,
    /// The nine lowest open numbers, lowest first: the number is the place.
    pub numbered: Vec<Numbered>,
    /// How many more numbers are open beyond them.
    pub beyond: usize,
}

/// One line of the order: a batch and what it holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub batch: Batch,
    /// Its goals held by Max.
    pub goals: Vec<ItemId>,
    /// The latest remake's why for it; `None` until a remake places it.
    pub why: Option<String>,
    /// Who else waits on it.
    pub waiting: Vec<Party>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Numbered {
    pub number: u16,
    pub line: Line,
}

impl Order {
    /// The order from the band and today's open tickets, in any order.
    pub fn new(band: Vec<Line>, mut open: Vec<Numbered>) -> Order {
        open.sort_by_key(|numbered| numbered.number);
        let beyond = open.len().saturating_sub(SHOWN);
        open.truncate(SHOWN);
        Order {
            band,
            numbered: open,
            beyond,
        }
    }
}
