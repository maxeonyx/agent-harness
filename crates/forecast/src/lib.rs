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
//! than the date it gates. Its mornings' dates are remembered between calls
//! while the history and the last morning stay the same, which changes no
//! result and leaves a forecast between two mornings a fraction of a
//! millisecond. Every other promise has no date yet, only the
//! date its holder expects.
//!
//! **Expected.** The date last told to the holder; else the day they began
//! waiting plus his usual turnaround for that kind of ask
//! ([`Turnaround`]), in business days: weekdays less public holidays. It is
//! the holder's wait, so his leave does not stop it.
//!
//! **Verdict.** A promise with a date its replay allows fits when its 85%
//! date is at or before the date expected, and is at risk when it is after
//! it: the 85% date is computed over his working days, so a miss that would
//! run into his leave puts the 85% date after the leave, and the cost of the
//! leave is in the test with no number of its own. Each promise is one
//! person waiting on one thing: two people waiting on one pull request are
//! two promises, each told on its own. A promise with no such
//! date is never said to fit: it is a line until he tells its holder
//! something (a date, or that there is none yet), since telling is what
//! ends his part; then it is shown as told but unchecked, and is a line
//! again from his last working day by the date told (or, told no date,
//! the date they would expect), so a date that falls in his leave comes
//! back before he goes. Every line is one person, with the sentence ready.
//!
//! **Bad inputs.** A told date for a promise nobody waits on, a promise
//! listed twice, or a record outside the zone's data is set aside and shown
//! as such, and everything else is still computed. Only inputs every date
//! rests on (the zone, the moment, the turnaround, his time away) refuse
//! the forecast.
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
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A review asked of him by name: dated from his review history.
    Review,
    /// Anything else someone asked of him: not dated yet.
    Answer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Since {
    /// They began waiting then.
    At(Ms),
    /// They were waiting by then; when they began is not known.
    Before(Ms),
}

/// Max told `person`, who waits on `promise`, it would be done by `date`,
/// or, with no `date`, that he cannot give one yet, at `at`; what he told
/// after `Inputs::as_of` is not known to the forecast.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Told {
    pub promise: String,
    pub person: String,
    pub date: Option<Day>,
    pub at: Ms,
}

/// The forecast: kept, so every date can be checked later.
#[derive(Clone, Debug, Serialize)]
pub struct Forecast {
    /// [`digest`] of the inputs it was computed from.
    pub inputs: String,
    pub as_of: Ms,
    /// The time away `as_of` falls in: lines then wait for him to be back.
    pub away: Option<Away>,
    pub replay: Replay,
    /// Every promise, by id.
    pub promises: Vec<Dated>,
    /// The lines of the one action "Tell these people", soonest first; empty, no action.
    pub action: Vec<Line>,
    /// Inputs set aside, in plain words: shown, never dropped quietly.
    pub set_aside: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Dated {
    pub id: String,
    pub person: String,
    pub what: String,
    /// The date tested: the end of the told day, else the implied date; `None` when nobody knows when they began waiting.
    pub expected: Option<Moment>,
    /// What he last told the holder: a date, or `Some(None)`, that he cannot give one yet.
    pub told: Option<Option<Day>>,
    pub date: Dating,
    /// The chance it is done by `expected`, where the model can say.
    pub chance: Option<f64>,
    pub verdict: Verdict,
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
        /// The last day `p85_words` covers: what telling it promises.
        by: Day,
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

/// Whether a promise holds the date its holder expects, and if not, why.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// Its 85% date is at or before the date expected.
    Fits,
    /// Its 85% date is after the date expected.
    Late,
    /// The date expected has passed.
    Passed,
    /// No date can be given, and nobody has told them anything.
    CantTell(Due),
    /// No date can be given, and he told them something: no line until
    /// `act_by`, his last working day by the date told, if any; never "fits".
    Told { act_by: Option<Day> },
    /// No date can check what he told them, and `act_by`, his last working
    /// day by then, has come.
    ActBy(Day),
}

/// When a promise with no date is expected, against his next time away.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Due {
    /// Nobody knows when they began waiting, so the wait may already be long.
    NotKnown,
    /// He has no time away ahead.
    NoLeaveAhead,
    BeforeLeave {
        from: Day,
        back: Day,
    },
    InLeave {
        from: Day,
        back: Day,
    },
    /// After he is back from his next time away.
    AfterLeave {
        back: Day,
    },
}

