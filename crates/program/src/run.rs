//! The `run` tool: a JavaScript program that calls the agent's other tools.
//! What each call it makes is and how it is routed is the core's
//! ([`harness_core::call::Caller::Program`]); how it runs is
//! `harness_script::program`; the brain drives one from its record.

pub use harness_core::call::RUN;
use harness_core::call::{Outcome, Output};
use harness_core::id::CallId;
use harness_core::limb::{Audience, TEXT, Tool};
use harness_core::role::Declared;
use harness_core::value::Bytes;
use serde_json::{Value, json};

use crate::meta::background_field;
use crate::open::WRITE;
use crate::page::PAGE_WRITE;
use crate::render::Values;

/// How many calls one program may make in any [`CALLS_WITHIN`] ms: one that
/// loops without end is stopped, and one that waits between may go on for
/// days.
pub const CALLS: usize = 1000;
pub const CALLS_WITHIN: i64 = 3_600_000;

/// How much of what it says its context is shown, in bytes.
const SHOWN: usize = 16 << 10;

/// What one that returned and printed nothing says, unless its calls' words
/// follow.
pub const NOTHING: &str = "(it returned nothing and printed nothing: `return` what you want back)";

/// How far back from a cut a line's end is looked for, in bytes.
const LINE: usize = 2 << 10;

/// The longest line a value cut for its context is laid out in, in bytes,
/// where its parts allow.
const WIDTH: usize = 160;

/// How a program changes part of `what` it can write: a way that throws where
/// `replace` would leave the text as it was without a word, change the first
/// of several matches, or expand a `$&`.
fn part(what: &str) -> String {
    format!(
        "To change part of {what}, swap words that are in it once, and write it back whole. This throws if they \
aren't, where `replace` says nothing:\n\
```js\n\
const swap = (text, old, now) => {{ const parts = text.split(old); if (parts.length !== 2) throw Error(`${{parts.length - 1}} matches: ${{old}}`); return parts.join(now); }};\n\
await write({{ path, content: swap(await read({{ path }}), \"the old words\", \"the new\") }});\n\
```\n\n"
    )
}

/// The tool, for a context that has what is `declared`: the tools that say
/// what they [return](Tool::returns) are its programs' functions.
pub fn tool(declared: &[Declared]) -> Tool {
    let (mut data, mut texts, mut act) = (String::new(), Vec::new(), Vec::new());
    let runs = |tool: &str| (declared.iter().flat_map(|d| &d.runs)).any(|(_, t)| t == tool);
    let part = match (runs(WRITE), runs(PAGE_WRITE)) {
        (true, true) => part("a file or your page"),
        (true, false) => part("a file"),
        (false, true) => part("your page"),
        (false, false) => String::new(),
    };
    for tool in declared.iter().map(|d| &d.tool) {
        if tool.shown.is_some() {
            act.push(format!("`{}`", tool.name));
        }
        match tool.returns.as_deref() {
            None => {}
            Some(TEXT) => texts.push(format!("`{}`", tool.name)),
            Some(returns) => data.push_str(&format!("\n- `{}`: {returns}.", tool.name)),
        }
    }
    if !texts.is_empty() {
        data.push_str(&format!("\n- {}: text.", texts.join(", ")));
    }
    let act = match act.is_empty() {
        true => String::new(),
        false => format!(
            "What {} did, and any picture a call showed, follows the program's result, returned or not.\n\n",
            act.join(", ")
        ),
    };
    let description = format!(
        "Run a JavaScript program that calls your other tools as functions: one response in place of many. Reach for it \
when you can already say what your next calls are: the same thing done to many, steps that each \
need only the last one's result, or a lot of output of which you need a little. Only what it returns or prints comes \
back, and past 16 KiB only the two ends, so have it pick out what you need. \
To read files whole, call `read` for each in one response instead.\n\n\
Await each function, with its tool's arguments as one object, without `summary` or `background`: \
`const text = await read({{ path }})`. Calls started together, as with `Promise.all`, run at the same time. \
They give:{data}\n\n\
{part}`keep` saves values and functions for your later programs without showing you them. It sets all that is kept, so \
pass on what you still need: `await keep({{ ...await kept(), swap }})`, and later `const {{ swap }} = await kept()`. A kept \
function can use its arguments, the functions here and what is kept with it. Read a file afresh before you write it.\n\n\
{act}A call that fails throws; uncaught, it ends the program, stops its other calls and says what had run. \
There are no modules, timers or clock. It survives a restart, so in `background` it can wait for days."
    );
    let definition = json!({
        "name": RUN,
        "description": description,
        "input_schema": {
            "type": "object",
            "properties": {
                "program": { "type": "string", "description": "The body of an async function: `return` what you want back, or `console.log` it." },
                "background": background_field()
            },
            "required": ["program"]
        }
    });
    Tool {
        name: RUN.into(),
        definition: definition.to_string(),
        audience: Audience::Agent,
        held: false,
        returns: None,
        shown: None,
    }
}

/// The program a `run` call's input names.
pub fn program(input: &[u8]) -> Result<String, String> {
    let input: Value = serde_json::from_slice(input).map_err(|e| e.to_string())?;
    match &input["program"] {
        Value::String(program) => Ok(program.clone()),
        _ => Err("`program` must be the program's text".into()),
    }
}

