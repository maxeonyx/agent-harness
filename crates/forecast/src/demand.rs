//! What won't fit together, whichever he picks: the reviews expected by
//! each date that need him, against the most he has ever done in as many
//! working days.
//!
//! **What he can do.** The reviews he answered on each working day of his
//! with a review waiting, in order. In any `k` of his working days he is
//! taken to do at most the most he did in any `k` such days in a row: his
//! record shows he works in bursts, so an average says he cannot do even
//! one review in a day when he often does three. Only how many he does is
//! measured, not which ones he picks: his record shows the first is steady
//! and the second is not, so the check holds whichever he picks. Reviews
//! are counted as equal units, a guess the replay tests.
//!
//! **What needs him.** Of the reviews asked of him and since settled, the
//! share he reviewed; the rest ended without him (merged on another's
//! approval, closed). Of `n` reviews expected, as many as need him at
//! least 85% of the time are counted ([`reviews::Q`]).
//!
//! **The check.** In row 1's order (soonest expected first, then the
//! longest waiting), at each date, the reviews counted by it less the most
//! he has done in his working days from today to it: at least that many
//! miss their dates, whichever he picks. The greatest such count, at the
//! soonest date it is reached, falls on the last reviews in the order by
//! then. Promises of no measured size are counted and listed, never as
//! costing nothing: they can only add to an overflow. Nothing is ever said
//! to fit: the most he has done is no promise of what he will pick.
//!
//! **Needs.** A promise needed by another must be done before the other's
//! date by the shortest time a review has taken him (a day over the most
//! he did in one); where the other's size is not known, how early is not
//! known, and is said so.
//!
//! **Replay.** At each past weekday 09:00, the check over the reviews then
//! open, with dates expected as they were implied then, against what
//! happened: each morning's claim "at least this many of the reviews
//! expected by then miss their dates" is kept once that many did, missed
//! once all were settled with fewer (one that ended without him did not
//! miss). A won't-fit is shown only while that replay passes (I13).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::clock::{Calendar, DAY, Day, Ms};
use crate::reviews::{self, Ask, At, MIN_ANSWERED, Q, Short, Tally};

/// One promise that cannot be begun before another thing is done.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Need {
    /// The promise's id.
    pub promise: String,
    /// What it needs done first: a promise's id, or any other thing open.
    pub on: String,
}

/// What his record says he does, from `from` to `to`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Capacity {
    /// Reviews answered on each of his working days with a review waiting,
    /// in order; one answered on a day off counts on his next such day.
    #[serde(skip)]
    done: Vec<usize>,
    /// How many such days.
    pub days: usize,
    /// Reviews he answered over them.
    pub answered: usize,
    /// Asks settled: reviewed by him, or ended without him.
    pub reviewed: usize,
    pub ended: usize,
    pub from: Day,
    pub to: Day,
}

impl Capacity {
    /// The most he did in any `k` of these days in a row; none where the
    /// history is shorter than `k` of them.
    pub fn most(&self, k: usize) -> Option<usize> {
        match k {
            0 => Some(0),
            k => self.done.windows(k).map(|w| w.iter().sum()).max(),
        }
    }

    /// Of `n` reviews, how many need him, at least `Q` of the time: the
    /// most `d` with a binomial chance of `d` or more at least `Q`.
    fn needing(&self, n: usize) -> usize {
        let p = self.reviewed as f64 / (self.reviewed + self.ended) as f64;
        let pmf: Vec<f64> = (0..=n)
            .map(|i| choose(n, i) * p.powi(i as i32) * (1.0 - p).powi((n - i) as i32))
            .collect();
        (0..=n)
            .rev()
            .find(|&d| pmf[d..].iter().sum::<f64>() >= Q)
            .unwrap_or(0)
    }

    /// The shortest working time a review has taken him.
    fn one(&self) -> Ms {
        DAY / self.most(1).unwrap_or(1).max(1) as Ms
    }

    pub fn words(&self) -> String {
        format!(
            "the most you have done in a run of your working days with a review waiting ({} reviews over {} such days from {} to {}), and of {} reviews asked of you since settled, the {} you reviewed (the other {} ended without you)",
            self.answered,
            self.days,
            self.from.words(),
            self.to.words(),
            self.reviewed + self.ended,
            self.reviewed,
            self.ended
        )
    }
}

fn choose(n: usize, k: usize) -> f64 {
    (0..k).fold(1.0, |c, i| c * (n - i) as f64 / (i + 1) as f64)
}

