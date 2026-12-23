//! The scripted model: a model this client serves itself, with no call to
//! the provider and no cost, for exercising the harness. It is chosen like
//! any model, by its id [`SCRIPTED`], and answers in the provider's own
//! wire format, so everything after the socket runs as it does for a real
//! response: the status, the event stream, the assembly, the ending.
//!
//! A request that breaks a rule the API is known to enforce
//! ([`crate::contract`]) is refused as the API refuses it, a 400 in its
//! words, whatever the script says.
//!
//! Its reply is a function of the request. The script is the words of the
//! latest user message that has any of someone's words, not the harness's
//! (which start `[harness]`): each line starting with a verb is one
//! response, taken in turn, one for each assistant message since. Other
//! lines are ignored, so a mandate can carry one. In a context that opens
//! with what the agent carried, its note is the script. The harness's notices in
//! the message a response answers (`[harness] Changed since you last saw
//! them: a.txt.`) leave the script where it is; the response opens with a
//! text block quoting them, so a test sees each arrive.
//!
//! ```text
//! say TEXT              a reply (`\n` is a line break); the turn ends.
//!                       With no TEXT, nothing is said, nor the notices
//!                       quoted: `think "TEXT" say` is a thought alone
//! tool NAME [JSON]      a tool use, with that input (`{}` if none); more
//!                       `tool NAME JSON` after it are in the same response
//! long N                a reply of N lines
//! markdown N            a reply of N blocks of Markdown, a line at a
//!                       time: a heading, a paragraph, a list, code and a
//!                       quote in turn
//! vary TEXT             TEXT and which time this request was asked, so a
//!                       retry gives other words; the turn ends
//! error STATUS [TEXT]   the request is refused with that HTTP status
//! limit SECONDS         the plan's limit, reset in SECONDS
//! fail [TEXT]           the stream starts, then breaks with an error event
//! drop                  the stream starts, then ends early
//! cut NAME [TEXT]       a tool use whose input stops at TEXT, not yet
//!                       JSON, as the output limit cuts it (`max_tokens`)
//! full [TEXT]           TEXT, then the context is full: the model stops
//!                       because no more fits its window
//! garble                a stream this client cannot read: a delta of a
//!                       type it does not know
//! ```
//!
//! A verb may follow `slow MS` (MS before each streamed piece),
//! `flaky STATUS` (the first time this client sees the request, it is
//! refused with STATUS; a retry gets the step; `flaky STATUSxN`, the first
//! N times; `flaky drop`, `flaky limit:3` and so on, that verb in place of a
//! refusal) and `think "TEXT"` (the
//! response opens with a thinking block of TEXT, a JSON string), and
//! `text "TEXT"` (then a text block of TEXT, as a reply that also uses a
//! tool says something first):
//! `flaky 529 slow 200 think "Greeting." say hi`.
//! `used FIVE/WEEK` reports the plan's 5-hour and weekly windows that
//! full, in percent, each resetting in a minute, as a real response's
//! headers do: `used 61/30 say hi`.
//! `refuse CATEGORY` (`-` for none) has the safety filter stop the response at its end,
//! whatever it is: `refuse cyber tool bash {"command": "ls"}`. The lines
//! after a line `after a stop` are the script from the harness's next word
//! of such a stop on, and after another, from the one after that.
//! A line `over` ends the script: a fork's mandate is followed by the words
//! its agent was last given, which are not its own.
//! Text without a verb is echoed. Once the script is used up, the reply
//! quotes the tool results it was sent, and the turn ends.

use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Cursor, Read};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use harness_runtime::{Cancel, Cancelled, Waiter};
use serde_json::{Value, json};

use crate::Model;
use crate::contract::refusal;
use harness_http::{Body, Response};

/// The scripted model's id: what a role file, a tuning or `--model` names.
pub const SCRIPTED: &str = "scripted";

/// The scripted model, as a face lists it.
pub fn scripted() -> Model {
    Model {
        id: SCRIPTED.into(),
        name: "Scripted (no cost)".into(),
    }
}

/// The verbs a script line may start with.
const VERBS: [&str; 12] = [
    "say", "tool", "long", "markdown", "vary", "error", "limit", "fail", "drop", "cut", "garble",
    "full",
];

