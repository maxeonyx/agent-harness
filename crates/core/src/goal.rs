//! Goals, values and guesses: what Max wants, why, and how big it is.
//!
//! **Concept.** One kind, [`Goal`], at every size, from a year goal to a
//! five-minute piece, linked into a graph rather than nested: a goal
//! `serves` goals and values (many to many) and `needs` goals. Every wait is
//! a line to a node: a person's answer, a date, a release window are goals
//! of their own, held by that person or that outside thing, so the diagram
//! draws a wait as a line ("prefer lines on graphs to words", 6.4). A
//! [`Value`] never finishes; the why of a goal is the goals and values it
//! feeds, ending at a value that can be experienced. Every judgement about
//! a goal (its size in each scarce thing, its importance, what it moves,
//! when a person will come back, what Max will answer) is a [`Guess`], an
//! item of its own, so each is scored the same way once the truth is known
//! (8.2).
//!
//! What is fact and what is derived: the goal, its lines and the guesses
//! are stated; where it stands ([`Standing`]) and who holds it
//! ([`Position`]) are derived from rulings, tasks, readings and the latest
//! remake, never typed (2.2), so they cannot go stale the way a typed
//! status does.
//!
//! A task attempts a goal: `Mandate::attempts` and `Start::attempts` (build
//! task 4) name it, forks inherit it, and every chat states its wish as a
//! goal first. The task tree stays the record of execution; the goal graph
//! is the record of intent. The vision's structure for Max (S6) becomes
//! "Max: his intent and his attention" rather than a seventh structure.

use serde::{Deserialize, Serialize};

use crate::ask::Verdict;
use crate::id::{EventId, ItemId, TaskId, Timestamp, ValueId};
use crate::item::Words;
use crate::order::Window;
use crate::ruling::DropWhy;
use crate::source::{ItemKey, Whose};

/// Something that will be true, at any size.
///
/// **Concept.** What will be true when it is met, how that is seen, what it
/// serves, what it needs and who performs its next step. A wish is a goal
/// as he asked for it: `asked` keeps his words as asked, and the want behind
/// it is what it serves, worked out and allowed to be wrong (2.1, 2.1.1,
/// 2.1.2). When a wish turns out to be the wrong way to its want, a new goal
/// serves the same want and the wish is dropped by his ruling with
/// [`DropWhy::Replaced`]; neither is edited into the other. A piece serving
/// two goals is one goal with two `serves` lines (7.3.1).
///
/// Every field but the title may be empty: "unrefined" means "has nulls"
/// (Max, 2 Dec). An agent refines it by stating a fuller version.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Goal {
    /// A few words: "the sign-in service on production".
    pub title: String,
    /// What will be true when it is met, in a sentence.
    pub done_when: Option<String>,
    /// How done is seen. `None`: his word, until someone says better.
    pub seen_by: Option<Sight>,
    /// The outside thing it is about, if any (a PR, a ticket, a change
    /// request): its readings say who holds it and when it is done.
    pub about: Option<ItemKey>,
    /// The goals and values it feeds: its why (7, 7.1).
    pub serves: Vec<ItemId>,
    /// The goals that must be met first (6.4).
    pub needs: Vec<ItemId>,
    /// Who performs its next step.
    pub by: Option<Performer>,
    /// A promise to someone else, with the date they hold.
    pub promise: Option<Promise>,
    /// Not to be started before: "starts 10 Dec".
    pub not_before: Option<Timestamp>,
    /// When it comes round again. A recurring goal is never met: each
    /// occurrence is a goal serving it, stated by code when it falls due
    /// (2.10).
    pub every: Option<Recurs>,
    /// His words as he asked for it, if it is a wish.
    pub asked: Option<Words>,
    /// Body markdown: context, and the write-up an attempt leaves when the
    /// goal is parked or dropped (what was done, what was learned, where it
    /// stopped), so the need can be picked up cold (2.3).
    pub note: Option<ValueId>,
}