/// Each day of the history from its first ask, as it reads from the day
/// after: whether it was his working day with a review waiting, the
/// reviews he answered on it, and the asks settled on it. A day before a
/// moment's day reads the same from the history as it stood then, so one
/// record serves every morning of the replay.
struct Days {
    first: Day,
    each: Vec<OneDay>,
}

#[derive(Default, Clone, Copy)]
struct OneDay {
    waiting: bool,
    answered: usize,
    reviewed: usize,
    ended: usize,
}

impl Days {
    fn new(asks: &[Ask], until: Day, his: &Calendar) -> Days {
        let first = asks.first().map_or(until, |a| his.zone.day(a.asked));
        let each = (first.0..until.0)
            .map(|d| {
                let (start, end) = (his.zone.midnight(Day(d)), his.zone.midnight(Day(d + 1)));
                let within = |x: Option<Ms>| x.is_some_and(|x| start <= x && x < end);
                let mut day = OneDay {
                    waiting: his.working(Day(d))
                        && asks.iter().any(|a| {
                            a.asked < end
                                && a.answered.is_none_or(|x| x >= start)
                                && a.gone.is_none_or(|x| x >= start)
                        }),
                    ..OneDay::default()
                };
                for a in asks {
                    day.answered += within(a.answered) as usize;
                    let reviewed = a.answered.is_some_and(|x| a.gone.is_none_or(|g| x <= g));
                    day.reviewed += (reviewed && within(a.answered)) as usize;
                    day.ended += (!reviewed && within(a.gone)) as usize;
                }
                day
            })
            .collect();
        Days { first, each }
    }

    /// What the whole days before `today` say he does.
    fn capacity(&self, today: Day) -> Result<Capacity, Short> {
        let n = ((today.0 - self.first.0).max(0) as usize).min(self.each.len());
        let (mut done, mut carry) = (Vec::new(), 0);
        for d in &self.each[..n] {
            if d.waiting {
                done.push(d.answered + carry);
                carry = 0;
            } else {
                carry += d.answered;
            }
        }
        let answered = self.each[..n].iter().map(|d| d.answered).sum();
        if answered < MIN_ANSWERED || done.is_empty() {
            return Err(Short::FewAnswered { answered });
        }
        Ok(Capacity {
            days: done.len(),
            done,
            answered,
            reviewed: self.each[..n].iter().map(|d| d.reviewed).sum(),
            ended: self.each[..n].iter().map(|d| d.ended).sum(),
            from: self.first,
            to: Day(today.0 - 1),
        })
    }
}

/// His working days from `t`'s day to the day that ends at `e`, both
/// whole: his day is not spread evenly over its hours, so today counts in
/// full, which can only make fewer claims.
fn days(t: Ms, e: Ms, his: &Calendar) -> usize {
    let (first, last) = (his.zone.day(t), his.zone.day(e - 1));
    (first.0..=last.0).filter(|&d| his.working(Day(d))).count()
}

/// Of reviews due at `dues` (sorted), how many miss their dates whichever
/// he picks, and the index of the last due by the soonest date at which
/// that many do; none where none need.
fn overflow(dues: &[Ms], cap: &Capacity, t: Ms, his: &Calendar) -> Option<(usize, usize)> {
    let mut best: Option<(usize, usize)> = None;
    for (j, &e) in dues.iter().enumerate() {
        if dues.get(j + 1) == Some(&e) {
            continue;
        }
        let Some(most) = cap.most(days(t, e, his)) else {
            continue;
        };
        let over = cap.needing(j + 1).saturating_sub(most);
        if over > best.map_or(0, |b| b.0) {
            best = Some((over, j));
        }
    }
    best
}

/// One thing in the check: a promise, or a thing one needs.
#[derive(Clone, Debug)]
pub struct Job {
    pub id: String,
    /// The end of the day expected, where known.
    pub due: Option<Ms>,
    /// When the wait began: second in row 1's order.
    pub start: Ms,
    /// A review, of one review's size; else its size is not known.
    pub review: bool,
}

/// What the check says of one promise, with the others.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Together {
    /// Not checked: no capacity measured, no date expected, or not a review.
    Outside,
    /// More reviews need him by its date than he has ever done in as many
    /// working days, whichever he picks.
    Over(Overflow),
    /// No overflow found, which is no promise that it fits; what the check
    /// could not see by its date.
    Within(Vec<String>),
}

