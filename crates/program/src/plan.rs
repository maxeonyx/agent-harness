//! The `plan` tool set, which the brain offers: what Max owes and his
//! goals, shown to an agent, and the facts an agent may state about them
//! ([`harness_core::attention`]).
//!
//! An agent never ranks. It may guess at his goals (`goal`), say what an
//! owed thing is for (`serves`) or what it waits on (`needs`), and set his
//! goal order only by citing words of his that say it (`order_goals`).
//! The order on his Actions page follows from those facts by code. Every
//! effect is checked by the fold; a refusal is the call's answer.

use harness_core::attention::{Aim, Goal, GoalId, GoalOrder, Needs, Owed, Owing, Place, Serves};
use harness_core::fact::Fact;
use harness_core::id::{DeliveryId, Digest, LimbId, TaskId, Timestamp};
use harness_core::limb::{Audience, Instruction, Tool, ToolSet};
use harness_core::resource::{Observation, ResourceKey, Version};
use harness_core::state::State;
use serde_json::{Value, json};

use crate::web::span;

/// The tool set's name, as roles hold it.
pub const SET: &str = "plan";
pub const OWED: &str = "owed";
pub const GOAL: &str = "goal";
pub const SERVES: &str = "serves";
pub const NEEDS: &str = "needs";
pub const ORDER_GOALS: &str = "order_goals";
/// Every tool of the set, which the brain runs itself.
pub const TOOLS: [&str; 5] = [OWED, GOAL, SERVES, NEEDS, ORDER_GOALS];

const INSTRUCTIONS: &str = "Max's Actions page lists what he owes in an order computed by code, never by an agent: \
a person waiting on him by name first, then by the highest of his goals each thing serves, in his goal order, then \
the rest, oldest first. You can read it with `owed`. You help it by stating facts, never by ranking: guess at his \
goals and values with `goal` (he confirms, renames or drops each guess), say which goal an owed thing serves with \
`serves`, and what must be done before it with `needs`. Only he orders his goals: `order_goals` needs the id of a \
message of his that says the order, and he sees his words beside it.";

/// The set as the brain `limb` offers it.
pub fn set(limb: LimbId) -> ToolSet {
    let owed = json!({ "type": "string", "description": "An owed thing as `owed` lists it: `<source>/<kind>:<name>`, or `reply:<task id>` for a chat." });
    let goal_id = json!({ "type": "string", "description": "A goal's id, as `owed` lists it." });
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| Tool {
        name: name.into(),
        definition: json!({
            "name": name,
            "description": description,
            "input_schema": {
                "type": "object",
                "properties": properties,
                "required": required,
                "additionalProperties": false
            }
        })
        .to_string(),
        audience: Audience::Agent,
        held: false,
    };
    ToolSet {
        sight: Default::default(),
        name: SET.into(),
        instructions: vec![Instruction {
            observes: Observation {
                resource: ResourceKey::Limb {
                    limb,
                    kind: "instructions".into(),
                    name: SET.into(),
                },
                version: Version::Is(Digest::of(INSTRUCTIONS.as_bytes())),
            },
            text: INSTRUCTIONS.into(),
        }],
        tools: vec![
            tool(
                OWED,
                "What Max owes now, in order, and his goals and values.",
                json!({}),
                &[],
            ),
            tool(
                GOAL,
                "Guess one of Max's goals or values, or revise a guess: name it as he would.",
                json!({
                    "id": { "type": "string", "description": "The goal to revise; leave out to add one." },
                    "name": { "type": "string" },
                    "kind": { "type": "string", "enum": ["goal", "value"], "description": "A goal is something to reach; a value something he holds to, which takes no place in the order." },
                    "dropped": { "type": "boolean" }
                }),
                &["name", "kind"],
            ),
            tool(
                SERVES,
                "Say which goal an owed thing serves, or that it serves none.",
                json!({ "owed": owed, "goal": { "type": ["string", "null"], "description": "A goal's id, or null." } }),
                &["owed", "goal"],
            ),
            tool(
                NEEDS,
                "Say that one owed thing cannot be done before another is, or no longer waits on it.",
                json!({ "owed": owed, "on": owed, "holds": { "type": "boolean", "description": "False removes the edge." } }),
                &["owed", "on", "holds"],
            ),
            tool(
                ORDER_GOALS,
                "Set Max's goal order, most important first, as a message of his says it.",
                json!({
                    "order": { "type": "array", "items": goal_id },
                    "words": { "type": "string", "description": "The id of his message that says this order." }
                }),
                &["order", "words"],
            ),
        ],
    }
}

