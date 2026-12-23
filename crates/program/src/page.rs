//! The `max` set's page tools ([`harness_core::page`]): what each call does
//! to the state, as the facts and values the brain states in the batch that
//! settles it, and what the call says back.
//!
//! A page tool never refuses what it can draw: a body breaking the
//! language's rules is taken and its problems are listed in the result, so
//! the agent iterates rather than retries. It says no only when the world
//! did: a present with nothing staged, or a write over a page that changed
//! since its writer saw it.
//!
//! The staged page is a resource of the brain's, as a file is of its limb's
//! ([`key`]), its version its body's digest: a read or a write of it is an
//! observation, and a change of it reaches whoever saw it before as a notice.
//! A stale write is refused here, as its call runs, so the fold takes every
//! page a record holds.

use harness_core::body::Problem;
use harness_core::call::{Caller, Outcome, Output};
use harness_core::fact::Fact;
use harness_core::id::{CALL, CallId, LimbId, TaskId, ValueId, canonical};
use harness_core::limb::{Audience, Tool};
use harness_core::page::{PageEvent, Sheet, Stage};
use harness_core::resource::{Change, Observation, ResourceKey, Version};
use harness_core::state::State;
use harness_core::task::Task;
use harness_core::value::Bytes;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::history::Local;
use crate::meta::under;
use crate::open::{self, Opened, SAME, changed, opener};
use crate::render::{Values, blocks, text};

pub use harness_core::task::PRESENT;
pub const PAGE_WRITE: &str = "page_write";
pub const PAGE_EDIT: &str = "page_edit";
pub const PAGE_READ: &str = "page_read";

/// Every tool this module runs.
pub const TOOLS: [&str; 4] = [PAGE_WRITE, PAGE_EDIT, PAGE_READ, PRESENT];

/// Kinds of outside thing a live name may name, as `<source>/<kind>`: none
/// has a reader yet, so every such link is drawn as its words.
pub const KINDS: &[&str] = &[];

/// The kind of the resource a staged page is.
const PAGE: &str = "page";

/// `owner`'s staged page, as a resource of the brain's.
fn key(brain: LimbId, owner: TaskId) -> ResourceKey {
    ResourceKey::Limb {
        limb: brain,
        kind: PAGE.into(),
        name: owner.to_string(),
    }
}

/// What an agent calls `resource`.
pub fn name(resource: &ResourceKey) -> &str {
    match resource.kind() {
        PAGE => open::STAGED,
        _ => resource.name(),
    }
}

/// What a call did: the values and facts to state with its outcome.
pub struct Done {
    pub values: Vec<Bytes>,
    pub facts: Vec<Fact>,
    pub outcome: Outcome,
}

/// A call to a page tool, as it runs.
struct On<'a> {
    state: &'a State,
    local: Local<'a>,
    task: &'a Task,
    /// Whose page it is.
    owner: TaskId,
    call: CallId,
    key: ResourceKey,
    text_of: &'a dyn Fn(ValueId) -> Option<String>,
    cite: Cite<'a>,
}

impl On<'_> {
    fn stage(&self) -> Option<&Stage> {
        self.state.page(self.owner)?.stage.as_ref()
    }

    fn at(&self, version: Version) -> Observation {
        Observation {
            resource: self.key.clone(),
            version,
        }
    }

    /// Whether the caller has seen `stage` as it is: it is as the caller, or
    /// a program of its, last read or wrote it. A context from before the
    /// page was a resource has seen what it wrote last.
    fn knows(&self, stage: &Stage) -> bool {
        match saw(self.state, self.call, &self.key) {
            Some(version) => Some(version) == at(&stage.sheet),
            None => self.state.call_owner(stage.by) == Some(self.task.id),
        }
    }
}

/// The version `sheet` is.
fn at(sheet: &Sheet) -> Option<Version> {
    sheet.body.map(|body| Version::Is(body.0))
}

