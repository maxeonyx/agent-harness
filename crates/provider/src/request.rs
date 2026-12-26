//! A request's wire bytes, spliced from stored values.

use harness_core::context::{Entry, EntryId, Role, Root};
use harness_core::id::ValueId;
use harness_core::model_call::ModelCall;
use harness_core::role::Effort;
use harness_core::value::Bytes;

use crate::content::{acceptable, paired, without_thinking};
use crate::contract::{MAX_BREAKPOINTS, UNMARKABLE};
use crate::scripted::SCRIPTED;
use crate::server_tool::answerable;
use serde_json::value::RawValue;
use serde_json::{Value, json};

/// The identity string the subscription requires as `system[0]`. Without it
/// Opus refuses with a 429 that pretends to be a rate limit.
pub const IDENTITY: &str = "You are Claude Code, Anthropic's official CLI for Claude.";

/// The beta a request names when its body [`changes_effort`]. The provider may
/// refuse a name it has withdrawn, so no other request names it.
pub const EFFORT_BETA: &str = "mid-conversation-output-config-2026-07-01";

/// Whether `model` takes a message that changes the effort partway through a
/// context: those the provider lists. For any other, the level goes in the
/// parameters, which costs the context its cache, where a model wrongly listed
/// would refuse the request.
///
/// If the provider withdraws [`EFFORT_BETA`], an empty list keeps every
/// context working, for good: what a model thinks without these messages
/// before it, the provider may refuse once they are back.
pub fn takes_effort_changes(model: &str) -> bool {
    [
        "claude-fable-5-1",
        "claude-fable-5-2",
        "claude-haiku-5-5",
        "claude-mythos-5-1",
        "claude-mythos-5-2",
        "claude-opus-5",
        "claude-opus-5-5",
        "claude-opus-5-6",
        "claude-sonnet-5-5",
        "claude-sonnet-5-6",
        SCRIPTED,
    ]
    .contains(&model)
}

/// The message that changes the effort to `effort`.
pub(crate) fn effort_change(effort: Effort) -> Value {
    json!({ "role": "system", "content": [], "output_config": { "effort": effort } })
}

/// Whether `body` holds a message that changes the effort, the only kind sent
/// with this role. A tool's input that says the same counts too, and only has
/// the beta named for nothing.
pub(crate) fn changes_effort(body: &[u8]) -> bool {
    const SYSTEM: &[u8] = br#""role":"system""#;
    body.windows(SYSTEM.len()).any(|w| w == SYSTEM)
}