/// How a goal's done is seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Sight {
    /// A reading of its `about` says done: "true at the moment I look".
    Reading,
    /// Max's answer to the ask that frames it.
    Answer,
    /// A check by a task that did not attempt it ([`crate::item::Check`]).
    Check,
    /// Only his word ([`crate::ruling::Ruling::Met`]).
    Word,
}

/// Who performs a goal's next step.
///
/// **Concept.** A task's performer need not be an agent. A step of Max's, a
/// colleague's review, a release window and a script are goals held by
/// someone, and only the harness's steps become tasks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Performer {
    /// Max himself, and why it has to be him (13.1).
    Max { why: Option<WhyMe> },
    /// The harness: an agent in this role, or code (a watcher is a task
    /// too). `None`: whichever role the scheduler picks.
    Harness { role: Option<String> },
    /// A colleague, by the name the sources use, until people are items.
    Person(String),
    /// A machine or a party outside: CI, a vendor, the change board.
    Outside(String),
}

/// Why a step needs Max rather than an agent (13.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WhyMe {
    /// Only he can weigh it.
    Judgement,
    /// Only his access or approval can do it.
    Authority,
    /// It goes out under his name to someone he works with.
    Relationship,
    /// He answers for it.
    Accountability,
}

/// Something promised to someone else, and when they hold it due.
///
/// **Concept.** Dates exist only where someone else holds them: "I love
/// opportunities, I hate obligations. No deadlines on my own work." A
/// promise made in Max's name rests on his say-so ([`crate::item::Known`]
/// `Said` or `Heard`) or on a reading under a standing ruling of his (a
/// teammate's review request); an agent's assumption is never one, so no
/// agent creates an obligation for him.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Promise {
    pub to: Party,
    pub by: Option<Timestamp>,
}

/// Someone other than Max and his agents.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Party {
    Person(String),
    Outside(String),
}

/// When a recurring goal falls due.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Recurs {
    Weekly(Weekday),
    Monthly(MonthDay),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Weekday {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MonthDay {
    /// That day of the month, 1 to 28.
    Day(u8),
    FirstWorkday,
    LastWorkday,
}

/// What is worth having, which never finishes.
///
/// **Concept.** "A value is something that can be experienced: an instance
/// of that is a goal" (Max). `felt` says what having it is like: a terminal
/// value. `serves` says which values it leads to: a capacity, valued for
/// what it makes possible (7.2). Both at once is "joy from a good toolset".
/// The why of every goal ends at a value with `felt`. A value has no
/// standing: it is never met, parked or dropped, only replaced.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Value {
    pub name: String,
    pub felt: Option<String>,
    pub serves: Vec<ItemId>,
}

/// A judgement about one item, recorded before the truth is known.
///
/// **Concept.** The arithmetic of the order is code over recorded inputs;
/// the judgements it needs are guesses, stated by whoever made them (Max,
/// the planner, an agent, the advocate) and scored when the truth arrives:
/// sittings from his deliveries, usage from model calls, dates from
/// readings, answers from his answers (8, 8.2). A revised guess is a new
/// version; each is scored as it stood.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guess {
    pub of: ItemId,
    pub what: Quantity,
}

/// What is guessed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Quantity {
    /// Its size in one scarce thing.
    Size(Size),
    /// How much it matters.
    Importance(Importance),
    /// How much meeting it moves a goal it serves, in thousandths: a piece
    /// serving two goals moves each by its own amount.
    Moves { toward: ItemId, permille: u16 },
    /// It matters more than another: "The public API is actually more important
    /// than XYZ" (11.3).
    Before { other: ItemId },
    /// When a person or an outside thing holding it will move: the next look
    /// at a wait ([`Position::look`]).
    Back { at: Timestamp },
    /// What Max will answer to an ask (12.12).
    Answer(Predicted),
}

impl Quantity {
    /// A weight changes the order only at the next planning remake, never
    /// mid-day ("reflect and fix it tomorrow, not right now", 11.3,
    /// 11.3.1); every other guess applies at once.
    pub fn is_weight(&self) -> bool {
        matches!(
            self,
            Quantity::Importance(_) | Quantity::Moves { .. } | Quantity::Before { .. }
        )
    }
}

