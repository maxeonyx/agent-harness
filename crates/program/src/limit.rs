//! A command that reaches its time limit while its agent waits on it: its
//! limb keeps it running, and it moves to the background, so the agent
//! decides whether to `wait` for it or `stop` it.
//!
//! The limb says so as a change of the resource [`OUTPUT`] named by the
//! call, whose content is what the command had printed by then. So what an
//! agent is told of it comes from the records, whichever of the brain and
//! the limb has restarted since, and no fact exists for it alone.

use harness_core::call::{Caller, RUN};
use harness_core::id::{CallId, LimbId};

use harness_core::resource::ResourceKey;
use harness_core::state::{CallRecord, Current, State};
use harness_core::task::{PRESENT, Phase, Scope, Task};

use crate::meta::WAIT;

/// The kind of the resource, in the workspace's words
/// (`harness_limb_workspace`).
const OUTPUT: &str = "output";

/// What its limb said of `call` when it reached its time limit, if it did
/// while its round waited on it.
pub(crate) fn reached(state: &State, call: CallId) -> Option<&Current> {
    let record = state.call(call)?;
    let said = state.resource(&ResourceKey::Limb {
        limb: limb(state, record)?,
        kind: OUTPUT.into(),
        name: call.to_string(),
    })?;
    (record.backgrounded.is_none_or(|b| said.at.seq < b.seq)).then_some(said)
}

/// The call that reached its time limit before `call`, of the same round,
/// moved to the background with it because it runs after it.
pub(crate) fn before(state: &State, call: CallId) -> Option<CallId> {
    let moved = state.call(call)?.backgrounded?.seq.n;
    let response = state.response(state.origin(call)?)?;
    (response.calls.iter().copied())
        .take_while(|c| *c != call)
        .find(|c| {
            (state.call(*c)).is_some_and(|r| r.backgrounded.is_some_and(|b| b.seq.n == moved))
                && reached(state, *c).is_some()
        })
}

/// The calls of rounds to move to the background now: of each task's, those
/// at their time limit, and those that run after them, a spawn whose agent
/// starts after them included, so their order stands.
pub fn moves(state: &State) -> Vec<CallId> {
    let mut tasks: Vec<_> = state
        .open_calls()
        .filter(|(id, r)| r.backgrounded.is_none() && reached(state, *id).is_some())
        .filter_map(|(_, r)| match r.call.caller {
            Caller::Agent { task, .. } => Some(task),
            _ => None,
        })
        .collect();
    tasks.sort_unstable();
    tasks.dedup();
    (tasks.into_iter())
        .filter_map(|t| state.task(t))
        .flat_map(|t| of_round(state, t))
        .collect()
}

fn of_round(state: &State, task: &Task) -> Vec<CallId> {
    // One that is stopping takes its calls with it.
    let Some(Phase::Acting(step)) = task.phase().filter(|_| task.drain().is_none()) else {
        return Vec::new();
    };
    // The calls of a new context's own start answer no response.
    if step.response.is_none() {
        return Vec::new();
    }
    let mut moved: Vec<(CallId, &CallRecord)> = Vec::new();
    for call in &step.outstanding {
        let Some(record) = state.call(*call) else {
            continue;
        };
        // Waiting in the background is not waiting.
        if record.call.tool == WAIT || record.abandoned || record.stopping.is_some() {
            continue;
        }
        let after = moved.iter().any(|(_, m)| {
            m.call.tool == RUN
                || [RUN, PRESENT].contains(&record.call.tool.as_str())
                || limb(state, m) == limb(state, record)
        }) || (!moved.is_empty()
            && (state.members(Scope::Spawn(*call))).any(|t| state.preceded(t)));
        if after || reached(state, *call).is_some() {
            moved.push((*call, record));
        }
    }
    moved.into_iter().map(|(call, _)| call).collect()
}

fn limb(state: &State, record: &CallRecord) -> Option<LimbId> {
    state.resolve(record.limb?)
}