/// What a request is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum For {
    /// The model's response, as it streams.
    Answer,
    /// Nothing but having the provider read what it has cached of the
    /// context, which keeps it for as long again ([`CACHED_FOR_MS`]). With a
    /// limit of no output it answers at once, whole, and never streams.
    Cache,
}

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
/// and then `call.appends`, `"stream": true` for an answer (this client only
/// streams one), and the members of `call.params`, with no output asked for
/// where it is only [`For::Cache`]. A breakpoint
/// adds `cache_control` to the last block of the entry it names that takes
/// one (the last `system` block, for a root): a thinking block takes none, so
/// a message with only those is marked at the entry before it, which caches
/// a prefix a little shorter. A root's last `own` blocks are its directory's:
/// where a mark is left, it goes before them, so agents in other directories
/// read from the cache all that comes before. With `changes`, a change of
/// effort is a message after the entry it names. Without, as for a model that
/// takes none ([`takes_effort_changes`]), the last is the parameters' effort,
/// and what was thought after the first is left out, since the provider may
/// refuse thinking whose earlier messages have changed.
/// Nothing is parsed and written again, so what
/// was stored is what is sent, except a message holding a block the API would
/// refuse, which is sent [`acceptable`], and a response holding a server
/// tool use the provider will not answer, which is sent without it
/// ([`answerable`]), a tool result whose tool use is gone, which is sent as
/// what it says ([`paired`]), and a response with no blocks, which is left
/// out.
pub fn body(
    call: &ModelCall,
    base: &[(EntryId, &Entry)],
    own: usize,
    changes: bool,
    purpose: For,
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
    if let Some((stray, _)) = call.efforts.iter().find(|(at, _)| !on_chain(*at)) {
        return Err(RequestError(format!(
            "effort changed at {stray}, which is not on the request's chain"
        )));
    }
    let mut bytes = |id: ValueId| {
        let found = value(id).ok_or_else(|| RequestError(format!("no value {id}")))?;
        match Bytes::held(id, found) {
            Ok(held) => Ok(held.0),
            Err(_) => Err(RequestError(format!(
                "the value stored as {id} has another id"
            ))),
        }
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
    let mut params = bytes(call.params)?;
    if let Some((_, effort)) = call.efforts.last()
        && !changes
    {
        params = crate::with_effort(&params, *effort)
            .ok_or(RequestError("params are not a JSON object".into()))?;
    }
    if purpose == For::Cache {
        let mut asked: serde_json::Map<String, Value> = serde_json::from_slice(&params)
            .map_err(|e| RequestError(format!("params are not a JSON object: {e}")))?;
        asked.insert("max_tokens".into(), 0.into());
        params = Value::Object(asked).to_string().into_bytes();
    }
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
    if let Some((first, _)) = call.efforts.first()
        && !changes
    {
        for (_, (_, content)) in (messages.iter().zip(&mut contents))
            .skip_while(|((id, _), _)| id != first)
            .filter(|(_, (role, _))| *role == Role::Assistant)
        {
            *content = without_thinking(content);
        }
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
            if let Some(at) = mark_at(&contents[i].1, 0)? {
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
        let at = mark_at(&system, 0)?.ok_or_else(|| {
            RequestError("the root's system has no block a breakpoint can mark".into())
        })?;
        let marked = splice(&system, at);
        let room = own > 0 && call.breakpoints.len() < MAX_BREAKPOINTS;
        match if room { mark_at(&system, own)? } else { None } {
            Some(shared) => splice(&marked, shared),
            None => marked,
        }
    } else {
        system
    };

    out.extend_from_slice(&system);
    out.extend_from_slice(b",\"messages\":[");
    // A response with no blocks (the output limit cut its only one) is
    // left out: the provider refuses an empty message, and merges the user
    // messages either side of it.
    let mut wire: Vec<Vec<u8>> = Vec::new();
    for (((id, _), (role, content)), mark) in messages.iter().zip(contents).zip(marks) {
        if content != b"[]" {
            let content = match mark {
                Some(at) => splice(&content, at),
                None => content,
            };
            let role = role.as_str();
            wire.push(
                [
                    format!(r#"{{"role":"{role}","content":"#).as_bytes(),
                    &content,
                    b"}",
                ]
                .concat(),
            );
        }
        let here = (call.efforts.iter()).filter(|(at, _)| changes && at == id);
        wire.extend(here.map(|(_, effort)| effort_change(*effort).to_string().into()));
    }
    out.extend_from_slice(&wire.join(&b','));
    out.push(b']');
    if purpose == For::Answer {
        out.extend_from_slice(b",\"stream\":true");
    }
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
/// offset of the closing brace of the last block that takes one, but for the
/// `after` that end it, or `None` when no block does.
fn mark_at(blocks: &[u8], after: usize) -> Result<Option<usize>, RequestError> {
    let parsed: Vec<&RawValue> = serde_json::from_slice(blocks).map_err(|e| {
        RequestError(format!(
            "a breakpoint's entry is not an array of blocks: {e}"
        ))
    })?;
    let Some(block) = parsed.into_iter().rev().skip(after).find(|b| {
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
/// to, or one a restarted brain sends again, still reads its cache. The plan
/// charges no less for 5 minutes: 3M tokens written for each took it up 1%
/// per 0.7M alike (25 Dec 2026).
fn splice(blocks: &[u8], at: usize) -> Vec<u8> {
    let control: &[u8] = br#","cache_control":{"type":"ephemeral","ttl":"1h"}"#;
    [&blocks[..at], control, &blocks[at..]].concat()
}
