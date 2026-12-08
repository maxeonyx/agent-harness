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
//! **Who waits.** [`waited_on`] says it: a goal of his is in the band when
//! a goal a named other party performs (a person, an outside body, or a
//! clock somebody else holds: the change board at 11:00, a change window) needs it,
//! directly or through any chain of open goals, and a remake has placed it.
//! A date on a goal of his own, with nobody holding it, puts nothing in the
//! band: it is an input to the numbers (a thing with a time today takes the
//! first numbers).
//!
//! **Band order.** A date someone else holds that is still to come and
//! within the horizon, soonest first; then how long they have waited
//! (`waiting_since`, from evidence), longest first; then lines whose wait
//! has no evidence, last, listed for the planner. A date that has passed
//! does not sort first for ever: it is a clash
//! ([`crate::gate::Clash::Passed`]) and the line orders by its wait.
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

use std::collections::{BTreeMap, BTreeSet};

use crate::goal::By;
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
    /// Since when they have waited, by evidence; `None`: nothing shows it.
    pub since: Option<Timestamp>,
}

/// One goal as [`waited_on`] reads it: the fold builds these from items,
/// readings and positions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub by: Option<By>,
    pub needs: Vec<ItemId>,
    /// Not met, parked or dropped. A clock that has passed is met.
    pub open: bool,
    /// Its position is `Held(Max)`.
    pub his: bool,
    /// Its `due`, or its clock's time.
    pub due: Option<Timestamp>,
    pub waiting_since: Option<Timestamp>,
}

/// A goal of his that someone else waits on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waited {
    /// Who waits: each waiting goal's performer, or its clock's holder.
    pub waiting: Vec<Party>,
    /// The soonest date among the waiting goals.
    pub due: Option<Timestamp>,
    /// The earliest evidence of a wait among them.
    pub since: Option<Timestamp>,
    /// The longest chain found, from the waiting goal to his: the why a
    /// band line shows ("Pat approves the change ← submit the change ← #7").
    pub via: Vec<ItemId>,
}

/// Which goals of his someone else waits on, and who, through any chain of
/// open needs. Build task 3 calls this from the fold; [`Order::new`] orders
/// its lines.
pub fn waited_on(nodes: &BTreeMap<ItemId, Node>) -> BTreeMap<ItemId, Waited> {
    let mut band: BTreeMap<ItemId, Waited> = BTreeMap::new();
    for (start, node) in nodes {
        let Some(by) = node
            .by
            .as_ref()
            .filter(|by| node.open && by.is_someone_else())
        else {
            continue;
        };
        let who = match by {
            By::Clock(clock) => clock.holder.clone().map(Party::Outside),
            other => other.party(),
        };
        let mut seen = BTreeSet::new();
        let mut stack: Vec<(ItemId, Vec<ItemId>)> = node
            .needs
            .iter()
            .map(|need| (*need, vec![*start, *need]))
            .collect();
        while let Some((at, path)) = stack.pop() {
            let Some(need) = nodes.get(&at).filter(|need| need.open) else {
                continue;
            };
            if !seen.insert(at) {
                continue;
            }
            if need.his {
                let line = band.entry(at).or_insert_with(|| Waited {
                    waiting: Vec::new(),
                    due: None,
                    since: None,
                    via: Vec::new(),
                });
                if let Some(who) = &who {
                    if !line.waiting.contains(who) {
                        line.waiting.push(who.clone());
                    }
                }
                line.due = earliest(line.due, node.due);
                line.since = earliest(line.since, node.waiting_since);
                if path.len() > line.via.len() {
                    line.via = path.clone();
                }
            }
            for next in &need.needs {
                let mut longer = path.clone();
                longer.push(*next);
                stack.push((*next, longer));
            }
        }
    }
    band
}

fn earliest(a: Option<Timestamp>, b: Option<Timestamp>) -> Option<Timestamp> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Numbered {
    pub number: u16,
    pub line: Line,
}

impl Order {
    /// The order from the band's lines, now, the horizon and the cut,
    /// today's open tickets and the choices, each in any order.
    pub fn new(
        quiet: bool,
        mut band: Vec<Line>,
        (now, horizon): (Timestamp, Timestamp),
        cut: usize,
        mut open: Vec<Numbered>,
        choices: Vec<ItemId>,
    ) -> Order {
        band.sort_by_key(|line| {
            let due = line.due.filter(|due| *due > now && *due <= horizon);
            (due.is_none(), due, line.since.is_none(), line.since)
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
