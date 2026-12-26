//! What a tab is shown: the folded state as one row per object, and one
//! line per fact for the brain's log.
//!
//! Ids are sent as strings: JSON numbers cannot hold them.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use harness_core::attention::Folds;
use harness_core::call::{Caller, Outcome as CallOutcome, Owner};
use harness_core::context::{Began, Dep, Entry, EntryId, Legs};
use harness_core::delivery::Content;
use harness_core::fact::Author;
use harness_core::fact::Fact;
use harness_core::fact::Rejected;
use harness_core::id::{CallId, LimbId, TaskId, Timestamp, ToolUseId, ValueId};
use harness_core::limb::{Defined, Host, Prepared, Reach};
use harness_core::model_call::{Ending, ModelCall, ModelCallEvent, Quota, Window};
use harness_core::outside::Outcome as Swept;
use harness_core::page::PageEvent;
use harness_core::redaction::RedactionEvent;
use harness_core::role::{Effort, Role};
use harness_core::state::{Ended, ModelCallRecord, State, Waiting};
use harness_core::task::{
    Drain, Draining, Input, Mode, Move, Onto, Origin, Outcome, Pause, Phase, Scope, Stuck, Task,
    TaskEvent,
};
use harness_core::words::Who;
use harness_face_tab::{DraftRow, FaceKey, FaceRow, RowValue};
use harness_program::filter;
use harness_program::meta;
use harness_program::open;
use harness_program::policy::{self, Resend};
use harness_provider::Model;
use imbl::OrdMap;
use serde_json::{Value, json};

/// A stored value as text, for the page: a mandate, a call's input.
pub(crate) type Text<'a> = &'a dyn Fn(ValueId) -> Option<Vec<u8>>;

