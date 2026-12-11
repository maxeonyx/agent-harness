//! Local days and working time, from a zone given as data.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A moment: milliseconds since the Unix epoch, as the harness's `Timestamp`.
pub type Ms = i64;

pub const HOUR: Ms = 3_600_000;
pub const DAY: Ms = 24 * HOUR;

const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// A calendar day where Max lives: days since 1970-01-01, written `YYYY-MM-DD`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day(pub i64);

impl Day {
    pub fn weekday(self) -> usize {
        // 1970-01-01 was a Thursday; Monday is 0.
        (self.0 + 3).rem_euclid(7) as usize
    }

    pub fn next(self) -> Day {
        Day(self.0 + 1)
    }

    /// "Thu 24 Dec".
    pub fn words(self) -> String {
        let (_, m, d) = civil(self.0);
        format!("{} {d} {}", WEEKDAYS[self.weekday()], MONTHS[m - 1])
    }

    fn parse(s: &str) -> Option<Day> {
        let mut parts = s.splitn(3, '-');
        let y: i64 = parts.next()?.parse().ok()?;
        let m: i64 = parts.next()?.parse().ok()?;
        let d: i64 = parts.next()?.parse().ok()?;
        let day = Day(days_from_civil(y, m, d));
        (s.len() == 10 && day.to_string() == s).then_some(day)
    }
}

impl fmt::Display for Day {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (y, m, d) = civil(self.0);
        write!(f, "{y:04}-{m:02}-{d:02}")
    }
}

impl Serialize for Day {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Day {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Day, D::Error> {
        let s = String::deserialize(d)?;
        Day::parse(&s)
            .ok_or_else(|| serde::de::Error::custom(format!("not a date YYYY-MM-DD: {s:?}")))
    }
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// (year, month 1–12, day 1–31).
fn civil(z: i64) -> (i64, usize, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m as usize, d)
}

/// Where Max lives, as UTC offsets from each transition on: the offset of
/// the last transition before a moment holds at that moment.
#[derive(Clone, Debug)]
pub struct Zone {
    starts: Vec<Ms>,
    offsets: Vec<Ms>,
}

impl Zone {
    /// From `(transition, offset)` pairs in order; `None` if empty or out of order.
    pub fn new(transitions: &[(Ms, Ms)]) -> Option<Zone> {
        let ordered = transitions.windows(2).all(|w| w[0].0 < w[1].0);
        (!transitions.is_empty() && ordered).then(|| Zone {
            starts: transitions.iter().map(|t| t.0).collect(),
            offsets: transitions.iter().map(|t| t.1).collect(),
        })
    }

    /// The earliest moment this zone can place on a day. Inputs are
    /// checked to be at least a day after it, so every lookup the
    /// computation makes falls inside the zone.
    pub fn first(&self) -> Ms {
        self.starts[0]
    }

    fn offset(&self, t: Ms) -> Ms {
        let i = self.starts.partition_point(|&s| s <= t).saturating_sub(1);
        self.offsets[i]
    }

    /// Each `(transition, offset)`, in order.
    pub fn each(&self, mut f: impl FnMut(Ms, Ms)) {
        for (&s, &o) in self.starts.iter().zip(&self.offsets) {
            f(s, o);
        }
    }

    pub fn day(&self, t: Ms) -> Day {
        Day((t + self.offset(t)).div_euclid(DAY))
    }

    pub fn midnight(&self, d: Day) -> Ms {
        let guess = d.0 * DAY;
        guess - self.offset(guess - self.offset(guess))
    }

    /// The moment rounded to what a forecast can honestly say: a half-day
    /// under 3 days out, a day up to 2 weeks, a week beyond.
    pub fn rounded(&self, t: Ms, as_of: Ms) -> (Rounded, String) {
        let d = self.day(t);
        if t - as_of < 3 * DAY {
            let pm = t - self.midnight(d) >= 12 * HOUR;
            let part = if pm { "afternoon" } else { "morning" };
            return (Rounded::HalfDay(d, pm), format!("{} {part}", d.words()));
        }
        if t - as_of <= 14 * DAY {
            return (Rounded::Day(d), d.words());
        }
        let monday = Day(d.0 - d.weekday() as i64);
        let (_, m, dd) = civil(monday.0);
        (
            Rounded::Week(monday),
            format!("week of {dd} {}", MONTHS[m - 1]),
        )
    }

    /// "Mon 11 Jan" or "Fri 18 – Tue 22 Dec": p50 to p85, rounded.
    pub fn range_words(&self, p50: Ms, p85: Ms, as_of: Ms) -> String {
        let (a, aw) = self.rounded(p50, as_of);
        let (b, bw) = self.rounded(p85, as_of);
        if a == b { aw } else { format!("{aw} – {bw}") }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rounded {
    HalfDay(Day, bool),
    Day(Day),
    /// The week starting that Monday.
    Week(Day),
}

impl Rounded {
    /// The last day it covers: "week of 11 Jan" runs to Sun 17 Jan.
    pub fn last(self) -> Day {
        match self {
            Rounded::HalfDay(d, _) | Rounded::Day(d) => d,
            Rounded::Week(monday) => Day(monday.0 + 6),
        }
    }
}

/// Time counted on working days only: weekdays, less the days in `off`.
/// Whole days count, midnight to midnight.
pub struct Calendar<'a> {
    pub zone: &'a Zone,
    pub off: &'a BTreeSet<Day>,
}

impl Calendar<'_> {
    pub fn working(&self, d: Day) -> bool {
        d.weekday() < 5 && !self.off.contains(&d)
    }

    /// The last working day at or before `d`: the last day he can act on
    /// something due `d`. Ends because `off` is finite.
    pub fn last_working(&self, mut d: Day) -> Day {
        while !self.working(d) {
            d = Day(d.0 - 1);
        }
        d
    }

    /// The working time from `a` to `b`.
    pub fn between(&self, a: Ms, b: Ms) -> Ms {
        let mut total = 0;
        let mut d = self.zone.day(a);
        while self.zone.midnight(d) < b {
            if self.working(d) {
                let end = b.min(self.zone.midnight(d.next()));
                total += (end - a.max(self.zone.midnight(d))).max(0);
            }
            d = d.next();
        }
        total
    }

    /// The moment `s` of working time before `t`. Ends because `off` is finite.
    pub fn sub(&self, t: Ms, mut s: Ms) -> Ms {
        let mut d = self.zone.day(t);
        while s > 0 {
            if self.working(d) {
                let end = t.min(self.zone.midnight(d.next()));
                let had = end - self.zone.midnight(d);
                if s <= had {
                    return end - s;
                }
                s -= had.max(0);
            }
            d = Day(d.0 - 1);
        }
        t
    }

    /// The moment `s` of working time after `t`. Ends because `off` is finite.
    pub fn add(&self, t: Ms, mut s: Ms) -> Ms {
        let mut d = self.zone.day(t);
        loop {
            if self.working(d) {
                let start = t.max(self.zone.midnight(d));
                let left = self.zone.midnight(d.next()) - start;
                if s <= left {
                    return start + s;
                }
                s -= left;
            }
            d = d.next();
        }
    }
}
