//! The folds of the outside world and of Max's words said elsewhere: what
//! [`Fact::Reading`], [`Fact::Sweep`], [`Fact::Tail`], [`Fact::Said`],
//! [`Fact::Attributed`],
//! [`Fact::Blind`] and [`Fact::Person`] make true now, and which limb is
//! granted each source.
//!
//! Every view here reads only what a restart keeps: a source's newest
//! sweep of each outcome kind ([`crate::schema::SweepKind`]), each
//! person's newest statement, never a record a newer one collected, so a
//! view after a restart is the view before it.

use std::collections::{BTreeMap, BTreeSet};

use imbl::{OrdMap, OrdSet};

use super::{Mark, State};
use crate::fact::{Author, Fact, Rejected, Stated};
use crate::id::Digest;
use crate::id::{EventId, LimbId, TaskId, Timestamp, ValueId};
use crate::outside::{
    Handle, Health, Known, Outcome, Performer, Person, PersonId, Reading, Says, Source, Stale,
    Sweep, Tail, Thing, Unread, Unseen,
};
use crate::resource::{Change, Observation, ResourceKey, Version};
use crate::words::{HEAD, OPENS, Place, Said, Saying, SayingId, Who, Whose};

/// What the brain holds of the outside world.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Outside {
    /// Each thing's newest reading.
    readings: OrdMap<Thing, Newest>,
    /// Each source's newest sweep of each kind.
    sweeps: OrdMap<Source, Swept>,
    /// Each log's newest watermark.
    tails: OrdMap<Thing, Tail>,
    /// Every send an importer found, with every place it is recorded and
    /// whose the store says it is there.
    imported: OrdMap<SayingId, OrdMap<Place, Whose>>,
    /// The same sends by what was said: each time they were sent.
    elsewhere: OrdMap<ValueId, OrdSet<Timestamp>>,
    /// Max's word on whose a session's sends are (no entry), or a send's.
    attributed: OrdMap<(Thing, Option<String>), Whose>,
    /// Each session's first send at a place not a copy.
    firsts: OrdMap<Thing, SayingId>,
    /// The sessions of a source each words are the first send of.
    opening: OrdMap<(Source, ValueId), OrdSet<Thing>>,
    /// The digest of each send's first [`HEAD`] bytes, where it is longer.
    heads: OrdMap<ValueId, Digest>,
    /// The sessions of a source a head begins a send in, not as a copy.
    begins: OrdMap<(Source, Digest), OrdSet<Thing>>,
    /// Max's words said first-hand in this brain: to which task, by which
    /// event.
    spoken: OrdMap<SayingId, (TaskId, EventId)>,
    /// Sources no code reads, and why.
    blind: OrdMap<Source, String>,
    /// Each person's newest statement, and when it was made.
    people: OrdMap<PersonId, (Timestamp, Person)>,
    /// The limb granted each source: the one writer of its facts.
    writers: OrdMap<Source, LimbId>,
    /// The newest refused reader fact about each thing or source, until
    /// one about it is taken.
    refused: OrdMap<String, Refused>,
    /// How many readings of each source were skipped: restated, or older
    /// than the one held.
    skipped: OrdMap<Source, u64>,
}

/// A thing's newest reading, with its [`Says`] parsed once, on ingest.
#[derive(Clone, Debug, PartialEq)]
struct Newest {
    event: EventId,
    id: ValueId,
    says: Says,
    changed_at: Option<Timestamp>,
    at: Timestamp,
}

/// A source's two kept sweeps: the newest that read it and the newest that
/// could not. The newer of them says whether it is seen now.
#[derive(Clone, Debug, Default, PartialEq)]
struct Swept {
    read: Option<(Timestamp, Sweep)>,
    unseen: Option<(Timestamp, Sweep)>,
}

impl Swept {
    /// The newer kept sweep.
    fn newest(&self) -> Option<&(Timestamp, Sweep)> {
        [self.read.as_ref(), self.unseen.as_ref()]
            .into_iter()
            .flatten()
            .max_by_key(|(at, _)| *at)
    }

    /// Why the source cannot be read now, if its newer sweep could not.
    fn why(&self) -> Option<&Unseen> {
        match &self.newest()?.1.outcome {
            Outcome::Unseen(why) => Some(why),
            Outcome::Read { .. } => None,
        }
    }

