//! When Max answers a review asked of him, from his own history of
//! answering them, and how often that date has held.
//!
//! Kaplan–Meier over his working time: an ask still unanswered counts as a
//! wait at least as long as it has run, and an ask whose pull request
//! closed unanswered stops counting there, so slow asks are not dropped
//! from the history.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::clock::{Calendar, DAY, HOUR, Ms};

/// The share of like asks a date must cover: the 85% date.
pub const Q: f64 = 0.85;
/// Fewer answered asks than this before a moment, and no date is given from it (a guess).
pub const MIN_ANSWERED: usize = 10;
/// A replay whose dates were decided for fewer asks than this cannot pass (a guess).
pub const MIN_DECIDED_ASKS: usize = 10;

/// One review asked of Max by name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ask {
    /// The pull request, as its source names it.
    pub pr: String,
    pub asked: Ms,
    /// His first review at or after the ask.
    pub answered: Option<Ms>,
    /// The pull request merged or closed.
    pub gone: Option<Ms>,
}

/// The share of asks still unanswered after each length of wait, as the
/// record stood at a moment: `(working ms, share)`, in order.
pub struct Curve(Vec<(Ms, f64)>);

impl Curve {
    /// `asks` sorted by `(asked, pr)`.
    pub fn at(asks: &[Ask], t: Ms, cal: &Calendar) -> Curve {
        let mut obs: Vec<(Ms, bool)> = asks
            .iter()
            .filter(|a| a.asked < t)
            .map(|a| {
                let stop = [a.answered, a.gone, Some(t)]
                    .into_iter()
                    .flatten()
                    .min()
                    .unwrap_or(t);
                let answered = a.answered.is_some_and(|x| x <= stop);
                (cal.between(a.asked, stop), answered)
            })
            .collect();
        // At equal waits an answer counts before a censored wait (stable, as the prototype's).
        obs.sort_by_key(|&(d, answered)| (d, !answered));
        let n = obs.len();
        let mut share = 1.0;
        let mut curve = Vec::new();
        for (i, &(d, answered)) in obs.iter().enumerate() {
            if answered {
                share *= 1.0 - 1.0 / (n - i) as f64;
                curve.push((d, share));
            }
        }
        Curve(curve)
    }

    fn left_after(&self, waited: Ms) -> f64 {
        self.0
            .iter()
            .rev()
            .find(|&&(d, _)| d <= waited)
            .map_or(1.0, |&(_, s)| s)
    }

    /// The wait by which a share `q` of asks that have waited this long are answered; `None` past the history.
    pub fn quantile(&self, waited: Ms, q: f64) -> Option<Ms> {
        let target = self.left_after(waited) * (1.0 - q);
        self.0
            .iter()
            .find(|&&(d, s)| d > waited && s <= target)
            .map(|&(d, _)| d)
    }

    /// The chance an ask that has waited `waited` unanswered is answered
    /// within `total` of waiting: none if `total` is already behind it, as
    /// it was not answered by then; `None` when no ask in the history
    /// waited this long unanswered.
    pub fn chance_by(&self, waited: Ms, total: Ms) -> Option<f64> {
        let left = self.left_after(waited);
        (left > 0.0).then(|| {
            if total <= waited {
                0.0
            } else {
                1.0 - self.left_after(total) / left
            }
        })
    }
}

/// How long an ask has waited, in working days, which decides whose replay
/// speaks for it: a fresh ask and an old one are answered at different rates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wait {
    UnderADay,
    OneToThreeDays,
    ThreeDaysOrMore,
}

impl Wait {
    /// Rounded to hundredths of a day, half to even, as the prototype rounds.
    pub fn of(waited: Ms) -> Wait {
        let unit = DAY / 100;
        let (q, r) = (waited.div_euclid(unit), waited.rem_euclid(unit));
        let hundredths = if 2 * r > unit || (2 * r == unit && q % 2 == 1) {
            q + 1
        } else {
            q
        };
        match hundredths {
            ..100 => Wait::UnderADay,
            100..300 => Wait::OneToThreeDays,
            _ => Wait::ThreeDaysOrMore,
        }
    }

    pub fn words(self) -> &'static str {
        match self {
            Wait::UnderADay => "under a working day",
            Wait::OneToThreeDays => "1 to 3 working days",
            Wait::ThreeDaysOrMore => "3 working days or more",
        }
    }
}

/// Why an ask open at a moment gets no date from the history.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Short {
    /// Fewer than [`MIN_ANSWERED`] asks were answered by then.
    FewAnswered { answered: usize },
    /// It has waited longer than the history can date.
    BeyondHistory,
}

/// The history as it stood at one moment.
pub struct At<'a> {
    asks: &'a [Ask],
    t: Ms,
    curve: Curve,
    answered: usize,
}

