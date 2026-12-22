use std::collections::{BTreeMap, BTreeSet};

use imbl::OrdMap;
use imbl::ordmap::DiffItem;
use serde::{Deserialize, Serialize};

use crate::decider::Standing;
use crate::record::{Live, Record, Schema};
use crate::time::Time;

/// What a follower holds of its decider: the rows it wants, as of one of
/// the decider's times, and its own standing there.
///
/// **Concept.** A replica of a derived relation. The decider derives each
/// follower's rows from its state (a tab's: the tasks on its map, the
/// session it has open, the drafts beside it; a limb's: the calls it must
/// run and stop), so a follower never folds what it cannot see in full.
/// `as_of` is the decider's time the rows are true at, and `standing` says
/// which of the follower's own records that time includes, so the follower
/// reads its acts' fate off the same view it shows. What Max had seen when
/// he acted is the `as_of` of the view on his screen, which his face states
/// as a fact of its own.
///
/// Two views share the rows the later was made from the earlier's with, so
/// telling what changed between them costs what is not shared
/// ([`Publisher`]).
///
/// **Vision.** The face as a replica that renders derived state; "the
/// result is replicated back out to the clients"; "I don't count my newly
/// submitted state as valid [...] until I've received the results of my
/// streaming query *as at* a time strictly later".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(bound(
    serialize = "K: Serialize, R: Serialize, F: Serialize",
    deserialize = "K: Ord + Clone + Deserialize<'de>, R: Clone + Deserialize<'de>, F: Deserialize<'de>"
))]
pub struct View<K: Ord, R, F> {
    pub as_of: Time,
    pub standing: Standing<F>,
    pub rows: OrdMap<K, R>,
}

/// A view moving on: the rows that changed since the follower's last
/// `as_of`, and its standing if that changed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step<K, R, F> {
    pub as_of: Time,
    /// The time of the rows this step applies to: the `as_of` of the view
    /// or step shipped before it. A follower holding rows of another time
    /// missed a step ([`Missed`]). Absent from a step answering a [`Hold`],
    /// which applies to the rows the hold named, and from a decider that
    /// predates it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<Time>,
    pub standing: Option<Standing<F>>,
    pub set: Vec<(K, R)>,
    pub gone: Vec<K>,
    /// The newest [`Want`] this step answers: the rows it leaves are cut to
    /// it, so a follower that hears no answer to a want knows it went
    /// unheard.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answers: Option<u64>,
}

/// One row's value as a decider and its followers both name it: a 64-bit
/// xxh3 of the row's bytes exactly as the decider serialised them, taken
/// by the same function natively and in wasm.
///
/// **Concept.** A row's content identity. Two rows with the same digest are
/// the same row, so it holds only over bytes, never over a value written
/// again by another serialiser. It lets a link resume from what a follower
/// says it holds, with nothing kept for the follower on the decider.
///
/// Written as 16 lowercase hex digits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RowDigest(pub u64);

impl RowDigest {
    pub fn of(bytes: &[u8]) -> RowDigest {
        RowDigest(xxhash_rust::xxh3::xxh3_64(bytes))
    }
}

impl Serialize for RowDigest {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&format_args!("{:016x}", self.0))
    }
}

impl<'de> Deserialize<'de> for RowDigest {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = <&str>::deserialize(deserializer)?;
        if text.len() != 16 {
            return Err(serde::de::Error::custom(format!(
                "a row digest is 16 hex digits, not {text:?}"
            )));
        }
        u64::from_str_radix(text, 16).map(RowDigest).map_err(|_| {
            serde::de::Error::custom(format!("a row digest is 16 hex digits, not {text:?}"))
        })
    }
}

/// A row that knows its digest without being serialised again.
pub trait Digested {
    fn digest(&self) -> RowDigest;
}

/// What a follower holds as a link opens: each row it holds, by key and
/// digest.
///
/// **Concept.** The follower's own claim, the first frame of a resuming
/// link, so the decider keeps nothing for a follower while it is away. A
/// relink, a decider's restart and a relaunch each cost a [`Step`] of what
/// differs, not a whole view. Keys the decider never derived, from another
/// decider or a view long gone, are simply rows its view lacks: the answer
/// removes them. Its invariant is [`Mirror::hold`]'s: it names exactly the
/// rows the mirror holds, so the step that answers it leaves the mirror
/// equal to the decider's view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
#[serde(bound(serialize = "K: Serialize", deserialize = "K: Ord + Deserialize<'de>"))]
pub struct Hold<K: Ord>(pub BTreeMap<K, RowDigest>);

