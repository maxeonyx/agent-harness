//! What a request renders, and the wording of everything the harness says to
//! a model. Policy: the core fixes what must be rendered (every result of
//! the last round) and leaves the rest here.

use harness_core::call::{self, Caller, Outcome, Output, Owner};
use harness_core::context::{Entry, EntryId, Note, Rendered, Role, Root, Span};
use harness_core::delivery::{Content, Delivery, Prompt};
use harness_core::fact::Author;
use harness_core::id::{CallId, LimbId, TaskId, Timestamp, ValueId, WORDS};
use harness_core::limb::{Instruction, Tool, ToolSet};
use harness_core::message::{Kin, Message};
use harness_core::model_call::{Ending, Stop};
use harness_core::resource::{Observation, Version};
use harness_core::role::{Binding, Declared, Effort};
use harness_core::state::{Delivered, Stale, State};
use harness_core::task::{Abandoner, Draining, Input, Origin, Scope, Task};
use harness_core::value::Bytes;
use serde_json::{Value, json};

use crate::filter::Gone;
use crate::history::{self, Local};
use crate::kept;
use crate::limit;
use crate::meta;
use crate::open;
use crate::page;
use crate::run;

/// When something said before was said: every word the harness gives an
/// agent carries it, since a compaction, a fork or a resume may show it
/// again on another day.
pub(crate) fn on(local: Local, at: Timestamp) -> String {
    format!(" on {}", local(at))
}

/// The bytes of a stored value.
pub type Values<'a> = &'a dyn Fn(ValueId) -> Vec<u8>;

/// Where words fall in the agent's work: during a turn, the tool calls it
/// made after the brain time Max's face had shown him, or after the
/// sender's `message` call was made.
fn when(state: &State, task: &Task, delivered: &Delivered, mid_turn: bool) -> String {
    let seen = match (delivered.by, delivered.seen, &delivered.delivery.content) {
        (Author::Max, Some(seen), _) => seen.n,
        (_, _, Content::Message(message)) => match state.call(message.call) {
            Some(sent) => sent.made.seq.n,
            None => return String::new(),
        },
        _ => return String::new(),
    };
    let mut unseen: Vec<_> = state
        .calls()
        .filter_map(|(id, c)| match &c.call.caller {
            Caller::Agent { task: t, .. } if *t == task.id && c.made.seq.n > seen => Some((
                c.made.seq,
                format!("`{}` (`{}`)", open::whole(&c.call.tool), id.label()),
            )),
            _ => None,
        })
        .collect();
    unseen.sort();
    match unseen.as_slice() {
        [] if mid_turn => " while you were working".to_string(),
        [] => String::new(),
        [(_, one)] => format!(" while you were working, before your tool call {one}"),
        [(_, first), ..] => format!(
            " while you were working, before your last {} tool calls (from {first} on)",
            unseen.len()
        ),
    }
}

/// A new root of a role: the identity, the role prompt, each tool set's
/// instructions (each one [`with`](Instruction::with) a set only if the
/// root holds that set too), then the working directory's, in `system`; the tools its
/// binding routes, each taking a [`summary`](summarised) last. The `meta`
/// set brings `run`, whose description says which of them a program can call
/// and what each returns. An agent [`bare`] of tools has its role prompt alone.
pub struct NewRoot {
    pub root: Root,
    pub binding: Binding,
    /// The versions the root embodies.
    pub observes: Vec<Observation>,
    /// The bytes of `root.system` and `root.tools`.
    pub values: Vec<Bytes>,
}

pub fn root(
    identity: &str,
    model: &str,
    role: &str,
    sets: &[(LimbId, &ToolSet)],
    workdir: &[Instruction],
) -> Result<NewRoot, String> {
    let mut declared = open::declared(sets);
    let programs = (sets.iter()).find(|(_, s)| s.name == crate::meta::SET);
    if let Some((limb, _)) = programs {
        let tool = run::tool(&declared);
        declared.push(Declared {
            runs: vec![(*limb, tool.name.clone())],
            tool,
        });
    }
    for one in &mut declared {
        one.tool = summarised(&one.tool);
    }
    let (mut binding, tools) = Binding::new(&declared).map_err(|d| d.to_string())?;
    if let Some((limb, _)) = programs {
        binding.routes.extend(kept::routes(*limb));
    }
    // [`opened_with`] reads the role from where it is here, in contexts that
    // stay open for days: move it, and that must still find it in those.
    let mut system = vec![text(identity)];
    if !bare(&binding) {
        system.push(text(&harness(model)));
    }
    // The provider refuses an empty block.
    if !role.is_empty() {
        system.push(text(role));
    }
    if !bare(&binding) {
        system.push(text(SUMMARY));
    }
    let mut observes = Vec::new();
    let held = |set: &String| sets.iter().any(|(_, s)| s.name == *set);
    let instructions = (sets.iter().flat_map(|(_, set)| &set.instructions))
        .filter(|i| i.with.as_ref().is_none_or(held));
    for instruction in instructions.chain(workdir) {
        system.push(text(&instruction.text));
        observes.push(instruction.observes.clone());
    }
    let system = blocks(&system);
    let tools = Bytes::from(tools);
    Ok(NewRoot {
        root: Root {
            model: model.into(),
            system: system.id(),
            tools: tools.id(),
        },
        binding,
        observes,
        values: vec![system, tools],
    })
}

/// Whether an agent with `binding` holds no tools. It can act on nothing the
/// harness says, so it opens with its role prompt and what it was asked, and
/// no word of the harness's own, nor a clock or a notice later: what a model
/// says to that alone, as `blank` is for. A message to it, or a stop, still
/// comes in the harness's words.
fn bare(binding: &Binding) -> bool {
    binding.routes.is_empty()
}

/// [`bare`], of `task`'s context.
fn alone(task: &Task) -> bool {
    task.context().is_some_and(|c| bare(&c.binding))
}

/// The role prompt `task`'s context opened with, as [`root`] placed it for
/// an agent that is not [`bare`].
fn opened_with(state: &State, values: Values, task: &Task) -> Option<String> {
    let entries = state.context(task.context()?.head);
    let (_, Entry::Root(root)) = entries.first()? else {
        return None;
    };
    let system: Value = serde_json::from_slice(&values(root.system)).ok()?;
    Some(system[2]["text"].as_str()?.to_owned())
}

/// Whether a file's name says it is a picture.
fn picture(name: &str) -> bool {
    [".png", ".jpg", ".jpeg", ".gif", ".webp"]
        .iter()
        .any(|end| name.ends_with(end))
}

/// What an agent is told when its role is no longer the one its context
/// opened with: the paragraphs (a line each) that came and went, since
/// nothing it can read holds them and its context can't be opened again.
fn role_changed(had: &str, has: &str) -> String {
    if had == has {
        return "[harness] The tools your role holds, or the roles it can start, have changed since this context opened. \
You keep what you hold until you next compact."
            .to_owned();
    }
    let only = |these: &str, those: &str| -> Vec<String> {
        (these.lines().filter(|l| !l.trim().is_empty()))
            .filter(|l| !those.lines().any(|t| t == *l))
            .map(str::to_owned)
            .collect()
    };
    let mut said =
        vec!["[harness] Your role has changed since this context opened with it.".to_owned()];
    for (of, lines) in [
        ("From now on its instructions also say:", only(has, had)),
        ("They no longer say:", only(had, has)),
    ] {
        if !lines.is_empty() {
            said.push(of.to_owned());
            said.extend(lines);
        }
    }
    said.push("The tools you hold stay as they are until you next compact.".to_owned());
    said.join("\n\n")
}

/// What follows the identity the provider requires, which names Claude Code:
/// what Max's instructions say of Claude Code alone is not for these agents.
/// And the `model` the root is for, as the one the context starts on, since
/// a task's later requests may name another ([`harness_core::role::Tuning`]).
fn harness(model: &str) -> String {
    format!(
        "You run in agent-harness, Max's own harness, not in Claude Code: instructions that are only for \
Claude Code don't apply to you. Your context started on the model `{model}`; Max can switch a chat to another part-way."
    )
}