impl<'a> At<'a> {
    pub fn new(asks: &'a [Ask], t: Ms, cal: &Calendar) -> At<'a> {
        let answered = asks
            .iter()
            .filter(|a| a.answered.is_some_and(|x| x <= t))
            .count();
        At {
            asks,
            t,
            curve: Curve::at(asks, t, cal),
            answered,
        }
    }

    /// Whether the history at this moment can speak at all.
    pub fn enough(&self) -> Result<&Curve, Short> {
        if self.answered < MIN_ANSWERED {
            return Err(Short::FewAnswered {
                answered: self.answered,
            });
        }
        Ok(&self.curve)
    }

    /// The date by which he answers an ask asked at `asked`, in a share `q` of like waits.
    pub fn date(&self, asked: Ms, q: f64, cal: &Calendar) -> Result<Ms, Short> {
        let curve = self.enough()?;
        let waited = cal.between(asked, self.t);
        let d = curve.quantile(waited, q).ok_or(Short::BeyondHistory)?;
        Ok(cal.add(asked, d))
    }

    pub fn asks(&self) -> &'a [Ask] {
        self.asks
    }
}

/// How the 85% dates given on past mornings fared.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Tally {
    pub kept: usize,
    pub missed: usize,
    /// The pull request went before the date, unanswered: nobody waits any more.
    pub gone: usize,
    pub no_date: usize,
    pub not_yet_known: usize,
    /// Distinct pull requests counted.
    pub asks: usize,
    /// Distinct pull requests with a date kept or missed: what the pass rule's minimum counts.
    pub decided_asks: usize,
    pub passes: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Replay {
    /// The first ask in the history: the replay runs from the next day.
    pub from: Option<Ms>,
    pub all: Tally,
    pub by_wait: BTreeMap<Wait, Tally>,
}

#[derive(Clone, Copy, PartialEq)]
enum Outcome {
    Kept,
    Missed,
    Gone,
    NoDate,
    NotYetKnown,
}

/// One morning's 85% date for one ask then open: its length of wait, the
/// ask, and the date (`None` where none could be given).
#[derive(Clone)]
struct Dated {
    wait: Wait,
    ask: usize,
    when: Option<Ms>,
}

/// The dates of every weekday 09:00 before `until`, over `asks`.
type Mornings = Arc<Vec<Dated>>;

/// The mornings' dates last computed, and what they were computed from:
/// every call between two mornings over the same history asks for the
/// same dates, and computing them is nearly all of a forecast's cost.
/// Remembering them changes no result.
static LAST: Mutex<Option<(blake3::Hash, Mornings)>> = Mutex::new(None);

/// Each weekday at 09:00 since the history began, the 85% date given for
/// every ask then open, against when it was answered by `now`.
pub fn replay(asks: &[Ask], now: Ms, cal: &Calendar) -> Replay {
    let mornings = mornings(asks, now, cal);
    let mut rows: Vec<(Wait, &str, Outcome)> = Vec::new();
    for d in mornings.iter() {
        let a = &asks[d.ask];
        let outcome = match d.when {
            None => Outcome::NoDate,
            Some(when) if a.answered.is_some_and(|x| x <= when) => Outcome::Kept,
            Some(when)
                if a.gone
                    .is_some_and(|g| g <= when && a.answered.is_none_or(|x| x > g)) =>
            {
                Outcome::Gone
            }
            Some(when) if when > now => Outcome::NotYetKnown,
            Some(_) => Outcome::Missed,
        };
        rows.push((d.wait, &a.pr, outcome));
    }
    let tally = |rows: &mut dyn Iterator<Item = &(Wait, &str, Outcome)>| {
        let mut t = Tally::default();
        let mut prs = BTreeSet::new();
        let mut decided = BTreeSet::new();
        for &(_, pr, outcome) in rows {
            prs.insert(pr);
            if matches!(outcome, Outcome::Kept | Outcome::Missed) {
                decided.insert(pr);
            }
            *match outcome {
                Outcome::Kept => &mut t.kept,
                Outcome::Missed => &mut t.missed,
                Outcome::Gone => &mut t.gone,
                Outcome::NoDate => &mut t.no_date,
                Outcome::NotYetKnown => &mut t.not_yet_known,
            } += 1;
        }
        t.asks = prs.len();
        t.decided_asks = decided.len();
        t.passes = passes(t.kept, t.missed, t.decided_asks);
        t
    };
    let waits: BTreeSet<Wait> = rows.iter().map(|r| r.0).collect();
    Replay {
        from: asks.first().map(|a| a.asked),
        all: tally(&mut rows.iter()),
        by_wait: waits
            .into_iter()
            .map(|w| (w, tally(&mut rows.iter().filter(|r| r.0 == w))))
            .collect(),
    }
}

