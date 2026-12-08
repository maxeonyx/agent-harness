//! Goals, values and guesses: what Max wants, why, and how big it is.
//!
//! **Concept.** One kind, [`Goal`], at every size, from a year goal to a
//! five-minute piece, linked into a graph rather than nested: a goal
//! `serves` goals and values (many to many) and `needs` goals. Every wait is
//! a line to a node: a person's answer, a release window, a change board are
//! goals of their own, performed by that person or outside party or ended
//! by a clock, so the diagram draws a wait as a line ("prefer lines on
//! graphs to words", 6.4). A [`Value`] never finishes; the why of a goal is
//! the goals and values it feeds, ending at a terminal value. Every
//! judgement about a goal (its size in each scarce thing, its importance,
//! what it moves, what it makes cheaper, when a person will come back, what
//! Max will answer) is a [`Guess`], an item of its own, so each is scored
//! the same way once the truth is known (8.2).
//!
//! What is fact and what is derived: the goal, its lines and the guesses
//! are stated; where it stands ([`Standing`]), who holds it ([`Position`])
//! and when it is next looked at ([`Look`]) are derived from rulings, tasks,
//! readings and the latest remake, never typed (5.1), so they cannot go
//! stale the way a typed status does.
//!
//! A task attempts a goal: `Mandate::attempts` and `Start::attempts` (build
//! task 4) name it, forks inherit it, and every chat states its wish as a
//! goal first. Work running outside the harness (a Claude Code session) is
//! an attempt too, named from the goal's side ([`Goal::tried_in`]). The task
//! tree stays the record of execution; the goal graph is the record of
//! intent. The vision's structure for Max (S6) becomes "Max: his intent and
//! his attention" rather than a seventh structure.

use serde::{Deserialize, Serialize};

use crate::ask::Verdict;
use crate::id::{EventId, ItemId, TaskId, Timestamp, ValueId};
use crate::item::{Party, Span, Thing};
use crate::order::{Day, Window};
use crate::ruling::DropWhy;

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
    pub title: ValueId,
    /// What will be true when it is met, in a sentence.
    pub done_when: Option<ValueId>,
    /// How done is seen. `None`: his word, until someone says better.
    pub seen_by: Option<Sight>,
    /// The outside things it is about (a PR, a ticket, a change request):
    /// their readings say who holds it and when it is done.
    pub about: Vec<Thing>,
    /// Attempts running outside the harness, which cannot name the goal
    /// themselves: a Claude Code session. Their readings say whether they
    /// still move ([`InFlight::Elsewhere`]) and whose move it is.
    pub tried_in: Vec<Thing>,
    /// The goals and values it feeds: its why (7, 7.1).
    pub serves: Vec<ItemId>,
    /// The goals that must be met first (6.4). An attempt refused by
    /// someone outside (an access it lacks, a policy that blocks it) adds a
    /// need here on a goal that party performs, so a decision he has made
    /// is not asked of him again.
    pub needs: Vec<ItemId>,
    /// Who performs its next step: `Max`, a `Person` or an `Outside` party.
    /// `None`: the harness, an agent or code that the scheduler starts.
    pub by: Option<Party>,
    /// Why the step is his, when `by` is Max (13.1).
    pub why_me: Option<WhyMe>,
    /// When the party performing it wants its needs met by: a date someone
    /// else holds. Refused on a goal Max performs: "I love opportunities, I
    /// hate obligations. No deadlines on my own work." A due on a goal whose
    /// needs reach one of his rests on a reading, his words or an import,
    /// never an agent's assumption, so no agent invents an obligation for
    /// him.
    pub due: Option<Timestamp>,
    /// Not to be started before: "starts 10 Dec".
    pub not_before: Option<Timestamp>,
    /// When it comes round again. A recurring goal is never met: each
    /// occurrence is a goal serving it, stated by code when it falls due
    /// (2.10).
    pub every: Option<Recurs>,
    /// What it may use, and where its attempt turns back (12.8).
    pub budget: Option<Budget>,
    /// Too unclear to size: what it finds out is the result, within its
    /// budget (6.3.2).
    pub experiment: bool,
    /// His words as he asked for it, if it is a wish.
    pub asked: Option<Span>,
    /// Body markdown: context, and the write-up an attempt leaves when the
    /// goal is parked or dropped (what was done, what was learned, where it
    /// stopped), so the need can be picked up cold (2.3).
    pub note: Option<ValueId>,
}

/// How a goal's done is seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Sight {
    /// A reading of a thing it is `about` says done: "true at the moment I
    /// look".
    Reading,
    /// Max's answer to the ask that frames it.
    Answer,
    /// A check by a task that did not attempt it ([`crate::item::Check`]).
    Check,
    /// Only his word ([`crate::ruling::Ruling::Met`]).
    Word,
    /// It is over when the clock passes `at`, whatever anyone did: a change
    /// window, a board meeting, a release slot, a date someone holds. Until
    /// then a goal with no performer is held by the clock
    /// ([`Party::Time`]). A need still open when it passes is listed as
    /// missed ([`crate::gate::Clash::Missed`]).
    Over { at: Timestamp },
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

