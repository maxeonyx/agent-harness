//! The `plan` tool set, which the brain offers: what Max owes and his
//! goals, shown to an agent, and proposals of his plan it may offer him
//! ([`harness_core::attention::Proposal`]).
//!
//! An agent never ranks, and nothing it states moves his list: its goals,
//! orders, placements and waits are proposals, which his Actions page
//! shows as an agent's beside the words of his they cite, for him to
//! accept or decline. Every proposal is checked by the fold; a refusal is
//! the call's answer.

use harness_core::attention::{
    Aim, Away, Day, Goal, GoalId, GoalOrder, Needs, Off, Owed, Owing, Place, Plan, Proposal,
    Serves, Told,
};
use harness_core::fact::Fact;
use harness_core::id::{DeliveryId, Digest, LimbId, TaskId, Timestamp};
use harness_core::limb::{Audience, Instruction, Tool, ToolSet};
use harness_core::outside::{Handle, Source, Thing};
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
pub const AWAY: &str = "away";
pub const TOLD: &str = "told";
/// Every tool of the set, which the brain runs itself.
pub const TOOLS: [&str; 7] = [OWED, GOAL, SERVES, NEEDS, ORDER_GOALS, AWAY, TOLD];

const INSTRUCTIONS: &str = "Max's Actions page lists what he owes in an order computed by code, never by an agent: \
a person waiting on him by name first, then by the highest of his goals each thing serves, in his goal order, then \
the rest, oldest first. You can read it with `owed`. His goals, their order, what serves them and what waits on what \
are his alone to state: you propose them, and each proposal shows on his page as yours, beside the words of his it \
cites, until he accepts or declines it. Propose a goal or value with `goal`, which goal an owed thing serves with \
`serves`, what must be done before it with `needs`, and an order of his goals with `order_goals`. When he says he \
will be away, propose it with `away`; when he says he told someone waiting on him when to expect it, propose it \
with `told`. Cite, as `words`, the id of the message of his you heard that the proposal rests on; an order, a time \
away and a telling must cite one.";

/// The set as the brain `limb` offers it.
pub fn set(limb: LimbId) -> ToolSet {
    let owed = json!({ "type": "string", "description": "An owed thing as `owed` lists it: `<source>/<kind>:<name>`, or `reply:<task id>` for a chat." });
    let goal_id = json!({ "type": "string", "description": "A goal's id, as `owed` lists it." });
    let words = json!({ "type": "string", "description": "The id of a message of Max's to you that this rests on." });
    let day = json!({ "type": "string", "description": "A day, `YYYY-MM-DD`." });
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
                "Propose one of Max's goals or values, or a change to one: name it as he would.",
                json!({
                    "id": { "type": "string", "description": "The goal to change; leave out to propose a new one." },
                    "name": { "type": "string" },
                    "kind": { "type": "string", "enum": ["goal", "value"], "description": "A goal is something to reach; a value something he holds to, which takes no place in the order." },
                    "dropped": { "type": "boolean" },
                    "words": words
                }),
                &["name", "kind"],
            ),
            tool(
                SERVES,
                "Propose which goal an owed thing serves, or that it serves none.",
                json!({ "owed": owed, "goal": { "type": ["string", "null"], "description": "A goal's id, or null." }, "words": words }),
                &["owed", "goal"],
            ),
            tool(
                NEEDS,
                "Propose that one owed thing cannot be done before another is, or no longer waits on it.",
                json!({ "owed": owed, "on": owed, "holds": { "type": "boolean", "description": "False removes the edge." }, "words": words }),
                &["owed", "on", "holds"],
            ),
            tool(
                ORDER_GOALS,
                "Propose Max's goal order, most important first, as a message of his to you says it.",
                json!({
                    "order": { "type": "array", "items": goal_id },
                    "words": words
                }),
                &["order", "words"],
            ),
            tool(
                AWAY,
                "Propose that Max is away, or that everyone is off (a public holiday), from one day until the day he is back, as a message of his to you says it.",
                json!({
                    "from": day,
                    "back": { "type": "string", "description": "The day he is back, `YYYY-MM-DD`." },
                    "everyone": { "type": "boolean", "description": "True for a public holiday." },
                    "holds": { "type": "boolean", "description": "False takes it back." },
                    "words": words
                }),
                &["from", "back", "words"],
            ),
            tool(
                TOLD,
                "Propose that Max told a person waiting on him for a thing when to expect it, or that he cannot give a date yet, as a message of his to you says it.",
                json!({
                    "thing": { "type": "string", "description": "The thing they wait on, as `owed` lists it." },
                    "source": { "type": "string", "description": "The source of the person's handle, such as `github.com`." },
                    "name": { "type": "string", "description": "Their handle there." },
                    "date": { "type": ["string", "null"], "description": "The date he gave them, `YYYY-MM-DD`, or null for no date yet." },
                    "words": words
                }),
                &["thing", "source", "name", "words"],
            ),
        ],
    }
}

