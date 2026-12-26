//! The programs of open `run` calls: a thread each, made from the record
//! and dropped without loss.
//!
//! A program's calls are the calls its run has made, in order, and what it
//! has been told is their first settlements, in the order the record has
//! them. So one an earlier brain was running is started again from its
//! source and told the same: what it asks for again is found in the
//! record, and only what it had not yet asked for is new. One that does not
//! ask for the same is ended, saying what ran.

use std::collections::BTreeSet;
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use harness_core::call::{Call, CallEvent, Caller, Outcome, Output};
use harness_core::fact::{Batch, Fact};
use harness_core::id::{CallId, ValueId};
use harness_core::resource::{Observation, ResourceKey, Version};
use harness_core::state::{CallRecord, Todo};
use harness_core::value::Bytes;
use harness_program::kept::{self, Kept};
use harness_program::{open, render, run, shown};
use harness_script::program::{Asked, Failed, Limits, Program};
use harness_store::Store;
use serde_json::Value;

use crate::attempt::Acted;
use crate::brain::{Brain, Event, now};

/// A program's own computing, between two of its calls settling: seconds.
const LIMITS: Limits = Limits {
    memory: 64 << 20,
    fuel: 100_000,
};

/// How its `n`th call came out, and whether that call was a `kept`. What it
/// names is read by the program's own thread, one at a time: one started
/// again after a restart is told of every call it ever made.
type Told = (usize, Outcome, bool);

/// What a program's thread says.
pub enum Said {
    Asked(Vec<Asked>),
    Ended(Ended),
}

/// How a program ended, and what it had printed.
#[derive(Clone)]
pub struct Ended {
    value: Result<Value, String>,
    printed: Vec<String>,
}

impl Ended {
    fn failed(why: impl Into<String>) -> Ended {
        Ended {
            value: Err(why.into()),
            printed: Vec::new(),
        }
    }
}

/// Whether it is a `keep` that kept what it was given.
fn kept(call: &CallRecord) -> bool {
    call.call.tool == kept::KEEP && matches!(call.outcome(), Some(Outcome::Completed(_)))
}

/// A program this brain is running.
pub struct Running {
    /// What tells it its calls' outcomes, until it is stopped: without it,
    /// it ends.
    tell: Option<Sender<Told>>,
    stop: Arc<AtomicBool>,
    /// How many calls it has asked for since this brain started it.
    asked: usize,
    /// The calls whose outcomes it has been told.
    told: BTreeSet<usize>,
    /// Why a call it asked for was not made, which ends it.
    refused: Option<String>,
    ended: Option<Ended>,
}

impl Running {
    fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.tell = None;
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop();
    }
}

fn drive(
    source: &str,
    tools: &[String],
    db: &Path,
    stop: Arc<AtomicBool>,
    told: Receiver<Told>,
    say: impl Fn(Said),
) {
    let store = match Store::read(db) {
        Ok(store) => store,
        Err(e) => {
            let why = format!("the harness's record cannot be read: {e}");
            return say(Said::Ended(Ended::failed(why)));
        }
    };
    let value = |id| match store.value(id) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => panic!("the value {id} is stored"),
        Err(e) => panic!("the store reads: {e}"),
    };
    let mut program =
        match Program::start(source, tools, LIMITS, move || stop.load(Ordering::Relaxed)) {
            Ok(program) => program,
            Err(why) => return say(Said::Ended(Ended::failed(why))),
        };
    loop {
        let asked = program.asked();
        if !asked.is_empty() {
            say(Said::Asked(asked));
        }
        let ended = |value| {
            say(Said::Ended(Ended {
                value,
                printed: program.printed(),
            }))
        };
        if let Some(value) = program.ended() {
            return ended(value.clone());
        }
        let Ok((n, outcome, kept)) = told.recv() else {
            return ended(Err("it was stopped".into()));
        };
        let outcome = run::settled(&outcome, &value)
            .map(|given| match kept {
                true => Kept::texts(&given, &value),
                false => given,
            })
            .map_err(|(message, value)| Failed { message, value });
        if !program.settle(n, outcome) {
            let why = format!(
                "run again after a restart, it did not make its call {}",
                n + 1
            );
            return say(Said::Ended(Ended {
                value: Err(why),
                printed: program.printed(),
            }));
        }
    }
}

