//! A message's content as the API accepts it. The record keeps what was
//! said, shown and answered as it came; the API refuses a whole request, and
//! every later one on that context, for one block it cannot take. So what is
//! sent leaves that block out, and says so where the model would miss it.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex, PoisonError};

use harness_core::context::Role;
use harness_core::id::ValueId;
use serde::Deserialize;
use serde_json::value::RawValue;
use serde_json::{Value, json};

use harness_picture::fit;

/// What [`acceptable`] made of each content, or `None` for one sent as it is:
/// a content is judged once, not on every request that holds it. Scaling one
/// 4K screenshot takes half a second.
static JUDGED: LazyLock<Mutex<HashMap<ValueId, Option<Vec<u8>>>>> = LazyLock::new(Mutex::default);

/// How many bytes of what it made are kept. The next past that lets them all
/// go, to be made again.
const KEPT: usize = 128 << 20;

/// What the API said of each image or document it refused, by its `source`.
/// Only the API can judge a PDF: whether it opens one, and how many pages the
/// model takes.
static REFUSED: LazyLock<Mutex<HashMap<ValueId, String>>> = LazyLock::new(Mutex::default);

fn source_id(block: &Value) -> ValueId {
    ValueId::of(block["source"].to_string().as_bytes())
}

/// Notes the image or document that the API's 400 to `body` blames, so that
/// the next body built says why it is not there. `message` names it by its
/// path: "messages.0.content.1.pdf.source.base64.data: The PDF specified is
/// password protected."
pub(crate) fn refused(body: &[u8], message: &str) {
    let Some((path, why)) = message.split_once(": ") else {
        return;
    };
    if !path.starts_with("messages.") {
        return;
    }
    let body: Value = serde_json::from_slice(body).unwrap_or_default();
    let mut at = &body;
    for step in path.split('.') {
        // A step that names a block's type (`pdf`, `tool_result`) leads nowhere.
        let next = match step.parse::<usize>() {
            Ok(n) => at.get(n),
            Err(_) => at.get(step),
        };
        at = next.unwrap_or(at);
        if matches!(at["type"].as_str(), Some("image" | "document")) {
            REFUSED
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(source_id(at), why.trim_end_matches('.').to_owned());
            // A content judged before may hold it.
            JUDGED
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clear();
            return;
        }
    }
}

/// `content` (a message's JSON blocks) with every block the API would refuse
/// made one it takes: an image too large or mislabelled is mended
/// ([`fit`]); one that cannot be shown, or a document the API has
/// [`refused`], is replaced by a text that says why;
/// a text with nothing in it is left out, and a text's keys the API doesn't
/// know ([`TEXT_KEYS`]) are too. Every other block keeps its
/// bytes, and the same content always comes out the same, so its cached
/// prefix stays cached.
pub(crate) fn acceptable(content: Vec<u8>) -> Vec<u8> {
    let id = ValueId::of(&content);
    let judged = || JUDGED.lock().unwrap_or_else(PoisonError::into_inner);
    match judged().get(&id) {
        Some(None) => return content,
        Some(Some(made)) => return made.clone(),
        None => {}
    }
    let Ok(blocks) = serde_json::from_slice::<Vec<&RawValue>>(&content) else {
        return content;
    };
    let mut changed = false;
    let mut kept = Vec::with_capacity(blocks.len());
    for raw in blocks {
        let mut block: Value = serde_json::from_str(raw.get()).unwrap_or_default();
        if blank(&block) {
            changed = true;
        } else if mend(&mut block) {
            changed = true;
            kept.push(block.to_string());
        } else {
            kept.push(raw.get().to_owned());
        }
    }
    if !changed {
        judged().insert(id, None);
        return content;
    }
    let made = format!("[{}]", kept.join(",")).into_bytes();
    let mut judged = judged();
    let held: usize = judged.values().flatten().map(Vec::len).sum();
    if held + made.len() > KEPT {
        judged.retain(|_, made| made.is_none());
    }
    judged.insert(id, Some(made.clone()));
    made
}