/// How much of each tool result a used-up script's reply quotes.
const QUOTED: usize = 4000;

/// The response to the request `body`. `seen` counts the times this
/// client has been asked each request, by its messages without their cache
/// breakpoints, which are placed anew on each send.
pub(crate) fn respond(body: &[u8], cancel: &Cancel, seen: &Mutex<HashMap<u64, u32>>) -> Response {
    let request: Value = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(e) => return refused(400, &format!("the request is not JSON: {e}")),
    };
    if let Some(why) = refusal(&request) {
        return refused_by_contract(&why);
    }
    // Asked for no answer, only to read what is cached: that is all of it.
    if request["max_tokens"] == 0 {
        let usage = json!({
            "input_tokens": 0,
            "output_tokens": 0,
            "cache_read_input_tokens": body.len().div_ceil(4),
        });
        let said = json!({ "content": [], "stop_reason": "max_tokens", "usage": usage });
        return Response {
            status: 200,
            headers: vec![("content-type".into(), "application/json".into())],
            body: Body::Local(Box::new(Cursor::new(said.to_string().into_bytes()))),
        };
    }
    let messages = request["messages"].as_array().cloned().unwrap_or_default();
    let asked = {
        let mut hasher = DefaultHasher::new();
        let mut bare = Value::Array(messages.clone());
        strip_breakpoints(&mut bare);
        bare.to_string().hash(&mut hasher);
        let mut seen = seen.lock().unwrap_or_else(|e| e.into_inner());
        let n = seen.entry(hasher.finish()).or_default();
        *n += 1;
        *n
    };
    let mut step = step(&messages);
    if let Some((what, times)) = &step.flaky
        && asked <= *times
    {
        match what.parse() {
            Ok(status) => {
                return refused(status, &format!("flaky: refused {asked} of {times} times"));
            }
            Err(_) => step.act = what.replace(':', " "),
        }
    }
    let (verb, rest) = step.act.split_once(' ').unwrap_or((&step.act, ""));
    let rest = rest.trim();
    let mut events = Events::new(body.len());
    events.refused = step.refused;
    if let Some(thought) = &step.thought {
        events.thinking_block(thought);
    }
    if let Some(text) = &step.text {
        events.text_block(text, " ");
    }
    // A `say` with nothing to say is a response of its thought alone, as a
    // model that thinks and then ends its turn sends.
    let silent = verb == "say" && rest.is_empty();
    if let Some(last) = messages.last().filter(|_| !silent) {
        let notices = notices(last);
        if !notices.is_empty() {
            let noted = format!("(scripted) Noted: {}\n\n", notices.join("\n"));
            events.text_block(&noted, " ");
        }
    }
    match verb {
        "say" if silent => events.end("end_turn"),
        "say" => events.text(&rest.replace("\\n", "\n"), " ", "end_turn"),
        "vary" => events.text(&format!("{rest} (try {asked})"), " ", "end_turn"),
        "tool" => match uses(rest) {
            Ok(uses) => events.tools(&uses, messages.len()),
            Err(name) => {
                return refused(
                    400,
                    &format!("scripted: the input of `tool {name}` is not JSON"),
                );
            }
        },
        "long" => {
            let n: usize = rest.parse().unwrap_or(100);
            let lines: Vec<String> = (1..=n)
                .map(|i| format!("Line {i} of {n} of a long scripted reply.\n"))
                .collect();
            events.text(&lines.concat(), "\n", "end_turn");
        }
        "markdown" => {
            let n: usize = rest.parse().unwrap_or(20);
            let blocks: Vec<String> = (1..=n)
                .map(|i| match i % 5 {
                    1 => format!("## Part {i} of {n}\n"),
                    2 => format!("Block {i} of {n} is a paragraph,\nwritten over\nthree lines.\n"),
                    3 => format!("- block {i}, a list\n- of three\n- items\n"),
                    4 => format!("```\nblock {i}: code\nof three\nlines\n```\n"),
                    _ => format!("> Block {i} of {n},\n> a quote.\n"),
                })
                .collect();
            events.text(&blocks.join("\n"), "\n", "end_turn");
        }
        "error" => {
            let (status, text) = rest.split_once(' ').unwrap_or((rest, "scripted error"));
            return refused(status.parse().unwrap_or(500), text);
        }
        "limit" => {
            let reset = now_s() + rest.parse::<i64>().unwrap_or(60);
            let mut response = refused(429, "scripted: the plan's limit");
            response.headers.extend([
                (
                    "anthropic-ratelimit-unified-status".into(),
                    "rejected".into(),
                ),
                (
                    "anthropic-ratelimit-unified-reset".into(),
                    reset.to_string(),
                ),
            ]);
            return response;
        }
        "fail" => {
            events.text_block("Starting a scripted reply that will fail. ", " ");
            let text = if rest.is_empty() {
                "scripted failure"
            } else {
                rest
            };
            events.push(
                "error",
                json!({"type": "error", "error": {"type": "api_error", "message": text}}),
            );
        }
        "drop" => events.text_block("Starting a scripted reply that will stop early. ", " "),
        "cut" => {
            let (name, input) = rest.split_once(' ').unwrap_or((rest, ""));
            events.tool(name, input, messages.len());
            events.end("max_tokens");
        }
        "full" => events.text(rest, " ", "model_context_window_exceeded"),
        "garble" => {
            events.block(
                json!({"type": "text", "text": ""}),
                [json!({"type": "scripted_delta"})],
            );
            events.end("end_turn");
        }
        _ => events.text(&step.act, " ", "end_turn"),
    }
    let mut headers = vec![("content-type".into(), "text/event-stream".into())];
    if let Some((five_hour, week)) = step.used {
        let reset = (now_s() + 60).to_string();
        for (window, used) in [("5h", five_hour), ("7d", week)] {
            let name = format!("anthropic-ratelimit-unified-{window}");
            headers.push((
                format!("{name}-utilization"),
                (f64::from(used) / 100.0).to_string(),
            ));
            headers.push((format!("{name}-reset"), reset.clone()));
        }
    }
    Response {
        status: 200,
        headers,
        body: Body::Local(Box::new(Stream {
            events: events.queue,
            current: Cursor::new(Vec::new()),
            slow: step.slow,
            cancel: cancel.clone(),
        })),
    }
}

