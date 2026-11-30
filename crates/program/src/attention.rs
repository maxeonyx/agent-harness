//! The `attention` tool set, which the brain offers: Max's queue, shown to
//! the attention scheduler, and its one effect, `rank`
//! ([`harness_core::attention::Ranking`]).
//!
//! Its instructions show the queue as it is when the root is made, and
//! observe the queue's resource ([`State::queue_resource`]), so each change
//! to what needs ranking wakes the scheduler, a standing task, which starts
//! again on a fresh root showing the queue as it is then. A change while it
//! is mid-turn is a notice showing the queue again, each chat it has placed
//! by its place alone ([`shown`]).

use std::collections::BTreeSet;

use harness_core::attention::{self, Queued, Ranked, Ranking};
use harness_core::context::{Entry, Role};
use harness_core::id::{Digest, LimbId, TaskId, Timestamp};
use harness_core::limb::{Audience, Instruction, Tool, ToolSet};
use harness_core::resource::{Observation, ResourceKey, Version};
use harness_core::state::State;
use harness_core::value::Bytes;
use serde_json::{Value, json};

use crate::render::{Values, blocks, text, visible};
use crate::web::span;

/// The tool set's name, as roles hold it.
pub const SET: &str = "attention";
/// The scheduler's one effect: a new ranking of the whole queue.
pub const RANK: &str = "rank";

/// How much of what a waiting chat last said, and of Max's first words to
/// it, the queue shows.
const SAID: usize = 600;
const ASKED: usize = 300;

const INSTRUCTIONS: &str = "Max's queue is every chat whose move is his: it has said what it needs from him and waits. \
You are shown it as it is now, and again whenever a chat starts waiting on him. Each time, `rank` the whole queue, \
first what he should do first, with a why for each that he reads beside it. A chat you leave out waits after the \
ranked ones, oldest first. Call `rank` once each time; when it answers `Ranked`, reply `Ranked.` and nothing else, \
and call nothing more: nothing you write reaches Max, only the order and the whys.";

/// The set as the brain `limb` offers it, showing the queue as it is at
/// `now`.
pub fn set(limb: LimbId, state: &State, values: Values, now: Timestamp) -> ToolSet {
    let mut instructions = vec![Instruction {
        observes: Observation {
            resource: ResourceKey {
                limb,
                kind: "instructions".into(),
                name: SET.into(),
            },
            version: Version::Is(Digest::of(INSTRUCTIONS.as_bytes())),
        },
        text: INSTRUCTIONS.into(),
    }];
    if let Some(resource) = state.queue_resource() {
        let queue = state.queue();
        instructions.push(Instruction {
            observes: Observation {
                resource,
                version: attention::unplaced(&queue),
            },
            text: shown(state, values, &queue, now, true),
        });
    }
    let order = json!({
        "type": "array",
        "description": "Every waiting chat, first what Max should do first.",
        "items": {
            "type": "object",
            "properties": {
                "task": { "type": "string", "description": "The chat's task id, as the queue shows it." },
                "why": { "type": "string", "description": "Why it is here, in one short concrete line Max reads beside it." }
            },
            "required": ["task", "why"],
            "additionalProperties": false
        }
    });
    let definition = json!({
        "name": RANK,
        "description": "State the order in which Max should take the chats waiting on him, with why for each.",
        "input_schema": {
            "type": "object",
            "properties": { "order": order },
            "required": ["order"],
            "additionalProperties": false
        }
    });
    ToolSet {
        name: SET.into(),
        instructions,
        tools: vec![Tool {
            name: RANK.into(),
            definition: definition.to_string(),
            audience: Audience::Agent,
            held: false,
        }],
    }
}

