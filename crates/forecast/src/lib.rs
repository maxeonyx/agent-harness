//! What will not fit: every promise someone waits on Max for, dated where
//! a replay of his own history says the date holds, tested against the date
//! they expect, and the one action that tells each of them, grouped by
//! person, with the sentence ready.
//!
//! **Pure.** [`forecast`] is a function of its [`Inputs`] alone: no clock,
//! network, file or randomness inside it, maps iterated in order, so the
//! same inputs give the same bytes. "Now" is `Inputs::as_of`; Max's zone is
//! data (`Inputs::zone`).
//!
//! **Dating.** A review asked of him by name is dated by Kaplan–Meier over
//! his working time from every review asked of him ([`reviews`]), and only
//! from a history known to hold every one of them since some moment
//! (`Inputs::complete_since`): a history of only the reviews read while
//! still open leaves out those asked and answered between two readings,
//! the quick ones, and a replay over the same history cannot see that. A
//! date is given only while the replay of like asks (those that had waited
//! as long) passes, and that replay runs inside the same call, so it is
//! never older than the date it gates. Its mornings' dates are remembered
//! between calls while the history and the last morning stay the same,
//! which changes no result. Every other promise has no date yet.
//!
//! **Expected.** The date he gave them; else, for a review, the day they
//! began waiting plus his usual turnaround, the median of the same curve,
//! counted in business days (weekdays less public holidays), as it is the
//! holder's wait and his leave does not stop it. Nothing else has a
//! measured turnaround, so nothing else has an implied date.
//!
//! **Verdict.** A promise is judged on its own: it is late when its 85%
//! date is after the date expected, or the date expected has passed. Then
//! with the others ([`demand`]): a review is one too many when more reviews
//! are expected by its date than he does by then at his measured rate,
//! whichever he picks, said only while that check's replay passes, and
//! else can't tell; a promise is said to fit only when it fits with every
//! review due by its date and nothing of unknown size is due by then. The
//! 85% date is computed over his working days, so a miss that would run
//! into his leave puts it after the leave.
//! A promise with no date, or no date expected, is never judged: it is a
//! line until he tells its holder something (a date, or that there is none
//! yet), since telling is what ends his part; then it is shown as told but
//! unchecked, and comes back as a line on his last working day by the date
//! he gave, or, told there is no date yet, on his last working day before
//! his next leave or two weeks after telling them, whichever is first.
//!
//! **What he told** holds for the wait he told it for (`Told::wait`) and
//! the same wait asked again; not for a wait that began after it, which is
//! a new promise. Each is shown back as he gave it: a date already past, or
//! one inside his leave, is kept and said to be so.
//!
//! **Bad inputs.** A told date for a promise nobody waits on, a promise
//! listed twice, a record outside the zone's data, or a span away that is
//! not one is set aside and shown as such, and everything else is still
//! computed. Only the zone and the moment refuse the forecast.
//!
//! Serves the plan's I13 (no date or won't-fit without a passing replay),
//! I14 (every promise at risk, overflowing or can't-tell has a line, until
//! he tells them, and nothing fits unchecked with the others) and I15
//! (a function of its inputs alone); the diagram's SCH-3.

pub mod clock;
pub mod demand;
pub mod reviews;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use clock::{Calendar, DAY, Day, Ms, Zone};
use demand::{Need, Overflow, Rate, Together};
use reviews::{Ask, At, Q, Replay, Short, Tally, Wait};

/// How long after he tells someone there is no date yet they expect to
/// hear again, with no leave sooner: two weeks, in business days (a guess).
const TOLD_NONE: Ms = 10 * DAY;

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
    /// The moment since which `reviews` holds every review asked of him:
    /// asks before it are left out. `None`: only reviews read while still
    /// open, so no review is dated and none has an implied date.
    pub complete_since: Option<Ms>,
    /// Every review asked of him by name, answered or not.
    pub reviews: Vec<Ask>,
    /// What people wait on him for, now.
    pub promises: Vec<Promise>,
    /// What he told them, from his words.
    pub told: Vec<Told>,
    /// Which promises need what first.
    #[serde(default)]
    pub needs: Vec<Need>,
}

