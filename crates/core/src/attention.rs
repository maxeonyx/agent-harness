//! Max's attention: what he owes, the order it is in, and the one thing he
//! has taken up.
//!
//! **Concept.** What he owes is not stored. It is derived
//! ([`crate::state::State::owed`]) from facts that exist for other reasons:
//! each outside thing whose newest reading says it is his move (a review
//! requested of him by name, his own pull request approved and ready to
//! merge, an item a tracker assigns him), and each chat owing him a word
//! ([`crate::task::Task::owed_since`]). Each carries its check: a thing
//! leaves when a reading says it is no longer his move, whoever moved it, and
//! a chat when his words reach it. Nothing leaves by silence: a thing whose
//! source cannot be read stays, aged ([`crate::outside::Stale`]).
//!
//! A thing one source names on another's behalf (a tracker's item about a
//! pull request, [`crate::outside::Says::about`]) is that other thing, so
//! it is owed once, and the other source's own reading decides it once
//! the harness holds one.
//!
//! **The order** is computed by code from readings and from what he
//! himself stated of his goals ([`Place`]). Design rows 1 (a production
//! issue) and 3 (a dated promise at its latest start) are not built:
//! nothing yet states either.
//!
//! **Proposals.** Only the world and he move his list. An agent knows
//! structure (this pull request waits on that one; this sentence of his
//! orders his goals), so it offers it as a [`Proposal`]: recorded, shown
//! to him as an agent's with the words it rests on, and of no effect on
//! his goals, his order or whether a line is ready until he accepts it
//! by stating the same fact himself. His goals, their order, what serves
//! them and what waits on what are stated by him alone.
//!
//! **Taking.** He takes one owed thing at a time ([`Took`]); a new take
//! ends the last, so two faces taking at once are decided by the order
//! the brain includes them, and the other face shows the move. He can say
//! he did it ([`Finished`]): until a reading confirms it, the thing waits
//! as said-done, never as gone. When the thing he took leaves underneath
//! him, it stays taken, shown with how it left ([`LeftLine`]), until he takes
//! the next.
//!
//! **Gone from its source** is never done: a thing its source no longer
//! shows keeps its line, marked since when ([`crate::outside::Unread`]),
//! in the last row unless someone waits on it, and leaves only when he
//! says it is done ([`Finished`]): where nothing can be read, his word is
//! its check.
//!
//! Serves: plan invariants I6 (every ask carries a check read by code), I9
//! (his order from facts and his goal order alone), I10 (at most one thing
//! taken).

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

pub use crate::id::GoalId;
use crate::id::{DeliveryId, EventId, TaskId, Timestamp};
use crate::outside::{Handle, Known, Thing};

/// One thing Max owes: an outside thing, a reply to a chat, or a piece of
/// something he said that his box put on his list ([`crate::cut::To::Kept`]).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Owed {
    Thing(Thing),
    Reply(TaskId),
    Piece(EventId),
}

/// A chat's reply, in text: `reply:<task id>`; a piece, `piece:<cut's
/// event>`. An outside thing is its own text, `<source>/<kind>:<name>`.
const REPLY: &str = "reply:";
const PIECE: &str = "piece:";

impl fmt::Display for Owed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Owed::Thing(thing) => thing.fmt(f),
            Owed::Reply(task) => write!(f, "{REPLY}{task}"),
            Owed::Piece(cut) => write!(f, "{PIECE}{cut}"),
        }
    }
}

impl FromStr for Owed {
    type Err = String;

    fn from_str(s: &str) -> Result<Owed, String> {
        if let Some(cut) = s.strip_prefix(PIECE) {
            return cut.parse().map(Owed::Piece).map_err(|e| e.to_string());
        }
        match s.strip_prefix(REPLY) {
            Some(task) => task.parse().map(Owed::Reply).map_err(|e| e.to_string()),
            None => s
                .parse()
                .map(Owed::Thing)
                .map_err(|e: crate::outside::ParseThing| e.to_string()),
        }
    }
}