/// What `system` says of the [`summary`](summarised) every tool takes: the
/// schema alone leaves a model's first calls without one.
const SUMMARY: &str = "Every tool call takes a `summary`, written last, after the arguments: what the call does, \
like `run the tests` or `find where compactions render`. Max reads it in place of the call's input.";

/// `tool` taking a required `summary` as its input's last property: the
/// agent's few words on what each call does, which the page shows in place
/// of the call's input. Last, so the model writes it from the arguments it
/// has just written. Added here, for every limb's tools, and recorded in the
/// call's input with the rest; whatever runs the tool takes it off first
/// ([`call::SUMMARY`], [`arguments`]), so no tool knows about it. A server tool,
/// with no input schema, is left as it is.
/// The definition keeps its order (serde_json's `preserve_order`), which
/// is the order the model sees.
///
/// The API does not enforce `required`, and strict tool use would: but its
/// grammar writes required fields before optional ones, so `summary` would
/// no longer come last. So a call without one runs as any other, and the
/// page shows its tool and arguments instead.
fn summarised(tool: &Tool) -> Tool {
    let Ok(mut definition) = serde_json::from_str::<Value>(&tool.definition) else {
        return tool.clone();
    };
    let Some(schema) = definition.get_mut("input_schema") else {
        return tool.clone();
    };
    schema["properties"][call::SUMMARY] = json!({
        "type": "string",
        "description": "What this call does, like `run the tests` or `find where compactions render`."
    });
    match schema["required"].as_array_mut() {
        Some(required) => required.push(json!(call::SUMMARY)),
        None => schema["required"] = json!([call::SUMMARY]),
    }
    Tool {
        definition: definition.to_string(),
        ..tool.clone()
    }
}

/// A call's input as the harness's own tools read it: without the
/// [`call::SUMMARY`] beside its arguments. A limb's tools get theirs from
/// the limb.
pub fn arguments(input: &[u8]) -> Vec<u8> {
    let Ok(mut object) = serde_json::from_slice::<serde_json::Map<String, Value>>(input) else {
        return input.to_vec();
    };
    match object.shift_remove(call::SUMMARY) {
        Some(_) => Value::Object(object).to_string().into_bytes(),
        None => input.to_vec(),
    }
}

/// What a call's agent said it does, if it said ([`call::SUMMARY`]).
pub fn summary(input: &[u8]) -> Option<String> {
    let input: Value = serde_json::from_slice(input).ok()?;
    Some(input[call::SUMMARY].as_str()?.to_owned())
}

/// What every fresh member of a spawn shares, as its first message: the
/// brief, then Max's quoted words verbatim, each under its label. The same
/// bytes for every member, so the same entry and one cache prefix.
fn brief(
    state: &State,
    values: Values,
    local: Local,
    said: Option<&str>,
    quotes: &[ValueId],
    at: Timestamp,
) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(said) = said {
        out.push(text(&format!(
            "[harness] The brief every agent started with you was given:\n\n{said}"
        )));
    }
    out.extend(quoted(state, values, local, quotes, at));
    out
}

/// Max's words quoted at `at`, verbatim, each under its label with when he
/// wrote it and what he was answering.
fn quoted(
    state: &State,
    values: Values,
    local: Local,
    quotes: &[ValueId],
    at: Timestamp,
) -> Vec<String> {
    let mut out = Vec::new();
    for id in quotes {
        let when = (state.said_by(*id, at)).map_or_else(String::new, |at| {
            let read = |v| Some(values(v));
            let to = (crate::history::answered(state, &read, *id, at))
                .map_or_else(String::new, |a| format!(", {a}"));
            format!(", which he wrote{}{to}", on(local, at))
        });
        out.push(text(&format!(
            "[harness] Max's own words, quoted verbatim (`{}`){when}:",
            label(*id)
        )));
        out.extend(words(&values(*id)));
    }
    out
}

/// What frames `words`, which came at `at` as Max's do: `when` he wrote
/// them, or a script did.
pub(crate) fn wrote(state: &State, words: ValueId, at: Timestamp, when: &str) -> String {
    match state.script(words, at) {
        Some(script) => script_wrote(script, when),
        None => format!(
            "[harness] Max wrote this{when} (`{}` quotes it in a brief):",
            label(words)
        ),
    }
}

/// The framing of words a script sent to the chat, which came as Max's own
/// would ([`State::script`]).
fn script_wrote(script: &str, when: &str) -> String {
    format!("[harness] `{script}`, a script and not Max, wrote this{when}:")
}

/// What Max, or a script as him, wrote to the member `name` after it was
/// done, which it never read: each message verbatim, Max's under its label,
/// to follow its result.
pub fn late_words(
    state: &State,
    values: Values,
    local: Local,
    name: &str,
    unread: &[(Timestamp, ValueId)],
) -> Vec<String> {
    let mut out = Vec::new();
    for (at, id) in unread {
        let when = format!(
            " to `{name}`{}, after it was done, so it never read it",
            on(local, *at)
        );
        out.push(text(&match state.script(*id, *at) {
            Some(script) => script_wrote(script, &when),
            None => format!("[harness] Max wrote this{when} (`{}`):", label(*id)),
        }));
        out.extend(words(&values(*id)));
    }
    out
}

/// What the owner told the member `name` after it was done, which it
/// never read: each message as it was told, to follow its result.
pub fn late_told(
    state: &State,
    values: Values,
    local: Local,
    name: &str,
    unread: &[&Delivered],
) -> Vec<String> {
    let mut out = Vec::new();
    for delivered in unread {
        if let Content::Message(message) = &delivered.delivery.content {
            out.push(text(&format!(
                "[harness] You told `{name}` this{}, after it was done, so it never read it:",
                on(local, delivered.at.at)
            )));
            out.extend(told_words(state, values, local, delivered, message));
        }
    }
    out
}

/// What landed for the member `name` while it wrote its report, which it
/// never read: each call's result, to follow its result.
pub fn late_landed(state: &State, values: Values, name: &str, unread: &[CallId]) -> Vec<String> {
    let mut out = Vec::new();
    for call in unread {
        out.push(text(&format!(
            "[harness] This landed for `{name}` while it wrote its report, so it never read it:"
        )));
        out.extend(carried(state, values, "Its", *call));
    }
    out
}

/// How an agent names Max's words to quote them in a brief.
pub fn label(words: ValueId) -> String {
    format!("{WORDS}{}", &words.to_string()[..8])
}

/// Whether `label` is what [`label`] calls some words.
pub fn names(label: &str) -> impl Fn(ValueId) -> bool + use<> {
    let digits = (label.strip_prefix(WORDS))
        .filter(|digits| digits.len() == 8)
        .and_then(|digits| u32::from_str_radix(digits, 16).ok());
    move |words| words.0.0.first_chunk().copied().map(u32::from_be_bytes) == digits
}

/// Max's words as content blocks ([`crate::looking`]).
pub fn words(bytes: &[u8]) -> Vec<String> {
    let parts = crate::looking::parts(bytes);
    parts.into_iter().map(|p| p.block).collect()
}

/// The next request's new content: the blocks of the user message that
/// carries it (empty when there is nothing new), and what each run of them
/// was rendered from.
#[derive(Default)]
pub struct Turn {
    pub renders: Vec<Span>,
    pub blocks: Vec<String>,
}

impl Turn {
    pub(crate) fn push(&mut self, from: Rendered, blocks: Vec<String>) {
        self.renders.push(Span {
            from,
            blocks: blocks.len(),
        });
        self.blocks.extend(blocks);
    }

    fn rendered(&self) -> impl Iterator<Item = &Rendered> {
        self.renders.iter().map(|s| &s.from)
    }

    fn extend(&mut self, other: Turn) {
        self.renders.extend(other.renders);
        self.blocks.extend(other.blocks);
    }
}

