//! Max's rulings: what he decides, which takes effect at once.
//!
//! **Concept.** A ruling is a fact he states, as against a weight he
//! guesses ([`crate::goal::Quantity::is_weight`]): park this, drop that,
//! this is urgent today, I'm away, I'm in a meeting, decisions of this kind
//! are mine. It applies at once, everywhere it bears. It is an item
//! ([`crate::item::Body::Ruling`]) whose basis is his own act, his words as
//! heard, or an import of what he decided; an agent's inference is never a
//! ruling. Rulings are never revised: a later one replaces an earlier one's
//! effect (resume after park), so the record of what he decided, and when,
//! stays whole.
//!
//! **Read-back.** Only what can be undone acts before he confirms. A ruling
//! heard from his words, or imported, shows as heard with an undo, and acts
//! as far as [`Ruling::acts`] says; the rest waits for a one-line read-back
//! he confirms by a press or by typing. A hedged one ("probably park X") is
//! a remark until he confirms it, and nothing of it acts (1.2.3, 1.3.3).

use serde::{Deserialize, Serialize};

use crate::id::{ItemId, Timestamp, ValueId};
use crate::item::{Circle, Known, Thing};
use crate::order::Day;

/// One decision of his.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ruling {
    /// Keep the need, let go of the work (2.3), with why, if he gave one,
    /// and what would bring it forward (11.2: a no says why and where the
    /// idea went). No new attempt starts. Its live attempts take one tidy-up
    /// turn that writes up what was done and learned into the goal's note
    /// and release what they held (workdirs, branches, claims, usage), then
    /// end: heard, only on his read-back. Every remake looks at it again
    /// without him (2.4, 2.9).
    Park {
        goal: ItemId,
        why: Option<ValueId>,
        revisit: Vec<Trigger>,
    },
    /// Let it go, with why (2.8). Its attempts end the same way.
    Drop { goal: ItemId, why: DropWhy },
    /// Back on.
    Resume { goal: ItemId },
    /// Done, on his word, where nothing else can see it.
    Met { goal: ItemId },
    /// It goes in front today, in the band ("telling the system about an
    /// urgent task today is not arguing", 11.3).
    Urgent { goal: ItemId, day: Day },
    /// He is away. Each question goes to the advocate, whose answer stands
    /// in only where code says the act can be undone
    /// ([`crate::gate::may_stand_in`]); what cannot be undone or reaches
    /// another person waits for him, and so does every default, since
    /// default clocks count his working time. No numbers are issued. His
    /// return is a planning remake; what stood in for him arrives in its one
    /// summary as differences, with a sample code chose shown in full
    /// (13.5.1), not as a pile to approve.
    Away { from: Day, until: Day },
    /// He is in a meeting until then: nothing is pushed to him, and default
    /// clocks stop. It ends by itself at `until`: the first is now plus his
    /// [`Ruling::MeetingLength`]; one press states it again with a later
    /// `until`; his word ends it (`until` now). No calendar can be read, so
    /// he says it.
    Meeting { until: Timestamp },
    /// How long a meeting lasts when he says he is in one, set once.
    MeetingLength { minutes: u16 },
    /// How decisions of this kind reach him (10, 12.11, 13.6).
    Tier { scope: Scope, tier: Tier },
    /// Of two statements that disagree, this one is retired, by name, and
    /// `keep` stands (3.4). Only he retires what rests on his words; code
    /// and agents propose it ([`crate::gate::Clash`]) and never settle it.
    Retire {
        item: ItemId,
        keep: Option<ItemId>,
        why: Option<ValueId>,
    },
    /// Anything else he decided about some items, citing his words. Rules
    /// of knowledge proper arrive as their own kind later.
    Note { on: Vec<ItemId>, text: ValueId },
}

