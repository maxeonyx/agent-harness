use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::record::{Durability, Folding, Included, Record, Schema, Unread, What};
use crate::storage::{Seed, Seeds};
use crate::time::{ReplicaId, Time, Timestamp};

/// How many of its own records a decider writes between seeds: beside
/// what was said since its build last stopped, the most a reopening folds.
pub const SEED_EVERY: u64 = 5_000;

/// How many records a reopening folds between the copies of its working
/// state it goes back to when this build refuses a record: the most it
/// folds again for one refusal, and the most records it holds in memory.
const GO_BACK_EVERY: usize = 4_096;

/// The replica that decides: it folds its own records and its followers'
/// into one state, in one order of its own, and records that order.
///
/// **Concept.** On main, the brain. Every rule that two replicas could
/// otherwise break concurrently (a task ends once, a draft is delivered
/// once, a limb settles only its own calls) is checked here, in the order
/// this replica includes records, so concurrent acts never need merging: the
/// first included wins and the second is refused in band. A decider
/// holds what it includes for as long as its schema's [`Durability`] says,
/// and reopening folds exactly what it holds, following the verdicts it
/// recorded, so a restart, a relaunch onto a new build, and collection
/// leave the state the same. A reopening by the build that wrote a
/// [`Seed`] starts from the newest one and folds only the records after
/// it, which leaves the same state as folding them all ([`Open::Refold`]
/// shows it).
///
/// **Vision.** One decider per object (the overview's aspect 3), and on
/// main the brain owns every shared object; a brain that "picks up where it
/// left off"; Bailis's invariant confluence: what merges needs no decider,
/// and what does not is decided by the one replica that owns it.
pub struct Decider<S: Schema, St: Seeds<S>> {
    here: ReplicaId,
    next: u64,
    working: Working<S>,
    /// The build folding, in the embedding's words: the seeds it writes
    /// are its, and it opens only from its own.
    build: String,
    storage: St,
}

/// Everything a decider derives from the records it holds, and all a
/// [`Seed`] holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(bound = "")]
struct Working<S: Schema> {
    state: S::State,
    standing: BTreeMap<ReplicaId, Standing<S::Refusal>>,
    /// The record holding each [`Durability::Latest`] key.
    latest: BTreeMap<S::Key, Holder>,
    /// Each follower's newest [`Included`], which says how far it was
    /// included, so it is kept even once its record is collected.
    last: BTreeMap<ReplicaId, Last>,
}

/// How a decider opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Open {
    /// From the newest seed its build wrote, folding only the records
    /// after it; from scratch if there is none.
    Seeded,
    /// From scratch, folding every record held, and from a seed too, to
    /// show the two agree: the newest its build wrote, or else one taken
    /// halfway through the records and read back as a stored one is. If
    /// they disagree, it opens to the refold and says so
    /// ([`Diverged::Seed`]).
    Refold,
}

/// What opening a decider did.
#[derive(Clone, Debug, PartialEq)]
pub struct Opened<R> {
    /// Each record it skips, and a seed that disagrees with the records.
    pub divergences: Vec<Divergence<R>>,
    /// The seed it opened from, or with [`Open::Refold`] checked, by its
    /// record.
    pub seed: Option<u64>,
    /// How many of its own records it folded.
    pub folded: usize,
}

/// How far a decider has included one follower, and what it refused: the
/// part of a decider's state every view to that follower carries.
///
/// **Concept.** The follower's half of causality. A follower's record `n`
/// is pending until `upto` reaches it, then included, or refused with the
/// reason the decider recorded. That is how a tab knows its act is in
/// without being told: it holds a view as of a decider time that includes
/// it. Derived from the decider's [`Included`] records, never stated.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(bound(serialize = "R: Serialize", deserialize = "R: Deserialize<'de>"))]
pub struct Standing<R> {
    /// The follower's newest record included.
    pub upto: u64,
    /// Each included record the rules refused, by its `n`.
    pub refused: BTreeMap<u64, R>,
}

/// Where one of a follower's records stands with its decider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status<'a, R> {
    /// Not yet included: in flight, or the decider is away.
    Pending,
    /// Included and folded.
    Included,
    /// Included and refused: it is held as a fact and had no effect.
    Refused(&'a R),
}