/// Max is away from `from` until `back`, the day he is back. Serves: leave.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Away {
    pub from: Day,
    pub back: Day,
}

/// One person waiting on Max for one thing, and since when.
/// Serves: "do we have to set expectations".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Promise {
    /// The outside thing it is keyed by, so a thing is one promise however many lists name it.
    pub id: String,
    /// Who waits, as one identity: two people are never one by their name alone.
    pub person: String,
    /// What to call them: "Ana".
    pub name: String,
    /// What they wait for, as a phrase: "the review of tools#41".
    pub what: String,
    pub kind: Kind,
    pub since: Since,
    /// When they last asked again in this same wait, if they have.
    pub asked_again: Option<Ms>,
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

impl Since {
    /// When the wait began, or the latest moment it is known to have begun by.
    pub fn start(self) -> Ms {
        match self {
            Since::At(t) | Since::Before(t) => t,
        }
    }
}

/// Max told `person`, who waits on `promise`, the date he gave them, or,
/// with no `date`, that he cannot give one yet, at `at`; what he told after
/// `Inputs::as_of` is not known to the forecast.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Told {
    pub promise: String,
    pub person: String,
    pub date: Option<Day>,
    pub at: Ms,
    /// The start of the wait he told it for, as he saw it: it holds for
    /// that wait and none that began after it.
    pub wait: Ms,
    /// What he sent them, where he sent the sentence as shown.
    pub words: Option<String>,
}

/// The forecast.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Forecast {
    /// [`digest`] of the inputs it was computed from.
    pub inputs: String,
    pub as_of: Ms,
    /// The time away `as_of` falls in: lines then wait for him to be back.
    pub away: Option<Away>,
    /// His next time away that starts after today.
    pub next: Option<Away>,
    /// Reviews wait on, and none can be dated: only open reviews are read.
    pub open_only: bool,
    pub replay: Replay,
    /// The check of every review with the others.
    pub bound: Bound,
    /// Every promise, by id.
    pub promises: Vec<Dated>,
    /// The lines of the one action "Tell these people", the late first, then
    /// soonest; empty, no action.
    pub action: Vec<Line>,
    /// Inputs set aside, in plain words: shown, never dropped quietly.
    pub set_aside: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Dated {
    pub id: String,
    pub person: String,
    pub name: String,
    pub what: String,
    /// When their wait began: what a telling of this wait names.
    pub since: Since,
    /// The date tested: the end of the day he gave them, else the implied
    /// date; `None` when there is neither.
    pub expected: Option<Moment>,
    /// What he last told them for this wait.
    pub told: Option<Telling>,
    /// What he last told them for an earlier wait of theirs on the same
    /// thing, while nothing is told for this one.
    pub earlier: Option<Telling>,
    pub asked_again: Option<Moment>,
    pub date: Dating,
    /// The chance it is done by `expected`, where the model can say.
    pub chance: Option<f64>,
    /// What the check with the others says of it.
    pub together: Together,
    pub verdict: Verdict,
}

/// The check of every review with the others ([`demand`]).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Bound {
    /// His review rate, or why there is none.
    pub rate: Result<Rate, NoDate>,
    /// The check's replay over his history: a won't-fit is shown only while it passes.
    pub replay: Tally,
    /// Promises of no measured size: never counted as costing nothing.
    pub unknown: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Moment {
    pub at: Ms,
    pub words: String,
}

/// One telling, as he gave it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Telling {
    /// The date he gave them; `None`: that there is no date yet.
    pub date: Option<Day>,
    /// When he told them.
    pub at: Moment,
    pub words: Option<String>,
    /// What is odd about the date he gave: shown, never corrected.
    pub odd: Option<Odd>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Odd {
    /// The day had ended when he gave it.
    Past,
    /// It falls inside his time away.
    InLeave { from: Day, back: Day },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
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
        /// The replay that allows it: like asks' dates kept and missed.
        wait: Wait,
        kept: usize,
        missed: usize,
    },
    NoDate(NoDate),
}