/// When a request is rendered: the local time as the agent is told it, how
/// many tokens the task's model holds, and the effort if it changes here.
pub struct Now<'a> {
    pub time: &'a str,
    pub window: u64,
    pub effort: Option<Effort>,
    /// How any other time is told it.
    pub local: Local<'a>,
}

/// Everything the task's next request includes, in the order the provider
/// needs: tool results first, then text. `forked` are the calls of the
/// response a fork's first request answers.
pub fn turn(
    state: &State,
    values: Values,
    task: &Task,
    first: bool,
    forked: &[CallId],
    now: &Now,
) -> Turn {
    let mut turn = Turn::default();
    let mut texts = Turn::default();

    // A fork's first message answers every tool use of the forked response
    // with a neutral result, and gives its mandate as user text.
    for call in forked {
        turn.push(
            Rendered::Note(Note::Elsewhere { call: *call }),
            vec![elsewhere(state, values, task, *call)],
        );
    }
    // Does this request carry on the model's turn (a tool round's results,
    // or a response cut short) rather than start a new one?
    // A carry carries on the turn of the compaction it ends. Max's
    // interrupt ended the turn, though its cut calls' results come now.
    let cut = task.head().and_then(|h| state.interrupted(h));
    let interrupted = cut.is_some();
    let mid_turn = !interrupted
        && (!forked.is_empty()
            || task.pending.iter().any(|p| matches!(p, Input::Result(_)))
            || task.head().is_some_and(|h| state.compacted(h).is_some())
            || matches!(
                task.head()
                    .and_then(|h| state.response(h))
                    .and_then(|m| m.ended.as_ref())
                    .map(|e| &e.ending),
                Some(Ending::Responded {
                    stop: Stop::MaxTokens | Stop::PauseTurn,
                    ..
                })
            ));
    // The harness went back from a response a safety filter stopped: say so,
    // and say again what Max said since, which went with it.
    let gone = Gone::of(state, task);
    if let Some(gone) = &gone {
        let reads =
            (task.context()).is_some_and(|c| c.binding.limb(crate::history::CONTEXT).is_some());
        texts.push(
            Rendered::Note(Note::Moved { from: gone.from }),
            vec![text(&gone.said(state, values, reads))],
        );
        for (id, at) in &gone.words {
            let body = words(&values(*id));
            if body.is_empty() {
                continue;
            }
            let framing = wrote(state, *id, *at, &on(now.local, *at));
            let from = match state.script(*id, *at) {
                Some(_) => Note::Continue,
                None => Note::Kept { words: *id },
            };
            let blocks = [text(&framing)].into_iter().chain(body).collect();
            texts.push(Rendered::Note(from), blocks);
        }
    }
    // Max moved the context here, off a path that changed the world.
    else if let Some(from) = task.context().and_then(|c| c.moved) {
        texts.push(
            Rendered::Note(Note::Moved { from }),
            vec![text(&moved(state, task, from))],
        );
    }
    // The harness had it wait: say why, since what is above went unanswered.
    if gone.is_none()
        && let Some(stood) = task.live().and_then(|l| l.stuck.as_ref())
        && !stood.tried
    {
        let said = format!(
            "[harness] You were held here, and have not answered what is above: {}. What you had running went on \
meanwhile. Go on from here.",
            stood.stuck.whole()
        );
        texts.push(Rendered::Note(Note::Continue), vec![text(&said)]);
    }
    // Max cut the turn: say so, and quote what the cut response had shown,
    // which is not the model's.
    let ended = state.last_turn(task.id);
    if let Some(cut) = cut {
        let partial = match ended.map(|e| &e.ending) {
            Some(Ending::Cut { partial: Some(p) }) => Some(visible(&values(*p))),
            _ => None,
        };
        let how = match cut {
            Draining::Interrupting => "[harness] Max interrupted you to be heard now",
            _ => "[harness] Max stopped you",
        };
        let said = match partial {
            Some(partial) => format!(
                "{how}. Your response was cut off there and none of it was acted on; it had shown him this:\n\n{partial}"
            ),
            None => format!("{how}."),
        };
        texts.push(Rendered::Note(Note::Continue), vec![text(&said)]);
    }
    // A call cut off is not among the calls the context shows, so nothing
    // else would say it never ran.
    let unfinished = (task.head().and_then(|h| state.response(h)))
        .and_then(|r| r.ended.as_ref())
        .is_some_and(|e| {
            matches!(
                &e.ending,
                Ending::Responded {
                    dropped: Some(_),
                    ..
                }
            )
        });
    if unfinished {
        texts.push(
            Rendered::Note(Note::Continue),
            vec![text(&cut_off(state, values, task))],
        );
    }
    for pending in &task.pending {
        if let Some(said) = gone.as_ref().and_then(|g| g.instead(state, pending)) {
            let from = match *pending {
                Input::Delivery(id) => Rendered::Delivery(id),
                Input::Result(call)
                | Input::Background(call)
                | Input::Late(call)
                | Input::MaxAction(call)
                | Input::Passed(call) => Rendered::Call(call),
            };
            texts.push(from, vec![text(&said)]);
            continue;
        }
        match *pending {
            Input::Result(call) if state.call(call).is_some_and(|c| c.backgrounded.is_some()) => {
                turn.push(
                    Rendered::Note(Note::Backgrounded { call }),
                    vec![backgrounded(state, values, now.local, call)],
                );
            }
            Input::Result(call) => {
                turn.push(
                    Rendered::Call(call),
                    vec![result(state, values, task, call)],
                );
            }
            Input::Background(call) | Input::Late(call) | Input::MaxAction(call) => {
                texts.push(Rendered::Call(call), activity(state, values, call));
            }
            Input::Passed(call) => {
                texts.push(
                    Rendered::Note(Note::Passed { call }),
                    vec![passed(state, task, call)],
                );
            }
            Input::Delivery(id) => {
                let Some(delivered) = state.delivery(id) else {
                    continue;
                };
                let Delivery { content, .. } = &delivered.delivery;
                let mut said = Vec::new();
                let body = delivery(state, values, now.local, task, delivered);
                let on = on(now.local, delivered.at.at);
                // Max's words are labelled, so a brief can quote them, and
                // say where in the agent's work he wrote them. Words he
                // sent empty, with only the answers he pressed, which reach
                // the agent as its asks settling, say nothing.
                if let Content::Words(words) = content
                    && !body.is_empty()
                {
                    let at = match cut {
                        Some(Draining::Interrupting) => when(state, task, delivered, true),
                        Some(_) if ended.is_some_and(|e| e.at.seq < delivered.at.seq) => {
                            " after he stopped you".to_string()
                        }
                        Some(_) => when(state, task, delivered, true),
                        None => when(state, task, delivered, mid_turn),
                    };
                    let when = format!("{on}{at}");
                    said.push(text(&wrote(state, *words, delivered.at.at, &when)));
                }
                if let Content::Message(_) = content {
                    said.push(text(&told(
                        state,
                        now.local,
                        delivered,
                        &when(state, task, delivered, mid_turn),
                    )));
                }
                said.extend(body);
                texts.push(Rendered::Delivery(id), said);
            }
        }
    }

    let stale: Vec<_> = state
        .stale(task)
        .into_iter()
        .filter(|s| !observed_now(state, turn.rendered().chain(texts.rendered()), s))
        .filter(|_| !alone(task))
        .collect();
    if !stale.is_empty() {
        // A role and a limb's instructions are in the root: they change
        // only when a fresh root is made.
        let in_root = |s: &&Stale| crate::policy::rooted(&s.resource);
        let (rooted, names): (Vec<_>, Vec<_>) = stale.iter().partition(in_root);
        let mut said = Vec::new();
        if (rooted.iter()).any(|s| s.resource.kind() == "role" && s.now != Version::Gone) {
            let had = opened_with(state, values, task).unwrap_or_default();
            let has = (state.role(task.role))
                .map(|role| self::said(values, role.prompt))
                .unwrap_or_default();
            said.push(text(&role_changed(&had, &has)));
        }
        // Of the instructions, the files that people write: a tool set's own
        // text moves with the harness's build, and asks nothing of an agent
        // whose tools work as it was told.
        let mut files: Vec<_> = rooted
            .iter()
            .filter(|s| s.resource.kind() == "instructions")
            .map(|s| s.resource.name())
            .filter(|name| name.ends_with(".md"))
            .map(|name| format!("`{name}`"))
            .collect();
        files.sort();
        if !files.is_empty() {
            said.push(text(&format!(
                "[harness] Changed since this context opened with them: {}. Your next compaction brings them as they \
are then.",
                files.join(", ")
            )));
        }
        // What comes with its content is shown below, not announced; nor is
        // what the task's own command did, one still running included, nor a
        // picture drawn again, which its reader looks at anew if it matters.
        let own = |s: &Stale| {
            (s.by.and_then(|by| state.call(by)))
                .is_some_and(|by| by.call.caller.task() == Some(task.id))
        };
        let named = |gone: bool| {
            (names.iter())
                .filter(|s| s.content.is_none() && (s.now == Version::Gone) == gone)
                .filter(|s| !own(s))
                .filter(|s| gone || !picture(s.resource.name()))
                .map(|s| page::name(&s.resource))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let (changed, gone) = (named(false), named(true));
        if !changed.is_empty() {
            said.push(text(&format!(
                "[harness] Changed since you last saw them: {changed}. Read them again before relying on what you saw."
            )));
        }
        if !gone.is_empty() {
            said.push(text(&format!(
                "[harness] Deleted since you last saw them: {gone}."
            )));
        }
        // What a limb said to show of a change, rather than announce it.
        for s in stale.iter().filter(|s| !in_root(s)) {
            if let Some(content) = s.content {
                said.push(text(&format!(
                    "[harness] {}: {}",
                    s.resource.name(),
                    self::said(values, content)
                )));
            }
        }
        let told = stale
            .iter()
            .map(|s| Observation {
                resource: s.resource.clone(),
                version: s.now,
            })
            .collect();
        texts.push(
            Rendered::Note(Note::Stale {
                told,
                shown: Vec::new(),
            }),
            said,
        );
    }

    if first {
        texts.push(
            Rendered::Note(Note::Mandate),
            mandated(state, values, now.local, task, false),
        );
    }

    let after_response = matches!(
        task.head().and_then(|h| state.entry(h)),
        Some(Entry::Message { message, .. }) if message.role == Role::Assistant
    );
    if turn.blocks.is_empty() && texts.blocks.is_empty() && after_response {
        // The last response stopped short of ending its turn.
        texts.push(
            Rendered::Note(Note::Continue),
            vec![text(&cut_off(state, values, task))],
        );
    }
    for fork in untold_forks(state, task) {
        texts.push(
            Rendered::Note(Note::Continue),
            vec![text(&format!(
                "[harness] Max forked this chat{} as `{}`, for what he wrote there (`{}`). That work is the fork's, \
and yours is unchanged. You share a directory, and `message` reaches it.",
                on(now.local, fork.created.at),
                fork.name,
                label(fork.mandate.text),
            ))],
        );
    }
    // The clock starts what the harness says; mid-turn, it comes alone
    // only to say the context is nearly full, or a change of effort, which
    // the provider starts only at a message with text in it.
    let (mut clock, full) = clock(state, task, now);
    if let Some(effort) = now.effort {
        clock.push_str(&format!(" Your effort is now `{effort}`."));
    }
    if (!texts.blocks.is_empty() || full || now.effort.is_some()) && !alone(task) {
        turn.push(Rendered::Note(Note::Now), vec![text(&clock)]);
    }
    turn.extend(texts);
    turn
}

/// The forks Max has made of `task` that its context doesn't say: those made
/// since the last request on the way to its head, through its compactions, as
/// a compaction is written from what the context before it said.
fn untold_forks<'a>(state: &'a State, task: &Task) -> Vec<&'a Task> {
    let told = (task.head().into_iter())
        .flat_map(|head| history::back(state, head))
        .find_map(|(at, _)| state.request(at))
        .map(|request| request.sent.seq);
    let theirs = |t: &&Task| t.by.is_none() && t.origin == Origin::Fork { from: task.id };
    let mut forks: Vec<&Task> = (state.tasks().filter(theirs))
        .filter(|fork| Some(fork.created.seq) > told)
        .collect();
    forks.sort_by_key(|fork| fork.created.seq);
    forks
}

