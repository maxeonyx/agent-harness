//! Max's rulings: what he decides, which takes effect at once.
//!
//! **Concept.** A ruling is a fact he states, as against a weight he
//! guesses ([`crate::goal::Quantity::is_weight`]): park this, drop that,
//! this is urgent today, I'm away, decisions with this stake are mine. It
//! applies at once, everywhere it bears. It is an item
//! ([`crate::item::Body::Ruling`]) whose basis is his own act or his words
//! as heard; an agent's inference is never a ruling. Rulings are never
//! revised: a later one replaces an earlier one's effect (resume after
//! park), so the record of what he decided, and when, stays whole.
//!
//! A ruling taken from a dictation shows as heard, with an undo. One that
//! lets an agent do something it could not before ([`Ruling::grants`])
//! first goes back to him as a one-line read-back, an ask he answers, and
//! takes effect only on his yes.

use serde::{Deserialize, Serialize};

use crate::id::{ItemId, Timestamp};
use crate::item::Circle;
use crate::order::Day;
use crate::source::ItemKey;

/// One decision of his.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ruling {
    /// Keep the need, let go of the work (2.3). Its live attempts take one
    /// tidy-up turn that writes up what was done and learned into the
    /// goal's note and release what they held (workdirs, branches, claims,
    /// usage), then end; the goal waits with what would bring it forward.
    /// Every remake looks at it again without him and says why it stayed
    /// (2.4, 2.9).
    Park { goal: ItemId, revisit: Vec<Trigger> },
    /// Let it go, with why (2.8). Its attempts end the same way.
    Drop { goal: ItemId, why: DropWhy },
    /// Back on.
    Resume { goal: ItemId },
    /// Done, on his word, where nothing else can see it.
    Met { goal: ItemId },
    /// It goes in front today, above the numbers ("telling the system about
    /// an urgent task today is not arguing", 11.3).
    Urgent { goal: ItemId, day: Day },
    /// He is away: no numbers are issued, asks that allow it take their
    /// defaults or the advocate's stand-in, and his return is a remake.
    Away { from: Day, until: Day },
    /// How decisions with this stake reach him (10, 12.11).
    Tier { when: Stake, tier: Tier },
    /// Anything else he decided about some items, in one sentence, citing
    /// his words. Rules of knowledge proper arrive as their own kind later.
    Note { on: Vec<ItemId>, text: String },
}

impl Ruling {
    /// Whether it lets an agent do something new, so that, heard from a
    /// dictation, it waits for his read-back before it takes effect.
    pub fn grants(&self) -> bool {
        match self {
            Ruling::Resume { .. } | Ruling::Away { .. } => true,
            Ruling::Tier { tier, .. } => *tier != Tier::Wait,
            Ruling::Park { .. }
            | Ruling::Drop { .. }
            | Ruling::Met { .. }
            | Ruling::Urgent { .. }
            | Ruling::Note { .. } => false,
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
    Read(ItemKey),
    /// Someone asks for it.
    Asked,
}

/// Why a goal was let go (2.8).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DropWhy {
    /// His reason, in a few words.
    Reason(String),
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
    /// Its stater took it back ([`crate::item::ItemEvent::Withdrawn`]).
    /// Derived, never ruled.
    Withdrawn,
}

/// What a decision puts at stake, which decides how it reaches him.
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

/// How a decision with a stake reaches him. Unruled, an ask with any stake
/// waits for him, and one with none may take a default.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tier {
    /// An agent decides and tells him after.
    DecideAndTell,
    /// An ask, with a default that takes effect after this long.
    Default { after_hours: u32 },
    /// An ask that waits for him.
    Wait,
}
