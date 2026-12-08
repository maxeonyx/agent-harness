//! The gate: the one form in which anything claims Max's attention.
//!
//! **Concept.** What needs him is a goal held by him ([`crate::goal::Position`]
//! `Held(Max)`): a review, a decision, a reply a chat waits for, a step only
//! he can take, a clash between statements of his. Where an agent frames
//! it, an [`Ask`] says the decision, the options, its recommendation, the
//! evidence, what happens without him and after how much of his working
//! time, and whether it is sure this is his to decide; the answer the
//! advocate predicts is a guess stated beside it before he answers
//! ([`crate::goal::Predicted`]). Where nothing frames it (a review request
//! read from GitHub, a step imported from a stream), it is drawn from the
//! goal alone, as an action: its title, what it is about and why it is his.
//! Every action is implicitly a question too: he can say it is the wrong
//! one.
//!
//! **Tools.** Questions and actions are tools: `ask` states an ask, and the
//! goal it decides when the agent names none, or a new version of one;
//! `withdraw` withdraws it. The `ask` call watches the goal: in the
//! foreground the asker waits; in the background it carries on and the
//! answer lands as the call's result, so an agent asks a block of questions
//! and works on. A turn that ends waiting on him is an ask too: where the
//! agent wrote none, code makes one from the turn end ([`Framed::TurnEnd`]),
//! so nothing waits on him in a box at the end of a turn outside the order.
//!
//! **Outlives its asker.** The ask belongs to the goal, not to the call:
//! his answer reaches the asker if it still runs, and otherwise the goal's
//! next attempt. "Done" is observed where code can see it: an action about
//! an outside thing closes when a reading says it is done, whoever did it,
//! so the list is true at the moment he looks.
//!
//! **Read-back.** Only what can be undone goes ahead before he confirms. His
//! press is his own act. His talked answer, as an agent reads it, settles
//! the ask at once only if it stops something ([`stops`]); otherwise it is
//! drawn as the ask with that answer filled, and goes ahead on his press.
//!
//! **Words in the chat that acts.** Only what can be undone acts on words
//! he has not seen. Whether an act can be undone is code's to say, from the
//! kind of act ([`ActReach`]), never the asker's. An act that cannot be undone
//! (merge, send, deploy, delete, anything outward) goes ahead on a
//! [`GoAhead`]: words he typed or saw as text, a press, or a tier ruling
//! for that kind of act. On words he dictated and did not see, the agent
//! shows the filled-in act as an ask for one press (`Want::Approve` with the
//! prepared call), which is not a new question each time: a tier ruling
//! for the kind loosens it. Each outward call records the go-ahead it went
//! on, so a check finds one that went on unseen words; the harness does not
//! block the call, since a tool an agent holds always works (AGENTS.md).
//!
//! **Fact.** An ask, a hand-back and a dispute are items (`Fact::Item`); his
//! answer rides in his delivery ([`Answer`]); other endings are
//! [`Settlement`]s. Build task 2 moves the `ask` tool onto this and deletes
//! [`crate::ask::Ask`].

use serde::{Deserialize, Serialize};

use crate::ask::{Verdict, Want};
use crate::id::{DeliveryId, EventId, ItemId, ValueId};
use crate::item::{How, Span};
use crate::ruling::Stake;

/// A question or an action for Max, framing one goal he holds.
///
/// **Concept.** Revised by stating a new version, which keeps its place in
/// his order; maintained by withdrawing and reissuing. The fold refuses an
/// ask whose goal is not his, and a default where his tier for its stakes
/// and kind says wait ([`crate::ruling::Tier`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ask {
    /// The goal it decides or the step it asks of him.
    pub goal: ItemId,
    /// What he is asked, answerable by talking.
    pub question: ValueId,
    /// Where it is now, in a few words: the goal says where it ends.
    pub now: ValueId,
    /// Why this gets from now to the goal, and why it is his.
    pub why: ValueId,
    /// What shows the choice: a table, the screens, a figure. Body
    /// markdown. The evidence it rests on is its basis's grounds.
    pub shows: Option<ValueId>,
    /// The answers, with the recommendation filled.
    pub want: Want,
    /// The kind of act it decides, by the name code classifies acts by and
    /// his tier rulings use ([`crate::ruling::Scope::act`]). Code gives it
    /// its [`ActReach`]; `None`, or a kind code does not know, reaches as far
    /// as anything can.
    pub act: Option<String>,
    /// What else the asker says it puts at stake (his name, a trade
    /// between goals, money): these only add caution, never remove it.
    pub stakes: Vec<Stake>,
    /// Whether an agent wrote it or code made it from a turn end.
    pub framed: Framed,
    /// What happens without him, and after how long.
    pub otherwise: Option<Otherwise>,
    /// The asker is not sure this is his to decide, and says why: it is
    /// drawn light, with its default, so a review that is 99% fine costs
    /// him a glance (13.2).
    pub unsure: Option<ValueId>,
}

/// Who framed an ask.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Framed {
    /// The agent called `ask`.
    Asked,
    /// A turn ended waiting on him with no ask: code made this one from the
    /// turn's last message, so it takes a place in his order.
    TurnEnd(DeliveryId),
}

/// How far an act reaches, as code classifies its kind: never as an asker
/// lists it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ActReach {
    /// It can be undone and stays inside: a branch, a draft, a local file.
    Undoable,
    /// It reaches another person: a review request, a message, a marked
    /// ready PR, a change record's edit.
    Outward,
    /// It cannot be undone: a merge to a protected branch, a deploy, a
    /// send, a delete.
    Irreversible,
}

