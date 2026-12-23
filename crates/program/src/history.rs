//! The `history` tool set, which the brain offers: reading the harness's
//! chats, every agent's and Max's words in them. `find` lists where some
//! words were said, newest first, with when; `context`, which `read` runs
//! ([`crate::open`]), shows one chat as text, from its end. The face's `/find` searches the same [`Index`].
//!
//! What is searched is each message's text blocks, Max's and the agents';
//! tool inputs and results are not what was said. Each task is searched in
//! the entries it added itself: a fork's inherited prefix is its parent's,
//! so a match there names the chat it was said in, once. Max's words are
//! also searched as he said them, each time he said them, here or in
//! another tool ([`State::sayings`]), so a hit in them names him, his label
//! and each place: the chat he said them to, or the other tool's session,
//! entry and directory. Times from another machine are on its clock, so
//! the order across machines is as good as their clocks agree.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use harness_core::context::{Entry, EntryId, Rendered, Role};
use harness_core::delivery::Content;
use harness_core::id::{Digest, LimbId, TaskId, Timestamp, ValueId, WORDS, canonical};
use harness_core::limb::{Audience, Instruction, TEXT, Tool, ToolSet};
use harness_core::outside::Source;
use harness_core::resource::{Observation, ResourceKey, Version};
use harness_core::state::State;
use harness_core::task::Origin;
use harness_core::value::Bytes;
use harness_core::words::{Place, Saying};
use serde_json::{Value, json};

use crate::meta;
use crate::open::opener;
use crate::render::{blocks, label, text};

/// The tool set's name, as roles hold it.
pub const SET: &str = "history";
pub const FIND: &str = "find";
pub const CONTEXT: &str = "context";

/// The most hits one search lists.
const LIMIT: usize = 30;
/// How much of the text around a match a snippet shows, in characters.
const BEFORE: usize = 60;
const AFTER: usize = 100;
/// About how much of a chat one `context` shows, in characters.
const PAGE: usize = 40_000;
/// How much of a tool's input or result `context` shows.
const TOOL: usize = 400;
/// How much of the message Max was answering `context` shows with his
/// words, from its end: enough to read a "yes" by.
const ANSWERED: usize = 600;
/// How many of the times Max said the same words `context` shows.
const TIMES: usize = 3;

/// What the set says of itself in an agent's `system`.
const INSTRUCTIONS: &str = "`find` searches the harness's chats: every agent's work, and Max's words in them and in other tools. \
It lists where some words were said, newest first, with when: each chat with the entry they were last said at, and \
Max's own words under their `max:…` labels; `max_only` narrows it to his words. `read` opens what it lists: a chat by \
its name or its task's id, up to an entry by that entry's id, and Max's words by their label.";

/// A value's bytes, if the store has them.
pub type Read<'a> = &'a dyn Fn(ValueId) -> Option<Vec<u8>>;
/// A time as an agent is told it, in Max's zone.
pub type Local<'a> = &'a dyn Fn(Timestamp) -> String;

/// The set as the brain `limb` offers it.
pub fn set(limb: LimbId) -> ToolSet {
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| Tool {
        name: name.into(),
        definition: json!({
            "name": name,
            "description": description,
            "input_schema": { "type": "object", "properties": properties, "required": required },
        })
        .to_string(),
        audience: Audience::Agent,
        held: false,
        returns: Some(TEXT.into()),
        shown: None,
    };
    ToolSet {
        sight: Default::default(),
        name: SET.into(),
        instructions: vec![Instruction {
            with: None,
            fault: false,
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
                FIND,
                "List where some words were said in the harness's chats, newest first: each chat, the entry \
they were last said at and when, and Max's own words under their labels.",
                json!({
                    "words": { "type": "string", "description": "What was said, matched case-insensitively." },
                    "max_only": { "type": "boolean", "description": "Only Max's own words." },
                }),
                &["words"],
            ),
            opener(
                CONTEXT,
                "`max:…`, a label of Max's words: those words in full, with when he wrote them, where, and what he was answering.\n\
- `chat:NAME`, or a task's or an entry's id: that chat as text, its latest entries up to a page, and where to read on.",
            ),
        ],
    }
}

/// Each value's text as said, and lowercased char for char, so a match's
/// position in one is its position in the other. A value never changes,
/// so its text is read from the store once and kept.
#[derive(Default)]
pub struct Index(Mutex<HashMap<ValueId, Arc<Words>>>);

