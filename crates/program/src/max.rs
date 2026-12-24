//! The `max` tool set, which the brain offers to a task facing Max
//! ([`State::faces_max`]) on top of its role's sets: the tools that reach
//! him, and the instructions for talking with him.
//!
//! Its tools are the page tools ([`crate::page`]), with the guide to
//! writing a page, and `done` and `abandon`, with which the agent ends its
//! work when he says so ([`TaskEvent::Close`], [`Drain::Abandon`]).

use harness_core::call::Caller;
use harness_core::id::{Digest, LimbId, ValueId};
use harness_core::limb::{Audience, Instruction, Tool, ToolSet};
use harness_core::resource::{Observation, ResourceKey, Version};
use harness_core::state::State;
use harness_core::task::{Abandoner, Drain, Scope, Task, TaskEvent};
use serde_json::{Value, json};

use crate::meta;

pub use harness_core::limb::MAX as SET;

/// How a task facing Max talks with him.
const FACING: &str = "This chat is Max's. End your turn when you have answered him or need something only he knows. \
Ending your turn gives him the move, and what still runs keeps running; \
your work is done when he says so, not when you think it is. A fork of you continues this context, but its own turn \
ends its own work.\n\n\
He often watches you work, so talk to him as you go. Open with a line echoing what you take him to want, so he \
catches a misreading before you spend anything on it, and beside your first calls name the chat for it: \
`write` `settings:name`. When you move to a new step, say in a sentence what you're \
doing next. That's for him to follow along, not a report: keep it short.";

/// How to write a page for Max and show it to him.
const GUIDE: &str = include_str!("page-guide.md");

/// The tool with which the agent marks its work done on Max's word.
pub const DONE: &str = "done";
/// The tool with which the agent abandons its work on Max's word.
pub const ABANDON: &str = "abandon";

/// How long an abandon on his word gives the work to stop: the same as his
/// own from the map.
const ABANDON_WITHIN: u64 = 120_000;

/// What `done` and `abandon` add to the instructions.
const ENDS: &str = "Whether this work is done or abandoned is Max's word, never your judgement. When he tells you \
it is done, call `done`; when he tells you to abandon it, call `abandon`. Each names his words that said so, by their \
label (`max:…`), and is refused unless he said them to you here. Never call either without his say-so. `done` makes \
this turn your last, its last message your result, and it is refused while work you own still runs. `abandon` stops \
you and everything you started, and gives you one turn to tidy up.";

/// The `max` set the brain `limb` gives a root facing Max.
pub fn set(limb: LimbId) -> ToolSet {
    let mut said = format!("{FACING}\n\n{GUIDE}");
    said.push_str("\n\n");
    said.push_str(ENDS);
    let mut tools = crate::page::tools();
    tools.push(end_tool(
        DONE,
        "Mark this work done, as Max said: this turn is your last.",
    ));
    tools.push(end_tool(
        ABANDON,
        "Abandon this work and everything you started, as Max said.",
    ));
    ToolSet {
        sight: Default::default(),
        name: SET.into(),
        instructions: vec![Instruction {
            with: None,
            fault: false,
            observes: Observation {
                resource: ResourceKey::Limb {
                    limb,
                    kind: "instructions".into(),
                    name: SET.into(),
                },
                version: Version::Is(Digest::of(said.as_bytes())),
            },
            text: said,
        }],
        tools,
    }
}

fn end_tool(name: &str, description: &str) -> Tool {
    let definition = json!({
        "name": name,
        "description": description,
        "input_schema": {
            "type": "object",
            "properties": {
                "said": { "type": "string", "description": "The label (`max:…`) of Max's words saying so." }
            },
            "required": ["said"],
            "additionalProperties": false
        }
    });
    Tool {
        name: name.into(),
        definition: definition.to_string(),
        audience: Audience::Agent,
        held: false,
        returns: None,
        shown: None,
    }
}

/// Max's words that `label` names, if he said them to `task` and it has read
/// them.
pub(crate) fn his(state: &State, task: &Task, label: &str) -> Result<ValueId, String> {
    let said = meta::quoted(state, task, label)?;
    match state.read_words(task, said) {
        true => Ok(said),
        false => Err(format!(
            "`{label}` is not something Max said to you in this chat"
        )),
    }
}

/// A `done` or `abandon` call's fact on `task`, and what the call says:
/// refused unless the words it names are Max's to this task and read, and a
/// done while work it owns still runs, naming that work.
pub fn end(
    state: &State,
    task: &Task,
    tool: &str,
    input: &[u8],
) -> Result<(TaskEvent, String), String> {
    let value: Value = serde_json::from_slice(input).map_err(|e| format!("invalid input: {e}"))?;
    let [label] = meta::fields(
        &value,
        &format!("`{tool}`"),
        ["said"],
        &[],
        |_| "leave it out",
    )?;
    let said = his(state, task, &label)?;
    if tool == ABANDON {
        let drain = Drain::Abandon {
            by: Abandoner::Max,
            within: ABANDON_WITHIN,
            said: Some(said),
        };
        let says = "Abandoned: you and everything you started are stopping. You get one turn to tidy up next.";
        return Ok((TaskEvent::Drain(drain), says.into()));
    }
    let running: Vec<String> = (task.background.iter())
        .filter_map(|c| {
            let call = &state.call(*c)?.call;
            let name = match &call.caller {
                Caller::Background { name, .. } => name,
                _ => &call.tool,
            };
            Some(format!("`{name}` (`{}`)", c.label()))
        })
        .chain(task.awaited().flat_map(|c| {
            (state.members(Scope::Spawn(c)))
                .filter(|t| !t.is_done())
                .map(|t| format!("`{}`", t.name))
        }))
        .collect();
    if !running.is_empty() {
        return Err(format!(
            "Not done: work you own still runs: {}. `wait` for it, or `stop` it if Max said to, then call `done` again",
            running.join(", ")
        ));
    }
    let says = "Marked done: this turn is your last, and its last message is your result. Write it now: what you \
did, what you learned, and what is left undone.";
    Ok((TaskEvent::Close { said }, says.into()))
}
