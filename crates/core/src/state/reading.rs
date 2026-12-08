//! The folds of the outside world and of Max's words said elsewhere: what
//! [`Fact::Reading`], [`Fact::Sweep`], [`Fact::Tail`], [`Fact::Said`],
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
use crate::id::{EventId, LimbId, TaskId, Timestamp, ValueId};
use crate::outside::{
    Handle, Known, Outcome, Performer, Person, PersonId, Reading, Says, Source, Stale, Sweep, Tail,
    Thing, Unseen,
};
use crate::resource::{Change, ResourceKey, Version};
use crate::words::{Place, Saying, SayingId};

/// What the brain holds of the outside world.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Outside {
    /// Each thing's newest reading.
    readings: OrdMap<Thing, Newest>,
    /// Each source's newest sweep of each kind.
    sweeps: OrdMap<Source, Swept>,
    /// Each log's newest watermark.
    tails: OrdMap<Thing, Tail>,
    /// Max's words said elsewhere, with every place each is recorded.
    imported: OrdMap<SayingId, OrdSet<Place>>,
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
            Outcome::Read { confirmed } => Some((*at, *confirmed.get(thing)?)),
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

impl State {
    /// Fold a fact about the outside world or Max's words said elsewhere.
    /// Who may state it was checked already ([`State::authorised`]).
    pub(super) fn fold_outside(&mut self, record: &Stated) -> Result<(), Rejected> {
        match record.fact {
            Fact::Reading(reading) => self.read(reading, record)?,
            Fact::Sweep(sweep) => {
                let entry = Some((record.at, sweep.clone()));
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
            }
            Fact::Said(said) => {
                let id = SayingId {
                    at: said.at,
                    words: said.words,
                };
                let mut places = self.outside.imported.get(&id).cloned().unwrap_or_default();
                places.insert(said.place.clone());
                self.outside.imported.insert(id, places);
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
    /// newest already says is refused: readings are stated on change.
    fn read(&mut self, reading: &Reading, record: &Stated) -> Result<(), Rejected> {
        if (self.outside.readings.get(&reading.thing)).is_some_and(|n| n.id == reading.says) {
            return Err(Rejected::Unchanged);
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
                at: record.at,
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
    /// moved on from the reading held, its reader has gone quiet, or
    /// nothing watches it.
    fn stale_of(&self, thing: &Thing, newest: &Newest, now: Timestamp) -> Option<Stale> {
        let source = &thing.source;
        let Some(limb) = self.writer(source) else {
            return Some(Stale::Unconnected {
                since: self.unconnected_since(source),
            });
        };
        let swept = self.outside.sweeps.get(source);
        if let Some((why, last_read)) = self.unseen(source) {
            return Some(Stale::Unseen { why, last_read });
        }
        let found = swept.and_then(|s| s.found(thing));
        if let Some((at, seen)) = found
            && seen != newest.id
            && at > newest.at
        {
            return Some(Stale::Untaken { seen });
        }
        if let Some((due, expected)) = self.sweep_due(limb, source)
            && now > due
        {
            return Some(Stale::Late {
                expected,
                last_swept: swept.and_then(Swept::newest).map(|(at, _)| *at),
            });
        }
        let named = self.named_things().contains(thing);
        let confirmed = found.is_some_and(|(_, version)| version == newest.id);
        (!named && !confirmed).then_some(Stale::Unwatched)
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

    /// The things the brain names: in what a live context was shown. A
    /// page's links to things join these when the face resolves them.
    fn named_things(&self) -> BTreeSet<Thing> {
        (self.live().filter_map(|t| t.context()))
            .flat_map(|c| c.knows.keys())
            .filter_map(|key| match key {
                ResourceKey::Outside(thing) => Some(thing.clone()),
                ResourceKey::Limb { .. } => None,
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
        let late = (self.outside.writers.iter())
            .filter_map(|(source, limb)| Some(Timestamp(self.sweep_due(*limb, source)?.0.0 + 1)));
        limits.chain(starts).chain(late).collect()
    }

    /// When `limb` falls late on sweeping `source`, and the interval its
    /// sight declares: one interval after its newer kept sweep, or after it
    /// connected if that is later.
    fn sweep_due(&self, limb: LimbId, source: &Source) -> Option<(Timestamp, u64)> {
        let every = self.offers(limb, source)?;
        let connected = self.connected(limb).map(|(_, mark)| mark.at)?;
        let swept = (self.outside.sweeps.get(source))
            .and_then(Swept::newest)
            .map(|(at, _)| *at);
        let from = swept.map_or(connected, |at| at.max(connected));
        Some((Timestamp(from.0 + every as i64), every))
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

    /// Everything Max said, here and elsewhere, as one set keyed by when and
    /// what: each place an importer found it, and each of this brain's own
    /// deliveries of it as a chat of `here` (this brain, as a source:
    /// `harness.home`).
    pub fn sayings(&self, here: &Source) -> Vec<Saying> {
        let mut all: OrdMap<SayingId, OrdSet<Place>> = self.outside.imported.clone();
        for (id, (task, event)) in &self.outside.spoken {
            let place = Place {
                thing: Thing {
                    source: here.clone(),
                    kind: "chat".into(),
                    name: task.to_string(),
                },
                entry: event.to_string(),
                cwd: None,
            };
            let mut places = all.get(id).cloned().unwrap_or_default();
            places.insert(place);
            all.insert(*id, places);
        }
        (all.into_iter())
            .map(|(id, places)| Saying {
                id,
                places: places.into_iter().collect(),
            })
            .collect()
    }

    /// Max said `words` first-hand to `to`, as the fact at `mark` delivered
    /// them: a saying of its own, whatever else carried the same words.
    pub(super) fn spoke(&mut self, words: ValueId, to: TaskId, mark: Mark, event: EventId) {
        let id = SayingId { at: mark.at, words };
        self.outside.spoken.insert(id, (to, event));
    }
}
