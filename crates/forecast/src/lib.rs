//! What will not fit: every promise someone waits on Max for, dated where
//! a replay of his own history says the date holds, tested against the date
//! they expect, and the one action that tells each of them, grouped by
//! person, with the sentence ready.
//!
//! **Pure.** [`forecast`] is a function of its [`Inputs`] alone: no clock,
//! network, file or randomness inside it, maps iterated in order, so the
//! same inputs give the same bytes. "Now" is `Inputs::as_of`; Max's zone is
//! data (`Inputs::zone`). A worker runs it, keyed by [`digest`], and shows
//! its age as the time since `as_of`.
//!
//! **Dating.** A review asked of him by name is dated by Kaplan–Meier over
//! his working time from every review asked of him ([`reviews`]). A date is
//! given only while the replay of like asks (those that had waited as long)
//! passes, and that replay runs inside the same call, so it is never older
//! than the date it gates. Every other promise has no date yet, only the
//! date its holder expects.
//!
//! **Expected.** The date last told to the holder; else the day they began
//! waiting plus his usual turnaround for that kind of ask
//! ([`Turnaround`]), in business days: weekdays less public holidays. It is
//! the holder's wait, so his leave does not stop it.
//!
//! **At risk.** Where a chance can be computed (a review whose date its
//! replay allows): its chance of being answered by the expected date is
//! below 70%, or below 85% having been at risk in the forecast before
//! (`Inputs::at_risk`), so it does not flicker. Where it cannot: the
//! expected date has passed or falls in his leave, or nobody knows when
//! they began waiting. Each promise at risk is a line of the action.
//!
//! Serves the plan's I13 (no date without a passing replay), I14 (every
//! promise at risk has a line, or a date told) and I15 (a function of its
//! inputs alone); Seamline's SCH-3.

pub mod clock;
pub mod reviews;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use clock::{Calendar, DAY, Day, Ms, Zone};
use reviews::{Ask, At, Q, Replay, Short, Tally, Wait};

/// Below this chance a promise is at risk (a guess).
pub const AT_RISK: f64 = 0.70;
/// Above this chance a promise at risk is fine again (a guess).
pub const FINE: f64 = 0.85;

/// Everything the forecast reads.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inputs {
    pub as_of: Ms,
    /// Max's zone: `(transition, UTC offset)` in milliseconds, in order.
    pub zone: Vec<(Ms, Ms)>,
    /// Public holidays: not business days, and not his working days.
    pub holidays: BTreeSet<Day>,
    /// When he is away, from his words: not his working days.
    pub away: Vec<Away>,
    pub turnaround: Turnaround,
    /// Every review asked of him by name, answered or not.
    pub reviews: Vec<Ask>,
    /// What people wait on him for, now.
    pub promises: Vec<Promise>,
    /// Dates he told, from his words.
    pub told: Vec<Told>,
    /// The promises at risk in the forecast before this one.
    pub at_risk: BTreeSet<String>,
}

/// Max is away from `from` until `back`, the day he is back. Serves: leave.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Away {
    pub from: Day,
    pub back: Day,
}

/// His usual turnaround per kind of ask, in business days at 85%: measured
/// once and then fixed, so an overloaded month does not quietly move every
/// expected date later.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Turnaround {
    pub review: f64,
    pub answer: f64,
}

/// A date someone holds on Max: what they wait for, and since when.
/// Serves: "do we have to set expectations".
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Promise {
    /// The outside thing it is keyed by, so a thing is one promise however many lists name it.
    pub id: String,
    pub person: String,
    /// What they wait for, as a phrase: "the review of tools#41".
    pub what: String,
    pub kind: Kind,
    pub since: Since,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A review asked of him by name: dated from his review history.
    Review,
    /// Anything else someone asked of him: not dated yet.
    Answer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Since {
    /// They began waiting then.
    At(Ms),
    /// They were waiting by then; when they began is not known.
    Before(Ms),
}

/// Max told the holder of `promise` it would be done by `date`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Told {
    pub promise: String,
    pub date: Day,
    pub at: Ms,
}