impl Brain {
    /// Bring every program up to the record: start the ones not running
    /// here, tell each what its calls came to, and settle those that ended.
    pub(crate) fn run_programs(&mut self) {
        // Cheap: its maps are shared.
        let state = self.state().clone();
        let open: Vec<(CallId, &CallRecord)> = (state.open_calls())
            .filter(|(_, r)| r.routes.is_some() && r.dispatched.is_some())
            .collect();
        self.programs
            .retain(|id, _| open.iter().any(|(o, _)| o == id));
        if state.shutdown().is_some() {
            return;
        }
        for (id, record) in open {
            if state.stopped(id) {
                // Settled once its calls are ([`Brain::stopped_program`]).
                if let Some(program) = self.programs.get_mut(&id) {
                    program.stop();
                }
                continue;
            }
            if !self.programs.contains_key(&id) {
                self.start_program(id, record);
            }
            let told = |n: &usize| self.programs.get(&id).is_some_and(|p| p.told.contains(n));
            let mut news: Vec<_> = (record.calls.iter().enumerate())
                .filter(|(n, _)| !told(n))
                // Its first outcome: a late one came after the program had
                // been told this one.
                .filter_map(|(n, c)| Some((n, state.call(*c)?.settled.as_ref()?)))
                .collect();
            news.sort_by_key(|(n, settled)| (settled.at.seq, *n));
            for (n, settled) in news {
                let call = record.calls.get(n).and_then(|c| state.call(*c));
                let kept = call.is_some_and(|c| c.call.tool == kept::KEPT);
                if let Some(program) = self.programs.get_mut(&id) {
                    program.told.insert(n);
                    if let Some(tell) = &program.tell {
                        // Refused only by a program that has ended.
                        let _ = tell.send((n, settled.outcome.clone(), kept));
                    }
                }
            }
            let Some(ended) = self.programs.get(&id).and_then(|p| p.ended.clone()) else {
                continue;
            };
            let left: Vec<Fact> = (record.calls.iter())
                .filter(|c| (state.call(**c)).is_some_and(|c| c.settled.is_none() && !c.abandoned))
                .map(|c| Fact::Call(*c, CallEvent::Abandon))
                .collect();
            if !left.is_empty() {
                let left = Batch {
                    values: Vec::new(),
                    facts: left,
                };
                self.attempt(Todo::Settle(id), |brain| brain.append(left));
            } else if (record.calls.iter())
                .all(|c| state.call(*c).is_some_and(|c| c.settled.is_some()))
            {
                self.attempt(Todo::Settle(id), |brain| {
                    brain.settle_program(id, record, &ended)
                });
            }
        }
    }

    fn start_program(&mut self, id: CallId, record: &CallRecord) {
        let (tell, told) = mpsc::channel();
        let mut running = Running {
            tell: Some(tell),
            stop: Arc::new(AtomicBool::new(false)),
            asked: 0,
            told: BTreeSet::new(),
            refused: None,
            ended: None,
        };
        match run::program(&self.arguments(record.call.input)) {
            Err(why) => running.ended = Some(Ended::failed(why)),
            Ok(source) => {
                let routes = record.routes.iter().flat_map(|b| &b.routes);
                let tools: BTreeSet<&str> = routes.map(|r| r.declared()).collect();
                let tools: Vec<String> = tools.into_iter().map(str::to_owned).collect();
                let (events, stop) = (self.events.clone(), running.stop.clone());
                let db = self.decider.storage().path().to_owned();
                thread::spawn(move || {
                    crate::yield_this_thread();
                    let say = |said| {
                        let _ = events.send(Event::Program(id, said));
                    };
                    let run = || drive(&source, &tools, &db, stop, told, say);
                    if panic::catch_unwind(AssertUnwindSafe(run)).is_err() {
                        say(Said::Ended(Ended::failed(
                            "the harness broke on it, a bug in it",
                        )));
                    }
                });
            }
        }
        self.programs.insert(id, running);
    }