/// Why a promise has no date.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NoDate {
    /// Only reviews have a history to date from.
    Kind,
    /// When they began waiting is not known.
    WhenNotKnown,
    /// Only reviews read while still open are in the history.
    OpenOnly,
    /// Like asks' dates did not hold often enough in the replay.
    Replay {
        wait: Wait,
        kept: usize,
        missed: usize,
    },
    History(Short),
}

/// What the forecast can say of a promise.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// Its 85% date is at or before the date expected: not late on its
    /// own, and not known to fit with the others (`Dated::together` says why).
    Alone,
    /// Not late on its own, and it fits with every review due by then at
    /// his rate, with nothing of unknown size due by then.
    Fits,
    /// Too many reviews are expected by its date for it to be done by
    /// then, whichever he picks, and the check's replay passes.
    WontFit(Overflow),
    /// Not late on its own, and the check says too many are due by its
    /// date, but the check's replay does not pass.
    CantTellTogether {
        overflow: Overflow,
        kept: usize,
        missed: usize,
    },
    /// Its 85% date is after the date expected.
    Late,
    /// The date expected has passed.
    Passed,
    /// It cannot be judged (no date, or no date expected), and nobody has
    /// told them anything.
    CantTell(Due),
    /// It cannot be judged, and he told them something: no line until
    /// `act_by`.
    Told { act_by: Day },
    /// It cannot be judged, and `act_by`, the day what he told them comes
    /// back, has come.
    ActBy(Day),
}

/// When a promise that cannot be judged is expected, against his next time away.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Due {
    /// When they expect it is not known.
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
        !matches!(self, Verdict::Alone | Verdict::Fits | Verdict::Told { .. })
    }

    /// Whether it was computed that the date expected will not be kept.
    pub fn late(&self) -> bool {
        matches!(self, Verdict::Late | Verdict::Passed | Verdict::WontFit(_))
    }
}

/// One person's line in the action: everything of theirs to tell, and one
/// sentence covering it all.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Line {
    pub person: String,
    pub name: String,
    /// Whether any of it was computed to be late; else none of it can be judged.
    pub late: bool,
    pub promises: Vec<String>,
    pub sentence: String,
}

/// The inputs' digest.
pub fn digest(inputs: &Inputs) -> String {
    let bytes = serde_json::to_vec(inputs).expect("the inputs are plain data");
    blake3::hash(&bytes).to_hex().to_string()
}

