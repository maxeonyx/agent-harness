//! Finding a chat by its name or by what was said in it: `/find?q=<words>`,
//! read off the fold like a context, through the [`Index`] the brain's
//! `history` set searches too. And finding words in one chat,
//! `/find/TASK?q=<words>`: everywhere in what its log draws ([`Log`]),
//! contexts its compactions replaced and folded tool calls included
//! ([`places`]).

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

use harness_core::context::{Entry, EntryId, Role};
use harness_core::id::{TaskId, Timestamp, ValueId};
use harness_core::message::MESSAGE;
use harness_core::state::{State, Waiting};
use harness_program::history::{Index, LIMIT, Log};
use harness_program::letters::bare;
use harness_program::meta;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use regex::Regex;
use serde_json::{Value, json};

/// The chats `query` finds: those `folded` away (each by its fold's root,
/// whose tab holds no row of it) that are named so, then those whose words
/// hold it, each with how many of its entries do and a snippet of the
/// newest. Of either, Max's own come first, then the latest.
pub fn find(
    index: &Index,
    state: &State,
    folded: &BTreeMap<TaskId, TaskId>,
    query: &str,
    read: &dyn Fn(ValueId) -> Option<Vec<u8>>,
) -> Value {
    let query = bare(query.trim());
    if query.is_empty() {
        return json!([]);
    }
    let others = |task: TaskId| state.owner(task).is_some();
    let hit = |task: TaskId, at: Option<Timestamp>| {
        json!({
            "task": task.to_string(),
            "name": state.task(task).map(|t| &t.name),
            "folded": folded.get(&task).map(|root| root.to_string()),
            "at": at.map(|at| at.0),
        })
    };

    let mut named: Vec<(TaskId, Timestamp)> = (folded.iter())
        .filter(|(task, root)| task != root)
        .filter(|(task, _)| (state.task(**task)).is_some_and(|t| bare(&t.name).contains(&query)))
        .filter_map(|(task, _)| match state.waiting_on(*task)? {
            Waiting::Done { since } => Some((*task, since)),
            _ => None,
        })
        .collect();
    named.sort_by_key(|&(task, ended)| (others(task), Reverse(ended)));
    named.truncate(LIMIT);

    let mut said = index.chats(state, &query, read);
    said.sort_by_key(|hit| others(hit.task));
    said.truncate(LIMIT);

    let named = named
        .into_iter()
        .map(|(task, ended)| hit(task, Some(ended)));
    let said = said.into_iter().map(|h| {
        let snippet = index.snippet(&h, read);
        let mut hit = hit(h.task, h.said);
        hit["entry"] = json!(h.entry.map(|e| e.to_string()));
        hit["hits"] = json!(h.hits);
        hit["snippet"] = json!({
            "before": snippet.before,
            "match": snippet.matched,
            "after": snippet.after,
        });
        hit
    });
    named.chain(said).collect()
}

/// The longest value a call returned that the page draws in place of the cut
/// of it the agent read (`log.js`, `DRAWN`).
const DRAWN: usize = 1 << 20;
/// Between two pieces of text the page draws apart, which no match crosses.
const APART: char = '\0';

/// Where in an entry a match is, as the page looks for it (`find.js`).
#[derive(Clone, Copy)]
enum At {
    /// Its own words: a reply, Max's, a note.
    Words,
    /// Its thinking.
    Thought,
    /// The line saying what a tool call is for.
    Summary,
    /// What a tool call was given.
    Input,
    /// What a tool call returned.
    Result,
    /// The reply Max's Stop cut after it.
    Cut,
}

impl At {
    fn name(self) -> &'static str {
        match self {
            At::Words => "words",
            At::Thought => "thought",
            At::Summary => "summary",
            At::Input => "input",
            At::Result => "result",
            At::Cut => "cut",
        }
    }
}

