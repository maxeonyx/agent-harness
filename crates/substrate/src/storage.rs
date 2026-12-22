use std::collections::BTreeMap;
use std::convert::Infallible;
use std::fmt;

use crate::record::{Record, Schema};
use crate::time::{ReplicaId, Time};

/// Where a replica keeps the records it holds: its own, and those it has
/// included. The brain's is SQLite, a limb's its state directory, a tab's
/// IndexedDB.
///
/// **Concept.** A set of records keyed by time, changed atomically. The
/// substrate decides what to keep and calls [`Storage::commit`] before it
/// lets anything take effect, so a replica never acts on a record it has not
/// stored, and a crash at any point leaves storage as of a whole commit.
pub trait Storage<S: Schema> {
    type Error: fmt::Debug;

    /// Every record held, in any order.
    fn load(&self) -> Result<Vec<Record<S>>, Self::Error>;

    /// Add `put` and remove `drop`, in one transaction.
    fn commit(&mut self, put: &[Record<S>], drop: &[Time]) -> Result<(), Self::Error>;
}

/// A decider's whole working state as of one of its own records: what it
/// opens from instead of folding every record before it.
///
/// **Concept.** A cache of the fold, never a fact: the state at record `n`
/// is what folding every record up to `n` gives, so a seed can always be
/// rebuilt from the records and dropped for a newer one. It is stored in the
/// same commit as its record, so it is never ahead of the records and the
/// records after `n` are exactly what it lacks. Only the build that wrote
/// it reads it: another build may fold the same records differently, and
/// refolds them.
#[derive(Clone, Debug, PartialEq)]
pub struct Seed {
    /// The decider's own record it is the state as of.
    pub n: u64,
    /// The build that folded it, in the embedding's words.
    pub build: String,
    /// The working state, as the decider encodes it.
    pub bytes: Vec<u8>,
}

/// Storage a decider opens from: its records, and seeds of its state.
pub trait Seeds<S: Schema>: Storage<S> {
    /// The newest seed `build` wrote, if any.
    fn newest(&self, build: &str) -> Result<Option<Seed>, Self::Error>;

    /// The number of `replica`'s newest record held, or 0 for none.
    fn head(&self, replica: ReplicaId) -> Result<u64, Self::Error>;

    /// Give `each` every record of `after`'s replica after it, in order,
    /// each with the record it includes, if that is held. They are what
    /// storage holds at one moment, and it keeps none of them in memory:
    /// what a decider folds may be far larger than what it amounts to.
    fn after(
        &self,
        after: Time,
        each: &mut dyn FnMut(Record<S>, Option<Record<S>>),
    ) -> Result<(), Self::Error>;

    /// [`Storage::commit`], keeping `seed` in the same transaction, in place
    /// of every seed but the newest of one other build: the build it may go
    /// back to.
    fn commit_seeded(
        &mut self,
        put: &[Record<S>],
        drop: &[Time],
        seed: &Seed,
    ) -> Result<(), Self::Error>;
}

/// Storage in memory: a replica's storage for a demonstration, and a replica
/// that is gone when its process is (a tab without IndexedDB). Cloning it
/// is a crash: the clone opens as the replica would after a restart.
#[derive(Clone, Debug)]
pub struct Memory<S: Schema> {
    records: BTreeMap<Time, Record<S>>,
    seeds: Vec<Seed>,
}

impl<S: Schema> Default for Memory<S> {
    fn default() -> Self {
        Memory {
            records: BTreeMap::new(),
            seeds: Vec::new(),
        }
    }
}

impl<S: Schema> Memory<S> {
    /// Every record held, by time.
    pub fn records(&self) -> impl Iterator<Item = &Record<S>> {
        self.records.values()
    }
}

impl<S: Schema> Storage<S> for Memory<S> {
    type Error = Infallible;

    fn load(&self) -> Result<Vec<Record<S>>, Infallible> {
        Ok(self.records.values().cloned().collect())
    }

    fn commit(&mut self, put: &[Record<S>], drop: &[Time]) -> Result<(), Infallible> {
        for time in drop {
            self.records.remove(time);
        }
        for record in put {
            self.records.insert(record.at, record.clone());
        }
        Ok(())
    }
}

impl<S: Schema> Seeds<S> for Memory<S> {
    fn newest(&self, build: &str) -> Result<Option<Seed>, Infallible> {
        Ok((self.seeds.iter().rev())
            .find(|s| s.build == build)
            .cloned())
    }

    fn head(&self, replica: ReplicaId) -> Result<u64, Infallible> {
        let own = self.records.keys().filter(|at| at.replica == replica);
        Ok(own.map(|at| at.n).max().unwrap_or(0))
    }

    fn after(
        &self,
        after: Time,
        each: &mut dyn FnMut(Record<S>, Option<Record<S>>),
    ) -> Result<(), Infallible> {
        let tail = self
            .records
            .range(after..)
            .skip_while(|(at, _)| **at == after)
            .take_while(|(at, _)| at.replica == after.replica);
        for (_, record) in tail {
            let of = record.includes().and_then(|of| self.records.get(&of));
            each(record.clone(), of.cloned());
        }
        Ok(())
    }

    fn commit_seeded(
        &mut self,
        put: &[Record<S>],
        drop: &[Time],
        seed: &Seed,
    ) -> Result<(), Infallible> {
        self.commit(put, drop)?;
        let other = (self.seeds.iter().rev()).find(|s| s.build != seed.build);
        self.seeds = other.cloned().into_iter().chain([seed.clone()]).collect();
        Ok(())
    }
}
