//! What a task whose turn it is to send does next: the one place that
//! decides how it goes on from how its last request ended.
//!
//! [`onward`] reads it off the task's head alone. The head is a response, or
//! what a request that gave none had sent, or neither: a context that began,
//! was compacted or was moved since, which owes nothing to how an earlier
//! request ended. Every ending and every reason to stop is a case there, so
//! one the provider adds has to be given an answer.

use harness_core::context::{Entry, EntryId};
use harness_core::id::{ModelCallId, TaskId, Timestamp};
use harness_core::model_call::{Ending, Filtered, Stop};
use harness_core::state::{ModelCallRecord, State};
use harness_core::task::{Mode, Task};

use crate::carry::Why;
use crate::filter;
use crate::policy::{self, Resend};

/// What a task does next.
pub enum Onward {
    /// It sends a request, no sooner than `after`.
    Send { after: Option<Timestamp> },
    /// Its context starts again from a new root.
    Afresh(Why),
    /// It goes back to `to`, and then fails if `fail` says why.
    Back { to: EntryId, fail: Option<String> },
    /// It waits for Max, its turn `turn` over.
    ToMax { turn: ModelCallId },
    /// It fails.
    Fail(String),
}

/// How many responses the harness goes by before it takes the same trouble
/// as new: before it starts a context again a second time, or goes on from
/// a second stop by a safety filter. About 200k tokens of ordinary work,
/// which an agent that only reads back what filled its context does not
/// reach. Without it, that one would go round for ever.
const SOON: u32 = 50;

/// What `task`, whose turn it is to send, does next.
pub fn onward(state: &State, task: &Task) -> Onward {
    let head = task.head().expect("a task that sends has a context");
    if let Some(record) = state.response(head)
        && let Some(ended) = &record.ended
        && let Ending::Responded { stop, filtered, .. } = &ended.ending
    {
        match stop {
            Stop::Refused => {
                let said = filtered.clone().unwrap_or_default();
                return filtered_at(state, task, head, &said);
            }
            // The new root takes the note the agent last packed, and what
            // has been said to it since.
            Stop::ContextWindow if task.ends() => {
                return Onward::Fail("its context filled during its tidy-up turn".into());
            }
            Stop::ContextWindow if started_again(state, task.id, head) => {
                return Onward::Fail(
                    "its context filled again soon after the harness had started it afresh".into(),
                );
            }
            Stop::ContextWindow => return Onward::Afresh(Why::Full),
            // Woken after its turn ended, it sees what it watches as it is
            // now ([`Mode::Standing`]).
            Stop::EndTurn if task.mode == Mode::Standing && !task.ends() => {
                return Onward::Afresh(Why::Woke);
            }
            Stop::EndTurn | Stop::ToolUse | Stop::MaxTokens | Stop::PauseTurn | Stop::Other(_) => {}
        }
    }
    let failures = task.live().map_or(0, |l| l.failures);
    let ended = (state.last_request(task.id))
        .filter(|m| m.call.head() == head)
        .and_then(|m| m.ended.as_ref());
    match ended.and_then(|e| policy::resend(e, failures)) {
        None => Onward::Send { after: None },
        Some(Resend::At(at)) => Onward::Send { after: Some(at) },
        // Only what it brought can be to blame, since its role's root is
        // everyone's: it goes on without that, once.
        Some(Resend::Fail(_))
            if !task.ends() && just_packed(state, head) && !started_again(state, task.id, head) =>
        {
            Onward::Afresh(Why::Refused)
        }
        Some(Resend::Fail(why)) => Onward::Fail(why),
    }
}

/// What follows the response at `head`, which a safety filter stopped: `task` goes on from before what probably set it off
/// ([`filter`]). Stopped again soon after, a chat waits for Max, and goes on
/// once something new reaches it; a task without him ends, its context back
/// at a place it can be resumed from.
fn filtered_at(state: &State, task: &Task, head: EntryId, said: &Filtered) -> Onward {
    if task.ends() {
        return Onward::Fail(format!(
            "Anthropic's safety filter stopped its reply during its tidy-up turn{}",
            filter::given(said)
        ));
    }
    let own =
        (state.model_calls()).find(|(_, m)| m.response == Some(head) && m.call.task == task.id);
    // One it resumed from, which no move of its own goes back past.
    let Some((turn, record)) = own else {
        return Onward::Afresh(Why::Filtered);
    };
    let again = filtered_again(state, record);
    if !again && just_packed(state, record.call.head()) {
        return Onward::Afresh(Why::Filtered);
    }
    let chat = task.mode == Mode::UserFacing;
    if again && chat && task.pending.is_empty() {
        return Onward::ToMax { turn };
    }
    Onward::Back {
        to: filter::back_to(state, task, record, again),
        fail: (again && !chat).then(|| filter::ended(said)),
    }
}

/// Whether `head`, a request's, is the first since its agent compacted.
fn just_packed(state: &State, head: EntryId) -> bool {
    // One that appended nothing ended at the carry itself.
    let base = state.request(head).map_or(head, |r| r.call.base);
    state.compacted(base).is_some_and(|c| c.by.is_some())
}

/// Whether the harness has already started `task` again, [`SOON`] responses
/// or fewer before `head` in the same turn: what filled its context, or was
/// refused in it, is likely back, and would be each time.
fn started_again(state: &State, task: TaskId, head: EntryId) -> bool {
    let (mut at, mut responses) = (Some(head), 0);
    while let Some(entry) = at
        && responses <= SOON
    {
        if let Some(c) = state.compacted(entry).filter(|c| c.task == task) {
            let woke = state.yielded(c.from);
            if c.by.is_none() || woke {
                return !woke;
            }
            at = Some(c.from);
            continue;
        }
        if state.yielded(entry) {
            return false;
        }
        responses += u32::from(state.response(entry).is_some());
        at = state.entry(entry).and_then(Entry::parent);
    }
    false
}

/// Whether a safety filter stopped another of the task's responses, [`SOON`]
/// or fewer before `record`'s in the same turn. It goes by when each was
/// sent, since the task went back from a stopped one: it is not in the
/// context.
fn filtered_again(state: &State, record: &ModelCallRecord) -> bool {
    let mut before: Vec<&ModelCallRecord> = (state.model_calls())
        .map(|(_, m)| m)
        .filter(|m| m.call.task == record.call.task && m.response.is_some())
        .filter(|m| m.sent.seq < record.sent.seq)
        .collect();
    before.sort_by_key(|m| std::cmp::Reverse(m.sent.seq));
    let stops = before
        .iter()
        .take(SOON as usize)
        .filter_map(|m| match &m.ended.as_ref()?.ending {
            Ending::Responded { stop, .. } => Some(stop),
            _ => None,
        });
    stops
        .take_while(|stop| **stop != Stop::EndTurn)
        .any(|stop| *stop == Stop::Refused)
}
