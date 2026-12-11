//! What won't fit, over the record ([`crate::attention`]): the forecast's
//! inputs taken from the readings (who waits on Max by name, and his review
//! history the readings carry), his time away and what he told each
//! person, and the one line it owes when anyone needs telling. Nothing the
//! forecast computes is stored or decides what the fold keeps.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound;

use harness_forecast::clock::Day;
use harness_forecast::demand::Need;
use harness_forecast::reviews::Ask;
use harness_forecast::{self as forecast, Inputs, Kind, Promise, Since};

use super::State;
use crate::attention::{Line, Off, Owed, Place, Tell};
use crate::id::Timestamp;
use crate::outside::{Handle, Involved, Says, Source, Thing};

/// A reading's party for each time a review was asked of him by name.
const ASKED: &str = "asked";
/// A reading's party for each review of his, after this prefix its outcome.
const REVIEWED: &str = "reviewed: ";

/// One person waiting on him for one thing, as the forecast keys it.
struct Waiting {
    handle: Handle,
    promise: Promise,
}

impl State {
    /// Who holds `handle`, as one identity, and what to call them: the
    /// person a [`crate::fact::Fact::Person`] names, else the handle on its
    /// own source, so the same name on two sources is two people.
    fn holder(&self, handle: &Handle) -> (String, String) {
        match self.who(handle).and_then(|id| Some((id, self.person(id)?))) {
            Some((id, person)) => (format!("person {}", id.0), person.name.clone()),
            None => (
                format!("{}/{}", handle.source.0, handle.name),
                handle.name.clone(),
            ),
        }
    }

    /// Whether the holder of `person` waits on him for `thing` among `lines`.
    pub(super) fn waits_for(
        &self,
        lines: &BTreeMap<Owed, Line>,
        thing: &Thing,
        person: &Handle,
    ) -> bool {
        let (key, _) = self.holder(person);
        (lines.get(&Owed::Thing(thing.clone())))
            .is_some_and(|l| l.waits.iter().any(|h| self.holder(h).0 == key))
    }

    /// The forecast over everyone waiting on him by name among `lines`, and
    /// the line it owes, if anyone needs telling; `None` while nobody waits.
    pub(super) fn tell(
        &self,
        now: Timestamp,
        lines: &BTreeMap<Owed, Line>,
    ) -> Option<(Tell, Option<Line>)> {
        let waiting = self.waiting(lines);
        if waiting.is_empty() {
            return None;
        }
        let a = &self.attention;
        let zone = (a.zone.as_ref())
            .map(|z| z.offsets.clone())
            .unwrap_or_default();
        let mut holidays = BTreeSet::new();
        let mut away = Vec::new();
        for (&(from, back, off), _) in a.away.iter().filter(|(_, holds)| **holds) {
            match off {
                Off::Max => away.push(forecast::Away { from, back }),
                Off::Everyone => holidays.extend((from.0..back.0).map(Day)),
            }
        }
        // What he told about a thing nobody waits on now ended with the
        // wait; it is kept, and applies again if the reading brings it back.
        let told = (a.told.values())
            .filter_map(|(told, at)| {
                let (person, _) = self.holder(&told.person);
                let promise = told.thing.to_string();
                (waiting.iter())
                    .any(|w| w.promise.id == promise && w.promise.person == person)
                    .then(|| forecast::Told {
                        promise,
                        person,
                        date: told.date,
                        at: at.0,
                        wait: told.wait.unwrap_or(*at).0,
                        words: told.words.clone(),
                    })
            })
            .collect();
        let (reviews, sources) = self.reviews(now);
        // The history is whole since the latest moment each source that
        // carries it says it holds everything from; any source that cannot
        // say leaves it open.
        let complete_since = (sources.iter())
            .map(|s| self.complete_since(s).map(|t| t.0))
            .collect::<Option<Vec<_>>>()
            .and_then(|ts| ts.into_iter().max());
        let needs = (lines.values())
            .filter(|l| matches!(l.owed, Owed::Thing(_)))
            .flat_map(|l| {
                (l.needs.iter()).map(|on| Need {
                    promise: l.owed.to_string(),
                    on: on.to_string(),
                })
            })
            .collect();
        let inputs = Inputs {
            as_of: now.0,
            zone,
            holidays,
            away,
            complete_since,
            reviews,
            promises: waiting.iter().map(|w| w.promise.clone()).collect(),
            told,
            needs,
        };
        let result = match a.zone {
            Some(_) => forecast::forecast(&inputs),
            None => Err(vec![
                "the brain has not read its machine's time zone; its log says why".to_string(),
            ]),
        };
        let mut people = BTreeMap::new();
        for w in &waiting {
            (people.entry(w.promise.person.clone())).or_insert_with(|| w.handle.clone());
        }
        let (title, named): (String, BTreeSet<&str>) = match &result {
            Ok(f) if f.action.is_empty() => {
                return Some((
                    Tell {
                        forecast: result,
                        people,
                    },
                    None,
                ));
            }
            Ok(f) => (
                f.headline(),
                f.action.iter().map(|l| l.person.as_str()).collect(),
            ),
            Err(errors) => (
                format!(
                    "The forecast of what won't fit cannot run: {}",
                    errors.join("; ")
                ),
                waiting.iter().map(|w| w.promise.person.as_str()).collect(),
            ),
        };
        let entered = (waiting.iter())
            .filter(|w| named.contains(w.promise.person.as_str()))
            .map(|w| w.promise.since.start())
            .min()?;
        let waits = (named.iter())
            .filter_map(|n| people.get(*n).cloned())
            .collect();
        let line = Line {
            owed: Owed::Tell,
            title,
            place: Place::Person,
            entered: Timestamp(entered),
            waits,
            known: None,
            said_done: None,
            needs: Vec::new(),
            serves: None,
            stopped: None,
            by: None,
        };
        Some((
            Tell {
                forecast: result,
                people,
            },
            Some(line),
        ))
    }

