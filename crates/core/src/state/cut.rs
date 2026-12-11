//! The fold of the box ([`crate::cut`]): what [`Fact::Cut`],
//! [`Fact::Placed`] and [`Fact::Sent`] make true, and the pieces of each
//! thing Max said.

use imbl::OrdMap;

use super::State;
use crate::cut::{Piece, To};
use crate::delivery::{Content, Delivery};
use crate::fact::{Author, Fact, Rejected, Stated};
use crate::id::{DeliveryId, EventId, Timestamp};
use crate::words::SayingId;

/// What the brain holds of the box.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Pieces {
    pieces: OrdMap<EventId, Piece>,
    /// Each saying's pieces, by where their ranges start.
    of: OrdMap<SayingId, OrdMap<u32, EventId>>,
    /// Pieces on his list that he said are done, and when.
    done: OrdMap<EventId, Timestamp>,
}

impl State {
    /// Whether `by` may state this fact of the box, or `None` if it is not
    /// one. The brain cuts for the splitter; his face cuts what is left,
    /// places and sends.
    pub(super) fn authorised_box(by: &Author, fact: &Fact) -> Option<bool> {
        Some(match fact {
            Fact::Cut(_) => matches!(by, Author::Brain | Author::Max),
            Fact::Placed(_) | Fact::Sent(_) => matches!(by, Author::Max),
            _ => return None,
        })
    }

    pub(super) fn fold_box(&mut self, fact: &Fact, record: &Stated) -> Result<(), Rejected> {
        let now = record.at;
        match fact {
            Fact::Cut(cut) => {
                let span = &cut.span;
                self.heard_by(&span.saying).ok_or(Rejected::Unknown)?;
                if span.version != span.saying.words || span.range.is_empty() {
                    return Err(Rejected::NotForTask);
                }
                self.place(cut.to)?;
                let overlaps = (self.pieces(&span.saying)).any(|p| {
                    let range = &p.cut.span.range;
                    range.start < span.range.end && span.range.start < range.end
                });
                if overlaps {
                    return Err(Rejected::Overlaps);
                }
                let piece = Piece {
                    id: record.event,
                    cut: cut.clone(),
                    at: now,
                    changed: now,
                    sent: None,
                };
                let of = self.boxed.of.entry(span.saying).or_default();
                of.insert(span.range.start, record.event);
                self.boxed.pieces.insert(record.event, piece);
            }
            Fact::Placed(placed) => {
                let mut piece = self.piece(placed.cut).ok_or(Rejected::Unknown)?.clone();
                if piece.sent.is_some() {
                    return Err(Rejected::Finished);
                }
                self.place(placed.to)?;
                piece.cut.to = placed.to;
                piece.changed = now;
                self.boxed.done.remove(&piece.id);
                self.boxed.pieces.insert(piece.id, piece);
            }
            Fact::Sent(sent) => {
                let mut piece = self.piece(sent.cut).ok_or(Rejected::Unknown)?.clone();
                if piece.sent.is_some() {
                    return Err(Rejected::Exists);
                }
                let To::Chat(to) = piece.cut.to else {
                    return Err(Rejected::NotForTask);
                };
                let delivery = Delivery {
                    id: DeliveryId(record.event),
                    to,
                    content: Content::Words(piece.cut.words),
                };
                let carried = Fact::Delivery(delivery.clone());
                let carrying = Stated {
                    fact: &carried,
                    ..record.clone()
                };
                self.deliver_piece(&delivery, &carrying)?;
                piece.sent = Some((delivery.id, now));
                self.boxed.pieces.insert(piece.id, piece);
            }
            _ => unreachable!("fold_box is given only the box's facts"),
        }
        Ok(())
    }

    /// Whether a piece can be placed at `to`: a chat must exist.
    fn place(&self, to: To) -> Result<(), Rejected> {
        match to {
            To::Chat(task) if !self.tasks.contains_key(&task) => Err(Rejected::Unknown),
            _ => Ok(()),
        }
    }

    /// He says a piece on his list is done: it leaves the list.
    pub(super) fn finish_piece(&mut self, id: EventId, now: Timestamp) -> Result<(), Rejected> {
        let kept = self.piece(id).is_some_and(|p| p.cut.to == To::Kept);
        if !kept || self.boxed.done.contains_key(&id) {
            return Err(Rejected::NotOwed);
        }
        self.boxed.done.insert(id, now);
        Ok(())
    }

    /// His word that a kept piece is done, taken back: he owes it again.
    pub(super) fn unfinish_piece(&mut self, id: EventId) {
        self.boxed.done.remove(&id);
    }

    /// A piece, its place the newest he gave it.
    pub fn piece(&self, id: EventId) -> Option<&Piece> {
        self.boxed.pieces.get(&id)
    }

    /// The pieces cut from one thing he said, in the order of their
    /// ranges. The bytes none covers are what is still uncut.
    pub fn pieces(&self, saying: &SayingId) -> impl Iterator<Item = &Piece> {
        (self.boxed.of.get(saying).into_iter())
            .flat_map(|of| of.values())
            .filter_map(|id| self.boxed.pieces.get(id))
    }

    /// The pieces on his list he has not said are done: lines he owes.
    pub(super) fn kept(&self) -> impl Iterator<Item = &Piece> {
        (self.boxed.pieces.values())
            .filter(|p| p.cut.to == To::Kept && !self.boxed.done.contains_key(&p.id))
    }
}
