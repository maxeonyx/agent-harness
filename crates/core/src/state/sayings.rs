//! The fold of Max's words found in other tools, and of whose each send
//! is ([`crate::words`]). The view is kept whole as it folds, so reading
//! it is a lookup, and a fold judges again only the sends it touches: the
//! send itself, the sends that open a session with the same words, and
//! the sends a head begins.

use std::collections::BTreeSet;

use imbl::{OrdMap, OrdSet};

use super::State;
use crate::fact::Stated;
use crate::id::{Digest, EventId, TaskId, Timestamp, ValueId};
use crate::outside::{Performer, Source, Thing};
use crate::words::{Attributed, HEAD, Held, OPENS, Place, Said, Saying, SayingId, Who, Whose};
use serde::{Deserialize, Serialize};

/// Max's words found in other tools, and whose each send is now.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Sayings {
    /// Every send an importer found: each place it is recorded, with whose
    /// the store says it is there and the reading that said so.
    found: OrdMap<SayingId, OrdMap<Place, Found>>,
    /// The same sends by what was said: each time they were sent.
    elsewhere: OrdMap<ValueId, OrdSet<Timestamp>>,
    /// Max's word on whose a session's sends are (no entry), or a send's.
    attributed: OrdMap<(Thing, Option<String>), Whose>,
    /// The sends at each session's places that are not copies.
    originals: OrdMap<Thing, OrdSet<SayingId>>,
    /// The sessions of a source each words are the first send of.
    opening: OrdMap<(Source, ValueId), OrdSet<Thing>>,
    /// The digest of each send's first [`HEAD`] bytes, where it is longer.
    heads: OrdMap<ValueId, Digest>,
    /// The sends a head begins, not as copies, by session.
    begins: OrdMap<(Source, Digest), OrdMap<Thing, OrdSet<SayingId>>>,
    /// Whose each found send is now, and the source it is counted under:
    /// its first place's.
    judged: OrdMap<SayingId, (Source, Whose)>,
    /// Since when each found send not his has been held out of his words.
    held: OrdMap<SayingId, Since>,
    /// How many found sends of each source are whose.
    tally: OrdMap<(Source, Who), usize>,
    /// Max's words said first-hand in this brain: to which task, by which
    /// event.
    spoken: OrdMap<SayingId, (TaskId, EventId)>,
}

/// A place's statement of a send.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Found {
    whose: Whose,
    /// The code that read it, and the version of its rules.
    reading: (String, u32),
}

/// When a send was held out of his words, and what did it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Since {
    at: Timestamp,
    because: Option<Thing>,
    was_his: bool,
}

/// What a fold changed, for the sends to judge again.
#[derive(Default)]
struct Touched {
    sayings: BTreeSet<SayingId>,
    opening: BTreeSet<(Source, ValueId)>,
    begins: BTreeSet<(Source, Digest)>,
}

impl Sayings {
    /// A send an importer found, stated in `record`. A newer reading of a
    /// send by the same code (a version of its rules after the one that
    /// stated its places) replaces that code's older places of it; an older
    /// reading after a newer one is not taken.
    pub(super) fn found(&mut self, said: &Said, record: &Stated) {
        let id = SayingId {
            at: said.at,
            words: said.words,
        };
        let reading = match &said.by {
            Performer::Code { name, rules, .. } => (name.clone(), *rules),
            _ => (String::new(), 0),
        };
        let mut places = self.found.get(&id).cloned().unwrap_or_default();
        let same = |f: &Found| f.reading.0 == reading.0;
        if places.values().any(|f| same(f) && f.reading.1 > reading.1) {
            return;
        }
        let mut touched = Touched::default();
        let older: Vec<Place> = (places.iter())
            .filter(|(_, f)| same(f) && f.reading.1 < reading.1)
            .map(|(p, _)| p.clone())
            .collect();
        for place in older {
            places.remove(&place);
            self.unindex(id, &place, &places, &mut touched);
        }
        let found = Found {
            whose: said.whose.clone(),
            reading,
        };
        places.insert(said.place.clone(), found);
        self.found.insert(id, places);
        let bytes = (record.values.iter()).find(|v| v.id() == said.words);
        self.index(id, &said.place, bytes.map(|b| &b[..]), &mut touched);
        let mut times = (self.elsewhere.get(&said.words).cloned()).unwrap_or_default();
        times.insert(said.at);
        self.elsewhere.insert(said.words, times);
        touched.sayings.insert(id);
        self.rejudge(touched, record.at, Some(&said.place.thing));
    }