/// What one call of the set does: the fact it states, if any, and what it
/// says back. `task` is the calling agent's; `mint` names a goal its call
/// adds.
pub fn run(
    state: &State,
    task: TaskId,
    tool: &str,
    input: &[u8],
    mint: GoalId,
    now: Timestamp,
) -> Result<(Option<Fact>, String), String> {
    let value: Value = serde_json::from_slice(input).map_err(|e| format!("invalid input: {e}"))?;
    let text = |key: &str| value[key].as_str().map(str::trim).unwrap_or("");
    let owed = |key: &str| {
        text(key)
            .parse::<Owed>()
            .map_err(|e| format!("`{key}`: {e}"))
    };
    let goal = |s: &str| {
        s.parse::<GoalId>()
            .map_err(|_| format!("`{s}` is not a goal id"))
    };
    Ok(match tool {
        OWED => (None, shown(state, &state.owed(now), now)),
        GOAL => {
            let id = match text("id") {
                "" => mint,
                id => goal(id)?,
            };
            let kind = match text("kind") {
                "goal" => Aim::Goal,
                "value" => Aim::Value,
                other => return Err(format!("`kind` is goal or value, not `{other}`")),
            };
            let fact = Fact::Goal(Goal {
                id,
                name: text("name").to_owned(),
                kind,
                dropped: value["dropped"].as_bool().unwrap_or(false),
                guess: Some(task),
            });
            (
                Some(fact),
                format!("Goal {id} stated, as your guess for Max to confirm."),
            )
        }
        SERVES => {
            let to = match text("goal") {
                "" => None,
                id => Some(goal(id)?),
            };
            let fact = Fact::Serves(Serves {
                owed: owed("owed")?,
                goal: to,
            });
            (Some(fact), "Stated.".into())
        }
        NEEDS => {
            let fact = Fact::Needs(Needs {
                owed: owed("owed")?,
                on: owed("on")?,
                holds: value["holds"].as_bool().unwrap_or(true),
            });
            (Some(fact), "Stated.".into())
        }
        ORDER_GOALS => {
            let order = (value["order"].as_array().into_iter().flatten())
                .map(|g| goal(g.as_str().unwrap_or("")))
                .collect::<Result<Vec<_>, _>>()?;
            let words: DeliveryId = (text("words").parse())
                .map_err(|_| "`words` must be the id of a message of Max's that says this order")?;
            if state.delivery(words).is_none_or(|d| d.delivery.to != task) {
                return Err(format!(
                    "`{words}` is not a message Max sent you: cite his own words"
                ));
            }
            let fact = Fact::GoalOrder(GoalOrder {
                order,
                words: Some(words),
            });
            (
                Some(fact),
                "His goal order is stated; he sees it beside his words.".into(),
            )
        }
        other => return Err(format!("The plan set has no tool `{other}`.")),
    })
}

/// What Max owes and his goals, as an agent reads them.
fn shown(state: &State, owing: &Owing, now: Timestamp) -> String {
    let mut said = String::new();
    let goals = state.goals();
    if goals.is_empty() {
        said.push_str("No goals are known yet.");
    } else {
        let ordered = state.goal_order().is_some();
        said.push_str(if ordered {
            "His goals, in his order, then the rest:"
        } else {
            "His goals (he has not ordered them):"
        });
        for g in goals {
            let kind = match g.kind {
                Aim::Goal => "goal",
                Aim::Value => "value",
            };
            let guess = if g.guess.is_some() { ", a guess" } else { "" };
            let dropped = if g.dropped { ", dropped" } else { "" };
            said.push_str(&format!(
                "\n- {} `{}` ({kind}{guess}{dropped})",
                g.name, g.id
            ));
        }
    }
    said.push_str(&format!(
        "\n\nWhat he owes, {} in order:",
        owing.lines.len()
    ));
    for (i, line) in owing.lines.iter().enumerate() {
        let place = match line.place {
            Place::Person => "a person waits".to_owned(),
            Place::Goal(at) => format!("goal {}", at + 1),
            Place::Unplaced => "unplaced".to_owned(),
        };
        let mut notes = vec![place, format!("his for {}", span(now.0 - line.entered.0))];
        if line.said_done.is_some() {
            notes.push("he said done".into());
        }
        if !line.needs.is_empty() {
            let on: Vec<String> = line.needs.iter().map(Owed::to_string).collect();
            notes.push(format!("waits on {}", on.join(", ")));
        }
        said.push_str(&format!(
            "\n{}. {} `{}` ({})",
            i + 1,
            line.title,
            line.owed,
            notes.join("; ")
        ));
    }
    said
}
