//! Deliveries: what is addressed to a task that is not the result of a call.

use serde::{Deserialize, Serialize};

use crate::id::{DeliveryId, TaskId, ValueId};
use crate::message::Message;

/// Something addressed to a task: Max's words, or a turn the harness asks
/// for.
///
/// **Concept.** A delivery is part of its task's fold from the moment it is
/// made (the task's pending inputs) until a request renders it, and every
/// delivery wakes a task that waits. Nothing is pushed into a context while
/// a request or a tool round is in flight: the provider forbids it (every
/// tool use needs its result first), and a model's thought would come to
/// depend on text that arrived after it began. So words typed during a long
/// tool round arrive straight after the results. Max's words typed while an
/// autonomous task streams its last response come too late: it is done, and
/// they go up to its owner with its result, unread
/// ([`crate::state::State::unread_words`]). A chat that faces Max reads them
/// before its turn's end gives him the move. A round still running a few
/// seconds after both it began and his words arrived moves to the
/// background, so he is heard while its work goes on
/// ([`crate::call::CallEvent::Backgrounded`]); to be heard at once he
/// interrupts.
///
/// What the world does between turns is not a delivery. A watcher's
/// result, a page event, a change to Max's queue: each is a new version of a
/// resource its limb owns ([`crate::resource::Change`]), which reaches every
/// context that embodies it as one notice at its next request, and wakes a
/// standing task that is listening. So nothing a limb says needs an
/// addressee, and nothing piles up.
///
/// **Vision.** The user turn; "what drives API requests" (exactly: a
/// settled tool round, Max ending his turn, a harness prompt such as the
/// cache-expiry compaction, a standing task's event, a background result);
/// "most other events only piggyback" (`context-and-agent-loop.md`).
///
/// **Existing harnesses.** OpenCode by default, Pi and Goose put a message
/// typed mid-turn into the next request after the current tool round
/// (`ref-opencode/packages/core/src/session/prompt.ts:50`); Codex preempts
/// the stream (`ref-codex/codex-rs/core/src/session/input_queue.rs:292`);
/// Oh My Pi's steering message "skips remaining tools"
/// (`ref-oh-my-pi/packages/agent/src/agent.ts:1384`), so typing there also
/// cancels the rest of the round. Here a delivery waits for the round, and
/// an interrupt is a separate act recorded on each call it stops.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Delivery {
    pub id: DeliveryId,
    pub to: TaskId,
    pub content: Content,
}

/// What was delivered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Content {
    /// Max's words: user content blocks (text, a pasted image, a dictated
    /// passage), written having seen the brain's view as of his record's [`crate::fact::Fact::Seen`].
    /// They end his turn and clear the task from his queue, and the task has
    /// heard them, so it can quote them on ([`crate::task::Mandate::quotes`]).
    Words(ValueId),
    /// Words another agent told it: its owner, a live agent it started, or
    /// another of Max's chats ([`crate::message::Message`]). They land as
    /// Max's words do, but leave its place in his queue as it was.
    Message(Message),
    /// A turn the harness asks for.
    Prompt(Prompt),
}

/// Why the harness asks for a turn the model did not otherwise have.
///
/// Only prompts something produces are here, and the one records from
/// before hold ([`Prompt::Unblocked`]). A compaction the harness asks
/// for (the cache is about to expire, Max asks from his face) is a new
/// variant when the brain's policy first asks for one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Prompt {
    /// Max marked a task done: write the result for the owner. The turn it
    /// asks for is its last ([`crate::task::Live::closing`]); its mode stays.
    /// His face's Done writes it until his agent can mark a task done on his
    /// word ([`crate::task::TaskEvent::Close`]); then the button goes, and
    /// it is read in records from before only.
    Done,
    /// An autonomous turn ended with background work still running: it will
    /// wake the task when it ends, and the task cannot finish before; stop
    /// it if it is not needed. Said once per task
    /// ([`crate::state::Todo::Linger`]).
    Lingering,
    /// Every other member of the scope an aside was in was done. In
    /// records from before only: nothing says it now.
    Unblocked,
    /// The task is abandoned, and everything it started has stopped: leave
    /// what it was doing safe and understandable, then end the turn with a
    /// report of where things stand, before the deadline. The one turn an
    /// abandoned task gets ([`crate::cancel`]); said once, by the brain
    /// ([`crate::state::Todo::Tidy`]).
    Tidy,
    /// In records from before only, as [`crate::task::Pause::Park`] is.
    /// Max parked the task: bring the work to
    /// a safe point, start nothing new, keep or stop its background work as
    /// it sees fit, and end the turn saying where things stand. It is not
    /// the end of the task: the turn that reads this ends
    /// [`crate::task::Phase::Stopped`]. Said once per park, by the brain
    /// ([`crate::state::Todo::Park`]).
    Park,
    /// In records from before only. Max resumed a task that parked or was
    /// asked to: carry on from where
    /// it left off. Said by the brain ([`crate::state::Todo::Resume`]).
    Resume,
}