impl Verdict {
    /// Whether its holder needs telling now.
    pub fn line(&self) -> bool {
        !matches!(self, Verdict::Fits | Verdict::Told { .. })
    }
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

/// The forecast of `inputs`, or every way the inputs every date rests on are malformed.
pub fn forecast(inputs: &Inputs) -> Result<Forecast, Vec<String>> {
    let zone = check(inputs)?;
    let as_of = inputs.as_of;
    let earliest = zone.first() + DAY;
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
    let mut set_aside = Vec::new();

    let mut history = Vec::new();
    for a in &inputs.reviews {
        if a.asked < earliest {
            set_aside.push(format!(
                "review {}: asked before the zone's data begins",
                a.pr
            ));
        } else if a.answered.is_some_and(|x| x < a.asked) {
            set_aside.push(format!("review {}: answered before it was asked", a.pr));
        } else {
            history.push(a.clone());
        }
    }
    history.sort_by(|a, b| (a.asked, &a.pr).cmp(&(b.asked, &b.pr)));
    let replay = reviews::replay(&history, as_of, &his);
    let now = At::new(&history, as_of, &his);

    let mut listed: Vec<&Promise> = Vec::new();
    for p in &inputs.promises {
        let (Since::At(t) | Since::Before(t)) = p.since;
        if t < earliest {
            set_aside.push(format!(
                "{}: waiting since before the zone's data begins",
                p.id
            ));
        } else {
            listed.push(p);
        }
    }
    listed.sort_by(|a, b| {
        let key = |p: &Promise| {
            (
                p.id.clone(),
                p.person.clone(),
                p.since,
                p.what.clone(),
                p.kind,
            )
        };
        key(a).cmp(&key(b))
    });
    let mut times: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for p in &listed {
        *times.entry((&p.id, &p.person)).or_default() += 1;
    }
    listed.dedup();
    for ((id, person), n) in times.into_iter().filter(|&(_, n)| n > 1) {
        let distinct = (listed.iter())
            .filter(|p| p.id == id && p.person == person)
            .count();
        set_aside.push(if distinct == 1 {
            format!("{id}, for {person}: listed {n} times; counted once")
        } else {
            format!("{id}, for {person}: listed {n} times with different details; each is forecast")
        });
    }

    // The latest date told by `as_of`; one told later was not known then.
    let mut told: BTreeMap<(&str, &str), &Told> = BTreeMap::new();
    for t in inputs.told.iter().filter(|t| t.at <= as_of) {
        let latest = told.entry((&t.promise, &t.person)).or_insert(t);
        if (t.at, t.date) > (latest.at, latest.date) {
            *latest = t;
        }
    }
    told.retain(|&(id, person), t| {
        let waited_on = listed.iter().any(|p| p.id == id && p.person == person);
        if !waited_on {
            set_aside.push(format!(
                "{id}, told {person} {}: {person} does not wait on it now",
                told_words(Some(t.date))
            ));
        }
        waited_on
    });

    let mut ahead: Vec<&Away> = (inputs.away.iter())
        .filter(|a| zone.midnight(a.back) > as_of)
        .collect();
    ahead.sort_by_key(|a| a.from);
    let promises: Vec<Dated> = listed
        .iter()
        .map(|p| {
            let told = told
                .get(&(p.id.as_str(), p.person.as_str()))
                .map(|t| t.date);
            let turnaround = match p.kind {
                Kind::Review => inputs.turnaround.review,
                Kind::Answer => inputs.turnaround.answer,
            };
            let expected = match (told, p.since) {
                (Some(Some(d)), _) => Some(zone.midnight(d.next())),
                (_, Since::At(t)) => Some(business.add(t, business_days(turnaround))),
                (_, Since::Before(_)) => None,
            };
            let (date, chance) = match (p.kind, p.since) {
                (Kind::Answer, _) => (Dating::NoDate(NoDate::Kind), None),
                (Kind::Review, Since::Before(_)) => (Dating::NoDate(NoDate::WhenNotKnown), None),
                (Kind::Review, Since::At(asked)) => {
                    review(&now, &replay, asked, expected, as_of, &his)
                }
            };
            let p85 = match &date {
                Dating::Range { p85, .. } => Some(*p85),
                Dating::NoDate(_) => None,
            };
            let verdict = match (expected, p85) {
                (Some(e), _) if e <= as_of => Verdict::Passed,
                (Some(e), Some(p85)) if p85 > e => Verdict::Late,
                (Some(_), Some(_)) => Verdict::Fits,
                (e, None) if told.is_some() => {
                    let act_by = e.map(|e| his.last_working(zone.day(e - 1)));
                    match act_by {
                        Some(day) if zone.midnight(day) <= as_of => Verdict::ActBy(day),
                        _ => Verdict::Told { act_by },
                    }
                }
                (None, _) => Verdict::CantTell(Due::NotKnown),
                (Some(e), None) => Verdict::CantTell(due(zone.day(e - 1), &ahead)),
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
                verdict,
            }
        })
        .collect();

    let action = lines(&promises, &ahead, &zone);
    let away = (inputs.away.iter())
        .find(|a| zone.midnight(a.from) <= as_of && as_of < zone.midnight(a.back))
        .cloned();
    Ok(Forecast {
        inputs: digest(inputs),
        as_of,
        away,
        replay,
        promises,
        action,
        set_aside,
    })
}

/// When `day`, the day a promise with no date is expected, falls against
/// his times away `ahead`, in order.
fn due(day: Day, ahead: &[&Away]) -> Due {
    if let Some(&&Away { from, back }) = ahead.iter().find(|a| a.from <= day && day < a.back) {
        return Due::InLeave { from, back };
    }
    match ahead.first() {
        None => Due::NoLeaveAhead,
        Some(&&Away { from, back }) if day < from => Due::BeforeLeave { from, back },
        Some(&&Away { back, .. }) => Due::AfterLeave { back },
    }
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
        (Ok(p50), Ok(p85)) => {
            let (rounded, p85_words) = his.zone.rounded(p85, as_of);
            Dating::Range {
                p50,
                p85,
                words: his.zone.range_words(p50, p85, as_of),
                p85_words,
                by: rounded.last(),
            }
        }
        (_, Err(short)) | (Err(short), _) => Dating::NoDate(NoDate::History(short)),
    };
    (date, chance)
}

