//! A message's content as the API accepts it. The record keeps what was
//! said, shown and answered as it came; the API refuses a whole request, and
//! every later one on that context, for one block it cannot take. So what is
//! sent leaves that block out, and says so where the model would miss it.

use std::collections::HashSet;
use std::sync::{LazyLock, Mutex, PoisonError};

use harness_core::id::ValueId;
use serde_json::value::RawValue;
use serde_json::{Value, json};

use crate::image::fit;

/// The contents that are sent as they are: a content is judged once, not on
/// every request that holds it.
static INTACT: LazyLock<Mutex<HashSet<ValueId>>> = LazyLock::new(Mutex::default);

/// `content` (a message's JSON blocks) with every block the API would refuse
/// made one it takes: an image too large or mislabelled is mended
/// ([`fit`]); one that cannot be shown is replaced by a text that says why;
/// and a text with nothing in it is left out. Every other block keeps its
/// bytes, and the same content always comes out the same, so its cached
/// prefix stays cached.
pub(crate) fn acceptable(content: Vec<u8>) -> Vec<u8> {
    let id = ValueId::of(&content);
    let intact = || INTACT.lock().unwrap_or_else(PoisonError::into_inner);
    if intact().contains(&id) {
        return content;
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
        intact().insert(id);
        return content;
    }
    format!("[{}]", kept.join(",")).into_bytes()
}

/// Whether `block` is a text the API refuses as empty. It takes one inside a
/// tool result.
pub(crate) fn blank(block: &Value) -> bool {
    block["type"] == "text" && block["text"].as_str().is_some_and(|t| t.trim().is_empty())
}

/// Makes `block` one the API takes if it is an image it would refuse, or a
/// tool result that holds one; whether that changed it. One that cannot be
/// shown becomes a text that says why.
fn mend(block: &mut Value) -> bool {
    match block["type"].as_str() {
        Some("image") => fit(&mut block["source"]).unwrap_or_else(|why| {
            let said = format!("[harness] There was an image here that you can't be shown: {why}.");
            *block = json!({ "type": "text", "text": said });
            true
        }),
        Some("tool_result") => (block["content"].as_array_mut().into_iter().flatten())
            .fold(false, |any, shown| mend(shown) | any),
        _ => false,
    }
}