    /// When, and at which version, the newest `Read` sweep found `thing`.
    fn found(&self, thing: &Thing) -> Option<(Timestamp, ValueId)> {
        let (at, sweep) = self.read.as_ref()?;
        match &sweep.outcome {
            Outcome::Read { confirmed, .. } => Some((*at, *confirmed.get(thing)?)),
            Outcome::Unseen(_) => None,
        }
    }

    /// Why the newest `Read` sweep asked for `thing` and could not read it.
    fn unread(&self, thing: &Thing) -> Option<&Unread> {
        match &self.read.as_ref()?.1.outcome {
            Outcome::Read { unread, .. } => unread.get(thing),
            Outcome::Unseen(_) => None,
        }
    }
}

/// A reader fact the brain refused, for the face.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Refused {
    pub at: Timestamp,
    /// What was refused: `reading`, `sweep`, `tail` or `saying`.
    pub fact: &'static str,
    pub why: String,
}

/// The source a reader fact is about, for one stated by a reader.
pub(super) fn source(fact: &Fact) -> Option<&Source> {
    Some(match fact {
        Fact::Reading(r) => &r.thing.source,
        Fact::Sweep(s) => &s.source,
        Fact::Tail(t) => &t.thing.source,
        Fact::Said(s) => &s.place.thing.source,
        _ => return None,
    })
}

/// When a reader saw what `record` says: the limb's own clock when it
/// stated it, so a backlog sent after the link was cut is as old as it is;
/// but never later than the brain took it in, so a limb whose clock runs
/// ahead cannot make a thing look fresher than the brain has it.
fn seen_at(record: &Stated) -> Timestamp {
    record.said_at.min(record.at)
}

impl State {
    /// Fold a fact about the outside world or Max's words said elsewhere.
    /// Who may state it was checked already ([`State::authorised`]).
    pub(super) fn fold_outside(&mut self, record: &Stated) -> Result<(), Rejected> {
        match record.fact {
            Fact::Reading(reading) => self.read(reading, record)?,
            Fact::Sweep(sweep) => {
                let entry = Some((seen_at(record), sweep.clone()));
                let mut swept =
                    (self.outside.sweeps.get(&sweep.source).cloned()).unwrap_or_default();
                match sweep.outcome {
                    Outcome::Read { .. } => swept.read = entry,
                    Outcome::Unseen(_) => swept.unseen = entry,
                }
                self.outside.sweeps.insert(sweep.source.clone(), swept);
                self.outside.refused.remove(&sweep.source.0);
            }
            Fact::Tail(tail) => {
                self.outside.tails.insert(tail.thing.clone(), tail.clone());
                self.outside.refused.remove(&tail.thing.to_string());
            }
            Fact::Said(said) => self.sent(said, record),
            Fact::Attributed(attributed) => {
                let about = (attributed.session.clone(), attributed.entry.clone());
                (self.outside.attributed).insert(about, attributed.whose.clone());
            }
            Fact::Blind(blind) => match &blind.why {
                Some(why) => {
                    self.outside.blind.insert(blind.source.clone(), why.clone());
                }
                None => {
                    self.outside.blind.remove(&blind.source);
                }
            },
            // A person's first statement mints its id. A later one corrects
            // it, and is taken whether or not the first is still held: the
            // newest per person is all a restart keeps.
            Fact::Person(person) => {
                (self.outside.people).insert(person.id, (record.at, person.clone()));
            }
            _ => unreachable!("fold_outside is given only the outside's facts"),
        }
        Ok(())
    }

