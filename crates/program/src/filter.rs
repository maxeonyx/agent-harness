//! A safety filter's stop: where a task goes back to, and what it is told.
//!
//! A classifier of Anthropic's can stop a response as it streams
//! ([`Stop::Refused`]). While the stopped response stays in the context,
//! later requests to the model keep being stopped, and what it had just read
//! is the likeliest cause. So the task goes back to before that
//! ([`back_to`], a [`harness_core::task::Move::Back`]), and its next request
//! says what happened and what went ([`Gone`]). What it did to the world
//! stays, and so does everything Max said.

use harness_core::call::{Caller, Outcome};
use harness_core::context::{EntryId, Note, Rendered};
use harness_core::delivery::Content;
use harness_core::id::{CallId, TaskId, Timestamp, ValueId};
use harness_core::message::Kin;
use harness_core::model_call::{Ending, Filtered, Stop};
use harness_core::state::{Delivered, ModelCallRecord, State};
use harness_core::task::{Input, Task};

use crate::history;
use crate::open;
use crate::policy;
use crate::render::Values;

/// How much of a call that went is shown, in characters.
const ASKED: usize = 200;

/// How many of the calls that went are named, the latest.
const NAMED: usize = 30;

/// Whether `ending` is a safety filter's stop, with what the provider said
/// of it.
pub fn stopped(ending: &Ending) -> Option<Filtered> {
    match ending {
        Ending::Responded {
            stop: Stop::Refused,
            filtered,
            ..
        } => Some(filtered.clone().unwrap_or_default()),
        _ => None,
    }
}

fn is_stopped(record: &ModelCallRecord) -> bool {
    (record.ended.as_ref()).is_some_and(|e| stopped(&e.ending).is_some())
}

/// What the provider said of it, in brackets, with a space before.
pub fn given(filtered: &Filtered) -> String {
    match (&filtered.category, &filtered.explanation) {
        (None, None) => " (it gave no reason)".into(),
        (Some(category), None) => format!(" (category `{category}`)"),
        (None, Some(why)) => format!(" (its explanation: \"{why}\")"),
        (Some(category), Some(why)) => {
            format!(" (category `{category}`, its explanation: \"{why}\")")
        }
    }
}

/// Whether another of the task's responses was stopped soon before
/// `record`'s: in the same turn, [`policy::STARTED_AGAIN`] responses or
/// fewer before it.
pub fn again(state: &State, record: &ModelCallRecord) -> bool {
    let mut before: Vec<&ModelCallRecord> = (state.model_calls())
        .map(|(_, m)| m)
        .filter(|m| m.call.task == record.call.task && m.response.is_some())
        .filter(|m| m.sent.seq < record.sent.seq)
        .collect();
    before.sort_by_key(|m| std::cmp::Reverse(m.sent.seq));
    (before.into_iter().take(policy::STARTED_AGAIN as usize))
        .take_while(|m| {
            !m.ended.as_ref().is_some_and(|e| {
                matches!(
                    e.ending,
                    Ending::Responded {
                        stop: Stop::EndTurn,
                        ..
                    }
                )
            })
        })
        .any(is_stopped)
}

/// Where `task` goes back to from `record`'s response, which was stopped:
/// before what its request brought in, with the round that asked for it.
/// Where it brought nothing in, or the context was stopped at that place
/// already (`again`), what is to blame is further back: to where the turn began.
pub fn back_to(state: &State, task: &Task, record: &ModelCallRecord, again: bool) -> EntryId {
    let call = &record.call;
    let brought = call.renders.iter().any(|s| match s.from {
        Rendered::Call(call) => (state.call(call)).is_some_and(|c| {
            // Going back to a turn's end asks for these again, unless what
            // started them is not on the way there.
            !matches!(c.call.caller, Caller::Max { .. })
                && (state.origin(call)).is_none_or(|from| state.descends(record.call.base, from))
        }),
        Rendered::Delivery(d) => state.delivery(d).is_some_and(|d| from_afar(state, d)),
        Rendered::Note(_) => false,
    });
    let round = (state.response(call.base))
        .filter(|m| m.call.task == task.id && !m.calls.is_empty())
        .map(|m| m.call.head());
    let before = match round {
        _ if !brought => call.head(),
        Some(asked) => asked,
        None => call.base,
    };
    let to = match again && (before == call.head() || before == call.base) {
        true => state.checkpoint(task).unwrap_or(before),
        false => before,
    };
    // Another task whose context began with the same bytes holds that head.
    match task.context() {
        Some(context) if !state.been_at(task, to) => context.start,
        _ => to,
    }
}