/// Business days as working time. Checked finite and in range by [`check`].
fn business_days(days: f64) -> Ms {
    (days * DAY as f64).round() as Ms
}

/// The lines of the one action: each person with anything to be told, soonest expected first.
fn lines(promises: &[Dated], ahead: &[&Away], zone: &Zone) -> Vec<Line> {
    let mut by_person: BTreeMap<&str, Vec<&Dated>> = BTreeMap::new();
    for p in promises.iter().filter(|p| p.verdict.line()) {
        by_person.entry(&p.person).or_default().push(p);
    }
    let soonest = |p: &Dated| p.expected.as_ref().map_or(Ms::MIN, |e| e.at);
    let mut lines: Vec<(Ms, Line)> = by_person
        .into_iter()
        .map(|(person, mut items)| {
            items.sort_by_key(|p| (soonest(p), p.id.clone()));
            // A promise listed twice with different details is told once, by its soonest date.
            let mut seen = BTreeSet::new();
            items.retain(|p| seen.insert(p.id.clone()));
            let first = soonest(items[0]);
            let line = Line {
                person: person.to_string(),
                promises: items.iter().map(|p| p.id.clone()).collect(),
                sentence: sentence(person, &items, ahead, zone),
            };
            (first, line)
        })
        .collect();
    lines.sort_by(|a, b| (a.0, &a.1.person).cmp(&(b.0, &b.1.person)));
    lines.into_iter().map(|(_, line)| line).collect()
}

/// What he could send the person: each thing with the date he can give at
/// 85%, or that he cannot give one yet, and each time away `ahead` that
/// bears: the next one if anything has no date, and every one that starts
/// by the latest date given.
fn sentence(person: &str, items: &[&Dated], ahead: &[&Away], zone: &Zone) -> String {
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
    let bears: Vec<String> = (ahead.iter().enumerate())
        .filter(|&(i, a)| (undated && i == 0) || latest >= zone.midnight(a.from))
        .map(|(_, a)| format!("from {} and back {}", a.from.words(), a.back.words()))
        .collect();
    if !bears.is_empty() {
        s += &format!(" I'm away {}.", bears.join(", and "));
    }
    s
}

fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// The zone, or every way the inputs every date rests on are malformed.
/// A bad record of one review, promise or told date is set aside by
/// [`forecast`] instead.
fn check(inputs: &Inputs) -> Result<Zone, Vec<String>> {
    let mut errors = Vec::new();
    let zone = Zone::new(&inputs.zone);
    match &zone {
        None => errors.push("zone: needs at least one transition, in order".to_string()),
        Some(z) if inputs.as_of < z.first() + DAY => errors.push(format!(
            "as_of: {} is within a day of the zone's first transition or before it",
            inputs.as_of
        )),
        Some(_) => {}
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
    match zone {
        Some(zone) if errors.is_empty() => Ok(zone),
        _ => Err(errors),
    }
}

impl Forecast {
    /// The forecast in words, as he would read it.
    pub fn words(&self) -> String {
        let mut s = String::new();
        if !self.set_aside.is_empty() {
            s += "Set aside, so check these inputs:\n";
            for why in &self.set_aside {
                s += &format!("  {why}\n");
            }
            s += "\n";
        }
        let unchecked: Vec<&Dated> = (self.promises.iter())
            .filter(|p| matches!(p.verdict, Verdict::Told { .. }))
            .collect();
        if !self.action.is_empty() {
            s += &match &self.away {
                Some(a) => format!(
                    "You're away until {}. When you're back, tell these people:\n",
                    a.back.words()
                ),
                None => "Tell these people:\n".to_string(),
            };
            for line in &self.action {
                let items: Vec<String> = (line.promises.iter())
                    .filter_map(|id| {
                        (self.promises.iter())
                            .find(|p| &p.id == id && p.person == line.person && p.verdict.line())
                    })
                    .map(|p| format!("{} ({})", p.id, p.verdict.words()))
                    .collect();
                s += &format!(
                    "  {}: {}\n    \"{}\"\n",
                    line.person,
                    items.join(", "),
                    line.sentence
                );
            }
        } else if unchecked.is_empty() {
            s += "Nothing to tell: every promise fits.\n";
        } else {
            s += "Nothing to tell.\n";
        }
        if !unchecked.is_empty() {
            s += "\nTold, but no date can check it; each comes back as a line on the day shown:\n";
            for p in unchecked {
                let Verdict::Told { act_by } = p.verdict else {
                    continue;
                };
                s += &format!(
                    "  {}: {}, told {}; back {}\n",
                    p.person,
                    p.id,
                    told_words(p.told),
                    act_by.map_or(
                        "never, as when they began waiting is not known".to_string(),
                        |d| d.words()
                    )
                );
            }
        }
        s += "\nEvery promise:\n";
        for p in &self.promises {
            let expected = p
                .expected
                .as_ref()
                .map_or("not known".to_string(), |e| e.words.clone());
            let told = p.told.map_or(String::new(), |d| {
                format!(" (told {})", told_words(Some(d)))
            });
            let date = match &p.date {
                Dating::Range { words, .. } => words.clone(),
                Dating::NoDate(why) => format!("No date: {}", why.words()),
            };
            let chance = p
                .chance
                .map_or(String::new(), |c| format!(", {:.0}% by then", c * 100.0));
            let verdict = match &p.verdict {
                Verdict::Fits => "fits".to_string(),
                Verdict::Told { .. } => format!("TOLD, UNCHECKED: {}", p.verdict.words()),
                Verdict::CantTell(_) | Verdict::ActBy(_) => {
                    format!("CAN'T TELL: {}", p.verdict.words())
                }
                _ => format!("AT RISK: {}", p.verdict.words()),
            };
            s += &format!(
                "  {} ({}): {}. Expected {expected}{told}{chance}. {date}. {verdict}\n",
                p.id, p.person, p.what
            );
        }
        s += "\nReplay of review dates, every weekday 09:00:\n";
        let rows = self.replay.by_wait.iter().map(|(w, t)| (w.words(), t));
        for (name, t) in std::iter::once(("all", &self.replay.all)).chain(rows) {
            s += &format!(
                "  {name}: kept {} of {} ({} asks), {}\n",
                t.kept,
                t.kept + t.missed,
                t.decided_asks,
                if t.passes { "passes" } else { "fails" }
            );
        }
        s
    }
}

/// What he told: "Wed 13 Jan", or "no date yet".
fn told_words(told: Option<Option<Day>>) -> String {
    match told {
        Some(Some(d)) => d.words(),
        Some(None) => "no date yet".to_string(),
        None => "nothing".to_string(),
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

impl Verdict {
    pub fn words(&self) -> String {
        match self {
            Verdict::Fits => "fits".to_string(),
            Verdict::Late => "its 85% date is after the date expected".to_string(),
            Verdict::Passed => "the date expected has passed".to_string(),
            Verdict::CantTell(Due::NotKnown) => {
                "no date can be given, and when they began waiting is not known".to_string()
            }
            Verdict::CantTell(Due::NoLeaveAhead) => "no date can be given".to_string(),
            Verdict::CantTell(Due::BeforeLeave { from, .. }) => format!(
                "no date can be given, and it is expected before you go on {}",
                from.words()
            ),
            Verdict::CantTell(Due::InLeave { back, .. }) => format!(
                "no date can be given, and it is expected while you're away, before {}",
                back.words()
            ),
            Verdict::CantTell(Due::AfterLeave { back }) => format!(
                "no date can be given, and it is expected after you're back on {}",
                back.words()
            ),
            Verdict::Told { .. } => {
                "told, and no date can be given to check it against".to_string()
            }
            Verdict::ActBy(day) => format!(
                "no date can check what you told them, and {} is your last working day by then",
                day.words()
            ),
        }
    }
}
