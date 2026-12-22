//! What the provider's API is known to refuse: each rule a request must
//! keep, with the 400 it came from. The request builder keeps them
//! ([`UNMARKABLE`], [`MAX_BREAKPOINTS`], [`crate::image`], the server tool
//! uses it leaves out); the scripted model refuses a request that breaks
//! one, in the API's words, so every demo checks the requests it drives.
//! A new 400 seen live adds its rule here, in the PR that fixes it.

use serde_json::Value;

use crate::image::{decoded, dimensions, each_image};

/// The blocks the provider refuses a `cache_control` on: "messages.N.
/// content.M.thinking.cache_control: Extra inputs are not permitted", which
/// failed every agent whose response stopped after thinking for days
/// before #320.
pub const UNMARKABLE: [&str; 2] = ["thinking", "redacted_thinking"];

/// The provider's limit on `cache_control` markers per request: "A maximum
/// of 4 blocks with cache_control may be provided. Found N."
pub const MAX_BREAKPOINTS: usize = 4;

/// The most images a request may hold before every one must fit
/// [`MANY_IMAGES_EDGE`]: a 3600 px image read on Max's home brain stuck its
/// task, every resend refused (7e1511d).
const MANY_IMAGES: usize = 20;
const MANY_IMAGES_EDGE: u32 = 3000;

/// The API's words for the first rule `request` (a request's JSON body)
/// breaks, or none.
pub fn refusal(request: &Value) -> Option<String> {
    let messages = request["messages"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let blocks = |i: usize| {
        messages[i]["content"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
    };
    let kind = |b: &Value| b["type"].as_str().unwrap_or_default().to_string();

    for i in 0..messages.len() {
        // A response the output limit cut inside its only block is empty
        // ([`crate::request::body`] leaves it out).
        let empty = messages[i]["content"].as_array().is_some_and(Vec::is_empty);
        if empty && i + 1 < messages.len() {
            return Some(format!(
                "messages.{i}: all messages must have non-empty content except for the optional final assistant message"
            ));
        }
        for (j, block) in blocks(i).iter().enumerate() {
            let kind = kind(block);
            if UNMARKABLE.contains(&kind.as_str()) && block.get("cache_control").is_some() {
                return Some(format!(
                    "messages.{i}.content.{j}.{kind}.cache_control: Extra inputs are not permitted"
                ));
            }
        }
    }

    let marked = [&request["system"], &request["tools"]]
        .into_iter()
        .chain(messages.iter().map(|m| &m["content"]))
        .filter_map(Value::as_array)
        .flatten()
        .filter(|b| b.get("cache_control").is_some())
        .count();
    if marked > MAX_BREAKPOINTS {
        return Some(format!(
            "A maximum of {MAX_BREAKPOINTS} blocks with cache_control may be provided. Found {marked}."
        ));
    }

    // Each tool use is answered in the next message, and each result
    // answers a use in the message before it.
    let ids = |i: usize, of: &str, field: &str| -> Vec<String> {
        blocks(i)
            .iter()
            .filter(|b| kind(b) == of)
            .filter_map(|b| b[field].as_str().map(str::to_string))
            .collect()
    };
    for i in 0..messages.len() {
        let results = ids(i, "tool_result", "tool_use_id");
        let asked = if i == 0 {
            Vec::new()
        } else {
            ids(i - 1, "tool_use", "id")
        };
        if let Some(stray) = results.iter().find(|id| !asked.contains(id)) {
            return Some(format!(
                "messages.{i}.content: unexpected `tool_use_id` found in `tool_result` blocks: {stray}. \
                 Each `tool_result` block must have a corresponding `tool_use` block in the previous message."
            ));
        }
        if i + 1 == messages.len() {
            break;
        }
        let answered = ids(i + 1, "tool_result", "tool_use_id");
        let unanswered: Vec<String> = ids(i, "tool_use", "id")
            .into_iter()
            .filter(|id| !answered.contains(id))
            .collect();
        if !unanswered.is_empty() {
            return Some(format!(
                "messages.{i}: `tool_use` ids were found without `tool_result` blocks immediately after: {}. \
                 Each `tool_use` block must have a corresponding `tool_result` block in the next message.",
                unanswered.join(", ")
            ));
        }
    }

    // A server tool use with no result in its own message is answered at
    // the start of the next response, so only when the request ends with
    // that message's tool results and nothing else (fa1bc19).
    for i in 0..messages.len() {
        let results: Vec<&str> = blocks(i)
            .iter()
            .filter(|b| kind(b).ends_with("_tool_result"))
            .filter_map(|b| b["tool_use_id"].as_str())
            .collect();
        let answered_next =
            i + 2 == messages.len() && blocks(i + 1).iter().all(|b| kind(b) == "tool_result");
        for block in blocks(i).iter().filter(|b| kind(b) == "server_tool_use") {
            let id = block["id"].as_str().unwrap_or_default();
            if !results.contains(&id) && !answered_next {
                return Some(format!(
                    "messages.{i}: tool use with id {id} was found without a corresponding {}_tool_result block",
                    block["name"].as_str().unwrap_or("server")
                ));
            }
        }
    }

    let mut edges = Vec::new();
    let mut all = Value::Array(messages.to_vec());
    each_image(&mut all, &mut |source| {
        edges.push(
            decoded(source)
                .and_then(|b| dimensions(&b))
                .map_or(0, |(w, h)| w.max(h)),
        );
    });
    if edges.len() > MANY_IMAGES
        && let Some(edge) = edges.iter().find(|e| **e > MANY_IMAGES_EDGE)
    {
        return Some(format!(
            "messages: an image's edge is {edge} px, over the {MANY_IMAGES_EDGE} px allowed in a request of more than {MANY_IMAGES} images"
        ));
    }
    None
}