/// The forecast of `inputs`, or every way the zone and the moment are malformed.
pub fn forecast(inputs: &Inputs) -> Result<Forecast, Vec<String>> {
    let zone = check(inputs)?;
    let as_of = inputs.as_of;
    let earliest = zone.first() + DAY;
    let holidays = &inputs.holidays;
    let mut set_aside = Vec::new();
    let mut spans: Vec<&Away> = Vec::new();
    for a in &inputs.away {
        if a.back <= a.from || a.back.0 - a.from.0 > 730 {
            set_aside.push(format!(
                "away from {} back {}: not a span of up to two years, so not counted",
                a.from.words(),
                a.back.words()
            ));
        } else {
            spans.push(a);
        }
    }
    let mut off = holidays.clone();
    for a in &spans {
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

    let mut history = Vec::new();
    for a in &inputs.reviews {
        if a.asked < earliest {
            set_aside.push(format!(
                "review {}: asked before the zone's data begins",
                a.pr
            ));
        } else if a.answered.is_some_and(|x| x < a.asked) {
            set_aside.push(format!("review {}: answered before it was asked", a.pr));
        } else if inputs.complete_since.is_none_or(|t| a.asked >= t) {
            history.push(a.clone());
        }
    }
    history.sort_by(|a, b| (a.asked, &a.pr).cmp(&(b.asked, &b.pr)));
    let replay = reviews::replay(&history, as_of, &his);
    let now = At::new(&history, as_of, &his);
    // His usual turnaround for a review, or why there is none.
    let turnaround = match inputs.complete_since {
        None => Err(NoDate::OpenOnly),
        Some(_) => (now.enough()).map_err(NoDate::History).and_then(|c| {
            c.quantile(0, 0.5)
                .ok_or(NoDate::History(Short::BeyondHistory))
        }),
    };

    let mut listed: Vec<&Promise> = Vec::new();
    for p in &inputs.promises {
        if p.since.start() < earliest {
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
                p.name.clone(),
                p.asked_again,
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

    // The latest telling by `as_of`; one told later was not known then.
    let mut told: BTreeMap<(&str, &str), Vec<&Told>> = BTreeMap::new();
    for t in inputs.told.iter().filter(|t| t.at <= as_of) {
        told.entry((&t.promise, &t.person)).or_default().push(t);
    }
    for tellings in told.values_mut() {
        tellings.sort_by(|a, b| (a.at, a.date, a.wait).cmp(&(b.at, b.date, b.wait)));
    }
    for (&(id, person), tellings) in &told {
        if !listed.iter().any(|p| p.id == id && p.person == person) {
            let t = tellings.last().expect("each entry holds a telling");
            set_aside.push(format!(
                "{id}, told {person} {}: {person} does not wait on it now",
                given(t.date)
            ));
        }
    }

    let mut ahead: Vec<&Away> = (spans.iter().copied())
        .filter(|a| zone.midnight(a.back) > as_of)
        .collect();
    ahead.sort_by_key(|a| a.from);
    let telling = |t: &Told| Telling {
        date: t.date,
        at: Moment {
            at: t.at,
            words: zone.day(t.at).words(),
        },
        words: t.words.clone(),
        odd: t.date.and_then(|d| {
            if zone.midnight(d.next()) <= t.at {
                return Some(Odd::Past);
            }
            (spans.iter())
                .find(|a| a.from <= d && d < a.back)
                .map(|a| Odd::InLeave {
                    from: a.from,
                    back: a.back,
                })
        }),
    };
    // The day a telling no date can check comes back: his last working day
    // by the date he gave, or, told there is no date yet, before his next
    // leave or two weeks on, whichever is first.
    let comes_back = |t: &Told| match t.date {
        Some(d) => his.last_working(d),
        None => {
            let told_day = zone.day(t.at);
            let fortnight = his.last_working(zone.day(business.add(t.at, TOLD_NONE)));
            (spans.iter())
                .filter(|a| a.from > told_day)
                .map(|a| his.last_working(Day(a.from.0 - 1)))
                .min()
                .map_or(fortnight, |before| before.min(fortnight))
        }
    };

    let mut promises: Vec<Dated> = listed
        .iter()
        .map(|p| {
            let start = p.since.start();
            let tellings = told
                .get(&(p.id.as_str(), p.person.as_str()))
                .map_or(&[][..], Vec::as_slice);
            let applies = tellings.iter().rev().find(|t| start <= t.wait).copied();
            let earlier = match applies {
                Some(_) => None,
                None => tellings.last().map(|t| telling(t)),
            };
            let expected = match (applies, p.kind, p.since) {
                (Some(Told { date: Some(d), .. }), _, _) => Some(zone.midnight(d.next())),
                (Some(Told { date: None, .. }), _, _) => None,
                (None, Kind::Review, Since::At(t)) => {
                    turnaround.as_ref().ok().map(|&m| business.add(t, m))
                }
                (None, _, _) => None,
            };
            let (date, chance) = match (p.kind, p.since) {
                (Kind::Answer, _) => (Dating::NoDate(NoDate::Kind), None),
                (Kind::Review, Since::Before(_)) => (Dating::NoDate(NoDate::WhenNotKnown), None),
                (Kind::Review, Since::At(asked)) => match &turnaround {
                    Err(NoDate::OpenOnly) => (Dating::NoDate(NoDate::OpenOnly), None),
                    _ => review(&now, &replay, asked, expected, as_of, &his),
                },
            };
            let p85 = match &date {
                Dating::Range { p85, .. } => Some(*p85),
                Dating::NoDate(_) => None,
            };
            let verdict = match (applies, expected, p85) {
                (_, Some(e), _) if e <= as_of => Verdict::Passed,
                (_, Some(e), Some(p85)) if p85 > e => Verdict::Late,
                (_, Some(_), Some(_)) => Verdict::Alone,
                (Some(t), _, _) => {
                    let act_by = comes_back(t);
                    if zone.midnight(act_by) <= as_of {
                        Verdict::ActBy(act_by)
                    } else {
                        Verdict::Told { act_by }
                    }
                }
                (None, Some(e), None) => Verdict::CantTell(due(zone.day(e - 1), &ahead)),
                (None, None, _) => Verdict::CantTell(Due::NotKnown),
            };
            Dated {
                id: p.id.clone(),
                person: p.person.clone(),
                name: p.name.clone(),
                what: p.what.clone(),
                since: p.since,
                expected: expected.map(|at| Moment {
                    at,
                    words: zone.day(at - 1).words(),
                }),
                told: applies.map(telling),
                earlier,
                asked_again: p.asked_again.map(|at| Moment {
                    at,
                    words: zone.day(at).words(),
                }),
                date,
                chance,
                together: Together::Outside,
                verdict,
            }
        })
        .collect();

    // The check with the others, over one job per thing, by its soonest date.
    let mut jobs: BTreeMap<String, demand::Job> = BTreeMap::new();
    for (p, d) in listed.iter().zip(&promises) {
        let due = d.expected.as_ref().map(|e| e.at);
        let job = jobs.entry(p.id.clone()).or_insert_with(|| demand::Job {
            id: p.id.clone(),
            due,
            start: p.since.start(),
            review: p.kind == Kind::Review,
        });
        job.due = match (job.due, due) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        job.start = job.start.min(p.since.start());
    }
    let unknown: Vec<String> = (jobs.values())
        .filter(|j| !j.review)
        .map(|j| j.id.clone())
        .collect();
    let (rate, together) = match &turnaround {
        Err(NoDate::OpenOnly) => (Err(NoDate::OpenOnly), BTreeMap::new()),
        _ => match demand::rate(&history, as_of, &his) {
            Err(short) => (Err(NoDate::History(short)), BTreeMap::new()),
            Ok(rate) => {
                let (together, aside) = demand::check(jobs, &inputs.needs, &rate, as_of, &his);
                set_aside.extend(aside);
                (Ok(rate), together)
            }
        },
    };
    let bound = Bound {
        replay: match &rate {
            Ok(_) => demand::replay(&history, as_of, &his, &business),
            Err(_) => Tally::default(),
        },
        rate,
        unknown,
    };
    for p in &mut promises {
        let Some(t) = together.get(&p.id) else {
            continue;
        };
        p.together = t.clone();
        let shown = bound.replay.passes;
        p.verdict = match (&p.verdict, t) {
            (Verdict::Passed | Verdict::Late, _) => continue,
            (_, Together::Over(o)) if shown => Verdict::WontFit(o.clone()),
            (Verdict::Alone, Together::Over(o)) => Verdict::CantTellTogether {
                overflow: o.clone(),
                kept: bound.replay.kept,
                missed: bound.replay.missed,
            },
            (Verdict::Alone, Together::Fits) if shown => Verdict::Fits,
            _ => continue,
        };
    }

    let action = lines(&promises, &ahead, &zone);
    let today = zone.day(as_of);
    let away = (spans.iter())
        .find(|a| a.from <= today && today < a.back)
        .map(|a| (*a).clone());
    let next = ahead.iter().find(|a| a.from > today).map(|a| (*a).clone());
    let open_only =
        inputs.complete_since.is_none() && listed.iter().any(|p| p.kind == Kind::Review);
    Ok(Forecast {
        inputs: digest(inputs),
        as_of,
        away,
        next,
        open_only,
        replay,
        bound,
        promises,
        action,
        set_aside,
    })
}

/// When `day`, the day a promise that cannot be judged is expected, falls
/// against his times away `ahead`, in order.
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
                wait,
                kept: tally.kept,
                missed: tally.missed,
            }
        }
        (_, Err(short)) | (Err(short), _) => Dating::NoDate(NoDate::History(short)),
    };
    (date, chance)
}