/// Max took this up: it is the one thing in front of him.
///
/// **Fact.** Stated only from his face. Refused unless he owes it when the
/// brain takes it in. A newer one ends the one before.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Took {
    pub owed: Owed,
}

/// Max says he did this outside thing.
///
/// **Fact.** Stated only from his face, for a thing he owes. Ends his take
/// of it. It does not end what he owes: the reading does, so the thing
/// waits as said-done ("you said done; the source still says it is
/// yours") until a reading moves it on. A reading after it that makes the
/// thing his again (a new review request) brings it back. A live chat
/// cannot be finished this way: his words are its check. A chat that
/// stopped mid-conversation ([`Line::stopped`]) has no check left but him,
/// so this dismisses it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finished {
    pub owed: Owed,
}

/// Something Max is working towards, or a value he holds.
///
/// **Fact.** The newest per id holds. Stated by Max alone; an agent
/// proposes one ([`Proposal`]). Values are kept apart: they shape the work
/// but take no place in the order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Goal {
    /// Minted by the event that first states it.
    pub id: GoalId,
    pub name: String,
    pub kind: Aim,
    pub dropped: bool,
}

/// Whether a [`Goal`] is something to reach or something to hold to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Aim {
    Goal,
    Value,
}

/// Max's goals, most important first.
///
/// **Fact.** The newest holds. Stated by Max alone; an agent that heard
/// him say an order proposes it, citing his words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoalOrder {
    pub order: Vec<GoalId>,
}

/// Which goal an owed thing serves, or none.
///
/// **Fact.** The newest per owed thing holds. Stated by Max alone; a
/// placement only says what the thing is for, and its place follows from
/// his goal order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Serves {
    pub owed: Owed,
    pub goal: Option<GoalId>,
}

/// One owed thing cannot be done before another is.
///
/// **Fact.** The newest per pair holds; `holds: false` removes the edge.
/// Stated by Max alone. Refused if it would close a cycle. While `on` is
/// not done, the dependant is not ready, and `on` takes the place of the
/// best placed thing waiting on it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Needs {
    pub owed: Owed,
    pub on: Owed,
    pub holds: bool,
}

/// What an agent offers Max about his goals and what serves them, for him
/// to accept or decline.
///
/// **Fact.** Stated by the brain for the agent's call, naming the agent
/// (`by`) and, where it rests on something he said, the delivery of his
/// words to that agent (`words`), which his page quotes beside it. An
/// order of his goals must cite his words. It changes nothing he sees but
/// itself: he accepts it by stating its [`Plan`] as his own fact, and
/// declines it with [`Fact::Declined`](crate::fact::Fact::Declined), which
/// declines every open proposal of that plan and never fails. An agent's
/// newer proposal about the same thing (the same goal, his order, one
/// owed thing's goal, one pair's wait) replaces its own older one, which
/// stays listed for a day as replaced; another agent's stands beside it.
/// One about a thing he no longer owes is listed as such ([`Became`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proposal {
    pub by: TaskId,
    pub words: Option<DeliveryId>,
    pub plan: Plan,
}

/// One fact of his plan: what a [`Proposal`] offers, and what he states to
/// accept it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Plan {
    Goal(Goal),
    GoalOrder(GoalOrder),
    Serves(Serves),
    Needs(Needs),
}

/// What a [`Plan`] is about: an agent's newer proposal about the same
/// replaces its older one.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Subject {
    Goal(GoalId),
    Order,
    Serves(Owed),
    Needs(Owed, Owed),
}

impl Plan {
    pub fn subject(&self) -> Subject {
        match self {
            Plan::Goal(goal) => Subject::Goal(goal.id),
            Plan::GoalOrder(_) => Subject::Order,
            Plan::Serves(serves) => Subject::Serves(serves.owed.clone()),
            Plan::Needs(needs) => Subject::Needs(needs.owed.clone(), needs.on.clone()),
        }
    }
}