/// A size in one scarce thing. A goal has a guess per scarce thing it uses:
/// hours are not the only budget (8.3: no; 8.3.1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Size {
    /// Max's sittings: one sitting is him responding to one agent and
    /// setting it off (Max, 2 Dec).
    Sittings(u16),
    /// Max's minutes.
    Minutes(u32),
    /// Model usage, in thousandths of the week's limit.
    Usage {
        permille_of_week: u16,
    },
    /// Another person's minutes.
    Person {
        who: Party,
        minutes: u32,
    },
    /// Time that must pass, whoever works.
    Elapsed {
        hours: u32,
    },
    Money {
        cents: u64,
    },
}

/// The three tiers of his year plan (7.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Importance {
    Must,
    Rough,
    Skippable,
}

/// The answer predicted for an ask, stated before he answers, by an agent
/// other than the asker (the advocate). The face never waits for it; a
/// prediction stated after his answer is refused. His answer scores it, and
/// the scores say how far an agent may speak for him (12.12).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Predicted {
    pub verdict: Option<Verdict>,
    pub words: Option<String>,
    /// How sure, 0 to 100.
    pub sure_percent: u8,
}

/// Where a goal stands: exactly one, derived, never typed.
///
/// **Concept.** The states Max reads a goal by. Exactly one holds by
/// construction, from precedence over facts ([`Signals::standing`]): met,
/// then dropped, then parked, then doing, next, later. Waiting on someone
/// is not a state: it is who holds it ([`Position`]).
///
/// **Unsettled.** These six rest on list line 2.2, which he could not
/// comment on, plus Met: one of the questions for him.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Standing {
    Met(Met),
    Dropped(DropWhy),
    /// The need is kept; the work let go (2.3).
    Parked,
    /// In flight: something is moving it now.
    Doing,
    /// Placed by the latest remake to be done today or next.
    Next,
    Later,
}

/// How a goal was met.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Met {
    /// A reading of its `about` said done.
    Seen(EventId),
    /// He answered the ask framing it.
    Answered(ItemId),
    /// The ask framing it took its default ([`crate::ask::Otherwise`]).
    Defaulted(ItemId),
    /// A task that did not attempt it checked it.
    Checked(TaskId),
    /// His ruling.
    Ruled(ItemId),
}

/// What decides a goal's standing, as the fold finds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signals {
    /// How it was met, if it was.
    pub met: Option<Met>,
    /// His latest ruling on it, or its stater's withdrawal or replacement
    /// (read as [`DropWhy::Withdrawn`], [`DropWhy::Replaced`]).
    pub ruled: Option<Ruled>,
    /// What it serves, together.
    pub served: Served,
    /// Something moves it now: a live task attempts it, it is at his gate
    /// (an open ticket, or the band), or a person or outside thing holds it.
    pub in_flight: bool,
    /// Where the latest remake placed it.
    pub window: Option<Window>,
}

/// His latest word on a goal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ruled {
    Parked,
    Dropped(DropWhy),
    /// Back on, even under a parked or dropped goal.
    Resumed,
}

/// What a goal serves, together: parking or dropping a goal carries down to
/// the pieces that served only it, and comes back up when they are re-aimed
/// or it is resumed, since it is derived.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Served {
    /// Something it serves is live.
    Live,
    /// Everything it serves is parked or dropped, and something is parked.
    AllParked,
    AllDropped,
    /// It serves nothing yet: unrefined.
    Nothing,
}

impl Signals {
    /// Exactly one standing. A piece whose only goal was dropped stands
    /// dropped because what it served changed (2.8.2); one that also serves
    /// a live goal stays as it was.
    pub fn standing(&self) -> Standing {
        let resumed = self.ruled == Some(Ruled::Resumed);
        if let Some(met) = &self.met {
            return Standing::Met(met.clone());
        }
        if let Some(Ruled::Dropped(why)) = &self.ruled {
            return Standing::Dropped(why.clone());
        }
        if !resumed && self.served == Served::AllDropped {
            return Standing::Dropped(DropWhy::ServedChanged);
        }
        if self.ruled == Some(Ruled::Parked) || (!resumed && self.served == Served::AllParked) {
            return Standing::Parked;
        }
        if self.in_flight {
            Standing::Doing
        } else if matches!(self.window, Some(Window::Today | Window::Next)) {
            Standing::Next
        } else {
            Standing::Later
        }
    }
}

