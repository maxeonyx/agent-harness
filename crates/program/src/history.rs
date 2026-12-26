//! The `history` tool set, which the brain offers: reading the harness's
//! chats, every agent's and Max's words in them. `find` lists where some
//! words were said, newest first, with when; `context`, which `read` runs
//! ([`crate::open`]), shows one chat as text, from its end back through what
//! its compactions replaced, with a line for each call. The face's `/find`
//! searches the same [`Index`].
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

use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Once};

use harness_core::call::{Caller, Outcome};
use harness_core::context::{Entry, EntryId, Rendered, Role};
use harness_core::delivery::Content;
use harness_core::id::{CallId, Digest, LimbId, TaskId, Timestamp, ValueId, WORDS, canonical};
use harness_core::limb::{Audience, Instruction, TEXT, Tool, ToolSet};
use harness_core::message::MESSAGE;
use harness_core::outside::Source;
use harness_core::resource::{Observation, ResourceKey, Version};
use harness_core::state::State;
use harness_core::task::{Origin, Task};
use harness_core::value::Bytes;
use harness_core::words::{Place, Saying, SayingId};
use serde_json::{Value, json};

use crate::letters::{bare, whence};
use crate::meta;
use crate::open::{self, opener};
use crate::redact::{self, REDACT};
use crate::render::{blocks, label, summary, text};
use crate::said::{said, to_him};

/// The tool set's name, as roles hold it.
pub const SET: &str = "history";
pub const FIND: &str = "find";
pub const CONTEXT: &str = "context";

/// The most hits one search lists.
pub const LIMIT: usize = 30;
/// How much of the text around a match a snippet shows, in characters.
const BEFORE: usize = 60;
const AFTER: usize = 100;
/// About how much of a chat one `context` shows, in characters.
const PAGE: usize = 40_000;
/// How much of a call's input `context` shows, where it has no summary.
const ASKED: usize = 120;
/// How much of the message Max was answering `context` shows with his
/// words, from its end: enough to read a "yes" by.
const ANSWERED: usize = 600;
/// How much of it heads his words where an agent quotes them: about a line.
const QUOTED: usize = 160;
/// How many of the times Max said the same words `context` shows.
const TIMES: usize = 3;

/// What the set says of itself in an agent's `system`.
const INSTRUCTIONS: &str = "`find` searches the harness's chats: every agent's work, and Max's words in them and in other tools. \
It lists where some words were said, newest first, with when: each chat with the entry they were last said at, and \
Max's own words under their `max:…` labels; `max_only` narrows it to his words. `read` opens what it lists: a chat by \
its name or its task's id, up to an entry by that entry's id, and Max's words by their label. `redact` takes a secret \
out of all of it.";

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
            tool(REDACT, redact::DESCRIPTION, redact::properties(), &[]),
        ],
    }
}

/// The [`said`] text of values, kept from one launch to the next, where it is
/// far quicker to read than the values. It is a cache: whatever keeps it
/// from being read or added to, the values are read instead.
pub trait Kept: Send + Sync {
    /// Give `take` every text kept, and return whether that was all of them.
    fn all(&self, take: &mut dyn FnMut(ValueId, String)) -> bool;
    /// One value's, if it is there and can be read at once.
    fn text(&self, value: ValueId) -> Option<String>;
    /// Keep one more, without waiting for it.
    fn add(&self, value: ValueId, text: String);
    /// Wait until every one added is kept.
    fn flush(&self);
}

/// Each value's text, [`bare`]; the text as said is read again for the few
/// that are shown. A value never changes, so it is read for searching once.
#[derive(Default)]
pub struct Index {
    texts: Mutex<HashMap<ValueId, Arc<str>>>,
    kept: Option<Box<dyn Kept>>,
    /// Whether what was kept has been read into `texts`.
    loaded: Once,
    /// Whether [`Index::read_ahead`] is to stop.
    stopped: AtomicBool,
    /// Held by the agent's search under way ([`find`]).
    searching: Mutex<()>,
}