    /// Max says whose a session's sends, or one send's, are.
    pub(super) fn attribute(&mut self, attributed: &Attributed, at: Timestamp) {
        let about = (attributed.session.clone(), attributed.entry.clone());
        self.attributed.insert(about, attributed.whose.clone());
        let at_it = |p: &Place| {
            p.thing == attributed.session
                && (attributed.entry.as_ref()).is_none_or(|entry| *entry == p.entry)
        };
        let touched = Touched {
            sayings: (self.found.iter())
                .filter(|(_, places)| places.keys().any(at_it))
                .map(|(id, _)| *id)
                .collect(),
            ..Touched::default()
        };
        self.rejudge(touched, at, None);
    }

    /// Max said `words` first-hand to `to`, as `event` delivered them.
    pub(super) fn spoke(&mut self, id: SayingId, to: TaskId, event: EventId) {
        self.spoken.insert(id, (to, event));
    }

    /// `place` holds `id` as an original: the session's first send and
    /// the head's sessions may change.
    fn index(&mut self, id: SayingId, place: &Place, bytes: Option<&[u8]>, touched: &mut Touched) {
        if place.copy {
            return;
        }
        let thing = &place.thing;
        let mut ids = self.originals.get(thing).cloned().unwrap_or_default();
        let first = ids.get_min().copied();
        ids.insert(id);
        let now = ids.get_min().copied();
        self.originals.insert(thing.clone(), ids);
        self.reopen(thing, first, now, touched);
        let head = match bytes {
            Some(bytes) => bytes.get(..HEAD).map(Digest::of),
            None => self.heads.get(&id.words).copied(),
        };
        let Some(head) = head else {
            return;
        };
        self.heads.insert(id.words, head);
        let key = (thing.source.clone(), head);
        let mut sessions = self.begins.get(&key).cloned().unwrap_or_default();
        let mut ids = sessions.get(thing).cloned().unwrap_or_default();
        if ids.insert(id).is_none() {
            sessions.insert(thing.clone(), ids);
            self.begins.insert(key.clone(), sessions);
            touched.begins.insert(key);
        }
    }

    /// `place` no longer holds `id`, which still has `remaining`.
    fn unindex(
        &mut self,
        id: SayingId,
        place: &Place,
        remaining: &OrdMap<Place, Found>,
        touched: &mut Touched,
    ) {
        let thing = &place.thing;
        if place.copy || remaining.keys().any(|p| !p.copy && p.thing == *thing) {
            return;
        }
        if let Some(mut ids) = self.originals.get(thing).cloned() {
            let first = ids.get_min().copied();
            ids.remove(&id);
            let now = ids.get_min().copied();
            if ids.is_empty() {
                self.originals.remove(thing);
            } else {
                self.originals.insert(thing.clone(), ids);
            }
            self.reopen(thing, first, now, touched);
        }
        let Some(head) = self.heads.get(&id.words).copied() else {
            return;
        };
        let key = (thing.source.clone(), head);
        let Some(mut sessions) = self.begins.get(&key).cloned() else {
            return;
        };
        if let Some(mut ids) = sessions.get(thing).cloned() {
            ids.remove(&id);
            if ids.is_empty() {
                sessions.remove(thing);
            } else {
                sessions.insert(thing.clone(), ids);
            }
            self.begins.insert(key.clone(), sessions);
            touched.begins.insert(key);
        }
    }

    /// `thing`'s first send was `before` and is `now`.
    fn reopen(
        &mut self,
        thing: &Thing,
        before: Option<SayingId>,
        now: Option<SayingId>,
        touched: &mut Touched,
    ) {
        if before == now {
            return;
        }
        for (first, opens) in [(before, false), (now, true)] {
            let Some(first) = first else {
                continue;
            };
            let key = (thing.source.clone(), first.words);
            let mut sessions = self.opening.get(&key).cloned().unwrap_or_default();
            if opens {
                sessions.insert(thing.clone());
            } else {
                sessions.remove(thing);
            }
            if sessions.is_empty() {
                self.opening.remove(&key);
            } else {
                self.opening.insert(key.clone(), sessions);
            }
            touched.opening.insert(key);
            touched.sayings.insert(first);
        }
    }

    /// Judge again every send `touched` reaches, as of `at`, moved by a
    /// send in `because` (none: by Max's word).
    fn rejudge(&mut self, touched: Touched, at: Timestamp, because: Option<&Thing>) {
        let mut ids = touched.sayings;
        for key in &touched.opening {
            for thing in self.opening.get(key).into_iter().flatten() {
                ids.extend(self.first(thing));
            }
        }
        for key in &touched.begins {
            for sends in self.begins.get(key).into_iter().flat_map(|s| s.values()) {
                ids.extend(sends.iter().copied());
            }
        }
        for id in ids {
            self.judge_again(id, at, because);
        }
    }

