//! The `cut` tool set, which the brain offers the splitter: Max's words
//! from his box, cut into pieces, each with a place ([`harness_core::cut`]).
//!
//! A cut names only where each piece ends, in his words: the pieces of one
//! call run on from the first byte no cut covers, each to the end of the
//! words it names, so they tile what he said with no gap and no overlap by
//! construction. Whitespace between pieces goes with the piece before it.
//! Each piece is a [`Fact::Cut`], checked by the fold, stated in the batch
//! that settles the call.

use harness_core::cut::{Cut, To, text, uncut};
use harness_core::fact::Fact;
use harness_core::id::{Digest, LimbId, TaskId};
use harness_core::limb::{Audience, Instruction, Tool, ToolSet};
use harness_core::resource::{Observation, ResourceKey, Version};
use harness_core::state::State;
use harness_core::value::Bytes;
use harness_core::words::Span;
use serde_json::{Value, json};

use crate::render::{Values, label};

/// The tool set's name, as roles hold it.
pub const SET: &str = "cut";
pub const CUT: &str = "cut";
pub const CHATS: &str = "chats";
/// Every tool of the set, which the brain runs itself.
pub const TOOLS: [&str; 2] = [CUT, CHATS];

/// Where a piece goes, as the splitter names it: a chat's id, or one of
/// these.
const LIST: &str = "list";
const NOTHING: &str = "nothing";

const INSTRUCTIONS: &str = "Max says things into one box on any page of the harness, often several things in one \
breath. Each of his messages to you is one such stretch. Cut every stretch into pieces with `cut`, naming it by \
its label, each piece one thing he said, with where it goes: one of his chats by its id, when it is about what that chat is doing (`chats` \
lists them); `list`, when it is something for him to do that no chat holds; or `nothing`, for what needs \
no one (thinking aloud, a false start, words meant for someone in the room): his box shows a piece on nothing \
as lost until he says so himself. A piece is named by where it ends: \
the last few words of it, exactly as he said them. Cut all of a stretch, in order; a piece he will see on his box, \
so keep its `about` to a short line of what it is.";

/// The set as the brain `limb` offers it.
pub fn set(limb: LimbId) -> ToolSet {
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
    let piece = json!({
        "type": "object",
        "properties": {
            "ends": { "type": "string", "description": "The last few words of the piece, exactly as he said them. Leave out on the last piece to take the rest." },
            "to": { "type": "string", "description": "A chat's id from `chats`, `list` or `nothing`." },
            "about": { "type": "string", "description": "What the piece is, in a short line." }
        },
        "required": ["to", "about"],
        "additionalProperties": false
    });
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
                CHATS,
                "Max's chats that are running, each with its id and name.",
                json!({}),
                &[],
            ),
            tool(
                CUT,
                "Cut what is still uncut of one message of his into pieces, in order, each with where it goes.",
                json!({
                    "words": { "type": "string", "description": "The label of the message to cut, `max-…`." },
                    "pieces": { "type": "array", "items": piece }
                }),
                &["words", "pieces"],
            ),
        ],
    }
}

/// What one call of the set does: the cuts it states, with the bytes of
/// each piece's words, and what it says back. `task` is the splitter's.
pub fn run(
    state: &State,
    values: Values,
    task: TaskId,
    tool: &str,
    input: &[u8],
) -> Result<(Vec<Fact>, Vec<Bytes>, String), String> {
    let input: Value = serde_json::from_slice(input).map_err(|e| format!("invalid input: {e}"))?;
    match tool {
        CHATS => Ok((Vec::new(), Vec::new(), chats(state))),
        CUT => cut(state, values, task, &input),
        other => Err(format!("The cut set has no tool `{other}`.")),
    }
}

/// His open chats.
fn chats(state: &State) -> String {
    let lines: Vec<String> = (state.tasks())
        .filter(|t| state.open_chat(t.id))
        .map(|t| format!("- `{}` {}", t.id, t.name))
        .collect();
    match lines.is_empty() {
        true => "He has no chats running.".into(),
        false => lines.join("\n"),
    }
}

