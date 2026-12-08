//! The folds of the outside world and of Max's words said elsewhere: what
//! [`Fact::Reading`], [`Fact::Sweep`], [`Fact::Tail`], [`Fact::Said`],
//! [`Fact::Blind`] and [`Fact::Person`] make true now.
//!
//! Every view here reads only what a restart keeps: a source's newest sweep
//! and its newest turned one, never a sweep a newer one collected
//! ([`crate::schema::Harness::durability`]), so a view after a restart is
//! the view before it.

use std::collections::BTreeSet;

use imbl::{OrdMap, OrdSet};

use super::{Mark, State};
use crate::fact::{Author, Fact, Rejected, Stated};
use crate::id::TaskId;
use crate::id::{EventId, LimbId, Timestamp, ValueId};
use crate::outside::{
    Handle, Held, Known, Outcome, Performer, Person, PersonId, Reading, Says, Source, Stale, Sweep,
    Thing, Unseen, Watched,
};
use crate::resource::{Change, ResourceKey, Version};
use crate::words::{Place, Saying, SayingId};

/// What the brain holds of the outside world.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Outside {
    /// Each thing's newest reading.
    readings: OrdMap<Thing, Newest>,
    /// Each source's newest sweep, and its newest turned one.
    sweeps: OrdMap<Source, Swept>,
    /// Each log's newest watermark.
    tails: OrdMap<Thing, crate::outside::Tail>,
    /// Max's words said elsewhere, with every place each is recorded.
    imported: OrdMap<SayingId, OrdSet<Place>>,
    /// Max's words said first-hand in this brain: to which task, by which
    /// event.
    pub(super) spoken: OrdMap<SayingId, (TaskId, EventId)>,
    /// Sources no code reads, and why.
    blind: OrdMap<Source, String>,
    people: OrdMap<PersonId, Person>,
    /// Who holds each handle: the newest statement naming it wins.
    holders: OrdMap<Handle, PersonId>,
}

/// A thing's newest reading, with its [`Says`] parsed once, on ingest.
#[derive(Clone, Debug, PartialEq)]
struct Newest {
    event: EventId,
    id: ValueId,
    says: Says,
    changed_at: Option<Timestamp>,
    by: Performer,
    at: Timestamp,
}

/// A source's newest sweep, the newest one whose outcome turned, and the
/// newest turned one that read it: each is kept, so each survives a
/// restart. Since the sweeps between turns are collected, a thing whose
/// source has gone dark was last confirmed, as far as the record holds,
/// by the turned sweep that read it.
#[derive(Clone, Debug, PartialEq)]
struct Swept {
    newest: (Timestamp, Sweep),
    turned: Option<(Timestamp, Sweep)>,
    read: Option<(Timestamp, Sweep)>,
}

impl Swept {
    /// The newest time a kept sweep confirmed `thing`.
    fn confirmed(&self, thing: &Thing) -> Option<Timestamp> {
        [Some(&self.newest), self.read.as_ref()]
            .into_iter()
            .flatten()
            .filter(|(_, sweep)| {
                matches!(&sweep.outcome, Outcome::Read { confirmed } if confirmed.contains(thing))
            })
            .map(|(at, _)| *at)
            .max()
    }
}

impl State {
    /// Fold a fact about the outside world or Max's words said elsewhere.
    /// Who may state it was checked already ([`State::authorised`]).
    pub(super) fn fold_outside(&mut self, record: &Stated) -> Result<(), Rejected> {
        match record.fact {
            Fact::Reading(reading) => self.read(reading, record)?,
            Fact::Sweep(sweep) => {
                let entry = (record.at, sweep.clone());
                let before = self.outside.sweeps.get(&sweep.source);
                let read = matches!(sweep.outcome, Outcome::Read { .. });
                let swept = Swept {
                    turned: (sweep.turned.then(|| entry.clone()))
                        .or_else(|| before.and_then(|b| b.turned.clone())),
                    read: ((sweep.turned && read).then(|| entry.clone()))
                        .or_else(|| before.and_then(|b| b.read.clone())),
                    newest: entry,
                };
                self.outside.sweeps.insert(sweep.source.clone(), swept);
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
                if let Some(before) = self.outside.people.get(&person.id).cloned() {
                    for handle in &before.handles {
                        if self.outside.holders.get(handle) == Some(&person.id) {
                            self.outside.holders.remove(handle);
                        }
                    }
                }
                for handle in &person.handles {
                    self.outside.holders.insert(handle.clone(), person.id);
                }
                self.outside.people.insert(person.id, person.clone());
            }
            _ => unreachable!("fold_outside is given only the outside's facts"),
        }
        Ok(())
    }