/// What one call of the set does: the proposal it states, if any, and
/// what it says back. `task` is the calling agent's; `mint` names a goal
/// its call proposes.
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
    let words = match text("words") {
        "" => None,
        words => Some(
            (words.parse::<DeliveryId>())
                .map_err(|_| format!("`words`: `{words}` is not a message id"))?,
        ),
    };
    let plan = match tool {
        OWED => return Ok((None, shown(state, &state.owed(now), now))),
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
            Plan::Goal(Goal {
                id,
                name: text("name").to_owned(),
                kind,
                dropped: value["dropped"].as_bool().unwrap_or(false),
            })
        }
        SERVES => Plan::Serves(Serves {
            owed: owed("owed")?,
            goal: match text("goal") {
                "" => None,
                id => Some(goal(id)?),
            },
        }),
        NEEDS => Plan::Needs(Needs {
            owed: owed("owed")?,
            on: owed("on")?,
            holds: value["holds"].as_bool().unwrap_or(true),
        }),
        ORDER_GOALS => Plan::GoalOrder(GoalOrder {
            order: (value["order"].as_array().into_iter().flatten())
                .map(|g| goal(g.as_str().unwrap_or("")))
                .collect::<Result<Vec<_>, _>>()?,
        }),
        AWAY => Plan::Away(Away {
            from: day(text("from"), "from")?,
            back: day(text("back"), "back")?,
            off: match value["everyone"].as_bool() {
                Some(true) => Off::Everyone,
                _ => Off::Max,
            },
            holds: value["holds"].as_bool().unwrap_or(true),
        }),
        TOLD => Plan::Told(Told {
            thing: (text("thing").parse::<Thing>()).map_err(|e| format!("`thing`: {e}"))?,
            person: Handle {
                source: Source(text("source").to_owned()),
                name: text("name").to_owned(),
            },
            date: match text("date") {
                "" => None,
                d => Some(day(d, "date")?),
            },
            wait: None,
            words: None,
        }),
        other => return Err(format!("The plan set has no tool `{other}`.")),
    };
    let said = match &plan {
        Plan::Goal(goal) => format!(
            "Proposed as goal {}; it is his once he accepts it.",
            goal.id
        ),
        _ => "Proposed; it takes effect once he accepts it.".into(),
    };
    let fact = Fact::Proposed(Proposal {
        by: task,
        words,
        plan,
    });
    Ok((Some(fact), said))
}

/// A day as `YYYY-MM-DD`.
fn day(text: &str, key: &str) -> Result<Day, String> {
    serde_json::from_value(Value::String(text.into()))
        .map_err(|_| format!("`{key}`: `{text}` is not a day, `YYYY-MM-DD`"))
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
            let dropped = if g.dropped { ", dropped" } else { "" };
            said.push_str(&format!("\n- {} `{}` ({kind}{dropped})", g.name, g.id));
        }
    }
    let open = (state.proposals(now).iter())
        .filter(|o| o.became.is_none())
        .count();
    if open > 0 {
        said.push_str(&format!(
            "\n\n{open} proposals wait on him to accept or decline."
        ));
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