    /// What a program's thread said: calls to make, unless the record has
    /// them, or its end.
    pub(crate) fn program_said(&mut self, id: CallId, said: Said) {
        let made = self.state().call(id).map_or(0, |r| r.calls.len());
        let Some(program) = self.programs.get_mut(&id).filter(|p| p.ended.is_none()) else {
            return;
        };
        match said {
            Said::Ended(mut ended) => {
                if let Some(why) = program.refused.take() {
                    ended.value = Err(why);
                }
                // One that was stopped may not have caught up.
                if program.tell.is_some() && program.asked < made && ended.value.is_ok() {
                    ended.value = Err(format!(
                        "run again after a restart, it made {} calls, where it had made {made}",
                        program.asked
                    ));
                }
                program.ended = Some(ended);
            }
            Said::Asked(asked) => {
                let first = program.asked;
                program.asked += asked.len();
                if program.tell.is_none() {
                    return;
                }
                if let Err(why) = self.make_calls(id, first, asked)
                    && let Some(program) = self.programs.get_mut(&id)
                {
                    program.refused = Some(why);
                    program.stop();
                }
            }
        }
    }

    /// The calls a program asks for, the first its `first`th: made, in one
    /// record, or the ones the record holds already.
    fn make_calls(&mut self, run: CallId, first: usize, asked: Vec<Asked>) -> Result<(), String> {
        let state = self.state();
        let record = state.call(run).ok_or("the record has lost it")?;
        let task = (record.call.caller.task()).ok_or("only an agent runs a program")?;
        let at = self.decider.next();
        let mut batch = Batch::default();
        for (n, Asked { tool, input }) in (first..).zip(asked) {
            let (keeps, texts) = match tool == kept::KEEP {
                true => Some(Kept::of(&input)).unzip(),
                false => (None, None),
            };
            let input: Bytes =
                (keeps.as_ref()).map_or_else(|| input.to_string().into(), Kept::bytes);
            // One it had made runs what the record says it ran, whatever this
            // build takes its `path` for.
            if let Some(made) = record.calls.get(n).and_then(|c| state.call(*c)) {
                let ran = made.call.tool.as_str();
                // Nor however this build writes a value it kept. Where a
                // secret was taken out of what it was told, it asks with the
                // mask, as the record now has what it asked.
                let same = made.call.input == input.id() || {
                    let had = self.value(made.call.input);
                    had == input.0 || keeps.is_some_and(|k| k.alike(&Kept::read(&had)))
                };
                if ![ran, open::whole(ran)].contains(&tool.as_str()) || !same {
                    return Err(format!(
                        "run again after a restart, its call {} is `{tool}` {}, where it had been `{}` {}",
                        n + 1,
                        String::from_utf8_lossy(&input.0),
                        made.call.tool,
                        String::from_utf8_lossy(&self.value(made.call.input)),
                    ));
                }
                continue;
            }
            let routes = record.routes.as_ref().ok_or("it can call no tool")?;
            let named = tool;
            let tool = open::runs(routes, &named, &input.0);
            if routes.limb(&tool).is_none() {
                return Err(open::unrouted(routes, &named, &input.0));
            }
            if let Some(nth) = n.checked_sub(run::CALLS) {
                let made = record.calls.get(nth).and_then(|c| state.call(*c));
                if made.is_none_or(|c| now().0 - c.made.at.0 < run::CALLS_WITHIN) {
                    return Err(format!(
                        "a program may make {} calls in an hour, and these would be more",
                        run::CALLS
                    ));
                }
            }
            let call = Call {
                caller: Caller::Program { task, run },
                tool,
                input: input.id(),
                expects: Vec::new(),
            };
            let id = CallId(at.event(batch.facts.len() as u32));
            batch.values.push(input);
            batch.values.extend(texts.into_iter().flatten());
            batch.facts.push(Fact::Call(id, CallEvent::Made(call)));
        }
        if batch.facts.is_empty() {
            return Ok(());
        }
        self.say(batch)
            .map_err(|why| format!("its calls were refused: {why}"))
    }