/// Too many reviews by one date.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Overflow {
    /// Reviews expected by `by`, this one among them.
    pub due: usize,
    /// How many of them need him, at least 85% of the time.
    pub need: usize,
    pub by: Day,
    /// His working days from today to `by`, both whole.
    pub days: usize,
    /// The most he has done in as many of his working days.
    pub most: usize,
    /// How many miss their dates whichever he picks: `need` less `most`.
    pub miss: usize,
    /// Things of unknown size due by then: they only add to it.
    pub unknown: usize,
    /// The promise needing this one first, whose date brought its own forward.
    pub needed_by: Option<String>,
}

impl Overflow {
    pub fn words(&self) -> String {
        let mut s = format!(
            "{} reviews are expected by {}, and {} of them need you; the most you have done in {} of your working days is {}, so at least {} will miss their dates whichever you pick",
            self.due,
            self.by.words(),
            self.need,
            self.days,
            self.most,
            self.miss
        );
        if self.unknown > 0 {
            s += &match self.unknown {
                1 => ", and 1 thing of unknown size is due by then too".to_string(),
                n => format!(", and {n} things of unknown size are due by then too"),
            };
        }
        if let Some(by) = &self.needed_by {
            s += &format!(" (its date is brought forward: {by} needs it first)");
        }
        s
    }
}

impl Together {
    pub fn words(&self) -> String {
        match self {
            Together::Outside => "not checked with the others".to_string(),
            Together::Over(o) => o.words(),
            Together::Within(why) if why.is_empty() => {
                "no more reviews need you by then than you have done in as many days, which says nothing of what you will pick".to_string()
            }
            Together::Within(why) => format!(
                "no more reviews need you by then than you have done in as many days, but not counted: {}",
                why.join("; ")
            ),
        }
    }
}