    fn judge_again(&mut self, id: SayingId, at: Timestamp, because: Option<&Thing>) {
        let Some(now) = self.judge(id) else {
            return;
        };
        let before = self.judged.get(&id).cloned();
        if before.as_ref() == Some(&now) {
            return;
        }
        if let Some((source, whose)) = &before {
            let key = (source.clone(), whose.who.clone());
            match self.tally.get(&key).copied() {
                Some(1) | None => self.tally.remove(&key),
                Some(n) => self.tally.insert(key, n - 1),
            };
        }
        let key = (now.0.clone(), now.1.who.clone());
        let n = self.tally.get(&key).copied().unwrap_or(0);
        self.tally.insert(key, n + 1);
        let was_his = before.as_ref().is_some_and(|(_, w)| w.who == Who::Max);
        if now.1.who == Who::Max {
            self.held.remove(&id);
        } else if before.is_none() || was_his {
            let since = Since {
                at,
                because: because.filter(|_| was_his).cloned(),
                was_his,
            };
            self.held.insert(id, since);
        }
        self.judged.insert(id, now);
    }

    /// The first send at an original place of `thing`.
    fn first(&self, thing: &Thing) -> Option<SayingId> {
        self.originals.get(thing)?.get_min().copied()
    }

    /// Whose a found send is, and the source it is counted under: Max's
    /// word on it at any of its places (on the send, else on its session),
    /// else as judged at its places not copies, or at its copies where it
    /// has no other, his if it is at any of them.
    fn judge(&self, id: SayingId) -> Option<(Source, Whose)> {
        let places = self.found.get(&id)?;
        let source = places.keys().next()?.thing.source.clone();
        let word = |send: bool| {
            (places.keys()).find_map(|p| {
                let entry = send.then(|| p.entry.clone());
                self.attributed.get(&(p.thing.clone(), entry))
            })
        };
        if let Some(his) = word(true).or_else(|| word(false)) {
            return Some((source, his.clone()));
        }
        let originals = places.keys().any(|p| !p.copy);
        let judged: Vec<Whose> = (places.iter())
            .filter(|(place, _)| !originals || !place.copy)
            .map(|(place, found)| self.whose_at(id, place, &found.whose))
            .collect();
        let his = judged.iter().find(|w| w.who == Who::Max);
        Some((
            source,
            (his.or(judged.first()).cloned()).unwrap_or_default(),
        ))
    }

    /// Whose a send is at `place`, where its store says `stated`: a
    /// program's or an agent's as the store says; else not known where it
    /// opens its session and its words open [`OPENS`] or more sessions of
    /// the source, or where its first [`HEAD`] bytes begin sends in that
    /// many; else his.
    fn whose_at(&self, id: SayingId, place: &Place, stated: &Whose) -> Whose {
        if stated.who != Who::Max {
            return stated.clone();
        }
        let source = &place.thing.source;
        let unknown = |evidence: String| Whose {
            who: Who::Unknown,
            evidence,
        };
        let opened = (self.opening.get(&(source.clone(), id.words))).map_or(0, |s| s.len());
        if self.first(&place.thing) == Some(id) && opened >= OPENS {
            return unknown(format!(
                "its words open {OPENS} or more sessions of {}",
                source.0
            ));
        }
        let begun = (self.heads.get(&id.words))
            .and_then(|head| self.begins.get(&(source.clone(), *head)))
            .map_or(0, |s| s.len());
        if begun >= OPENS {
            return unknown(format!(
                "its first {HEAD} bytes begin sends in {OPENS} or more sessions of {}",
                source.0
            ));
        }
        stated.clone()
    }

    /// The chat of this brain that `id` was sent to, as `event`.
    fn chat(&self, id: SayingId) -> Option<Place> {
        let (task, event) = self.spoken.get(&id)?;
        Some(Place {
            thing: Thing {
                source: Source::here(),
                kind: "chat".into(),
                name: task.to_string(),
            },
            entry: event.to_string(),
            cwd: None,
            copy: false,
        })
    }

    /// The program that sent `id` to a chat of this brain, if one did: it
    /// attributed the send to itself, since a delivery comes from Max's tab
    /// whoever used it.
    fn script(&self, id: SayingId) -> Option<&str> {
        let place = self.chat(id)?;
        match &(self.attributed.get(&(place.thing, Some(place.entry)))?).who {
            Who::Program(name) => Some(name),
            Who::Max | Who::Agent | Who::Unknown => None,
        }
    }

    fn his(&self, id: SayingId) -> bool {
        (self.spoken.contains_key(&id) && self.script(id).is_none())
            || (self.judged.get(&id)).is_some_and(|(_, w)| w.who == Who::Max)
    }