    /// A new reading of a thing: its parsed state becomes the newest, and
    /// the thing's resource moves to it, so a context that was shown the
    /// thing is told, as of any resource. A reading that says what the
    /// newest already says is skipped, and so is one whose source says the
    /// thing changed before the held reading's change (a stale answer must
    /// not replace newer state): nothing about the thing moves, the rest of
    /// its record lands, and the skip is counted for its source. An equal
    /// change time is taken, since not every change moves the source's own
    /// timestamp.
    fn read(&mut self, reading: &Reading, record: &Stated) -> Result<(), Rejected> {
        if let Some(held) = self.outside.readings.get(&reading.thing) {
            let older = matches!((held.changed_at, reading.changed_at),
                (Some(held), Some(this)) if this < held);
            if held.id == reading.says || older {
                let source = &reading.thing.source;
                let skipped = self.outside.skipped.get(source).copied().unwrap_or(0);
                self.outside.skipped.insert(source.clone(), skipped + 1);
                return Ok(());
            }
        }
        let bytes = (record.values.iter())
            .find(|v| v.id() == reading.says)
            .ok_or(Rejected::Missing(reading.says))?;
        let says: Says =
            serde_json::from_slice(bytes).map_err(|_| Rejected::Malformed(reading.says))?;
        self.outside.readings.insert(
            reading.thing.clone(),
            Newest {
                event: record.event,
                id: reading.says,
                says,
                changed_at: reading.changed_at,
                at: seen_at(record),
            },
        );
        self.outside.refused.remove(&reading.thing.to_string());
        let change = Change {
            resource: ResourceKey::Outside(reading.thing.clone()),
            version: Version::Is(reading.says.0),
            by: None,
            content: None,
            wakes: false,
        };
        let fact = Fact::Change(change.clone());
        let as_change = Stated {
            fact: &fact,
            ..record.clone()
        };
        self.moved(&change, &as_change)
    }

    /// A reader fact the brain refused: shown until one about the same
    /// thing or source is taken.
    pub(super) fn refused_outside(&mut self, at: Timestamp, fact: &Fact, why: &Rejected) {
        let (about, kind) = match fact {
            Fact::Reading(r) => (r.thing.to_string(), "reading"),
            Fact::Sweep(s) => (s.source.0.clone(), "sweep"),
            Fact::Tail(t) => (t.thing.to_string(), "tail"),
            Fact::Said(s) => (s.place.thing.to_string(), "saying"),
            _ => return,
        };
        let refused = Refused {
            at,
            fact: kind,
            why: why.to_string(),
        };
        self.outside.refused.insert(about, refused);
    }

    /// The outside facts' authorship rule, the part that holds whatever
    /// order the record is folded in: a reader's facts come from a limb,
    /// made by code; what Max knows of gaps and people comes from Max, or
    /// the brain for an agent. A fix and a redaction are stated by no one
    /// until their folds check them. Which limb may state a reader fact is
    /// the grant, checked once, as the record is decided
    /// ([`State::admit`]).
    pub(super) fn authorised_outside(&self, by: &Author, fact: &Fact) -> bool {
        let read = |performer: &Performer| {
            matches!(by, Author::Limb(_)) && matches!(performer, Performer::Code { .. })
        };
        match fact {
            Fact::Reading(r) => read(&r.by),
            Fact::Sweep(s) => read(&s.by),
            Fact::Tail(t) => read(&t.by),
            Fact::Said(s) => read(&s.by),
            Fact::Blind(_) | Fact::Person(_) => matches!(by, Author::Max | Author::Brain),
            Fact::Attributed(a) => matches!(by, Author::Max) && a.by == Performer::Max,
            Fact::Fix(_) | Fact::Redacted(_) => false,
            _ => unreachable!("authorised_outside is given only the outside's facts"),
        }
    }

    // The grant.

    /// The limb granted `source`: the one whose reader facts are taken.
    pub fn writer(&self, source: &Source) -> Option<LimbId> {
        self.outside.writers.get(source).copied()
    }

    /// What `limb`'s description in force says it reads of `source`, every
    /// how many milliseconds.
    fn offers(&self, limb: LimbId, source: &Source) -> Option<u64> {
        let described = self.described(limb)?;
        (described.description.sets.iter()).find_map(|set| set.sight.of(source).map(|r| r.every))
    }

    /// Every source a connected limb offers to read, with each limb offering
    /// it and since when it has been connected, longest first.
    pub fn offering(&self) -> BTreeMap<Source, Vec<(LimbId, Mark)>> {
        let mut offered: BTreeMap<Source, Vec<(LimbId, Mark)>> = BTreeMap::new();
        for (limb, described) in &self.described {
            let Some((_, since)) = self.connected(*limb) else {
                continue;
            };
            let sources = (described.description.sets.iter()).flat_map(|s| &s.sight.reads);
            for reads in sources {
                offered
                    .entry(reads.source.clone())
                    .or_default()
                    .push((*limb, since));
            }
        }
        for offers in offered.values_mut() {
            offers.sort_by_key(|(limb, since)| (since.at, *limb));
            offers.dedup_by_key(|(limb, _)| *limb);
        }
        offered
    }