fn text(value: Text, id: ValueId) -> Option<String> {
    value(id).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// A task's mandate as text, which `/mandate/<task>/<value>` serves while
/// `value` is its mandate: the page reads it for one task at a time, so
/// only the value it is, which an edit of the first message changes, is on
/// the task's row.
pub fn mandate(state: &State, value: Text, task: TaskId, is: ValueId) -> Option<String> {
    let now = state.task(task)?.mandate.text;
    (now == is)
        .then(|| text(value, now))
        .flatten()
        .map(|m| plain(&m))
}

/// A call's input as text, which `/input/<call>` serves: the page reads it
/// for one call at a time.
pub fn input(state: &State, value: Text, call: CallId) -> Option<String> {
    text(value, state.call(call)?.call.input)
}

/// The text of a mandate, which may be one of Max's messages as he sent
/// it: its text blocks, a blank line apart.
fn plain(mandate: &str) -> String {
    match serde_json::from_str::<Vec<Value>>(mandate) {
        Ok(blocks) => (blocks.iter())
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n\n"),
        Err(_) => mandate.to_owned(),
    }
}

/// The model and effort a task's next request runs at, and while its cache
/// is warm, until when and how many tokens a change would reread without it:
/// one of model, and one of effort unless it `keeps` the cache.
fn tuning(value: Text, t: &Task, role: &Role, last: Option<&ModelCallRecord>) -> Value {
    let warm = last.and_then(|last| {
        let ended = last.ended.as_ref()?;
        let u = ended.usage?;
        Some(json!({
            "until": last.refreshed.unwrap_or(ended.at).at.0 + harness_provider::request::CACHED_FOR_MS,
            "tokens": u.context(),
        }))
    });
    json!({
        "model": t.tuning.model(role),
        "effort": t.tuning.effort.or_else(|| harness_provider::effort(&value(role.params)?)),
        "keeps": harness_provider::request::takes_effort_changes(t.tuning.model(role)),
        "warm": warm,
    })
}

/// The replies Max's interrupt cut in the tasks `of` names, as far as they
/// streamed, each by the entry it would have followed. The newest request at
/// each decides, so an older cut there (a restart's, retried) never shows as
/// his Stop.
pub fn cuts(
    state: &State,
    value: Text,
    of: impl Fn(TaskId) -> bool,
) -> BTreeMap<TaskId, BTreeMap<EntryId, String>> {
    let mut cuts: BTreeMap<TaskId, BTreeMap<EntryId, String>> = BTreeMap::new();
    for (_, record) in state.model_calls() {
        let head = record.call.head();
        if state.interrupted(head).is_none() || !of(record.call.task) {
            continue;
        }
        let at = cuts.entry(record.call.task).or_default();
        let said = match record.ended.as_ref().map(|e| &e.ending) {
            Some(Ending::Cut { partial: Some(p) }) => text(value, *p),
            _ => None,
        };
        match said {
            Some(said) => at.insert(head, visible(&said)),
            None => at.remove(&head),
        };
    }
    cuts
}

/// The rows of the tasks `of` names: each task, what its card shows of it,
/// and its trail.
pub fn tasks(
    state: &State,
    value: Text,
    of: impl Fn(TaskId) -> bool,
) -> BTreeMap<FaceKey, RowValue> {
    let mut rows = BTreeMap::new();
    let mut cuts = cuts(state, value, &of);
    for t in state.tasks().filter(|t| of(t.id)) {
        let last = state.last_turn(t.id);
        rows.insert(
            FaceKey::Task(t.id),
            RowValue::Task(task(state, value, t, last)),
        );
        if let Some(d) = detail(state, value, t, cuts.remove(&t.id).unwrap_or_default()) {
            rows.insert(FaceKey::Detail(t.id), RowValue::Detail(d));
        }
        if let Some(l) = state.legs(t.id) {
            rows.extend(trail(state, t.id, l));
        }
    }
    rows
}

/// Max's queue. It names each task, for a hidden tab holds no row for one
/// made since it was last seen.
pub fn queue(state: &State) -> RowValue {
    let queue = state.queue().into_iter().map(|q| {
        json!({
            "task": q.task.to_string(),
            "name": state.task(q.task).map(|t| &t.name),
            "since": q.since.0,
        })
    });
    RowValue::Queue(queue.collect())
}

/// The rows that are no task's: Max's queue, the harness as a whole, the
/// subscription's use, and his drafts that can still be sent or were held.
/// `models` are the ones on offer, newest first.
///
/// Like every row, a function of the state alone: what changes with time
/// alone (a limit or a cap lifting) is the instant it does, for the page's
/// clock to read.
pub fn chrome(
    state: &State,
    value: Text,
    models: &[Model],
    source: &str,
) -> BTreeMap<FaceKey, RowValue> {
    let mut rows = BTreeMap::from([(FaceKey::Queue, queue(state))]);
    let roles: Vec<Value> = state
        .roles()
        .map(|r| {
            json!({
                "id": r.id.to_string(),
                "name": r.name,
                "model": r.model,
                "effort": value(r.params).and_then(|p| harness_provider::effort(&p)),
                "workdir": r.works_in_a_directory(),
                "startable": harness_program::policy::startable(state, r),
            })
        })
        .collect();
    let brain = state.brain().map(|l| l.id);
    let harness = json!({
        "roles": roles,
        "models": harness_provider::current(models)
            .iter()
            .map(|m| json!({"id": m.id, "name": m.name}))
            .collect::<Vec<_>>(),
        "efforts": Effort::ALL,
        // Where a new task's directory is: the limb on the brain's machine.
        "local": state.limbs().find(|l| l.host == Host::Local).map(|l| l.id.to_string()),
        "launch": state.launch().map(|(_, l)| l),
        "source": source,
        "superseded": state
            .limbs()
            .filter(|l| state.superseded(l.id).is_some())
            .map(|l| l.name.as_str())
            .collect::<Vec<_>>(),
        // What each limb's tool sets cannot do there, as they last said.
        "faults": state
            .limbs()
            .filter_map(|l| Some((l, state.described(l.id)?)))
            .flat_map(|(l, d)| d.description.sets.iter().map(move |s| (l, s)))
            .flat_map(|(l, s)| (s.instructions.iter().filter(|i| i.fault)).map(move |i| {
                json!({"limb": l.name, "set": s.name, "text": i.text})
            }))
            .collect::<Vec<_>>(),
        "brain": brain.map(|l| l.to_string()),
    });
    rows.insert(FaceKey::Harness, RowValue::Harness(harness));
    // What holds every ready task, as `State::hold` orders it: a sign-in,
    // then the plan's limit, then Max's cap, each holding while the instant
    // it lifts is ahead.
    let mut usage = usage(state, value, brain);
    usage["limited"] = json!(state.limit().map(|t| t.0));
    usage["capped"] = json!(state.cap_lifts().map(|t| t.0));
    usage["cap"] = json!({"five_hour": state.cap().five_hour, "seven_day": state.cap().seven_day});
    usage["signedOut"] = json!(state.signed_out().map(|since| since.0));
    rows.insert(FaceKey::Usage, RowValue::Usage(usage));
    // A sent draft is a delivery in its session; a discarded one is gone.
    // What is left can still be sent, or was held with its words kept: a
    // finished session's draft is the words that continue it.
    for d in state.drafts() {
        if d.sent.is_some() || d.discarded {
            continue;
        }
        let row = DraftRow {
            session: d.session,
            text: d.text.and_then(|id| text(value, id)),
            held: d.held.as_ref().map(|why| match why {
                Rejected::Finished => "it had finished".to_string(),
                why => why.to_string(),
            }),
            from: d.from,
            at: d.at,
        };
        rows.insert(FaceKey::Draft(d.id), RowValue::Draft(row));
    }
    rows
}

/// The subscription's usage: the newer of what the latest response's
/// headers reported and what Max's latest usage reading returned, each
/// window by name, as of when; whether a reading is running; and why the
/// last one failed, if none has succeeded since.
fn usage(state: &State, value: Text, brain: Option<LimbId>) -> Value {
    let window = |w: &Window| json!({"used": w.used, "resets": w.resets.map(|t| t.0)});
    let mut at = None;
    let mut windows = serde_json::Map::new();
    if let Some(ended) = state.quota()
        && let Some(quota) = &ended.quota
    {
        at = Some(ended.at.at);
        for (name, w) in [
            ("five_hour", &quota.five_hour),
            ("seven_day", &quota.seven_day),
        ] {
            if let Some(w) = w {
                windows.insert(name.into(), window(w));
            }
        }
    }
    let (mut refreshing, mut failed) = (false, None);
    let readings = state.calls().map(|(_, c)| c).filter(|c| {
        c.limb
            .is_some_and(|l| brain.is_some() && state.resolve(l) == brain)
            && matches!(c.call.caller, Caller::Max { .. })
    });
    for call in readings {
        let Some(settled) = &call.settled else {
            refreshing = true;
            continue;
        };
        let output = settled.outcome.output();
        let said = || {
            output
                .and_then(|o| text(value, o.model))
                .map(|t| visible(&t))
        };
        match &settled.outcome {
            CallOutcome::Completed(_) => {
                failed = None;
                let reading = output
                    .and_then(|o| value(o.full?))
                    .and_then(|b| serde_json::from_slice::<BTreeMap<String, Window>>(&b).ok());
                if let Some(reading) = reading
                    && at.is_none_or(|at| at.0 < settled.at.at.0)
                {
                    at = Some(settled.at.at);
                    windows = reading
                        .iter()
                        .map(|(n, w)| (n.clone(), window(w)))
                        .collect();
                }
            }
            _ => failed = Some(said().unwrap_or_else(|| "it did not finish".into())),
        }
    }
    json!({
        "at": at.map(|t| t.0),
        "windows": windows,
        "refreshing": refreshing,
        "failed": failed,
    })
}

/// Which chats used what this harness did of each of the plan's windows, the
/// largest first: the share of each, the agents under it counted as its own
/// up to the next chat, at [`harness_provider::price`]. Shares of what ran
/// here, since the plan's own number also counts what ran elsewhere. Read
/// from the state alone, when Max looks.
pub fn used(state: &State) -> Value {
    const HOUR: i64 = 60 * 60 * 1000;
    let mut roots: HashMap<EntryId, Option<&str>> = HashMap::new();
    let mut model = |call: &ModelCall| -> Option<String> {
        if call.model.is_some() {
            return call.model.clone();
        }
        let (mut at, mut walked) = (call.base, Vec::new());
        let root = loop {
            if let Some(root) = roots.get(&at) {
                break *root;
            }
            walked.push(at);
            match state.entry(at) {
                Some(Entry::Root(root)) => break Some(root.model.as_str()),
                Some(Entry::Message { parent, .. }) => at = *parent,
                None => break None,
            }
        };
        roots.extend(walked.into_iter().map(|id| (id, root)));
        root.map(str::to_owned)
    };
    let chat = |of: TaskId| {
        std::iter::successors(Some(of), |t| state.owner(*t))
            .filter(|t| state.task(*t).is_some_and(|t| t.mode == Mode::UserFacing))
            .chain([of])
            .next()
    };
    let quota = state.quota().and_then(|e| e.quota.as_ref());
    let mut chats: BTreeMap<TaskId, [f64; 2]> = BTreeMap::new();
    for (i, hours, of) in [
        (0, 5, (|q| &q.five_hour) as fn(&Quota) -> &Option<Window>),
        (1, 7 * 24, |q| &q.seven_day),
    ] {
        let Some(resets) = quota.and_then(|q| of(q).as_ref()?.resets) else {
            continue;
        };
        let within: Vec<_> = (state.model_calls())
            .filter_map(|(_, record)| Some((&record.call, record.ended.as_ref()?)))
            .filter(|(_, ended)| ended.at.at.0 >= resets.0 - hours * HOUR)
            .collect();
        // Max can have a window emptied before its time: its reading falls,
        // further than two responses at once disagree.
        let reading = |ended: &Ended| of(ended.quota.as_ref()?).as_ref().map(|w| w.used);
        let mut before = 0.0;
        let mut emptied = 0;
        for (n, (_, ended)) in within.iter().enumerate() {
            let Some(now) = reading(ended) else { continue };
            if now < before - 0.1 {
                emptied = n;
            }
            before = now;
        }
        let mut all = 0.0;
        for (call, ended) in &within[emptied..] {
            let (Some(usage), Some(chat)) = (ended.usage, chat(call.task)) else {
                continue;
            };
            let cost = harness_provider::price(&model(call).unwrap_or_default(), &usage);
            all += cost;
            chats.entry(chat).or_default()[i] += cost;
        }
        for shares in chats.values_mut().filter(|_| all > 0.0) {
            shares[i] /= all;
        }
    }
    let mut chats: Vec<_> = chats.into_iter().collect();
    chats.sort_by(|(_, a), (_, b)| b[0].max(b[1]).total_cmp(&a[0].max(a[1])));
    (chats.iter())
        .map(|(id, [five_hour, seven_day])| {
            json!({
                "name": state.task(*id).map(|t| &t.name),
                "five_hour": five_hour,
                "seven_day": seven_day,
            })
        })
        .collect()
}

/// The text of a content array's text blocks.
fn visible(content: &str) -> String {
    serde_json::from_str::<Vec<Value>>(content)
        .unwrap_or_default()
        .iter()
        .filter_map(|b| b["text"].as_str())
        .collect()
}

/// What Max reads where the harness could not carry a chat on, and the
/// words given for it.
fn stuck(task: &Task, stuck: &Stuck) -> Value {
    let (first, rest) = stuck.why.split_at(stuck.why.len().min(1));
    let runs = match task.background.is_empty() {
        true => "",
        false => "What it started still runs. ",
    };
    json!({
        "text": format!(
            "{}{rest}, so the chat waits for you. {runs}{}",
            first.to_uppercase(),
            stuck.way
        ),
        "said": stuck.said,
    })
}

/// Why a task's last turn did not respond, if it did not.
fn trouble(ended: &Ended, failures: u32) -> Value {
    match &ended.ending {
        Ending::Failed {
            status, message, ..
        } => json!({
            "at": ended.at.at.0,
            "text": match status {
                Some(s) => format!("{s}: {message}"),
                None => message.clone(),
            },
            // When the brain sends it again, while it does.
            "retry": match policy::resend(ended, failures) {
                Some(Resend::At(at)) => Some(at.0),
                _ => None,
            },
        }),
        Ending::Limited { until } => json!({"at": ended.at.at.0, "until": until.0}),
        Ending::SignedOut => json!({
            "at": ended.at.at.0,
            "text": "the harness is not signed in to claude.ai",
        }),
        Ending::Responded { .. } | Ending::Cut { .. } | Ending::Lost => Value::Null,
    }
}

/// What the map, the hover and the chrome read of a task, for every task at
/// once.
fn task(state: &State, value: Text, t: &Task, last: Option<&Ended>) -> Value {
    let (origin, from) = match t.origin {
        Origin::Fresh { .. } => ("fresh", None),
        Origin::Fork { from } => ("fork", Some(from)),
        Origin::Resume { from } => ("resume", Some(from)),
        Origin::Aside { from } => ("aside", Some(from)),
    };
    // Until it tries again, a chat that stood has no trouble: the failure
    // that stopped it is told by `stuck`, and what moved it on answered it.
    let stood = (t.live())
        .and_then(|l| Some((&l.phase, l.stuck.as_ref()?)))
        .filter(|(_, s)| !s.tried);
    let outcome = match t.outcome() {
        Some(Outcome::Result { .. }) => json!({"kind": "result"}),
        Some(Outcome::Failed { reason }) => json!({"kind": "failed", "reason": reason}),
        Some(Outcome::Abandoned { by, report }) => {
            json!({"kind": "abandoned", "by": format!("{by:?}"), "report": report.is_some()})
        }
        None => Value::Null,
    };
    json!({
        "id": t.id.to_string(),
        "name": t.name,
        "created": {"seq": t.created.seq.n, "at": t.created.at.0},
        "started_by": t.by.and_then(|c| tool_use(state, c)).map(|t| t.0.clone()),
        "mode": match t.mode {
            Mode::Autonomous => "autonomous",
            Mode::UserFacing => "user-facing",
            Mode::Standing => "standing",
        },
        // Max marked it done, and it is writing its result.
        "closing": t.live().is_some_and(|l| l.closing),
        "origin": origin,
        "from": from.map(|t| t.to_string()),
        // What it wears: its area's theme, and who it is among those wearing it.
        "look": state.look(t.id).map(|l| json!({
            "theme": l.theme,
            "slot": l.identity.slot,
            "seed": l.identity.seed.to_string(),
            "root": l.identity.root.to_string(),
            "line": l.identity.line,
        })),
        "owner": state.owner(t.id).map(|t| t.to_string()),
        // Its result is still to reach its owner: it runs, or it is done
        // and the owner has not read it yet.
        "due": match t.scope {
            Scope::Max => false,
            Scope::Spawn(call) => state.due(call),
        },
        "scope": match t.scope {
            Scope::Max => None,
            Scope::Spawn(call) => Some(call.to_string()),
        },
        "mandate": t.mandate.text.to_string(),
        "head": t.head().map(|h| h.to_string()),
        // When its last request ended: a retry can end where it began.
        "ended": last.map(|e| e.at.seq.n),
        "role": state.role(t.role).map(|r| r.name.clone()),
        "window": state.role(t.role).map(|r| harness_provider::context_window(t.tuning.model(r))),
        "tuning": state.role(t.role).map(|r| tuning(value, t, r, state.last_request(t.id))),
        "workdir": state.workdir(t).map(|w| w.dir),
        // Whether Max has paused it, and on which task: itself or an
        // ancestor.
        "pause": state.pause(t.id).map(|(_, by)| json!({"by": by.to_string()})),
        // Whether its abandon is past its deadline, or had none: stopped hard.
        "stop": match t.drain() {
            Some(Draining::Abandoning(s)) => json!({"hard": s.hard}),
            _ => Value::Null,
        },
        // Whether Max's Stop is still landing.
        "halting": matches!(t.drain(), Some(Draining::Stopping)),
        "failures": t.live().map_or(0, |l| l.failures),
        "trouble": last.filter(|_| stood.is_none()).map_or(Value::Null, |e| {
            trouble(e, t.live().map_or(0, |l| l.failures))
        }),
        // Why it waits for Max, where the harness could not carry it on.
        "stuck": stood
            .filter(|(phase, _)| **phase == Phase::AwaitingMax)
            .map(|(_, s)| stuck(t, &s.stuck)),
        // Max's own words wait unread: Interrupt cuts in for them.
        "unread": t.pending.iter().any(|p| matches!(p, Input::Delivery(id)
            if state.delivery(*id).is_some_and(|d| matches!(d.by, Author::Max)
                && matches!(d.delivery.content, Content::Words(_))))),
        "background": t.background.iter().map(|c| call(state, *c)).collect::<Vec<_>>(),
        // What it passed to Max that still runs: his now.
        "handed": state
            .handed()
            .filter(|(_, r)| r.passed.last().is_some_and(|h| h.by == t.id))
            .map(|(c, _)| call(state, c))
            .collect::<Vec<_>>(),
        // Its context as its own clock counts it.
        "tokens": state.context_used(t).zip(last.and_then(|e| e.usage)).map(|(context, u)| json!({
            "context": context,
            "output": u.output,
        })),
        "outcome": outcome,
        // Finished, and not yet on Max's screen: the page says `Shown` of
        // it once it is.
        "unshown": t.outcome().is_some() && state.shown(t.id).is_none(),
        "waiting": state.waiting_on(t.id).map(|w| waiting(state, &w)),
    })
}

/// Each folded root's summary, which stands for every task it folds: its
/// task row, and `fold`, what the fold stands for. `tasks`, how many it folds;
/// `last`, when the last of them finished; `new`, folded unshown; `on`,
/// the legs outside it that its legs depend on; and `ends`, its legs that
/// legs outside it depend on, which the page draws as edges to it.
pub fn summaries(state: &State, value: Text, folds: &Folds) -> BTreeMap<FaceKey, RowValue> {
    let mut on: BTreeMap<TaskId, BTreeSet<String>> = BTreeMap::new();
    let mut ends: BTreeMap<TaskId, BTreeSet<String>> = BTreeMap::new();
    for t in state.tasks() {
        let Some(legs) = state.legs(t.id) else {
            continue;
        };
        let mine = folds.of.get(&t.id);
        for l in &legs.legs {
            for dep in &l.on {
                let Dep::Leg { leg, .. } = dep else { continue };
                let theirs = folds.of.get(&leg.task);
                if mine == theirs {
                    continue;
                }
                if let Some(root) = mine {
                    on.entry(*root).or_default().insert(leg.to_string());
                }
                if let Some(root) = theirs {
                    ends.entry(*root).or_default().insert(leg.to_string());
                }
            }
        }
    }
    (folds.roots.iter())
        .filter_map(|(root, fold)| {
            let mut row = task(state, value, state.task(*root)?, state.last_turn(*root));
            row["fold"] = json!({
                "tasks": fold.tasks,
                "last": fold.last.0,
                "new": fold.new,
                "on": on.remove(root).unwrap_or_default(),
                "ends": ends.remove(root).unwrap_or_default(),
            });
            Some((FaceKey::Task(*root), RowValue::Task(row)))
        })
        .collect()
}

/// What only a task's card shows of it: its sheet, the replies Max's Stop
/// cut, what was delivered that it has not read, and the round's calls that
/// settled. `None` when there is none of it.
fn detail(state: &State, value: Text, t: &Task, cuts: BTreeMap<EntryId, String>) -> Option<Value> {
    let page = crate::sheet::row(state, value, t);
    let pending = pending_words(state, value, t);
    // Each by its tool use, and how it ended, before a request renders
    // their results.
    let settled: Vec<Value> = (t.pending.iter())
        .filter_map(|p| match p {
            Input::Result(c) => Some(*c),
            _ => None,
        })
        .filter_map(|c| {
            Some(json!({
                "use": tool_use(state, c)?.0,
                "outcome": self::outcome(state.call(c)?.outcome()?),
            }))
        })
        .collect();
    // What it has told him since he was shown the page, which is drawn below
    // it: until a newer page takes its place, that is the chat's end.
    let told: Vec<Value> = (state.page(t.id).and_then(|p| p.versions.last()))
        .map(|v| meta::told(state, value, t, v.at))
        .unwrap_or_default()
        .into_iter()
        .map(|(call, words)| json!({"call": call.to_string(), "words": words}))
        .collect();
    if page.is_none() && cuts.is_empty() && pending.is_empty() && settled.is_empty() {
        return None;
    }
    Some(json!({
        "page": page,
        "told": told,
        "cuts": (cuts.into_iter())
            .map(|(after, text)| json!({"after": after.to_string(), "text": text}))
            .collect::<Vec<_>>(),
        "pending": pending,
        "settled": settled,
    }))
}

/// How many legs, and how many background calls, a run of a task's trail
/// holds: a step that changes one sends its run, and each run is a key and a
/// digest in what a tab says it holds as it links.
const RUN: usize = 8;

/// The map's graph of a task, in runs: its legs, `leg` naming the one that
/// holds its head in that leg's run, and its background calls.
fn trail(state: &State, task: TaskId, l: &Legs) -> impl Iterator<Item = (FaceKey, RowValue)> {
    let (legs, work) = (legs(task, l), work(state, l));
    let head = (l.legs.iter()).position(|leg| leg.began == l.head.began);
    let leg = l.head.to_string();
    let run = |of: &[Value], n: usize| of.chunks(RUN).nth(n).unwrap_or_default().to_vec();
    (0..legs.len().max(work.len()).div_ceil(RUN)).map(move |n| {
        let row = json!({
            "legs": run(&legs, n),
            "leg": (head.map(|h| h / RUN) == Some(n)).then_some(&leg),
            "work": run(&work, n),
        });
        let n = u32::try_from(n).expect("a task has fewer than four billion legs");
        (FaceKey::Trail(task, n), RowValue::Trail(row))
    })
}

/// `rows` as a tab of a build before [`FaceKey::Trail`] reads them: a task's
/// legs one row, and its background calls on its task row.
pub fn whole_trails(rows: &OrdMap<FaceKey, FaceRow>) -> OrdMap<FaceKey, FaceRow> {
    let mut out = rows.clone();
    let mut trails: BTreeMap<TaskId, [Value; 3]> = BTreeMap::new();
    for (key, row) in rows {
        let (FaceKey::Trail(task, _), Ok(RowValue::Trail(mut run))) = (key, row.read()) else {
            continue;
        };
        out.remove(key);
        let [legs, leg, work] =
            (trails.entry(*task)).or_insert_with(|| [json!([]), Value::Null, json!([])]);
        for (of, more) in [(legs, run["legs"].take()), (work, run["work"].take())] {
            if let (Value::Array(of), Value::Array(more)) = (of, more) {
                of.extend(more);
            }
        }
        if run["leg"].is_string() {
            *leg = run["leg"].take();
        }
    }
    for (task, [legs, leg, work]) in trails {
        if let Some(Ok(RowValue::Task(mut t))) = rows.get(&FaceKey::Task(task)).map(FaceRow::read) {
            t["work"] = work;
            out.insert(FaceKey::Task(task), FaceRow::new(&RowValue::Task(t)));
        }
        let legs = RowValue::Legs(json!({"legs": legs, "leg": leg}));
        out.insert(FaceKey::Legs(task), FaceRow::new(&legs));
    }
    out
}

/// How the task's context began, compacted, joined and was edited.
fn legs(task: TaskId, legs: &Legs) -> Vec<Value> {
    let rows = legs.legs.iter().map(|l| {
        let on = l.on.iter().map(|d| match d {
            Dep::Leg { leg, .. } => json!({"leg": leg.to_string()}),
            Dep::Work(call) => json!({"work": call.to_string()}),
        });
        json!({
            "key": l.id(task).to_string(),
            "began": match l.began {
                Began::Start => "start",
                Began::Carry(_) => "carry",
                Began::Join(_) => "join",
                Began::Version(_) => "version",
            },
            "first": l.first.map(|e| e.to_string()),
            "at": l.at.0,
            "on": on.collect::<Vec<_>>(),
        })
    });
    rows.collect()
}

/// The task's background calls that are not spawns, on the legs that
/// started them, but not an `ask`: records hold some open that nothing
/// settles.
fn work(state: &State, legs: &Legs) -> Vec<Value> {
    let work = legs.work.iter();
    let rows = work
        .filter(|w| state.members(Scope::Spawn(w.call)).next().is_none())
        .map(|w| (w, state.call(w.call)))
        .filter(|(_, record)| record.is_none_or(|r| r.call.tool != "ask"))
        .map(|(w, record)| {
            json!({
                "call": w.call.to_string(),
                // The tool use that started it, which names its row in the log.
                "use": tool_use(state, w.call).map(|u| u.0.clone()),
                "name": record.and_then(|r| match &r.call.caller {
                    Caller::Background { name, .. } => Some(name),
                    _ => None,
                }),
                "leg": w.leg.to_string(),
                "at": w.at.to_string(),
                "running": record.is_some_and(|r| r.settled.is_none()),
                // When it settled, and whether it failed or was stopped.
                "ended": record.and_then(|r| r.settled.as_ref()).map(|s| s.at.at.0),
                "failed": record.and_then(|r| r.outcome()).is_some_and(|o| !matches!(o, CallOutcome::Completed(_) | CallOutcome::Interrupted { .. })),
                // Stopped on request, which is not a failure.
                "stopped": record.and_then(|r| r.outcome()).is_some_and(|o| matches!(o, CallOutcome::Interrupted { .. })),
                // Who holds it now, a task's id or `max`, and each time it
                // was passed up: to whom, and when.
                "holder": record.map(|r| owner(r.owner)),
                "passed": record.map_or_else(Vec::new, |r| r.passed.iter().map(|h| json!({"to": owner(h.to), "at": h.at.at.0})).collect()),
                // Its result is still to reach its holder: it runs, or it
                // settled and was not read yet.
                "due": state.due(w.call),
            })
        });
    rows.collect()
}

/// What was delivered to the task that no request has rendered yet: Max's
/// words and agents' messages the agent has not read, and a standard
/// prompt (his Done, a stop). His own words carry their delivery's id, for
/// him to take back.
fn pending_words(state: &State, value: Text, t: &Task) -> Vec<Value> {
    t.pending
        .iter()
        .filter_map(|p| match p {
            Input::Delivery(id) => state.delivery(*id),
            _ => None,
        })
        .map(|d| match &d.delivery.content {
            Content::Words(words) => json!({
                "at": d.at.at.0,
                "content": text(value, *words),
                "id": matches!(d.by, Author::Max).then_some(d.delivery.id),
            }),
            Content::Message(message) => json!({
                "at": d.at.at.0,
                "content": text(value, message.words)
                    .map(|t| json!([{ "type": "text", "text": t }]).to_string()),
                "from": state.teller(d).and_then(|(from, _)| state.task(from)).map(|t| t.name.clone()),
            }),
            Content::Prompt(prompt) => json!({
                "at": d.at.at.0,
                "prompt": format!("{prompt:?}"),
            }),
        })
        .collect()
}

/// The tool use an agent's call answers, directly or through the
/// `background` call that started it.
fn tool_use(state: &State, call: CallId) -> Option<&ToolUseId> {
    match &state.call(state.agent_call(call))?.call.caller {
        Caller::Agent { tool_use, .. } => Some(tool_use),
        _ => None,
    }
}

/// The throbber: what the task is waiting on, and since when. A ready
/// task's is `ready`, which the page reads as held while the usage row's
/// hold is ahead of its clock. The background work it waits beside is on
/// its row's `background`.
fn waiting(state: &State, w: &Waiting) -> Value {
    match w {
        Waiting::Starting { limbs, since } => json!({
            "kind": "starting",
            "since": since.0,
            "limbs": limbs.iter().map(|(l, _)| limb_name(state, *l)).collect::<Vec<_>>(),
            "failed": limbs.iter().filter_map(|(l, why)| Some(json!({"limb": limb_name(state, *l), "why": why.as_ref()?}))).collect::<Vec<_>>(),
        }),
        Waiting::Brain { since } => json!({"kind": "harness", "since": since.0}),
        Waiting::Paused { since } => json!({"kind": "held", "since": since.0}),
        Waiting::Stopped { since } => json!({"kind": "stopped", "since": since.0}),
        Waiting::Ready { since } => json!({"kind": "ready", "since": since.0}),
        Waiting::Model {
            call,
            since,
            streaming,
        } => json!({
            "kind": "model",
            "call": call.to_string(),
            "since": since.0,
            "streaming": streaming,
        }),
        Waiting::Calls { calls, since } => json!({
            "kind": "calls",
            "since": since.0,
            "calls": calls.iter().map(|c| call(state, *c)).collect::<Vec<_>>(),
        }),
        Waiting::Max { since, .. } => json!({"kind": "max", "since": since.0}),
        Waiting::Listening { since, .. } => json!({"kind": "listening", "since": since.0}),
        Waiting::Done { since } => json!({"kind": "done", "since": since.0}),
    }
}

/// Who a call is for: a task's id, or `max`.
fn owner(owner: Owner) -> String {
    match owner {
        Owner::Task(task) => task.to_string(),
        Owner::Max => "max".into(),
    }
}

/// A call, without its input, which `/input/<call>` serves to whoever
/// shows it.
pub(crate) fn call(state: &State, id: CallId) -> Value {
    let Some(record) = state.call(id) else {
        return json!({"id": id.to_string()});
    };
    // The agents it waits on: a spawn's own, or a `wait`'s on the spawns it
    // waits on that still run.
    let running = state.waited(id).map(|(_, running)| running);
    let children: Vec<String> = std::iter::once(id)
        .chain(running.unwrap_or_default())
        .flat_map(|c| state.members(Scope::Spawn(c)))
        .map(|t| t.id.to_string())
        .collect();
    let status = match (&record.settled, &record.dispatched) {
        (Some(_), _) => "settled",
        (None, Some(_)) => "running",
        (None, None) => "made",
    };
    json!({
        "id": id.to_string(),
        "tool": open::whole(&record.call.tool),
        "limb": record.limb.and_then(|l| state.limb(l)).map(|l| l.name.clone()),
        // The tool use it answers, which names its row in the context.
        "use": tool_use(state, id).map(|u| u.0.clone()),
        "made": record.made.at.0,
        "status": status,
        "children": children,
        "name": match &record.call.caller {
            Caller::Background { name, .. } => Some(name),
            _ => None,
        },
        "owner": owner(record.owner),
        "passed": record.passed.last().map(|h| json!({"by": h.by.to_string(), "why": h.why})),
        "abandoned": record.abandoned,
    })
}

/// One line saying what a record did, naming tasks as the state knows them.
pub fn describe(state: &State, fact: &Fact) -> String {
    let name = |id: TaskId| {
        state
            .task(id)
            .map_or_else(|| id.to_string(), |t| t.name.clone())
    };
    let call_name = |id: CallId| {
        state.call(id).map_or_else(
            || format!("call {id}"),
            |c| {
                let by = match c.call.caller.owner() {
                    Owner::Task(task) => name(task),
                    Owner::Max => "Max".into(),
                };
                let tool = open::whole(&c.call.tool);
                match &c.call.caller {
                    Caller::Background { name, .. } if !name.is_empty() => {
                        format!("{by}'s {tool} `{name}`")
                    }
                    _ => format!("{by}'s {tool}"),
                }
            },
        )
    };
    match fact {
        Fact::Launched(l) => match &l.source {
            Some(source) => format!("brain launched, {source}"),
            None => format!("brain launched, build {:.12}", l.build.to_string()),
        },
        Fact::Shutdown { within } => format!("brain shutting down, within {}s", within / 1000),
        Fact::SignedIn => "signed in to claude.ai: work carries on".into(),
        Fact::SignedOut => "not signed in to claude.ai: work waits for a sign-in".into(),
        Fact::LimitLifted => "the plan has room again before its reset: work carries on".into(),
        Fact::Task(id, event) => match event {
            TaskEvent::Created(c) => {
                let how = match &c.origin {
                    Origin::Fresh { role, .. } => state
                        .role(*role)
                        .map_or_else(|| role.to_string(), |r| r.name.clone()),
                    Origin::Fork { from } => format!("forked from {}", name(*from)),
                    Origin::Resume { from } => format!("resuming {}", name(*from)),
                    Origin::Aside { from } => format!("an aside of {}", name(*from)),
                };
                format!("{} created ({how})", c.name)
            }
            TaskEvent::ModeSet(mode) => format!("{} is now {mode:?}", name(*id)),
            TaskEvent::Renamed(new) => format!("{} renamed to {new}", name(*id)),
            TaskEvent::Described {} => format!("{} described itself", name(*id)),
            TaskEvent::Looked(look) => format!("{} wears {}", name(*id), look.theme),
            TaskEvent::Tuned(tuning) => format!(
                "{} tuned to {} at {} effort",
                name(*id),
                tuning.model.as_deref().unwrap_or("its role's model"),
                tuning.effort.map_or("its role's", |e| e.as_str()),
            ),
            TaskEvent::Moved(Move::Root(start)) => {
                format!("{} has a new root, on {}", name(*id), start.root.model)
            }
            TaskEvent::Moved(Move::Compact(c)) => {
                let by = if c.by.is_some() {
                    ""
                } else {
                    " (by the harness)"
                };
                let onto = match &c.onto {
                    Onto::Checkpoint(_) => "onto a checkpoint".to_string(),
                    Onto::Fresh(start) => format!("onto a new root, on {}", start.root.model),
                };
                let moved = match c.onto {
                    Onto::Fresh(ref start) => start.workdir.as_ref(),
                    Onto::Checkpoint(_) => None,
                }
                .map_or(String::new(), |w| format!(", in {}", w.dir.display()));
                format!("{} compacted {onto}{moved}{by}", name(*id))
            }
            TaskEvent::Moved(Move::Back { to }) => format!("{} moved back to {to}", name(*id)),
            TaskEvent::Moving(Some(w)) => format!("{} moves to {}", name(*id), w.dir.display()),
            TaskEvent::Moving(None) => format!("{} stays where it is", name(*id)),
            TaskEvent::Drain(Drain::ToMax { .. }) => format!("{} interrupted", name(*id)),
            TaskEvent::Stuck(s) => format!("{} waits for Max: {}", name(*id), s.why),
            TaskEvent::Drain(Drain::Stop) => format!("{} stopped", name(*id)),
            TaskEvent::Drain(Drain::Interrupt) => format!("{} hears Max now", name(*id)),
            TaskEvent::Drain(Drain::Abandon { by, within: 0, .. }) => {
                format!("{} abandoned by {by:?}, now", name(*id))
            }
            TaskEvent::Drain(Drain::Abandon { by, within, .. }) => format!(
                "{} abandoned by {by:?}, to exit within {}s",
                name(*id),
                within / 1000
            ),
            TaskEvent::Expired => format!("{} is past its deadline: stopped hard", name(*id)),
            TaskEvent::Drain(Drain::Fail(why)) => format!("{} failing: {why}", name(*id)),
            TaskEvent::Pause(Pause::Now) => format!("{} paused", name(*id)),
            TaskEvent::Pause(Pause::Park) => format!("{} paused for now", name(*id)),
            TaskEvent::Pause(Pause::Off) => format!("{} resumed", name(*id)),
            TaskEvent::Close { .. } => format!("{} marked done, as Max said", name(*id)),
            TaskEvent::Unsent(d) => format!("Max took back {d} from {}", name(*id)),
        },
        Fact::ModelCall(id, event) => {
            let task = state.model_call(*id).map(|m| name(m.call.task));
            let task = task.unwrap_or_else(|| "?".into());
            match event {
                ModelCallEvent::Sent(_) => format!("{task}: request sent"),
                ModelCallEvent::FirstByte => format!("{task}: first byte"),
                ModelCallEvent::Refreshed { usage: u } => format!(
                    "{task}: context kept cached while it waits ({} read, {} written)",
                    u.cache_read,
                    u.cache_write_short + u.cache_write_long
                ),
                ModelCallEvent::Ended { ending, usage, .. } => {
                    let tokens = usage.map_or(String::new(), |u| {
                        format!(
                            " ({} in, {} cached, {} out)",
                            u.input, u.cache_read, u.output
                        )
                    });
                    match ending {
                        ending if let Some(why) = filter::stopped(ending) => format!(
                            "{task}: response stopped by Anthropic's safety filter{}, {} calls not run{tokens}",
                            filter::given(&why),
                            why.unrun.len()
                        ),
                        Ending::Responded { stop, .. } => {
                            let calls = state.model_call(*id).map_or(0, |m| m.calls.len());
                            format!("{task}: responded, {stop:?}, {calls} calls{tokens}")
                        }
                        Ending::Failed {
                            status, message, ..
                        } => match status {
                            Some(s) => format!("{task}: request failed, {s}: {message}"),
                            None => format!("{task}: request failed: {message}"),
                        },
                        Ending::Limited { .. } => format!("{task}: limited by the account"),
                        Ending::SignedOut => format!("{task}: waits for a sign-in to claude.ai"),
                        Ending::Cut { .. } => format!("{task}: response cut"),
                        Ending::Lost => format!("{task}: request lost"),
                    }
                }
            }
        }
        Fact::Call(id, event) => {
            use harness_core::call::CallEvent as E;
            match event {
                E::Made(_) => format!("{} made", call_name(*id)),
                E::Dispatched => format!("{} dispatched", call_name(*id)),
                E::Stopping { within } => {
                    format!("{} stopping, within {}s", call_name(*id), within / 1000)
                }
                E::Passed { to, why } => {
                    let to = match to {
                        Owner::Task(task) => name(*task),
                        Owner::Max => "Max".into(),
                    };
                    format!("{} passed to {to}: {why}", call_name(*id))
                }
                E::Abandon => format!("{} abandoned", call_name(*id)),
                E::Backgrounded => format!("{} moved to the background", call_name(*id)),
                E::Waits(wait) => format!(
                    "{} waits on {} of {}",
                    call_name(*id),
                    match wait.until {
                        harness_core::call::Until::Any => "any",
                        harness_core::call::Until::All => "all",
                    },
                    (wait.on.iter())
                        .map(|c| call_name(*c))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                E::Settled(o) => format!("{} {}", call_name(*id), outcome(o)),
            }
        }
        Fact::Delivery(d) => {
            let what = match &d.content {
                Content::Words(_) => "words".to_string(),
                Content::Message(m) => format!("message from {}", call_name(m.call)),
                Content::Prompt(p) => format!("{p:?} prompt"),
            };
            format!("{what} delivered to {}", name(d.to))
        }
        Fact::Change(c) => match c.by {
            Some(by) => format!(
                "{} {} changed by {}",
                c.resource.kind(),
                c.resource.name(),
                call_name(by)
            ),
            None => format!("{} {} changed", c.resource.kind(), c.resource.name()),
        },
        Fact::Role(r) => format!("role {} defined", r.name),
        Fact::Limb(Defined::Limb(l)) => format!("limb {} defined", l.name),
        Fact::Limb(Defined::Legacy(l)) => format!("limb {} defined, as before", l.name),
        Fact::Described { limb, description } => {
            let limb = limb_name(state, *limb);
            let tools: usize = description.sets.iter().map(|s| s.tools.len()).sum();
            format!(
                "{limb} described: {} sets, {tools} tools",
                description.sets.len()
            )
        }
        Fact::Workdir {
            limb,
            dir,
            prepared,
        } => {
            let limb = limb_name(state, *limb);
            match prepared {
                Prepared::Ready { .. } => format!("{limb} has {} ready", dir.display()),
                Prepared::Failed { why } => {
                    format!("{limb} cannot make {}: {why}", dir.display())
                }
            }
        }
        Fact::Reach { limb, reach } => {
            let limb = limb_name(state, *limb);
            match reach {
                Reach::Connected {
                    build: Some(build), ..
                } => format!("{limb} connected, build {:.12}", build.to_string()),
                Reach::Connected { build: None, .. } => format!("{limb} connected"),
                Reach::Lost => format!("{limb} lost"),
                Reach::Failed { why } => {
                    format!("{limb} failed to start: {why}")
                }
            }
        }
        Fact::Ranking(_) => "an earlier build's ranking, ignored".into(),
        Fact::Focus(_) => "an earlier build's focus, ignored".into(),
        Fact::Unknown(_) => "a later build's fact, in words this build lacks".into(),
        Fact::Redaction(id, RedactionEvent::Made(made)) => {
            format!("{} took a text out: {}", id.label(), made.mask)
        }
        Fact::Redaction(id, RedactionEvent::Swept) => {
            format!("{}: nothing stored holds it now", id.label())
        }
        Fact::Redaction(id, RedactionEvent::Lifted { by }) => {
            format!("{} lifted {}", by.label(), id.label())
        }
        Fact::Page(id, PageEvent::Edited { .. }) => format!("{} edited its page", name(*id)),
        Fact::Page(id, PageEvent::Presented { .. }) => {
            format!("{} presented its page to Max", name(*id))
        }
        Fact::Page(id, PageEvent::Asked {}) => format!("an ask on {}'s page", name(*id)),
        Fact::Face(replica) => format!("tab {replica} is Max's"),
        Fact::Reading(r) => format!("read {}", r.thing),
        Fact::Sweep(s) => match &s.outcome {
            Swept::Read {
                confirmed,
                unread,
                withheld,
            } => format!(
                "swept {}: {} unchanged, {} unread, {} withheld",
                s.source.0,
                confirmed.len(),
                unread.len(),
                withheld.iter().map(|w| w.count).sum::<u32>()
            ),
            Swept::Unseen(why) => format!("swept {}: cannot read it, {why:?}", s.source.0),
        },
        Fact::Tail(t) => format!("imported {} up to byte {}", t.thing, t.upto.len),
        Fact::Said(s) => format!("words sent in {}", s.place.thing),
        Fact::Attributed(a) => match &a.entry {
            Some(entry) => format!("Max says whose {entry} in {} is", a.session),
            None => format!("Max says whose {} is", a.session),
        },
        Fact::Blind(b) => match &b.why {
            Some(why) => format!("nothing reads {}: {why}", b.source.0),
            None => format!("{} is no longer a gap", b.source.0),
        },
        Fact::Person(p) => format!("{} is known by {} handles", p.name, p.handles.len()),
        Fact::Seen(at) => format!("as seen at {at}"),
        Fact::Shown(task) => format!("{} was on Max's screen", name(*task)),
        Fact::Draft(id, event) => {
            use harness_core::draft::DraftEvent as E;
            match event {
                E::Opened { session, at: None } => {
                    format!("draft {id} opened for {}", name(*session))
                }
                E::Opened {
                    session,
                    at: Some(at),
                } => format!(
                    "draft {id} opened for {}, to edit after {at}",
                    name(*session)
                ),
                E::Text(_) => format!("draft {id} edited"),
                E::Send { .. } => format!("draft {id} sent"),
                E::Discarded => format!("draft {id} discarded"),
            }
        }
    }
}

fn outcome(o: &CallOutcome) -> &'static str {
    match o {
        CallOutcome::Completed(_) => "completed",
        CallOutcome::Failed(_) => "failed",
        CallOutcome::Refused { .. } => "refused",
        CallOutcome::Interrupted { .. } => "interrupted",
        CallOutcome::Unknown => "ended unknown",
    }
}

/// A limb's name, of now or from before, or its id if it has none here.
fn limb_name(state: &State, limb: LimbId) -> String {
    (state.limb(limb).map(|l| &l.name))
        .or(state.legacy(limb).map(|l| &l.name))
        .map_or_else(|| limb.to_string(), String::clone)
}

/// What the harness knows of outside things, each with its source and the
/// time it was last confirmed; the kept sweeps; which limb is granted each
/// source and which others offer it; how well each source is seen (its
/// health); the reader facts refused; the sources
/// no code reads; each import's watermark; the people and any handle two
/// of them hold; and how many sayings of Max's it holds. `/outside` serves
/// it, for a script: no tab reads it, so it is on no row.
pub fn outside(state: &State, now: Timestamp) -> Value {
    let known: Vec<Value> = (state.things())
        .filter_map(|t| Some(json!({"thing": t.to_string(), "known": state.known(t, now)?})))
        .collect();
    let sweeps: Vec<Value> = (state.sweeps())
        .map(|(source, at, sweep)| json!({"source": source, "at": at.0, "sweep": sweep}))
        .collect();
    let readers: Vec<Value> = (state.offering().into_iter())
        .map(|(source, offers)| {
            let name = |limb| limb_name(state, limb);
            json!({
                "source": source,
                "granted": state.writer(&source).map(name),
                "offered": offers.into_iter().map(|(limb, _)| name(limb)).collect::<Vec<_>>(),
            })
        })
        .collect();
    let refused: Vec<Value> = (state.refused_outside_facts())
        .map(|(about, refused)| json!({"about": about, "refused": refused}))
        .collect();
    let blind: Vec<Value> = (state.blind())
        .map(|(source, why)| json!({"source": source, "why": why}))
        .collect();
    let tails: Vec<Value> = (state.tails())
        .map(|t| json!({"log": t.thing.to_string(), "upto": t.upto.len, "by": t.by}))
        .collect();
    let shared: Vec<Value> = (state.shared_handles().into_iter())
        .map(|(handle, people)| json!({"handle": handle, "people": people}))
        .collect();
    // What is recorded, by the source of its first place and whose it is:
    // `Max` is his sayings; the rest is held out of them, kept for a later
    // word to move, and listed with why at `/words`.
    let mut whose: BTreeMap<String, BTreeMap<&str, usize>> = BTreeMap::new();
    for (source, who, n) in state.whose_counts() {
        let who = match who {
            Who::Max => "Max",
            Who::Program(_) => "Program",
            Who::Agent => "Agent",
            Who::Unknown => "Unknown",
        };
        *whose
            .entry(source.0.clone())
            .or_default()
            .entry(who)
            .or_default() += n;
    }
    let sayings = state.sayings_count();
    json!({
        "known": known,
        "sweeps": sweeps,
        "readers": readers,
        "health": state.health(),
        "refused": refused,
        "blind": blind,
        "tails": tails,
        "people": state.people().collect::<Vec<_>>(),
        "shared": shared,
        "sayings": sayings,
        "whose": whose,
        "held": "/words",
    })
}

/// Every send found in another tool that is not his words, oldest hold
/// first: where and when it was sent, its words (the first 300 bytes),
/// whose it is and what says so, since when it has been held out and, if
/// it was his before, the session whose send moved it; and the `act`
/// line that says it is his. `value` reads a value's bytes.
pub fn held(state: &State, value: &dyn Fn(ValueId) -> Option<Vec<u8>>) -> Value {
    let held: Vec<Value> = (state.held_out().into_iter())
        .map(|h| {
            let saying = &h.saying;
            let words = value(saying.id.words).map(|bytes| {
                let cut = &bytes[..bytes.len().min(300)];
                String::from_utf8_lossy(cut).into_owned()
            });
            let place = saying
                .places
                .iter()
                .find(|p| !p.copy)
                .or(saying.places.first());
            let correct = place.map(|p| format!("act PORT attribute {} {} max", p.thing, p.entry));
            json!({
                "at": saying.id.at.0,
                "words": words,
                "places": saying.places,
                "whose": saying.whose,
                "since": h.since.0,
                "because": h.because.as_ref().map(ToString::to_string),
                "was_his": h.was_his,
                "correct": correct,
            })
        })
        .collect();
    // What the importers could not take: each entry of a log, by where it
    // starts and the store's id for it, and each log the newest sweep of a
    // source of his words could not read whole (a copy unreadable, a last
    // line left unfinished).
    let unreadable: Vec<Value> = (state.tails())
        .flat_map(|t| t.unreadable.iter().map(move |u| (t, u)))
        .map(|(t, u)| {
            json!({
                "source": t.thing.source,
                "session": t.thing.to_string(),
                "at": u.at,
                "entry": u.entry,
                "why": u.why,
            })
        })
        .collect();
    let sources: std::collections::BTreeSet<_> = state.tails().map(|t| &t.thing.source).collect();
    let unread: Vec<Value> = (state.sweeps())
        .filter(|(source, ..)| sources.contains(source))
        .flat_map(|(_, at, sweep)| match &sweep.outcome {
            Swept::Read { unread, .. } => (unread.iter())
                .map(|(thing, why)| json!({"log": thing.to_string(), "swept": at.0, "why": why}))
                .collect(),
            _ => Vec::new(),
        })
        .collect();
    json!({ "held": held, "unreadable": unreadable, "unread": unread })
}
