//! What a task whose turn it is to send does next: the one place that
//! decides how it goes on from how its last request ended.
//!
//! [`onward`] reads it off the task's head alone. The head is a response, or
//! what a request that gave none had sent, or neither: a context that began,
//! was compacted or was moved since, which owes nothing to how an earlier
//! request ended. Every ending and every reason to stop is a case there, so
//! one the provider adds has to be given an answer.

use harness_core::context::{Entry, EntryId};
use harness_core::id::{TaskId, Timestamp};
use harness_core::model_call::{Ending, Filtered, Stop};
use harness_core::state::{ModelCallRecord, State};
use harness_core::task::{Mode, Stuck, Task};

use crate::carry::Why;
use crate::filter;
use crate::policy::{self, Blame, Resend};

/// What a task does next.
pub enum Onward {
    /// It sends a request, no sooner than `after`.
    Send { after: Option<Timestamp> },
    /// Its context starts again from a new root.
    Afresh(Why),
    /// It goes back to `to`, and then fails if `fail` says why.
    Back { to: EntryId, fail: Option<String> },
    /// It cannot be carried on: a chat of Max's waits for him, and any other
    /// task fails.
    GiveUp(Stuck),
}

/// How many responses the harness goes by before it takes the same trouble
/// as new: before it starts a context again a second time, or goes on from
/// a second stop by a safety filter. About 200k tokens of ordinary work,
/// which an agent that only reads back what filled its context does not
/// reach. Without it, that one would go round for ever.
const SOON: u32 = 50;

/// How many responses to one request this build cannot read before the
/// request is given up.
const READS: u32 = 3;

/// What `task`, whose turn it is to send, does next.
pub fn onward(state: &State, task: &Task) -> Onward {
    let head = task.head().expect("a task that sends has a context");
    // A chat that was stuck, and has been moved on: it tries again.
    let stood = task.live().and_then(|l| l.stuck.as_ref());
    let moved_on = stood.is_some_and(|s| !s.tried);
    let give_up = |why: &str, said: Option<String>, way: &str| {
        let (why, way) = (why.to_owned(), way.to_owned());
        Onward::GiveUp(Stuck { why, said, way })
    };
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
                return give_up("its context filled during its tidy-up turn", None, "");
            }
            Stop::ContextWindow if !moved_on && started_again(state, task.id, head) => {
                return give_up(
                    "its context filled again soon after the harness started it afresh",
                    None,
                    "Write what to leave out, and the chat starts afresh again. If what you gave it is itself too long, start a new chat.",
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
        // The context as it was, with what moved it on: what was wrong may
        // have been put right.
        Some(Resend::Fail { .. }) if moved_on => Onward::Send { after: None },
        // The model's own slip can make a response no build reads, so it is
        // asked again, as after one cut off.
        Some(Resend::Fail {
            by: Blame::Reader, ..
        }) if let tries @ ..READS = unread(state, task.id, head) => {
            let at = ended.expect("a request that failed").at.at;
            let after = Timestamp(at.0 + policy::backoff_ms(tries, true));
            Onward::Send { after: Some(after) }
        }
        Some(Resend::Fail { why, said, by }) => {
            let way = match by {
                Blame::Account => {
                    "That is about your account or its model, not your words. Once it is put right, write anything to go on."
                }
                Blame::Reader => {
                    "That is a fault in the harness, not your words. Write anything to try again."
                }
                Blame::Context if started_again(state, task.id, head) => {
                    "The chat had already started afresh, so the fault is probably the harness's, not your words. Write \
anything to try again."
                }
                // Its role's root is everyone's, so what is to blame is in
                // what it packed, or has done since: it goes on without that.
                Blame::Context if !task.ends() && just_packed(state, head) => {
                    return Onward::Afresh(Why::Refused { packed: true });
                }
                Blame::Context if !task.ends() && stood.is_some() => {
                    return Onward::Afresh(Why::Refused { packed: false });
                }
                Blame::Context => {
                    "Write anything to try again, or edit your last words. If it's rejected again, the chat starts \
afresh from its last notes and your words."
                }
            };
            give_up(why, Some(said), way)
        }
    }
}

/// What follows the response at `head`, which a safety filter stopped: `task` goes on from before what probably set it off
/// ([`filter`]). Stopped again soon after, a chat waits for Max, and goes on
/// once something new reaches it; a task without him ends, its context back
/// at a place it can be resumed from.
fn filtered_at(state: &State, task: &Task, head: EntryId, said: &Filtered) -> Onward {
    if task.ends() {
        let why = format!(
            "Anthropic's safety filter stopped its reply during its tidy-up turn{}",
            filter::given(said)
        );
        let way = String::new();
        return Onward::GiveUp(Stuck {
            why,
            said: None,
            way,
        });
    }
    let own =
        (state.model_calls()).find(|(_, m)| m.response == Some(head) && m.call.task == task.id);
    // One it resumed from, which no move of its own goes back past.
    let Some((_, record)) = own else {
        return Onward::Afresh(Why::Filtered);
    };
    let again = filtered_again(state, record);
    if !again && just_packed(state, record.call.head()) {
        return Onward::Afresh(Why::Filtered);
    }
    let chat = task.mode == Mode::UserFacing;
    if again && chat && task.pending.is_empty() {
        return Onward::GiveUp(filter::waits(said));
    }
    Onward::Back {
        to: filter::back_to(state, task, record, again),
        fail: (again && !chat).then(|| filter::ended(said)),
    }
}

/// How many responses to `task`'s request at `head` this build could not
/// read.
fn unread(state: &State, task: TaskId, head: EntryId) -> u32 {
    let unread = |m: &&ModelCallRecord| {
        m.call.task == task
            && m.call.head() == head
            && (m.ended.as_ref()).is_some_and(|e| {
                matches!(
                    e.ending,
                    Ending::Failed {
                        unreadable: true,
                        ..
                    }
                )
            })
    };
    (state.model_calls().map(|(_, m)| m).filter(unread)).count() as u32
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