    /// Grant each offered source again after a limb connects, disconnects
    /// or describes itself: the holder keeps it while it is connected and
    /// offers it, else it passes to the longest-connected limb offering it.
    pub(super) fn regrant(&mut self) {
        let writers = (self.offering().into_iter())
            .map(|(source, offers)| {
                let holder = self.writer(&source);
                let held = holder.filter(|h| offers.iter().any(|(limb, _)| limb == h));
                (source, held.unwrap_or(offers[0].0))
            })
            .collect();
        self.outside.writers = writers;
    }

    // Reading.

    /// What the harness knows of `thing` at `now`: its newest reading, as of
    /// the newest `Read` sweep if that confirmed the version held, and why
    /// it may be out of date.
    pub fn known(&self, thing: &Thing, now: Timestamp) -> Option<Known> {
        let newest = self.outside.readings.get(thing)?;
        let found = (self.outside.sweeps.get(&thing.source)).and_then(|s| s.found(thing));
        let as_of = match found {
            Some((at, version)) if version == newest.id => at.max(newest.at),
            _ => newest.at,
        };
        Some(Known {
            reading: newest.event,
            says: newest.says.clone(),
            read_at: newest.at,
            changed_at: newest.changed_at,
            as_of,
            stale: self.stale_of(thing, newest, now),
        })
    }

    /// Every thing with a reading, in order.
    pub fn things(&self) -> impl Iterator<Item = &Thing> {
        self.outside.readings.keys()
    }

    /// Why what the harness knows of `thing` may be out of date at `now`:
    /// no limb reads its source, its source cannot be read, the source has
    /// moved on from the reading held, its reader has gone quiet, or its
    /// reader's newest pass did not look at the version held.
    ///
    /// The invariant: `None` only where the source's newest `Read` sweep
    /// lists the thing at the version the brain holds. Every other way out
    /// names a mark.
    fn stale_of(&self, thing: &Thing, newest: &Newest, now: Timestamp) -> Option<Stale> {
        let source = &thing.source;
        let Some(limb) = self.writer(source) else {
            return Some(Stale::Unconnected {
                since: self.unconnected_since(source),
            });
        };
        if let Some((why, last_read)) = self.unseen(source) {
            return Some(Stale::Unseen { why, last_read });
        }
        let swept = self.outside.sweeps.get(source);
        if let Some(why) = swept.and_then(|s| s.unread(thing)) {
            return Some(Stale::Unread {
                why: why.clone(),
                last_read: newest.at,
            });
        }
        let found = swept.and_then(|s| s.found(thing));
        // A sweep that found another version than the one held, and is not
        // older than the reading: the source moved on and the brain did not
        // take the change.
        if let Some((at, seen)) = found
            && seen != newest.id
            && at >= newest.at
        {
            return Some(Stale::Untaken { seen });
        }
        if let Some((expected, last_swept)) = self.late(limb, source, now) {
            return Some(Stale::Late {
                expected,
                last_swept,
            });
        }
        let confirmed = found.is_some_and(|(_, version)| version == newest.id);
        (!confirmed).then_some(Stale::Unwatched)
    }

    /// Since when no limb has read `source`: when the last one that offered
    /// it was lost, else when this brain launched.
    fn unconnected_since(&self, source: &Source) -> Timestamp {
        let lost = (self.reach.iter())
            .filter(|(limb, _)| self.offers(**limb, source).is_some())
            .map(|(_, reached)| reached.at.at)
            .max();
        lost.or_else(|| self.launch.as_ref().map(|(mark, _)| mark.at))
            .unwrap_or(Timestamp(0))
    }

    /// Why `source` cannot be read now, and when it was last read, if its
    /// newer kept sweep could not read it.
    pub fn unseen(&self, source: &Source) -> Option<(Unseen, Option<Timestamp>)> {
        let swept = self.outside.sweeps.get(source)?;
        let why = swept.why()?.clone();
        Some((why, swept.read.as_ref().map(|(at, _)| *at)))
    }