/// What a fork Max made of one of his chats is told of the two, before his
/// words.
fn forked_by_max(state: &State, task: &Task, from: TaskId, given: &str, carried: bool) -> String {
    let source = state.task(from);
    let name = source.map_or("another chat", |s| s.name.as_str());
    if carried {
        return format!(
            "[harness] Max forked this chat{given} from `{name}`, which is another of his chats, with its own work."
        );
    }
    let running = source.and_then(|s| crate::carry::running(state, s));
    format!(
        "[harness] Max forked this chat{given} as `{}`, and you are the fork. Everything above is `{name}`'s, which \
carries on with what it was doing: don't do that work too. What it started stays its own: its agents, its background \
work{} and its calls still running. Their results won't come to you. Its page is its own, and you have none yet. You \
share its directory, so files may change under you. `message` reaches it.",
        task.name,
        running.map(|r| format!(" ({r})")).unwrap_or_default(),
    )
}

/// What the harness says after a response that stopped short of ending its
/// turn: at the output limit, with the tool use it was partway through, if
/// any, left out and not run ([`Ending::Responded`]).
fn cut_off(state: &State, values: Values, task: &Task) -> String {
    let record = task.head().and_then(|h| state.response(h));
    let Some((
        record,
        Ending::Responded {
            stop: Stop::MaxTokens,
            dropped,
            ..
        },
    )) = record.and_then(|r| Some((r, &r.ended.as_ref()?.ending)))
    else {
        return "[harness] Your response was cut off. Carry on.".into();
    };
    let params: Option<serde_json::Value> =
        serde_json::from_slice(&values(record.call.params)).ok();
    let limit = match params.as_ref().and_then(|p| p["max_tokens"].as_u64()) {
        Some(n) => format!("the {}-token output limit", thousands(n)),
        None => "its output limit".into(),
    };
    match dropped {
        Some(tool) => format!(
            "[harness] Your response reached {limit} partway through your `{tool}` call, so it was not run: send it in pieces that fit."
        ),
        None => format!("[harness] Your response reached {limit}, so it stops there. Carry on."),
    }
}

/// `n` with a comma between each three digits: 64,000.
fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The time, and when the agent will be asked to compact or, once known, how full the context was at the task's last response,
/// unless a compaction has replaced that context since (the head is its
/// carry, or the report after it); and whether it is full enough to say so
/// ([`crate::policy::offer_at`], [`crate::policy::limit`]).
fn clock(state: &State, task: &Task, now: &Now) -> (String, bool) {
    let used = state.context_used(task);
    let rerooting = match crate::policy::forked(state, task)
        && crate::policy::reroot(state, task, now.window)
    {
        true => {
            " Your next compaction starts a new context, which won't hold what you were forked with: bring what you \
need of it."
        }
        false => "",
    };
    let limit = crate::policy::limit(now.window);
    let Some(used) = used else {
        let said = format!(
            "[harness] {}. At {} of context you will be asked to compact, not made to.{rerooting}",
            now.time,
            tokens(limit)
        );
        return (said, false);
    };
    let mut said = format!(
        "[harness] {}. Your context: {} of {} tokens.{rerooting}",
        now.time,
        tokens(used),
        tokens(now.window)
    );
    let full = used >= crate::policy::offer_at(now.window);
    if used >= limit {
        said.push_str(&format!(
            " That is past {}: call a compaction tool now, `compact_and_continue`, or `compact_and_report` if you \
are done. If it fills first, the harness starts it again without asking you: you keep the note you last packed and what \
was said to you since, and lose whatever else is only in your context.",
            tokens(limit)
        ));
    } else if full {
        said.push_str(&format!(
            " It nears {}: a good time to tidy up what needs it, then compact with `compact_and_continue` in your \
own time.",
            tokens(limit)
        ));
    }
    (said, full)
}

