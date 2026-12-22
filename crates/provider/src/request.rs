//! A request's wire bytes, spliced from stored values.

use harness_core::context::{Entry, EntryId, Root};
use harness_core::id::ValueId;
use harness_core::model_call::ModelCall;

use crate::content::{acceptable, paired};
use crate::contract::{MAX_BREAKPOINTS, UNMARKABLE};
use crate::server_tool::answerable;
use serde_json::Value;
use serde_json::value::RawValue;

/// The identity string the subscription requires as `system[0]`. Without it
/// Opus refuses with a 429 that pretends to be a rate limit.
pub const IDENTITY: &str = "You are Claude Code, Anthropic's official CLI for Claude.";

/// Why a request could not be built. Nothing was sent.
#[derive(Debug)]
pub struct RequestError(pub String);

/// The model `call` names: its own, or else its root's.
pub fn model<'a>(call: &'a ModelCall, base: &[(EntryId, &'a Entry)]) -> Option<&'a str> {
    match (&call.model, base.first()) {
        (Some(model), _) => Some(model),
        (None, Some((_, Entry::Root(root)))) => Some(&root.model),
        _ => None,
    }
}

/// The JSON body of `call`, with every value's bytes copied as they are.
///
/// `base` is the context `call` extends, root first, as
/// [`harness_core::state::State::context`] gives it for `call.base`. `value`
/// looks up a value's bytes: stored ones, and the new ones `call` names
/// (its appends' contents and its params) that are not committed yet.
///
/// The body is the root's model, tools and system, the messages of `base`
/// and then `call.appends`, `"stream": true` (this client only streams),
/// and the members of `call.params`. A breakpoint
/// adds `cache_control` to the last block of the entry it names that takes
/// one (the last `system` block, for a root): a thinking block takes none, so
/// a message with only those is marked at the entry before it, which caches
/// a prefix a little shorter. Nothing is parsed and written again, so what
/// was stored is what is sent, except a message holding a block the API would
/// refuse, which is sent [`acceptable`], and a response holding a server
/// tool use the provider will not answer, which is sent without it
/// ([`answerable`]), a tool result whose tool use is gone, which is sent as
/// what it says ([`paired`]), and a response with no blocks, which is left
/// out.
pub fn body(
    call: &ModelCall,
    base: &[(EntryId, &Entry)],
    mut value: impl FnMut(ValueId) -> Option<Vec<u8>>,
) -> Result<Vec<u8>, RequestError> {
    let Some(&(root_id, Entry::Root(root))) = base.first() else {
        return Err(RequestError("the context does not start at a root".into()));
    };
    if base.last().map(|(id, _)| *id) != Some(call.base) {
        return Err(RequestError(format!(
            "the context given does not end at the request's base {}",
            call.base
        )));
    }
    let mut messages = Vec::new();
    for (id, entry) in &base[1..] {
        let Entry::Message { message, .. } = entry else {
            return Err(RequestError(format!("the context has a second root, {id}")));
        };
        messages.push((*id, message));
    }
    let mut parent = call.base;
    for message in &call.appends {
        parent = message.id_after(parent);
        messages.push((parent, message));
    }

    if call.breakpoints.len() > MAX_BREAKPOINTS {
        return Err(RequestError(format!(
            "{} breakpoints; the provider allows {MAX_BREAKPOINTS}",
            call.breakpoints.len()
        )));
    }
    let on_chain = |at: EntryId| at == root_id || messages.iter().any(|(id, _)| *id == at);
    if let Some(stray) = call.breakpoints.iter().find(|b| !on_chain(**b)) {
        return Err(RequestError(format!(
            "breakpoint at {stray} is not on the request's chain"
        )));
    }
    let mut bytes = |id: ValueId| {
        let found = value(id).ok_or_else(|| RequestError(format!("no value {id}")))?;
        if ValueId::of(&found) != id {
            return Err(RequestError(format!(
                "the value stored as {id} has another id"
            )));
        }
        Ok(found)
    };
    let Root {
        model,
        system,
        tools,
    } = root;
    let model = call.model.as_ref().unwrap_or(model);
    let system = bytes(*system)?;
    check_identity(&system)?;
    let tools = bytes(*tools)?;
    let params = bytes(call.params)?;
    let params = members(&params)?;

    let mut out = Vec::new();
    out.extend_from_slice(b"{\"model\":");
    out.extend_from_slice(
        serde_json::Value::from(model.as_str())
            .to_string()
            .as_bytes(),
    );
    out.extend_from_slice(b",\"tools\":");
    out.extend_from_slice(&tools);
    out.extend_from_slice(b",\"system\":");
    let mut contents = messages
        .iter()
        .map(|(_, m)| Ok((m.role, bytes(m.content)?)))
        .collect::<Result<Vec<_>, RequestError>>()?;
    answerable(&mut contents);
    paired(&mut contents);
    for (_, content) in &mut contents {
        *content = acceptable(std::mem::take(content));
    }

    // Where each breakpoint's mark goes: an offset in the content it marks.
    let mut marks = vec![None; contents.len()];
    let mut root_marked = call.breakpoints.contains(&root_id);
    for (mut i, _) in messages
        .iter()
        .enumerate()
        .filter(|(_, (id, _))| call.breakpoints.contains(id))
    {
        loop {
            if let Some(at) = mark_at(&contents[i].1)? {
                marks[i] = Some(at);
                break;
            }
            if i == 0 {
                root_marked = true;
                break;
            }
            i -= 1;
        }
    }
    let system = if root_marked {
        let at = mark_at(&system)?.ok_or_else(|| {
            RequestError("the root's system has no block a breakpoint can mark".into())
        })?;
        splice(&system, at)
    } else {
        system
    };

    out.extend_from_slice(&system);
    out.extend_from_slice(b",\"messages\":[");
    // A response with no blocks (the output limit cut its only one) is
    // left out: the provider refuses an empty message, and merges the user
    // messages either side of it.
    let contents = contents
        .into_iter()
        .zip(marks)
        .filter(|((_, c), _)| c != b"[]");
    for (i, ((role, content), mark)) in contents.enumerate() {
        if i > 0 {
            out.push(b',');
        }
        out.extend_from_slice(b"{\"role\":\"");
        out.extend_from_slice(role.as_str().as_bytes());
        out.extend_from_slice(b"\",\"content\":");
        match mark {
            Some(at) => out.extend_from_slice(&splice(&content, at)),
            None => out.extend_from_slice(&content),
        }
        out.push(b'}');
    }
    out.extend_from_slice(b"],\"stream\":true");
    if !params.is_empty() {
        out.push(b',');
        out.extend_from_slice(params);
    }
    out.push(b'}');
    Ok(out)
}

fn check_identity(system: &[u8]) -> Result<(), RequestError> {
    let blocks: serde_json::Value = serde_json::from_slice(system)
        .map_err(|e| RequestError(format!("the root's system is not JSON: {e}")))?;
    if blocks[0]["text"] != IDENTITY {
        return Err(RequestError(
            "the root's system[0] is not the subscription's identity string".into(),
        ));
    }
    Ok(())
}

/// The members of the params object, without its braces.
fn members(params: &[u8]) -> Result<&[u8], RequestError> {
    let value: serde_json::Value = serde_json::from_slice(params)
        .map_err(|e| RequestError(format!("params are not JSON: {e}")))?;
    let object = value
        .as_object()
        .ok_or(RequestError("params are not a JSON object".into()))?;
    if let Some(key) = ["model", "system", "tools", "messages", "stream"]
        .into_iter()
        .find(|k| object.contains_key(*k))
    {
        return Err(RequestError(format!(
            "params set {key:?}, which the request writes itself"
        )));
    }
    let text = params.trim_ascii();
    Ok(text[1..text.len() - 1].trim_ascii())
}

/// How long a breakpoint's cache entry lives after its last read: the
/// `ttl` [`splice`] asks for.
pub const CACHED_FOR_MS: i64 = 60 * 60 * 1000;

/// Where in `blocks` (a JSON array of objects) a breakpoint's mark goes: the
/// offset of the closing brace of its last block that takes one, or `None`
/// when no block does.
fn mark_at(blocks: &[u8]) -> Result<Option<usize>, RequestError> {
    let parsed: Vec<&RawValue> = serde_json::from_slice(blocks).map_err(|e| {
        RequestError(format!(
            "a breakpoint's entry is not an array of blocks: {e}"
        ))
    })?;
    let Some(block) = parsed.into_iter().rev().find(|b| {
        let kind: Value = serde_json::from_str(b.get()).unwrap_or_default();
        !UNMARKABLE.iter().any(|u| kind["type"] == *u)
    }) else {
        return Ok(None);
    };
    let text = block.get().as_bytes();
    if text.last() != Some(&b'}') {
        return Err(RequestError(format!(
            "a breakpoint's entry holds a block that is not an object: {}",
            block.get()
        )));
    }
    // A borrowed raw value is a slice of `blocks` itself.
    Ok(Some(
        text.as_ptr() as usize - blocks.as_ptr() as usize + text.len() - 1,
    ))
}

/// `blocks` with `cache_control` spliced in at `at`, before a block's
/// closing brace, for an hour: long enough that a context Max comes back
/// to, or one a restarted brain sends again, still reads its cache.
fn splice(blocks: &[u8], at: usize) -> Vec<u8> {
    let control: &[u8] = br#","cache_control":{"type":"ephemeral","ttl":"1h"}"#;
    [&blocks[..at], control, &blocks[at..]].concat()
}