/// The lines of the one action: each person with anything to be told, the
/// late first, then soonest expected.
fn lines(promises: &[Dated], ahead: &[&Away], zone: &Zone) -> Vec<Line> {
    let mut by_person: BTreeMap<&str, Vec<&Dated>> = BTreeMap::new();
    for p in promises.iter().filter(|p| p.verdict.line()) {
        by_person.entry(&p.person).or_default().push(p);
    }
    let soonest = |p: &Dated| p.expected.as_ref().map_or(Ms::MIN, |e| e.at);
    let mut lines: Vec<((bool, Ms), Line)> = by_person
        .into_iter()
        .map(|(person, mut items)| {
            items.sort_by_key(|p| (soonest(p), p.id.clone()));
            // A promise listed twice with different details is told once, by its soonest date.
            let mut seen = BTreeSet::new();
            items.retain(|p| seen.insert(p.id.clone()));
            let late = items.iter().any(|p| p.verdict.late());
            let line = Line {
                person: person.to_string(),
                name: items[0].name.clone(),
                late,
                promises: items.iter().map(|p| p.id.clone()).collect(),
                sentence: sentence(&items[0].name, &items, ahead, zone),
            };
            ((!late, soonest(items[0])), line)
        })
        .collect();
    lines.sort_by(|a, b| (a.0, &a.1.person).cmp(&(b.0, &b.1.person)));
    lines.into_iter().map(|(_, line)| line).collect()
}