/// A token count, short: `48k`, `1M`.
fn tokens(n: u64) -> String {
    if n >= 1_000_000 && n.is_multiple_of(1_000_000) {
        format!("{}M", n / 1_000_000)
    } else {
        format!("{}k", (n + 500) / 1000)
    }
}

/// The task's mandate as its first request says it, or as a carry onto a
/// fresh root says it again (`carried`).
pub(crate) fn mandated(
    state: &State,
    values: Values,
    local: Local,
    task: &Task,
    carried: bool,
) -> Vec<String> {
    if alone(task) {
        return vec![text(&said(values, task.mandate.text))];
    }
    let given = on(local, crate::carry::given(state, task));
    // Max's words are a block of their own after the harness's framing,
    // so a face shows them as he wrote them.
    let (words, at) = (task.mandate.text, task.created.at);
    if let (Origin::Fork { from }, Scope::Max) = (&task.origin, task.scope) {
        let framing = [
            text(&forked_by_max(state, task, *from, &given, carried)),
            text(&wrote(state, words, at, &given)),
        ];
        return (framing.into_iter().chain(self::words(&values(words)))).collect();
    }
    let framing = match (task.origin.clone(), task.scope) {
        (Origin::Resume { .. }, Scope::Max)
            if task.by.is_none() && state.script(words, at).is_none() =>
        {
            Some(format!(
                "[harness] Max has reopened this chat after it finished. He wrote{given} (`{}` quotes it in a brief):",
                label(words)
            ))
        }
        (_, Scope::Max) => Some(wrote(state, words, at, &given)),
        (_, Scope::Spawn(_)) => None,
    };
    match framing {
        Some(framing) => ([text(&framing)].into_iter())
            .chain(self::words(&values(words)))
            .collect(),
        None => vec![text(&mandate(state, values, &given, task, carried))],
    }
}

/// The brief and Max's quoted words an agent starts with, if its spawner gave
/// any.
pub fn briefing(state: &State, values: Values, local: Local, task: &Task) -> Option<Vec<String>> {
    if task.mandate.brief.is_none() && task.mandate.quotes.is_empty() {
        return None;
    }
    let said = task
        .mandate
        .brief
        .map(|b| String::from_utf8_lossy(&values(b)).into_owned());
    if alone(task) {
        let quotes = (task.mandate.quotes.iter()).flat_map(|q| words(&values(*q)));
        return Some(said.iter().map(|s| text(s)).chain(quotes).collect());
    }
    Some(brief(
        state,
        values,
        local,
        said.as_deref(),
        &task.mandate.quotes,
        task.created.at,
    ))
}

/// How much of a call's input is shown with its output, in characters.
const ASKED: usize = 2000;

/// The output of a call whose tool use a compaction replaced, as blocks
/// headed by what the call was, since a tool result needs its tool use: in
/// the carry, or after the report of a member whose last compaction carried
/// it.
pub fn carried(state: &State, values: Values, whose: &str, call: CallId) -> Vec<String> {
    let record = state.call(call).expect("a carried call is known");
    let outcome = record.outcome().expect("a carried call is settled");
    let (content, error) = outcome_content(values, &record.call.tool, outcome);
    let blocks = content
        .as_array()
        .into_iter()
        .flatten()
        .map(Value::to_string);
    // An `attach` call's output heads each call it attaches already.
    if record.call.tool == crate::meta::ATTACH && !error {
        return blocks.collect();
    }
    let failed = if error { " failed" } else { "" };
    let mut said = vec![text(&format!(
        "{}{failed}:",
        asked(state, values, whose, call)
    ))];
    said.extend(blocks);
    said
}

/// What a call whose tool use is gone was: its tool, its label and its input.
pub(crate) fn asked(state: &State, values: Values, whose: &str, call: CallId) -> String {
    let made = &state.call(call).expect("a carried call is known").call;
    let mut input = String::from_utf8_lossy(&values(made.input)).into_owned();
    if let Some((cut, _)) = input.char_indices().nth(ASKED) {
        input.truncate(cut);
        input.push('…');
    }
    let label = match labelled(&made.tool) {
        true => format!(" (`{}`)", call.label()),
        false => String::new(),
    };
    format!(
        "{whose} `{}` call{label} {input}",
        open::named(made, values)
    )
}

/// Whether a call's result is worth naming in a report, and so shows its label:
/// every tool's but the meta tools that only manage the agent's own work.
fn labelled(tool: &str) -> bool {
    use crate::meta::*;
    use crate::settings::*;
    !compacts(tool)
        && ![
            ATTACH,
            BACKGROUND,
            STOP,
            PASS,
            SETTINGS,
            SETTINGS_READ,
            SETTINGS_WRITE,
        ]
        .contains(&tool)
}

/// A call's label as the last block of its result, if it has one.
fn label_block(tool: &str, call: CallId) -> Option<Value> {
    labelled(tool).then(|| json!({ "type": "text", "text": format!("[{}]", call.label()) }))
}

/// What Max moving a task back left standing: what the path it left did
/// to the world, which the move did not undo.
fn moved(state: &State, task: &Task, from: EntryId) -> String {
    let Some(head) = task.head() else {
        return String::new();
    };
    let left = state.left(task.id, from, head);
    let tools = |calls: &[CallId]| {
        let mut names: Vec<_> = calls
            .iter()
            .filter_map(|c| state.call(*c))
            .map(|c| format!("`{}`", open::whole(&c.call.tool)))
            .collect();
        names.dedup();
        names.join(", ")
    };
    let mut said = vec![
        "[harness] Max moved this conversation back to here. What followed is gone from your context, \
but what it did to the world stays:"
            .to_string(),
    ];
    if !left.wrote.is_empty() {
        said.push(format!(
            "- files changed by the tool calls {} are as those calls left them; read them again before relying on them",
            tools(&left.wrote)
        ));
    }
    if !left.running.is_empty() {
        said.push(format!(
            "- background work it started still runs: {}",
            tools(&left.running)
        ));
    }
    if !left.started.is_empty() {
        let names: Vec<_> = left
            .started
            .iter()
            .filter_map(|t| state.task(*t))
            .map(|t| format!("`{}`", t.name))
            .collect();
        said.push(format!("- tasks it started: {}", names.join(", ")));
    }
    said.join("\n")
}

/// Whether a stale resource is one a call this request renders observed: a
/// task's own write is not news to it.
fn observed_now<'a>(
    state: &State,
    mut renders: impl Iterator<Item = &'a Rendered>,
    stale: &Stale,
) -> bool {
    renders.any(|r| {
        let Rendered::Call(call) = r else {
            return false;
        };
        state
            .call(*call)
            .and_then(|c| c.outcome())
            .and_then(Outcome::seen)
            .is_some_and(|o| {
                o.observes
                    .iter()
                    .any(|ob| ob.resource == stale.resource && ob.version == stale.now)
            })
    })
}

