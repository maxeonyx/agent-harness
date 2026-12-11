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
//! **What won't fit.** Every person waiting on him by name holds a date on
//! him. [`crate::state::State::owed`] runs the forecast
//! ([`harness_forecast`]) over the readings, his review history in them,
//! his time away ([`Away`]) and what he told each person ([`Told`]), and
//! when anyone needs telling, owes one line: [`Owed::Tell`], a person
//! waiting, so in the first row, holding everyone in it. Telling a person
//! takes them out of it, and so does a reading that ends their wait; the
//! line leaves when nobody is left. Nothing of it is stored: it is
//! derived on each read of what he owes.
//!
//! Serves: plan invariants I6 (every ask carries a check read by code), I9
//! (his order from facts and his goal order alone), I10 (at most one thing
//! taken), I13 (no date without a passing replay), I14 (every promise at
//! risk has a line or a date told), I15 (the forecast a function of the
//! record).

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

pub use crate::id::GoalId;
use crate::id::{DeliveryId, TaskId, Timestamp};
use crate::outside::{Handle, Known, Thing};
pub use harness_forecast::Forecast;
pub use harness_forecast::clock::Day;

/// One thing Max owes: telling people what won't fit, an outside thing, or
/// a reply to a chat.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Owed {
    /// Telling each person the forecast says needs telling ([`Tell`]).
    /// First, so of lines that entered together it comes first.
    Tell,
    Thing(Thing),
    Reply(TaskId),
}

/// A chat's reply, in text: `reply:<task id>`. An outside thing is its own
/// text, `<source>/<kind>:<name>`, and telling people is `tell`.
const REPLY: &str = "reply:";
const TELL: &str = "tell";

impl fmt::Display for Owed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Owed::Tell => f.write_str(TELL),
            Owed::Thing(thing) => thing.fmt(f),
            Owed::Reply(task) => write!(f, "{REPLY}{task}"),
        }
    }
}

impl FromStr for Owed {
    type Err = String;

    fn from_str(s: &str) -> Result<Owed, String> {
        if s == TELL {
            return Ok(Owed::Tell);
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

/// Max is away, or everyone is (a public holiday), from `from` until
/// `back`, the day he is back.
///
/// **Fact.** The newest per span and `off` holds; `holds: false` takes it
/// back. Stated by Max alone; an agent that heard him say it proposes it,
/// citing his words. Never refused: a span that is not one is shown set
/// aside by the forecast. Days are his own calendar's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Away {
    pub from: Day,
    pub back: Day,
    pub off: Off,
    pub holds: bool,
}

/// Who is off on an [`Away`]'s days.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Off {
    /// Max: not his working days, and the people waiting still count them.
    Max,
    /// Everyone: a public holiday, counted by nobody.
    Everyone,
}

/// Max told `person`, who waits on him for `thing`, the date he gave them
/// (`date`), or, with none, that he cannot give a date yet. When he told
/// them is the record's own time.
///
/// **Fact.** Stated by Max alone, from his face or by accepting an
/// agent's proposal citing his words. Never refused: what he told is kept
/// as he gave it, a date already over or inside his leave included, and
/// the forecast decides where it applies and shows it back. The newest per
/// thing and handle stands. It holds for the wait it names and that wait
/// asked again, never for a wait that began after it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Told {
    pub thing: Thing,
    pub person: Handle,
    pub date: Option<Day>,
    /// When the wait he told it for began, as the reading he saw gave it;
    /// `None` (an agent's proposal): the wait current when he told them.
    pub wait: Option<Timestamp>,
    /// The sentence he sent, as it was shown to him when he pressed.
    pub words: Option<String>,
}

/// The zone Max lives in, as the brain's machine keeps it: each
/// `(from, UTC offset)` in milliseconds, in order. His working days and
/// the dates he is told are days in it.
///
/// **Fact.** Stated by the brain at launch, when it differs from the last:
/// an observation of the machine, so what the record says of days does not
/// depend on where it is folded. Never refused: a malformed zone is the
/// forecast's error, shown on its line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Zone {
    pub offsets: Vec<(i64, i64)>,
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
    Away(Away),
    Told(Told),
}

/// What a [`Plan`] is about: an agent's newer proposal about the same
/// replaces its older one.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Subject {
    Goal(GoalId),
    Order,
    Serves(Owed),
    Needs(Owed, Owed),
    Away(Day, Day, Off),
    Told(Thing, Handle),
}

impl Plan {
    pub fn subject(&self) -> Subject {
        match self {
            Plan::Goal(goal) => Subject::Goal(goal.id),
            Plan::GoalOrder(_) => Subject::Order,
            Plan::Serves(serves) => Subject::Serves(serves.owed.clone()),
            Plan::Needs(needs) => Subject::Needs(needs.owed.clone(), needs.on.clone()),
            Plan::Away(away) => Subject::Away(away.from, away.back, away.off),
            Plan::Told(told) => Subject::Told(told.thing.clone(), told.person.clone()),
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
    /// The soonest date anyone waiting expects it by, as the forecast
    /// computes it ([`crate::state::State::owed`]), or that of what waits on
    /// it: the first row's order, so the order he works in and the telling
    /// of what won't fit agree. `None` where no date is known.
    pub by: Option<Timestamp>,
}

impl Line {
    /// Whether it can be done now: nothing it needs is open, and he has not
    /// said it is done.
    pub fn ready(&self) -> bool {
        self.needs.is_empty() && self.said_done.is_none()
    }

    /// Its rank in the order: its place, then soonest expected first, those
    /// with no date after those with one.
    pub fn rank(&self) -> (Place, bool, Option<Timestamp>) {
        (self.place, self.by.is_none(), self.by)
    }

    /// Its key in the order: its rank, then oldest first.
    pub fn key(&self) -> ((Place, bool, Option<Timestamp>), Timestamp, &Owed) {
        (self.rank(), self.entered, &self.owed)
    }
}

/// Everything Max owes now, in order, what left it in the last day, and
/// what he has taken.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Owing {
    /// In order; the ready ones are his to do, the rest wait.
    pub lines: Vec<Line>,
    /// What readings took off his list in the last day, newest first.
    pub left: Vec<LeftLine>,
    /// What he has taken, while it is a line or has just left: one that
    /// left underneath him stays taken, so his page says how and by whom,
    /// until he takes the next. No code takes for him.
    pub taken: Option<Owed>,
    /// Whether his goal order has been stated.
    pub ordered: bool,
    /// The forecast of what people wait on him for, while anyone does.
    pub tell: Option<Tell>,
}

/// The forecast over everyone waiting on Max by name, and how to state a
/// [`Told`] for each person it names. Its action's people are the
/// [`Owed::Tell`] line's.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tell {
    /// The forecast, or why it cannot run: then the line says so (I14).
    pub forecast: Result<Forecast, Vec<String>>,
    /// Each person the forecast names, by the name it uses, with a handle
    /// of theirs that waits.
    pub people: std::collections::BTreeMap<String, Handle>,
}

/// A thing a reading took off what Max owes: merged, closed, someone
/// else's move now. What its newest reading says, and who put it there
/// ([`crate::outside::Says::ended_by`]), is how it left.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LeftLine {
    pub owed: Owed,
    pub title: String,
    /// When the reading that took it off landed, on the brain's record.
    pub at: Timestamp,
    pub known: Known,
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