    /// Every kept sweep, by source: the newest that read it and the newest
    /// that could not, each with when.
    pub fn sweeps(&self) -> impl Iterator<Item = (&Source, Timestamp, &Sweep)> {
        (self.outside.sweeps.iter()).flat_map(|(source, swept)| {
            [swept.read.as_ref(), swept.unseen.as_ref()]
                .into_iter()
                .flatten()
                .map(move |(at, sweep)| (source, *at, sweep))
        })
    }

    /// The things whose held reading is from a source `limb` is granted
    /// and has not ended, at the version the brain holds: watched until
    /// the brain holds a reading that ends them, so a pull request that
    /// leaves the reader's searches is still read when it is merged, and
    /// one a pass missed is still read on the next.
    pub(super) fn still_open(&self, limb: LimbId) -> Vec<Observation> {
        (self.outside.readings.iter())
            .filter(|(thing, held)| {
                held.says.ended.is_none() && self.writer(&thing.source) == Some(limb)
            })
            .map(|(thing, held)| Observation {
                resource: ResourceKey::Outside(thing.clone()),
                version: Version::Is(held.id.0),
            })
            .collect()
    }

    /// How far `log` has been imported.
    pub fn tail(&self, log: &Thing) -> Option<&Tail> {
        self.outside.tails.get(log)
    }

    /// Every log's watermark.
    pub fn tails(&self) -> impl Iterator<Item = &Tail> {
        self.outside.tails.values()
    }

    /// The times after which what the brain shows changes with no new fact:
    /// a rate limit's reset, a thing's `not_before`, a reader's sweep
    /// falling late. The brain shows its state again as each passes.
    pub fn wakes(&self) -> BTreeSet<Timestamp> {
        let limits = (self.outside.sweeps.values()).filter_map(|s| match s.why()? {
            Unseen::Limited { until } => Some(*until),
            _ => None,
        });
        let starts = (self.outside.readings.values())
            .filter(|n| n.says.ended.is_none())
            .filter_map(|n| n.says.not_before);
        let late = (self.outside.writers.iter()).filter_map(|(source, limb)| {
            let every = self.offers(*limb, source)?;
            Some(Timestamp(self.last_swept(source)?.0 + every as i64 + 1))
        });
        limits.chain(starts).chain(late).collect()
    }

    /// Whether `limb`, granted `source`, is late sweeping it at `now`: the
    /// interval its sight declares, and the newest kept sweep, if more than
    /// that has passed since it. Judged from the sweep facts alone, so a
    /// sweep due while the brain was down or the link was cut shows late
    /// until the next one lands; a source never swept is late from the
    /// start, shown with no last sweep.
    fn late(
        &self,
        limb: LimbId,
        source: &Source,
        now: Timestamp,
    ) -> Option<(u64, Option<Timestamp>)> {
        let every = self.offers(limb, source)?;
        let last = self.last_swept(source);
        (last.is_none_or(|at| now.0 > at.0 + every as i64)).then_some((every, last))
    }

    /// The newest kept sweep of `source`, of either kind.
    fn last_swept(&self, source: &Source) -> Option<Timestamp> {
        let swept = self.outside.sweeps.get(source)?;
        swept.newest().map(|(at, _)| *at)
    }