/// A tool result for one of the task's own tool uses. The result of a call
/// that asked to compact reaches the model only when the compaction did not
/// happen: the task is stopping, or Max moved it back to before it.
fn result(state: &State, values: Values, task: &Task, call: CallId) -> String {
    let record = state.call(call).expect("a pending result is a known call");
    let Caller::Agent { tool_use, .. } = &record.call.caller else {
        unreachable!("a round's result answers a tool use")
    };
    let outcome = record.outcome().expect("a pending result is settled");
    let (mut content, error) = outcome_content(values, &record.call.tool, outcome);
    if crate::meta::compacts(&record.call.tool)
        && matches!(outcome, Outcome::Completed(_))
        && !crate::meta::asks_how(&record.call.tool, &values(record.call.input))
        && !crate::carry::told_changed(state, values, call)
    {
        let said = if state.has_compacted(call) {
            "Max moved you back to before this compaction, so your context is as it was here. Carry on from here."
        } else if task.ends() {
            "Not compacted: you are being stopped, and this is your last turn. End it with your report as your last message."
        } else {
            "Not compacted."
        };
        content = json!([{ "type": "text", "text": said }]);
    }
    if let (Some(output), Value::Array(blocks)) = (outcome.output(), &mut content)
        && state.said(output.model).is_some()
    {
        blocks.push(json!({ "type": "text", "text": format!("(Max's answer: `{}` quotes it in a brief.)", label(output.model)) }));
    }
    if let (Some(named), Value::Array(blocks)) =
        (label_block(&record.call.tool, call), &mut content)
    {
        blocks.push(named);
    }
    json!({
        "type": "tool_result",
        "tool_use_id": tool_use.0,
        "content": content,
        "is_error": error,
    })
    .to_string()
}

/// Who has written to `task` since its last request, Max and the agents
/// whose messages wait for it: "Max wrote", "`kid` and Max wrote". `None`
/// if no one has.
pub(crate) fn writers(state: &State, task: &Task) -> Option<String> {
    let mut who: Vec<String> = Vec::new();
    for p in &task.pending {
        let Input::Delivery(d) = p else { continue };
        let Some(delivered) = state.delivery(*d) else {
            continue;
        };
        let script = match delivered.delivery.content {
            Content::Words(words) => state.script(words, delivered.at.at),
            _ => None,
        };
        let name = match (delivered.by, state.teller(delivered)) {
            (Author::Max, _) => script.map_or("Max".to_owned(), |s| format!("`{s}`")),
            (_, Some((from, _))) => {
                (state.task(from)).map_or("An agent".to_owned(), |t| format!("`{}`", t.name))
            }
            _ => continue,
        };
        if !who.contains(&name) {
            who.push(name);
        }
    }
    match who.as_slice() {
        [] => None,
        [one] => Some(format!("{one} wrote")),
        [rest @ .., last] => Some(format!("{} and {last} wrote", rest.join(", "))),
    }
}

/// The answer to a tool use whose call words moved to the background: it
/// runs on, and its result comes later as a message.
fn backgrounded(state: &State, values: Values, local: Local, call: CallId) -> String {
    let Some(Caller::Agent { tool_use, .. }) = state.call(call).map(|c| &c.call.caller) else {
        unreachable!("only a round's call is backgrounded")
    };
    json!({
        "type": "tool_result",
        "tool_use_id": tool_use.0,
        "content": [{ "type": "text", "text": format!("[harness] {}", runs_on(state, values, local, call)) }],
    })
    .to_string()
}

/// Why a call of the agent's runs on in the background, and as what: the
/// answer to its tool use, or, where a compaction replaced that, words.
pub(crate) fn runs_on(state: &State, values: Values, local: Local, call: CallId) -> String {
    let record = state
        .call(call)
        .expect("a backgrounded call is a known call");
    if record.call.tool == meta::WAKE
        && let Ok(wake) = meta::wake(&values(record.call.input), record.made.at)
    {
        return format!(
            "Your wake `{}` is set for {}. Until then it is your background work: `stop` it to \
cancel it.",
            call.label(),
            local(wake.due)
        );
    }
    let spawned = |c: CallId| state.members(Scope::Spawn(c)).next().is_some();
    let listening: Vec<String> = (state.unheard(call).iter())
        .filter(|_| spawned(call))
        .map(|t| format!("`{}`", t.name))
        .collect();
    let cut = state.origin(call).and_then(|r| state.interrupted(r));
    // A held one's limb starts it as it moves.
    let started = record.dispatched.is_some() || state.held(call);
    let why = match (state.held(call), cut) {
        (true, _) => format!("`{}` runs only in the background", record.call.tool),
        _ if let Some(at) = limit::reached(state, call) => {
            let printed = (at.content.map(|c| said(values, c))).filter(|o| !o.is_empty());
            return format!(
                "This reached its time limit, so it moved to the background, where it runs on as `{}`. \
`wait` for it (`after` says how long at most), or `stop` it if it looks stuck or you no longer need it. \
Its whole result comes to you when it ends. {}",
                call.label(),
                match printed {
                    Some(printed) => format!("What it has printed so far:\n{printed}"),
                    None => "It has printed nothing yet.".into(),
                }
            );
        }
        _ if let Some(before) = limit::before(state, call) => {
            return format!(
                "This has not started: it runs after `{}`, which reached its time limit. It is in the background \
as `{}`: its result comes to you when it ends, or `stop` it.",
                before.label(),
                call.label()
            );
        }
        (false, Some(Draining::Interrupting)) => "Max interrupted you to be heard now".into(),
        (false, Some(_)) => "Max stopped you".into(),
        (false, None) if !listening.is_empty() => format!(
            "{}, started in this response, waits to hear from you, and would never end by itself",
            listening.join(", ")
        ),
        (false, None) => {
            let who = (state.call_owner(call).and_then(|t| state.task(t)))
                .and_then(|t| writers(state, t));
            format!(
                "{} {}",
                who.as_deref().unwrap_or("You were written to"),
                match started {
                    true => "while this ran",
                    false => "before this had started",
                }
            )
        }
    };
    let goes_on = match started {
        true => "This keeps running",
        false => "This has not started, and runs in its turn",
    };
    let beside = (state
        .origin(call)
        .and_then(|r| state.response(r))
        .into_iter())
    .flat_map(|r| &r.calls)
    .any(|c| *c != call && spawned(*c) && state.call(*c).is_some_and(|r| r.backgrounded.is_some()));
    let all = match beside && spawned(call) {
        true => " If you need the others' results with it, `wait` `on` them with `all`.",
        false => "",
    };
    format!(
        "{why}. {goes_on} in the background as {}. \
Its result comes to you as a message when it settles.{all}",
        meta::background_name(state, call)
    )
}

/// A `tool`'s result as content, and whether it is an error.
fn outcome_content(values: Values, tool: &str, outcome: &Outcome) -> (Value, bool) {
    let blocks = |id: ValueId| serde_json::from_slice::<Value>(&values(id)).unwrap_or(json!([]));
    let said = |s: &str| json!([{ "type": "text", "text": s }]);
    match outcome {
        Outcome::Completed(output) => (blocks(output.model), false),
        Outcome::Failed(output) => (blocks(output.model), true),
        Outcome::Refused { current, shown } => {
            let names: Vec<_> = current.iter().map(|o| page::name(&o.resource)).collect();
            let why = format!(
                "Refused, with no effect: {} changed since you last saw it.",
                names.join(", ")
            );
            let Some(shown) = shown else {
                return (said(&format!("{why} Read it, then retry.")), true);
            };
            let mut content = said(&format!(
                "{why} As it is now, which counts as having read it: retry if your change still applies."
            ));
            if let (Value::Array(items), Value::Array(more)) = (&mut content, blocks(shown.model)) {
                items.extend(more);
            }
            (content, true)
        }
        Outcome::Interrupted { partial } => {
            let mut content = partial.as_ref().map_or(json!([]), |o| blocks(o.model));
            // A stopped agent's report says how it left things.
            if let Value::Array(items) = &mut content
                && tool != meta::SPAWN
            {
                items.push(json!({ "type": "text", "text": "[interrupted; it may have had partial effects]" }));
            }
            (content, true)
        }
        Outcome::Unknown => (
            said(
                "The outcome of this call is unknown: the harness lost touch with it while it ran. \
                 It may or may not have finished, and it was not run again. \
                 If its machine has started since (`uptime -s`), it ended then. \
                 Check what it did before you rely on it.",
            ),
            true,
        ),
    }
}

