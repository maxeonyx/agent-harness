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
//! and works on. A user-facing chat's turn end is the same gate without an
//! ask: the goal it attempts is held by Max until he replies.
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
//! **Limit.** A plain message to the chat that will act ("yes, merge it",
//! dictated) is that chat's to read, and is outside this model: nothing
//! here stops an agent acting on words it mis-heard in its own chat. The
//! read-back covers rulings and asks only.
//!
//! **Fact.** An ask, a hand-back and a dispute are items (`Fact::Item`); his
//! answer rides in his delivery ([`Answer`]); other endings are
//! [`Settlement`]s. Build task 2 moves the `ask` tool onto this and deletes
//! [`crate::ask::Ask`].

use serde::{Deserialize, Serialize};

use crate::ask::{Verdict, Want};
use crate::id::{EventId, ItemId, ValueId};
use crate::item::Span;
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
    /// The kind of decision, by the name his tier rulings use
    /// ([`crate::ruling::Scope::act`]), if it claims one.
    pub act: Option<String>,
    /// What the decision puts at stake: decides whether it may take a
    /// default and whether anyone may stand in.
    pub stakes: Vec<Stake>,
    /// What happens without him, and after how long.
    pub otherwise: Option<Otherwise>,
    /// The asker is not sure this is his to decide, and says why: it is
    /// drawn light, with its default, so a review that is 99% fine costs
    /// him a glance (13.2).
    pub unsure: Option<ValueId>,
}

impl Ask {
    /// Whether the advocate may answer it for him while he is away: only
    /// what can be undone, never anything with a stake. Every stand-in is
    /// reviewed by him on his return, as one batch (12.12).
    pub fn may_stand_in(&self) -> bool {
        self.stakes.is_empty()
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
    /// [`Ask::may_stand_in`]. Open for his review when he is back.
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
    /// A goal's clock passed with this need still open: was it done, or
    /// missed?
    Missed { goal: ItemId, need: ItemId },
    /// An agent disputes a statement of his.
    Disputed { dispute: ItemId },
    /// Two live statements are at odds: two rulings on one goal, a goal his
    /// word says met that a reading says open, two values pulling against
    /// each other (7.4.4).
    Contradict { a: ItemId, b: ItemId },
}