/// When a recurring goal falls due.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Recurs {
    pub cycle: Cycle,
    /// The time of day in his zone, if it has one: "Monday 9:00".
    pub time: Option<TimeOfDay>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Cycle {
    Weekly(Weekday),
    /// Every other week, counting from that day.
    Fortnightly(Day),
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TimeOfDay {
    pub hour: u8,
    pub minute: u8,
}

/// What a goal's attempts may use (12.8, 6.3.2).
///
/// **Concept.** A cap, not a guess: a [`Guess`] says how big it will be;
/// a budget says how much it may cost. At `turn_back` an attempt stops and
/// hands back what it has ([`crate::gate::HandBack`]); `cap` is never
/// passed. Both are measured from actuals.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Budget {
    pub cap: Vec<Size>,
    pub turn_back: Vec<Size>,
}

/// What is worth having, which never finishes.
///
/// **Concept.** "A value is something that can be experienced: an instance
/// of that is a goal" (Max). `terminal`: worth having for itself. `serves`:
/// the values it leads to, which makes it instrumental, a capacity valued
/// for what it makes possible (7.2). Both at once is "joy from a good
/// toolset". The why of every goal ends at a terminal value. A value has no
/// standing: it is never met, parked or dropped, only replaced.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Value {
    pub name: ValueId,
    pub terminal: bool,
    pub serves: Vec<ItemId>,
}

/// The two marks every piece carries (7.5.1), derived from what it serves:
/// "I would mark something as being enjoyable by which values it
/// satisfies, ideally" (Max).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marks {
    /// It serves a goal, or a value that is not only terminal.
    pub needed: bool,
    /// It serves a terminal value directly.
    pub enjoyable: bool,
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
    /// When a person or an outside party performing it will move: the next
    /// look at a wait ([`Look::At`]).
    Back { at: Timestamp },
    /// Meta work: meeting it makes that work cheaper by this much. Scored
    /// afterwards from that work's actuals, which is the check of it
    /// (7.5.3).
    Cheapens { work: ItemId, by: Size },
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

/// An amount of one scarce thing.
///
/// **Concept.** Hours are not the only budget (8.3: no; 8.3.1), and the
/// scarce things are an open set, so which thing and its unit are data: no
/// kept fact names a harness, a role or a provider (14.4). Scoring matches
/// `thing` and `unit` to the measure it knows.
///
/// Examples: `{thing: "max", unit: "sittings", amount: 2}` (a sitting is
/// him responding to one agent and setting it off, Max 2 Dec);
/// `{thing: "max", unit: "minutes", amount: 10}`; `{thing: "model usage",
/// unit: "percent of a week", amount: 3}`; `{thing: "github.com/alex-example",
/// unit: "minutes", amount: 30}`; `{thing: "elapsed", unit: "hours",
/// amount: 48}`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Size {
    pub thing: String,
    pub unit: String,
    pub amount: u32,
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
    pub words: Option<ValueId>,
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
    /// Something moves it now, and what.
    Doing(InFlight),
    /// Placed by the latest remake to be done today or next.
    Next,
    Later,
}

/// How a goal was met.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Met {
    /// A reading of a thing it is about said done.
    Seen(EventId),
    /// He answered the ask framing it.
    Answered(ItemId),
    /// The ask framing it took its default.
    Defaulted(ItemId),
    /// Another task checked it: the check's event.
    Checked(EventId),
    /// His ruling.
    Ruled(ItemId),
    /// Its clock passed ([`Sight::Over`]).
    Over(Timestamp),
}

/// What moves a goal now: what "doing" means, so standing means something
/// before the first remake.
///
/// A sign of life is recent when it falls within a window the scheduler's
/// policy sets (say a working day); the type records which it was.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum InFlight {
    /// A harness task attempting it ran or acted recently.
    Attempt(TaskId),
    /// An attempt outside the harness changed recently, by its reading.
    Elsewhere(Thing),
    /// He is on it today: it has an open number, or a band line.
    Gate,
    /// Someone else performs it: a person, an outside party or a clock.
    Theirs(Party),
}

/// What decides a goal's standing, as the fold finds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signals {
    /// How it was met, if it was.
    pub met: Option<Met>,
    /// His latest ruling on it, or its stater's withdrawal or replacement
    /// (read as [`DropWhy::Withdrawn`], [`DropWhy::Replaced`]). A heard park
    /// or drop counts here at once; what it ends waits for his read-back
    /// ([`crate::ruling::Early::Part`]).
    pub ruled: Option<Ruled>,
    /// What it serves, together.
    pub served: Served,
    pub in_flight: Option<InFlight>,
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
/// or it is resumed, since it is derived. The other way, a goal that needs
/// a parked or dropped goal is not let go: that is a clash, raised
/// ([`crate::gate::Clash::NeedLetGo`]).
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
        if let Some(moving) = &self.in_flight {
            Standing::Doing(moving.clone())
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
/// the need; any other open goal is held by exactly one [`Party`]. Derived
/// by [`position`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Position {
    /// Its first open need: that goal holds the ball.
    Waiting {
        on: ItemId,
    },
    Held(Party),
}