struct Words {
    text: Vec<char>,
    lower: String,
}

/// A chat whose own words hold a search.
pub struct Hit {
    pub task: TaskId,
    /// The newest entry that holds them; none for a task not read yet,
    /// whose mandate holds them.
    pub entry: Option<EntryId>,
    /// How many of its entries do.
    pub hits: usize,
    pub snippet: Snippet,
}

/// The text around a match, on one line.
pub struct Snippet {
    pub before: String,
    pub matched: String,
    pub after: String,
}

/// Each task's own words: each message's entry, none for a mandate not
/// read yet, and what it holds.
pub type OwnWords = Vec<(TaskId, Vec<(Option<EntryId>, ValueId)>)>;

/// What a chat's log draws, in the order it is read: the task's context, and
/// above each compaction's carry the context it replaced, from where it
/// resumed on, as that one drew its own compactions.
#[derive(Default)]
pub struct Log<'a> {
    /// Each context: the one it is drawn inside, by its place here, and the
    /// carry it is drawn above; none for the task's own, which is first.
    pub contexts: Vec<Option<(usize, EntryId)>>,
    /// Each entry drawn, with the context it is drawn in.
    pub entries: Vec<(usize, EntryId, &'a Entry)>,
}

/// The log of the chat whose context ends at `head`.
pub fn log(state: &State, head: EntryId) -> Log<'_> {
    let mut log = Log::default();
    draw(state, &mut log, head, None, None);
    log
}

/// The context ending at `head`, after entry `onto` if it holds it, into `log`.
fn draw<'a>(
    state: &'a State,
    log: &mut Log<'a>,
    head: EntryId,
    onto: Option<EntryId>,
    inside: Option<(usize, EntryId)>,
) {
    let this = log.contexts.len();
    log.contexts.push(inside);
    let chain = state.context(head);
    let start = chain.iter().position(|(id, _)| Some(*id) == onto);
    let start = start.map_or(0, |at| at + 1);
    for (i, &(id, entry)) in chain.iter().enumerate().skip(start) {
        // A fresh context's compaction is drawn above its root; one back to
        // a checkpoint, between the checkpoint and the carry.
        let (carry, onto) = match entry {
            Entry::Root(_) => (chain.get(i + 1).map(|(id, _)| *id), None),
            Entry::Message { .. } => match i.checked_sub(1).map(|i| chain[i]) {
                Some((before, Entry::Message { .. })) => (Some(id), Some(before)),
                _ => (None, None),
            },
        };
        if let Some(carry) = carry
            && let Some(compacted) = state.compacted(carry)
        {
            draw(state, log, compacted.from, onto, Some((this, carry)));
        }
        log.entries.push((this, id, entry));
    }
}

/// The entries of the context ending at `head` that `claimed` lacks, and if
/// `replaced`, of those its compactions replaced, in the order they are read,
/// claimed. What is above a claimed entry is claimed, so no walk goes past
/// one.
fn claim<'a>(
    state: &'a State,
    head: EntryId,
    claimed: &mut HashSet<EntryId>,
    into: &mut Vec<(EntryId, &'a Entry)>,
    replaced: bool,
) {
    let mut chain = Vec::new();
    let mut next = Some(head);
    while let Some((id, entry)) = next.and_then(|id| Some((id, state.entry(id)?)))
        && claimed.insert(id)
    {
        chain.push((id, entry));
        next = entry.parent();
    }
    for (id, entry) in chain.into_iter().rev() {
        if replaced && let Some(compacted) = state.compacted(id) {
            claim(state, compacted.from, claimed, into, replaced);
        }
        into.push((id, entry));
    }
}

/// Each task's own message entries, oldest task first: with `replaced`, those
/// a compaction replaced too, whose text can take seconds to read the first
/// time, so not on the brain's own thread. A task that has
/// added none has not read its mandate yet, so the mandate stands for them.
pub fn own_entries(state: &State, replaced: bool) -> OwnWords {
    let mut tasks: Vec<_> = state.tasks().collect();
    tasks.sort_by_key(|t| t.created.seq.n);
    let mut claimed = HashSet::new();
    tasks
        .into_iter()
        .map(|t| {
            let mut entries = Vec::new();
            if let Some(head) = t.head() {
                claim(state, head, &mut claimed, &mut entries, replaced);
            }
            let mut own: Vec<_> = (entries.into_iter())
                .filter_map(|(id, entry)| match entry {
                    Entry::Message { message, .. } => Some((Some(id), message.content)),
                    Entry::Root(_) => None,
                })
                .collect();
            if own.is_empty() {
                own.push((None, t.mandate.text));
            }
            (t.id, own)
        })
        .collect()
}