/// The version of `key` that the caller of `call` last saw: what the calls
/// before it in its response, or its program, made of it, and else what its
/// context knew when that response, or that program's, was written.
fn saw(state: &State, call: CallId, key: &ResourceKey) -> Option<Version> {
    let of = |all: &[Observation]| Some(all.iter().find(|o| o.resource == *key)?.version);
    let before = |calls: &[CallId], call: CallId| {
        (calls.iter().take_while(|c| **c != call))
            .filter_map(|c| match state.call(*c)?.outcome()? {
                Outcome::Completed(output) => of(&output.observes),
                _ => None,
            })
            .last()
    };
    let made = &state.call(call)?.call;
    if let Caller::Program { run, .. } = made.caller {
        return before(&state.call(run)?.calls, call).or_else(|| saw(state, run, key));
    }
    (state
        .origin(call)
        .and_then(|response| state.response(response)))
    .and_then(|response| before(&response.calls, state.agent_call(call)))
    .or_else(|| of(&made.expects))
}

/// What a call gives: `model`, `value` for a program where that is not the
/// text of `model`, and what it `observes`.
fn output(
    values: &mut Vec<Bytes>,
    model: Bytes,
    value: Option<Bytes>,
    observes: Vec<Observation>,
) -> Output {
    let output = Output {
        model: model.id(),
        full: None,
        value: value.as_ref().map(Bytes::id),
        observes,
    };
    values.extend(value);
    values.push(model);
    output
}

/// What a call says, as its content.
fn saying(said: &str) -> Bytes {
    blocks(&[text(said)])
}

/// The task whose page `task`'s page tools act on: its nearest ancestor that
/// is not a fork, since a fork is its source doing a step.
pub fn owner(state: &State, task: &Task) -> TaskId {
    state.page_of(task.id)
}

/// Run `tool` for `task`'s call `call`.
pub fn run(
    state: &State,
    values: Values,
    local: Local,
    task: &Task,
    call: CallId,
    tool: &str,
    input: &[u8],
) -> Result<Done, String> {
    let lines = input;
    let input = input_of(input)?;
    let owner = owner(state, task);
    let record = state.call(call).ok_or("the record has lost this call")?;
    let brain = record.limb.ok_or("the harness routed this call nowhere")?;
    let shown = open::path(lines).as_deref() == Some(open::SHOWN_PAGE);
    if shown && tool != PAGE_READ {
        return Err(format!(
            "`{}` is what Max was last shown, which stays as it was: write `{}`, then `present` it",
            open::SHOWN_PAGE,
            open::STAGED
        ));
    }
    let text_of = |v: ValueId| Some(String::from_utf8_lossy(&values(v)).into_owned());
    let cite = |markdown: String| {
        harness_body::cited(&markdown, |label| {
            picture(state, values, task.id, owner, label)
        })
    };
    let on = On {
        state,
        local,
        task,
        owner,
        call,
        key: key(brain, owner),
        text_of: &text_of,
        cite: &cite,
    };
    match tool {
        PAGE_WRITE => {
            let Write { content, .. } = parse(input)?;
            Ok(write(&on, content, false))
        }
        PAGE_EDIT => edit(&on, input),
        PAGE_READ => read(&on, shown, lines),
        PRESENT => present(state, owner, call),
        _ => Err(format!("the harness has no `{tool}`")),
    }
}

/// A call's input as a value.
fn input_of(input: &[u8]) -> Result<Value, String> {
    let value: Value = serde_json::from_slice(input).map_err(|e| format!("invalid input: {e}"))?;
    value.as_object().ok_or("the input must be an object")?;
    Ok(value)
}

/// A body's markdown with its pictures kept as the values that hold them
/// ([`harness_body::cited`]).
type Cite<'a> = &'a dyn Fn(String) -> String;

/// The value a picture cited by `label` is kept as
/// ([`harness_core::body::Image`]): the result of the settled call of that
/// label that showed exactly one image, made by `task` or under the page's
/// `owner` (a fork's source, or an agent of its), as a report's labels are found.
/// `None` for any other label, which the body's parser then lists.
fn picture(
    state: &State,
    values: Values,
    task: TaskId,
    owner: TaskId,
    label: &str,
) -> Option<String> {
    let label = canonical(label);
    if !label.starts_with(CALL) {
        return None;
    }
    let (_, record) = state.labelled(&label).find(|(id, record)| {
        record.outcome().is_some() && (under(state, *id, task) || under(state, *id, owner))
    })?;
    let Some(Outcome::Completed(output)) = record.outcome() else {
        return None;
    };
    (images(&values(output.model)) == 1).then(|| format!("value:{}", output.model))
}