/// The check over `jobs` (one per id, the promises' and what they need) at
/// `as_of`, and the needs set aside.
pub fn check(
    mut jobs: BTreeMap<String, Job>,
    needs: &[Need],
    cap: &Capacity,
    as_of: Ms,
    his: &Calendar,
) -> (BTreeMap<String, Together>, Vec<String>) {
    let mut set_aside = Vec::new();
    for n in needs {
        if !jobs.contains_key(&n.promise) {
            continue;
        }
        jobs.entry(n.on.clone()).or_insert_with(|| Job {
            id: n.on.clone(),
            due: None,
            start: as_of,
            review: false,
        });
    }
    // A need's date brought forward from its dependant's, until nothing
    // changes; still changing after a round per need is a cycle.
    let mut needed_by: BTreeMap<&str, &str> = BTreeMap::new();
    let mut unknown: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let applying: Vec<&Need> = needs
        .iter()
        .filter(|n| jobs.contains_key(&n.promise))
        .collect();
    let mut rounds = 0;
    loop {
        let mut changed = false;
        for n in &applying {
            let dependant = &jobs[&n.promise];
            let (review, due) = (dependant.review, dependant.due);
            let mut why = Vec::new();
            if !jobs[&n.on].review {
                why.push(format!(
                    "{}, which it needs first and whose size is not known",
                    n.on
                ));
            }
            let entry = unknown.entry(&n.promise).or_default();
            for w in why {
                if !entry.contains(&w) {
                    entry.push(w);
                    changed = true;
                }
            }
            let Some(d) = due else { continue };
            if !review
                || unknown
                    .get(n.promise.as_str())
                    .is_some_and(|w| !w.is_empty())
            {
                let w = format!(
                    "{}, which needs it first and whose own time is not known",
                    n.promise
                );
                let entry = unknown.entry(&n.on).or_default();
                if !entry.contains(&w) {
                    entry.push(w);
                    changed = true;
                }
                continue;
            }
            let before = his.sub(d, cap.one());
            let on = jobs.get_mut(&n.on).expect("each need's thing is a job");
            if on.due.is_none_or(|e| before < e) {
                on.due = Some(before);
                needed_by.insert(&n.on, &n.promise);
                changed = true;
            }
        }
        if !changed {
            break;
        }
        rounds += 1;
        if rounds > applying.len() {
            set_aside.push(format!(
                "needs: {} form a cycle, so none is brought forward further",
                applying
                    .iter()
                    .map(|n| format!("{} needs {}", n.promise, n.on))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
            break;
        }
    }

    let mut order: Vec<&Job> = jobs.values().filter(|j| j.due.is_some()).collect();
    order.sort_by_key(|j| (j.due, j.start, j.id.clone()));
    let ahead: Vec<&Job> = (order.iter().copied())
        .filter(|j| j.review && j.due.is_some_and(|e| e > as_of))
        .collect();
    let dues: Vec<Ms> = ahead.iter().filter_map(|j| j.due).collect();
    let over = overflow(&dues, cap, as_of, his);
    let mut verdicts = BTreeMap::new();
    for (i, j) in ahead.iter().enumerate() {
        let e = dues[i];
        let sizeless = (order.iter())
            .filter(|u| !u.review && u.due.is_some_and(|d| d <= e))
            .map(|u| u.id.as_str())
            .collect::<Vec<_>>();
        let between = days(as_of, e, his);
        let together = match over {
            Some((miss, last)) if last + 1 - miss <= i && i <= last => {
                let most = cap.most(days(as_of, dues[last], his)).unwrap_or(0);
                Together::Over(Overflow {
                    due: last + 1,
                    need: miss + most,
                    by: his.zone.day(dues[last] - 1),
                    days: days(as_of, dues[last], his),
                    most,
                    miss,
                    unknown: sizeless.len(),
                    needed_by: needed_by.get(j.id.as_str()).map(|s| s.to_string()),
                })
            }
            _ => {
                let mut why: Vec<String> = unknown.get(j.id.as_str()).cloned().unwrap_or_default();
                if !sizeless.is_empty() {
                    why.push(format!(
                        "{} of unknown size due by then ({})",
                        sizeless.len(),
                        sizeless.join(", ")
                    ));
                }
                if cap.most(between).is_none() {
                    why.push(format!(
                        "the {between} working days to then are more than your history's {}",
                        cap.days
                    ));
                }
                Together::Within(why)
            }
        };
        verdicts.insert(j.id.clone(), together);
    }
    (verdicts, set_aside)
}

/// What the history `asks` says he does, as of `as_of`.
pub fn capacity(asks: &[Ask], as_of: Ms, his: &Calendar) -> Result<Capacity, Short> {
    let today = his.zone.day(as_of);
    Days::new(asks, today, his).capacity(today)
}

/// Each weekday 09:00 since the history began, the check over the reviews
/// then open, against what happened by `now`.
pub fn replay(asks: &[Ask], now: Ms, his: &Calendar, business: &Calendar) -> Tally {
    let days = Days::new(asks, his.zone.day(now), his);
    let mut t_ = Tally::default();
    let mut flagged_all = BTreeSet::new();
    let mut decided = BTreeSet::new();
    for t in reviews::morning_times(asks, now, his) {
        let Ok(cap) = days.capacity(his.zone.day(t)) else {
            continue;
        };
        let at = At::new(asks, t, his);
        let Some(m) = at.enough().ok().and_then(|c| c.quantile(0, 0.5)) else {
            continue;
        };
        let mut open: Vec<(Ms, Ms, &Ask)> = (asks.iter())
            .filter(|a| {
                a.asked < t && a.answered.is_none_or(|x| x > t) && a.gone.is_none_or(|x| x > t)
            })
            .map(|a| (business.add(a.asked, m), a.asked, a))
            .filter(|&(e, _, _)| e > t)
            .collect();
        open.sort_by(|a, b| (a.0, a.1, &a.2.pr).cmp(&(b.0, b.1, &b.2.pr)));
        let dues: Vec<Ms> = open.iter().map(|o| o.0).collect();
        let Some((miss, last)) = overflow(&dues, &cap, t, his) else {
            continue;
        };
        let flagged = &open[last + 1 - miss..=last];
        let (mut late, mut unsettled) = (0, 0);
        for &(e, _, a) in &open[..=last] {
            match (a.answered, a.gone) {
                (Some(x), _) if x <= e => {}
                (_, Some(g)) if g <= e && a.answered.is_none_or(|x| x > g) => {}
                _ if e > now => unsettled += 1,
                _ => late += 1,
            }
        }
        flagged_all.extend(flagged.iter().map(|o| o.2.pr.as_str()));
        if late >= miss {
            t_.kept += 1;
        } else if unsettled == 0 {
            t_.missed += 1;
        } else {
            t_.not_yet_known += 1;
            continue;
        }
        decided.extend(flagged.iter().map(|o| o.2.pr.as_str()));
    }
    t_.asks = flagged_all.len();
    t_.decided_asks = decided.len();
    t_.passes = reviews::passes(t_.kept, t_.missed, t_.decided_asks);
    t_
}