/// Whether a delivery brings in what its reader did not ask for or write:
/// another agent's message, unless it is its owner's.
fn from_afar(state: &State, delivered: &Delivered) -> bool {
    matches!(delivered.delivery.content, Content::Message(_))
        && (state.teller(delivered)).is_none_or(|(_, kin)| kin != Kin::Owner)
}

/// What went from a task's context when it went back from a stopped
/// response.
pub struct Gone {
    /// The response that was stopped.
    pub from: EntryId,
    filtered: Filtered,
    /// The calls whose tool uses or results went, oldest first.
    calls: Vec<CallId>,
    /// What had been brought in, which is left out if it is due again.
    left_out: Vec<Rendered>,
    /// What Max, or a script, said there, and when: said again.
    pub words: Vec<(ValueId, Timestamp)>,
}

impl Gone {
    /// What went when `task` last went back, if its last response was
    /// stopped and no request has said so yet. `None` in a context started
    /// again, whose carry says it ([`crate::carry::Why::Filtered`]).
    pub fn of(state: &State, task: &Task) -> Option<Gone> {
        let record = state.last_request(task.id)?;
        let filtered = stopped(&record.ended.as_ref()?.ending)?;
        let (head, from) = (task.head()?, record.response?);
        if head == from || !state.descends(from, head) {
            return None;
        }
        let mut gone = Gone {
            from,
            filtered,
            calls: Vec::new(),
            left_out: Vec::new(),
            words: Vec::new(),
        };
        gone.path(state, task.id, head, from);
        Some(gone)
    }

    /// Add what is on the path to `from` that is not on the one to `head`,
    /// and on any it says an earlier stop left.
    fn path(&mut self, state: &State, task: TaskId, head: EntryId, from: EntryId) {
        let mut path = state.path(task, from, &|e| state.descends(head, e));
        path.reverse();
        for (entry, _) in path {
            if let Some(response) = state.response(entry).filter(|m| m.call.task == task) {
                response.calls.iter().for_each(|call| self.call(*call));
            }
            for span in state.rendered(task, entry).unwrap_or_default() {
                match span.from {
                    Rendered::Note(Note::Moved { from }) => self.path(state, task, head, from),
                    _ => self.rendered(state, task, &span.from),
                }
            }
        }
    }

    fn call(&mut self, call: CallId) {
        if !self.calls.contains(&call) {
            self.calls.push(call);
        }
    }

    fn rendered(&mut self, state: &State, task: TaskId, from: &Rendered) {
        let mut said = |words: ValueId, at: Option<Timestamp>| {
            if let Some(at) = at.filter(|_| !self.words.iter().any(|(w, _)| *w == words)) {
                self.words.push((words, at));
            }
        };
        match *from {
            Rendered::Call(call) => {
                self.call(call);
                self.left_out.push(from.clone());
            }
            Rendered::Delivery(id) => {
                let Some(delivered) = state.delivery(id) else {
                    return;
                };
                if let Content::Words(words) = delivered.delivery.content {
                    said(words, Some(delivered.at.at));
                } else if from_afar(state, delivered) {
                    self.left_out.push(from.clone());
                }
            }
            Rendered::Note(Note::Kept { words }) => {
                said(words, state.said_to(task, words).or(state.said(words)));
            }
            Rendered::Note(_) => {}
        }
    }

