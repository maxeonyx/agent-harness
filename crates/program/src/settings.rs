//! An agent's own settings, as one JSON object it reads and writes at
//! `settings:`, or one of them at `settings:` and its key: its chat's name,
//! how hard it thinks ([`Tuning`]), its model, its role, and which of them
//! Max set. A write changes what it names and leaves the rest, as a JSON
//! merge patch does, so none needs a read first.
//!
//! Its effort is any agent's to change, and the name a chat of Max's. One
//! rule holds for each: what Max set himself stays his
//! ([`Task::named_by_max`], [`Task::effort_by_max`]), and the agent changes it
//! only on his words asking, which it names by their label.

use harness_core::limb::Tool;
use harness_core::role::{Binding, Effort, Role, Tuning, UnknownEffort};
use harness_core::state::State;
use harness_core::task::{Mode, Task, TaskEvent};
use serde_json::{Value, json};

use crate::max::his;
use crate::meta;
use crate::open::{SAME, opener, path};

/// What `read` and `write` run for an address that begins with [`AT`].
pub const SETTINGS_READ: &str = "settings_read";
pub const SETTINGS_WRITE: &str = "settings_write";
/// The tool that contexts from before 25 Dec 2026 set them with, its input
/// the object to write. No new context has it.
pub const SETTINGS: &str = "settings";

/// What the address of a setting begins with.
pub(crate) const AT: &str = "settings:";

/// The most characters in a name the agent gives. It is told a number of words
/// instead, which gets shorter names from a model than a number of characters
/// does; this only refuses a sentence.
const LONGEST: usize = 50;

/// What opens them, for a chat of Max's if `facing`.
pub(crate) fn tools(facing: bool) -> [Tool; 2] {
    // `said` is left out: only the refusal that needs it mentions it.
    let mut write = format!(
        "`settings:effort`: how hard you think, from your next response until you change it: `{}`. Lower it for a \
mechanical stretch; raise it before a hard decision.",
        Effort::ALL.map(Effort::as_str).join("`, `")
    );
    if facing {
        write.push_str(
            "\n- `settings:name`: what Max finds this chat by: two to five words that say what the work is, such as \
`Fix the login timeout`. Set it beside your first calls, once you know the work, and again if the work changes.\
\n- `settings:`: both, as `{\"name\": …, \"effort\": …}`.",
        );
    }
    [
        opener(
            SETTINGS_READ,
            "`settings:`: your own settings, as JSON; `settings:effort`: one of them.",
        ),
        Tool {
            shown: Some(SAME.into()),
            ..opener(SETTINGS_WRITE, &write)
        },
    ]
}

/// What a context with `binding` changes the setting `key` with, if it can.
pub(crate) fn changes(binding: &Binding, key: &str) -> Option<String> {
    let write = (binding.limb(SETTINGS_WRITE)).map(|_| format!("a `write` to `{AT}{key}`"));
    write.or_else(|| binding.limb(SETTINGS).map(|_| format!("`{SETTINGS}`")))
}

/// A call to `tool` by `task`, in `role`, which runs at `effort` now: its
/// facts, and what it says.
pub fn run(
    state: &State,
    task: &Task,
    role: &Role,
    effort: Option<Effort>,
    tool: &str,
    input: &[u8],
) -> Result<(Vec<TaskEvent>, String), String> {
    let all = all(task, role, effort);
    let address = path(input).unwrap_or_default();
    let key = address.strip_prefix(AT).unwrap_or_default();
    if tool == SETTINGS_READ {
        let said = match at(&all, key)? {
            Value::String(text) => text.clone(),
            value => value.to_string(),
        };
        return Ok((Vec::new(), said));
    }
    asked(&all, key, tool, input)
        .and_then(|(new, said)| change(state, task, &all, &new, said.as_deref()))
        .map_err(|why| format!("{SAME}: {why}"))
}

/// `task`'s settings, as it reads them.
fn all(task: &Task, role: &Role, effort: Option<Effort>) -> Value {
    let by_max: Vec<&str> = [("name", task.named_by_max), ("effort", task.effort_by_max)]
        .into_iter()
        .filter_map(|(key, by_max)| by_max.then_some(key))
        .collect();
    json!({
        "name": task.name,
        "effort": effort.map(Effort::as_str),
        "model": task.tuning.model(role),
        "role": role.name,
        "set_by_max": by_max,
    })
}