/// A chat whose own words hold a search.
pub struct Hit {
    pub task: TaskId,
    /// When that was said.
    pub said: Option<Timestamp>,
    /// The newest entry that holds them; none for a task not read yet,
    /// whose mandate holds them.
    pub entry: Option<EntryId>,
    /// How many of its entries do.
    pub hits: usize,
    at: Match,
}

/// The first match in a value.
struct Match {
    value: ValueId,
    /// Its bytes in the value's bare text.
    at: Range<usize>,
}

/// The text around a match, on one line.
pub struct Snippet {
    pub before: String,
    pub matched: String,
    pub after: String,
}

/// Each task's own words: each message's entry, none for a mandate not
/// read yet, and what it holds.
type OwnWords = Vec<(TaskId, Vec<(Option<EntryId>, ValueId)>)>;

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

/// The entries of the context ending at `head`, and of those its compactions
/// replaced, that `claimed` lacks, in the order they are read, claimed. What is above a claimed entry is claimed, so no walk goes past
/// one.
fn claim<'a>(
    state: &'a State,
    head: EntryId,
    claimed: &mut HashSet<EntryId>,
    into: &mut Vec<(EntryId, &'a Entry)>,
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
        if let Some(compacted) = state.compacted(id) {
            claim(state, compacted.from, claimed, into);
        }
        into.push((id, entry));
    }
}