    /// Every send, with its places and whose it is: a send Max said to
    /// this brain is his whatever an importer says, unless a script sent it.
    fn all(&self) -> OrdMap<SayingId, Saying> {
        let mut all: OrdMap<SayingId, Saying> = (self.judged.iter())
            .map(|(id, (_, whose))| {
                let places = self.found.get(id).into_iter().flat_map(|p| p.keys());
                let saying = Saying {
                    id: *id,
                    places: places.cloned().collect(),
                    whose: whose.clone(),
                };
                (*id, saying)
            })
            .collect();
        for id in self.spoken.keys().filter(|id| self.script(**id).is_none()) {
            let Some(place) = self.chat(*id) else {
                continue;
            };
            let mut saying = all.get(id).cloned().unwrap_or(Saying {
                id: *id,
                places: Default::default(),
                whose: Whose::default(),
            });
            saying.places.insert(place);
            saying.whose = Whose::default();
            all.insert(*id, saying);
        }
        all
    }
}

impl State {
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
        self.outside
            .words
            .all()
            .into_iter()
            .map(|(_, s)| s)
            .collect()
    }

    /// How many sayings of his there are, here and elsewhere: the count of
    /// [`State::sayings`], with nothing built.
    pub fn sayings_count(&self) -> usize {
        let words = &self.outside.words;
        let found = (words.tally.iter())
            .filter(|((_, who), _)| *who == Who::Max)
            .map(|(_, n)| n)
            .sum::<usize>();
        let only_here = (words.spoken.keys())
            .filter(|id| words.script(**id).is_none())
            .filter(|id| (words.judged.get(*id)).is_none_or(|(_, w)| w.who != Who::Max))
            .count();
        found + only_here
    }

    /// How many sends found in each source are whose.
    pub fn whose_counts(&self) -> impl Iterator<Item = (&Source, &Who, usize)> {
        (self.outside.words.tally.iter()).map(|((source, who), n)| (source, who, *n))
    }

    /// Every send found in another tool that is not his words, with why and
    /// since when, oldest hold first.
    pub fn held_out(&self) -> Vec<Held> {
        let words = &self.outside.words;
        let mut held: Vec<Held> = (words.held.iter())
            .filter(|(id, _)| !words.spoken.contains_key(*id))
            .filter_map(|(id, since)| {
                let (_, whose) = words.judged.get(id)?;
                Some(Held {
                    saying: Saying {
                        id: *id,
                        places: (words.found.get(id)?.keys()).cloned().collect(),
                        whose: whose.clone(),
                    },
                    since: since.at,
                    because: since.because.clone(),
                    was_his: since.was_his,
                })
            })
            .collect();
        held.sort_by_key(|h| (h.since, h.saying.id));
        held
    }

    /// The program that sent `words` at `at` to a chat of this brain, if it
    /// was one rather than Max.
    pub fn script(&self, words: ValueId, at: Timestamp) -> Option<&str> {
        self.outside.words.script(SayingId { at, words })
    }

    /// When Max last said `words` by `at`, here or elsewhere, or first said
    /// them if that was after: a label stands for the same words however
    /// often he says them, so this dates the time a quote made at `at` means.
    pub fn said_by(&self, words: ValueId, at: Timestamp) -> Option<Timestamp> {
        let all = &self.outside.words;
        let elsewhere = all.elsewhere.get(&words).into_iter().flatten().copied();
        let mut times: Vec<_> = (all.spoken.keys())
            .filter(|id| id.words == words)
            .map(|id| id.at)
            .chain(elsewhere)
            .filter(|&at| all.his(SayingId { at, words }))
            .collect();
        times.sort();
        (times.iter().rfind(|t| **t <= at))
            .or(times.first())
            .copied()
    }

    /// When Max last said `words` to `task` itself.
    pub fn said_to(&self, task: TaskId, words: ValueId) -> Option<Timestamp> {
        let spoken = &self.outside.words.spoken;
        (spoken.iter())
            .filter(|(id, (to, _))| id.words == words && *to == task)
            .map(|(id, _)| id.at)
            .max()
    }

    /// When Max first said `words` in another tool, if he did.
    pub(super) fn said_elsewhere(&self, words: ValueId) -> Option<Timestamp> {
        let times = self.outside.words.elsewhere.get(&words)?;
        (times.iter().copied()).find(|&at| self.outside.words.his(SayingId { at, words }))
    }

    /// The words of every send recorded, here and elsewhere, whoever sent
    /// them: [`State::said`] says whether Max did. With nothing built, unlike
    /// [`State::sayings`].
    pub fn words(&self) -> impl Iterator<Item = ValueId> + '_ {
        (self.said.keys())
            .chain(self.outside.words.elsewhere.keys())
            .copied()
    }

    /// Every one of Max's words said in another tool, once each.
    pub fn words_elsewhere(&self) -> impl Iterator<Item = ValueId> + '_ {
        (self.outside.words.elsewhere.keys().copied())
            .filter(|&words| self.said_elsewhere(words).is_some())
    }
}
