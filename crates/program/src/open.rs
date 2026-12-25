//! `read` and `write`: one tool for one idea, whatever its `path`
//! names. What opens each kind of thing is a tool of its own set ([`KINDS`]),
//! on its own limb: a file is the workspace's, the agent's page the `max`
//! set's, a chat `history`'s, a skill the config's, an earlier call's output
//! or its own settings `meta`'s, a web address the `web` set's.
//!
//! A root declares one definition made from those its agent's sets offer
//! ([`declared`]), so it names only the kinds that agent can open. A call is
//! recorded and routed as the tool for its path's kind ([`runs`]), its input
//! as the model wrote it, and is shown under the name it was called by
//! ([`named`]). A kind the agent's sets lack has no route, so its name is
//! then a file's, as in any program. A root from before this declares each
//! tool by itself, and its calls run as they are named.

use std::collections::{BTreeMap, BTreeSet};

use harness_core::call::{Call, Caller};
use harness_core::context::EntryId;
use harness_core::id::{CALL, CallId, LimbId, TaskId, WORDS, canonical};
use harness_core::limb::{Audience, TEXT, Tool, ToolSet};
use harness_core::role::{Binding, Declared};
use harness_core::state::State;
use harness_core::task::Task;
use harness_core::value::Bytes;
use serde_json::{Value, json};

use crate::history::{CONTEXT, Read};
use crate::meta::{self, OUTPUT, under};
use crate::page::{PAGE_EDIT, PAGE_READ, PAGE_WRITE};
use crate::render::{self, Values, blocks, carried, text};
use crate::settings::{self, SETTINGS_READ, SETTINGS_WRITE};
use crate::web::FETCH;

const READ: &str = "read";
pub(crate) const WRITE: &str = "write";
pub(crate) const EDIT: &str = "edit";
/// The config set's, which a limb runs.
const SKILL: &str = "skill";

/// The page as staged, as a `path` names it, and as Max was last shown it.
pub const STAGED: &str = "page:staged";
pub const SHOWN_PAGE: &str = "page:shown";
/// The page as staged, in a context that holds `edit`. In any other it is a
/// file.
const PAGE: &str = "page";

/// Each tool that opens one kind of thing, and the tool an agent calls for
/// it. No new context holds the two that edit, which run for those that do.
const KINDS: [(&str, &str); 12] = [
    (READ, READ),
    (PAGE_READ, READ),
    (CONTEXT, READ),
    (OUTPUT, READ),
    (SKILL, READ),
    (FETCH, READ),
    (SETTINGS_READ, READ),
    (WRITE, WRITE),
    (PAGE_WRITE, WRITE),
    (SETTINGS_WRITE, WRITE),
    (EDIT, EDIT),
    (PAGE_EDIT, EDIT),
];

/// The most text of one thing a `read` gives, as of a file.
const SHOWN: usize = 64 << 10;

/// The tool an agent calls for what `tool` opens; `tool` for any other.
pub fn whole(tool: &str) -> &str {
    let kind = KINDS.iter().find(|(kind, _)| *kind == tool);
    kind.map_or(tool, |(_, whole)| whole)
}

/// The name `call` was called by: only a call that names a `path` was made
/// by the tool that takes one.
pub fn named<'a>(call: &'a Call, values: Values) -> &'a str {
    match whole(&call.tool) {
        whole if whole == call.tool || path(&values(call.input)).is_none() => &call.tool,
        whole => whole,
    }
}

/// What a call's `path` names. A file's own limb reads it as written.
pub(crate) fn path(input: &[u8]) -> Option<String> {
    let input: Value = serde_json::from_slice(input).ok()?;
    Some(canonical(input["path"].as_str()?))
}

/// The tool a call to `tool` in a context with `binding` runs: for a `path`,
/// that of its kind, if the context has it.
pub fn runs(binding: &Binding, tool: &str, input: &[u8]) -> String {
    let of = |r: &&harness_core::role::Route| r.of.as_deref() == Some(tool);
    let kinds: Vec<&str> = (binding.routes.iter().filter(of))
        .map(|r| r.tool.as_str())
        .collect();
    if kinds.is_empty() {
        return tool.to_owned();
    }
    let named = |path: String| match path == PAGE && binding.limb(PAGE_EDIT).is_some() {
        true => kind(tool, STAGED),
        false => kind(tool, &path),
    };
    (path(input).and_then(named))
        .filter(|kind| kinds.contains(kind))
        .unwrap_or(tool)
        .to_owned()
}