/// Where a line stands in the order: rows first, then oldest first within
/// a row, then by what it is, so the same facts give the same order in
/// whatever order they arrived.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Place {
    /// A person is blocked on him by name: unblocking his team comes
    /// first. An agent waiting is not a person waiting.
    Person,
    /// It serves the goal at this position of his goal order (the highest
    /// one, if several).
    Goal(u32),
    /// No goal of his order is known to need it.
    Unplaced,
}

/// One owed thing, as the order lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Line {
    pub owed: Owed,
    pub title: String,
    pub place: Place,
    /// When it became his: the source's time for the current move where it
    /// gives one, else when the source last changed it, else when the brain
    /// first read it; for a chat, when it began waiting on him. A reader of
    /// files agents write (underview's) states neither time, so no agent can
    /// age a line to move it up.
    pub entered: Timestamp,
    /// The people blocked on him for it.
    pub waits: Vec<Handle>,
    /// What the source says now, with its age: `None` for a chat.
    pub known: Option<Known>,
    /// He said it was done then, after it became his, and no reading has
    /// moved it on since.
    pub said_done: Option<Timestamp>,
    /// What it waits on that is not done yet. Empty when it is ready.
    pub needs: Vec<Owed>,
    /// The goal it serves, if placed.
    pub serves: Option<GoalId>,
    /// For a chat: when it stopped (failed, or stopped by its owner) while
    /// it and he were mid-conversation. It stays until he dismisses it
    /// ([`Finished`]) or the chat is live again.
    pub stopped: Option<Timestamp>,
    /// He let it go while its source could not read it, and the source has
    /// read it again since this time: owed again, not done.
    pub back: Option<Timestamp>,
}

impl Line {
    /// Whether it can be done now: nothing it needs is open, and he has not
    /// said it is done.
    pub fn ready(&self) -> bool {
        self.needs.is_empty() && self.said_done.is_none()
    }

    /// Its key in the order.
    pub fn key(&self) -> (Place, Timestamp, &Owed) {
        (self.place, self.entered, &self.owed)
    }
}

/// Everything Max owes now, in order, what left it in the last day, and
/// what he has taken.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Owing {
    /// In order; the ready ones are his to do, the rest wait.
    pub lines: Vec<Line>,
    /// What left his list in the last day, by a reading or by his word,
    /// newest first.
    pub left: Vec<LeftLine>,
    /// What he has taken, while it is a line or has just left: one that
    /// left underneath him stays taken, so his page says how and by whom,
    /// until he takes the next. No code takes for him.
    pub taken: Option<Owed>,
    /// Whether his goal order has been stated.
    pub ordered: bool,
}

/// A line that left what Max owes: a reading took it off (merged,
/// closed, someone else's move now), and its newest reading, with who put
/// it there ([`crate::outside::Says::ended_by`]), is how; or his own word
/// did, where nothing else could check it (`let_go`: he let a gone or
/// unreadable thing go, or dismissed a stopped chat), and
/// [`Fact::Retracted`](crate::fact::Fact::Retracted) puts it back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LeftLine {
    pub owed: Owed,
    pub title: String,
    /// When it left, on the brain's record.
    pub at: Timestamp,
    /// What its source says, for a thing.
    pub known: Option<Known>,
    pub let_go: bool,
}

/// What became of a proposal he did not decide: still open, replaced by
/// its agent's newer one, or about a thing he no longer owes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Became {
    /// Its agent replaced it with a newer proposal about the same thing.
    Replaced(Timestamp),
    /// It is about a thing he no longer owes.
    NotOwed,
}

/// A proposal as his page lists it: open (`became` is `None`), or one step
/// down with what became of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offered<'a> {
    pub proposal: &'a Proposal,
    pub at: Timestamp,
    pub became: Option<Became>,
}

impl Owing {
    pub fn get(&self, owed: &Owed) -> Option<&Line> {
        self.lines.iter().find(|l| &l.owed == owed)
    }
}