/// Every place in `log` that holds `query`, in the order it is read. Words
/// match by their bare letters ([`bare`]), whatever white space is between
/// them, in the text as it is drawn: Markdown without its marks. `by` is who wrote each block of
/// an entry the harness sent, as [`crate::authors`] says it, and `cuts` the
/// replies his Stop cut, by the entry each followed.
///
/// `contexts` are the log's, each `[the context it is in, its carry]`, and
/// `places` each `[context, entry, where, tool use, how many]`.
pub fn places(
    log: &Log,
    query: &str,
    read: &dyn Fn(ValueId) -> Option<Vec<u8>>,
    by: &dyn Fn(EntryId) -> Option<Value>,
    cuts: &dyn Fn(EntryId) -> Option<String>,
) -> Value {
    let mut places = Vec::new();
    if let Some(query) = matcher(query) {
        // The tool each use named, for how its result is drawn.
        let mut tools = HashMap::new();
        for (context, id, entry) in &log.entries {
            let Entry::Message { message, .. } = entry else {
                continue;
            };
            let blocks = read(message.content)
                .map(|b| blocks(&b))
                .unwrap_or_default();
            let mut found = |at: At, tool: Option<&str>, text: &str| {
                let n = query.find_iter(&bare(text)).count();
                if n > 0 {
                    places.push(json!([context, id.to_string(), at.name(), tool, n]));
                }
            };
            match message.role {
                Role::Assistant => said(&blocks, &mut tools, &mut found),
                Role::User => sent(&blocks, by(*id), &tools, read, &mut found),
            }
            if *context == 0
                && let Some(cut) = cuts(*id)
            {
                found(At::Cut, None, &plain(&cut));
            }
        }
    }
    let contexts = log
        .contexts
        .iter()
        .map(|inside| inside.map(|(context, carry)| json!([context, carry.to_string()])));
    json!({ "contexts": contexts.collect::<Vec<_>>(), "places": places })
}

/// What a message's content is made of: its blocks, or its text as one.
fn blocks(content: &[u8]) -> Vec<Value> {
    match serde_json::from_slice(content) {
        Ok(Value::Array(blocks)) => blocks,
        Ok(Value::String(text)) => vec![json!({"type": "text", "text": text})],
        _ => vec![json!({"type": "text", "text": String::from_utf8_lossy(content)})],
    }
}

/// What an agent's turn draws: runs of text as one passage, its thinking and
/// its calls.
fn said(
    blocks: &[Value],
    tools: &mut HashMap<String, String>,
    found: &mut dyn FnMut(At, Option<&str>, &str),
) {
    let mut words = String::new();
    for block in blocks {
        let text = |field: &str| block[field].as_str().unwrap_or_default();
        match text("type") {
            "text" => {
                words.push_str(text("text"));
                continue;
            }
            "thinking" => found(At::Thought, None, text("thinking")),
            "tool_use" | "server_tool_use" => {
                let (id, name, mut input) = (text("id"), text("name"), block["input"].clone());
                // What it tells Max is drawn as its words (`log.js`, `toHim`).
                if name == MESSAGE && input["to"] == meta::HIM {
                    words.push_str("\n\n");
                    words.push_str(input["words"].as_str().unwrap_or_default());
                    continue;
                }
                tools.insert(id.into(), name.into());
                let inner = (name == "background")
                    .then(|| input.pointer_mut("/input/summary").map(Value::take))
                    .flatten();
                let summary = input.as_object_mut().and_then(|i| i.remove("summary"));
                // A compaction from before `carry` has its text here.
                if name.starts_with("compact") && input["carry"].is_null() {
                    input["carry"] = summary.unwrap_or_default();
                } else if let Some(s) = [summary, inner].iter().flatten().find_map(Value::as_str) {
                    found(At::Summary, Some(id), s);
                }
                found(At::Input, Some(id), &fields(&input));
            }
            "web_search_tool_result" | "web_fetch_tool_result" => {
                let content = &block["content"];
                let list = content.as_array().cloned();
                let titles: Vec<&str> = (list.as_deref().unwrap_or(std::slice::from_ref(content)))
                    .iter()
                    .filter_map(|c| c["title"].as_str().or(c["content"]["title"].as_str()))
                    .collect();
                let titles = titles.join(&APART.to_string());
                found(At::Result, Some(text("tool_use_id")), &titles);
            }
            _ => {}
        }
    }
    found(At::Words, None, &plain(&words));
}