/// The tool that opens what `path` names, unless that is a file.
fn kind(tool: &str, path: &str) -> Option<&'static str> {
    match (tool, path) {
        (READ, STAGED | SHOWN_PAGE) => Some(PAGE_READ),
        (WRITE, STAGED | SHOWN_PAGE) => Some(PAGE_WRITE),
        (EDIT, STAGED | SHOWN_PAGE) => Some(PAGE_EDIT),
        (READ, _) if path.starts_with(settings::AT) => Some(SETTINGS_READ),
        (WRITE, _) if path.starts_with(settings::AT) => Some(SETTINGS_WRITE),
        (READ, _) if path.starts_with("skill:") => Some(SKILL),
        (READ, _) if path.starts_with(CALL) => Some(OUTPUT),
        (READ, _) if path.starts_with("https://") || path.starts_with("http://") => Some(FETCH),
        (READ, _)
            if path.starts_with(WORDS)
                || path.starts_with("chat:")
                || path.parse::<TaskId>().is_ok()
                || path.parse::<EntryId>().is_ok() =>
        {
            Some(CONTEXT)
        }
        _ => None,
    }
}

/// Why a call to `tool` in a context with `binding`, which routes it
/// nowhere, fails.
pub fn unrouted(binding: &Binding, tool: &str, input: &[u8]) -> String {
    match binding.routes.iter().any(|r| r.declared() == tool) {
        true => format!(
            "You hold no file tools, so `{tool}` opens only what its `path` lists, not `{}`.",
            path(input).unwrap_or_default()
        ),
        false => format!("There is no tool `{tool}` in this context."),
    }
}

/// The tool of a set that opens one kind of thing for `read` or `write`:
/// `line` is what that tool's `path` says of it.
pub fn opener(name: &str, line: &str) -> Tool {
    Tool {
        name: name.into(),
        definition: json!({
            "name": name,
            "description": line,
            "input_schema": { "type": "object", "properties": { "path": { "type": "string" } } },
        })
        .to_string(),
        audience: Audience::Agent,
        held: false,
        returns: Some(TEXT.into()),
        shown: None,
    }
}

/// What a root declares of the tools `sets` offer agents: each by itself, but
/// one tool for all that open something.
pub fn declared(sets: &[(LimbId, &ToolSet)]) -> Vec<Declared> {
    let mut found: Vec<(&str, Vec<(LimbId, &Tool)>)> = Vec::new();
    for (limb, set) in sets {
        for tool in (set.tools.iter()).filter(|t| t.audience != Audience::Max) {
            let name = whole(&tool.name);
            let opens = KINDS.iter().any(|(kind, _)| *kind == tool.name);
            match found.iter_mut().find(|(n, _)| opens && *n == name) {
                Some((_, tools)) => tools.push((*limb, tool)),
                None => found.push((name, vec![(*limb, tool)])),
            }
        }
    }
    (found.into_iter())
        .map(|(name, tools)| Declared {
            tool: one(name, &tools),
            runs: (tools.iter())
                .map(|(limb, tool)| (*limb, tool.name.clone()))
                .collect(),
        })
        .collect()
}

/// `name` as one tool: its definition for a file, or the bare one for an
/// agent with none, its `path` listing what else it opens.
fn one(name: &str, tools: &[(LimbId, &Tool)]) -> Tool {
    let file = (tools.iter().map(|(_, t)| *t)).find(|t| t.name == name);
    let lines: Vec<String> = (tools.iter())
        .filter(|(_, t)| t.name != name)
        .filter_map(|(_, t)| {
            let definition: Value = serde_json::from_str(&t.definition).ok()?;
            Some(definition["description"].as_str()?.to_owned())
        })
        .collect();
    if let (Some(file), []) = (file, &lines[..]) {
        return file.clone();
    }
    let mut definition = match file {
        Some(file) => serde_json::from_str(&file.definition).unwrap_or_else(|_| bare(name)),
        None => bare(name),
    };
    let list = format!("\n- {}", lines.join("\n- "));
    definition["input_schema"]["properties"]["path"]["description"] =
        Value::from(match (file, &lines[..]) {
            (Some(_), _) => format!("A file (`./NAME` for one named as below), or:{list}"),
            (None, [line]) => line.clone(),
            (None, _) => format!("One of:{list}"),
        });
    Tool {
        name: name.into(),
        definition: definition.to_string(),
        audience: Audience::Agent,
        held: false,
        returns: Some(match file.and_then(|f| f.returns.as_deref()) {
            Some(returns) if returns != TEXT => format!("{returns}; for anything else, its text"),
            _ => TEXT.into(),
        }),
        shown: tools.iter().find_map(|(_, t)| t.shown.clone()),
    }
}