/// A call outside the round that has settled: background work, a call
/// moved out of its round when words came, the late outcome of a call
/// earlier said to be unknown, or something Max did in the chat. Its words
/// are one block, and each picture it showed follows as it is.
pub(crate) fn activity(state: &State, values: Values, call: CallId) -> Vec<String> {
    let Some(record) = state.call(call) else {
        return vec![text("[harness] A call you made has settled.")];
    };
    let Some(outcome) = record.outcome() else {
        return vec![text("[harness] A call you made has settled.")];
    };
    let (content, _) = outcome_content(values, &record.call.tool, outcome);
    if record.abandoned && ![meta::WAKE, meta::SPAWN].contains(&record.call.tool.as_str()) {
        return vec![text(&stopped(state, values, call, outcome))];
    }
    let said: Vec<_> = content
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|b| b["text"].as_str())
        .collect();
    // A wake that fell due says so in its own words.
    if record.call.tool == meta::WAKE {
        return vec![text(&match outcome {
            Outcome::Completed(_) => said.join("\n"),
            Outcome::Interrupted { .. } => format!(
                "[harness] Your wake `{}` was stopped before it was due.",
                call.label()
            ),
            _ => format!(
                "[harness] Your wake `{}` failed:\n{}",
                call.label(),
                said.join("\n")
            ),
        })];
    }
    let tool = open::named(&record.call, values);
    let what = match record.call.caller {
        _ if let Some(agent) = meta::agent(state, call)
            && record.late.is_none() =>
        {
            let name = meta::background_name(state, call);
            format!("Your agent {name} {}", meta::ended(agent))
        }
        Caller::Max { .. } => format!("Max ran `{tool}` here"),
        Caller::Background { ref name, .. } => format!(
            "Your background call `{name}` (`{tool}`, `{}`) has settled",
            call.label()
        ),
        Caller::Agent { .. } if record.backgrounded.is_some() && record.late.is_none() => format!(
            "Your `{tool}` call (`{}`), which moved to the background{}, has settled",
            call.label(),
            if state.held(call) {
                ""
            } else if limit::reached(state, call).is_some() {
                " at its time limit"
            } else if limit::before(state, call).is_some() {
                " behind one that reached its time limit"
            } else {
                " when you were written to"
            },
        ),
        _ => match outcome {
            Outcome::Interrupted { .. } => {
                format!("Your earlier `{tool}` call, whose outcome was unknown, was stopped")
            }
            _ => format!("Your earlier `{tool}` call, whose outcome was unknown, did finish"),
        },
    };
    let mut told = vec![text(&format!("[harness] {what}:\n{}", said.join("\n")))];
    let blocks = content.as_array().into_iter().flatten();
    told.extend(blocks.filter(|b| b["type"] != "text").map(Value::to_string));
    told
}

/// The last of what a call `printed`, for its owner to see where it is, or
/// was when stopped: up to 2 KiB, from the start of a line if one is that near.
pub(crate) fn last(printed: &str) -> &str {
    let from = printed.ceil_char_boundary(printed.len().saturating_sub(2 << 10));
    let last = &printed[from..];
    match last.find('\n') {
        Some(line) if from > 0 && line + 1 < last.len() => &last[line + 1..],
        _ => last,
    }
}

/// How a call its owner stopped ended, with the last of what it printed.
fn stopped(state: &State, values: Values, call: CallId, outcome: &Outcome) -> String {
    let (blocks, ended) = match outcome {
        Outcome::Interrupted { partial } => (
            partial.as_ref().map(|o| values(o.model)),
            "is stopped".to_owned(),
        ),
        Outcome::Unknown => {
            let name = meta::background_name(state, call);
            return format!(
                "[harness] {name} was to stop, but its machine could not be reached to stop it. \
                 If it runs on, it is stopped once its machine is reached, and you are told how it ended."
            );
        }
        _ => (
            (state.call(call))
                .map(|r| outcome_content(values, &r.call.tool, outcome).0)
                .and_then(|content| serde_json::to_vec(&content).ok()),
            "has ended".to_owned(),
        ),
    };
    let blocks: Vec<Value> = (blocks.as_deref())
        .and_then(|b| serde_json::from_slice(b).ok())
        .unwrap_or_default();
    let printed: Vec<&str> = blocks.iter().filter_map(|b| b["text"].as_str()).collect();
    let printed = printed.join("\n");
    let printed = printed.trim_end();
    let printed = printed.strip_suffix("[interrupted]").unwrap_or(printed);
    let last = last(printed);
    let rest = match last.len() < printed.len() {
        true => format!(" (`read` `{}` for all of it)", call.label()),
        false => String::new(),
    };
    let last = match last.trim().is_empty() {
        true => " It printed nothing.".to_owned(),
        false => format!(" The last it printed{rest}:\n{last}"),
    };
    let name = meta::background_name(state, call);
    format!("[harness] {name} {ended}.{last}")
}

/// A background call passed to `task`: whose it was, why, and that it is
/// the task's own now.
fn passed(state: &State, task: &Task, call: CallId) -> String {
    let Some(record) = state.call(call) else {
        return text("[harness] Background work was passed to you.");
    };
    let name = meta::called(state, call);
    let handed = record
        .passed
        .iter()
        .rev()
        .find(|h| h.to == Owner::Task(task.id));
    let (by, why) = handed.map_or(("an agent you started", ""), |h| {
        (
            state
                .task(h.by)
                .map_or("an agent you started", |t| t.name.as_str()),
            h.why.as_str(),
        )
    });
    let finish = match task.closes() {
        true => ", and you cannot finish while it runs",
        false => "",
    };
    text(&format!(
        "[harness] `{by}` passed you its background `{}` call `{name}`, which is still running: {why}\n\
It is yours now: its result comes to you as a message when it settles{finish}. `stop` it, or `pass` it up in turn.",
        record.call.tool
    ))
}

/// What a delivery says.
fn delivery(
    state: &State,
    values: Values,
    local: Local,
    task: &Task,
    delivered: &Delivered,
) -> Vec<String> {
    let said = match &delivered.delivery.content {
        Content::Words(words) => return self::words(&values(*words)),
        Content::Message(message) => {
            return told_words(state, values, local, delivered, message);
        }
        Content::Prompt(Prompt::Done) => {
            "Max has marked this chat done. Write your result: what you did, what you learned, and what is \
left undone. This is your last message here."
                .to_owned()
        }
        Content::Prompt(Prompt::Lingering) => {
            let named = crate::carry::running(state, task).map(|r| format!(" ({r})"));
            format!(
                "Your turn ended, but background work you own is still running{}, so this is not your result: you \
cannot finish before it settles. End your turn only with your result. `wait` for what you still need, `stop` what \
you no longer need, and `pass` up what someone will still use after you finish.",
                named.unwrap_or_default()
            )
        }
        Content::Prompt(Prompt::Tidy) => {
            let Some(Draining::Abandoning(s)) = task.drain() else {
                // Its time ran out before this could be sent.
                return vec![text(
                    "[harness] This task was abandoned, and everything you had running, and every agent you \
started, was stopped where it was. It has been taken up again since: check your workspace for what was left \
half done, then carry on with what you are told next.",
                )];
            };
            // A fork works in the same directory as the agent it was forked from.
            let shared = match task.origin {
                Origin::Fork { .. } | Origin::Aside { .. } => {
                    " You share your working directory with the agent you were forked from and its other forks: \
change back only what you changed yourself."
                }
                Origin::Fresh { .. } | Origin::Resume { .. } => "",
            };
            let left = (s.deadline.0 - delivered.at.at.0).max(0) / 1000;
            let by = match s.by {
                Abandoner::Max => "Max has abandoned this task: the work is no longer needed",
                Abandoner::Owner => {
                    "The agent that started you has stopped this work, or has been abandoned: the work is no longer needed"
                }
            };
            format!(
                "{by}. Everything you had running, and every agent you started, has been stopped. \
You have about {left} seconds before you are killed. Use them to leave your work safe and understandable \
to whoever picks it up: nothing half-written, nothing left running.{shared} Then end your turn with a short \
report of where things stand: what is done, what is not, and anything left that someone must know about. \
Start nothing new. This is your last turn."
            )
        }
        // Said only by builds from before pausing cut nothing.
        Content::Prompt(Prompt::Park | Prompt::Resume | Prompt::Unblocked) => {
            "Carry on from where you left off.".to_owned()
        }
    };
    vec![text(&format!("[harness] {said}"))]
}