/// One response's worth of the script.
struct Step {
    slow: Duration,
    /// The status to refuse with, or the verb to do, and how many times.
    flaky: Option<(String, u32)>,
    /// How full it reports the plan's 5-hour and weekly windows, in percent.
    used: Option<(u8, u8)>,
    /// The category a safety filter stops it for, `-` for none given.
    refused: Option<String>,
    /// The thinking the response opens with.
    thought: Option<String>,
    /// The text it says before its verb's blocks.
    text: Option<String>,
    /// The verb and what follows it; for a reply with no verb, its text.
    act: String,
}

/// The tool uses of `tool NAME [JSON] [tool NAME JSON]...`, or the name of
/// one whose input is not JSON.
fn uses(mut rest: &str) -> Result<Vec<(String, String)>, String> {
    let mut uses = Vec::new();
    loop {
        let (name, after) = rest.split_once(' ').unwrap_or((rest, ""));
        let after = after.trim_start();
        let (input, tail) = match after {
            "" => ("{}", ""),
            _ => {
                let mut values = serde_json::Deserializer::from_str(after).into_iter::<Value>();
                match values.next() {
                    Some(Ok(_)) => after.split_at(values.byte_offset()),
                    _ => return Err(name.into()),
                }
            }
        };
        uses.push((name.to_string(), input.to_string()));
        match tail.trim() {
            "" => return Ok(uses),
            tail => rest = tail.strip_prefix("tool ").ok_or(name)?.trim_start(),
        }
    }
}

