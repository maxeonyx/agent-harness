//! The box: what Max says from any page, cut into pieces, each placed and
//! sent at most once.
//!
//! **Concept.** He says or types a stretch into one box on any page. The
//! stretch is his message to the splitter, a standing agent of his scope:
//! a draft beside it ([`crate::draft`]), kept by his face until the brain
//! includes it and delivered exactly once, so it is a saying
//! ([`crate::words::SayingId`]) before anything else can fail. The splitter
//! cuts the saying into pieces ([`Cut`]), each a range of it and a place
//! for it ([`To`]): one of his chats, his list of what he owes, or nothing.
//! He corrects a place in one word ([`Placed`]) and places a remainder the
//! splitter left by cutting it himself. A piece for a chat waits on his
//! box a while, so he can correct it, and then his face sends it ([`Sent`]):
//! the fold delivers it to the chat as his words, heard there and not said
//! a second time, since they are part of the saying.
//!
//! **Once.** The cuts of one saying never overlap: the fold refuses a cut
//! that overlaps one it holds, so a splitter cutting again after a restart,
//! or two splitters, can only cut what is still uncut. A piece is sent at
//! most once: the fold refuses a second [`Sent`], so a retry, a reload or a
//! second tab can only find it sent. What is uncut is the saying's bytes
//! that no cut covers, shown on his box until something cuts it.
//!
//! **Kept.** A piece placed on his list is a line he owes
//! ([`crate::attention::Owed::Piece`]), in his order with the rest, until
//! he says it is done.
//!
//! Serves: plan invariants I3 (every character he says is in exactly one
//! piece, and each piece is sent at most once), I4 (every piece ends
//! somewhere he can see, or shows unplaced on its row), and contracts
//! CAP-2, CMD-1 and CMD-2 for cuts and sends.

use serde::{Deserialize, Serialize};

use crate::id::{DeliveryId, EventId, TaskId, Timestamp, ValueId};
use crate::words::Span;

/// A piece cut from one thing Max said, and where it goes. Named by its
/// event.
///
/// **Fact.** Stated by the brain for the splitter's `cut` call, or by his
/// face when he places a remainder himself. Refused if its saying is not
/// one of his here, its range is empty or names another version of the
/// words, or it overlaps a cut of the same saying
/// ([`crate::fact::Rejected::Overlaps`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cut {
    pub span: Span,
    /// The piece's text, `span`'s range of the words without the
    /// whitespace at either end: what a chat it is sent to hears.
    pub words: ValueId,
    pub to: To,
    /// What the piece is, in a line, as the splitter read it: shown beside
    /// his words, never instead of them.
    pub about: String,
}

/// Where a piece goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum To {
    /// One of his chats, as his next words there.
    Chat(TaskId),
    /// His list of what he owes, as a line of its own.
    Kept,
    /// Nowhere: said, kept in the record, and acted on by no one.
    Nothing,
}

/// Max puts a piece somewhere else. The newest stands.
///
/// **Fact.** From his face. Refused once the piece is sent
/// ([`crate::fact::Rejected::Finished`]): a sent piece has been heard.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placed {
    pub cut: EventId,
    pub to: To,
}

/// Max's face sends a piece to its chat: when its wait ends, or when he
/// says to now.
///
/// **Fact.** From his face. The fold delivers the piece's words to the
/// chat, named by this event ([`DeliveryId`]). Refused for a piece that is
/// not placed in a chat, or one already sent
/// ([`crate::fact::Rejected::Exists`]): what a second tab or a retry finds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent {
    pub cut: EventId,
}

/// A piece as the brain holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub id: EventId,
    /// The cut, its place the newest he gave it.
    pub cut: Cut,
    /// When it was cut.
    pub at: Timestamp,
    /// When it was cut or last placed: what its wait runs from.
    pub changed: Timestamp,
    /// The delivery that sent it, and when.
    pub sent: Option<(DeliveryId, Timestamp)>,
}

impl Piece {
    /// Whether it is placed somewhere: a chat that can still hear it, his
    /// list, or nothing. A piece for a chat that has finished waits on him
    /// to place it again.
    pub fn placed(&self, live: impl Fn(TaskId) -> bool) -> bool {
        match self.cut.to {
            To::Chat(task) => self.sent.is_some() || live(task),
            To::Kept | To::Nothing => true,
        }
    }
}
