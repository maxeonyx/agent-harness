use std::collections::BTreeMap;
use std::convert::Infallible;
use std::fmt;

use crate::record::{Record, Schema};
use crate::time::Time;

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
/// records after `n` are exactly what it lacks. Only code that folds as the
/// code that wrote it does reads it: other code may fold the same records
/// differently, and refolds them.
#[derive(Clone, Debug, PartialEq)]
pub struct Seed {
    /// The decider's own record it is the state as of.
    pub n: u64,
    /// The code that folded it, in the embedding's words: what it may be
    /// read by.
    pub fold: String,
    /// The working state, as the decider encodes it.
    pub bytes: Vec<u8>,
}

/// Storage a decider opens from: its records, and seeds of its state.
pub trait Seeds<S: Schema>: Storage<S> {
    /// The newest seed of `fold`, if any.
    fn newest(&self, fold: &str) -> Result<Option<Seed>, Self::Error>;

    /// The records of `after`'s replica after it, and the records they
    /// include, in any order.
    fn after(&self, after: Time) -> Result<Vec<Record<S>>, Self::Error>;

    /// [`Storage::commit`], keeping `seed` in the same transaction, in place
    /// of every seed but the newest of one other fold: the code it may go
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
    fn newest(&self, fold: &str) -> Result<Option<Seed>, Infallible> {
        Ok((self.seeds.iter().rev())
            .find(|s| s.fold == fold)
            .cloned())
    }

    fn after(&self, after: Time) -> Result<Vec<Record<S>>, Infallible> {
        let tail = self
            .records
            .range(after..)
            .skip_while(|(at, _)| **at == after);
        let tail: Vec<_> = (tail.map(|(_, r)| r))
            .take_while(|r| r.at.replica == after.replica)
            .collect();
        let included = (tail.iter()).filter_map(|r| self.records.get(&r.includes()?));
        Ok(included.chain(tail.iter().copied()).cloned().collect())
    }

    fn commit_seeded(
        &mut self,
        put: &[Record<S>],
        drop: &[Time],
        seed: &Seed,
    ) -> Result<(), Infallible> {
        self.commit(put, drop)?;
        let other = (self.seeds.iter().rev()).find(|s| s.fold != seed.fold);
        self.seeds = other.cloned().into_iter().chain([seed.clone()]).collect();
        Ok(())
    }
}