/// How much of a ruling acts before his read-back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Early {
    /// All of it: it only stops, holds or reorders, and his undo restores
    /// everything.
    Whole,
    /// What can be undone: it shows as heard and no new attempt starts; what
    /// cannot be undone (ending live attempts, releasing what they hold)
    /// waits for his read-back.
    Part,
    /// Nothing: it lets something go ahead, or it is a remark.
    Nothing,
}

impl Ruling {
    /// How much of it acts on this basis before his read-back.
    pub fn acts(&self, known: Known) -> Early {
        match known {
            _ if known.confirmed() => Early::Whole,
            Known::Heard { hedged: true, .. } => Early::Nothing,
            Known::Said(_) | Known::Heard { .. } | Known::Imported { .. } => self.unconfirmed(),
            Known::Seen | Known::WorkedOut | Known::Assumed => Early::Nothing,
        }
    }

    fn unconfirmed(&self) -> Early {
        match self {
            Ruling::Park { .. } | Ruling::Drop { .. } | Ruling::Met { .. } => Early::Part,
            Ruling::Urgent { .. }
            | Ruling::Away { .. }
            | Ruling::Meeting { .. }
            | Ruling::MeetingLength { .. }
            | Ruling::Note { .. } => Early::Whole,
            Ruling::Tier { tier, .. } if *tier == Tier::Wait => Early::Whole,
            Ruling::Tier { .. } | Ruling::Resume { .. } | Ruling::Retire { .. } => Early::Nothing,
        }
    }
}

/// What brings a parked goal forward (2.5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Trigger {
    /// A date.
    At(Timestamp),
    /// Another goal is met.
    Met(ItemId),
    /// An outside thing changes.
    Read(Thing),
    /// Someone asks for it.
    Asked,
}

/// Why a goal was let go (2.8).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DropWhy {
    /// His reason, in his words.
    Reason(ValueId),
    /// It was never going to be reached (2.8.1). The planner raises this as
    /// an ask with no default: dropping something he wanted trades goals.
    NeverReached,
    /// What it served changed or went (2.8.2). Derived when everything it
    /// serves is dropped.
    ServedChanged,
    /// Another goal gets to the same want a better way.
    Replaced(ItemId),
    /// Dropped on purpose, to free time for something else (2.8.3).
    ToFreeTime,
    /// Someone asked it of him and he declined; they are told.
    Declined,
    /// Its stater took it back ([`crate::item::ItemEvent::Withdrawn`]).
    /// Derived, never ruled.
    Withdrawn,
}

/// What a decision puts at stake.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Stake {
    /// It cannot be undone.
    Irreversible,
    /// It reaches people in this circle and beyond.
    Outward(Circle),
    /// It goes out under his name.
    InHisName,
    /// It gives up one goal of his for another.
    TradesGoals,
    Money,
}

/// Which decisions a tier ruling covers.
///
/// **Concept.** A stake alone is too wide a key: he could not rule "merge
/// my own approved, green pull request: decide and tell" without loosening
/// every outward act. So a scope may name a kind of decision, `act`, by a
/// short name an ask also carries ([`crate::gate::Ask::act`]): "merge own
/// approved green PR". The asker claims the kind and cites the reading
/// that shows it (approved, checks green, his); a checker can test the
/// claim. With `act` empty it covers every decision with the stake.
///
/// **Undesigned.** What a kind of decision is (its vocabulary, who coins a
/// name, how a claim is tested) is not designed here: this is the smallest
/// key that lets him rule the case above.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Scope {
    pub stake: Stake,
    pub act: Option<String>,
}

/// How a decision of a scope reaches him. Unruled, an ask with any stake
/// waits for him, and one with none may take a default.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tier {
    /// An agent decides, and its hand-back leads with what it decided
    /// alone ([`crate::gate::HandBack`]).
    DecideAndTell,
    /// An ask, with a default that takes effect after this many minutes of
    /// his working time: outside meetings and away, never the wall clock.
    Default { after_working_minutes: u32 },
    /// An ask that waits for him.
    Wait,
}