/// The forecast: kept, so every date can be checked later.
#[derive(Clone, Debug, Serialize)]
pub struct Forecast {
    /// [`digest`] of the inputs it was computed from.
    pub inputs: String,
    pub as_of: Ms,
    pub replay: Replay,
    /// Every promise, by id.
    pub promises: Vec<Dated>,
    /// The lines of the one action "These won't be done when people expect", soonest first; empty, no action.
    pub action: Vec<Line>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Dated {
    pub id: String,
    pub person: String,
    pub what: String,
    /// The date tested: the end of the told day, else the implied date; `None` when nobody knows when they began waiting.
    pub expected: Option<Moment>,
    pub told: Option<Day>,
    pub date: Dating,
    /// The chance it is done by `expected`, where the model can say.
    pub chance: Option<f64>,
    pub risk: Option<Risk>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Moment {
    pub at: Ms,
    pub words: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Dating {
    /// Done by `p50` in half of like waits, by `p85` in 85 of 100.
    Range {
        p50: Ms,
        p85: Ms,
        words: String,
        p85_words: String,
    },
    NoDate(NoDate),
}

/// Why a promise has no date.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NoDate {
    /// Only reviews are dated yet.
    Kind,
    /// When they began waiting is not known.
    WhenNotKnown,
    /// Like asks' dates did not hold often enough in the replay.
    Replay {
        wait: Wait,
        kept: usize,
        missed: usize,
    },
    History(Short),
}

/// Why a promise is at risk.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    /// Its chance of being done by the date expected is too low.
    Unlikely,
    /// The date expected has passed.
    Passed,
    /// The date expected falls in his time away.
    InLeave { from: Day, back: Day },
    /// Nobody knows when they began waiting, so the wait may already be long.
    WhenNotKnown,
}

/// One person's line in the action: everything of theirs at risk, and one sentence covering it all.
#[derive(Clone, Debug, Serialize)]
pub struct Line {
    pub person: String,
    pub promises: Vec<String>,
    pub sentence: String,
}

/// The inputs' digest, which keys a stored forecast.
pub fn digest(inputs: &Inputs) -> String {
    let bytes = serde_json::to_vec(inputs).expect("the inputs are plain data");
    blake3::hash(&bytes).to_hex().to_string()
}

/// The forecast of `inputs`, or every way they are malformed.
pub fn forecast(inputs: &Inputs) -> Result<Forecast, Vec<String>> {
    let zone = check(inputs)?;
    let holidays = &inputs.holidays;
    let mut off = holidays.clone();
    for a in &inputs.away {
        off.extend((a.from.0..a.back.0).map(Day));
    }
    let business = Calendar {
        zone: &zone,
        off: holidays,
    };
    let his = Calendar {
        zone: &zone,
        off: &off,
    };

    let mut history = inputs.reviews.clone();
    history.sort_by(|a, b| (a.asked, &a.pr).cmp(&(b.asked, &b.pr)));
    let replay = reviews::replay(&history, inputs.as_of, &his);
    let now = At::new(&history, inputs.as_of, &his);

    let mut told: BTreeMap<&str, &Told> = BTreeMap::new();
    for t in &inputs.told {
        let latest = told.entry(&t.promise).or_insert(t);
        if (t.at, t.date) > (latest.at, latest.date) {
            *latest = t;
        }
    }

    let as_of = inputs.as_of;
    let mut promises: Vec<Dated> = inputs
        .promises
        .iter()
        .map(|p| {
            let told = told.get(p.id.as_str()).map(|t| t.date);
            let turnaround = match p.kind {
                Kind::Review => inputs.turnaround.review,
                Kind::Answer => inputs.turnaround.answer,
            };
            let expected = match (told, p.since) {
                (Some(d), _) => Some(zone.midnight(d.next())),
                (None, Since::At(t)) => Some(business.add(t, business_days(turnaround))),
                (None, Since::Before(_)) => None,
            };
            let (date, chance) = match (p.kind, p.since) {
                (Kind::Answer, _) => (Dating::NoDate(NoDate::Kind), None),
                (Kind::Review, Since::Before(_)) => (Dating::NoDate(NoDate::WhenNotKnown), None),
                (Kind::Review, Since::At(asked)) => {
                    review(&now, &replay, asked, expected, as_of, &his)
                }
            };
            let was = inputs.at_risk.contains(&p.id);
            let risk = match (expected, chance) {
                (None, _) => Some(Risk::WhenNotKnown),
                (Some(e), _) if e <= as_of => Some(Risk::Passed),
                (Some(_), Some(c)) => (c < AT_RISK || (was && c <= FINE)).then_some(Risk::Unlikely),
                (Some(e), None) => (inputs.away.iter())
                    .find(|a| zone.midnight(a.from) <= e && e < zone.midnight(a.back))
                    .map(|a| Risk::InLeave {
                        from: a.from,
                        back: a.back,
                    }),
            };
            Dated {
                id: p.id.clone(),
                person: p.person.clone(),
                what: p.what.clone(),
                expected: expected.map(|at| Moment {
                    at,
                    words: zone.day(at - 1).words(),
                }),
                told,
                date,
                chance,
                risk,
            }
        })
        .collect();
    promises.sort_by(|a, b| a.id.cmp(&b.id));

    let action = lines(&promises, &inputs.away, as_of, &zone);
    Ok(Forecast {
        inputs: digest(inputs),
        as_of,
        replay,
        promises,
        action,
    })
}

/// A review's date, where its replay allows one, and its chance of being done by `expected`.
fn review(
    now: &At,
    replay: &Replay,
    asked: Ms,
    expected: Option<Ms>,
    as_of: Ms,
    his: &Calendar,
) -> (Dating, Option<f64>) {
    // Too short a history is the first cause: the replay it also fails is its consequence.
    let curve = match now.enough() {
        Ok(curve) => curve,
        Err(short) => return (Dating::NoDate(NoDate::History(short)), None),
    };
    let waited = his.between(asked, as_of);
    let wait = Wait::of(waited);
    let tally = replay
        .by_wait
        .get(&wait)
        .cloned()
        .unwrap_or_else(Tally::default);
    if !tally.passes {
        let why = NoDate::Replay {
            wait,
            kept: tally.kept,
            missed: tally.missed,
        };
        return (Dating::NoDate(why), None);
    }
    let chance = expected.and_then(|e| curve.chance_by(waited, his.between(asked, e)));
    let date = match (now.date(asked, 0.5, his), now.date(asked, Q, his)) {
        (Ok(p50), Ok(p85)) => Dating::Range {
            p50,
            p85,
            words: his.zone.range_words(p50, p85, as_of),
            p85_words: his.zone.rounded(p85, as_of).1,
        },
        (_, Err(short)) | (Err(short), _) => Dating::NoDate(NoDate::History(short)),
    };
    (date, chance)
}

/// Business days as working time. Checked finite and in range by [`check`].
fn business_days(days: f64) -> Ms {
    (days * DAY as f64).round() as Ms
}

/// The lines of the one action: each person with anything at risk, soonest expected first.
fn lines(promises: &[Dated], away: &[Away], as_of: Ms, zone: &Zone) -> Vec<Line> {
    let mut by_person: BTreeMap<&str, Vec<&Dated>> = BTreeMap::new();
    for p in promises.iter().filter(|p| p.risk.is_some()) {
        by_person.entry(&p.person).or_default().push(p);
    }
    let soonest = |p: &Dated| p.expected.as_ref().map_or(Ms::MIN, |e| e.at);
    let mut lines: Vec<(Ms, Line)> = by_person
        .into_iter()
        .map(|(person, mut items)| {
            items.sort_by_key(|p| (soonest(p), p.id.clone()));
            let first = soonest(items[0]);
            let line = Line {
                person: person.to_string(),
                promises: items.iter().map(|p| p.id.clone()).collect(),
                sentence: sentence(person, &items, away, as_of, zone),
            };
            (first, line)
        })
        .collect();
    lines.sort_by(|a, b| (a.0, &a.1.person).cmp(&(b.0, &b.1.person)));
    lines.into_iter().map(|(_, line)| line).collect()
}

/// What he could send the person: each thing with the date he can give at
/// 85%, or that he cannot give one yet, and his next time away if it bears.
fn sentence(person: &str, items: &[&Dated], away: &[Away], as_of: Ms, zone: &Zone) -> String {
    let mut s = format!("Hi {person}, a heads-up on what you're waiting on from me.");
    let mut latest = Ms::MIN;
    let mut undated = false;
    for p in items {
        let when = match &p.date {
            Dating::Range { p85, p85_words, .. } => {
                latest = latest.max(*p85);
                format!("likely by {p85_words}")
            }
            Dating::NoDate(_) => {
                undated = true;
                "I can't give you a date yet".to_string()
            }
        };
        s += &format!(" {}: {when}.", capitalised(&p.what));
    }
    let next = away
        .iter()
        .filter(|a| zone.midnight(a.back) > as_of)
        .min_by_key(|a| a.from);
    if let Some(a) = next
        && (undated || latest >= zone.midnight(a.from))
    {
        s += &format!(
            " I'm away from {} and back {}.",
            a.from.words(),
            a.back.words()
        );
    }
    s
}

fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// The zone, or every way the inputs are malformed.
fn check(inputs: &Inputs) -> Result<Zone, Vec<String>> {
    let mut errors = Vec::new();
    let zone = Zone::new(&inputs.zone);
    if zone.is_none() {
        errors.push("zone: needs at least one transition, in order".to_string());
    }
    let earliest = zone.as_ref().map_or(Ms::MIN, |z| z.first() + DAY);
    let mut too_early = |what: String, t: Ms| {
        if t < earliest {
            errors.push(format!(
                "{what}: {t} is within a day of the zone's first transition or before it"
            ));
        }
    };
    too_early("as_of".into(), inputs.as_of);
    for a in &inputs.reviews {
        too_early(format!("review {} asked", a.pr), a.asked);
    }
    for p in &inputs.promises {
        let (Since::At(t) | Since::Before(t)) = p.since;
        too_early(format!("promise {} since", p.id), t);
    }
    for a in &inputs.reviews {
        if a.answered.is_some_and(|x| x < a.asked) {
            errors.push(format!("review {}: answered before it was asked", a.pr));
        }
    }
    for (name, days) in [
        ("review", inputs.turnaround.review),
        ("answer", inputs.turnaround.answer),
    ] {
        if !(days.is_finite() && days > 0.0 && days <= 260.0) {
            errors.push(format!(
                "turnaround {name}: {days} is not between 0 and 260 business days"
            ));
        }
    }
    for a in &inputs.away {
        if a.back <= a.from || a.back.0 - a.from.0 > 730 {
            errors.push(format!(
                "away from {} back {}: not a span of up to two years",
                a.from, a.back
            ));
        }
    }
    let mut ids = BTreeSet::new();
    for p in &inputs.promises {
        if !ids.insert(p.id.as_str()) {
            errors.push(format!("promise {}: listed twice", p.id));
        }
    }
    for t in &inputs.told {
        if !ids.contains(t.promise.as_str()) {
            errors.push(format!("told {} {}: no such promise", t.promise, t.date));
        }
    }
    match zone {
        Some(zone) if errors.is_empty() => Ok(zone),
        _ => Err(errors),
    }
}

impl Forecast {
    /// The forecast in words, as he would read it.
    pub fn words(&self) -> String {
        let mut s = String::new();
        if self.action.is_empty() {
            s += "Nothing to tell: every promise fits.\n";
        } else {
            s += "These won't be done when people expect:\n";
            for line in &self.action {
                s += &format!(
                    "  {}: {}\n    \"{}\"\n",
                    line.person,
                    line.promises.join(", "),
                    line.sentence
                );
            }
        }
        s += "\nEvery promise:\n";
        for p in &self.promises {
            let expected = p
                .expected
                .as_ref()
                .map_or("not known".to_string(), |e| e.words.clone());
            let told = p
                .told
                .map_or(String::new(), |d| format!(" (told {})", d.words()));
            let date = match &p.date {
                Dating::Range { words, .. } => words.clone(),
                Dating::NoDate(why) => format!("No date: {}", why.words()),
            };
            let chance = p
                .chance
                .map_or(String::new(), |c| format!(", {:.0}% by then", c * 100.0));
            let risk = p
                .risk
                .as_ref()
                .map_or("fits".to_string(), |r| format!("AT RISK: {}", r.words()));
            s += &format!(
                "  {} ({}): {}. Expected {expected}{told}{chance}. {date}. {risk}\n",
                p.id, p.person, p.what
            );
        }
        s += "\nReplay of review dates, every weekday 09:00:\n";
        let rows = self.replay.by_wait.iter().map(|(w, t)| (w.words(), t));
        for (name, t) in std::iter::once(("all", &self.replay.all)).chain(rows) {
            s += &format!(
                "  {name}: kept {} of {}, {}\n",
                t.kept,
                t.kept + t.missed,
                if t.passes { "passes" } else { "fails" }
            );
        }
        s
    }
}

impl NoDate {
    pub fn words(&self) -> String {
        match self {
            NoDate::Kind => "only reviews are dated yet".to_string(),
            NoDate::WhenNotKnown => "when they began waiting is not known".to_string(),
            NoDate::Replay { wait, kept, missed } => format!(
                "reviews waiting {} kept their dates {kept} of {} in the replay, too few to tell anyone",
                wait.words(),
                kept + missed
            ),
            NoDate::History(Short::FewAnswered { answered }) => format!(
                "only {answered} reviews answered in the history, fewer than {}",
                reviews::MIN_ANSWERED
            ),
            NoDate::History(Short::BeyondHistory) => {
                "it has waited longer than the history can date".to_string()
            }
        }
    }
}

impl Risk {
    pub fn words(&self) -> String {
        match self {
            Risk::Unlikely => "unlikely by then".to_string(),
            Risk::Passed => "the date expected has passed".to_string(),
            Risk::InLeave { from, back } => {
                format!(
                    "expected while you're away ({} to {})",
                    from.words(),
                    back.words()
                )
            }
            Risk::WhenNotKnown => "when they began waiting is not known".to_string(),
        }
    }
}