/// What decides who holds a goal, as the fold finds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holding {
    /// Its first need not yet met.
    pub open_need: Option<ItemId>,
    pub not_before: Option<Timestamp>,
    /// Its clock, if it is seen done by one ([`Sight::Over`]).
    pub over: Option<Timestamp>,
    /// The clock of the record being folded: no wall clock in the fold.
    pub now: Timestamp,
    /// Whose move the latest reading of a thing it is about, or of an
    /// attempt elsewhere, says.
    pub reading: Option<Party>,
    /// Its live attempt in the harness, if any.
    pub attempt: Option<Attempt>,
    pub by: Option<Party>,
}

/// A live task attempting a goal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attempt {
    pub task: TaskId,
    /// A chat whose turn ended, waiting on his reply: the reply is his.
    pub waiting_on_max: bool,
}

/// Who holds a goal: its open need first; then a date not yet come; then
/// what an outside thing says (checked, not guessed); then its live
/// attempt; then its performer; then its clock. A goal for the harness
/// with no attempt is nobody's until the scheduler starts one.
pub fn position(h: &Holding) -> Position {
    if let Some(on) = h.open_need {
        return Position::Waiting { on };
    }
    if let Some(until) = h.not_before.filter(|until| *until > h.now) {
        return Position::Held(Party::Time(until));
    }
    if let Some(party) = &h.reading {
        return Position::Held(party.clone());
    }
    if let Some(attempt) = h.attempt {
        return Position::Held(if attempt.waiting_on_max {
            Party::Max
        } else {
            Party::Task(attempt.task)
        });
    }
    if let Some(by) = &h.by {
        return Position::Held(by.clone());
    }
    match h.over.filter(|at| *at > h.now) {
        Some(at) => Position::Held(Party::Time(at)),
        None => Position::Held(Party::Nobody),
    }
}

/// When a goal is next looked at, so that no wait sleeps for ever and
/// nothing is "moving" by assumption.
///
/// **Concept.** Every position has a look and an owner. Limits (how long
/// he may hold a thing, how long a task may be silent) are policy; the look
/// that policy reads is here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// A clock: a date not yet come, a goal's `Over`, or a `Back` guess for
    /// a person or outside party. The brain fires a wake at that time (a
    /// record at that time, so the fold reads its clock); the planner owns
    /// what happens then: chase, guess again, or list it.
    At(Timestamp),
    /// It waits on a need: its look is that need's.
    Need(ItemId),
    /// Max has held it since then. Past the limit it comes back to him as
    /// one choice ([`crate::order::Disposal`]); the scheduler owns that.
    Held { since: Timestamp },
    /// A task holds it, and this was its last sign of life. Silent past the
    /// limit, the steward looks at whether it still runs.
    Proof { last: Timestamp },
    /// Nobody holds it: every remake looks at it again (2.4).
    NextRemake,
    /// A person or an outside party performs it and nobody has guessed when
    /// they will move: listed for the planner as a problem until someone
    /// does.
    Unwatched,
    /// Its need was parked or dropped, so its wait cannot end by itself: the
    /// clash is raised ([`crate::gate::Clash::NeedLetGo`]), owned by whoever
    /// it goes to.
    Stuck { need: ItemId },
}

/// What a look is worked out from, beside the position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Looking {
    /// The latest [`Quantity::Back`] guess for it.
    pub back: Option<Timestamp>,
    /// Since when its holder has held it.
    pub since: Timestamp,
    /// The holding task's last sign of life.
    pub last_sign: Option<Timestamp>,
    /// The need it waits on is parked or dropped.
    pub need_let_go: bool,
}

impl Position {
    /// Its next look.
    pub fn look(&self, l: &Looking) -> Look {
        match self {
            Position::Waiting { on } if l.need_let_go => Look::Stuck { need: *on },
            Position::Waiting { on } => Look::Need(*on),
            Position::Held(Party::Max) => Look::Held { since: l.since },
            Position::Held(Party::Task(_)) => Look::Proof {
                last: l.last_sign.unwrap_or(l.since),
            },
            Position::Held(Party::Person(_) | Party::Outside(_)) => {
                l.back.map_or(Look::Unwatched, Look::At)
            }
            Position::Held(Party::Time(at)) => Look::At(*at),
            Position::Held(Party::Nobody) => Look::NextRemake,
        }
    }
}