    /// A new reading of a thing: its parsed state becomes the newest, and
    /// the thing's resource moves to it, so a context that was shown the
    /// thing is told, as of any resource.
    fn read(&mut self, reading: &Reading, record: &Stated) -> Result<(), Rejected> {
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
                by: reading.by.clone(),
                at: record.at,
            },
        );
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

    /// Whether `limb` may state a fact about `source`: its description in
    /// force now, as this fact folds, reads it. Live and replay fold the same
    /// descriptions in the same order, so both decide alike.
    pub(super) fn sees(&self, limb: LimbId, source: &Source) -> bool {
        self.described(limb)
            .is_some_and(|d| (d.description.sets.iter()).any(|set| set.sight.of(source).is_some()))
    }

    /// The outside facts' authorship rule: a reader's facts come from the
    /// limb that reads their source, made by code; what Max knows of gaps
    /// and people comes from Max, or the brain for an agent. A fix and a
    /// redaction are stated by no one until their folds check them.
    pub(super) fn authorised_outside(&self, by: &Author, fact: &Fact) -> bool {
        let read = |source: &Source, performer: &Performer| match by {
            Author::Limb(limb) => {
                matches!(performer, Performer::Code { .. }) && self.sees(*limb, source)
            }
            Author::Brain | Author::Max => false,
        };
        match fact {
            Fact::Reading(r) => read(&r.thing.source, &r.by),
            Fact::Sweep(s) => read(&s.source, &s.by),
            Fact::Tail(t) => read(&t.thing.source, &t.by),
            Fact::Said(s) => read(&s.place.thing.source, &s.by),
            Fact::Blind(_) | Fact::Person(_) => matches!(by, Author::Max | Author::Brain),
            Fact::Fix(_) | Fact::Redacted(_) => false,
            _ => unreachable!("authorised_outside is given only the outside's facts"),
        }
    }

    /// The limb connected now whose description reads `source`, other than
    /// `except`: the one writer of its facts.
    pub(super) fn reader(&self, source: &Source, except: Option<LimbId>) -> Option<LimbId> {
        (self.described.keys())
            .filter(|limb| Some(**limb) != except)
            .find(|limb| self.connected(**limb).is_some() && self.sees(**limb, source))
            .copied()
    }

    // Reading.

    /// What the harness knows of `thing` at `now`: its newest reading, as of
    /// the newest sweep that confirmed it, and why it may be out of date.
    pub fn known(&self, thing: &Thing, now: Timestamp) -> Option<Known> {
        let newest = self.outside.readings.get(thing)?;
        let swept = self.outside.sweeps.get(&thing.source);
        let confirmed = swept.and_then(|s| s.confirmed(thing));
        Some(Known {
            reading: newest.event,
            says: newest.says.clone(),
            read_at: newest.at,
            changed_at: newest.changed_at,
            as_of: confirmed.map_or(newest.at, |at| at.max(newest.at)),
            stale: self.stale_of(thing, now),
        })
    }

    /// Every thing with a reading, in order.
    pub fn things(&self) -> impl Iterator<Item = &Thing> {
        self.outside.readings.keys()
    }

    /// Why what the harness knows of `thing` may be out of date at `now`:
    /// no limb reads its source, its source cannot be read, its reader has
    /// gone quiet, or nothing watches it.
    fn stale_of(&self, thing: &Thing, now: Timestamp) -> Option<Stale> {
        let source = &thing.source;
        let Some(limb) = self.reader(source, None) else {
            return Some(Stale::Unconnected {
                since: self.unconnected_since(source),
            });
        };
        let swept = self.outside.sweeps.get(source);
        if let Some((why, since)) = self.unseen(source) {
            return Some(Stale::Unseen { why, since });
        }
        let (since, every) = self.sweep_owed(limb, source)?;
        if now.0 - since.0 > every as i64 {
            return Some(Stale::Late {
                expected: every,
                since,
            });
        }
        let named = self.named_things().contains(thing);
        let confirmed = swept.is_some_and(|s| s.confirmed(thing) == Some(s.newest.0));
        (!named && !confirmed).then_some(Stale::Unwatched)
    }

    /// Since when no limb has read `source`: when the last one that read it
    /// was lost, else when this brain launched.
    fn unconnected_since(&self, source: &Source) -> Timestamp {
        let lost = (self.reach.iter())
            .filter(|(limb, _)| self.sees(**limb, source))
            .map(|(_, reached)| reached.at.at)
            .max();
        lost.or_else(|| self.launch.as_ref().map(|(mark, _)| mark.at))
            .unwrap_or(Timestamp(0))
    }

    /// Why `source` cannot be read now, and since when, if its newest sweep
    /// could not read it.
    pub fn unseen(&self, source: &Source) -> Option<(Unseen, Timestamp)> {
        let swept = self.outside.sweeps.get(source)?;
        let Outcome::Unseen(why) = &swept.newest.1.outcome else {
            return None;
        };
        let since = match &swept.turned {
            Some((at, turned)) if matches!(turned.outcome, Outcome::Unseen(_)) => *at,
            _ => swept.newest.0,
        };
        Some((why.clone(), since))
    }

    /// Every source a sweep has been stated for, with its newest sweep and
    /// when.
    pub fn sweeps(&self) -> impl Iterator<Item = (&Source, Timestamp, &Sweep)> {
        (self.outside.sweeps.iter()).map(|(source, s)| (source, s.newest.0, &s.newest.1))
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

    /// What `limb` is asked to read: each thing the brain names whose
    /// source it reads, with the version the brain holds and the reader
    /// that made it.
    pub(super) fn watched(&self, limb: LimbId) -> Vec<Watched> {
        (self.named_things().into_iter())
            .filter(|thing| self.sees(limb, &thing.source))
            .map(|thing| {
                let known = self.outside.readings.get(&thing).and_then(|n| match &n.by {
                    Performer::Code { name, rules, .. } => Some(Held {
                        says: n.id,
                        reader: name.clone(),
                        rules: *rules,
                    }),
                    Performer::Max | Performer::Model { .. } => None,
                });
                Watched { thing, known }
            })
            .collect()
    }

    /// How far `log` has been imported.
    pub fn tail(&self, log: &Thing) -> Option<&crate::outside::Tail> {
        self.outside.tails.get(log)
    }

    /// The times after which what the brain shows changes with no new fact:
    /// a rate limit's reset, a thing's `not_before`, a reader's sweep
    /// falling late. The brain shows its state again as each passes.
    pub fn wakes(&self) -> BTreeSet<Timestamp> {
        let limits = (self.outside.sweeps.values()).filter_map(|s| match &s.newest.1.outcome {
            Outcome::Unseen(Unseen::Limited { until }) => Some(*until),
            _ => None,
        });
        let starts = (self.outside.readings.values())
            .filter(|n| n.says.ended.is_none())
            .filter_map(|n| n.says.not_before);
        let late = (self.outside.sweeps.keys()).filter_map(|source| {
            let (since, every) = self.sweep_owed(self.reader(source, None)?, source)?;
            Some(Timestamp(since.0 + every as i64 + 1))
        });
        limits.chain(starts).chain(late).collect()
    }

    /// Since when `limb` has owed a sweep of `source`, and how often its
    /// sight says it sweeps: from its newest sweep, or from when it
    /// connected if that is later.
    fn sweep_owed(&self, limb: LimbId, source: &Source) -> Option<(Timestamp, u64)> {
        let every = self.described(limb).and_then(|d| {
            (d.description.sets.iter()).find_map(|s| s.sight.of(source).map(|r| r.every))
        })?;
        let connected = self.connected(limb).map(|(_, mark)| mark.at)?;
        let swept = self.outside.sweeps.get(source);
        Some((
            swept.map_or(connected, |s| s.newest.0.max(connected)),
            every,
        ))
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

    /// The sources no code reads, and why.
    pub fn blind(&self) -> impl Iterator<Item = (&Source, &String)> {
        self.outside.blind.iter()
    }

    /// The person who holds `handle`, if one is known to.
    pub fn who(&self, handle: &Handle) -> Option<PersonId> {
        self.outside.holders.get(handle).copied()
    }

    pub fn person(&self, id: PersonId) -> Option<&Person> {
        self.outside.people.get(&id)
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