/// The step `messages` are at.
fn step(messages: &[Value]) -> Step {
    let plain = |act: String| Step {
        slow: Duration::ZERO,
        flaky: None,
        used: None,
        refused: None,
        thought: None,
        text: None,
        act,
    };
    let script = messages.iter().enumerate().rev().find_map(|(i, m)| {
        (m["role"] == "user")
            .then(|| script(m))
            .flatten()
            .map(|t| (i, t))
    });
    let Some((at, script)) = script else {
        return plain("say (scripted) There is no user text to answer.".into());
    };
    // The scripts it falls into, and where in the messages each began.
    let stops = |(i, m): (usize, &Value)| {
        let told = |t: &&str| t.starts_with(HARNESS) && t.contains(STOPPED);
        texts(m).iter().any(told).then_some(at + 1 + i)
    };
    let stops: Vec<usize> = (messages[at + 1..].iter().enumerate())
        .filter_map(stops)
        .collect();
    let script = (script.split(AFTER_STOP).nth(stops.len())).unwrap_or_default();
    let done = messages[stops.last().map_or(at, |stop| *stop) + 1..]
        .iter()
        .filter(|m| m["role"] == "assistant")
        .count();
    let own = script.lines().take_while(|line| *line != OVER);
    let steps: Vec<Step> = own.filter_map(parse).collect();
    if steps.is_empty() {
        return plain(format!(
            "say (scripted) You said: {script}\\n\\nStart a line with one of {} to script a reply.",
            VERBS.join(", ")
        ));
    }
    steps.into_iter().nth(done).unwrap_or_else(|| {
        let asked = messages.iter().rfind(|m| m["role"] == "user");
        let results = asked.map(tool_results).unwrap_or_default();
        plain(match results.is_empty() {
            true => "say (scripted) The script is used up.".into(),
            false => {
                format!("say (scripted) The script is used up. The tool results:\\n\\n{results}")
            }
        })
    })
}

/// Remove every `cache_control` from a request's JSON.
fn strip_breakpoints(v: &mut Value) {
    match v {
        Value::Object(o) => {
            o.remove("cache_control");
            o.values_mut().for_each(strip_breakpoints);
        }
        Value::Array(a) => a.iter_mut().for_each(strip_breakpoints),
        _ => {}
    }
}

/// A script line as a step, if it starts with a verb.
fn parse(line: &str) -> Option<Step> {
    let mut step = Step {
        slow: Duration::ZERO,
        flaky: None,
        used: None,
        refused: None,
        thought: None,
        text: None,
        act: String::new(),
    };
    let mut rest = line.trim();
    loop {
        let (word, after) = rest.split_once(' ').unwrap_or((rest, ""));
        match word {
            "slow" | "flaky" | "used" => {
                let (n, after) = after.trim().split_once(' ').unwrap_or((after.trim(), ""));
                match word {
                    "slow" => step.slow = Duration::from_millis(n.parse().ok()?),
                    "used" => {
                        let (five_hour, week) = n.split_once('/')?;
                        step.used = Some((five_hour.parse().ok()?, week.parse().ok()?));
                    }
                    _ => {
                        let (status, times) = n.split_once('x').unwrap_or((n, "1"));
                        step.flaky = Some((status.to_owned(), times.parse().ok()?));
                    }
                }
                rest = after.trim();
            }
            "refuse" => {
                let (category, after) = after.split_once(' ')?;
                step.refused = Some(category.to_owned());
                rest = after.trim();
            }
            "think" | "text" => {
                let after = after.trim_start();
                let mut values = serde_json::Deserializer::from_str(after).into_iter::<String>();
                let said = Some(values.next()?.ok()?);
                match word {
                    "think" => step.thought = said,
                    _ => step.text = said,
                }
                rest = after[values.byte_offset()..].trim();
            }
            verb if VERBS.contains(&verb) => {
                step.act = rest.to_owned();
                return Some(step);
            }
            _ => return None,
        }
    }
}

/// How the harness's own text starts: its notices, and the framing it puts
/// before someone's words (`harness_program::render`).
const HARNESS: &str = "[harness]";

/// A message's text blocks, in order, its content if that is one string.
fn texts(message: &Value) -> Vec<&str> {
    let content = &message["content"];
    match content.as_str() {
        Some(s) => vec![s],
        None => content
            .as_array()
            .into_iter()
            .flatten()
            .filter(|b| b["type"] == "text")
            .filter_map(|b| b["text"].as_str())
            .collect(),
    }
}