    /// The words of the program's calls that are always shown, each once: of
    /// all its `keep`s, one line, under the last.
    fn program_did(&self, record: &CallRecord, ended: &Ended) -> Vec<shown::Did> {
        let mut told = ended.printed.join("\n");
        match &ended.value {
            Ok(Value::String(text)) | Err(text) => told.push_str(text),
            Ok(_) => {}
        }
        let words = |routed: &str| {
            let routes = record.routes.iter().flat_map(|b| &b.routes);
            (routes.filter(|r| r.tool == routed)).find_map(|r| r.shown.clone())
        };
        let calls = || (record.calls.iter()).filter_map(|c| Some((*c, self.state().call(*c)?)));
        let keeps = calls().filter(|(_, c)| kept(c));
        let last = keeps.clone().last().map(|(id, _)| id);
        calls()
            .filter_map(|(call, c)| {
                let first = words(&c.call.tool)?;
                let settled = c.settled.as_ref()?;
                c.dispatched?;
                let (failed, said) = match &settled.outcome {
                    Outcome::Completed(_) if kept(c) => {
                        let read = |v: ValueId| Kept::read(&self.value(v));
                        let had = |c: &CallRecord| match c.outcome() {
                            Some(Outcome::Completed(o)) => o.value.map(read).unwrap_or_default(),
                            _ => Kept::default(),
                        };
                        let keeps = keeps.clone().map(|(_, c)| (had(c), read(c.call.input)));
                        (false, (last == Some(call)).then(|| kept::did(keeps))?)
                    }
                    Outcome::Completed(o) => (false, run::text(&self.value(o.model))),
                    other => match run::settled(other, &|v| self.value(v)) {
                        Ok(_) => return None,
                        Err((why, _)) => (true, why),
                    },
                };
                if said.is_empty() || told.contains(&said) {
                    return None;
                }
                Some(shown::Did {
                    call,
                    failed,
                    first,
                    said: match failed {
                        true => format!("{}: {said}", self.asked(&c.call)),
                        false => said,
                    },
                })
            })
            .collect()
    }

    /// The pictures its calls showed.
    fn program_pictures(&self, record: &CallRecord) -> Vec<(CallId, Value)> {
        let calls = (record.calls.iter()).filter_map(|c| Some((*c, self.state().call(*c)?)));
        calls
            .filter_map(|(call, c)| match &c.settled.as_ref()?.outcome {
                Outcome::Completed(o) => serde_json::from_slice(&self.value(o.model))
                    .ok()
                    .map(|blocks: Vec<Value>| (call, blocks)),
                _ => None,
            })
            .flat_map(|(call, blocks)| blocks.into_iter().map(move |b| (call, b)))
            .filter(|(_, block)| block["type"] == "image")
            .collect()
    }

    /// A call as its program made it, cut short.
    fn asked(&self, call: &Call) -> String {
        let input = String::from_utf8_lossy(&self.value(call.input)).into_owned();
        let input: String = input.chars().take(120).collect();
        format!("{} {input}", open::named(call, &|v| self.value(v)))
    }

    /// A line for each call a program made that `did` doesn't tell of.
    fn program_ran(&self, record: &CallRecord, did: &[shown::Did]) -> Vec<String> {
        let calls = (record.calls.iter()).filter_map(|c| Some((*c, self.state().call(*c)?)));
        let mut ran: Vec<String> = calls
            .enumerate()
            .filter(|(_, (id, c))| !kept(c) && did.iter().all(|d| d.call != *id))
            .map(|(n, (_, c))| {
                let how = match c.settled.as_ref().map(|s| &s.outcome) {
                    None => "still running",
                    Some(Outcome::Completed(_)) => "done",
                    Some(Outcome::Failed(_)) => "failed",
                    Some(Outcome::Refused { .. }) => "not done",
                    Some(Outcome::Interrupted { .. }) if c.dispatched.is_none() => "never started",
                    Some(Outcome::Interrupted { .. }) => "stopped",
                    Some(Outcome::Unknown) => "cut off, so it may have run",
                };
                format!("{}. {}: {how}", n + 1, self.asked(&c.call))
            })
            .collect();
        if !did.is_empty() {
            let more = record.calls.len() - ran.len();
            ran.push(format!("and {more} more, told of below"));
        }
        ran
    }

