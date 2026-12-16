//! The harness as one schema on the substrate: what its replicas say, and how
//! long the brain keeps it.

use harness_substrate::{Decider, Durability, Folding, Schema, Time};
use serde::{Deserialize, Serialize};

use crate::draft::DraftEvent;
use crate::fact::{Batch, Fact, Refusal};
use crate::id::{DeliveryId, ReplicaId};
use crate::outside::{Outcome, PersonId, Source, Thing};
use crate::state::State;

/// The harness's [`Schema`]: every replica says a [`Batch`] of [`Fact`]s, the
/// brain folds them into [`State`], and refuses with a [`Refusal`].
///
/// **Concept.** The one vocabulary of the brain, its limbs and Max's faces,
/// on the one data flow. Who said a record is derived from where it came
/// from; what each author may say is checked by the fold; the values a
/// record's facts name travel with it. The brain is the only
/// decider, so it owns every object two replicas could act on at once: a
/// task's life, a call's place in it, a draft. A limb decides only what is
/// its own (how a call it ran ended), and its outcome merges with the
/// brain's view by a join: a call the brain settled as unknown takes the
/// limb's real outcome when it arrives.
///
/// **Vision.** One derived data flow shared by the brain, the face and each
/// limb; the brain reads nothing but its own records; sessions as programs
/// that a new build folds without re-judging what an older one decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Harness;

/// The brain: the harness's decider.
pub type Brain<St> = Decider<Harness, St>;

/// One record of the harness: a replica's batch, or the brain including one.
pub type Record = harness_substrate::Record<Harness>;

/// What a record kept only as the newest of its kind is the newest of.
///
/// Only facts no rule reads the history of are here, since after
/// collection the brain folds only the newest: what an earlier build's face
/// said it showed, a draft's text (a Send carries the words it sends), a clock moving on, a
/// reader's pass over a source (the newest of each outcome kind), an import's
/// watermark that passed no words, what Max knows of a gap or a person.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Key {
    /// What an earlier build's face said it showed ([`Fact::Focus`], read as
    /// nothing): only each face's newest is kept, so what such a face sends,
    /// and what is already stored, stays one record per face.
    Focus(ReplicaId),
    /// One draft's text, whichever face typed it.
    Draft(DeliveryId),
    /// A record that says nothing but its place's clock.
    Clock(ReplicaId),
    /// A source's newest sweep of one outcome kind: the last that read it,
    /// and the last that could not.
    Sweep(Source, SweepKind),
    /// A log's newest watermark whose batch carries no sayings.
    Tail(Thing),
    /// What is known of a source no code reads.
    Blind(Source),
    /// One person.
    Person(PersonId),
}

/// The kind of a [`crate::outside::Sweep`]'s outcome, which its record is the
/// newest of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SweepKind {
    Read,
    Unseen,
}

impl SweepKind {
    pub fn of(outcome: &Outcome) -> SweepKind {
        match outcome {
            Outcome::Read { .. } => SweepKind::Read,
            Outcome::Unseen(_) => SweepKind::Unseen,
        }
    }
}

impl Schema for Harness {
    type Said = Batch;
    type Refusal = Refusal;
    type State = State;
    type Key = Key;

    /// Kept, unless every fact but its [`Fact::Seen`] is the newest of one
    /// key. An act carries its `Seen`, so what Max had seen is kept with
    /// what he did; a watermark stated with the sayings it passes is kept
    /// with them, since the sayings are.
    fn durability(at: Time, said: &Batch) -> Durability<Key> {
        let mut key = None;
        for fact in &said.facts {
            let this = match fact {
                Fact::Seen(_) => continue,
                Fact::Focus(_) => Key::Focus(at.replica),
                Fact::Draft(id, DraftEvent::Text(_)) => Key::Draft(*id),
                Fact::Sweep(sweep) => {
                    Key::Sweep(sweep.source.clone(), SweepKind::of(&sweep.outcome))
                }
                Fact::Tail(tail) => Key::Tail(tail.thing.clone()),
                Fact::Blind(blind) => Key::Blind(blind.source.clone()),
                Fact::Person(person) => Key::Person(person.id),
                _ => return Durability::Kept,
            };
            if key.as_ref().is_some_and(|key| *key != this) {
                return Durability::Kept;
            }
            key = Some(this);
        }
        Durability::Latest(key.unwrap_or(Key::Clock(at.replica)))
    }

    /// A seed as the brain starts shutting down, so the next brain of
    /// this build folds only the records the drain wrote.
    fn seeds(said: &Batch) -> bool {
        (said.facts.iter()).any(|f| matches!(f, Fact::Shutdown { .. }))
    }

    fn fold(state: &mut State, folding: Folding<'_, Harness>) -> Result<(), Refusal> {
        state.fold(folding)
    }

    fn admit(state: &State, folding: Folding<'_, Harness>) -> Result<(), Refusal> {
        state.admit(folding)
    }

    fn refused(state: &mut State, folding: Folding<'_, Harness>, why: &Refusal) {
        state.refused(folding, why)
    }
}
