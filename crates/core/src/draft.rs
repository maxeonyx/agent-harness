//! Max's drafts: his words before they are a delivery.

use serde::{Deserialize, Serialize};

use crate::ask::Press;
use crate::context::EntryId;
use crate::fact::Rejected;
use crate::id::{DeliveryId, EventId, ReplicaId, TaskId, ValueId};
use crate::state::Mark;

/// What Max does to a draft, from any of his faces.
///
/// **Concept.** A draft is a message from its first keystroke: the event
/// that opens it names it ([`DeliveryId`]), it is attached to a session
/// without being part of its context, and the brain holds it, so the phone
/// shows what the PC typed and either can send it. No draft event is ever
/// refused for racing another: Max's words are never lost to a race. The
/// first Send the brain includes delivers the draft; a later Send of the
/// same words has nothing left to do; a later Send of other words (typed on
/// the phone while the PC sent) opens a new draft holding them, named by
/// that Send. Whether a Send delivered, found the draft already sent, or
/// opened a new draft is read off the draft, the same on every device.
///
/// **Vision.** "A draft or message has identity from creation in the
/// browser"; "its sent status is derived from causality"; drafts that
/// persist in the brain, attached to a session but not part of it, with
/// phone and PC both editing and sending.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DraftEvent {
    /// A new draft beside `session`. With `at`, it is an edit: Max's words
    /// to replace what followed that entry, staged like any draft, so the
    /// chat is untouched until he sends it, his other face shows "editing",
    /// and discarding it is cancelling the edit. Its Send moves the session
    /// back to `at` ([`crate::task::Move::Back`]) and delivers the words
    /// there, as one fact: refused together, and then the draft holds the
    /// words and says why. At the session's start, the words become its
    /// mandate, since they are its first message. A face opens one from one
    /// of his messages, holding its words, at the entry the request that
    /// rendered them extended; a race or a later Send's successor stays at
    /// the same entry.
    Opened {
        session: TaskId,
        #[serde(skip_serializing_if = "Option::is_none")]
        at: Option<EntryId>,
    },
    /// The whole text when he paused typing. Only the newest is kept
    /// ([`crate::schema::Key::Draft`]); keystrokes in between are
    /// [`harness_substrate::Live`] if anything shows them. Its record's
    /// [`crate::fact::Fact::Seen`] says which text it replaces: an edit
    /// from a face that had not seen another face's newest text is refused
    /// ([`crate::fact::Rejected::Concurrent`]) and becomes a draft of its
    /// own beside this one, named by its event, so neither face's words
    /// are lost.
    Text(ValueId),
    /// Deliver exactly `text`: the words on his screen, whatever another
    /// device typed meanwhile, with the answers he pressed on the task's
    /// page, each settling its ask ([`crate::state::Todo::Pressed`]).
    Send {
        text: ValueId,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        presses: Vec<Press>,
    },
    /// He threw it away. Text typed into it afterwards, on another device
    /// that had not seen the discard, brings it back.
    Discarded,
}

/// A draft as the brain holds it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Draft {
    pub id: DeliveryId,
    pub session: TaskId,
    /// The entry it would replace what followed: an edit.
    pub at: Option<EntryId>,
    /// The newest text, in the brain's order.
    pub text: Option<ValueId>,
    /// Which face typed the newest text, and when the brain took it in:
    /// what decides whether another face's edit had seen it.
    pub typed: Option<Typed>,
    /// The Send that delivered it.
    pub sent: Option<Sent>,
    /// Why the newest Send did not deliver: the session cannot take Max's
    /// words now (it has finished, say). The words stay here.
    pub held: Option<Rejected>,
    pub discarded: bool,
    /// The draft whose Send opened this one, when a concurrent Send of
    /// other words did, or whose text another face's edit raced.
    pub from: Option<DeliveryId>,
}

/// Who typed a draft's newest text, and when the brain took it in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Typed {
    pub by: ReplicaId,
    pub at: Mark,
}

/// The Send that delivered a draft.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent {
    /// The Send itself: which face sent it, at which of its times.
    pub by: EventId,
    pub text: ValueId,
    pub at: Mark,
}

/// What became of one Send, read off the drafts. The same on every device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    /// It delivered the draft.
    Delivered,
    /// The draft had already been sent with these words.
    Duplicate,
    /// Another Send had delivered the draft first; these words are a new
    /// draft, named by this Send.
    Successor,
    /// It did not deliver; the draft holds the words and says why.
    Held,
}