/// Each task's own message entries, those a compaction replaced included, but
/// for those that hold only what calls returned, oldest task first. Their
/// text can take seconds to read the first time, so not on the brain's own
/// thread. A task that has added none has not read its mandate yet, so the
/// mandate stands for them.
fn own_entries(state: &State) -> OwnWords {
    let mut tasks: Vec<_> = state.tasks().collect();
    tasks.sort_by_key(|t| t.created.seq.n);
    let mut claimed = HashSet::new();
    tasks
        .into_iter()
        .map(|t| {
            let mut entries = Vec::new();
            if let Some(head) = t.head() {
                claim(state, head, &mut claimed, &mut entries);
            }
            let mut own: Vec<_> = (entries.into_iter())
                .filter(|(id, _)| !results(state, *id))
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

/// Whether `entry` holds only what calls returned, which nobody said: most of
/// what there is to read, so it is not read to be searched.
fn results(state: &State, entry: EntryId) -> bool {
    state.appended(entry).is_some_and(|request| {
        (request.call.renders.iter()).all(|span| matches!(span.from, Rendered::Call(_)))
    })
}

/// The chats that hold any of `values`, in what they said themselves or in a
/// call they made, newest first.
pub(crate) fn holding<'a>(state: &'a State, values: &BTreeSet<ValueId>) -> Vec<&'a Task> {
    let said = (own_entries(state).into_iter())
        .filter(|(_, own)| own.iter().any(|(_, value)| values.contains(value)))
        .map(|(task, _)| task);
    let called = state.calls().filter_map(|(_, record)| {
        let output = record.outcome().and_then(Outcome::seen);
        let output = output
            .into_iter()
            .flat_map(|o| [Some(o.model), o.full, o.value]);
        let mut held = output.flatten().chain([record.call.input]);
        (held.any(|value| values.contains(&value))).then(|| record.call.caller.task())?
    });
    let tasks: BTreeSet<TaskId> = said.chain(called).collect();
    let mut tasks: Vec<&Task> = tasks.iter().filter_map(|id| state.task(*id)).collect();
    tasks.sort_by_key(|t| std::cmp::Reverse(t.created.seq.n));
    tasks
}

/// Every value a search may read, those of the newest task first.
pub fn searched(state: &State) -> Vec<ValueId> {
    let own = own_entries(state).into_iter().rev();
    own.flat_map(|(_, entries)| entries.into_iter().rev().map(|(_, value)| value))
        .chain(state.sayings().into_iter().map(|s| s.id.words))
        .collect()
}

impl Index {
    /// An index that starts from what `kept` has, and adds to it what it reads.
    pub fn new(kept: impl Kept + 'static) -> Index {
        Index {
            kept: Some(Box::new(kept)),
            ..Index::default()
        }
    }

    /// Read what is kept, unless it has been.
    pub fn load(&self) {
        self.loaded.call_once(|| {
            let Some(kept) = &self.kept else {
                return;
            };
            let mut texts = HashMap::new();
            if kept.all(&mut |value, text| drop(texts.insert(value, bare(&text).into()))) {
                *self.texts() = texts;
            }
        });
    }

    /// Wait until all it has read is kept.
    pub fn flush(&self) {
        if let Some(kept) = &self.kept {
            kept.flush();
        }
    }

    /// Read `values` again when they are next searched: something was taken
    /// out of them.
    pub fn forget(&self, values: &BTreeSet<ValueId>) {
        self.load();
        self.texts().retain(|value, _| !values.contains(value));
    }

    /// Read `values` now, so that a search need not, until [`Index::stop`].
    pub fn read_ahead(&self, values: Vec<ValueId>, read: Read) {
        for value in values {
            if self.stopped.load(Ordering::Relaxed) {
                return;
            }
            self.text(value, read);
        }
    }

    /// Have [`Index::read_ahead`] stop.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    /// The chats whose own words hold `query`, the one that said it last
    /// first.
    pub fn chats(&self, state: &State, query: &str, read: Read) -> Vec<Hit> {
        let query = bare(query.trim());
        if query.is_empty() {
            return Vec::new();
        }
        let own = own_entries(state).into_iter();
        let mut found: Vec<Hit> = own
            .filter_map(|(task, entries)| {
                let mut hits = entries
                    .iter()
                    .filter_map(|&(id, content)| Some((id, self.matches(content, &query, read)?)));
                let (entry, at) = hits.next_back()?;
                Some(Hit {
                    task,
                    said: match entry {
                        Some(entry) => dated(state, task, entry),
                        None => state.task(task).map(|t| t.created.at),
                    },
                    entry,
                    at,
                    hits: hits.count() + 1,
                })
            })
            .collect();
        found.sort_by_key(|hit| std::cmp::Reverse(hit.said));
        found
    }

    /// Where `query`, bare, first is in the bare text of `value`, if it is there.
    fn matches(&self, value: ValueId, query: &str, read: Read) -> Option<Match> {
        let at = self.text(value, read)?.find(query)?;
        let at = at..at + query.len();
        Some(Match { value, at })
    }

    /// The text around what `hit` found, as it was said.
    pub fn snippet(&self, hit: &Hit, read: Read) -> Snippet {
        self.around(&hit.at, read)
    }

    fn around(&self, Match { value, at }: &Match, read: Read) -> Snippet {
        let kept = self.kept.as_ref().and_then(|kept| kept.text(*value));
        let text = kept.or_else(|| Some(said(&read(*value)?)));
        snippet(&text.unwrap_or_default(), at.clone())
    }

    fn texts(&self) -> MutexGuard<'_, HashMap<ValueId, Arc<str>>> {
        self.texts.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn text(&self, value: ValueId, read: Read) -> Option<Arc<str>> {
        self.load();
        if let Some(text) = self.texts().get(&value) {
            return Some(text.clone());
        }
        let said = said(&read(value)?);
        let text: Arc<str> = bare(&said).into();
        self.texts().insert(value, text.clone());
        if let Some(kept) = &self.kept {
            kept.add(value, said);
        }
        Some(text)
    }
}

/// One place some words were said: what `find` lists.
struct Found {
    at: Option<Timestamp>,
    /// Who said them where, as one line.
    said: String,
    words: Match,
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
    let query = bare(words);
    if query.is_empty() {
        return Err("`words` must say what to find".into());
    }
    // One at a time: the first after a launch reads all that was ever said,
    // which others beside it would each read too. Max's own never waits here.
    let _searching = index.searching.lock().unwrap_or_else(|e| e.into_inner());
    let mut found: Vec<Found> = (state.sayings().into_iter())
        .filter_map(|saying| {
            let words = index.matches(saying.id.words, &query, read)?;
            Some(Found {
                at: Some(saying.id.at),
                said: format!(
                    "Max (`{}`) {}",
                    label(saying.id.words),
                    places(state, &saying)
                ),
                words,
            })
        })
        .collect();
    if input["max_only"] != json!(true) {
        let hits = index.chats(state, words, read);
        found.extend(hits.into_iter().map(|hit| {
            let places = match hit.hits {
                1 => String::new(),
                n => format!(", {n} places"),
            };
            let place = match hit.entry {
                Some(e) => format!("the newest at entry {e}"),
                None => "in its mandate, not read yet".to_owned(),
            };
            Found {
                at: hit.said,
                said: format!("{}{places}, {place}", chat(state, hit.task)),
                words: hit.at,
            }
        }));
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.at));
    let newest = match found.len() {
        ..=LIMIT => String::new(),
        all => format!(", the newest {LIMIT} of {all} places"),
    };
    found.truncate(LIMIT);
    if found.is_empty() {
        return Ok(blocks(&[text(&format!("Nothing said holds \"{words}\"."))]));
    }
    let mut said = format!("Where \"{words}\" was said, newest first{newest}:");
    for f in found {
        let when = f.at.map_or_else(|| "undated".to_owned(), local);
        let Snippet {
            before,
            matched,
            after,
        } = index.around(&f.words, read);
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
    let (task, head, others) = place(state, at)?;
    let mut shown = Vec::new();
    let mut size = 0;
    let mut earlier = None;
    let mut at = None;
    for (id, entry) in back(state, head) {
        at = own_date(state, id).or(at);
        let Entry::Message { message, .. } = entry else {
            continue;
        };
        let body = told(state, read, id, message.content);
        if body.is_empty() {
            continue;
        }
        if size > 0 && size + body.len() > PAGE {
            earlier = Some(id);
            break;
        }
        size += body.len();
        let when = at.map_or_else(|| "undated".to_owned(), local);
        shown.push((format!("— {} · {when}", message.role.as_str()), body));
    }
    shown.reverse();
    let mut said = format!("{}, up to entry {head}:{others}", chat(state, task));
    if let Some(e) = earlier {
        said.push_str(&format!(
            " its latest {} entries; for earlier ones, read `{e}`.",
            shown.len()
        ));
    }
    let mut chat = String::new();
    let mut under = "";
    for (heading, body) in &shown {
        if heading != under {
            chat.push_str(&format!("\n{heading}\n"));
            under = heading;
        }
        chat.push_str(&format!("{body}\n"));
    }
    Ok(blocks(&[text(&said), text(chat.trim())]))
}

/// The chat that `at` names (`chat:NAME`, or a task's or an entry's id), the
/// entry to read it up to, and what to say of others it could mean.
pub(crate) fn place(state: &State, at: &str) -> Result<(TaskId, EntryId, String), String> {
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
                .find(|(_, head)| back(state, *head).any(|(id, _)| id == entry))
                .map(|(task, _)| task)
                .ok_or(format!("no chat holds the entry `{at}`"))?;
            (task, entry)
        }
        _ => {
            let mut named = Task::named(state.tasks().filter(|t| t.head().is_some()), at);
            let found = named.pop().and_then(|t| Some((t, t.head()?)));
            let (newest, head) = found.ok_or(format!(
                "no chat is named `{at}`, and it is no task's or entry's id"
            ))?;
            if let Some(now) = meta::now_called(newest, at) {
                others = format!(" {now}");
            }
            if !named.is_empty() {
                let ids: Vec<String> = (named.iter().rev().take(LIMIT))
                    .map(|t| t.id.to_string())
                    .collect();
                others.push_str(&format!(
                    " The newest of that name; the others: {}.",
                    ids.join(", ")
                ));
            }
            (newest.id, head)
        }
    };
    Ok((task, head, others))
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
                    (to_here(s).and_then(|to| answering(state, read, to, s.id, ANSWERED)))
                        .map_or_else(String::new, |a| format!(", {a}"))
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