/// How the note an agent carried into a new context starts
/// (`harness_program::carry`).
const NOTE: &str = "What you carried:\n\n";

/// How the harness's word of a safety filter's stop reads
/// (`harness_program::filter`).
const STOPPED: &str = "safety filter stopped your last reply";

/// The line that divides a script at such a stop.
const AFTER_STOP: &str = "\nafter a stop\n";

/// The line a script ends at, whatever words follow it.
const OVER: &str = "over";

/// The words in a message that are not the harness's, joined: a script,
/// or `None` if it has none. In a message that opens a compacted context it
/// is the agent's note alone, which says what to do next; the words said
/// again around it have been done.
fn script(message: &Value) -> Option<String> {
    let note = |t: &&str| t.strip_prefix(NOTE).map(str::to_owned);
    if let Some(note) = texts(message).iter().find_map(note) {
        return Some(note);
    }
    let words: Vec<&str> = texts(message)
        .into_iter()
        .filter(|t| !t.starts_with(HARNESS))
        .collect();
    (!words.is_empty()).then(|| words.join("\n"))
}

/// What the harness says in a message that frames no words: its notices,
/// which each response acknowledges, so a test sees them arrive. A
/// harness text followed by words introduces them, and is not one.
fn notices(message: &Value) -> Vec<&str> {
    let texts = texts(message);
    texts
        .iter()
        .enumerate()
        .filter(|(i, t)| {
            t.starts_with(HARNESS) && texts.get(i + 1).is_none_or(|n| n.starts_with(HARNESS))
        })
        .map(|(_, t)| *t)
        .collect()
}