/// What a decider ships a follower: a whole view on connecting, then steps,
/// with [`Live`] data between them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(bound(
    serialize = "K: Serialize, R: Serialize, F: Serialize, L: Serialize",
    deserialize = "K: Ord + Clone + Deserialize<'de>, R: Clone + Deserialize<'de>, F: Deserialize<'de>, L: Deserialize<'de>"
))]
pub enum Down<K: Ord, R, F, L> {
    View(View<K, R, F>),
    Step(Step<K, R, F>),
    Live(Live<L>),
}

/// What a follower ships its decider: its own records, with [`Live`] data
/// between them, and what it wants of its view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(bound(
    serialize = "L: Serialize, W: Serialize",
    deserialize = "L: Deserialize<'de>, W: Deserialize<'de>"
))]
pub enum Up<S: Schema, L, W = Never> {
    Record(Record<S>),
    Live(Live<L>),
    Want(Want<W>),
}

/// What a follower wants of its view, numbered by the follower.
///
/// **Concept.** Demand, stated by the follower on its link: which of the
/// decider's rows and live data it wants now (a tab's: what is on Max's
/// screen). It is the link's, never stored, so it ends with the link and a
/// new link states it afresh. The decider answers each with a [`Step`]
/// naming its `n` ([`Publisher::answer`]), empty if nothing differs, so a
/// follower that hears no answer knows the want went unheard.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Want<W> {
    /// Counts up on each link from 1.
    pub n: u64,
    pub want: W,
}

/// No value: the want of a follower that states none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Never {}

/// A decider's side of one follower's view: what the follower holds, so
/// it ships only what changed.
///
/// **Concept.** The link's whole state at the decider, and it is not
/// stored: a follower that reconnects, to this process or a restarted one,
/// says what it holds and gets what differs ([`Publisher::resume`]); one
/// that says nothing gets a whole view. So nothing about a follower ever
/// has to be kept for it while it is away.
pub struct Publisher<K: Ord, R, F> {
    holds: Holds<K, R, F>,
    /// The standing last shipped to a follower whose rows it holds are not
    /// known ([`Publisher::stand`] before any publish).
    stood: Option<Standing<F>>,
    /// The want the next step answers.
    answer: Option<u64>,
}

/// What a publisher knows the follower holds.
enum Holds<K: Ord, R, F> {
    /// Nothing it said: it gets a whole view.
    Unsaid,
    /// What it said it holds, and how to name a row as it does.
    Claimed(Hold<K>, fn(&R) -> RowDigest),
    /// The view last published.
    Shipped(View<K, R, F>),
}

impl<K: Ord, R, F> Default for Publisher<K, R, F> {
    fn default() -> Self {
        Publisher {
            holds: Holds::Unsaid,
            stood: None,
            answer: None,
        }
    }
}

impl<K: Ord, R: Digested, F> Publisher<K, R, F> {
    /// A publisher for a follower that holds `hold`. Its first publish is a
    /// step that carries standing and its `as_of`, sets each row whose
    /// digest differs from the hold's or that the hold lacks, and removes
    /// each held key that the view lacks. It is shipped even when it sets
    /// and removes nothing. Later publishes are as for any publisher.
    pub fn resume(hold: Hold<K>) -> Self {
        Publisher {
            holds: Holds::Claimed(hold, R::digest),
            stood: None,
            answer: None,
        }
    }

    /// Answer want `n`: the next publish or stand ships a step naming it,
    /// even one that sets and removes nothing. A follower that said nothing
    /// it holds is taken to hold nothing, so that step is the first.
    pub fn answer(&mut self, n: u64) {
        if let Holds::Unsaid = self.holds {
            self.holds = Holds::Claimed(Hold(BTreeMap::new()), R::digest);
        }
        self.answer = Some(n);
    }
}

impl<K: Ord + Clone, R: Clone + PartialEq, F: Clone + PartialEq> Publisher<K, R, F> {
    /// The view the follower holds: the last one published.
    pub fn shipped(&self) -> Option<&View<K, R, F>> {
        match &self.holds {
            Holds::Shipped(view) => Some(view),
            Holds::Unsaid | Holds::Claimed(..) => None,
        }
    }