/// A record this build does not fold as the build that included it did.
/// Reopening skips it, so the state is this build's reading of the past;
/// the record stays, so the build that wrote it still reads it as before.
#[derive(Clone, Debug, PartialEq)]
pub struct Divergence<R> {
    pub at: Time,
    pub why: Diverged<R>,
}

/// Why a record is skipped on reopening.
#[derive(Clone, Debug, PartialEq)]
pub enum Diverged<R> {
    /// The recorded verdict accepted it; this build's fold refuses it.
    Refused(R),
    /// This build cannot read it, or the receipt that included it
    /// ([`crate::Unread`]).
    Unread(String),
    /// The seed as of it does not load, or opening from it does not give
    /// what folding every record gives: the decider opened from the
    /// records instead.
    Seed(String),
}

impl<R: std::fmt::Display> std::fmt::Display for Diverged<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Diverged::Refused(why) => write!(f, "this build refuses it: {why}"),
            Diverged::Unread(why) => write!(f, "this build cannot read it: {why}"),
            Diverged::Seed(why) => write!(f, "its seed: {why}"),
        }
    }
}

/// Why the decider did not write its own record.
#[derive(Debug)]
pub enum Error<R, E> {
    /// Its own fold refused it: a bug in whatever wrote it.
    Refused(R),
    Storage(E),
}

impl<R: std::fmt::Display, E: std::fmt::Display> std::fmt::Display for Error<R, E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Refused(why) => write!(f, "refused: {why}"),
            Error::Storage(e) => write!(f, "storage: {e}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Holder {
    at: Time,
    /// The decider's record that included it, if it is a follower's.
    included: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Last {
    n: u64,
    /// Whether the record it includes is still held.
    held: bool,
    refused: bool,
}

/// What one record does to what the decider holds, worked out before it is
/// stored and settled after.
#[derive(Clone)]
struct Plan<K> {
    drop: Vec<Time>,
    latest: Option<(K, Holder)>,
    orphan: Option<ReplicaId>,
    last: Option<(ReplicaId, Last)>,
}

impl<R> Default for Standing<R> {
    fn default() -> Self {
        Standing {
            upto: 0,
            refused: BTreeMap::new(),
        }
    }
}

impl<R> Standing<R> {
    /// Where the follower's record `n` stands.
    pub fn status(&self, n: u64) -> Status<'_, R> {
        if n > self.upto {
            Status::Pending
        } else {
            self.refused
                .get(&n)
                .map_or(Status::Included, Status::Refused)
        }
    }
}

fn unread<R>(at: Time, why: &str) -> Divergence<R> {
    Divergence {
        at,
        why: Diverged::Unread(why.to_owned()),
    }
}

/// The divergence a decider's own `record` is, with `of` the record it
/// includes, if this build cannot read what one of them says.
fn unreadable<S: Schema>(
    record: &Record<S>,
    of: Option<&Record<S>>,
) -> Option<Divergence<S::Refusal>> {
    match (&record.what, of.map(|of| (of.at, &of.what))) {
        (What::Unread(u), _) => Some(unread(record.at, &u.why)),
        (What::Included(_), Some((at, What::Unread(u)))) if u.of.is_none() => {
            Some(unread(at, &u.why))
        }
        _ => None,
    }
}

