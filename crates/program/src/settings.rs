//! `settings`, with which an agent changes what is its own to set: how hard
//! it thinks ([`Tuning`]) and, in a chat of Max's, the chat's name.
//!
//! One rule holds for each: what Max set himself stays his
//! ([`Task::named_by_max`], [`Task::effort_by_max`]), and the agent changes it
//! only on his words asking, which it names by their label.

use harness_core::limb::{Audience, Tool};
use harness_core::role::{Effort, Tuning};
use harness_core::state::State;
use harness_core::task::{Mode, Task, TaskEvent};
use serde_json::{Value, json};

use crate::max::his;
use crate::meta;

pub const SETTINGS: &str = "settings";

/// The most characters in a name the agent gives. It is told a number of words
/// instead, which gets shorter names from a model than a number of characters
/// does; this only refuses a sentence.
const LONGEST: usize = 50;

/// The tool, for a chat of Max's if `facing`.
pub(crate) fn tool(facing: bool) -> Tool {
    // `said` is left out: only the refusal that needs it mentions it.
    let mut properties = json!({
        "effort": meta::effort_levels(
            "How hard you think, from your next response until you change it. Lower it for a mechanical stretch; raise it before a hard decision.".into(),
        )
    });
    if facing {
        properties["name"] = json!({
            "type": "string",
            "description": "What Max finds this chat by: two to five words that say what the work is, such as `Fix the login timeout`. Set it beside your first calls, once you know the work, and again if the work changes."
        });
    }
    let definition = json!({
        "name": SETTINGS,
        "description": "Change your own settings.",
        "input_schema": { "type": "object", "properties": properties }
    });
    Tool {
        name: SETTINGS.into(),
        definition: definition.to_string(),
        audience: Audience::Agent,
        held: false,
        returns: None,
        shown: None,
    }
}

/// A `settings` call's facts on `task`, which runs at `effort` now, and what
/// the call says: every change it asks for, or, if one is refused, none.
pub fn settings(
    state: &State,
    task: &Task,
    effort: Option<Effort>,
    input: &[u8],
) -> Result<(Vec<TaskEvent>, String), String> {
    let changes = || {
        let value: Value =
            serde_json::from_slice(input).map_err(|e| format!("invalid input: {e}"))?;
        meta::fields(
            &value,
            "`settings`",
            [],
            &["name", "effort", "said"],
            |_| "leave it out",
        )?;
        let said = meta::string(&value, "said")?;
        // What Max set, `what`, is his unless he asked.
        let asked = |by_max: bool, what: &str| match &said {
            _ if !by_max => Ok(()),
            Some(label) => his(state, task, label)
                .map(drop)
                .map_err(|why| format!("{why}, and Max set {what} himself: leave it")),
            None => Err(format!(
                "Max set {what} himself: leave it. Only if he has asked you for another, call again with `said` too: \
the label (`max:…`) of his words asking"
            )),
        };
        let mut events = Vec::new();
        let mut done = Vec::new();
        if let Some(name) = meta::string(&value, "name")? {
            let name = name.trim();
            fits(state, task, name)?;
            asked(
                task.named_by_max,
                &format!("this chat's name, `{}`,", task.name),
            )?;
            events.push(TaskEvent::Renamed(name.to_owned()));
            done.push("Renamed.".to_owned());
        }
        if let Some(new) = meta::effort(&value)? {
            asked(task.effort_by_max, "your effort")?;
            events.push(TaskEvent::Tuned(Tuning {
                effort: Some(new),
                ..task.tuning.clone()
            }));
            // Nothing else tells it the level it had, which it may go back to.
            let was = effort.map_or("the model's default", Effort::as_str);
            done.push(format!(
                "Your effort was `{was}`, and is `{new}` from your next response."
            ));
        }
        match events.is_empty() {
            true => Err("name a setting to change".to_owned()),
            false => Ok((events, done.join(" "))),
        }
    };
    changes().map_err(|why| format!("Nothing changed: {why}"))
}

/// Whether `task` is a chat of Max's that may be called `name`: it fits his
/// list, and no other chat of his that is not finished has it.
fn fits(state: &State, task: &Task, name: &str) -> Result<(), String> {
    if task.mode != Mode::UserFacing {
        return Err(format!(
            "you are `{}`, as the agent that started you calls you, and `name` is only for a chat of Max's. Carry on \
without it",
            task.name
        ));
    }
    let long = name.chars().count();
    if long == 0 || long > LONGEST || name.contains(char::is_control) {
        return Err(format!(
            "a name is one line of at most {LONGEST} characters, and this has {long}. Call again with one that fits"
        ));
    }
    let taken =
        |t: &Task| t.id != task.id && t.mode == Mode::UserFacing && !t.is_done() && t.name == name;
    match state.tasks().any(taken) {
        true => Err(format!(
            "another of Max's chats is called `{name}`. Call again with what sets this one apart"
        )),
        false => Ok(()),
    }
}
