//! The order over everything that needs Max: made away from the
//! conversation, numbered, never renumbered within a day.
//!
//! **Concept.** The scheduler remakes the plan ([`Remake`]), away from his
//! conversation (6.8, 11.3): each morning before he arrives, at a planning
//! sitting he holds, and on a change (a piece finished or slipped, a
//! request arrived, an estimate was wrong, a goal changed, he came back:
//! 6.7.1). A request someone adds gets its place this way, from the refit
//! its arrival starts (1.6.1). The brain gives each of today's batches of
//! his a number ([`Ticket`]), dense from 1 each day and never reused, so
//! number 4 is number 4 all day. He sees the nine lowest open numbers; as
//! he finishes, 10, 11, 12 come into view (13.3). Above them, unnumbered,
//! is the band: what other people wait on him for, and what he ruled
//! urgent today, aimed at zero (6.9.1), with a cut line past which each
//! comes as a choice.
//!
//! **Who waits.** A goal of his is in the band when a goal another party
//! performs (a person, an outside party, or a clock nobody is named for)
//! needs it, directly or through any chain of goals waiting on it, and a
//! remake has placed it. "Performs" is the performer of the next step
//! ([`crate::goal::Goal::by`]), not the position: a goal with an open need
//! is always waiting, so position would never let a chain count. An outside
//! party with a time (the change board at 11:00) counts: it is someone else's clock.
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

use crate::id::{ItemId, Seq, Timestamp, ValueId};
use crate::item::Party;

/// At most this many numbers are shown.
pub const SHOWN: usize = 9;

/// The scheduler's change to the plan, as one fact.
///
/// **Concept.** It records only what moved, each with why; why a goal
/// stayed where it was is put together when someone asks, not written on
/// every remake ("sounds like building up noise", 2.4.1). Where every goal
/// stands is the fold of all remakes. Stated by the scheduler's task, read
/// from the record's author.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Remake {
    pub sitting: Sitting,
    /// The day it plans, in his zone: what "today" means for its tickets
    /// and for urgent rulings, so the fold needs no zone.
    pub day: Day,
    /// The brain's position the scheduler read: every guess before it was
    /// in view, every weight after it waits for the next planning remake.
    pub read: Seq,
    /// The goals whose window changed, each with why.
    pub moved: Vec<Placed>,
    /// Today's batches of his to be numbered, in order: a refit lists only
    /// new ones, numbered after the day's last.
    pub number: Vec<Batch>,
    /// What changed, in a sentence or two, so he reads the difference.
    pub summary: ValueId,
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

/// One goal's new window, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placed {
    pub goal: ItemId,
    pub window: Window,
    /// "Blocks the most: #7 must merge before the change can be submitted
    /// for Wednesday's 10:00 release."
    pub why: ValueId,
}

/// When a goal is to be done.
///
/// **Concept.** Admission. Two policies use it, and which he wants is open:
/// work is started only once placed `Today` or `Next` (the unanswered
/// rewrite of 8.6), or, at the limit of a scarce thing, something is parked
/// before something new starts (his yes to 2.6.2), which the scheduler
/// raises as an ask with no default, since it trades goals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Window {
    Today,
    Next,
    Later,
}

/// Similar work done in one go, under one number (13.4: "it's about
/// batching similar work").
///
/// **Concept.** Open: the scheduler groups what is alike (one agent's
/// questions, his steps under one goal, five assignments for Alex, the
/// reviews that spoke for him while he was away) and names the group.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Batch {
    pub title: ValueId,
    pub goals: Vec<ItemId>,
}

/// A number for a batch, for the day.
///
/// **Concept.** Stated by the brain, the one decider: in the batch of the
/// remake that numbered it, or later in the day when a placed batch
/// becomes his. The fold refuses a number that is not the day's next, so
/// numbers are dense, never reused and never renumbered; a ticket stated
/// again with the same day and number may only add goals. It is open while
/// any goal in it is held by Max and not in the band; it closes by itself
/// when they are done or move to someone else, and opens again with the
/// same number if one comes back that day. None is issued while he is
/// away.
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

/// What a thing he has held too long, or a request past the band's cut,
/// comes back as: one choice, answered in a press.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Disposal {
    /// Do it: it takes a number.
    Do,
    /// Hand it on: to an agent, or to the person who should do it.
    HandOn,
    /// Give a date: to the person waiting, or to himself as a not-before.
    Date,
    /// Decline or drop it, with why; whoever waits is told.
    Decline,
}

/// What needs Max now: derived from the remakes, today's open tickets and
/// who waits.
///
/// **Concept.** What the face draws as his list: the band first, then the
/// numbers in order, then how many more are open, then the choices.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Order {
    /// He ruled he is in a meeting or away: the list is there when he
    /// looks, and nothing is pushed.
    pub quiet: bool,
    /// What others wait on him for, and what he ruled urgent today, up to
    /// the cut: soonest date first, then longest waiting. A date beyond the
    /// horizon (policy) orders as none, so a certificate due in seven weeks
    /// does not go in front of a reply someone has waited on for a month.
    pub band: Vec<Line>,
    /// The band past its cut (a limit policy sets): each comes as the
    /// choice of decline, hand on or give a date.
    pub past_cut: Vec<Line>,
    /// The nine lowest open numbers, lowest first: the number is the place.
    pub numbered: Vec<Numbered>,
    /// How many more numbers are open beyond them.
    pub beyond: usize,
    /// Goals he has held past the limit: each comes as one choice
    /// ([`Disposal`]).
    pub choices: Vec<ItemId>,
}

/// One line of the band or the numbers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub title: ValueId,
    /// Its goals held by Max.
    pub goals: Vec<ItemId>,
    /// The latest remake's why for it.
    pub why: Option<ValueId>,
    /// Who waits on it: the performers of the goals that need it.
    pub waiting: Vec<Party>,
    /// The soonest date they hold: a `due` or a clock.
    pub due: Option<Timestamp>,
    /// Since when they have waited.
    pub since: Timestamp,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Numbered {
    pub number: u16,
    pub line: Line,
}

impl Order {
    /// The order from the band's lines, the horizon and the cut, today's
    /// open tickets and the choices, each in any order.
    pub fn new(
        quiet: bool,
        mut band: Vec<Line>,
        horizon: Timestamp,
        cut: usize,
        mut open: Vec<Numbered>,
        choices: Vec<ItemId>,
    ) -> Order {
        band.sort_by_key(|line| {
            let due = line.due.filter(|due| *due <= horizon);
            (due.is_none(), due, line.since)
        });
        let past_cut = band.split_off(cut.min(band.len()));
        open.sort_by_key(|numbered| numbered.number);
        let beyond = open.len().saturating_sub(SHOWN);
        open.truncate(SHOWN);
        Order {
            quiet,
            band,
            past_cut,
            numbered: open,
            beyond,
            choices,
        }
    }
}