    /// What to ship for `view`, now true: what the follower lacks of it the
    /// first time (a whole view, or the step that answers its hold), then
    /// only what changed, or nothing.
    pub fn publish<L>(&mut self, view: View<K, R, F>) -> Option<Down<K, R, F, L>> {
        let shipped = match std::mem::replace(&mut self.holds, Holds::Unsaid) {
            Holds::Unsaid => {
                self.holds = Holds::Shipped(view.clone());
                return Some(Down::View(view));
            }
            Holds::Claimed(Hold(held), digest) => {
                let set = view
                    .rows
                    .iter()
                    .filter(|(k, r)| held.get(*k) != Some(&digest(r)))
                    .map(|(k, r)| (k.clone(), r.clone()))
                    .collect();
                let gone = held
                    .into_keys()
                    .filter(|k| !view.rows.contains_key(k))
                    .collect();
                let step = Step {
                    as_of: view.as_of,
                    since: None,
                    standing: Some(view.standing.clone()),
                    set,
                    gone,
                    answers: self.answer.take(),
                };
                self.holds = Holds::Shipped(view);
                return Some(Down::Step(step));
            }
            Holds::Shipped(shipped) => shipped,
        };
        let (set, gone) = diff(&shipped.rows, &view.rows);
        let standing = (view.standing != shipped.standing).then(|| view.standing.clone());
        let step = Step {
            as_of: view.as_of,
            since: Some(shipped.as_of),
            standing,
            set,
            gone,
            answers: self.answer.take(),
        };
        let empty = step.standing.is_none() && step.set.is_empty() && step.gone.is_empty();
        if empty && step.answers.is_none() {
            // Nothing ships, so the follower's rows stay as of the time it heard.
            self.holds = Holds::Shipped(View {
                as_of: shipped.as_of,
                ..view
            });
            return None;
        }
        self.holds = Holds::Shipped(view);
        Some(Down::Step(step))
    }

    /// What to ship for `view` to a follower that is reading few of its rows
    /// (a tab Max can't see): its standing, if that changed, so it still
    /// learns what became of its own records, and what changed of the rows
    /// `view` has, which are only those it reads. The others wait for the
    /// next [`Publisher::publish`], which ships what differs from those it
    /// holds. A follower that has said nothing it holds is sent no rows. The step is as of the rows it holds where known, and of
    /// `view` otherwise.
    pub fn stand<L>(&mut self, view: View<K, R, F>) -> Option<Down<K, R, F, L>> {
        let (as_of, since, last) = match &mut self.holds {
            Holds::Shipped(shipped) => (
                shipped.as_of,
                Some(shipped.as_of),
                Some(&mut shipped.standing),
            ),
            Holds::Unsaid | Holds::Claimed(..) => (view.as_of, None, self.stood.as_mut()),
        };
        let standing = match last {
            Some(last) if *last == view.standing => None,
            Some(last) => {
                *last = view.standing.clone();
                Some(view.standing)
            }
            None => {
                self.stood = Some(view.standing.clone());
                Some(view.standing)
            }
        };
        let mut set = Vec::new();
        for (key, row) in view.rows {
            let moved = match &mut self.holds {
                Holds::Shipped(shipped) => {
                    shipped.rows.insert(key.clone(), row.clone()).as_ref() != Some(&row)
                }
                Holds::Claimed(Hold(held), digest) => {
                    let digest = digest(&row);
                    held.insert(key.clone(), digest) != Some(digest)
                }
                Holds::Unsaid => false,
            };
            if moved {
                set.push((key, row));
            }
        }
        let answers = self.answer.take();
        let ships = standing.is_some() || answers.is_some() || !set.is_empty();
        ships.then_some(Down::Step(Step {
            as_of,
            since,
            standing,
            set,
            gone: Vec::new(),
            answers,
        }))
    }
}

/// A follower's side of its view: the rows it holds, as of the decider's
/// time it last heard of.
pub struct Mirror<K: Ord, R, F> {
    view: Option<View<K, R, F>>,
}

impl<K: Ord, R, F> Default for Mirror<K, R, F> {
    fn default() -> Self {
        Mirror { view: None }
    }
}

impl<K: Ord, R, F> Mirror<K, R, F> {
    /// The view held, once one has arrived.
    pub fn view(&self) -> Option<&View<K, R, F>> {
        self.view.as_ref()
    }
}