    /// Settle a run whose program has ended and whose calls all have.
    fn settle_program(&mut self, id: CallId, record: &CallRecord, ended: &Ended) -> Acted {
        let (mut batch, output) = self.program_output(id, record, ended);
        let outcome = match ended.value {
            Ok(_) => Outcome::Completed(output),
            Err(_) => Outcome::Failed(output),
        };
        batch
            .facts
            .push(Fact::Call(id, CallEvent::Settled(outcome)));
        self.append(batch)
    }

    /// Settle a run that was stopped, its calls all gone, once its thread
    /// has said what it had printed.
    pub(crate) fn stopped_program(&mut self, id: CallId) -> Acted {
        let ended = match self.programs.get_mut(&id) {
            None => Ended::failed("it was stopped"),
            Some(program) => {
                program.stop();
                match &program.ended {
                    None => return Ok(()),
                    Some(ended) => ended.clone(),
                }
            }
        };
        let record = self.state().call(id).expect("a run to stop").clone();
        let (mut batch, output) = self.program_output(id, &record, &ended);
        let partial = Some(output);
        batch.facts.push(Fact::Call(
            id,
            CallEvent::Settled(Outcome::Interrupted { partial }),
        ));
        self.append(batch)
    }

    /// What a program's end says to its agent, which has seen what its
    /// calls made of anything it knew: they were its own.
    fn program_output(&self, id: CallId, record: &CallRecord, ended: &Ended) -> (Batch, Output) {
        let did = self.program_did(record, ended);
        let ran = self.program_ran(record, &did);
        let (mut view, mut whole) = run::said(id, &ended.value, &ended.printed, &ran);
        let (shown, all) = shown::did(id, &did);
        if !did.is_empty() {
            let words = |did: &str| format!("\n\nWhat its calls did:{did}");
            if shown != all || whole.is_some() {
                let said = whole.unwrap_or_else(|| view.clone());
                whole = Some(said + &words(&all));
            }
            view.push_str(&words(&shown));
            if let Some(calls) = view.strip_prefix(run::NOTHING) {
                view = calls.trim_start().to_owned();
            }
        }
        let mut content = vec![render::text(&view)];
        content.extend(shown::pictures(&self.program_pictures(record)));
        let model = render::blocks(&content);
        let whole = whole.map(run::kept);
        // A tab one of them sent elsewhere is where that call left it.
        let saw = |resource: &ResourceKey, now: Version| {
            let calls = record.calls.iter().filter_map(|c| self.state().call(*c));
            calls
                .filter_map(|c| c.outcome())
                .any(|outcome| match outcome {
                    Outcome::Completed(o) => {
                        (o.observes.iter()).any(|o| o.resource == *resource && o.version == now)
                    }
                    _ => false,
                })
        };
        let task = (record.call.caller.task()).and_then(|t| self.state().task(t));
        let observes = (task.into_iter())
            .flat_map(|t| self.state().stale(t))
            .filter(|s| {
                s.by.is_some_and(|by| record.calls.contains(&by)) || saw(&s.resource, s.now)
            })
            .map(|s| Observation {
                resource: s.resource,
                version: s.now,
            })
            .collect();
        let output = Output {
            model: model.id(),
            full: whole.as_ref().map(Bytes::id),
            value: None,
            observes,
        };
        let batch = Batch {
            values: [Some(model), whole].into_iter().flatten().collect(),
            facts: Vec::new(),
        };
        (batch, output)
    }
}
