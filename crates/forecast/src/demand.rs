//! What won't fit together, whichever he picks: the reviews expected by
//! each date against how many he does by then at his measured rate.
//!
//! **His rate.** Reviews he answered, per working day of his on which at
//! least one review of his was waiting, over his history. Only what he
//! does is measured, not which ones he picks: his record shows the first
//! is steady and the second is not, so the check holds whichever he picks.
//! Reviews are counted as equal units, a guess the replay tests.
//!
//! **The check.** In row 1's order (soonest expected first, then the
//! longest waiting), each review is kept while the reviews kept so far and
//! it fit in his rate times his working days from now to its date; one
//! that does not is one too many, whichever he picks: for unit jobs this
//! counts the fewest that must miss their dates (Moore–Hodgson), and the
//! overflow falls on the last in the order. Promises of no measured size
//! are counted and listed, never as costing nothing: they can only add to
//! an overflow, so none is claimed with them and none ahead of them is
//! said to fit.
//!
//! **Needs.** A promise needed by another must be done one review's share
//! of his rate before the other's date; where the other's size is not
//! known, how early is not known, and is said so.
//!
//! **Replay.** At each past weekday 09:00, the check over the reviews then
//! open, with dates expected as they were implied then, against what
//! happened: each morning's claim "at least this many of the reviews
//! expected by then miss their dates" is kept once that many did, missed
//! once all were settled with fewer. A won't-fit is shown only while that
//! replay passes (I13).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::clock::{Calendar, DAY, Day, Ms};
use crate::reviews::{self, Ask, At, MIN_ANSWERED, Short, Tally};

/// One promise that cannot be begun before another thing is done.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Need {
    /// The promise's id.
    pub promise: String,
    /// What it needs done first: a promise's id, or any other thing open.
    pub on: String,
}

/// His review rate: `done` reviews over `days` working days of his with a
/// review waiting, from `from` to `to`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Rate {
    pub done: usize,
    pub days: usize,
    pub from: Day,
    pub to: Day,
}

impl Rate {
    pub fn per_day(&self) -> f64 {
        self.done as f64 / self.days as f64
    }

    /// The working time one review takes at this rate.
    fn one(&self) -> Ms {
        (DAY as i128 * self.days as i128 / self.done as i128) as Ms
    }

    /// Whether `n` reviews fit in `days` working days.
    fn fits(&self, n: usize, days: usize) -> bool {
        n * self.days <= self.done * days
    }

    pub fn words(&self) -> String {
        format!(
            "about {:.1} reviews a working day ({} reviews over the {} working days from {} to {} with a review waiting)",
            self.per_day(),
            self.done,
            self.days,
            self.from.words(),
            self.to.words()
        )
    }
}

/// Each day of the history from its first ask: whether it was his working
/// day with a review waiting, and how many reviews he answered on it. A
/// day before a moment's day reads the same from the history as it stood
/// then, so one record serves every morning of the replay.
struct Days {
    first: Day,
    each: Vec<(bool, usize)>,
}

impl Days {
    fn new(asks: &[Ask], until: Day, his: &Calendar) -> Days {
        let first = asks.first().map_or(until, |a| his.zone.day(a.asked));
        let each = (first.0..until.0)
            .map(|d| {
                let (start, end) = (his.zone.midnight(Day(d)), his.zone.midnight(Day(d + 1)));
                let waiting = his.working(Day(d))
                    && asks.iter().any(|a| {
                        a.asked < end
                            && a.answered.is_none_or(|x| x >= start)
                            && a.gone.is_none_or(|x| x >= start)
                    });
                let done = (asks.iter())
                    .filter(|a| a.answered.is_some_and(|x| start <= x && x < end))
                    .count();
                (waiting, done)
            })
            .collect();
        Days { first, each }
    }

