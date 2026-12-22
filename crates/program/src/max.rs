//! The `max` tool set, which the brain offers to a task facing Max
//! ([`State::faces_max`]) on top of its role's sets: the tools that reach
//! him, and the instructions for talking with him.
//!
//! Its tools are the page tools ([`crate::page`]), with the guide to
//! writing a page, and `open_chat`, which opens a user-facing chat for
//! him as background work of its caller: a background call whose scope's
//! one member is that chat. And `done` and `abandon`, with which the agent
//! ends its work when he says so ([`TaskEvent::Close`], [`Drain::Abandon`]).

use harness_core::call::{Call, Caller};
use harness_core::id::{CallId, Digest, LimbId};
use harness_core::limb::{Audience, Instruction, Tool, ToolSet};
use harness_core::resource::{Observation, ResourceKey, Version};
use harness_core::role::Role;
use harness_core::state::State;
use harness_core::task::{Abandoner, Drain, Scope, Task, TaskEvent};
use serde_json::{Value, json};

use crate::meta::{self, How, Member, Spawn};

pub use harness_core::limb::MAX as SET;
pub use harness_core::task::OPEN_CHAT;

/// How a task facing Max talks with him.
const FACING: &str = "This chat is Max's. End your turn when you have answered him or need something only he knows. \
Ending your turn gives him the move, and what still runs keeps running; \
your work is done when he says so, not when you think it is. A fork of you continues this context, but its own turn \
ends its own work.\n\n\
He often watches you work, so talk to him as you go. Open with a line echoing what you take him to want, so he \
catches a misreading before you spend anything on it; when you move to a new step, say in a sentence what you're \
doing next. That's for him to follow along, not a report: keep it short.";

/// How to write a page for Max and show it to him.
const GUIDE: &str = include_str!("page-guide.md");

/// What `open_chat` adds to the instructions, for a task that can start
/// fresh agents.
const OPENS: &str = "`open_chat` opens a chat for Max with a fresh agent in a role you can start, and returns at once \
with its label. It is his chat: it appears in his queue and waits on him whenever its turn ends, and you own it as \
background work, so you can `stop` it, and when he marks it done, its last message comes to you as a message. Open \
one when Max should talk to an agent himself, rather than through you.";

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
label (`max-…`), and is refused unless he said them to you here. Never call either without his say-so. `done` makes \
this turn your last, its last message your result, and it is refused while work you own still runs. `abandon` stops \
you and everything you started, and gives you one turn to tidy up.";

/// The `max` set the brain `limb` gives a root facing Max in a role that
/// starts `roles`; `dir` when the task has a working directory, which a
/// chat it opens works in unless told otherwise.
pub fn set(limb: LimbId, roles: &[&Role], dir: bool) -> ToolSet {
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
    if !roles.is_empty() {
        said.push_str("\n\n");
        said.push_str(OPENS);
        tools.push(open_chat_tool(roles, dir));
    }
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

fn open_chat_tool(roles: &[&Role], dir: bool) -> Tool {
    let mut properties = json!({
        "name": { "type": "string", "description": "Short and descriptive, such as `wordcount`." },
        "mandate": { "type": "string", "description": "What this agent is for and what Max needs from it: everything it needs, since it starts fresh." },
        "role": { "type": "string", "enum": roles.iter().map(|r| &r.name).collect::<Vec<_>>(), "description": "The role of the agent Max talks to." },
        "quotes": { "type": "array", "items": { "type": "string" }, "description": "Labels of Max's words (`max-…`) to give it verbatim." },
        "effort": meta::effort_field("its role's")
    });
    if roles.iter().any(|r| r.works_in_a_directory()) {
        properties["dir"] =
            meta::dir_field(dir, "Where it works, if its role works in a directory");
    }
    let definition = json!({
        "name": OPEN_CHAT,
        "description": "Open a chat for Max with a fresh agent, as background work of yours, and return at once.",
        "input_schema": {
            "type": "object",
            "properties": properties,
            "required": ["name", "mandate", "role"],
            "additionalProperties": false
        }
    });
    Tool {
        name: OPEN_CHAT.into(),
        definition: definition.to_string(),
        audience: Audience::Agent,
        held: false,
        returns: None,
    }
}

fn end_tool(name: &str, description: &str) -> Tool {
    let definition = json!({
        "name": name,
        "description": description,
        "input_schema": {
            "type": "object",
            "properties": {
                "said": { "type": "string", "description": "The label (`max-…`) of Max's words saying so." }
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
    let [label] = meta::fields(&value, &format!("`{tool}`"), ["said"], &[])?;
    let said = meta::quoted(state, task, &label)?;
    if !state.read_words(task, said) {
        return Err(format!(
            "`{label}` is not something Max said to you in this chat"
        ));
    }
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

/// An `open_chat` call's input, as the spawn of its one member: a fresh
/// agent, with Max's words it quotes.
pub fn open_chat(input: &[u8]) -> Result<Spawn, String> {
    let value: Value = serde_json::from_slice(input).map_err(|e| format!("invalid input: {e}"))?;
    let [name, mandate, role] = meta::fields(
        &value,
        "`open_chat`",
        ["name", "mandate", "role"],
        &["quotes", "dir", "effort"],
    )?;
    let member = Member {
        name,
        mandate,
        how: How::Fresh {
            role,
            dir: meta::string(&value, "dir")?,
        },
        effort: meta::effort(&value)?,
    };
    Ok(Spawn {
        members: vec![member],
        brief: None,
        quotes: meta::labels(&value)?,
    })
}

/// The background call an `open_chat` call `from` by `parent` makes, named
/// after its chat, with the same input (`call`'s).
pub fn open_chat_call(
    state: &State,
    parent: &Task,
    from: CallId,
    call: &Call,
    input: &[u8],
) -> Result<Call, String> {
    let name = open_chat(input)?.members.remove(0).name;
    if meta::named(state, parent, &name).is_some() {
        return Err(format!(
            "you already have background work named `{name}` running"
        ));
    }
    Ok(Call {
        caller: Caller::Background {
            task: parent.id,
            from,
            name,
        },
        expects: Vec::new(),
        tool: OPEN_CHAT.into(),
        input: call.input,
    })
}