impl Index {
    /// The chats whose own words hold `query`, newest first.
    pub fn chats(&self, tasks: OwnWords, query: &str, read: Read) -> Vec<Hit> {
        let query = lower(query.trim());
        if query.is_empty() {
            return Vec::new();
        }
        let mut found = Vec::new();
        for (task, entries) in tasks.into_iter().rev() {
            let mut hits = entries.iter().filter_map(|&(id, content)| {
                let (words, at) = self.matches(content, &query, read)?;
                Some((id, words, at))
            });
            let Some((entry, words, at)) = hits.next_back() else {
                continue;
            };
            found.push(Hit {
                task,
                entry,
                snippet: snippet(&words.text, at, query.chars().count()),
                hits: hits.count() + 1,
            });
            if found.len() == LIMIT {
                break;
            }
        }
        found
    }

    /// The text of `value` and where `query` (lowercased) first is in it,
    /// in chars, if it is.
    fn matches(&self, value: ValueId, query: &str, read: Read) -> Option<(Arc<Words>, usize)> {
        let words = self.words(value, read)?;
        let at = words.lower.find(query)?;
        let at = words.lower[..at].chars().count();
        Some((words, at))
    }

    fn words(&self, value: ValueId, read: Read) -> Option<Arc<Words>> {
        if let Some(w) = self.0.lock().unwrap_or_else(|e| e.into_inner()).get(&value) {
            return Some(w.clone());
        }
        let text = said(&read(value)?);
        let words = Arc::new(Words {
            lower: lower(&text),
            text: text.chars().collect(),
        });
        let mut cache = self.0.lock().unwrap_or_else(|e| e.into_inner());
        cache.insert(value, words.clone());
        Some(words)
    }
}

/// One place some words were said: what `find` lists.
struct Found {
    at: Option<Timestamp>,
    /// Who said them where, as one line.
    said: String,
    snippet: Snippet,
}

/// An agent's `find`: Max's words and the chats that hold `words`, newest
/// first.
pub fn find(
    state: &State,
    index: &Index,
    read: Read,
    local: Local,
    input: &[u8],
) -> Result<Bytes, String> {
    let input: Value = serde_json::from_slice(input).map_err(|e| format!("invalid input: {e}"))?;
    let words = input["words"].as_str().unwrap_or("").trim();
    if words.is_empty() {
        return Err("`words` must say what to find".into());
    }
    let query = lower(words);
    let mut found: Vec<Found> = (state.sayings().into_iter())
        .filter_map(|saying| {
            let (text, at) = index.matches(saying.id.words, &query, read)?;
            Some(Found {
                at: Some(saying.id.at),
                said: format!(
                    "Max (`{}`) {}",
                    label(saying.id.words),
                    places(state, &saying)
                ),
                snippet: snippet(&text.text, at, query.chars().count()),
            })
        })
        .collect();
    if input["max_only"] != json!(true) {
        let hits = index.chats(own_entries(state, false), words, read);
        found.extend(hits.into_iter().map(|hit| {
            let places = match hit.hits {
                1 => String::new(),
                n => format!(", {n} places"),
            };
            let (at, place) = match hit.entry {
                Some(e) => (
                    dated(state, hit.task, e),
                    format!("the newest at entry {e}"),
                ),
                None => (
                    state.task(hit.task).map(|t| t.created.at),
                    "in its mandate, not read yet".to_owned(),
                ),
            };
            Found {
                at,
                said: format!("{}{places}, {place}", chat(state, hit.task)),
                snippet: hit.snippet,
            }
        }));
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.at));
    found.truncate(LIMIT);
    if found.is_empty() {
        return Ok(blocks(&[text(&format!("Nothing said holds \"{words}\"."))]));
    }
    let mut said = format!("Where \"{words}\" was said, newest first:");
    for f in found {
        let when = f.at.map_or_else(|| "undated".to_owned(), local);
        let Snippet {
            before,
            matched,
            after,
        } = f.snippet;
        said.push_str(&format!(
            "\n\n{when} · {}\n  {before}«{matched}»{after}",
            f.said
        ));
    }
    Ok(blocks(&[text(&said)]))
}

