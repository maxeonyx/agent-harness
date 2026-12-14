//! The box: what Max says from any page, cut into pieces, each placed and
//! sent at most once.
//!
//! **Concept.** He says or types a stretch into one box on any page. The
//! stretch is the mandate of a splitter ([`SPLITTER`]) he starts for it: a
//! short task of his scope that ends when its one turn does, so his words
//! are a saying ([`crate::words::SayingId`]), kept by his face until the
//! brain includes it, before anything else can fail. The splitter cuts the
//! saying into pieces ([`Cut`]), each a range of it and a place for it
//! ([`To`]): one of his open chats, or nothing. He corrects a place in one
//! word ([`Placed`]) and places what the splitter left uncut by cutting it
//! himself. A piece for a chat waits on his box a while, so he can correct
//! it, and then his face sends it to the chat its row shows ([`Sent`]): the
//! fold delivers it as his words, heard there and not said a second time,
//! since they are part of the saying.
//!
//! **One splitter a stretch.** Each splitter is given its stretch and the
//! chats it can go to, and makes one call: so what a cut costs, and whether
//! it can fail, does not depend on what he said before, and two tabs, or a
//! tab and a reload, each start their own and cannot meet.
//!
//! **One text.** A cut names a range of the words and nothing else: what
//! his box shows on a piece's row and what its chat hears are both
//! [`text`] of that range, so they cannot differ.
//!
//! **Once.** The cuts of one saying never overlap: the fold refuses a cut
//! that overlaps one it holds, so a splitter cutting again after a restart,
//! or he and it at once, can only cut what is still uncut. A piece is sent
//! at most once: the fold refuses a second [`Sent`], so a retry, a reload or
//! a second tab can only find it sent. What is uncut is the saying's runs
//! that no cut covers and that hold more than whitespace ([`uncut`]), shown
//! on his box until something cuts them.
//!
//! **Checked where it enters.** A cut's record carries the words it cuts,
//! so the fold checks its range against them: inside them, on character
//! boundaries, holding more than whitespace. A record that fails is refused
//! in band, and nothing that reads a cut it holds can find a range it
//! cannot slice.
//!
//! **Only chats, for now.** The harness has chats and nothing else that
//! could hold a thought, so a piece goes to a chat or to nothing. A piece
//! for no chat is the splitter's to put on nothing, and that is its
//! proposal, not a fact about his words: lost ([`Piece::lost`]), like a
//! piece no open chat holds, it stays on his box as a failure until he
//! places it, on nothing too. Only what he put on nothing himself leaves.
//!
//! Serves: plan invariants I3 (every character he says is in exactly one
//! piece, and each piece is sent at most once), I4 (every piece ends
//! somewhere he can see, or shows unplaced on its row), and contracts
//! CAP-2, CMD-1 and CMD-2 for cuts and sends.

use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::id::{DeliveryId, EventId, TaskId, Timestamp, ValueId};
use crate::words::Span;

/// The role whose chat his box writes to and whose words are cut.
pub const SPLITTER: &str = "splitter";

/// A piece cut from one thing Max said, and where it goes. Named by its
/// event.
///
/// **Fact.** Stated by the brain for the splitter's `cut` call, or by his
/// face when he places a remainder himself, in a record that carries the
/// words it cuts. Refused if its saying is not a splitter's mandate
/// ([`crate::fact::Rejected::Unknown`]), its range is not of the saying's
/// own words ([`crate::fact::Rejected::NotForTask`]),
/// the record does not carry those words ([`crate::fact::Rejected::Missing`]),
/// its range is not inside them on character boundaries or holds only
/// whitespace ([`crate::fact::Rejected::Outside`]), its place is a chat that
/// is not one of his open ones ([`crate::fact::Rejected::NotOpen`]), or it
/// overlaps a cut of the same saying ([`crate::fact::Rejected::Overlaps`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cut {
    /// The range, of the saying's own words (`version` is `saying.words`).
    pub span: Span,
    pub to: To,
}

/// Where a piece goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum To {
    /// One of his open chats, as his next words there.
    Chat(TaskId),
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

/// Max's face sends a piece to the chat its row shows: when its wait ends,
/// or when he says to now.
///
/// **Fact.** From his face, in a record that carries the piece's [`text`]:
/// the fold delivers that to the chat, named by this event
/// ([`DeliveryId`]). Refused for a record that carries other words
/// ([`crate::fact::Rejected::Missing`]), a chat the piece has since been
/// moved from ([`crate::fact::Rejected::Moved`]): a tab that showed an
/// older place sends nowhere he did not see; a chat that is no longer open
/// ([`crate::fact::Rejected::NotOpen`]); or a piece already sent
/// ([`crate::fact::Rejected::Exists`]): what a second tab or a retry finds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent {
    pub cut: EventId,
    /// The chat his row showed it going to.
    pub to: TaskId,
}

/// A piece as the brain holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub id: EventId,
    /// The cut, its place the newest he gave it.
    pub cut: Cut,
    /// The name of its [`text`], which a chat it is sent to hears.
    pub words: ValueId,
    /// When it was cut.
    pub at: Timestamp,
    /// When it was cut or last placed: what its wait runs from.
    pub changed: Timestamp,
    /// Whether its place is his: he cut it, or placed it since. A piece the
    /// splitter put on nothing is its proposal until he does.
    pub his: bool,
    /// The delivery that sent it, and when.
    pub sent: Option<(DeliveryId, Timestamp)>,
}

impl Piece {
    /// Whether it is placed somewhere: an open chat of his (or the one it
    /// was sent to), or nothing. A piece for a chat that has
    /// closed waits on him to place it again.
    pub fn placed(&self, open: impl Fn(TaskId) -> bool) -> bool {
        match self.cut.to {
            To::Chat(task) => self.sent.is_some() || open(task),
            To::Nothing => true,
        }
    }

    /// Whether it went nowhere he chose: it is not placed, or the splitter
    /// put it on nothing and he has not placed it since. His box shows it
    /// as a failure until he deals with it.
    pub fn lost(&self, open: impl Fn(TaskId) -> bool) -> bool {
        !self.placed(open) || (self.cut.to == To::Nothing && !self.his)
    }
}

/// A piece's text: its range of the words, without the whitespace at
/// either end. `None` for a range that is not inside the words on character
/// boundaries.
pub fn text<'a>(words: &'a str, range: &Range<u32>) -> Option<&'a str> {
    words
        .get(range.start as usize..range.end as usize)
        .map(str::trim)
}

/// The runs of `words` no range of `cut` covers that hold more than
/// whitespace, in order. `cut` holds ranges in order of their starts.
pub fn uncut(words: &str, cut: impl IntoIterator<Item = Range<u32>>) -> Vec<Range<u32>> {
    let len = u32::try_from(words.len()).unwrap_or(u32::MAX);
    let mut runs = Vec::new();
    let mut at = 0;
    for range in cut.into_iter().chain(std::iter::once(len..len)) {
        let run = at..range.start;
        if text(words, &run).is_some_and(|t| !t.is_empty()) {
            runs.push(run);
        }
        at = at.max(range.end);
    }
    runs
}