/// What he could send the person: each thing with the date he can give at
/// 85%, or that he cannot give one yet, and each time away `ahead` that
/// bears: the next one if anything has no date, and every one that starts
/// by the latest date given.
fn sentence(name: &str, items: &[&Dated], ahead: &[&Away], zone: &Zone) -> String {
    let mut s = format!("Hi {name}, a heads-up on what you're waiting on from me.");
    let mut latest = Ms::MIN;
    let mut undated = false;
    for p in items {
        let when = match (&p.verdict, &p.date) {
            (Verdict::WontFit(o), _) => {
                undated = true;
                format!(
                    "I won't get to it by {}, and I can't give you a date yet",
                    o.by.words()
                )
            }
            (Verdict::CantTellTogether { .. }, _) | (_, Dating::NoDate(_)) => {
                undated = true;
                "I can't give you a date yet".to_string()
            }
            (_, Dating::Range { p85, p85_words, .. }) => {
                latest = latest.max(*p85);
                format!("likely by {p85_words}")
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

/// The zone, or every way the zone and the moment are malformed: every
/// date rests on them. A bad record of anything else is set aside by
/// [`forecast`] instead.
fn check(inputs: &Inputs) -> Result<Zone, Vec<String>> {
    match Zone::new(&inputs.zone) {
        None => Err(vec![
            "the time zone: needs at least one transition, in order".to_string(),
        ]),
        Some(z) if inputs.as_of < z.first() + DAY => Err(vec![format!(
            "as_of: {} is within a day of the zone's first transition or before it",
            inputs.as_of
        )]),
        Some(z) => Ok(z),
    }
}

impl Forecast {
    /// The action's title: how many people, against what, and what the
    /// code knows of them.
    pub fn headline(&self) -> String {
        let n = self.action.len();
        let people = if n == 1 {
            "1 person".to_string()
        } else {
            format!("{n} people")
        };
        let lead = match (&self.away, &self.next) {
            (Some(a), _) => format!("When you're back on {}, tell {people}", a.back.words()),
            (None, Some(l)) => format!("Before you go on {}, tell {people}", l.from.words()),
            (None, None) => format!("Tell {people}"),
        };
        let late = self.action.iter().filter(|l| l.late).count();
        let mut parts = Vec::new();
        if late > 0 {
            parts.push(format!("{late} won't get it by when they expect"));
        }
        if n > late {
            parts.push(format!("{} you can't give a date yet", n - late));
        }
        let mut s = format!("{lead}: {}", parts.join(", "));
        if self.open_only {
            s += " (no review can be dated until your closed reviews are read)";
        }
        s
    }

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
        if self.action.is_empty() {
            s += "Nothing to tell.";
            if self.promises.iter().any(|p| p.verdict == Verdict::Alone) {
                s += " Not every promise below is known to fit with the others: those say why.";
            }
            s += "\n";
        } else {
            s += &format!("{}.\n", self.headline());
            if self.away.is_some() {
                s += "You're away: these wait for you to be back.\n";
            }
            for (late, heading) in [
                (true, "Won't get it by when they expect:"),
                (false, "No date can be given:"),
            ] {
                let group: Vec<&Line> = self.action.iter().filter(|l| l.late == late).collect();
                if group.is_empty() {
                    continue;
                }
                s += &format!("{heading}\n");
                for line in group {
                    let items: Vec<String> = (line.promises.iter())
                        .filter_map(|id| {
                            (self.promises.iter()).find(|p| {
                                &p.id == id && p.person == line.person && p.verdict.line()
                            })
                        })
                        .map(|p| match (&p.told, &p.earlier) {
                            (None, None) => format!("{} ({})", p.id, p.why()),
                            _ => format!("{} ({}; {})", p.id, p.why(), p.told_words()),
                        })
                        .collect();
                    s += &format!(
                        "  {}: {}\n    \"{}\"\n",
                        line.name,
                        items.join(", "),
                        line.sentence
                    );
                }
            }
        }
        let unchecked: Vec<&Dated> = (self.promises.iter())
            .filter(|p| matches!(p.verdict, Verdict::Told { .. }))
            .collect();
        if !unchecked.is_empty() {
            s += "\nTold, but no date can check it; each comes back as a line on the day shown:\n";
            for p in unchecked {
                let Verdict::Told { act_by } = p.verdict else {
                    continue;
                };
                s += &format!(
                    "  {}: {}, {}; back {}\n",
                    p.name,
                    p.id,
                    p.told_words(),
                    act_by.words()
                );
            }
        }
        s += "\nEvery promise:\n";
        for p in &self.promises {
            let expected = p
                .expected
                .as_ref()
                .map_or("not known".to_string(), |e| e.words.clone());
            let told = match (&p.told, &p.earlier) {
                (None, None) => String::new(),
                _ => format!(" ({})", p.told_words()),
            };
            let date = match &p.date {
                Dating::Range { words, .. } => words.clone(),
                Dating::NoDate(why) => format!("No date: {}", why.words()),
            };
            let chance = p
                .chance
                .map_or(String::new(), |c| format!(", {:.0}% by then", c * 100.0));
            let verdict = match &p.verdict {
                Verdict::Alone => format!("NOT LATE ON ITS OWN; {}", self.together(p)),
                Verdict::Fits => format!("FITS: {}", p.together.words()),
                Verdict::WontFit(_) => format!("WON'T FIT: {}", p.verdict.words()),
                Verdict::CantTellTogether { .. } => {
                    format!("CAN'T TELL TOGETHER: {}", p.verdict.words())
                }
                Verdict::Told { .. } => format!("TOLD, UNCHECKED: {}", p.verdict.words()),
                Verdict::CantTell(_) | Verdict::ActBy(_) => {
                    format!("CAN'T TELL: {}", p.verdict.words())
                }
                Verdict::Late | Verdict::Passed => format!("LATE: {}", p.verdict.words()),
            };
            s += &format!(
                "  {} ({}): {}. Expected {expected}{told}{chance}. {date}. {verdict}\n",
                p.id, p.name, p.what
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
        s += &format!("\n{}\n", self.bound.words());
        s
    }

    /// What the check with the others says of a promise, and, where it
    /// fits but is not said to, why.
    pub fn together(&self, p: &Dated) -> String {
        match &p.together {
            Together::Fits if !self.bound.replay.passes => {
                format!("it fits with the others, but {}", self.bound.replay_words())
            }
            Together::Outside => match &self.bound.rate {
                Err(why) => format!(
                    "not checked with the others: no review rate, as {}",
                    why.words()
                ),
                Ok(_) => "not checked with the others".to_string(),
            },
            t => t.words(),
        }
    }
}

impl Bound {
    /// The check's replay, in words.
    fn replay_words(&self) -> String {
        let t = &self.replay;
        format!(
            "the check with the others kept {} of {} in its replay ({} asks), {}",
            t.kept,
            t.kept + t.missed,
            t.decided_asks,
            if t.passes {
                "so it is shown"
            } else {
                "too few to tell anyone"
            }
        )
    }

    pub fn words(&self) -> String {
        let mut s = match &self.rate {
            Ok(rate) => format!(
                "Checked with the others at your rate of {}: {}.\n",
                rate.words(),
                self.replay_words()
            ),
            Err(why) => format!(
                "Not checked with the others: no review rate, as {}.\n",
                why.words()
            ),
        };
        if !self.unknown.is_empty() {
            s += &format!(
                "Of no measured size, so never counted as costing nothing: {}.\n",
                self.unknown.join(", ")
            );
        }
        s
    }
}

impl Dated {
    /// Why it is a line, in plain words: what was computed, or why nothing could be.
    pub fn why(&self) -> String {
        match (&self.verdict, &self.date) {
            (Verdict::CantTell(_), Dating::NoDate(why)) => {
                format!("{}; {}", self.verdict.words(), why.words())
            }
            _ => self.verdict.words(),
        }
    }

    /// What he told them, as he gave it, and anything odd about it.
    pub fn told_words(&self) -> String {
        let one = |t: &Telling| {
            let mut s = format!("told {} on {}", given(t.date), t.at.words);
            if let Some(odd) = &t.odd {
                s += &format!(", {}", odd.words());
            }
            s
        };
        let mut s = match (&self.told, &self.earlier) {
            (Some(t), _) => one(t),
            (None, Some(t)) => format!("{} for an earlier request", one(t)),
            (None, None) => "nothing told".to_string(),
        };
        if let Some(again) = &self.asked_again {
            s += &format!(", asked again on {}", again.words);
        }
        s
    }
}

/// The date he gave: "Wed 13 Jan", or "no date yet".
fn given(date: Option<Day>) -> String {
    date.map_or_else(|| "no date yet".to_string(), Day::words)
}

impl Odd {
    pub fn words(&self) -> String {
        match self {
            Odd::Past => "a day already over when you gave it".to_string(),
            Odd::InLeave { from, back } => format!(
                "a day inside your leave (from {}, back {})",
                from.words(),
                back.words()
            ),
        }
    }
}

impl NoDate {
    pub fn words(&self) -> String {
        match self {
            NoDate::Kind => "only reviews have a history to date from yet".to_string(),
            NoDate::WhenNotKnown => "when they began waiting is not known".to_string(),
            NoDate::OpenOnly => "the reader has not yet said since when it holds every review asked of you, so the history may leave out the quick ones, and nothing from it can be trusted".to_string(),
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
            Verdict::Alone => "not late on its own".to_string(),
            Verdict::Fits => "fits with every review due by then".to_string(),
            Verdict::WontFit(o) => format!("won't fit with your other reviews: {}", o.words()),
            Verdict::CantTellTogether {
                overflow,
                kept,
                missed,
            } => format!(
                "too many may be due together ({}), but that check kept {kept} of {} in its replay, too few to tell anyone",
                overflow.words(),
                kept + missed
            ),
            Verdict::Late => "its 85% date is after the date expected".to_string(),
            Verdict::Passed => "the date expected has passed".to_string(),
            Verdict::CantTell(Due::NotKnown) => "when they expect it is not known".to_string(),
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
            Verdict::Told { .. } => "told, and nothing can check it".to_string(),
            Verdict::ActBy(day) => format!(
                "nothing can check what you told them, and {} is the day it comes back",
                day.words()
            ),
        }
    }
}