    /// Each person waiting on him by name among `lines`, once per thing.
    fn waiting(&self, lines: &BTreeMap<Owed, Line>) -> Vec<Waiting> {
        let mut waiting = Vec::new();
        for line in lines.values() {
            let (Owed::Thing(thing), Some(known)) = (&line.owed, &line.known) else {
                continue;
            };
            let says = &known.says;
            let (kind, since, asked_again) = match open_wait(says) {
                Some((start, again)) => (Kind::Review, Since::At(start), again),
                None => (
                    Kind::Answer,
                    (says.since).map_or(Since::Before(line.entered.0), |t| Since::At(t.0)),
                    None,
                ),
            };
            let what = match kind {
                Kind::Review => format!("the review of {}", says.name),
                Kind::Answer => format!("{} ({})", says.title, says.name),
            };
            let mut seen = BTreeSet::new();
            for handle in &line.waits {
                let (person, name) = self.holder(handle);
                if seen.insert(person.clone()) {
                    waiting.push(Waiting {
                        handle: handle.clone(),
                        promise: Promise {
                            id: thing.to_string(),
                            person,
                            name,
                            what: what.clone(),
                            kind,
                            since,
                            asked_again,
                        },
                    });
                }
            }
        }
        waiting
    }

    /// Every review asked of him by name, from the history the readings
    /// carry: each wait from the first ask after a review of his (an ask
    /// again before he reviewed is the same wait) to his next review; and
    /// the sources they came from.
    fn reviews(&self, now: Timestamp) -> (Vec<Ask>, BTreeSet<Source>) {
        let mut asks = Vec::new();
        let mut sources = BTreeSet::new();
        for thing in self.things() {
            let Some(known) = self.known(thing, now) else {
                continue;
            };
            let says = &known.says;
            let reviewed = times(says, |r| r.starts_with(REVIEWED));
            let gone = (says.ended.is_some()).then(|| known.changed_at.unwrap_or(known.read_at).0);
            let mut waits = BTreeSet::new();
            for at in times(says, |r| r == ASKED) {
                let answered = reviewed.range(at..).next().copied();
                if waits.insert(answered) {
                    sources.insert(thing.source.clone());
                    asks.push(Ask {
                        pr: thing.to_string(),
                        asked: at,
                        answered,
                        gone,
                    });
                }
            }
        }
        (asks, sources)
    }
}

/// When the parties whose relation passes `relation` began, in order.
fn times(says: &Says, relation: impl Fn(&str) -> bool) -> BTreeSet<i64> {
    (says.parties.iter())
        .filter(|p: &&Involved| relation(&p.relation))
        .filter_map(|p| p.since.map(|t| t.0))
        .collect()
}

/// The review wait no review of his has answered yet: when it began (the
/// first ask after his last review) and, if they asked again since, when
/// they last did.
fn open_wait(says: &Says) -> Option<(i64, Option<i64>)> {
    let last_review = times(says, |r| r.starts_with(REVIEWED)).last().copied();
    let after = last_review.map_or(Bound::Unbounded, Bound::Excluded);
    let asked = times(says, |r| r == ASKED);
    let mut open = asked.range((after, Bound::Unbounded));
    let start = *open.next()?;
    Some((start, open.next_back().copied()))
}

impl Tell {
    /// Gives each line the soonest date anyone waiting on it expects it by,
    /// as the forecast computed it, and the tell line the soonest of the
    /// promises it holds: the first row's order.
    pub(super) fn soonest(&self, lines: &mut BTreeMap<Owed, Line>) {
        let Ok(f) = &self.forecast else {
            return;
        };
        let expected = |p: &forecast::Dated| p.expected.as_ref().map(|e| Timestamp(e.at));
        let mut by: BTreeMap<&str, Timestamp> = BTreeMap::new();
        for (id, at) in (f.promises.iter()).filter_map(|p| Some((p.id.as_str(), expected(p)?))) {
            let soonest = by.entry(id).or_insert(at);
            *soonest = (*soonest).min(at);
        }
        for line in lines.values_mut() {
            line.by = match &line.owed {
                Owed::Thing(thing) => by.get(thing.to_string().as_str()).copied(),
                Owed::Tell => (f.promises.iter())
                    .filter(|p| p.verdict.line())
                    .filter_map(expected)
                    .min(),
                Owed::Reply(_) => None,
            };
        }
    }
}