/// Who holds a goal now: exactly one ball-holder for every open goal.
///
/// **Concept.** "Every open thing has exactly one ball-holder" becomes: a
/// goal waiting on a need holds no ball and is drawn faint, with a line to
/// the need; any other open goal is held by exactly one [`Whose`]. Derived
/// by [`position`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Position {
    /// Its first open need: that goal holds the ball.
    Waiting {
        on: ItemId,
    },
    Held(Whose),
}

/// What decides who holds a goal, as the fold finds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holding {
    /// Its first need not yet met.
    pub open_need: Option<ItemId>,
    pub not_before: Option<Timestamp>,
    /// The clock of the record being folded: no wall clock in the fold.
    pub now: Timestamp,
    /// Whose move the latest reading of its `about` says.
    pub reading: Option<Whose>,
    /// Its live attempt, if any.
    pub attempt: Option<Attempt>,
    pub by: Option<Performer>,
}

/// A live task attempting a goal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attempt {
    pub task: TaskId,
    /// A chat whose turn ended, waiting on his reply: the reply is his.
    pub waiting_on_max: bool,
}

/// Who holds a goal: its open need first; then a date not yet come; then
/// what the outside thing says (checked, not guessed); then its live
/// attempt; then its performer. A goal for the harness with no attempt is
/// nobody's until the scheduler starts one.
pub fn position(h: &Holding) -> Position {
    if let Some(on) = h.open_need {
        return Position::Waiting { on };
    }
    if let Some(until) = h.not_before.filter(|until| *until > h.now) {
        return Position::Held(Whose::Nobody { until: Some(until) });
    }
    if let Some(whose) = &h.reading {
        return Position::Held(whose.clone());
    }
    if let Some(attempt) = h.attempt {
        return Position::Held(if attempt.waiting_on_max {
            Whose::Max
        } else {
            Whose::Agent(attempt.task)
        });
    }
    Position::Held(match &h.by {
        Some(Performer::Max { .. }) => Whose::Max,
        Some(Performer::Person(name)) => Whose::Person(name.clone()),
        Some(Performer::Outside(name)) => Whose::Outside(name.clone()),
        Some(Performer::Harness { .. }) | None => Whose::Nobody { until: None },
    })
}

/// When a goal is next looked at, so that no wait sleeps forever.
///
/// **Concept.** Every wait has a next look and an owner. The brain's to-do
/// list fires a wake at each `At` (a record at that time, so the fold reads
/// its clock); the scheduler owns `NextRemake` and `Unwatched`; `Moving`
/// is owned by whoever holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    At(Timestamp),
    /// Nobody holds it: every remake looks at it again (2.4).
    NextRemake,
    /// Someone is moving it (an agent, or Max through his gate), or it waits
    /// on a need that has its own look.
    Moving,
    /// A person or an outside thing holds it and nobody has guessed when it
    /// will move: listed for the planner as a problem until someone does.
    Unwatched,
}

impl Position {
    /// Its next look, given its latest [`Quantity::Back`] guess.
    pub fn look(&self, back: Option<Timestamp>) -> Look {
        match self {
            Position::Waiting { .. }
            | Position::Held(Whose::Max)
            | Position::Held(Whose::Agent(_)) => Look::Moving,
            Position::Held(Whose::Person(_)) | Position::Held(Whose::Outside(_)) => {
                back.map_or(Look::Unwatched, Look::At)
            }
            Position::Held(Whose::Nobody { until: Some(at) }) => Look::At(*at),
            Position::Held(Whose::Nobody { until: None }) => Look::NextRemake,
        }
    }
}