/// How the words of a `write` that changed nothing begin. A program is not
/// told that the text it meant to replace was not there, so its agent is.
pub const SAME: &str = "Nothing changed";

/// What writing `new` over `old` changed, in lines: `None` for nothing.
pub fn changed(old: &str, new: &str) -> Option<String> {
    if old == new {
        return None;
    }
    let mut counts: BTreeMap<&str, i64> = BTreeMap::new();
    new.split_inclusive('\n')
        .for_each(|l| *counts.entry(l).or_default() += 1);
    old.split_inclusive('\n')
        .for_each(|l| *counts.entry(l).or_default() -= 1);
    let added: i64 = counts.values().filter(|n| **n > 0).sum();
    let removed: i64 = -counts.values().filter(|n| **n < 0).sum::<i64>();
    let said = |n: i64| lines(n.unsigned_abs() as usize);
    Some(match (added, removed) {
        (0, 0) => "the same lines in another order".into(),
        (n, 0) => format!("{} added", said(n)),
        (0, n) => format!("{} removed", said(n)),
        (n, m) => format!("{} added, {m} removed", said(n)),
    })
}

/// `n` lines, in words.
pub fn lines(n: usize) -> String {
    format!("{n} line{}", if n == 1 { "" } else { "s" })
}

/// `name`'s definition where it opens no file.
fn bare(name: &str) -> Value {
    let (description, more, required) = match name {
        WRITE => (
            "Write what `path` names.",
            json!({ "content": { "type": "string" } }),
            json!(["path", "content"]),
        ),
        _ => (
            "Open something and read it. Long text stops at 64 KiB, saying the offset to read on from.",
            json!({
                "offset": { "type": "integer", "description": "The first line to read, from 1." },
                "limit": { "type": "integer", "description": "How many lines to read. Default: to the end." }
            }),
            json!(["path"]),
        ),
    };
    let mut properties = json!({ "path": { "type": "string" } });
    for (key, field) in more.as_object().into_iter().flatten() {
        properties[key] = field.clone();
    }
    json!({
        "name": name,
        "description": description,
        "input_schema": { "type": "object", "properties": properties, "required": required }
    })
}

/// What a `read` gives: the model's content, and its program's text.
pub struct Opened {
    pub model: Bytes,
    pub value: Bytes,
}

impl Opened {
    /// What the call `name`, still running, has `printed`: the last of it,
    /// or from the line `input` asks for. The brain holds the newest of it,
    /// and only since it started, so of a call it was `relaunched` under,
    /// the later part. A program is told so too, in the text it is given.
    fn running(name: &str, printed: &str, relaunched: bool, input: &[u8]) -> Opened {
        let since = match relaunched {
            true => " since the harness restarted under it",
            false => "",
        };
        let what = match printed.trim().is_empty() {
            true => format!("It has printed nothing{since}."),
            false => {
                format!("The last it has printed{since} (`offset` and `limit` give more of it):")
            }
        };
        let head = format!(
            "[harness] {name} is still running: `wait` for its end rather than reading this again and again. {what}"
        );
        let asked: Value = serde_json::from_slice(input).unwrap_or_default();
        let whole = asked["offset"].is_null() && asked["limit"].is_null();
        let (shown, words) = match (whole, render::last(printed)) {
            (false, _) => part(printed, input),
            (true, "") => (Vec::new(), String::new()),
            (true, last) => (vec![text(last)], printed.to_owned()),
        };
        Opened {
            model: blocks(&[vec![text(&head)], shown].concat()),
            value: Bytes::from(Value::from(format!("{head}\n{words}")).to_string()),
        }
    }

    /// `shown` after `heads`, and `words` for a program.
    pub fn blocks(mut heads: Vec<String>, shown: &[Value], words: &str) -> Opened {
        heads.extend(shown.iter().map(Value::to_string));
        Opened {
            model: blocks(&heads),
            value: Bytes::from(Value::from(words).to_string()),
        }
    }

    /// `whole`, from the line `input` asks for, after `heads`.
    pub fn of(mut heads: Vec<String>, whole: &str, input: &[u8]) -> Opened {
        let (shown, words) = part(whole, input);
        heads.extend(shown);
        Opened {
            model: blocks(&heads),
            value: Bytes::from(Value::from(words).to_string()),
        }
    }
}