fn encode<S: Schema>(working: &Working<S>) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    ciborium::into_writer(working, &mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn decode<S: Schema>(bytes: &[u8]) -> Result<Working<S>, String> {
    ciborium::from_reader(bytes).map_err(|e| e.to_string())
}

fn seed_diverged<R>(here: ReplicaId, n: u64, why: String) -> Divergence<R> {
    Divergence {
        at: Time { replica: here, n },
        why: Diverged::Seed(why),
    }
}

impl<S: Schema> Default for Working<S> {
    fn default() -> Self {
        Working {
            state: S::State::default(),
            standing: BTreeMap::new(),
            latest: BTreeMap::new(),
            last: BTreeMap::new(),
        }
    }
}

impl<S: Schema> Working<S> {
    /// Fold `record`, the decider at `here`'s own, in place, with `of` the
    /// record it includes, if that is held: following the verdict recorded,
    /// or, to `skip` it, folding nothing it says. If this build refuses what
    /// the verdict accepted, that is the error, and the state is part way
    /// through the record.
    fn step(
        &mut self,
        here: ReplicaId,
        record: &Record<S>,
        of: Option<&Record<S>>,
        skip: bool,
    ) -> Result<(), S::Refusal> {
        // A receipt this build cannot read still includes its record,
        // as accepted: the verdict it holds is not this build's to know.
        let read;
        let (at, said_clock, what, included) = match &record.what {
            What::Included(included) => {
                let said_clock = of.map_or(record.clock, |of| of.clock);
                (
                    included.of,
                    said_clock,
                    of.map(|of| &of.what),
                    Some(included),
                )
            }
            What::Unread(Unread { of: Some(of), .. }) => {
                read = Included {
                    of: *of,
                    refused: None,
                };
                (*of, record.clock, None, Some(&read))
            }
            what => (record.at, record.clock, Some(what), None),
        };
        let mut durability = None;
        if let Some(What::Said(said)) = what {
            let folding = Folding {
                here: record.at,
                clock: record.clock,
                at,
                said_clock,
                said,
            };
            match included.and_then(|i| i.refused.as_ref()) {
                // The recorded verdict stands.
                Some(why) => S::refused(&mut self.state, folding, why),
                None if skip => {}
                None => {
                    S::fold(&mut self.state, folding)?;
                    durability = Some(S::durability(at, said));
                }
            }
        }
        let holder = Holder {
            at,
            included: included.map(|_| record.at.n),
        };
        let include = included.map(|i| (i.of.replica, i.refused.is_some()));
        let plan = self.plan(here, durability, holder, include);
        self.settle(plan);
        if let Some(included) = included {
            self.stand(included);
            if of.is_none()
                && let Some(last) = self.last.get_mut(&included.of.replica)
            {
                last.held = false;
            }
        }
        Ok(())
    }

    /// The first part of `self` that `other` does not equal.
    fn differs(&self, other: &Working<S>) -> Option<&'static str> {
        if self.state != other.state {
            Some("state")
        } else if self.standing != other.standing {
            Some("standing of its followers")
        } else if self.latest != other.latest {
            Some("record holding each latest key")
        } else if self.last != other.last {
            Some("newest receipt of each follower")
        } else {
            None
        }
    }

    fn stand(&mut self, included: &Included<S::Refusal>) {
        let standing = self.standing.entry(included.of.replica).or_default();
        standing.upto = included.of.n;
        if let Some(why) = &included.refused {
            standing.refused.insert(included.of.n, why.clone());
        }
    }

    /// What holding a record newly folded (`durability`, if it folded),
    /// and, for a follower's, its [`Included`], collects.
    fn plan(
        &self,
        here: ReplicaId,
        durability: Option<Durability<S::Key>>,
        holder: Holder,
        include: Option<(ReplicaId, bool)>,
    ) -> Plan<S::Key> {
        let time = |n| Time { replica: here, n };
        let mut plan = Plan {
            drop: Vec::new(),
            latest: None,
            orphan: None,
            last: None,
        };
        if let Some(Durability::Latest(key)) = durability {
            if let Some(old) = self.latest.get(&key) {
                plan.drop.push(old.at);
                if let Some(m) = old.included {
                    let replica = old.at.replica;
                    if self.last.get(&replica).is_some_and(|l| l.n == m) {
                        plan.orphan = Some(replica);
                    } else {
                        plan.drop.push(time(m));
                    }
                }
            }
            plan.latest = Some((key, holder));
        }
        if let (Some((replica, refused)), Some(n)) = (include, holder.included) {
            if let Some(last) = self.last.get(&replica) {
                let orphaned = plan.orphan == Some(replica) || !last.held;
                if orphaned && !last.refused {
                    plan.drop.push(time(last.n));
                    if plan.orphan == Some(replica) {
                        plan.orphan = None;
                    }
                }
            }
            let last = Last {
                n,
                held: true,
                refused,
            };
            plan.last = Some((replica, last));
        }
        plan
    }

    fn settle(&mut self, plan: Plan<S::Key>) {
        if let Some(replica) = plan.orphan
            && let Some(last) = self.last.get_mut(&replica)
        {
            last.held = false;
        }
        if let Some((key, holder)) = plan.latest {
            self.latest.insert(key, holder);
        }
        if let Some((replica, last)) = plan.last {
            self.last.insert(replica, last);
        }
    }
}

