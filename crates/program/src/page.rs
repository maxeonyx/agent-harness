//! The `max` set's page tools ([`harness_core::page`]): what each call does
//! to the state, as the facts and values the brain states in the batch that
//! settles it, and what the call says back.
//!
//! A page tool never refuses what it can draw: a body breaking the
//! language's rules is taken and its problems are listed in the result, so
//! the agent iterates rather than retries. It says no only when the world
//! did: an edit whose text is not in the page, a present with nothing
//! staged.

use harness_core::ask::{Ask, Verdict, Want};
use harness_core::body::Problem;
use harness_core::call::{CallEvent, Outcome, Output};
use harness_core::fact::Fact;
use harness_core::id::{CallId, TaskId, ValueId};
use harness_core::limb::{Audience, Tool};
use harness_core::page::{PageEvent, Sheet};
use harness_core::state::State;
use harness_core::task::Task;
use harness_core::value::Bytes;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::meta::under;
use crate::render::{Values, blocks, text};

pub use harness_core::task::PRESENT;
pub const PAGE_WRITE: &str = "page_write";
pub const PAGE_EDIT: &str = "page_edit";
pub use harness_core::ask::ASK;

/// Every tool this module runs: the page tools, and the background call of
/// an ask a record still holds open, which only Max's press settles
/// ([`pressed`]).
pub const TOOLS: [&str; 4] = [PAGE_WRITE, PAGE_EDIT, PRESENT, ASK];

/// Item kinds a live name may name: none has a source yet, so every item
/// link is drawn as its words.
pub const KINDS: &[&str] = &[];