fn cut(
    state: &State,
    values: Values,
    task: TaskId,
    input: &Value,
) -> Result<(Vec<Fact>, Vec<Bytes>, String), String> {
    let name = input["words"].as_str().map(str::trim).unwrap_or("");
    if name.is_empty() {
        return Err("Name the message to cut in `words`, by its label `max-…`.".into());
    }
    let saying = (state.said_to(task).collect::<Vec<_>>().into_iter().rev())
        .find(|s| label(s.words) == name)
        .ok_or(format!("No message of his to you is labelled `{name}`."))?;
    let bytes = Bytes::from(values(saying.words));
    let Ok(words) = std::str::from_utf8(&bytes) else {
        return Err(format!("`{name}` is not text."));
    };
    let ranges: Vec<_> = (state.pieces(&saying))
        .map(|p| p.cut.span.range.clone())
        .collect();
    // The first run still uncut, to the next cut.
    let Some(region) = uncut(words, ranges).into_iter().next() else {
        return Err(format!("`{name}` is cut already."));
    };
    let region = region.start as usize..region.end as usize;
    let pieces = input["pieces"].as_array().ok_or("`pieces` is a list")?;
    let (mut facts, mut said) = (Vec::new(), Vec::new());
    let mut at = region.start;
    for (i, piece) in pieces.iter().enumerate() {
        let left = words.get(at..region.end).unwrap_or("");
        if left.trim().is_empty() {
            return Err(format!(
                "Piece {} has nothing left to cut: the pieces before it reach the end.",
                i + 1
            ));
        }
        let end = match piece["ends"].as_str().filter(|e| !e.trim().is_empty()) {
            None if i + 1 < pieces.len() => {
                return Err(format!(
                    "Piece {} needs `ends`: only the last may take the rest.",
                    i + 1
                ));
            }
            None => region.end,
            Some(ends) => {
                let ends = ends.trim();
                let found = left.find(ends).ok_or(format!(
                    "Piece {}: `{ends}` is not in what is left to cut, which is:\n{left}",
                    i + 1
                ))?;
                let end = at + found + ends.len();
                // Whitespace to the next piece, or a last piece's trailing
                // whitespace, goes with this piece.
                let rest = words.get(end..region.end).unwrap_or("");
                end + (rest.len() - rest.trim_start().len())
            }
        };
        let to = place(state, piece["to"].as_str().unwrap_or("").trim())
            .map_err(|why| format!("Piece {}: {why}", i + 1))?;
        let range = offset(at)..offset(end);
        let shows = text(words, &range).unwrap_or("");
        facts.push(Fact::Cut(Cut {
            span: Span {
                saying,
                version: saying.words,
                range,
            },
            to,
            about: piece["about"].as_str().unwrap_or("").trim().to_owned(),
        }));
        said.push(format!("- \"{shows}\" to {}", shown(state, to)));
        at = end;
    }
    let left = words.get(at..region.end).unwrap_or("").trim();
    if !left.is_empty() {
        said.push(format!("Still uncut: \"{left}\""));
    }
    // Each cut's record carries the words it cuts, for the fold to check.
    Ok((facts, vec![bytes], said.join("\n")))
}

/// Where the splitter puts a piece: his list, nothing, or one of his open
/// chats.
fn place(state: &State, to: &str) -> Result<To, String> {
    match to {
        LIST => Ok(To::Kept),
        NOTHING => Ok(To::Nothing),
        id => {
            let task: TaskId = (id.parse())
                .map_err(|_| format!("`{id}` is not a chat's id, `list` or `nothing`"))?;
            if !state.open_chat(task) {
                return Err(format!(
                    "`{id}` is not one of his open chats: `chats` lists them"
                ));
            }
            Ok(To::Chat(task))
        }
    }
}

fn shown(state: &State, to: To) -> String {
    match to {
        To::Chat(task) => {
            (state.task(task)).map_or(format!("chat {task}"), |t| format!("chat {}", t.name))
        }
        To::Kept => "his list".into(),
        To::Nothing => "nothing".into(),
    }
}

fn offset(at: usize) -> u32 {
    u32::try_from(at).unwrap_or(u32::MAX)
}