/// What folding a decider's records again gave ([`replay`]).
struct Replayed<S: Schema> {
    working: Working<S>,
    /// The state as of the record asked for.
    cut: Option<Working<S>>,
    /// The number of the decider's next record.
    next: u64,
    /// How many of its own records it folded.
    folded: usize,
    /// Each record it skipped.
    skipped: Vec<Divergence<S::Refusal>>,
}

/// Fold what `storage` holds of the decider at `here` after its record `n`
/// into `working`, its state as of `n`, following the verdicts it recorded.
/// With a `cut`, also what it was as of its record `cut`.
///
/// A recorded verdict almost always holds, so each record folds in place,
/// with no copy of the state to throw away, and is let go once a copy of the
/// state has it. When this build refuses a record the verdict accepted, the
/// state is part way through it: it goes back to the last copy, folds what
/// followed again up to the record, and skips it.
fn replay<S: Schema, St: Seeds<S>>(
    here: ReplicaId,
    storage: &St,
    n: u64,
    mut working: Working<S>,
    mut cut: Option<u64>,
) -> Result<Replayed<S>, St::Error> {
    let mut taken = None;
    let mut last = n;
    let mut folded = 0;
    let mut skipped = Vec::new();
    let mut back = working.clone();
    let mut since = Vec::new();
    storage.after(Time { replica: here, n }, &mut |record, of| {
        if cut.is_some_and(|cut| record.at.n > cut) {
            taken = Some(working.clone());
            cut = None;
        }
        skipped.extend(unreadable(&record, of.as_ref()));
        let refused = working.step(here, &record, of.as_ref(), false).err();
        last = record.at.n;
        folded += 1;
        since.push((record, of));
        if let Some(why) = &refused {
            working = std::mem::take(&mut back);
            for (i, (record, of)) in since.iter().enumerate() {
                let skip = i + 1 == since.len();
                working.step(here, record, of.as_ref(), skip).expect(
                    "the fold depends on the state and the record alone, and from this state \
                     each record before the refused one folded",
                );
            }
            let (record, of) = since.last().expect("the refused record was pushed");
            skipped.push(Divergence {
                at: of.as_ref().map_or(record.at, |of| of.at),
                why: Diverged::Refused(why.clone()),
            });
        }
        if refused.is_some() || since.len() == GO_BACK_EVERY {
            back = working.clone();
            since.clear();
        }
    })?;
    Ok(Replayed {
        cut: taken.or_else(|| cut.map(|_| working.clone())),
        working,
        next: last + 1,
        folded,
        skipped,
    })
}