/// Whether the advocate may answer for him while he is away: only what can
/// be undone. What reaches another person or cannot be undone waits for him.
pub fn may_stand_in(reach: ActReach) -> bool {
    reach == ActReach::Undoable
}

/// What an act that cannot be undone went ahead on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GoAhead {
    /// His words in the chat that acts, and how they reached it.
    Words { words: Span, how: How },
    /// His press on the ask that showed the filled-in act ([`Answer`]).
    Press(ItemId),
    /// His tier ruling for this kind of act: decide and tell.
    Tier(ItemId),
}

impl GoAhead {
    /// Whether an act of this reach may go ahead on it: anything undoable
    /// may; otherwise a press, a tier, or words he saw as text.
    pub fn suffices(&self, reach: ActReach) -> bool {
        match self {
            _ if reach == ActReach::Undoable => true,
            GoAhead::Words { how, .. } => how.seen(),
            GoAhead::Press(_) | GoAhead::Tier(_) => true,
        }
    }
}

/// What the asker does without his answer: succeeds
/// [`crate::ask::Otherwise`], whose time was the wall clock's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Otherwise {
    /// "Build the first slice on the defaults."
    pub then: ValueId,
    /// `None`: it goes on with `then` now, the ask open in the background
    /// until he answers. A number: the ask takes its default after that
    /// many minutes of his working time (outside meetings and away, never
    /// the wall clock), and the brain states [`Settlement::Lapsed`]. While
    /// he is away every default is held.
    pub after_working_minutes: Option<u32>,
}

/// His press on an ask, carried by his delivery: succeeds
/// [`crate::ask::Press`].
///
/// **Concept.** Answering is talking: his presses and his words go in one
/// send. The press names the version he saw, so an answer to a version
/// since revised is shown against the version he answered. Only his face's
/// chrome makes one. Answering all of one agent's questions at once, off
/// the order, is one send with several presses. Confirming a heard answer
/// or reviewing a stand-in is a press too.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    pub ask: ItemId,
    /// The version he saw.
    pub seen: EventId,
    pub verdict: Verdict,
}

/// An ask closed or answered other than by his press.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Settlement {
    /// He answered by talking, and an agent read this verdict from his
    /// words, which it cites. If the verdict stops something ([`stops`]) it
    /// settles the ask; otherwise the ask is drawn with it filled, as his
    /// read-back, and goes ahead only on his press.
    Heard { words: Span, verdict: Verdict },
    /// While he was away, the advocate answered for him, only where
    /// [`may_stand_in`]. On his return it arrives in the one summary as a
    /// difference (what was decided for him, what it changed), and code
    /// picks a sample of them to show in full (13.5.1); he reverses any
    /// with a later answer, which scores the advocate (12.12).
    StoodIn {
        verdict: Verdict,
        words: Option<ValueId>,
    },
    /// Its default took effect after its working minutes. Stated by the
    /// brain.
    Lapsed,
}

/// Whether an answer only stops something, so that heard from his words
/// it may settle an ask before his read-back.
pub fn stops(verdict: &Verdict) -> bool {
    matches!(verdict, Verdict::No | Verdict::Reject)
}

/// What an attempt hands back when it ends or turns back.
///
/// **Concept.** The hand-back leads with what the agent decided alone and
/// what it is least sure of, so he reads the 1% rather than the 99% that is
/// fine (13.2, 16.8). A decision of a kind he ruled "decide and tell" is
/// told here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandBack {
    pub goal: ItemId,
    /// What it decided without asking, first.
    pub decided: Vec<Decided>,
    /// What it is least sure of.
    pub least_sure: Option<ValueId>,
    /// The rest: what was done, what shows it.
    pub result: ValueId,
}

/// One thing an agent decided alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decided {
    pub what: ValueId,
    /// How to undo it, if it can be.
    pub undo: Option<ValueId>,
}

/// An agent says one of his statements looks wrong.
///
/// **Concept.** An agent never edits or withdraws what rests on his words;
/// it disputes it, with why and, if it has one, the statement it would put
/// instead. The dispute goes to him as a clash ([`Clash::Disputed`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dispute {
    pub of: ItemId,
    pub why: ValueId,
    pub instead: Option<ItemId>,
}

/// Two things that cannot both stand, derived.
///
/// **Concept.** When two statements disagree, someone is told, and one is
/// retired by name (3.4). Code finds clashes and proposes; it never settles
/// one. The planner raises each as an ask on a goal held by whom it goes
/// to: Max where either side rests on his words (so a clash between two
/// statements of his goes to him), else the stater of the newer. It is
/// settled by his [`crate::ruling::Ruling::Retire`], or by an agent
/// withdrawing or replacing its own statement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Clash {
    /// A live goal needs a goal that is parked or dropped, so it would wait
    /// for ever. The ways out: let the goal go too, resume the need, or
    /// restate the goal without it.
    NeedLetGo { goal: ItemId, need: ItemId },
    /// A date passed with this goal open: a due, or a clock that something
    /// open was needed by (`by`). Done, missed, or a new date? Nothing is
    /// ever marked overdue; until this is settled, a band line orders by
    /// how long they have waited.
    Passed { goal: ItemId, by: Option<ItemId> },
    /// An agent disputes a statement of his.
    Disputed { dispute: ItemId },
    /// Two live statements are at odds: two rulings on one goal, a goal his
    /// word says met that a reading says open, two values pulling against
    /// each other (7.4.4).
    Contradict { a: ItemId, b: ItemId },
}
