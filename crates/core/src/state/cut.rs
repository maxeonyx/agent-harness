//! The fold of the box ([`crate::cut`]): what [`Fact::Cut`],
//! [`Fact::Placed`] and [`Fact::Sent`] make true, and the pieces of each
//! thing Max said.

use imbl::{OrdMap, OrdSet};

use super::State;
use crate::cut::{Piece, SPLITTER, To, text, uncut};
use crate::delivery::{Content, Delivery};
use crate::fact::{Author, Fact, Rejected, Stated};
use crate::id::{DeliveryId, EventId, TaskId, ValueId};
use crate::task::{Mode, Scope, Task};
use crate::value::Bytes;
use crate::words::SayingId;

/// What the brain holds of the box.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Pieces {
    pieces: OrdMap<EventId, Piece>,
    /// Each saying's pieces, by where their ranges start.
    of: OrdMap<SayingId, OrdMap<u32, EventId>>,
    /// The sayings cut to the end: nothing of them is uncut.
    whole: OrdSet<SayingId>,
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
        // The bytes named `id` that the record carries.
        let carried = |id: ValueId| (record.values.iter()).find(|v| v.id() == id);
        match fact {
            Fact::Cut(cut) => {
                let span = &cut.span;
                let hearer = self.heard_by(&span.saying).and_then(|t| self.tasks.get(&t));
                if !hearer.is_some_and(|t| self.splits(t)) {
                    return Err(Rejected::Unknown);
                }
                if span.version != span.saying.words {
                    return Err(Rejected::NotForTask);
                }
                let words = carried(span.version).ok_or(Rejected::Missing(span.version))?;
                let words = std::str::from_utf8(words).map_err(|_| Rejected::Outside)?;
                let piece = text(words, &span.range).filter(|t| !t.is_empty());
                let piece = piece.ok_or(Rejected::Outside)?;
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
                    words: Bytes::from(piece).id(),
                    at: now,
                    changed: now,
                    his: matches!(record.by, Author::Max),
                    sent: None,
                };
                let of = self.boxed.of.entry(span.saying).or_default();
                of.insert(span.range.start, record.event);
                let ranges = (of.values().filter_map(|id| self.boxed.pieces.get(id)))
                    .map(|p| p.cut.span.range.clone())
                    .chain(std::iter::once(span.range.clone()));
                let mut ranges: Vec<_> = ranges.collect();
                ranges.sort_by_key(|r| r.start);
                if uncut(words, ranges).is_empty() {
                    self.boxed.whole.insert(span.saying);
                }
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
                piece.his = true;
                self.boxed.pieces.insert(piece.id, piece);
            }
            Fact::Sent(sent) => {
                let mut piece = self.piece(sent.cut).ok_or(Rejected::Unknown)?.clone();
                if piece.sent.is_some() {
                    return Err(Rejected::Exists);
                }
                let to = sent.to;
                if piece.cut.to != To::Chat(to) {
                    return Err(Rejected::Moved);
                }
                self.place(piece.cut.to)?;
                carried(piece.words).ok_or(Rejected::Missing(piece.words))?;
                let delivery = Delivery {
                    id: DeliveryId(record.event),
                    to,
                    content: Content::Words(piece.words),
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

    /// Whether a piece can be placed at `to`: a chat must be one of his
    /// open ones.
    fn place(&self, to: To) -> Result<(), Rejected> {
        match to {
            To::Chat(task) if !self.open_chat(task) => Err(Rejected::NotOpen),
            _ => Ok(()),
        }
    }

    /// Whether `task` is one of Max's open chats: one he started, talking
    /// with him, not done. Never a splitter, which stands, nor an agent an
    /// agent started.
    pub fn open_chat(&self, task: TaskId) -> bool {
        (self.tasks.get(&task)).is_some_and(|t| {
            t.by.is_none() && t.scope == Scope::Max && t.mode == Mode::UserFacing && !t.is_done()
        })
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

    /// Whether `task` is a splitter's.
    pub fn splits(&self, task: &Task) -> bool {
        self.role(task.role).is_some_and(|r| r.name == SPLITTER)
    }

    /// The stretch a splitter was started for: its mandate, as he said it.
    pub fn stretch(task: &Task) -> SayingId {
        SayingId {
            at: task.created.at,
            words: task.mandate.text,
        }
    }

    /// Whether every word of `saying` is in a piece.
    pub fn whole(&self, saying: &SayingId) -> bool {
        self.boxed.whole.contains(saying)
    }
}