/// What the harness sent draws: Max's words, notes, and calls' results.
fn sent(
    blocks: &[Value],
    by: Option<Value>,
    tools: &HashMap<String, String>,
    read: &dyn Fn(ValueId) -> Option<Vec<u8>>,
    found: &mut dyn FnMut(At, Option<&str>, &str),
) {
    let mut words = String::new();
    for (i, block) in blocks.iter().enumerate() {
        let by = by.as_ref().map_or(&Value::Null, |by| &by[i]);
        if block["type"] == "tool_result" {
            let id = block["tool_use_id"].as_str().unwrap_or_default();
            let whole = (by["whole"].as_str())
                .and_then(|id| read(id.parse().ok()?))
                .filter(|b| b.len() <= DRAWN);
            let text = match whole {
                Some(whole) => String::from_utf8_lossy(&whole).into_owned(),
                None => returned(&block["content"], tools.get(id).map(String::as_str)),
            };
            found(At::Result, Some(id), &text);
            continue;
        }
        let Some(text) = block["text"].as_str().filter(|_| by["by"] != "label") else {
            continue;
        };
        words.push(APART);
        match by["by"] == "max" {
            true => words.push_str(text),
            false => {
                let text = text.strip_prefix("[harness] ").unwrap_or(text);
                words.push_str(&plain(text.strip_prefix(CARRIED).unwrap_or(text)));
            }
        }
    }
    found(At::Words, None, &words);
}

/// The harness's label over what an agent carried, which the page leaves out.
const CARRIED: &str = "What you carried:\n\n";

/// A call's result as its row draws it: agents' parts as prose, data by its
/// fields, anything else as it is.
fn returned(content: &Value, tool: Option<&str>) -> String {
    let text = match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => {
            let texts: Vec<&str> = blocks.iter().filter_map(|b| b["text"].as_str()).collect();
            texts.join("\n")
        }
        _ => String::new(),
    };
    if tool == Some("spawn") {
        return plain(&text);
    }
    match text.trim_start().starts_with(['{', '[']) {
        true => match serde_json::from_str::<Value>(&text) {
            Ok(data) => fields(&data),
            Err(_) => text,
        },
        false => text,
    }
}

/// The fields whose text the page draws as Markdown (`log.js`, `WORDS`).
const WORDS: [&str; 8] = [
    "mandate",
    "brief",
    "note",
    "text",
    "message",
    "question",
    "prompt",
    "description",
];

/// Data as the page draws it (`log.js`, `readable`): each field's value apart.
fn fields(value: &Value) -> String {
    fn each(value: &Value, key: &str, out: &mut String) {
        match value {
            Value::Null => {}
            Value::String(text) if WORDS.contains(&key) => out.push_str(&plain(text)),
            Value::String(text) => out.push_str(text),
            Value::Array(items) => items.iter().for_each(|v| each(v, "", out)),
            Value::Object(fields) => fields.iter().for_each(|(k, v)| each(v, k, out)),
            Value::Bool(_) | Value::Number(_) => out.push_str(&value.to_string()),
        }
        out.push(APART);
    }
    let mut out = String::new();
    each(value, "", &mut out);
    out
}

/// Markdown's words as they are drawn, each block apart.
fn plain(markdown: &str) -> String {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut out = String::with_capacity(markdown.len());
    for event in Parser::new_ext(markdown, options) {
        match event {
            Event::Text(t) | Event::Code(t) | Event::InlineHtml(t) | Event::Html(t) => {
                out.push_str(&t);
            }
            Event::SoftBreak | Event::HardBreak => out.push('\n'),
            Event::Start(Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. })
            | Event::End(
                TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link,
            ) => {}
            _ => out.push(APART),
        }
    }
    out
}

/// What in bare text matches `query`: its words, with any white space between
/// them. None for no words, or too many for one pattern.
fn matcher(query: &str) -> Option<Regex> {
    let query = bare(query);
    let words: Vec<String> = query.split_whitespace().map(regex::escape).collect();
    (!words.is_empty())
        .then(|| Regex::new(&words.join(r"\s+")).ok())
        .flatten()
}

/// A query parameter as typed: `+` and `%XX` decoded.
pub fn decode(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let mut bytes = s.bytes();
    while let Some(b) = bytes.next() {
        match b {
            b'+' => out.push(b' '),
            b'%' => {
                let hex: Vec<u8> = bytes.by_ref().take(2).collect();
                match std::str::from_utf8(&hex)
                    .ok()
                    .and_then(|h| u8::from_str_radix(h, 16).ok())
                {
                    Some(v) => out.push(v),
                    None => out.extend(b"%".iter().chain(&hex)),
                }
            }
            b => out.push(b),
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