/// What `key` names in `all`: plain keys joined by dots, or nothing for the
/// whole of it.
fn at<'a>(all: &'a Value, key: &str) -> Result<&'a Value, String> {
    let mut keys = key.split('.').filter(|_| !key.is_empty());
    keys.try_fold(all, |value, key| value.get(key))
        .ok_or_else(|| {
            let there = all.as_object().into_iter().flat_map(|all| all.keys());
            let there: Vec<String> = there.map(|key| format!("`{key}`")).collect();
            format!(
                "there is no setting `{key}`: there are {}",
                there.join(", ")
            )
        })
}

/// The settings a write to `key` asks for, as an object, and the label of
/// Max's words it names.
fn asked(
    all: &Value,
    key: &str,
    tool: &str,
    input: &[u8],
) -> Result<(Value, Option<String>), String> {
    let mut value: Value =
        serde_json::from_slice(input).map_err(|e| format!("invalid input: {e}"))?;
    let said = meta::string(&value, "said")?;
    if tool == SETTINGS {
        value.as_object_mut().map(|fields| fields.remove("said"));
        return Ok((value, said));
    }
    meta::fields(
        &value,
        "a `write` to your settings",
        ["path"],
        &["content", "said"],
        |_| "leave it out",
    )?;
    let now = at(all, key)?;
    let new = match value["content"].take() {
        Value::Null => return Err("it needs `content`".into()),
        // Text is the bare value, or its JSON. A name that is JSON of another
        // kind, such as a number, is still a name.
        Value::String(text) => match serde_json::from_str(&text) {
            Ok(json) if !now.is_string() || matches!(json, Value::String(_)) => json,
            _ => Value::from(text.trim()),
        },
        json => json,
    };
    let keys = key.rsplit('.').filter(|_| !key.is_empty());
    Ok((keys.fold(new, |new, key| json!({ key: new })), said))
}

/// The facts that make `new` of `task`'s settings, which are `all` now, and
/// what the call says: every change it asks for, or, if one is refused, none.
fn change(
    state: &State,
    task: &Task,
    all: &Value,
    new: &Value,
    said: Option<&str>,
) -> Result<(Vec<TaskEvent>, String), String> {
    // What Max set, `what`, is his unless he asked.
    let his = |by_max: bool, what: &str| match said {
        _ if !by_max => Ok(()),
        Some(label) => his(state, task, label)
            .map(drop)
            .map_err(|why| format!("{why}, and Max set {what} himself: leave it")),
        None => Err(format!(
            "Max set {what} himself: leave it. Only if he has asked you for another, make this call again with one \
more field, `said`: the label (`max:…`) of his words asking"
        )),
    };
    let new = new.as_object().ok_or(
        "`content` must be a JSON object of the settings to change, such as `{\"effort\": \"low\"}`",
    )?;
    let mut events = Vec::new();
    let mut done = Vec::new();
    for (key, value) in new {
        if at(all, key)? == value {
            continue;
        }
        let text = || (value.as_str()).ok_or_else(|| format!("`{key}` must be a string"));
        match key.as_str() {
            "name" => {
                let name = text()?.trim();
                fits(state, task, name)?;
                his(
                    task.named_by_max,
                    &format!("this chat's name, `{}`,", task.name),
                )?;
                events.push(TaskEvent::Renamed(name.to_owned()));
                done.push("Renamed.".to_owned());
            }
            "effort" => {
                let effort: Effort = (text()?.parse()).map_err(|e: UnknownEffort| e.to_string())?;
                his(task.effort_by_max, "your effort")?;
                events.push(TaskEvent::Tuned(Tuning {
                    effort: Some(effort),
                    ..task.tuning.clone()
                }));
                // Nothing else tells it the level it had, which it may go back to.
                let was = all[key].as_str().unwrap_or("the model's default");
                done.push(format!(
                    "Your effort was `{was}`, and is `{effort}` from your next response."
                ));
            }
            "model" => {
                return Err(
                    "only Max changes `model`, on his page: another model would read your whole context again, without its cache"
                        .into(),
                );
            }
            "role" => {
                return Err(
                    "`role` is yours for as long as this work lasts. Work that needs another goes to an agent in it"
                        .into(),
                );
            }
            _ => return Err(format!("`{key}` is not yours to set")),
        }
    }
    if events.is_empty() {
        done.push(format!("{SAME}: it was so already."));
    }
    Ok((events, done.join(" ")))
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