/// What a call did: the values and facts to state with its settlement, and
/// what it says back.
pub struct Done {
    pub values: Vec<Bytes>,
    pub facts: Vec<Fact>,
    pub said: String,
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
    task: &Task,
    call: CallId,
    tool: &str,
    input: &[u8],
) -> Result<Done, String> {
    let input = input_of(input)?;
    let owner = owner(state, task);
    let text_of = |v: ValueId| Some(String::from_utf8_lossy(&values(v)).into_owned());
    let cite = |markdown: String| {
        harness_body::cited(&markdown, |label| {
            picture(state, values, task.id, owner, label)
        })
    };
    match tool {
        PAGE_WRITE => write(state, owner, call, input, &cite),
        PAGE_EDIT => edit(state, owner, call, input, &text_of, &cite),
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
/// `owner` (a fork's source, or an agent of its), as `attach` finds them.
/// `None` for any other label, which the body's parser then lists.
fn picture(
    state: &State,
    values: Values,
    task: TaskId,
    owner: TaskId,
    label: &str,
) -> Option<String> {
    if !label.starts_with("call-") {
        return None;
    }
    let (_, record) = state.calls().find(|(id, record)| {
        id.label() == label
            && record.outcome().is_some()
            && (under(state, *id, task) || under(state, *id, owner))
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
    body: String,
}

fn write(
    state: &State,
    owner: TaskId,
    call: CallId,
    input: Value,
    cite: Cite,
) -> Result<Done, String> {
    let Write { body } = parse(input)?;
    let markdown = cite(body);
    let said = staged(state, owner, &markdown);
    let mut values = Vec::new();
    let sheet = Sheet {
        body: Some(stash(&mut values, markdown)),
    };
    Ok(Done {
        values,
        facts: vec![Fact::Page(
            owner,
            PageEvent::Edited {
                sheet: Box::new(sheet),
                by: call,
            },
        )],
        said,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edits {
    edits: Vec<Replace>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Replace {
    old: String,
    new: String,
}

/// Apply each edit to text that occurs once in the staged body, as file
/// edits do.
fn edit(
    state: &State,
    owner: TaskId,
    call: CallId,
    input: Value,
    text_of: &dyn Fn(ValueId) -> Option<String>,
    cite: Cite,
) -> Result<Done, String> {
    let Edits { edits } = parse(input)?;
    let stage = state
        .page(owner)
        .and_then(|p| p.stage.as_ref())
        .ok_or("nothing is staged yet: write the page with `page_write` first")?;
    let mut body = stage.sheet.body.and_then(text_of).unwrap_or_default();
    for Replace { old, new } in &edits {
        // The stage keeps a picture as its value: an old text citing it by
        // its call is read the same way.
        let old = &cite(old.clone());
        match body.matches(old.as_str()).count() {
            _ if old.is_empty() => return Err("nothing was edited: an `old` is empty".into()),
            1 => body = body.replacen(old.as_str(), new, 1),
            0 => return Err(format!("nothing was edited: `{old}` is not on the page")),
            _ => {
                return Err(format!(
                    "nothing was edited: `{old}` occurs more than once; give more of the text around it"
                ));
            }
        }
    }
    write(state, owner, call, json!({ "body": body }), cite)
}

/// What a `page_write` or `page_edit` says: staged, and each problem with
/// how to write it instead.
fn staged(state: &State, owner: TaskId, markdown: &str) -> String {
    let shown = state.page(owner).is_some_and(|p| !p.versions.is_empty());
    let mut said = String::from(match shown {
        true => {
            "Staged. Max sees it when you `present` it; until then he sees the version he was last shown."
        }
        false => "Staged. Max sees it when you `present` it.",
    });
    let (_, problems) = harness_body::body(markdown, KINDS);
    if !problems.is_empty() {
        said.push_str(" It is drawn as well as it can be, but these differ from what you wrote:");
        for f in problems {
            let at = f
                .line
                .map_or("The page".to_string(), |l| format!("Line {l}"));
            said.push_str(&format!("\n- {at}: {}", explain(&f.problem)));
        }
    }
    said
}

/// What a problem means to the agent, and how to write it instead.
pub fn explain(problem: &Problem) -> String {
    match problem {
        Problem::Heading => "a heading, drawn as plain text: say it in a sentence.".into(),
        Problem::Bold => "bold, drawn regular: bold is the harness's, for what Max must answer.".into(),
        Problem::Italic => "italic, drawn upright: nothing is italic, since it is harder to read.".into(),
        Problem::Styled => "HTML or styling, drawn as text or dropped: the theme owns the look.".into(),
        Problem::Kind { kind, kinds } if kinds.is_empty() => format!("`{kind}:` names no kind the harness reads, drawn as its words: there are no kinds yet, so link to its URL."),
        Problem::Kind { kind, kinds } => format!("`{kind}:` is not a kind the harness reads ({}), drawn as its words.", kinds.join(", ")),
        Problem::NotFound(of) => format!("{of:?} is not known, drawn as its words."),
        Problem::NoAlt => "an image with no alt text: say what it shows.".into(),
        Problem::Picture { why } => format!("a picture drawn as its alt's words, since {why}. A picture is the label of the call whose result showed it to you (a `read` of the image file, or a screenshot), alone in its paragraph: `![what it shows](call-3fa2c1)`."),
        Problem::Misquoted => "words given as Max's that he did not say, drawn as a plain quote.".into(),
        Problem::Figure { error } => format!("a figure that would not draw: {error}"),
        Problem::Table { why } => format!("a table that reads badly: {why}."),
        Problem::Nested => "nested too deep, drawn as its text: folds do not nest, and nothing nests past 16 levels.".into(),
        Problem::Summary => "a fold's summary that is a label: say what is inside, in under 100 characters.".into(),
        Problem::Escaped => "line breaks that arrived as the two characters `\\n`, so it draws as one paragraph: send real line breaks.".into(),
    }
}

fn present(state: &State, owner: TaskId, call: CallId) -> Result<Done, String> {
    let page = state.page(owner);
    let stage = page
        .and_then(|p| p.stage.as_ref())
        .ok_or("there is no page to present: write it with `page_write` first")?;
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
    Ok(Done {
        values: Vec::new(),
        facts: vec![Fact::Page(owner, PageEvent::Presented { by: call })],
        said,
    })
}
/// Settle the open ask `call` on the answer Max pressed for it
/// ([`State::pressed`]): what the asker reads as the call's result.
pub fn pressed(state: &State, values: Values, call: CallId) -> Result<Done, String> {
    let (delivery, verdict) = state.pressed(call).ok_or("no answer was pressed")?;
    let record = state.call(call).ok_or("no such ask")?;
    let ask: Ask = serde_json::from_slice(&values(record.call.input))
        .map_err(|e| format!("the ask's input does not read: {e}"))?;
    let answer = match (verdict, &ask.want) {
        (Verdict::Yes, Want::Go) => "Go".to_string(),
        (Verdict::Yes, Want::Do { .. }) => "Done".to_string(),
        (Verdict::Yes, _) => "Yes".to_string(),
        (Verdict::No, _) => "No".to_string(),
        (Verdict::Chose(key), Want::Choose { options, .. }) => {
            match options.iter().find(|o| &o.key == key) {
                Some(o) => format!("{} (`{key}`)", o.label),
                None => format!("`{key}`"),
            }
        }
        (Verdict::Chose(key), _) => format!("`{key}`"),
        (Verdict::Reject, _) => {
            "Wrong question: he rejects its frame, so ask again, revised, or withdraw it"
                .to_string()
        }
    };
    let words = match state.delivery(*delivery).map(|d| &d.delivery.content) {
        Some(harness_core::delivery::Content::Words(w)) => *w,
        _ => return Err("the press came with no words".into()),
    };
    let said = match crate::render::words(&values(words)).is_empty() {
        true => format!("Max answered by pressing: {answer}. He sent no words with it."),
        false => format!(
            "Max answered by pressing: {answer}, with his words `{}`.",
            crate::render::label(words)
        ),
    };
    let (model, outcome) = completed(&said);
    Ok(Done {
        values: vec![model],
        facts: vec![Fact::Call(call, CallEvent::Settled(outcome))],
        said,
    })
}
fn completed(said: &str) -> (Bytes, Outcome) {
    let model = blocks(&[text(said)]);
    let output = Output {
        model: model.id(),
        full: None,
        observes: Vec::new(),
    };
    (model, Outcome::Completed(output))
}
/// The tool definitions.
pub fn tools() -> Vec<Tool> {
    let definitions = [
        json!({
            "name": PAGE_WRITE,
            "description": "Stage your page for Max: one markdown body, replacing what was staged. He sees it when you `present` it.",
            "input_schema": {
                "type": "object",
                "properties": {
                    "body": { "type": "string", "description": "The whole page, in the body language's markdown." }
                },
                "required": ["body"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": PAGE_EDIT,
            "description": "Edit your staged page: each `old` text, which must occur once on it, becomes `new`.",
            "input_schema": {
                "type": "object",
                "properties": {
                    "edits": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": { "old": { "type": "string" }, "new": { "type": "string" } },
                            "required": ["old", "new"],
                            "additionalProperties": false
                        }
                    }
                },
                "required": ["edits"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": PRESENT,
            "description": "Show Max your staged page and end your turn on his move, once this round's calls have settled.",
            "input_schema": { "type": "object", "properties": {}, "additionalProperties": false }
        }),
    ];
    definitions
        .into_iter()
        .map(|definition| Tool {
            name: definition["name"].as_str().expect("a name").into(),
            definition: definition.to_string(),
            audience: Audience::Agent,
            held: false,
        })
        .collect()
}