impl<S: Schema, St: Seeds<S>> Decider<S, St> {
    /// The decider at `here` for `build`, opening from what `storage`
    /// holds as `how` says. A record this build cannot read, or folds
    /// differently from the build that included it, is skipped and
    /// returned, for the embedding to surface, as is a seed that does not
    /// load or disagrees with the records.
    pub fn open(
        here: ReplicaId,
        storage: St,
        build: &str,
        how: Open,
    ) -> Result<(Self, Opened<S::Refusal>), St::Error> {
        let mut divergences = Vec::new();
        // A seed is a cache of the records: whatever keeps it from loading,
        // the records are folded instead.
        let seed = match storage.newest(build) {
            Ok(seed) => seed,
            Err(why) => {
                let why = format!("it does not load: {why:?}");
                divergences.push(seed_diverged(here, 0, why));
                None
            }
        };
        let seed = seed.and_then(|seed| match decode::<S>(&seed.bytes) {
            Ok(working) => Some((seed.n, working)),
            Err(why) => {
                let why = format!("this build cannot read it: {why}");
                divergences.push(seed_diverged(here, seed.n, why));
                None
            }
        });
        let from_seed = match seed {
            Some((n, working)) => Some((n, replay(here, &storage, n, working, None)?)),
            None => None,
        };
        if how == Open::Seeded
            && let Some((n, replayed)) = from_seed
        {
            divergences.extend(replayed.skipped);
            let opened = Opened {
                divergences,
                seed: Some(n),
                folded: replayed.folded,
            };
            let build = build.to_owned();
            let decider = Decider {
                here,
                next: replayed.next,
                working: replayed.working,
                build,
                storage,
            };
            return Ok((decider, opened));
        }
        // With no seed of its own to check, one taken halfway through the
        // records, and read back as a stored one is.
        let cut = match how {
            Open::Refold if from_seed.is_none() => Some(storage.head(here)? / 2),
            _ => None,
        };
        let Replayed {
            working,
            cut: taken,
            next,
            folded,
            skipped,
        } = replay(here, &storage, 0, Working::default(), cut)?;
        divergences.extend(skipped);
        let check = match (from_seed, cut, taken) {
            (Some((n, seeded)), _, _) => Some((n, Ok((seeded.next, seeded.working)))),
            (None, Some(cut), Some(taken)) => {
                let read = encode(&taken).and_then(|bytes| decode::<S>(&bytes));
                drop(taken);
                let tail = match read {
                    Ok(read) => {
                        let tail = replay(here, &storage, cut, read, None)?;
                        Ok((tail.next, tail.working))
                    }
                    Err(why) => Err(why),
                };
                Some((cut, tail))
            }
            _ => None,
        };
        let seed = check.as_ref().map(|(n, _)| *n);
        if let Some((n, checked)) = check {
            let why = match checked {
                Err(why) => Some(format!("it does not round-trip: {why}")),
                Ok((seed_next, from_seed)) => (working.differs(&from_seed))
                    .or((seed_next != next).then_some("next record"))
                    .map(|part| {
                        format!("opening from it gives another {part} than folding every record")
                    }),
            };
            if let Some(why) = why {
                divergences.push(seed_diverged(here, n, why));
            }
        }
        let opened = Opened {
            divergences,
            seed,
            folded,
        };
        let build = build.to_owned();
        let decider = Decider {
            here,
            next,
            working,
            build,
            storage,
        };
        Ok((decider, opened))
    }

    pub fn here(&self) -> ReplicaId {
        self.here
    }

    /// This replica's newest time: what a view of it is as of.
    pub fn head(&self) -> Time {
        Time {
            replica: self.here,
            n: self.next - 1,
        }
    }

    /// The time its own next record will have, so what that record
    /// creates can be named before it is said.
    pub fn next(&self) -> Time {
        Time {
            replica: self.here,
            n: self.next,
        }
    }

    /// What every record held amounts to.
    pub fn state(&self) -> &S::State {
        &self.working.state
    }

    pub fn storage(&self) -> &St {
        &self.storage
    }

    /// How far this decider has included every replica it has included
    /// anything of.
    pub fn standings(&self) -> &BTreeMap<ReplicaId, Standing<S::Refusal>> {
        &self.working.standing
    }

    /// How far this decider has included `replica`, and what it refused.
    pub fn standing(&self, replica: ReplicaId) -> Standing<S::Refusal> {
        (self.working.standing.get(&replica).cloned()).unwrap_or_default()
    }

    /// Write this replica's own next record: `said` is given the record's time,
    /// so what it creates is named by it. Refused records are not written:
    /// the decider's own refusal is a bug in its writer, not a race.
    pub fn say(
        &mut self,
        clock: Timestamp,
        said: impl FnOnce(Time) -> S::Said,
    ) -> Result<Time, Error<S::Refusal, St::Error>> {
        let at = self.next();
        let said = said(at);
        let mut state = self.working.state.clone();
        let folding = Folding {
            here: at,
            clock,
            at,
            said_clock: clock,
            said: &said,
        };
        S::fold(&mut state, folding).map_err(Error::Refused)?;
        let durability = S::durability(at, &said);
        let plan = (self.working).plan(
            self.here,
            Some(durability),
            Holder { at, included: None },
            None,
        );
        let record = Record {
            at,
            clock,
            what: What::Said(said),
        };
        self.commit(&[record], plan, state, None)
            .map_err(Error::Storage)?;
        Ok(at)
    }