/// `contents`, each message's blocks in order with its role, with every tool
/// result that answers no tool use of the message before it told as what it
/// says: the API takes no other. Every other block keeps its bytes.
pub(crate) fn paired(contents: &mut [(Role, Vec<u8>)]) {
    /// What pairs a block with another.
    #[derive(Deserialize)]
    struct Named {
        r#type: String,
        id: Option<String>,
        tool_use_id: Option<String>,
    }
    let named = |block: &RawValue| serde_json::from_str::<Named>(block.get()).ok();
    let mut asked = HashSet::new();
    for (role, content) in contents {
        let Ok(blocks) = serde_json::from_slice::<Vec<&RawValue>>(content) else {
            continue;
        };
        if *role == Role::Assistant {
            asked = (blocks.iter().filter_map(|b| named(b)))
                .filter(|b| b.r#type == "tool_use")
                .filter_map(|b| b.id)
                .collect();
            continue;
        }
        let stray = |block: &RawValue| {
            named(block).is_some_and(|b| {
                b.r#type == "tool_result" && !b.tool_use_id.is_some_and(|id| asked.contains(&id))
            })
        };
        if !blocks.iter().any(|b| stray(b)) {
            continue;
        }
        let told: Vec<String> = (blocks.iter())
            .flat_map(|block| match stray(block) {
                false => vec![block.get().to_owned()],
                true => {
                    match &serde_json::from_str::<Value>(block.get()).unwrap_or_default()["content"]
                    {
                        Value::Array(said) => said.iter().map(Value::to_string).collect(),
                        Value::String(said) => {
                            vec![json!({ "type": "text", "text": said }).to_string()]
                        }
                        _ => Vec::new(),
                    }
                }
            })
            .collect();
        *content = format!("[{}]", told.join(",")).into_bytes();
    }
}

/// `content` without what the model thought. Every other block keeps its bytes.
pub(crate) fn without_thinking(content: &[u8]) -> Vec<u8> {
    let Ok(mut blocks) = serde_json::from_slice::<Vec<&RawValue>>(content) else {
        return content.to_vec();
    };
    blocks.retain(|block| {
        let block: Value = serde_json::from_str(block.get()).unwrap_or_default();
        !matches!(
            block["type"].as_str(),
            Some("thinking" | "redacted_thinking")
        )
    });
    let kept: Vec<&str> = blocks.iter().map(|b| b.get()).collect();
    format!("[{}]", kept.join(",")).into_bytes()
}

/// Whether `block` is a text the API refuses as empty. It takes one inside a
/// tool result.
pub(crate) fn blank(block: &Value) -> bool {
    block["type"] == "text" && block["text"].as_str().is_some_and(|t| t.trim().is_empty())
}

/// The keys the API takes on a text block. It refuses the request for any
/// other: "messages.N.content.M.text.on: Extra inputs are not permitted". So a
/// build that keeps something more on a part of what was said can be gone back
/// from.
pub(crate) const TEXT_KEYS: [&str; 4] = ["type", "text", "citations", "cache_control"];

/// Makes `block` one the API takes if it is a text, an image or a document it
/// would refuse, or a tool result that holds one; whether that changed it. One that
/// cannot be shown becomes a text that says why.
fn mend(block: &mut Value) -> bool {
    let shown = match block["type"].as_str() {
        Some("text") => {
            let Some(text) = block.as_object_mut() else {
                return false;
            };
            let had = text.len();
            text.retain(|key, _| TEXT_KEYS.contains(&key.as_str()));
            return text.len() < had;
        }
        Some("image") => fit(&mut block["source"]),
        Some("document") => Ok(false),
        Some("tool_result") => {
            return (block["content"].as_array_mut().into_iter().flatten())
                .fold(false, |any, shown| mend(shown) | any);
        }
        _ => return false,
    };
    let refused = || {
        let refused = REFUSED.lock().unwrap_or_else(PoisonError::into_inner);
        refused.get(&source_id(block)).cloned()
    };
    shown
        .and_then(|changed| refused().map_or(Ok(changed), Err))
        .unwrap_or_else(|why| {
            let what = match (block["type"].as_str(), block["title"].as_str()) {
                (Some("image"), _) => "an image".to_owned(),
                (_, Some(title)) => format!("a document, {title},"),
                _ => "a document".to_owned(),
            };
            let said = format!("[harness] There was {what} here that you can't be shown: {why}.");
            *block = json!({ "type": "text", "text": said });
            true
        })
}