/// Max's queue in its current order at `now`, as the scheduler reads it:
/// each chat's name, role and id, how long it has waited, its place's why
/// or that it is unranked, and for each unranked chat, or each chat when
/// `all`, the lead of the page it last showed him, what it last said, and
/// what he first asked of it.
///
/// A notice shows a placed chat by its place alone: the scheduler read
/// the rest when it placed it, and a chat that says more waits again,
/// unplaced. So a change mid-turn adds about one line per chat to its
/// context, not the whole queue again.
pub fn shown(state: &State, values: Values, queue: &[Queued], now: Timestamp, all: bool) -> String {
    if queue.is_empty() {
        return "Max's queue is empty: no chat waits on him.".into();
    }
    let mut said = format!(
        "Max's queue now, {} chats in its current order:",
        queue.len()
    );
    if !all {
        said.push_str(
            " a chat you placed shows only its place, since what it says is as you read it then.",
        );
    }
    for (i, q) in queue.iter().enumerate() {
        let Some(task) = state.task(q.task) else {
            continue;
        };
        let role = state.role(task.role).map_or("", |r| r.name.as_str());
        let place = match &q.why {
            Some(why) => format!("ranked: {why}"),
            None => "unranked".into(),
        };
        said.push_str(&format!(
            "\n\n{}. `{}` ({role}, task {}): waiting {}; {place}.",
            i + 1,
            task.name,
            q.task,
            span(now.0 - q.since.0)
        ));
        if !all && q.why.is_some() {
            continue;
        }
        let lead = (crate::page::PAGES)
            .then(|| state.page(state.page_of(q.task)))
            .flatten()
            .and_then(|p| p.versions.last())
            .map(|v| v.sheet.lead.title.as_str())
            .filter(|l| !l.is_empty());
        if let Some(lead) = lead {
            said.push_str(&format!("\n   Its page's lead: {lead}"));
        }
        if let Some(last) = last_said(state, values, q.task) {
            said.push_str(&format!("\n   It last said: {}", cut(&last, SAID)));
        }
        let asked = words(&values(task.mandate.text));
        if !asked.is_empty() {
            said.push_str(&format!("\n   Max first asked: {}", cut(&asked, ASKED)));
        }
    }
    said
}

/// The text of the task's last response that said anything.
fn last_said(state: &State, values: Values, task: TaskId) -> Option<String> {
    let head = state.task(task)?.head()?;
    state
        .context(head)
        .iter()
        .rev()
        .find_map(|(_, entry)| match entry {
            Entry::Message { message, .. } if message.role == Role::Assistant => {
                Some(visible(&values(message.content))).filter(|s| !s.trim().is_empty())
            }
            _ => None,
        })
}

/// Words as text: a message's text blocks, or the words themselves.
fn words(bytes: &[u8]) -> String {
    match serde_json::from_slice::<Vec<Value>>(bytes) {
        Ok(_) => visible(bytes),
        Err(_) => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// `s` on one line, cut to about `n` chars.
fn cut(s: &str, n: usize) -> String {
    let line = s.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(n) {
        Some((i, _)) => format!("{}…", &line[..i]),
        None => line,
    }
}

/// A `rank` call's input, read against the queue at `now`: the ranking to
/// state, what to tell the scheduler, and the version of the queue's
/// resource once it holds, which the call observes, so its own ranking
/// does not wake it again.
pub fn rank(
    state: &State,
    input: &[u8],
    now: Timestamp,
) -> Result<(Ranking, Bytes, Option<Observation>), String> {
    let value: Value = serde_json::from_slice(input).map_err(|e| format!("invalid input: {e}"))?;
    let items = value["order"]
        .as_array()
        .ok_or("`order` must be a list of {task, why}")?;
    let queue = state.queue();
    let mut order = Vec::new();
    let mut gone = Vec::new();
    let mut seen = BTreeSet::new();
    for item in items {
        let named = item["task"].as_str().unwrap_or("").trim();
        let why = item["why"].as_str().unwrap_or("").trim();
        let task: TaskId = named
            .parse()
            .map_err(|_| format!("`{named}` is not a task id: use the ids the queue shows"))?;
        if why.is_empty() {
            return Err(format!("`{named}` has no why: give each one a short line"));
        }
        if !seen.insert(task) {
            return Err(format!("`{named}` is in the order twice"));
        }
        if !queue.iter().any(|q| q.task == task) {
            gone.push(named.to_owned());
            continue;
        }
        order.push(Ranked {
            task,
            why: why.to_owned(),
        });
    }
    if order.is_empty() {
        return Err("none of these chats waits on Max now: nothing was ranked".into());
    }
    let ranking = Ranking { order };
    let unranked: Vec<Queued> = queue
        .into_iter()
        .map(|q| Queued { why: None, ..q })
        .collect();
    let after = ranking.order(now, unranked);
    let left: Vec<String> = (after.iter())
        .filter(|q| q.why.is_none())
        .filter_map(|q| Some(format!("`{}` (task {})", state.task(q.task)?.name, q.task)))
        .collect();
    let mut said = format!("Ranked {}. Max sees this order now.", ranking.order.len());
    if !left.is_empty() {
        said.push_str(&format!(
            " Not placed, so they wait after the ranked ones: {}. Rank again with every one of them placed.",
            left.join(", ")
        ));
    }
    if !gone.is_empty() {
        said.push_str(&format!(
            " Left out, since they no longer wait on Max: {}.",
            gone.join(", ")
        ));
    }
    let observes = state.queue_resource().map(|resource| Observation {
        resource,
        version: attention::unplaced(&after),
    });
    Ok((ranking, blocks(&[text(&said)]), observes))
}