/// The 85% dates of every weekday 09:00 before `now`, remembered while
/// the history, the calendar and the last morning are the same.
fn mornings(asks: &[Ask], now: Ms, cal: &Calendar) -> Mornings {
    let ts = morning_times(asks, now, cal);
    let mut key = blake3::Hasher::new();
    let put = |key: &mut blake3::Hasher, n: i64| {
        key.update(&n.to_le_bytes());
    };
    put(&mut key, ts.last().copied().unwrap_or(i64::MIN));
    for a in asks {
        put(&mut key, a.asked);
        put(&mut key, a.answered.unwrap_or(i64::MIN));
        put(&mut key, a.gone.unwrap_or(i64::MIN));
        key.update(a.pr.as_bytes());
        key.update(&[0]);
    }
    for d in cal.off {
        put(&mut key, d.0);
    }
    put(&mut key, i64::MIN);
    cal.zone.each(|start, offset| {
        put(&mut key, start);
        put(&mut key, offset);
    });
    let key = key.finalize();
    let mut last = LAST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((k, m)) = last.as_ref()
        && *k == key
    {
        return m.clone();
    }
    let mut dated = Vec::new();
    for t in ts {
        let at = At::new(asks, t, cal);
        for (i, a) in asks.iter().enumerate() {
            if a.asked >= t || a.answered.is_some_and(|x| x <= t) || a.gone.is_some_and(|x| x <= t)
            {
                continue;
            }
            dated.push(Dated {
                wait: Wait::of(cal.between(a.asked, t)),
                ask: i,
                when: at.date(a.asked, Q, cal).ok(),
            });
        }
    }
    let m = Arc::new(dated);
    *last = Some((key, m.clone()));
    m
}

/// Every weekday 09:00 from the day after the first ask to before `now`:
/// the mornings a replay asks what was known then.
pub fn morning_times(asks: &[Ask], now: Ms, cal: &Calendar) -> Vec<Ms> {
    let first = asks.first().map(|a| cal.zone.day(a.asked).next());
    let mut ts = Vec::new();
    if let Some(mut d) = first {
        while cal.zone.midnight(d) + 9 * HOUR < now {
            if d.weekday() < 5 {
                ts.push(cal.zone.midnight(d) + 9 * HOUR);
            }
            d = d.next();
        }
    }
    ts
}

/// A replay passes when 85 kept in 100 is still believable from what it
/// saw: dates decided for at least [`MIN_DECIDED_ASKS`] asks, and 85% at or
/// under the top of the one-sided 90% Wilson interval of the share of
/// mornings' dates kept. Dates kept more often than that are wider than
/// they need be, which is safe to tell a person, so only keeping too few
/// fails. The mornings of one ask are not independent, so the test is
/// lenient where few asks give many mornings; the minimum counts asks to
/// bound that.
pub fn passes(kept: usize, missed: usize, decided_asks: usize) -> bool {
    let n = kept + missed;
    if decided_asks < MIN_DECIDED_ASKS || n == 0 {
        return false;
    }
    let (z, n, p) = (1.645_f64, n as f64, kept as f64 / n as f64);
    let top = (p + z * z / (2.0 * n) + z * ((p * (1.0 - p) + z * z / (4.0 * n)) / n).sqrt())
        / (1.0 + z * z / n);
    top >= Q
}

#[cfg(test)]
mod tests {
    use super::{Curve, passes};

    /// Curves of every shape a history can give, from a fixed seed.
    fn curves() -> Vec<Curve> {
        let mut seed: u64 = 1;
        let mut next = move |n: u64| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) % n
        };
        (0..200)
            .map(|_| {
                let (mut d, mut share) = (0, 1.0);
                let steps = (0..next(12))
                    .map(|_| {
                        d += 1 + next(10) as i64;
                        share *= next(100) as f64 / 100.0;
                        (d, share)
                    })
                    .collect();
                Curve(steps)
            })
            .collect()
    }

    #[test]
    fn a_chance_is_within_0_and_1_and_waiting_longer_never_raises_it() {
        for curve in curves() {
            for total in 0..80 {
                let mut before = 1.0;
                for waited in 0..80 {
                    let Some(c) = curve.chance_by(waited, total) else {
                        continue;
                    };
                    assert!(
                        (0.0..=1.0).contains(&c),
                        "chance {c} by {total} after {waited}"
                    );
                    assert!(c <= before, "waiting {waited} raised the chance by {total}");
                    before = c;
                }
            }
        }
    }

    #[test]
    fn the_minimum_counts_asks_not_mornings() {
        assert!(!passes(30, 0, 1), "thirty mornings of one ask");
        assert!(!passes(30, 0, 9));
        assert!(passes(30, 0, 10));
    }

    #[test]
    fn the_floor_is_a_one_sided_90_percent_wilson_test() {
        assert!(passes(7, 3, 10));
        assert!(passes(23, 7, 10));
        assert!(!passes(22, 8, 10));
        assert!(!passes(151, 37, 10));
    }
}