/// What a call's outcome is to its program: what it returned as data, or
/// as text where its tool gives no data, or the message and data it throws.
pub fn settled(outcome: &Outcome, values: Values) -> Result<Value, (String, Value)> {
    let data = |output: &Output| match output.value {
        Some(v) => serde_json::from_slice(&values(v)).unwrap_or(Value::Null),
        None => Value::String(text(&values(output.model))),
    };
    let said = |output: &Output| text(&values(output.model));
    match outcome {
        Outcome::Completed(output) => Ok(data(output)),
        Outcome::Failed(output) => Err((said(output), data(output))),
        Outcome::Refused { shown, .. } => Err((
            "Not done: what it acts on has changed since you last saw it.".into(),
            shown.as_ref().map_or(Value::Null, data),
        )),
        Outcome::Interrupted { partial } => Err((
            "Stopped while running.".into(),
            partial.as_ref().map_or(Value::Null, data),
        )),
        Outcome::Unknown => Err((
            "Nobody knows whether it ran: what ran it was cut off.".into(),
            Value::Null,
        )),
    }
}

/// The text of a call's content.
pub fn text(content: &[u8]) -> String {
    let blocks: Value = serde_json::from_slice(content).unwrap_or(Value::Null);
    let texts = (blocks.as_array().into_iter().flatten()).filter_map(|b| b["text"].as_str());
    texts.collect::<Vec<_>>().join("\n")
}

/// What the end of the program of `call` says to its context, and all of
/// it when that is a cut of it. `ran` is a line for each call it made, told
/// when it failed.
pub fn said(
    call: CallId,
    ended: &Result<Value, String>,
    printed: &[String],
    ran: &[String],
) -> (String, Option<String>) {
    let said = whole(ended, printed, ran, Value::to_string);
    if said.len() <= SHOWN {
        return (said, None);
    }
    let said = whole(ended, printed, ran, |value| lines(value, 0));
    (cut(&said, &call.label()), Some(said))
}

/// All that a program's end says, cut to what a value may be.
pub fn kept(mut said: String) -> Bytes {
    if said.len() > Bytes::LIMIT {
        said.truncate(said.floor_char_boundary(Bytes::LIMIT - LINE));
        said.push_str("\n[it said more than the 32 MiB that is kept]");
    }
    said.into()
}

fn whole(
    ended: &Result<Value, String>,
    printed: &[String],
    ran: &[String],
    laid: impl Fn(&Value) -> String,
) -> String {
    let mut said = printed.join("\n");
    if !said.is_empty() {
        said.push('\n');
    }
    match ended {
        Ok(Value::Null) if !said.is_empty() => {}
        Ok(Value::Null) => said.push_str(NOTHING),
        Ok(Value::String(text)) => said.push_str(text),
        Ok(value) => said.push_str(&laid(value)),
        Err(why) => {
            match ran.is_empty() {
                true => said.push_str("It had made no call.\n"),
                false => said.push_str(&format!("What it had run:\n{}\n", ran.join("\n"))),
            }
            // Last, where a cut leaves it.
            said.push_str(&format!("The program ended: {why}"));
        }
    }
    said
}

/// The two ends of `said`, and between them how to open the rest.
fn cut(said: &str, label: &str) -> String {
    let ends = SHOWN / 2;
    let head = said.floor_char_boundary(ends);
    let head = (said[..head].rfind('\n').map(|at| at + 1))
        .filter(|at| head - at <= LINE)
        .unwrap_or(head);
    let tail = said.ceil_char_boundary(said.len() - ends);
    let tail = (said[tail..].find('\n').map(|at| tail + at + 1))
        .filter(|at| at - tail <= LINE)
        .unwrap_or(tail);
    let (left, of) = ((tail - head).div_ceil(1 << 10), said.lines().count());
    let picks = format!(
        "have a program pick out what you need from the text `await read({{ path: \"{label}\" }})` gives it"
    );
    // Inside a line, no `offset` goes on from here.
    let gap = match said[..head].ends_with('\n') {
        true => {
            let line = said[..head].matches('\n').count() + 1;
            format!(
                "[cut to fit: {left} KiB left out here, from line {line} of {of}. It is all in `{label}`: `read` that with \
`offset` {line}, or {picks}.]"
            )
        }
        false => format!(
            "\n[cut to fit: {left} KiB left out here, inside a line. It is all in `{label}`: {picks}.]"
        ),
    };
    format!("{}{gap}\n{}", &said[..head], &said[tail..])
}

/// `value` as JSON, `deep` in another: on one line if it fits, or a line for
/// each of its parts, so that it can be read, cut and picked from by line.
fn lines(value: &Value, deep: usize) -> String {
    let flat = value.to_string();
    let parts: Vec<String> = match value {
        _ if flat.len() <= WIDTH => return flat,
        Value::Array(items) => items.iter().map(|v| lines(v, deep + 1)).collect(),
        Value::Object(fields) => (fields.iter())
            .map(|(k, v)| format!("{}: {}", Value::from(k.as_str()), lines(v, deep + 1)))
            .collect(),
        _ => return flat,
    };
    let (open, close) = if value.is_array() {
        ("[", "]")
    } else {
        ("{", "}")
    };
    let (inner, outer) = ("  ".repeat(deep + 1), "  ".repeat(deep));
    format!(
        "{open}\n{inner}{}\n{outer}{close}",
        parts.join(&format!(",\n{inner}"))
    )
}
