//! The gate: the one form in which anything claims Max's attention.
//!
//! **Concept.** What needs him is a goal held by him ([`crate::goal::Position`]
//! `Held(Max)`): a review, a decision, a reply a chat waits for, a step only
//! he can take. Where an agent frames it, an [`Ask`] says the decision, the
//! options, its recommendation, the evidence, what happens without him and
//! from when, and whether it is sure this is his to decide; the answer the
//! advocate predicts is a guess stated beside it before he answers
//! ([`crate::goal::Predicted`]). Where nothing frames it (a review request
//! read from GitHub, a step imported from a stream), it is drawn from the
//! goal alone, as an action: its title, its `about` and why it is his.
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
//! **Fact.** An ask is an item (`Fact::Item`); his answer rides in his
//! delivery ([`Answer`]); other endings are [`Settlement`]s. Build task 2
//! moves the `ask` tool onto this and deletes [`crate::ask::Ask`].

use serde::{Deserialize, Serialize};

use crate::ask::{Otherwise, Verdict, Want};
use crate::id::{DeliveryId, EventId, ItemId, ValueId};
use crate::item::Span;
use crate::ruling::Stake;

/// A question or an action for Max, framing one goal he holds.
///
/// **Concept.** Revised by stating a new version, which keeps its place in
/// his order; maintained by withdrawing and reissuing. The fold refuses an
/// ask whose goal is not his, and a default (`otherwise`) where his tier for
/// its stakes says wait ([`crate::ruling::Tier`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ask {
    /// The goal it decides or the step it asks of him.
    pub goal: ItemId,
    /// What he is asked, answerable by talking.
    pub question: String,
    /// Where it is now, in a few words: the goal says where it ends.
    pub now: String,
    /// Why this gets from now to the goal, and why it is his.
    pub why: String,
    /// What shows the choice: a table, the screens, a figure. Body
    /// markdown. The evidence it rests on is its basis's grounds.
    pub shows: Option<ValueId>,
    /// The answers, with the recommendation filled.
    pub want: Want,
    /// What the decision puts at stake: decides whether it may take a
    /// default and who may stand in.
    pub stakes: Vec<Stake>,
    /// What happens without him, and from when.
    pub otherwise: Option<Otherwise>,
    /// The asker is not sure this is his to decide, and says why: it is
    /// drawn light, with its default, so a review that is 99% fine costs
    /// him a glance (13.2).
    pub unsure: Option<String>,
}

/// His press on an ask, carried by his delivery: succeeds
/// [`crate::ask::Press`].
///
/// **Concept.** Answering is talking: his presses and his words go in one
/// send. The press names the version he saw, so an answer to a version
/// since revised is shown against the version he answered. Only his face's
/// chrome makes one. Answering all of one agent's questions at once, off
/// the order, is one send with several presses.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    pub ask: ItemId,
    /// The version he saw.
    pub seen: EventId,
    pub verdict: Verdict,
}

/// An ask closed other than by his press.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Settlement {
    /// He answered by talking, and an agent closed the ask on his words,
    /// which it cites. It can close an ask on what he said, never answer it
    /// for him.
    Cited {
        delivery: DeliveryId,
        span: Option<Span>,
    },
    /// While he was away, the advocate answered for him where the ask's
    /// stakes allow a default. Listed for his review when he is back:
    /// agents that speak for him are reviewed by him (12.12).
    StoodIn {
        verdict: Verdict,
        words: Option<String>,
    },
}