/// How many images a result's content blocks hold, at any depth.
fn images(content: &[u8]) -> usize {
    fn count(v: &Value) -> usize {
        match v {
            Value::Object(o) if o.get("type").and_then(Value::as_str) == Some("image") => 1,
            Value::Object(o) => o.values().map(count).sum(),
            Value::Array(a) => a.iter().map(count).sum(),
            _ => 0,
        }
    }
    serde_json::from_slice::<Value>(content).map_or(0, |v| count(&v))
}

/// Keep `markdown` as a value of the batch, and name it.
fn stash(values: &mut Vec<Bytes>, markdown: String) -> ValueId {
    let bytes = Bytes::from(markdown);
    let id = bytes.id();
    values.push(bytes);
    id
}

fn parse<T: for<'de> Deserialize<'de>>(input: Value) -> Result<T, String> {
    serde_json::from_value(input).map_err(|e| e.to_string())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Write {
    #[serde(rename = "path")]
    _path: Option<String>,
    /// `body` as a context from before [`crate::open`] writes it.
    #[serde(alias = "body")]
    content: String,
}

/// Stage `content`, unless the page has changed since the caller saw it and
/// it did not `match` the text it replaces.
fn write(on: &On, content: String, matched: bool) -> Done {
    let markdown = (on.cite)(content);
    let mut values = Vec::new();
    let sheet = Sheet {
        body: Some(stash(&mut values, markdown.clone())),
    };
    let stage = on.stage();
    let was = stage.and_then(|s| at(&s.sheet));
    let is = at(&sheet);
    let knew = stage.is_none_or(|s| on.knows(s));
    if let Some(stage) = stage
        && let Some(version) = was
        && was != is
        && !knew
        && !matched
    {
        return refuse(on, stage, version);
    }
    let before = (stage.and_then(|s| s.sheet.body)).and_then(on.text_of);
    let said = saying(&staged(on.state, on.owner, before.as_deref(), &markdown));
    // An edit has not shown its caller the rest of a page that changed.
    let observes = (is.filter(|_| knew || !matched)).map(|v| on.at(v));
    let mut facts = vec![Fact::Page(
        on.owner,
        PageEvent::Edited {
            sheet: Box::new(sheet),
            by: on.call,
        },
    )];
    facts.extend((is.filter(|_| was != is)).map(|version| {
        Fact::Change(Change {
            resource: on.key.clone(),
            version,
            by: Some(on.call),
            content: None,
            wakes: false,
        })
    }));
    let output = output(&mut values, said, None, observes.into_iter().collect());
    Done {
        values,
        facts,
        outcome: Outcome::Completed(output),
    }
}

/// The refusal of a write whose caller has not seen `stage`, the page at
/// `version`: it shows the page, so the caller has seen it once it is told.
fn refuse(on: &On, stage: &Stage, version: Version) -> Done {
    let body = stage.sheet.body.and_then(on.text_of).unwrap_or_default();
    let shown = Opened::of(Vec::new(), &body, b"{}");
    let mut values = Vec::new();
    let shown = output(
        &mut values,
        shown.model,
        Some(shown.value),
        vec![on.at(version)],
    );
    Done {
        values,
        facts: Vec::new(),
        outcome: Outcome::Refused {
            current: vec![on.at(version)],
            shown: Some(shown),
        },
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edits {
    #[serde(rename = "path")]
    _path: Option<String>,
    edits: Vec<Replace>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Replace {
    old: String,
    new: String,
    #[serde(default)]
    all: bool,
}

/// Apply each edit to text that occurs once in the staged body, or, with
/// `all`, at least once, as file edits do.
fn edit(on: &On, input: Value) -> Result<Done, String> {
    let Edits { edits, .. } = parse(input)?;
    let stage = (on.stage()).ok_or("nothing is staged yet: write the page first")?;
    let mut body = stage.sheet.body.and_then(on.text_of).unwrap_or_default();
    for Replace { old, new, all } in &edits {
        // The stage keeps a picture as its value: an old text citing it by
        // its call is read the same way.
        let old = &(on.cite)(old.clone());
        match body.matches(old.as_str()).count() {
            _ if old.is_empty() => return Err("nothing was edited: an `old` is empty".into()),
            1 => body = body.replacen(old.as_str(), new, 1),
            2.. if *all => body = body.replace(old.as_str(), new),
            0 => return Err(format!("nothing was edited: `{old}` is not on the page")),
            _ => {
                return Err(format!(
                    "nothing was edited: `{old}` occurs more than once: give more of the text around it, or `all`"
                ));
            }
        }
    }
    Ok(write(on, body, true))
}

/// What writing the page says: staged, what that changed of what was staged
/// `before`, and each problem that is new with how to write it instead.
fn staged(state: &State, owner: TaskId, before: Option<&str>, markdown: &str) -> String {
    let shown = state.page(owner).is_some_and(|p| !p.versions.is_empty());
    let mut said = match before.map(|before| changed(before, markdown)) {
        None => "Staged.".to_owned(),
        Some(Some(what)) => format!("Staged: {what}."),
        Some(None) => format!("{SAME}: the page is staged as it was."),
    };
    said.push_str(match shown {
        true => {
            " Max sees it when you `present` it; until then he sees the version he was last shown."
        }
        false => " Max sees it when you `present` it.",
    });
    // One that was there before stays unsaid, since its writer left it so.
    let old = before.map(problems).unwrap_or_default();
    let mut problems = problems(markdown);
    problems.retain(|(_, line, problem)| {
        !old.iter()
            .any(|(_, was, had)| (was, had) == (line, problem))
    });
    if !problems.is_empty() {
        said.push_str(" It is drawn as well as it can be, but these differ from what you wrote:");
        for (line, _, problem) in problems {
            let at = line.map_or("The page".to_string(), |l| format!("Line {l}"));
            said.push_str(&format!("\n- {at}: {}", explain(&problem)));
        }
    }
    said
}

/// Each problem of `markdown`: the line it is at, that line's text, and what
/// it is.
fn problems(markdown: &str) -> Vec<(Option<u32>, Option<&str>, Problem)> {
    let (_, found) = harness_body::body(markdown, KINDS);
    let text = |line: u32| markdown.lines().nth((line as usize).saturating_sub(1));
    (found.into_iter())
        .map(|f| (f.line, f.line.and_then(text), f.problem))
        .collect()
}

/// What a problem means to the agent, and how to write it instead.
pub fn explain(problem: &Problem) -> String {
    match problem {
        Problem::Italic => "italic, drawn upright: nothing is italic, since it is harder to read.".into(),
        Problem::Styled => "HTML or styling, drawn as text or dropped: the theme owns the look.".into(),
        Problem::Kind { kind, kinds } if kinds.is_empty() => format!("`{kind}:` names no kind the harness reads, drawn as its words: there are no kinds yet, so link to its URL."),
        Problem::Kind { kind, kinds } => format!("`{kind}:` is not a kind the harness reads ({}), drawn as its words.", kinds.join(", ")),
        Problem::NotFound(of) => format!("{of:?} is not known, drawn as its words."),
        Problem::NoAlt => "an image with no alt text: say what it shows.".into(),
        Problem::Picture { why } => format!("a picture drawn as its alt's words, since {why}. A picture is the label of the call whose result showed it to you (a `read` of the image file, or a screenshot), alone in its paragraph: `![what it shows](call:3fa2c1)`."),
        Problem::Misquoted => "words given as Max's that he did not say, drawn as a plain quote.".into(),
        Problem::Figure { error } => format!("a figure that would not draw: {error}"),
        Problem::Table { why } => format!("a table that reads badly: {why}."),
        Problem::Nested => "nested too deep, drawn as its text: folds do not nest, and nothing nests past 16 levels.".into(),
        Problem::Summary => "a fold's summary that is a label: say what is inside, in under 100 characters.".into(),
        Problem::Escaped => "line breaks that arrived as the two characters `\\n`, so it draws as one paragraph: send real line breaks.".into(),
    }
}

/// The page as staged, or as Max was last `shown` it, headed by where it
/// stands. A program is given only the page.
fn read(on: &On, shown: bool, lines: &[u8]) -> Result<Done, String> {
    let last = (on.state.page(on.owner))
        .and_then(|p| p.versions.last())
        .map(|v| &v.sheet);
    let sheet = match shown {
        true => last.ok_or("Max has not been shown a page yet")?,
        false => {
            &(on.stage())
                .ok_or("nothing is staged yet: write the page first")?
                .sheet
        }
    };
    let body = sheet.body.and_then(on.text_of).unwrap_or_default();
    let mut head = standing(on.state, on.local, on.task);
    match shown {
        true => head.push_str(" As he was shown it:"),
        false if last.is_some_and(|last| last != sheet) => {
            head.push_str(&format!(" That is `{}`. As staged:", open::SHOWN_PAGE));
        }
        false => head.push_str(" As staged:"),
    }
    let observes = at(sheet).filter(|_| !shown).map(|v| on.at(v));
    let mut values = Vec::new();
    let output = output(
        &mut values,
        Opened::of(vec![text(&head)], &body, lines).model,
        Some(Opened::of(Vec::new(), &body, lines).value),
        observes.into_iter().collect(),
    );
    Ok(Done {
        values,
        facts: Vec::new(),
        outcome: Outcome::Completed(output),
    })
}

/// Where `task`'s page stands: whether one is staged, and which version Max
/// was last shown, and when.
pub(crate) fn standing(state: &State, local: Local, task: &Task) -> String {
    let page = state.page(owner(state, task));
    let stage = page.and_then(|p| p.stage.as_ref());
    match (stage, page.and_then(|p| p.versions.last())) {
        (None, _) => "Your page: nothing is on it yet.".to_owned(),
        (Some(_), None) => "Your page: staged, and Max has not been shown it.".to_owned(),
        (Some(stage), Some(shown)) => format!(
            "Your page: {} version {}, which Max was last shown on {}.",
            match stage.sheet == shown.sheet {
                true => "as staged, it is",
                false => "staged, with changes since",
            },
            shown.n,
            local(shown.held)
        ),
    }
}

fn present(state: &State, owner: TaskId, call: CallId) -> Result<Done, String> {
    let page = state.page(owner);
    let stage = page
        .and_then(|p| p.stage.as_ref())
        .ok_or("there is no page to present: write it first")?;
    let said = match page.and_then(|p| p.versions.last()) {
        Some(newest) if newest.sheet == stage.sheet => format!(
            "Presented: version {} still holds. Your turn ends once this round's calls have settled.",
            newest.n
        ),
        newest => format!(
            "Presented as version {}. Your turn ends once this round's calls have settled.",
            newest.map_or(1, |v| v.n + 1)
        ),
    };
    let mut values = Vec::new();
    let output = output(&mut values, saying(&said), None, Vec::new());
    Ok(Done {
        values,
        facts: vec![Fact::Page(owner, PageEvent::Presented { by: call })],
        outcome: Outcome::Completed(output),
    })
}

/// The set's page tools.
pub fn tools() -> Vec<Tool> {
    let present = json!({
        "name": PRESENT,
        "description": "Show Max your staged page and end your turn on his move, once this round's calls have settled.",
        "input_schema": { "type": "object", "properties": {}, "additionalProperties": false }
    });
    vec![
        Tool {
            shown: Some(SAME.into()),
            ..opener(
                PAGE_WRITE,
                "`page:staged`: your page for Max, in place of what was. `content` is the whole of it, in markdown. He sees it when you `present` it.",
            )
        },
        opener(
            PAGE_READ,
            "`page:staged`: your page for Max, and `page:shown`: as he was last shown it.",
        ),
        Tool {
            name: PRESENT.into(),
            definition: present.to_string(),
            audience: Audience::Agent,
            held: false,
            // To present it is to end the turn, which is the agent's.
            returns: None,
            shown: None,
        },
    ]
}