    /// The rate over the whole days before `today`.
    fn rate(&self, today: Day) -> Result<Rate, Short> {
        let n = ((today.0 - self.first.0).max(0) as usize).min(self.each.len());
        let done: usize = self.each[..n].iter().map(|d| d.1).sum();
        let days = self.each[..n].iter().filter(|d| d.0).count();
        if done < MIN_ANSWERED || days == 0 {
            return Err(Short::FewAnswered { answered: done });
        }
        Ok(Rate {
            done,
            days,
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

/// Which jobs, in row 1's order (`dues` sorted), are one too many by
/// their date at `rate` from `t`.
fn overflow(dues: &[Ms], rate: &Rate, t: Ms, his: &Calendar) -> Vec<bool> {
    let mut kept = 0;
    (dues.iter())
        .map(|&e| {
            let over = !rate.fits(kept + 1, days(t, e, his));
            if !over {
                kept += 1;
            }
            over
        })
        .collect()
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
    /// Not checked: no rate, no date expected, or not a review.
    Outside,
    /// It and every review before it in row 1's order fit by their dates
    /// at his rate, and nothing of unknown size is due by its date.
    Fits,
    /// One too many reviews are expected by its date, whichever he picks.
    Over(Overflow),
    /// It fits with the other reviews, but this is not known: what follows.
    NotKnown(Vec<String>),
}

/// Too many reviews by one date.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Overflow {
    /// Reviews expected by `by`, this one among them.
    pub due: usize,
    pub by: Day,
    /// His working days from today to `by`, both whole.
    pub days: usize,
    /// How many he does in them at his rate.
    pub can: f64,
    /// Things of unknown size due by then: they only add to it.
    pub unknown: usize,
    /// The promise needing this one first, whose date brought its own forward.
    pub needed_by: Option<String>,
}

impl Overflow {
    pub fn words(&self) -> String {
        let mut s = format!(
            "{} reviews are expected by {}; at your rate you do about {:.1} in the {} working days from today to then",
            self.due,
            self.by.words(),
            self.can,
            self.days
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
            Together::Fits => "fits with every review due by then".to_string(),
            Together::Over(o) => o.words(),
            Together::NotKnown(why) => format!(
                "fits with the other reviews, but not known to fit with {}",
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
    rate: &Rate,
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
            let before = his.sub(d, rate.one());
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
    let over = overflow(&dues, rate, as_of, his);
    let passed = (order.iter())
        .filter(|j| j.review && j.due.is_some_and(|e| e <= as_of))
        .count();
    let mut verdicts = BTreeMap::new();
    let mut in_order = passed;
    let mut all_fit = true;
    for (i, j) in ahead.iter().enumerate() {
        let e = dues[i];
        in_order += 1;
        let between = days(as_of, e, his);
        all_fit &= rate.fits(in_order, between);
        let sizeless: Vec<&Job> = (order.iter().copied())
            .filter(|u| !u.review && u.due.is_some_and(|d| d <= e))
            .collect();
        let together = if over[i] {
            Together::Over(Overflow {
                due: dues.iter().filter(|&&d| d <= e).count(),
                by: his.zone.day(e - 1),
                days: between,
                can: rate.per_day() * between as f64,
                unknown: sizeless.len(),
                needed_by: needed_by.get(j.id.as_str()).map(|s| s.to_string()),
            })
        } else {
            let mut why: Vec<String> = unknown.get(j.id.as_str()).cloned().unwrap_or_default();
            if !sizeless.is_empty() {
                why.push(format!(
                    "{} of unknown size due by then ({})",
                    sizeless.len(),
                    sizeless
                        .iter()
                        .map(|u| u.id.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            if !all_fit {
                why.push(format!(
                    "the {passed} reviews already past their dates, if they are done first"
                ));
            }
            if why.is_empty() {
                Together::Fits
            } else {
                Together::NotKnown(why)
            }
        };
        verdicts.insert(j.id.clone(), together);
    }
    (verdicts, set_aside)
}

/// The rate at `as_of` over `asks`, the history.
pub fn rate(asks: &[Ask], as_of: Ms, his: &Calendar) -> Result<Rate, Short> {
    let today = his.zone.day(as_of);
    Days::new(asks, today, his).rate(today)
}

/// Each weekday 09:00 since the history began, the check over the reviews
/// then open, against what happened by `now`.
pub fn replay(asks: &[Ask], now: Ms, his: &Calendar, business: &Calendar) -> Tally {
    let days = Days::new(asks, his.zone.day(now), his);
    let mut t_ = Tally::default();
    let mut flagged_all = BTreeSet::new();
    let mut decided = BTreeSet::new();
    for t in reviews::morning_times(asks, now, his) {
        let Ok(rate) = days.rate(his.zone.day(t)) else {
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
        let over = overflow(&dues, &rate, t, his);
        let flagged: Vec<&Ask> = (open.iter().zip(&over))
            .filter(|(_, o)| **o)
            .map(|(o, _)| o.2)
            .collect();
        let Some(last) = (open.iter().zip(&over))
            .filter(|(_, o)| **o)
            .map(|(o, _)| o.0)
            .max()
        else {
            continue;
        };
        let (mut late, mut unsettled) = (0, 0);
        for &(e, _, a) in open.iter().filter(|o| o.0 <= last) {
            match (a.answered, a.gone) {
                (Some(x), _) if x <= e => {}
                (_, Some(g)) if g <= e && a.answered.is_none_or(|x| x > g) => {}
                _ if e > now => unsettled += 1,
                _ => late += 1,
            }
        }
        flagged_all.extend(flagged.iter().map(|a| a.pr.as_str()));
        if late >= flagged.len() {
            t_.kept += 1;
        } else if unsettled == 0 {
            t_.missed += 1;
        } else {
            t_.not_yet_known += 1;
            continue;
        }
        decided.extend(flagged.iter().map(|a| a.pr.as_str()));
    }
    t_.asks = flagged_all.len();
    t_.decided_asks = decided.len();
    t_.passes = reviews::passes(t_.kept, t_.missed, t_.decided_asks);
    t_
}