/// What `read` gives of a chat or of Max's words: a chat as text from its end, up to a page, or
/// Max's words under some labels in full.
pub fn context(state: &State, read: Read, local: Local, input: &[u8]) -> Result<Bytes, String> {
    serde_json::from_slice::<Value>(input).map_err(|e| format!("invalid input: {e}"))?;
    let at = labels(input);
    if at.iter().any(|at| at.starts_with(WORDS)) {
        return his(state, read, local, &at);
    }
    let [at] = &at[..] else {
        return Err("name one chat, or labels of Max's words".into());
    };
    let at = at.strip_prefix("chat:").unwrap_or(at);
    let mut others = String::new();
    let (task, head) = match (at.parse::<TaskId>(), at.parse::<EntryId>()) {
        (Ok(task), _) => {
            let t = state.task(task).ok_or(format!("no task is `{at}`"))?;
            (
                task,
                t.head()
                    .ok_or(format!("the task `{at}` has no context yet"))?,
            )
        }
        (_, Ok(entry)) => {
            let task = (state.tasks())
                .filter_map(|t| Some((t.id, t.head()?)))
                .find(|(_, head)| state.context(*head).iter().any(|(id, _)| *id == entry))
                .map(|(task, _)| task)
                .ok_or(format!("no chat holds the entry `{at}`"))?;
            (task, entry)
        }
        _ => {
            let mut named: Vec<_> = (state.tasks())
                .filter_map(|t| Some((t.called(at)?, t, t.head()?)))
                .collect();
            named.sort_by_key(|(called, t, _)| (*called, t.created.seq.n));
            let (_, newest, head) = named.pop().ok_or(format!(
                "no chat is named `{at}`, and it is no task's or entry's id"
            ))?;
            if let Some(now) = meta::now_called(newest, at) {
                others = format!(" {now}");
            }
            if !named.is_empty() {
                let ids: Vec<String> = (named.iter().rev().take(LIMIT))
                    .map(|(_, t, _)| t.id.to_string())
                    .collect();
                others.push_str(&format!(
                    " The newest of that name; the others: {}.",
                    ids.join(", ")
                ));
            }
            (newest.id, head)
        }
    };
    let chain = state.context(head);
    let dates = dates(state, &chain);
    let mut shown = Vec::new();
    let mut size = 0;
    let mut earlier = None;
    for (i, (id, entry)) in chain.iter().enumerate().rev() {
        let Entry::Message { message, .. } = entry else {
            continue;
        };
        let body = rendered(&read(message.content).unwrap_or_default());
        if size > 0 && size + body.len() > PAGE {
            earlier = Some(*id);
            break;
        }
        size += body.len();
        let when = dates[i].map_or_else(|| "undated".to_owned(), local);
        shown.push(format!("— {} · {when}\n{body}", message.role.as_str()));
    }
    shown.reverse();
    let mut said = format!("{}, up to entry {head}:{others}", chat(state, task));
    if let Some(e) = earlier {
        said.push_str(&format!(
            " its latest {} entries; for earlier ones, read `{e}`.",
            shown.len()
        ));
    }
    Ok(blocks(&[text(&said), text(&shown.join("\n\n"))]))
}

/// What a call names: its `path`, or, as a context from before
/// [`crate::open`] writes it, one thing or a list of them in `at`, which may
/// come as the JSON text of a list.
pub(crate) fn labels(input: &[u8]) -> Vec<String> {
    let input: Value = serde_json::from_slice(input).unwrap_or_default();
    let list = |v: &Value| -> Option<Vec<String>> {
        let named = v.as_array()?.iter().filter_map(Value::as_str);
        Some(named.map(canonical).collect())
    };
    if let Some(path) = input["path"].as_str() {
        return vec![canonical(path)];
    }
    let at = &input["at"];
    let written = || serde_json::from_str::<Value>(at.as_str()?).ok();
    list(at)
        .or_else(|| list(&written()?))
        .unwrap_or_else(|| at.as_str().map(canonical).into_iter().collect())
}