/// The chat of this brain he said it to, if any.
fn to_here(saying: &Saying) -> Option<TaskId> {
    let here = Source::here();
    (saying.places.iter())
        .filter(|p| p.thing.source == here)
        .find_map(|p| p.thing.name.parse().ok())
}

/// What Max was answering when he said `words` at `at`, on the one line
/// that heads a quote of them, so that an offhand remark isn't read as a
/// rule. `None` where he was answering nothing in this brain.
pub(crate) fn answered(state: &State, read: Read, words: ValueId, at: Timestamp) -> Option<String> {
    let delivered = (state.deliveries())
        .find(|d| d.at.at == at && d.delivery.content == Content::Words(words))
        .map(|d| d.delivery.to);
    let began = || {
        (state.tasks())
            .find(|t| t.created.at == at && t.mandate.text == words)
            .map(|t| t.id)
    };
    let said = answering(
        state,
        read,
        delivered.or_else(began)?,
        SayingId { at, words },
        QUOTED,
    )?;
    Some(said.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// What Max was answering when he said something to `to`, a chat of this
/// brain: the last `shown` characters of the agent's last message before
/// it, and the page it had presented with it. `None` where he was answering
/// nothing.
fn answering(
    state: &State,
    read: Read,
    to: TaskId,
    saying: SayingId,
    shown: usize,
) -> Option<String> {
    let task = state.task(to)?;
    let words = saying.words;
    let delivery = (state.deliveries())
        .find(|d| {
            d.delivery.to == task.id
                && d.at.at == saying.at
                && d.delivery.content == Content::Words(words)
        })
        .map(|d| d.delivery.id);
    // The entry he had last been shown: what the request that read his words
    // answers on, or the chat's head where none has yet. What began the
    // chat answers what it continues, if anything.
    let start = || state.legs(task.id)?.legs.front()?.first;
    let head = match (delivery, &task.origin) {
        (Some(id), _) => (state.model_calls())
            .find(|(_, m)| {
                (m.call.renders.iter()).any(|s| matches!(s.from, Rendered::Delivery(d) if d == id))
            })
            .map(|(_, m)| m.call.base)
            .or(task.head()),
        (None, Origin::Resume { .. } | Origin::Aside { .. }) => start(),
        (None, Origin::Fork { .. }) if task.by.is_none() => start(),
        (None, _) => None,
    };
    let mut page = None;
    for (id, entry) in back(state, head?) {
        if state.presented(id) && page.is_none() {
            let versions = &state.page(state.page_of(task.id))?.versions;
            page = versions.iter().rfind(|v| v.at <= saying.at);
        }
        let Entry::Message { message, .. } = entry else {
            continue;
        };
        let seen = match message.role {
            Role::Assistant => said(&read(message.content).unwrap_or_default()),
            Role::User => continue,
        };
        if seen.trim().is_empty() {
            continue;
        }
        let from = seen.chars().count().saturating_sub(shown);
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
    let mut at = None;
    for (id, _) in back(state, state.task(task)?.head()?) {
        at = own_date(state, id).or(at);
        if id == entry {
            return at;
        }
    }
    None
}

/// The entries up to `head`, latest first, and on through those each
/// compaction replaced.
pub(crate) fn back(state: &State, head: EntryId) -> impl Iterator<Item = (EntryId, &Entry)> {
    let at = |id| Some((id, state.entry(id)?));
    std::iter::successors(at(head), move |(id, entry)| {
        at(match state.compacted(*id) {
            Some(compacted) => compacted.from,
            None => entry.parent()?,
        })
    })
}

/// When an entry was said, where it says so itself: a response when it came,
/// what a compaction packed, and the report after it, when it was packed.
/// Anything else was said when the request that sent it was made, which, if
/// it isn't the entry's own, is that of the first after it with a date.
fn own_date(state: &State, id: EntryId) -> Option<Timestamp> {
    if let Some(r) = state.response(id) {
        return Some(r.ended.as_ref().map_or(r.sent.at, |e| e.at.at));
    }
    if let Some(r) = state.request(id) {
        return Some(r.sent.at);
    }
    let packed = (state.compacted(id))
        .or_else(|| state.compacted(state.entry(id)?.parent()?))?
        .by?;
    Some(state.call(packed)?.made.at)
}

/// What the message `id` says: its words, and a line for each call it made.
/// What a call gave is left out, since `read` opens it by the call's label.
fn told(state: &State, read: Read, id: EntryId, content: ValueId) -> String {
    let content = read(content).unwrap_or_default();
    let blocks: Vec<Value> = serde_json::from_slice(&content).unwrap_or_default();
    let spans = (state.request(id).map(|r| &r.call.renders))
        .or_else(|| state.compacted(id).map(|c| &c.renders));
    let mut from: Vec<Option<&Rendered>> = (spans.into_iter().flatten())
        .flat_map(|s| std::iter::repeat_n(Some(&s.from), s.blocks))
        .collect();
    // The request appended other messages before this one.
    if from.len() != blocks.len() {
        from = vec![None; blocks.len()];
    }
    let calls = state.response(id).map_or(&[][..], |r| &r.calls);
    let made = |tool_use: &Value| {
        calls.iter().copied().find(|c| {
            (state.call(*c)).is_some_and(|r| match &r.call.caller {
                Caller::Agent { tool_use: id, .. } => *tool_use == *id.0,
                _ => false,
            })
        })
    };
    let said: Vec<String> = (blocks.iter().zip(from))
        .filter_map(|(b, from)| match (b["type"].as_str()?, from) {
            (_, Some(Rendered::Call(call))) => match state.call(*call)?.call.caller {
                Caller::Max { .. } => Some(format!("Max's {}", called(state, read, *call)?)),
                _ => None,
            },
            ("text", _) => Some(b["text"].as_str()?.to_owned()),
            ("tool_use", _)
                if b["name"] == MESSAGE
                    && let Some(words) = to_him(&b["input"]) =>
            {
                Some(words)
            }
            ("tool_use", _) => match made(&b["id"]) {
                Some(call) => Some(format!("→ {}", called(state, read, call)?)),
                None => Some(format!("→ {}", b["name"].as_str()?)),
            },
            ("tool_result" | "thinking" | "redacted_thinking", _) => None,
            (kind, _) => Some(format!("[{kind}]")),
        })
        .collect();
    said.join("\n")
}

/// A call in a line: its tool, its label, how it ended unless it completed,
/// and what its agent said it was for.
fn called(state: &State, read: Read, call: CallId) -> Option<String> {
    let record = state.call(call)?;
    let ended = match record.outcome() {
        Some(Outcome::Completed(_)) => "",
        Some(Outcome::Failed(_) | Outcome::Refused { .. }) => ", failed",
        Some(Outcome::Interrupted { .. }) => ", stopped",
        Some(Outcome::Unknown) => ", its outcome unknown",
        None => ", still running",
    };
    let values = |v| read(v).unwrap_or_default();
    let input = values(record.call.input);
    let why = summary(&input).unwrap_or_else(|| cut(&String::from_utf8_lossy(&input), ASKED));
    Some(format!(
        "{} (`{}`{ended}): {why}",
        open::named(&record.call, &values),
        call.label()
    ))
}

/// `s` cut to about `n` chars.
pub(crate) fn cut(s: &str, n: usize) -> String {
    match s.char_indices().nth(n) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_owned(),
    }
}

/// What of `text` is around a match, which is at the bytes `at` of it bare,
/// on one line.
fn snippet(text: &str, at: Range<usize>) -> Snippet {
    let at = whence(text, at);
    let line = |s: &str| s.replace(char::is_whitespace, " ");
    let (before, after) = (&text[..at.start], &text[at.end..]);
    let from = before
        .char_indices()
        .nth_back(BEFORE - 1)
        .map_or(0, |(i, _)| i);
    let more = if from > 0 { "…" } else { "" };
    Snippet {
        before: format!("{more}{}", line(&before[from..])),
        matched: line(&text[at]),
        after: line(&cut(after, AFTER)),
    }
}