    /// The limbs kept connected for what they read, with no task needing
    /// them: those whose description reads a source, and those not yet
    /// described, whose sight the brain cannot know until it hears them.
    pub(super) fn reading_limbs(&self) -> impl Iterator<Item = LimbId> + '_ {
        (self.limbs())
            .filter(|l| {
                self.described(l.id)
                    .is_none_or(|d| (d.description.sets.iter()).any(|set| !set.sight.is_empty()))
            })
            .map(|l| l.id)
    }

    /// How well each source is seen now: every source swept, skipped or
    /// offered, from its two kept sweeps and its count of skipped readings.
    pub fn health(&self) -> Vec<Health> {
        let sources: BTreeSet<Source> = (self.outside.sweeps.keys())
            .chain(self.outside.skipped.keys())
            .cloned()
            .chain(self.offering().into_keys())
            .collect();
        (sources.into_iter())
            .map(|source| {
                let swept = self.outside.sweeps.get(&source);
                let read = swept.and_then(|s| s.read.as_ref());
                let (withheld, unread) = match read.map(|(_, sweep)| &sweep.outcome) {
                    Some(Outcome::Read {
                        withheld, unread, ..
                    }) => (withheld.clone(), unread.len() as u32),
                    _ => (Vec::new(), 0),
                };
                Health {
                    last_read: read.map(|(at, _)| *at),
                    unseen: swept.and_then(|s| s.why()).cloned(),
                    withheld,
                    unread,
                    skipped: self.outside.skipped.get(&source).copied().unwrap_or(0),
                    source,
                }
            })
            .collect()
    }

    /// The reader facts refused, newest per thing or source, until one about
    /// it is taken.
    pub fn refused_outside_facts(&self) -> impl Iterator<Item = (&String, &Refused)> {
        self.outside.refused.iter()
    }

    /// The sources no code reads, and why.
    pub fn blind(&self) -> impl Iterator<Item = (&Source, &String)> {
        self.outside.blind.iter()
    }

    /// The person who holds `handle`: of the people whose newest statement
    /// holds it, the one stated most recently.
    pub fn who(&self, handle: &Handle) -> Option<PersonId> {
        (self.outside.people.values())
            .filter(|(_, p)| p.handles.contains(handle))
            .max_by_key(|(at, p)| (*at, p.id))
            .map(|(_, p)| p.id)
    }

    /// Every person, as last stated.
    pub fn people(&self) -> impl Iterator<Item = &Person> {
        self.outside.people.values().map(|(_, p)| p)
    }

    pub fn person(&self, id: PersonId) -> Option<&Person> {
        self.outside.people.get(&id).map(|(_, p)| p)
    }

    /// The handles more than one person holds: a mistake to correct.
    pub fn shared_handles(&self) -> BTreeMap<&Handle, Vec<PersonId>> {
        let mut holders: BTreeMap<&Handle, Vec<PersonId>> = BTreeMap::new();
        for person in self.people() {
            for handle in &person.handles {
                holders.entry(handle).or_default().push(person.id);
            }
        }
        holders.retain(|_, people| people.len() > 1);
        holders
    }

    /// A send an importer found: where it is recorded, and what the record
    /// shows of whose it is across sessions.
    fn sent(&mut self, said: &Said, record: &Stated) {
        let id = SayingId {
            at: said.at,
            words: said.words,
        };
        let place = &said.place;
        let mut places = self.outside.imported.get(&id).cloned().unwrap_or_default();
        places.insert(place.clone(), said.whose.clone());
        self.outside.imported.insert(id, places);
        let mut times = (self.outside.elsewhere.get(&said.words).cloned()).unwrap_or_default();
        times.insert(said.at);
        self.outside.elsewhere.insert(said.words, times);
        if place.copy {
            return;
        }
        let source = &place.thing.source;
        let first = self.outside.firsts.get(&place.thing).copied();
        if first.is_none_or(|first| id < first) {
            if let Some(first) = first {
                self.unopen(source.clone(), first.words, &place.thing);
            }
            self.outside.firsts.insert(place.thing.clone(), id);
            let key = (source.clone(), said.words);
            let mut opened = self.outside.opening.get(&key).cloned().unwrap_or_default();
            opened.insert(place.thing.clone());
            self.outside.opening.insert(key, opened);
        }
        let bytes = (record.values.iter()).find(|v| v.id() == said.words);
        if let Some(head) = bytes.and_then(|b| b.get(..HEAD)) {
            let head = Digest::of(head);
            self.outside.heads.insert(said.words, head);
            let key = (source.clone(), head);
            let mut begun = self.outside.begins.get(&key).cloned().unwrap_or_default();
            begun.insert(place.thing.clone());
            self.outside.begins.insert(key, begun);
        }
    }

    /// `session` is no longer opened by `words`.
    fn unopen(&mut self, source: Source, words: ValueId, session: &Thing) {
        let key = (source, words);
        if let Some(mut opened) = self.outside.opening.get(&key).cloned() {
            opened.remove(session);
            self.outside.opening.insert(key, opened);
        }
    }

    /// Whose a send is at `place`, where its store says `stated`: Max's
    /// word on the send, else on its session; else a program's or an
    /// agent's as the store says; else not known where its words open, or
    /// its session's first words open, or its head begins, sends in
    /// [`OPENS`] sessions of the source; else his.
    fn whose_at(&self, id: SayingId, place: &Place, stated: &Whose) -> Whose {
        let attributed =
            |entry: Option<String>| (self.outside.attributed).get(&(place.thing.clone(), entry));
        if let Some(his) = attributed(Some(place.entry.clone())).or_else(|| attributed(None)) {
            return his.clone();
        }
        if stated.who != Who::Max {
            return stated.clone();
        }
        let source = &place.thing.source;
        let unknown = |evidence: String| Whose {
            who: Who::Unknown,
            evidence,
        };
        let first = self.outside.firsts.get(&place.thing);
        let opened = |words: ValueId| {
            (self.outside.opening.get(&(source.clone(), words))).map_or(0, |s| s.len())
        };
        if let Some(first) = first
            && opened(first.words) >= OPENS
        {
            let n = opened(first.words);
            return unknown(format!("its session's first words open {n} sessions"));
        }
        let begun = (self.outside.heads.get(&id.words))
            .and_then(|head| self.outside.begins.get(&(source.clone(), *head)))
            .map_or(0, |s| s.len());
        if begun >= OPENS {
            return unknown(format!(
                "its first {HEAD} bytes begin sends in {begun} sessions"
            ));
        }
        stated.clone()
    }

    /// Whose a send found by an importer is: judged at its places not
    /// copies, or at its copies where it has no other, and his if it is
    /// at any of them.
    fn whose(&self, id: SayingId, places: &OrdMap<Place, Whose>) -> Whose {
        let originals = places.keys().any(|p| !p.copy);
        let judged: Vec<Whose> = (places.iter())
            .filter(|(place, _)| !originals || !place.copy)
            .map(|(place, stated)| self.whose_at(id, place, stated))
            .collect();
        let his = judged.iter().find(|w| w.who == Who::Max);
        (his.or(judged.first()).cloned()).unwrap_or_default()
    }

    /// Whether a send an importer found is his.
    fn his(&self, id: SayingId) -> bool {
        (self.outside.imported.get(&id))
            .is_some_and(|places| self.whose(id, places).who == Who::Max)
    }

    /// Everything Max said, here and elsewhere, as one set keyed by when and
    /// what: each place an importer found it, and each of this brain's own
    /// deliveries of it as a chat of [`Source::here`]. Only his: what
    /// [`State::recorded`] holds as someone else's is not here.
    pub fn sayings(&self) -> Vec<Saying> {
        (self.recorded().into_iter())
            .filter(|s| s.whose.who == Who::Max)
            .collect()
    }

    /// Every send recorded, here and elsewhere, each with whose it is.
    pub fn recorded(&self) -> Vec<Saying> {
        let here = Source::here();
        let mut all: OrdMap<SayingId, (OrdSet<Place>, Whose)> = (self.outside.imported.iter())
            .map(|(id, places)| {
                let whose = self.whose(*id, places);
                (*id, (places.keys().cloned().collect(), whose))
            })
            .collect();
        for (id, (task, event)) in &self.outside.spoken {
            let place = Place {
                thing: Thing {
                    source: here.clone(),
                    kind: "chat".into(),
                    name: task.to_string(),
                },
                entry: event.to_string(),
                cwd: None,
                copy: false,
            };
            // Said to the harness, so his whatever an importer says.
            let (mut places, _) = all.get(id).cloned().unwrap_or_default();
            places.insert(place);
            all.insert(*id, (places, Whose::default()));
        }
        (all.into_iter())
            .map(|(id, (places, whose))| Saying {
                id,
                places: places.into_iter().collect(),
                whose,
            })
            .collect()
    }

    /// When Max first said `words` in another tool, if he did.
    pub(super) fn said_elsewhere(&self, words: ValueId) -> Option<Timestamp> {
        let times = self.outside.elsewhere.get(&words)?;
        (times.iter().copied()).find(|&at| self.his(SayingId { at, words }))
    }

    /// Every one of Max's words said in another tool, once each.
    pub fn words_elsewhere(&self) -> impl Iterator<Item = ValueId> + '_ {
        (self.outside.elsewhere.keys().copied())
            .filter(|&words| self.said_elsewhere(words).is_some())
    }

    /// Max said `words` first-hand to `to`, as the fact at `mark` delivered
    /// them: a saying of its own, whatever else carried the same words.
    pub(super) fn spoke(&mut self, words: ValueId, to: TaskId, mark: Mark, event: EventId) {
        let id = SayingId { at: mark.at, words };
        self.outside.spoken.insert(id, (to, event));
    }
}