    /// What to say in place of `input`, due again, if it is left out.
    pub fn instead(&self, state: &State, input: &Input) -> Option<String> {
        let from = match *input {
            Input::Background(call) | Input::Late(call) | Input::MaxAction(call) => {
                Rendered::Call(call)
            }
            Input::Delivery(id) => Rendered::Delivery(id),
            Input::Result(_) | Input::Passed(_) => return None,
        };
        if !self.left_out.contains(&from) {
            return None;
        }
        let why = "as it may be what set the safety filter off";
        Some(match from {
            Rendered::Delivery(id) => {
                let from = (state.delivery(id)).and_then(|d| state.task(state.teller(d)?.0));
                let from = from.map_or("An agent".to_owned(), |t| format!("`{}`", t.name));
                format!(
                    "[harness] {from} sent you a message, left out here {why}. If you need it, ask for it in other words."
                )
            }
            Rendered::Call(call) => format!(
                "[harness] The result of `{}` is left out, {why}.",
                call.label()
            ),
            Rendered::Note(_) => return None,
        })
    }

    /// What the task's next request says of it. The scripted model knows
    /// its words (`harness_provider`'s `STOPPED`).
    pub fn said(&self, state: &State, values: Values, reads: bool) -> String {
        let mut said = format!(
            "[harness] Anthropic's safety filter stopped your last reply partway{}. The harness took that reply out of \
your context, since while it stays every later reply is likely to be stopped too.",
            given(&self.filtered)
        );
        let unrun = &self.filtered.unrun;
        if !unrun.is_empty() {
            let names: Vec<_> = unrun.iter().map(|name| format!("`{name}`")).collect();
            said.push_str(&format!(
                " It was asking for {}, which did not run.",
                names.join(", ")
            ));
        }
        if self.calls.is_empty() {
            said.push_str(
                " What set it off was probably what you were writing, or what you had just been told: don't write that \
again. Go on with the rest of your work, and say what you left out.",
            );
            return said;
        }
        said.push_str(
            " What you had just read probably set it off, so that is gone too: your context is back to before the calls \
below. They did run, and what they did stands, so don't repeat one that changed something. Read a file again before \
relying on it.\n",
        );
        let earlier = self.calls.len().saturating_sub(NAMED);
        if earlier > 0 {
            said.push_str(&format!("- {earlier} earlier calls\n"));
        }
        for &call in &self.calls[earlier..] {
            if let Some(line) = line(state, values, call) {
                said.push_str(&format!("- {line}\n"));
            }
        }
        said.push_str(
            "Don't fetch the material that set it off again, in any form. Go on with the rest of your work, and say what \
you left out.",
        );
        if reads {
            said.push_str(
                " If you need a result above that clearly has nothing to do with it, `read` it by its label.",
            );
        }
        said
    }
}

/// A call that went: what it was, and how it ended.
fn line(state: &State, values: Values, call: CallId) -> Option<String> {
    let record = state.call(call)?;
    let input = String::from_utf8_lossy(&values(record.call.input)).into_owned();
    let how = match record.outcome() {
        None => "still running, and still yours",
        Some(Outcome::Completed(_)) => "completed",
        Some(Outcome::Failed(_)) => "failed",
        Some(Outcome::Refused { .. }) => "had no effect",
        Some(Outcome::Interrupted { .. }) => "was stopped",
        Some(Outcome::Unknown) => "ended unknown: check before repeating it",
    };
    Some(format!(
        "`{}` (`{}`) {}: {how}",
        open::named(&record.call, values),
        call.label(),
        history::cut(&input, ASKED),
    ))
}

/// Why a task without Max ends, stopped again: for its owner.
pub fn ended(filtered: &Filtered) -> String {
    format!(
        "Anthropic's safety filter stopped its reply{}, soon after stopping another: what it was reading or writing \
sets the filter off. The work it had done stands. Give what is left of its task to an agent that keeps off that material, or resume it \
with that said",
        given(filtered)
    )
}

/// What Max reads while his chat waits for him, stopped again.
pub fn waits(filtered: &Filtered) -> String {
    format!(
        "Anthropic's safety filter stopped this reply{}. That is an automatic check outside the model, not Claude's \
choice. It had stopped another just before, so this chat waits for you; what it started still runs. Write to go on: it \
drops what probably set the filter off, and keeps what you said. If it is stopped again, edit an earlier message to go \
back further.",
        given(filtered)
    )
}