/// `whole` from the line `input` asks for: the blocks an agent reads, and the
/// words a program is given.
fn part(whole: &str, input: &[u8]) -> (Vec<String>, String) {
    let input: Value = serde_json::from_slice(input).unwrap_or_default();
    let number = |key: &str| (input[key].as_u64()).and_then(|n| usize::try_from(n).ok());
    let first = number("offset").unwrap_or(1).max(1);
    let lines: Vec<&str> = (whole.split_inclusive('\n').skip(first - 1))
        .take(number("limit").unwrap_or(usize::MAX))
        .collect();
    let mut said = Vec::new();
    if first > 1 || number("limit").is_some() {
        let all = whole.lines().count();
        said.push(text(&format!("[from line {first} of {all}]")));
    }
    said.push(text(&shown(&lines, first)));
    (said, lines.concat())
}

/// `lines`, the first being line `first`, up to [`SHOWN`].
fn shown(lines: &[&str], first: usize) -> String {
    let mut said = String::new();
    for (n, line) in (first..).zip(lines) {
        if said.len() + line.len() <= SHOWN {
            said.push_str(line);
            continue;
        }
        if said.is_empty() {
            let end = (0..=SHOWN).rev().find(|i| line.is_char_boundary(*i));
            let cut = &line[..end.unwrap_or(0)];
            return format!(
                "{cut}\n[line {n} goes on for {} more bytes than a read returns (64 KiB); {}]",
                line.len() - cut.len(),
                match lines.len() {
                    1 => "it is the last".into(),
                    _ => format!("read on with offset {}", n + 1),
                }
            );
        }
        return format!(
            "{said}[stopped before line {n}: a read returns at most 64 KiB; read on with offset {n}]"
        );
    }
    match said.is_empty() {
        true => "(nothing)".into(),
        false => said,
    }
}

/// An earlier call's whole output, headed by what the call was: one `task`
/// or an agent under it made, or one in the context `task` was forked with,
/// or else, for a task that can read any chat, where it finds their labels,
/// anyone's.
/// Of a command still running, what it has printed, as `so_far` gives it.
pub fn output(
    state: &State,
    read: Read,
    values: Values,
    so_far: &dyn Fn(CallId) -> Option<String>,
    task: &Task,
    input: &[u8],
) -> Result<Opened, String> {
    let label = path(input).ok_or("`path` must be a call's label")?;
    let context: BTreeSet<EntryId> = (task.head().map(|h| state.context(h)))
        .into_iter()
        .flatten()
        .map(|(id, _)| id)
        .collect();
    let seen = |id: CallId| {
        under(state, id, task.id) || state.origin(id).is_some_and(|e| context.contains(&e))
    };
    let reads_chats = (task.context()).is_some_and(|c| c.binding.limb(CONTEXT).is_some());
    let (call, record) = (state.labelled(&label))
        .filter(|(id, _)| reads_chats || seen(*id))
        .max_by_key(|(id, _)| (seen(*id), *id))
        .ok_or_else(|| match reads_chats {
            true => format!("no call is labelled `{label}`"),
            false => format!("no call of yours, or of an agent you started, is labelled `{label}`"),
        })?;
    let Some(outcome) = record.outcome() else {
        let on_a_limb = (record.dispatched).filter(|d| d.first_to.is_some());
        let (sent, printed) =
            (on_a_limb.zip(so_far(call))).ok_or_else(|| format!("`{label}` is still running"))?;
        let relaunched = (state.launch()).is_some_and(|(at, _)| at.seq > sent.first.seq);
        let name = meta::background_name(state, call);
        return Ok(Opened::running(&name, &printed, relaunched, input));
    };
    let mut said = carried(state, values, "[harness] The", call).into_iter();
    let head = said.next().unwrap_or_default();
    let kept = outcome.seen().and_then(|o| o.full).and_then(read);
    // What isn't text, such as an image, comes as it is.
    let (texts, others): (Vec<Value>, Vec<Value>) = said
        .filter_map(|b| serde_json::from_str::<Value>(&b).ok())
        .partition(|b| b["text"].is_string());
    let whole = match kept.map(String::from_utf8) {
        Some(Ok(whole)) => whole,
        _ => (texts.iter().filter_map(|b| b["text"].as_str()))
            .collect::<Vec<_>>()
            .join("\n"),
    };
    let heads = [head]
        .into_iter()
        .chain(others.iter().map(Value::to_string));
    Ok(Opened::of(heads.collect(), &whole, input))
}

/// Whether a program made `call`, so it is given a value.
pub fn programs(call: &Call) -> bool {
    matches!(call.caller, Caller::Program { .. })
}
