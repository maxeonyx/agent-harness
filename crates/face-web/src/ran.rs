//! What a program ran: the calls of a call to [`RUN`], for the page to show
//! under its line.
//!
//! No row says any of it: a program can make a thousand calls in seconds,
//! and every row that said so would be sent for each. The answer to a run
//! that has ended says how many calls it made and how many failed
//! ([`Ran`], in the entry that holds its result). While one runs, the page
//! that shows it reads `/calls/RUN` ([`Face::calls`]), which can wait until
//! there is more to say, and reads the calls themselves, a screenful or so
//! at a time, once Max opens the line. A call's whole input and result are
//! `/call/CALL` ([`Face::call`]), read when he opens that one.

use std::io::{self, Write};
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use harness_core::call::{Outcome, RUN};
use harness_core::id::{CallId, ValueId};
use harness_core::state::{CallRecord, State};
use serde_json::{Value, json};

use crate::http::{self, Body};
use crate::{Face, Source, by_reference, view};

/// How long an answer waits for more to say: under what a proxy lets a
/// request take (Cloudflare's 100 s), and what a page the link has lost
/// leaves waiting.
const HELD: Duration = Duration::from_secs(25);
/// The most calls one answer lists.
const MOST: usize = 100;
/// The most bytes of each field of a call's input its line is sent.
const GLIMPSE: usize = 120;

/// How far a program has got.
#[derive(Clone, serde::Serialize)]
pub(crate) struct Ran {
    id: String,
    made: usize,
    settled: usize,
    failed: usize,
    /// The tool of the newest of its calls that still runs.
    now: Option<String>,
    running: bool,
}

/// How far the program `run` started has got; `None` for any other call.
pub(crate) fn ran(state: &State, run: CallId) -> Option<Ran> {
    let record = state.call(run).filter(|r| r.call.tool == RUN)?;
    let made = || (record.calls.iter()).filter_map(|id| Some((*id, state.call(*id)?)));
    let now = made().rfind(|(_, r)| r.settled.is_none());
    Some(Ran {
        id: run.to_string(),
        made: record.calls.len(),
        settled: made().filter(|(_, r)| r.settled.is_some()).count(),
        failed: made().filter(|(_, r)| how(r) == "failed").count(),
        now: now.and_then(|(id, _)| Some(view::call(state, id)["tool"].as_str()?.to_owned())),
        running: record.settled.is_none(),
    })
}

/// All a call returned, where what its agent was shown is a cut of it: the
/// page reads it (`/value/VALUE`) when Max opens the call's line.
pub(crate) fn whole(state: &State, call: CallId) -> Option<ValueId> {
    state.call(call)?.outcome()?.seen()?.full
}

/// How a call stands, as its line says it.
fn how(record: &CallRecord) -> &'static str {
    match record.outcome() {
        None => "running",
        Some(Outcome::Completed(_)) => "completed",
        Some(Outcome::Interrupted { .. }) => "stopped",
        Some(Outcome::Failed(_) | Outcome::Refused { .. } | Outcome::Unknown) => "failed",
    }
}

impl<S: Source> Face<S> {
    /// `/calls/RUN`: how far the program has got, and with `?from=N&limit=M`
    /// the calls it made from the `N`th on, each as its line shows it: its
    /// tool, a glimpse of its input, how it stands and the agents it
    /// started. With `&seen=MADE.SETTLED`, what the page last heard, it
    /// answers once that is no longer so, or in [`HELD`].
    pub(crate) fn calls(
        &self,
        stream: &mut impl Write,
        at: &str,
        request: &http::Request,
    ) -> io::Result<()> {
        let number = |name| request.query(name).and_then(|n| n.parse::<usize>().ok());
        let (from, limit) = (number("from").unwrap_or(0), number("limit").unwrap_or(0));
        let seen = request.query("seen");
        let Ok(run) = at.parse::<CallId>() else {
            return http::not_found(stream);
        };
        let (wake, woken) = mpsc::channel();
        if seen.is_some() {
            self.bell.listen(wake);
        }
        let until = Instant::now() + HELD;
        let (mut body, calls) = loop {
            {
                let state = self.read();
                let Some(ran) = ran(&state, run) else {
                    drop(state);
                    return http::not_found(stream);
                };
                let news = seen != Some(format!("{}.{}", ran.made, ran.settled).as_str());
                let left = until.saturating_duration_since(Instant::now());
                if news || !ran.running || left.is_zero() || self.closed.load(Ordering::SeqCst) {
                    let made = state.call(run).map_or(&[][..], |r| &r.calls);
                    let calls: Vec<(ValueId, Value)> = (made.iter().skip(from))
                        .take(limit.min(MOST))
                        .filter_map(|id| Some((state.call(*id)?.call.input, line(&state, *id)?)))
                        .collect();
                    break (json!(ran), calls);
                }
            }
            let left = until.saturating_duration_since(Instant::now());
            // However it woke, what the program has done says what to do.
            let _ = woken.recv_timeout(left);
            woken.try_iter().for_each(drop);
        };
        let calls = calls.into_iter().map(|(input, mut line)| {
            line["input"] = self.source.value(input).map(|i| glimpse(&i)).into();
            line
        });
        body["calls"] = calls.collect::<Vec<_>>().into();
        http::respond(
            stream,
            "application/json",
            body.to_string().as_bytes(),
            Body::Output,
        )
    }

    /// `/call/CALL`: a call's whole input, and what it returned, as content
    /// blocks, once it has.
    pub(crate) fn call(&self, stream: &mut impl Write, at: &str) -> io::Result<()> {
        let found = at.parse::<CallId>().ok().and_then(|id| {
            let state = self.read();
            let record = state.call(id)?;
            let seen = record.outcome().and_then(|o| o.seen()).map(|o| o.model);
            Some((record.call.input, seen, line(&state, id)?))
        });
        let Some((input, seen, mut body)) = found else {
            return http::not_found(stream);
        };
        let parsed = |bytes: &[u8]| serde_json::from_slice::<Value>(bytes).ok();
        body["input"] = self.source.value(input).and_then(|i| parsed(&i)).into();
        body["content"] = seen
            .and_then(|v| {
                Some(by_reference(
                    &format!("/picture/{v}"),
                    self.source.value(v)?,
                ))
            })
            .and_then(|content| parsed(content.as_bytes()))
            .into();
        http::respond(
            stream,
            "application/json",
            body.to_string().as_bytes(),
            Body::Output,
        )
    }
}

/// A call as its line shows it, but for its input.
fn line(state: &State, id: CallId) -> Option<Value> {
    let how = how(state.call(id)?);
    let mut call = view::call(state, id);
    Some(json!({
        "id": call["id"].take(),
        "tool": call["tool"].take(),
        "agents": call["children"].take(),
        "how": how,
    }))
}

/// The fields of a call's input that are text, each cut to its first
/// [`GLIMPSE`] bytes.
fn glimpse(input: &[u8]) -> Value {
    let Ok(Value::Object(mut fields)) = serde_json::from_slice(input) else {
        return Value::Null;
    };
    fields.retain(|_, v| v.is_string());
    for field in fields.values_mut() {
        if let Value::String(text) = field {
            text.truncate(text.floor_char_boundary(GLIMPSE));
        }
    }
    Value::Object(fields)
}