/// Max's words under each of `labels`, in full, after when he wrote them,
/// where, and what he was answering. A label that names none says so in its
/// place; none that names any is a failure.
fn his(state: &State, read: Read, local: Local, labels: &[String]) -> Result<Bytes, String> {
    let sayings = state.sayings();
    let mut said = Vec::new();
    let mut unknown = Vec::new();
    for at in labels {
        let times: Vec<&Saying> = (sayings.iter())
            .filter(|s| label(s.id.words) == *at)
            .collect();
        let Some(last) = times.last() else {
            let none = format!("none of Max's words are labelled `{at}`");
            said.push(text(&none));
            unknown.push(none);
            continue;
        };
        let shown = times.len().saturating_sub(TIMES);
        let when: Vec<String> = (times[shown..].iter())
            .map(|s| {
                format!(
                    "{} on {}{}",
                    places(state, s),
                    local(s.id.at),
                    answering(state, read, s).map_or_else(String::new, |a| format!(", {a}"))
                )
            })
            .collect();
        let often = match shown {
            0 => String::new(),
            _ => format!(", {} times, the latest {TIMES}", times.len()),
        };
        said.push(text(&format!(
            "Max wrote this{often} {} (`{at}`):",
            when.join("; and ")
        )));
        said.push(text(
            &read(last.id.words)
                .map(|b| self::said(&b))
                .unwrap_or_default(),
        ));
    }
    match unknown.len() == labels.len() {
        true => Err(unknown.join("; ")),
        false => Ok(blocks(&said)),
    }
}

/// What Max was answering when he said something to a chat of this brain:
/// the end of the agent's last message before it, and the page it had
/// presented with it. `None` where he was answering nothing.
fn answering(state: &State, read: Read, saying: &Saying) -> Option<String> {
    let here = Source::here();
    let task = (saying.places.iter())
        .filter(|p| p.thing.source == here)
        .find_map(|p| state.task(p.thing.name.parse().ok()?))?;
    let words = saying.id.words;
    let delivery = (state.deliveries())
        .find(|d| {
            d.delivery.to == task.id
                && d.at.at == saying.id.at
                && d.delivery.content == Content::Words(words)
        })
        .map(|d| d.delivery.id);
    // The entry he had last been shown: what the request that read his words
    // answers on, or the chat's head where none has yet. What began the
    // chat answers what it continues, if anything.
    let mut next = match (delivery, &task.origin) {
        (Some(id), _) => (state.model_calls())
            .find(|(_, m)| {
                (m.call.renders.iter()).any(|s| matches!(s.from, Rendered::Delivery(d) if d == id))
            })
            .map(|(_, m)| m.call.base)
            .or(task.head()),
        (None, Origin::Resume { from } | Origin::Aside { from }) => state.task(*from)?.head(),
        (None, _) => None,
    };
    let mut page = None;
    while let Some(id) = next {
        if state.presented(id) && page.is_none() {
            let versions = &state.page(state.page_of(task.id))?.versions;
            page = versions.iter().rfind(|v| v.at <= saying.id.at);
        }
        next = match state.compacted(id) {
            Some(compacted) => Some(compacted.from),
            None => state.entry(id).and_then(Entry::parent),
        };
        let Some(Entry::Message { message, .. }) = state.entry(id) else {
            continue;
        };
        let seen = match message.role {
            Role::Assistant => said(&read(message.content).unwrap_or_default()),
            Role::User => continue,
        };
        if seen.trim().is_empty() {
            continue;
        }
        let from = seen.chars().count().saturating_sub(ANSWERED);
        let end: String = seen.trim().chars().skip(from).collect();
        let cut = if from > 0 { "…" } else { "" };
        let page = page.map_or_else(String::new, |v| {
            let body = v.sheet.body.and_then(read).unwrap_or_default();
            format!(
                " its page “{}” (version {}), and",
                title(&String::from_utf8_lossy(&body)),
                v.n
            )
        });
        return Some(format!("answering{page} “{cut}{end}”"));
    }
    None
}

/// A page's title: its first line, without its mark.
pub(crate) fn title(markdown: &str) -> String {
    let first = (markdown.lines())
        .map(|l| l.trim_start_matches('#').trim())
        .find(|l| !l.is_empty())
        .unwrap_or("untitled");
    cut(first, AFTER)
}

/// Where Max said some words: to each chat of this brain, and in each
/// session of another tool, with its entry and directory.
fn places(state: &State, saying: &Saying) -> String {
    let here = Source::here();
    let place = |p: &Place| match p.thing.name.parse::<TaskId>() {
        Ok(task) if p.thing.source == here => format!("to {}", chat(state, task)),
        _ => match &p.cwd {
            Some(cwd) => format!("in {}, entry {}, in {cwd}", p.thing, p.entry),
            None => format!("in {}, entry {}", p.thing, p.entry),
        },
    };
    (saying.places.iter())
        .map(place)
        .collect::<Vec<_>>()
        .join(", and ")
}