impl<K: Ord + Clone, R: Digested, F> Mirror<K, R, F> {
    /// What this mirror holds, to resume a link from: every row it holds,
    /// by key and digest, and nothing before a view has arrived.
    pub fn hold(&self) -> Hold<K> {
        Hold(
            self.view
                .iter()
                .flat_map(|v| &v.rows)
                .map(|(k, r)| (k.clone(), r.digest()))
                .collect(),
        )
    }
}

/// A step that follows rows other than those a [`Mirror`] holds: one
/// shipped before it never arrived, or was not applied. The mirror is left
/// as it was; the follower links again, saying what it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Missed {
    /// The time of the rows held, if any are.
    pub held: Option<Time>,
    /// The time of the rows the step follows.
    pub since: Time,
}

impl std::fmt::Display for Missed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.held {
            Some(held) => write!(
                f,
                "a step follows rows as of {}, and those held are as of {held}",
                self.since
            ),
            None => write!(
                f,
                "a step follows rows as of {}, and none are held",
                self.since
            ),
        }
    }
}

impl std::error::Error for Missed {}

impl<K: Ord + Clone, R: Clone + PartialEq, F> Mirror<K, R, F> {
    /// Take in what the decider shipped, and say which rows changed: each
    /// key whose row differs from the one held before, set or gone, once,
    /// in key order. For a view, that is each key whose row it holds with
    /// another value than the view held, and each key the view held that
    /// it lacks; with no view held, every key it holds. For a step, each
    /// key it sets to another value than the one held, and each key it
    /// removes that was held. With no view held, a step applies to an empty
    /// one: it answers a [`Hold`] of nothing, which is what
    /// [`Mirror::hold`] says then, and its standing, which such an answer
    /// always carries, is the view's.
    ///
    /// A step that names the time it follows applies only to rows of that
    /// time ([`Missed`] otherwise), except one that brings the rows to the
    /// time they are already as of: a step heard twice changes nothing.
    pub fn apply<L>(&mut self, down: Down<K, R, F, L>) -> Result<Vec<K>, Missed> {
        Ok(match down {
            Down::View(view) => {
                let changed = match &self.view {
                    None => view.rows.keys().cloned().collect(),
                    Some(held) => {
                        let (set, gone) = diff(&held.rows, &view.rows);
                        let mut keys: Vec<K> =
                            set.into_iter().map(|(k, _)| k).chain(gone).collect();
                        keys.sort();
                        keys
                    }
                };
                self.view = Some(view);
                changed
            }
            Down::Step(step) => {
                let held = self.view.as_ref().map(|v| v.as_of);
                if let Some(since) = step.since
                    && held != Some(since)
                {
                    if held == Some(step.as_of) {
                        return Ok(Vec::new());
                    }
                    return Err(Missed { held, since });
                }
                let view = self.view.get_or_insert_with(|| View {
                    as_of: step.as_of,
                    standing: Standing::default(),
                    rows: OrdMap::new(),
                });
                view.as_of = step.as_of;
                if let Some(standing) = step.standing {
                    view.standing = standing;
                }
                let mut changed = BTreeSet::new();
                for key in step.gone {
                    if view.rows.remove(&key).is_some() {
                        changed.insert(key);
                    }
                }
                for (key, row) in step.set {
                    if view.rows.get(&key) != Some(&row) {
                        changed.insert(key.clone());
                        view.rows.insert(key, row);
                    }
                }
                changed.into_iter().collect()
            }
            Down::Live(_) => Vec::new(),
        })
    }
}

/// How `new` differs from `old`: each key whose row `new` holds with
/// another value than `old` (or that `old` lacks), with that row; and each
/// key `old` holds that `new` lacks. Both in key order, each key once.
/// What the two share is passed over, not compared.
fn diff<K: Ord + Clone, R: Clone + PartialEq>(
    old: &OrdMap<K, R>,
    new: &OrdMap<K, R>,
) -> (Vec<(K, R)>, Vec<K>) {
    let (mut set, mut gone) = (Vec::new(), Vec::new());
    for item in old.diff(new) {
        match item {
            DiffItem::Add(k, r) | DiffItem::Update { new: (k, r), .. } => {
                set.push((k.clone(), r.clone()));
            }
            DiffItem::Remove(k, _) => gone.push(k.clone()),
        }
    }
    (set, gone)
}