/// The framing of a message: who told it, what they are to the reader,
/// its date and `when` in its work.
pub(crate) fn told(state: &State, local: Local, delivered: &Delivered, when: &str) -> String {
    let on = on(local, delivered.at.at);
    let Some((from, kin)) = state.teller(delivered) else {
        return format!("[harness] An agent wrote this{on}{when}:");
    };
    let from = state.task(from);
    let name = from.map_or("an agent", |t| t.name.as_str());
    let first = from.and_then(|t| t.formerly.first());
    let relation = match (kin, first) {
        (Kin::Owner, _) => "which started you".to_owned(),
        (Kin::Member, Some(first)) if first != name => format!("which you started as `{first}`"),
        (Kin::Member, _) => "which you started".to_owned(),
        (Kin::Peer, _) => "another of Max's chats".to_owned(),
    };
    format!("[harness] `{name}`, {relation}, wrote this{on}{when}:")
}

/// A message's words, then each of Max's it hands on under its label.
pub(crate) fn told_words(
    state: &State,
    values: Values,
    local: Local,
    delivered: &Delivered,
    message: &Message,
) -> Vec<String> {
    let mut out = vec![text(&said(values, message.words))];
    out.extend(quoted(
        state,
        values,
        local,
        &message.quotes,
        delivered.at.at,
    ));
    out
}

/// The neutral answer, in a fork, to one tool use of the forked response.
fn elsewhere(state: &State, values: Values, task: &Task, call: CallId) -> String {
    let record = state.call(call).expect("a forked response's call is known");
    let Caller::Agent { tool_use, .. } = &record.call.caller else {
        unreachable!("a response's call answers a tool use")
    };
    let tool = record.call.tool.as_str();
    let said = if tool == crate::meta::SPAWN && task.by.is_some() {
        let names = crate::meta::names(&values(record.call.input));
        format!("Started {}.", names.join(", "))
    } else {
        let parent = match task.origin {
            Origin::Fork { from } => state.task(from),
            _ => state.owner(task.id).and_then(|o| state.task(o)),
        };
        let parent = parent.map_or("the agent you were forked from", |p| p.name.as_str());
        format!(
            "Not run by you: `{parent}` made this call, and its result went to `{parent}` only, so it is not in your copy of the context."
        )
    };
    json!({
        "type": "tool_result",
        "tool_use_id": tool_use.0,
        "content": said,
    })
    .to_string()
}

/// The names of the agents started with `task`: the others in its scope, and
/// those of the other spawns of its response, but for any that was refused.
fn beside(state: &State, values: Values, task: &Task) -> Vec<String> {
    let mut names: Vec<String> = (state.members(task.scope))
        .filter(|t| t.id != task.id)
        .map(|t| t.name.clone())
        .collect();
    let Some(by) = task.by.map(|c| state.agent_call(c)) else {
        return names;
    };
    let round = (state.origin(by).and_then(|r| state.response(r)).into_iter())
        .flat_map(|r| &r.calls)
        .filter_map(|c| Some((*c, state.call(*c)?)));
    for (id, record) in round {
        let refused = matches!(record.outcome(), Some(Outcome::Failed(_)))
            && state.members(Scope::Spawn(id)).next().is_none();
        if id != by && record.call.tool == meta::SPAWN && !refused {
            names.extend(meta::names(&values(record.call.input)));
        }
    }
    names
}

/// A spawned task's mandate, as user text: its place in the work, its part,
/// whose the parts of those started with it are, and when to stop; `given` is
/// its date.
fn mandate(state: &State, values: Values, given: &str, task: &Task, carried: bool) -> String {
    let owner = state.owner(task.id).and_then(|o| state.task(o));
    let owner_name = owner.map_or("your owner", |o| o.name.as_str());
    let siblings = beside(state, values, task);
    let part = said(values, task.mandate.text);
    let mut said_ = match task.origin {
        Origin::Fork { .. } if carried => format!(
            "You are `{}`, forked from `{owner_name}`{given} to do one part of its work, and only that part.\n\nYour part:\n{part}",
            task.name
        ),
        Origin::Fork { .. } => format!(
            "You are now `{}`, forked from `{owner_name}`{given}. Everything above is `{owner_name}`'s context; \
             from here you do one part of its work, and only that part.\n\nYour part:\n{part}",
            task.name
        ),
        _ => format!(
            "You are `{}`, started by `{owner_name}`{given}.\n\nYour task:\n{part}",
            task.name
        ),
    };
    if let (Origin::Fork { .. }, Some(owner)) = (&task.origin, owner) {
        said_.push_str(&format!(
            "\n\n`{owner_name}`'s own mandate, for context only:\n{}",
            crate::looking::plain(&values(owner.mandate.text))
        ));
        if owner.by.is_some()
            && let Some(grand) = state.owner(owner.id).and_then(|g| state.task(g))
        {
            said_.push_str(&format!(" (given by `{}`)", grand.name));
        }
    }
    if !siblings.is_empty() {
        said_.push_str(&format!(
            "\n\nThe other parts ({}) are being done by other agents at the same time. They are not yours: \
             do not do them or start them again.",
            siblings.join(", ")
        ));
    }
    // A root need not bind `compact_and_report`.
    let end = if task
        .context()
        .is_some_and(|c| c.binding.limb(crate::meta::COMPACT_AND_REPORT).is_some())
    {
        "end with `compact_and_report`. Its report is your result, and it"
    } else {
        "end your turn. Your last message is your result, and it"
    };
    said_.push_str(&format!(
        "\n\nWhen your part is done, {end} goes to `{owner_name}`."
    ));
    said_
}

/// A stored value read as text.
pub fn said(values: Values, id: ValueId) -> String {
    String::from_utf8_lossy(&values(id)).into_owned()
}

/// A text content block.
pub fn text(text: &str) -> String {
    json!({ "type": "text", "text": text }).to_string()
}

/// A content array of these blocks, as bytes: its last pictures left out
/// where it would be larger than any value may be ([`Bytes::LIMIT`]), since
/// only pictures make it so.
pub fn blocks(blocks: &[String]) -> Bytes {
    let said = format!("[{}]", blocks.join(","));
    let mut over = said.len().saturating_sub(Bytes::LIMIT);
    if over == 0 {
        return Bytes::from(said);
    }
    let mut content: Vec<Value> = serde_json::from_str(&said).expect("blocks are JSON");
    leave_out(&mut content, &mut over);
    Bytes::from(Value::Array(content).to_string())
}

/// Put words in place of `content`'s pictures, from its last, until it is
/// `over` bytes smaller.
fn leave_out(content: &mut [Value], over: &mut usize) {
    for block in content.iter_mut().rev() {
        if *over == 0 {
            return;
        }
        if block["type"] == "image" {
            let left = json!({ "type": "text", "text": "[harness] A picture is left out here: with it, this would be larger than \
the harness can hold. Open it by itself if you need it." });
            let (was, is) = (block.to_string().len(), left.to_string().len());
            *over = over.saturating_sub(was.saturating_sub(is));
            *block = left;
        } else if let Some(content) = block["content"].as_array_mut() {
            leave_out(content, over);
        }
    }
}

/// The visible text of an assistant entry's content.
pub fn visible(content: &[u8]) -> String {
    serde_json::from_slice::<Vec<Value>>(content)
        .unwrap_or_default()
        .iter()
        .filter(|b| b["type"] == "text")
        .filter_map(|b| b["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// A failed outcome saying why, and its output's bytes.
pub fn failed(said: &str) -> (Bytes, Outcome) {
    let model = blocks(&[text(said)]);
    let output = Output {
        model: model.id(),
        full: None,
        value: None,
        observes: Vec::new(),
    };
    (model, Outcome::Failed(output))
}