/// A chat as an agent names it: `name` (role, task id).
fn chat(state: &State, task: TaskId) -> String {
    let Some(t) = state.task(task) else {
        return format!("task {task}");
    };
    let role = state.role(t.role).map_or("", |r| r.name.as_str());
    format!("`{}` ({role}, task {task})", t.name)
}

/// When `entry` of `task`'s chat was said.
fn dated(state: &State, task: TaskId, entry: EntryId) -> Option<Timestamp> {
    let chain = state.context(state.task(task)?.head()?);
    let i = chain.iter().position(|(id, _)| *id == entry)?;
    dates(state, &chain)[i]
}

/// When each entry of a chain was said: a response when it came, anything
/// else when the request that sent it was made, which is that of the
/// first entry after it that has a date.
fn dates(state: &State, chain: &[(EntryId, &Entry)]) -> Vec<Option<Timestamp>> {
    let mut next = None;
    let mut out: Vec<_> = (chain.iter().rev())
        .map(|(id, _)| {
            let own = match state.response(*id) {
                Some(r) => Some(r.ended.as_ref().map_or(r.sent.at, |e| e.at.at)),
                None => state.request(*id).map(|r| r.sent.at),
            };
            next = own.or(next);
            next
        })
        .collect();
    out.reverse();
    out
}

/// A message's content as text: its text blocks whole, each tool use and
/// result cut short, thinking left out.
fn rendered(content: &[u8]) -> String {
    let blocks: Vec<Value> = serde_json::from_slice(content).unwrap_or_default();
    let shown: Vec<String> = blocks
        .iter()
        .filter_map(|b| {
            let kind = b["type"].as_str().unwrap_or("");
            Some(match kind {
                "text" => b["text"].as_str()?.to_owned(),
                "thinking" | "redacted_thinking" => return None,
                "tool_use" | "server_tool_use" => {
                    let name = b["name"].as_str().unwrap_or("");
                    format!("→ {name} {}", cut(&b["input"].to_string(), TOOL))
                }
                "tool_result" => {
                    let said = match &b["content"] {
                        Value::String(s) => s.clone(),
                        Value::Array(parts) => (parts.iter())
                            .filter_map(|p| p["text"].as_str())
                            .collect::<Vec<_>>()
                            .join("\n"),
                        _ => String::new(),
                    };
                    format!("← {}", cut(&said, TOOL))
                }
                kind => format!("[{kind}]"),
            })
        })
        .collect();
    shown.join("\n")
}

/// `s` cut to about `n` chars.
pub(crate) fn cut(s: &str, n: usize) -> String {
    match s.char_indices().nth(n) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_owned(),
    }
}

/// A value's text: a message's text blocks joined, or, for words that are
/// not blocks (a mandate Max gave, words said in another tool), the words
/// themselves.
pub(crate) fn said(bytes: &[u8]) -> String {
    match serde_json::from_slice::<Vec<Value>>(bytes) {
        Ok(blocks) if blocks.iter().all(|b| b["type"].is_string()) => (blocks.iter())
            .filter(|b| b["type"] == "text")
            .filter_map(|b| b["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// Lowercased one char for one char, so char positions carry over.
fn lower(s: &str) -> String {
    s.chars()
        .map(|c| {
            let mut l = c.to_lowercase();
            match (l.next(), l.next()) {
                (Some(one), None) => one,
                _ => c,
            }
        })
        .collect()
}

/// The text around a match at char `at`, `len` chars long, on one line.
fn snippet(text: &[char], at: usize, len: usize) -> Snippet {
    let start = at.saturating_sub(BEFORE);
    let end = (at + len + AFTER).min(text.len());
    let flat = |r: &[char]| -> String {
        r.iter()
            .map(|&c| if c.is_whitespace() { ' ' } else { c })
            .collect()
    };
    Snippet {
        before: format!(
            "{}{}",
            if start > 0 { "…" } else { "" },
            flat(&text[start..at])
        ),
        matched: flat(&text[at..at + len]),
        after: format!(
            "{}{}",
            flat(&text[at + len..end]),
            if end < text.len() { "…" } else { "" }
        ),
    }
}
