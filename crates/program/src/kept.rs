//! What an agent's programs keep for its later ones, by two functions of
//! `run`: `keep` sets all of it and `kept` gives it back. A value is the text
//! `crates/script/src/keep.js` saves it as.
//!
//! There is no store beside the record. A `keep` is a call whose input names
//! each text as a value of its own ([`Kept`]), so one passed on unchanged
//! costs only its name; a `kept` is a call given the input of the last `keep`
//! that counts for its agent's context ([`last`]).

use std::collections::BTreeMap;

use harness_core::call::{Call, Caller, Outcome};
use harness_core::context::EntryId;
use harness_core::id::{LimbId, Seq, TaskId, ValueId};
use harness_core::role::Route;
use harness_core::state::{CallRecord, State};
use harness_core::task::{Origin, Task};
use harness_core::value::Bytes;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::render::{Values, blocks, text};

pub const KEEP: &str = "keep";
pub const KEPT: &str = "kept";

/// All that one `keep` keeps: its call's input, and what a `kept` is given.
#[derive(Default, Serialize, Deserialize)]
pub struct Kept {
    kept: Vec<Part>,
}

#[derive(Serialize, Deserialize)]
struct Part {
    name: String,
    bytes: usize,
    text: ValueId,
}

impl Kept {
    /// What a program's `keep` asks for, and the texts it names.
    pub fn of(input: &Value) -> (Kept, Vec<Bytes>) {
        let texts = (input.as_object().into_iter().flatten())
            .filter_map(|(name, text)| Some((name, Bytes::from(text.as_str()?))));
        let part = |(name, text): (&String, Bytes)| {
            let part = Part {
                name: name.clone(),
                bytes: text.len(),
                text: text.id(),
            };
            (part, text)
        };
        let (kept, texts) = texts.map(part).unzip();
        (Kept { kept }, texts)
    }

    fn read(input: &[u8]) -> Kept {
        serde_json::from_slice(input).unwrap_or_default()
    }

    pub fn bytes(&self) -> Bytes {
        let input = serde_json::to_vec(self).expect("names and numbers are JSON");
        input.into()
    }

    /// Each text under its name, as `kept` gives its program.
    pub fn texts(settled: &Value, values: Values) -> Value {
        let kept = Kept::deserialize(settled).unwrap_or_default().kept;
        let text = |p: Part| (p.name, String::from_utf8_lossy(&values(p.text)).into());
        Value::Object(kept.into_iter().map(text).collect())
    }

    /// Each name with its size, or nothing.
    fn sizes(&self) -> Option<String> {
        let sized = |p: &Part| match p.bytes {
            n if n < 1 << 10 => format!("{} ({n} B)", p.name),
            n if n < 1 << 20 => format!("{} ({} KiB)", p.name, n.div_ceil(1 << 10)),
            n => format!("{} ({:.1} MiB)", p.name, n as f64 / f64::from(1 << 20)),
        };
        let sizes: Vec<String> = self.kept.iter().map(sized).collect();
        (!sizes.is_empty()).then(|| sizes.join(", "))
    }

    fn names<'a>(kept: impl Iterator<Item = &'a Part>) -> Option<String> {
        let names: Vec<&str> = kept.map(|p| p.name.as_str()).collect();
        (!names.is_empty()).then(|| names.join(", "))
    }
}

/// The two functions, for the binding of a root that has `run`, whose
/// definition is where the root declares them.
pub fn routes(limb: LimbId) -> [Route; 2] {
    // What a `keep` drops is seen whatever its program returns.
    [(KEEP, Some("No longer kept")), (KEPT, None)].map(|(tool, shown)| Route {
        tool: tool.into(),
        limb,
        program: true,
        shown: shown.map(str::to_owned),
        of: None,
    })
}

/// What `call`, one of the two, says, and for a `kept`, what its program is
/// given.
pub fn run(state: &State, values: Values, call: &Call) -> Result<(Bytes, Option<Bytes>), String> {
    let Caller::Program { task, .. } = call.caller else {
        return Err(format!("`{}` is a function in a `run` program.", call.tool));
    };
    let task = state.task(task).ok_or("its agent is gone")?;
    let had = Kept::read(&last(state, task).map_or(Vec::new(), |c| values(c.call.input)));
    let said = |kept: &Kept| match kept.sizes() {
        Some(sizes) => format!("Kept: {sizes}."),
        None => "Nothing is kept.".to_owned(),
    };
    if call.tool == KEPT {
        return Ok((blocks(&[text(&said(&had))]), Some(had.bytes())));
    }
    let kept = Kept::read(&values(call.input));
    let gone = |p: &&Part| kept.kept.iter().all(|k| k.name != p.name);
    let gone =
        Kept::names(had.kept.iter().filter(gone)).map(|names| format!(" No longer kept: {names}."));
    let said = said(&kept) + &gone.unwrap_or_default();
    Ok((blocks(&[text(&said)]), None))
}

/// The `keep` that says what `task` has: the last of its own programs, or of
/// the task whose context it continues, before it was made. A compaction
/// starts with nothing kept, but for what a `run` in its own round keeps.
fn last<'a>(state: &'a State, task: &Task) -> Option<&'a CallRecord> {
    let mut until: BTreeMap<TaskId, Option<Seq>> = BTreeMap::new();
    let (mut of, mut end) = (Some(task), None);
    while let Some(task) = of {
        until.insert(task.id, end);
        end = Some(task.created.seq);
        of = match task.origin {
            Origin::Fork { from } | Origin::Resume { from } | Origin::Aside { from } => {
                state.task(from)
            }
            Origin::Fresh { .. } => None,
        };
    }
    let context = state.context(task.head()?);
    let compacted = (context.iter().rev()).find_map(|(id, _)| state.compacted(*id));
    let since = compacted.and_then(|c| round(state, c.from));
    let at = |c: &CallRecord| c.settled.as_ref().map(|s| s.at.seq);
    (state.calls().map(|(_, c)| c))
        .filter(|c| c.call.tool == KEEP && matches!(c.outcome(), Some(Outcome::Completed(_))))
        .filter(|c| {
            let task = c.call.caller.task();
            let until = task.and_then(|t| until.get(&t));
            until.is_some_and(|end| end.is_none_or(|end| at(c) < Some(end))) && at(c) > since
        })
        .max_by_key(|c| at(c))
}

/// When the round at `head` began: when the request it answers was sent.
fn round(state: &State, head: EntryId) -> Option<Seq> {
    let request = state.response(head).or_else(|| state.request(head))?;
    Some(request.sent.seq)
}

/// What an agent about to compact is told of what it keeps.
pub fn standing(state: &State, values: Values, task: &Task) -> Option<String> {
    let sizes = Kept::read(&values(last(state, task)?.call.input)).sizes()?;
    Some(format!(
        "Your programs have kept {sizes}. That goes too, unless a `run` beside the compaction keeps it again: \
`await keep(await kept())`."
    ))
}

/// What a compaction of `task`, not made yet, drops.
pub fn dropped(state: &State, values: Values, task: &Task) -> Option<String> {
    let last = last(state, task)?;
    let again = last.settled.as_ref().map(|s| s.at.seq) > round(state, task.head()?);
    let names = Kept::names(Kept::read(&values(last.call.input)).kept.iter())?;
    (!again).then(|| format!("What your programs had kept is gone: {names}."))
}