    /// Keep a seed of its state as of its newest record, in a commit of its
    /// own: for an embedding about to stop, whose next start of this build
    /// then folds nothing. It takes as long as encoding and writing the
    /// whole state, and the caller waits. Not written when it holds no
    /// record of its own yet or its newest one already kept a seed (every
    /// [`SEED_EVERY`]), or when the state does not encode, which is the
    /// error: the records are the truth.
    pub fn seed(&mut self) -> Result<(), String>
    where
        St::Error: std::fmt::Display,
    {
        // Its own records are numbered from 1.
        let n = self.next - 1;
        if n == 0 || n.is_multiple_of(SEED_EVERY) {
            return Ok(());
        }
        let bytes = encode(&self.working).map_err(|e| format!("its state does not encode: {e}"))?;
        let seed = Seed {
            n,
            build: self.build.clone(),
            bytes,
        };
        (self.storage.commit_seeded(&[], &[], &seed)).map_err(|e| format!("storing it: {e}"))
    }

    /// Include a follower's record: fold it, or record why not, in a record
    /// of this replica's own at the returned time. A record already included
    /// (a resend after a reconnect) is skipped and returns `None`. A gap
    /// before it (records the follower collapsed, or a decider restored
    /// from a backup) is not waited on: the follower's own [`crate::Log`]
    /// sees that it was restored.
    pub fn include(
        &mut self,
        clock: Timestamp,
        record: Record<S>,
    ) -> Result<Option<Time>, St::Error> {
        let from = record.at.replica;
        if from == self.here || record.at.n <= self.standing(from).upto {
            return Ok(None);
        }
        let here = self.next();
        let current = &self.working.state;
        let mut state = current.clone();
        let (refused, durability) = match &record.what {
            What::Said(said) => {
                let folding = Folding {
                    here,
                    clock,
                    at: record.at,
                    said_clock: record.clock,
                    said,
                };
                match S::admit(current, folding).and_then(|()| S::fold(&mut state, folding)) {
                    Ok(()) => (None, Some(S::durability(record.at, said))),
                    Err(why) => {
                        state = current.clone();
                        S::refused(&mut state, folding, &why);
                        (Some(why), None)
                    }
                }
            }
            // What this build cannot read, or another decider's receipt:
            // held as a fact, folded by nobody here.
            What::Unread(_) | What::Included(_) => (None, Some(Durability::Kept)),
        };
        let holder = Holder {
            at: record.at,
            included: Some(here.n),
        };
        let include = Some((from, refused.is_some()));
        let plan = self.working.plan(self.here, durability, holder, include);
        let included = Included {
            of: record.at,
            refused,
        };
        let receipt = Record {
            at: here,
            clock,
            what: What::Included(included.clone()),
        };
        self.commit(&[record, receipt], plan, state, Some(&included))?;
        Ok(Some(here))
    }

    /// Store `put`, the last of it the decider's own next record, then take
    /// what it does: `plan`, `state` and, for a follower's record, its
    /// receipt `included`. A seed of what that leaves goes in the same
    /// commit every [`SEED_EVERY`] records.
    fn commit(
        &mut self,
        put: &[Record<S>],
        plan: Plan<S::Key>,
        state: S::State,
        included: Option<&Included<S::Refusal>>,
    ) -> Result<(), St::Error> {
        let n = self.next;
        let mut after = None;
        if n.is_multiple_of(SEED_EVERY) {
            let mut working = Working {
                state: state.clone(),
                ..self.working.clone()
            };
            working.settle(plan.clone());
            if let Some(included) = included {
                working.stand(included);
            }
            after = Some(working);
        }
        // A seed that does not encode is not written: the records are the
        // truth, and every rehearsal encodes one ([`Open::Refold`]).
        let seed = (after.as_ref()).and_then(|working| encode(working).ok());
        match seed {
            Some(bytes) => {
                let seed = Seed {
                    n,
                    build: self.build.clone(),
                    bytes,
                };
                self.storage.commit_seeded(put, &plan.drop, &seed)?;
            }
            None => self.storage.commit(put, &plan.drop)?,
        }
        match after {
            Some(working) => self.working = working,
            None => {
                self.working.settle(plan);
                if let Some(included) = included {
                    self.working.stand(included);
                }
                self.working.state = state;
            }
        }
        self.next += 1;
        Ok(())
    }
}
