//! Keeping what a waiting agent holds cached: the provider forgets a
//! context an hour after it last read it, and to write it again costs
//! twenty to forty times what reading it does. So while an agent waits on
//! work of its own, or a chat waits for Max, the brain sends its last
//! request again shortly before that hour is up, for no answer: a read,
//! which renews the hour. It adds nothing to the context, and the record is
//! a fact of the request it repeats
//! ([`harness_core::model_call::ModelCallEvent::Refreshed`]).
//!
//! An agent that has finished is not kept: of 1,821 that ended in December
//! 2026, 100 were gone on with after the hour. Of 44 times Max left a chat
//! that long, he came back to 37.

use std::collections::BTreeSet;

use harness_core::id::{CallId, ModelCallId, TaskId, Timestamp};
use harness_core::model_call::Ending;
use harness_core::state::{CallRecord, State};
use harness_core::task::{Mode, Scope, Task};

use crate::meta;
use crate::render::Values;

/// How long after the provider last read a context it is read again, and
/// how long that stays worth starting: the hour it is kept, less time for the
/// request to get there.
const EVERY: i64 = 55 * 60_000;
const TRIED_FOR: i64 = 3 * 60_000;

/// How long after its last request a context is kept: work that has not
/// ended by then may be a server, which never does. In the busiest three
/// days of December 2026, no agent waited longer than 4 h and went on. For
/// Max's chats that month 6 h cost the least: 43% of keeping none, where
/// from 2 h to a day cost 47% to 57%.
const KEPT_FOR: i64 = 6 * EVERY;

/// The requests whose context is to be read again at `now`: the last of
/// each task that waits on work of its own or for Max, and that nothing
/// holds or stops.
pub fn due(state: &State, values: Values, now: Timestamp) -> Vec<ModelCallId> {
    if state.hold(now).is_some() || state.shutdown().is_some() {
        return Vec::new();
    }
    let for_max = |task: &Task| task.mode == Mode::UserFacing && !task.is_done();
    let waiting: BTreeSet<TaskId> = (state.open_calls())
        .filter_map(|(id, _)| state.call_owner(id))
        .chain(state.tasks().filter(|t| for_max(t)).map(|t| t.id))
        .collect();
    (waiting.into_iter())
        .filter_map(|task| {
            let id = state.last_requested(task)?;
            let last = state.model_call(id)?;
            let read = last.refreshed.unwrap_or(last.sent).at.0;
            let is_due = (EVERY..EVERY + TRIED_FOR).contains(&(now.0 - read));
            let until = Timestamp(last.sent.at.0 + KEPT_FOR);
            if !is_due || now > until {
                return None;
            }
            let ended = last.ended.as_ref()?;
            let task = state.task(task)?;
            // Its next request goes on from this one: it is in no other, and
            // no compaction has replaced its context.
            let goes_on = matches!(ended.ending, Ending::Responded { .. })
                && last.response.is_some()
                && task.head() == last.response;
            let waits = for_max(task)
                || (state.open_calls())
                    .filter(|(c, _)| state.call_owner(*c) == Some(task.id))
                    .any(|(c, record)| ends(state, values, c, record, until));
            let held = task.drain().is_some() || state.pause(task.id).is_some();
            (goes_on && waits && !held).then_some(id)
        })
        .collect()
}

/// Whether the open `call` may end by itself, and so have its owner go on,
/// `until` then: not a chat for Max or a tab, which end when he or the
/// agent says, nor a time further off.
fn ends(
    state: &State,
    values: Values,
    call: CallId,
    record: &CallRecord,
    until: Timestamp,
) -> bool {
    let input = || values(record.call.input);
    match record.call.tool.as_str() {
        meta::SPAWN => {
            (state.members(Scope::Spawn(call))).any(|m| !m.is_done() && m.mode != Mode::UserFacing)
        }
        meta::WAIT => {
            matches!(meta::wait_ends(&input(), record.made.at), Ok(Some(at)) if at <= until)
        }
        meta::WAKE => meta::wake(&input(), record.made.at).is_ok_and(|w| w.due <= until),
        _ => !state.held(call),
    }
}