/// The tool results in a message, each quoted up to [`QUOTED`] characters,
/// with `\n` escaped for a `say` line.
fn tool_results(message: &Value) -> String {
    let blocks = message["content"].as_array().cloned().unwrap_or_default();
    let quoted: Vec<String> = blocks
        .iter()
        .filter(|b| b["type"] == "tool_result")
        .map(|b| {
            let content = match &b["content"] {
                Value::String(s) => s.clone(),
                Value::Array(parts) => parts
                    .iter()
                    .filter_map(|p| p["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n"),
                _ => String::new(),
            };
            let cut: String = content.chars().take(QUOTED).collect();
            let error = if b["is_error"] == true {
                " (an error)"
            } else {
                ""
            };
            format!("{}{error}: {cut}", b["tool_use_id"].as_str().unwrap_or("?"))
        })
        .collect();
    quoted.join("\n\n").replace('\n', "\\n")
}

/// A refusal with the provider's error body.
fn refused(status: u16, message: &str) -> Response {
    refusal_of(status, "scripted", message)
}

/// The API's refusal of a request that breaks a rule it enforces
/// ([`crate::contract`]): a 400, in its words.
fn refused_by_contract(message: &str) -> Response {
    refusal_of(400, "invalid_request_error", message)
}

fn refusal_of(status: u16, kind: &str, message: &str) -> Response {
    let body = json!({"type": "error", "error": {"type": kind, "message": message}});
    Response {
        status,
        headers: vec![("content-type".into(), "application/json".into())],
        body: Body::Local(Box::new(Cursor::new(body.to_string().into_bytes()))),
    }
}

/// A response's server-sent events, each whole, with how many content
/// blocks and characters of output they hold so far.
struct Events {
    queue: VecDeque<Vec<u8>>,
    blocks: usize,
    output: usize,
    /// [`Step::refused`].
    refused: Option<String>,
}

impl Events {
    fn new(request: usize) -> Events {
        let mut events = Events {
            queue: VecDeque::new(),
            blocks: 0,
            output: 0,
            refused: None,
        };
        let usage = json!({
            "input_tokens": request.div_ceil(4),
            "output_tokens": 0,
            "cache_read_input_tokens": 0,
            "cache_creation_input_tokens": 0,
        });
        events.push(
            "message_start",
            json!({"type": "message_start", "message": {
                "id": "msg_scripted", "type": "message", "role": "assistant",
                "model": SCRIPTED, "content": [], "stop_reason": null, "usage": usage,
            }}),
        );
        events
    }

    fn push(&mut self, name: &str, data: Value) {
        self.queue
            .push_back(format!("event: {name}\ndata: {data}\n\n").into_bytes());
    }

    /// A block: started with `block`, then each of `deltas`, then stopped.
    fn block(&mut self, block: Value, deltas: impl IntoIterator<Item = Value>) {
        let index = self.blocks;
        self.blocks += 1;
        self.push(
            "content_block_start",
            json!({"type": "content_block_start", "index": index, "content_block": block}),
        );
        for delta in deltas {
            self.push(
                "content_block_delta",
                json!({"type": "content_block_delta", "index": index, "delta": delta}),
            );
        }
        self.push(
            "content_block_stop",
            json!({"type": "content_block_stop", "index": index}),
        );
    }

    /// A text block streamed in pieces ending at each `split`.
    fn text_block(&mut self, text: &str, split: &str) {
        self.output += text.len();
        let pieces = text
            .split_inclusive(split)
            .map(|piece| json!({"type": "text_delta", "text": piece}));
        self.block(json!({"type": "text", "text": ""}), pieces);
    }

    /// A thinking block streamed a sentence at a time, then signed.
    fn thinking_block(&mut self, text: &str) {
        self.output += text.len();
        let pieces = text
            .split_inclusive(". ")
            .map(|piece| json!({"type": "thinking_delta", "thinking": piece}))
            .chain([json!({"type": "signature_delta", "signature": "scripted"})]);
        self.block(json!({"type": "thinking", "thinking": ""}), pieces);
    }

    /// A whole reply ending in a text block.
    fn text(&mut self, text: &str, split: &str, stop: &str) {
        self.text_block(text, split);
        self.end(stop);
    }

    /// A whole reply ending in tool uses, each id unique in its
    /// conversation of `n` messages.
    fn tools(&mut self, uses: &[(String, String)], n: usize) {
        for (name, input) in uses {
            self.tool(name, input, n);
        }
        self.end("tool_use");
    }

    /// One tool use, its id unique in its conversation of `n` messages.
    fn tool(&mut self, name: &str, input: &str, n: usize) {
        self.output += name.len() + input.len();
        let id = format!("toolu_scripted_{n}_{}", self.blocks);
        self.block(
            json!({"type": "tool_use", "id": id, "name": name, "input": {}}),
            [json!({"type": "input_json_delta", "partial_json": input})],
        );
    }

    fn end(&mut self, stop: &str) {
        let output = self.output.div_ceil(4);
        let mut delta = json!({"stop_reason": stop, "stop_sequence": null});
        if let Some(category) = &self.refused {
            let given = category != "-";
            delta["stop_reason"] = "refusal".into();
            delta["stop_details"] = json!({
                "type": "refusal",
                "category": given.then_some(category),
                "explanation": given.then_some("A scripted stop."),
            });
        }
        self.push(
            "message_delta",
            json!({"type": "message_delta", "delta": delta, "usage": {"output_tokens": output}}),
        );
        self.push("message_stop", json!({"type": "message_stop"}));
    }
}

/// The events as a body, each after `slow`, cut when `cancel` is due.
struct Stream {
    events: VecDeque<Vec<u8>>,
    current: Cursor<Vec<u8>>,
    slow: Duration,
    cancel: Cancel,
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            let n = self.current.read(buf)?;
            if n > 0 || buf.is_empty() {
                return Ok(n);
            }
            let Some(next) = self.events.pop_front() else {
                return Ok(0);
            };
            self.pause()?;
            self.current = Cursor::new(next);
        }
    }
}

impl Stream {
    /// Wait `slow`, or until the cancel is due.
    fn pause(&self) -> io::Result<()> {
        let until = Instant::now() + self.slow;
        let mut waiter: Option<Waiter> = None;
        loop {
            if self.cancel.is_due() {
                return Err(Cancelled::error());
            }
            if Instant::now() >= until {
                return Ok(());
            }
            let waiter = match &mut waiter {
                Some(w) => w,
                None => waiter.insert(self.cancel.waiter()?),
            };
            let deadline = self.cancel.deadline().map_or(until, |d| d.min(until));
            waiter.wait(&[], Some(deadline))?;
        }
    }
}

fn now_s() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}
