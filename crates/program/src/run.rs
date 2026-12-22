//! The `run` tool: a JavaScript program that calls the agent's other tools.
//! What each call it makes is and how it is routed is the core's
//! ([`harness_core::call::Caller::Program`]); how it runs is
//! `harness_script::program`; the brain drives one from its record.

pub use harness_core::call::RUN;
use harness_core::call::{Outcome, Output};
use harness_core::limb::{Audience, TEXT, Tool};
use serde_json::{Value, json};

use crate::meta::background_field;
use crate::render::Values;

/// How many calls one program may make.
pub const CALLS: usize = 1000;

/// How much of what it says its context is shown, in bytes.
const SHOWN: usize = 16 << 10;

/// The tool, for a context that has `tools`: those that say what they
/// [return](Tool::returns) are its programs' functions.
pub fn tool<'a>(tools: impl Iterator<Item = &'a Tool>) -> Tool {
    let (mut data, mut texts) = (String::new(), Vec::new());
    for tool in tools {
        match tool.returns.as_deref() {
            None => {}
            Some(TEXT) => texts.push(format!("`{}`", tool.name)),
            Some(returns) => data.push_str(&format!("\n- `{}`: {returns}.", tool.name)),
        }
    }
    if !texts.is_empty() {
        data.push_str(&format!("\n- {}: text.", texts.join(", ")));
    }
    let description = format!(
        "Run a JavaScript program that calls your other tools as functions: one response in place of many. Reach for it \
when you can already say what your next calls are: the same thing over several files or directories, steps that each \
need only the last one's result, or a lot of output of which you need a little. Only what the program returns or \
prints comes back to you.\n\n\
Each function takes its tool's arguments as one object, without `summary` or `background`, and is awaited: \
`const text = await read({{ path }})`. Calls you start together, as with `Promise.all`, run at the same time. \
They give:{data}\n\n\
A call that fails throws, and what the program doesn't catch ends it, stops its other calls and tells you what had run. \
It has nothing but these functions and the language: no modules, timers or clock. It survives a restart of the harness, \
so in `background` it can wait for days."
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

/// What a program's end says to its context, and all of it when that is a
/// cut of it. `ran` is a line for each call it made, told when it failed.
pub fn said(
    ended: &Result<Value, String>,
    printed: &[String],
    ran: &[String],
) -> (String, Option<String>) {
    let mut said = printed.join("\n");
    if !said.is_empty() {
        said.push('\n');
    }
    match ended {
        Ok(Value::Null) if !said.is_empty() => {}
        Ok(Value::Null) => {
            said.push_str("(it returned nothing and printed nothing: `return` what you want back)")
        }
        Ok(Value::String(text)) => said.push_str(text),
        Ok(value) => said.push_str(&value.to_string()),
        Err(why) => {
            said.push_str(&format!("The program ended: {why}\n"));
            match ran.is_empty() {
                true => said.push_str("It had made no call."),
                false => said.push_str(&format!("What it had run:\n{}", ran.join("\n"))),
            }
        }
    }
    if said.len() <= SHOWN {
        return (said, None);
    }
    let cut = (0..=SHOWN)
        .rev()
        .find(|i| said.is_char_boundary(*i))
        .unwrap_or(0);
    let view = format!(
        "{}\n[cut to fit: the first {cut} of {} bytes. Return or print less.]",
        &said[..cut],
        said.len()
    );
    (view, Some(said))
}
