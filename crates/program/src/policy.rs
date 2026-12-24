//! Policy: every decision the core leaves open, apart from what a request
//! renders and how it is worded ([`crate::render`]).

use std::time::Duration;

use harness_core::context::{Entry, EntryId};
use harness_core::id::{ModelCallId, Timestamp};
use harness_core::model_call::Ending;
use harness_core::resource::{ResourceKey, Version};
use harness_core::role::Role;
use harness_core::state::{Ended, State};
use harness_core::task::{Origin, Task};

/// The soft limit of context in a window of `window`, past which each
/// request tells the agent to compact now: 300k, or 80% of a smaller window,
/// before the provider refuses it and the harness compacts it with no
/// summary of the agent's.
pub fn limit(window: u64) -> u64 {
    (window * 80 / 100).min(300_000)
}

/// How many tokens of context, in a window of `window`, make each request
/// offer the agent a compaction in its own time: the last 50k before the
/// [`limit`].
pub fn offer_at(window: u64) -> u64 {
    limit(window).saturating_sub(50_000)
}

/// How long to wait before resending after `failures` failures in a row:
/// 2, 4, 8, 16, 32 seconds, then a minute for as long as it takes, so a task
/// carries on within a minute of the network or the provider coming back.
/// `paid`, the provider took the request and its response broke off, costs
/// usage each time, so after 15 minutes of those it waits 10 minutes.
pub fn backoff_ms(failures: u32, paid: bool) -> i64 {
    match failures {
        20.. if paid => 600_000,
        _ => (1000 << failures.min(6)).min(60_000),
    }
}

/// What a task does after `failures` failed requests in a row, the last
/// one's turn `last`.
#[derive(Clone, Debug, PartialEq)]
pub enum Resend {
    /// It sends again at this time: after the backoff, or the provider's
    /// own retry time if that is later.
    At(Timestamp),
    /// It is given up, for this reason: the same request would fail the same
    /// way again ([`Ending::recurs`]). An outage, however long, is no reason.
    Fail {
        why: &'static str,
        said: String,
        by: Blame,
    },
}

/// What is to blame for a request that would fail the same way again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Blame {
    /// What it holds.
    Context,
    /// Max's account, or the model it names, whatever it holds.
    Account,
    /// This build, which could not read the response.
    Reader,
}

/// What a task does after `failures` failed requests in a row, the last one
/// ending `last`; `None` when none has failed.
pub fn resend(last: &Ended, failures: u32) -> Option<Resend> {
    if failures == 0 {
        return None;
    }
    let after = |paid| Timestamp(last.at.at.0 + backoff_ms(failures, paid));
    Some(match &last.ending {
        Ending::Failed {
            status,
            message,
            unreadable,
            ..
        } if last.ending.recurs() => {
            let said = match status {
                Some(s) => format!("{s}: {message}"),
                None => message.clone(),
            };
            let (why, by) = match (unreadable, status) {
                (true, Some(_)) => (
                    "this build could not read Anthropic's response",
                    Blame::Reader,
                ),
                (true, None) => ("the harness could not make the request", Blame::Context),
                (false, Some(402..=404)) => ("Anthropic rejected the request", Blame::Account),
                (false, _) => ("Anthropic rejected the request", Blame::Context),
            };
            Resend::Fail { why, said, by }
        }
        Ending::Failed { status, retry, .. } => {
            let after = after(*status == Some(200));
            Resend::At(retry.map_or(after, |r| r.max(after)))
        }
        Ending::Responded { .. }
        | Ending::Limited { .. }
        | Ending::SignedOut
        | Ending::Cut { .. }
        | Ending::Lost => Resend::At(after(false)),
    })
}

/// Where a request asks the provider to cache, at most the provider's four
/// places: the end of the root, the task's [`checkpoint`], the end of the
/// context the request extends, the end of a shared brief it appends, and
/// its new tail.
///
/// The middle ones are what make fan-outs and compactions cheap. A fork
/// starts on its parent's response, which no parent request ever marked,
/// and fresh siblings append the same brief to the same root, so the first
/// request of the first sibling writes that prefix and the others read it
/// ([`hold`]). A fork's compaction goes back to its checkpoint
/// ([`keeps`]), which each request since has kept warm by marking it; any
/// other starts from a root its role shares. The same mark on an ordinary
/// turn re-reads the previous request's prefix. A brief is only on a
/// context's first request, which has no checkpoint yet, so the four are
/// enough.
pub fn breakpoints(
    root: EntryId,
    checkpoint: Option<EntryId>,
    shared: &[EntryId],
    tail: EntryId,
) -> Vec<EntryId> {
    let mut at = vec![root];
    for &id in checkpoint.iter().chain(shared).chain([&tail]) {
        if !at.contains(&id) {
            at.push(id);
        }
    }
    if at.len() > 4 {
        at.drain(1..at.len() - 3);
    }
    at
}

/// Fan-out gating: hold a task's request while another's, of the requests in
/// flight (`flying`), is still writing this one's prefix to the provider's
/// cache: it is on the same model, its context contains this task's head, and
/// neither it nor another such has had its first byte. Siblings over one cold
/// prefix (forks at one response, fresh tasks on one seed) then pay one cache
/// write between them instead of one each. The provider caches per model, so
/// a request on another model writes nothing this one could read, and is not
/// waited for.
pub fn hold(state: &State, task: &Task, flying: impl IntoIterator<Item = ModelCallId>) -> bool {
    let (Some(head), Some(role)) = (task.head(), state.role(task.role)) else {
        return false;
    };
    let model = task.tuning.model(role);
    let mut writing = (flying.into_iter().filter_map(|id| state.model_call(id)))
        .filter(|m| {
            let context = state.context(m.call.head());
            let on = match (&m.call.model, context.first()) {
                (Some(named), _) => Some(named),
                (None, Some((_, Entry::Root(root)))) => Some(&root.model),
                _ => None,
            };
            on.is_some_and(|on| on == model) && context.iter().any(|(id, _)| *id == head)
        })
        .peekable();
    writing.peek().is_some() && writing.all(|m| m.first_byte.is_none())
}

/// How long a call has to stop when no task reading it has a deadline (Max
/// interrupted it, or its task is failing): `SIGTERM`, then `SIGKILL` at
/// this.
pub const CALL_GRACE: Duration = Duration::from_secs(10);

/// How long a member has to stop when the task that owns it is failing
/// rather than being stopped, and so has no deadline to share.
pub const MEMBER_STOP: Duration = Duration::from_secs(60);

/// How long Ctrl-C (or `SIGTERM`) gives the requests in flight to finish
/// before they are cut and the brain exits: long enough for nearly any
/// response, since a cut one is paid for and lost. A second signal cuts
/// them now.
pub const DRAIN: Duration = Duration::from_secs(300);

/// How much of [`DRAIN`] a brain handing over may spend with Max's chats
/// still sending, while the other agents' requests finish. Of 166 relaunches
/// to 25 Dec 2026, 3 waited longer; what is left is time for
/// a response of his chats' to finish.
pub const LEAVING: Duration = Duration::from_secs(150);

/// How long the requests in flight have instead when the machine is going
/// down: systemd gives everything the user runs a minute (Fedora's
/// `TimeoutStopSec=` for `user@.service`), then kills it, and the brain has
/// its limbs to end and its last seed to write (11 s at most on work's, 24
/// Dec 2026).
pub const MACHINE_DRAIN: Duration = Duration::from_secs(10);

/// How long past a deadline the brain waits for a process it owns to
/// confirm its exit before killing it.
pub const HARD_WAIT: Duration = Duration::from_secs(2);

/// The time to give what an owner whose deadline is `deadline` owns, asked
/// at `now`: three quarters of what it has left, so it keeps the rest to
/// clean up after them; none once less than a second is left.
pub fn share(now: Timestamp, deadline: Timestamp) -> u64 {
    match u64::try_from(deadline.0 - now.0) {
        Ok(left) if left >= 1000 => left / 4 * 3,
        _ => 0,
    }
}

/// A duration as the milliseconds a fact states.
pub fn ms(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

/// The most context a compaction keeps: half the [`limit`], so a context
/// compacted onto its checkpoint has room to work before the next one.
pub fn keep_at(window: u64) -> u64 {
    limit(window) / 2
}

/// Whether a fresh agent can work in `role` here: its definition still
/// stands, and some limb offers its every tool set. So one for a browser
/// this machine doesn't have (`browser:kibra`) is never offered, rather than
/// started without it.
pub fn startable(state: &State, role: &Role) -> bool {
    let source = role.source.as_ref();
    let gone = (source.and_then(|s| state.resource(&s.resource)))
        .is_some_and(|now| now.version == Version::Gone);
    let offered = |set: &String| state.limbs().any(|l| l.offer(set).is_some());
    !gone && role.tools.iter().all(offered)
}

/// Whether a resource is one a root embodies, so only a new root takes up
/// its change.
pub fn rooted(resource: &ResourceKey) -> bool {
    resource.kind() == "role" || resource.kind() == "instructions"
}

/// Whether `task` works from the context it was forked with: it began as an
/// agent's fork, or resumes a task that did, and has not started from a new
/// root since. A fork Max makes is a chat like any other, which may live for
/// weeks: what it was forked with is its past, and it compacts clean.
pub fn forked(state: &State, task: &Task) -> bool {
    let start = task.context().and_then(|c| state.entry(c.start));
    if matches!(start, Some(Entry::Root(_))) {
        return false;
    }
    match task.origin {
        Origin::Fork { .. } => task.by.is_some(),
        Origin::Aside { .. } => true,
        Origin::Resume { from } => state.task(from).is_some_and(|t| forked(state, t)),
        Origin::Fresh { .. } => false,
    }
}

/// The checkpoint `task`'s next compaction goes back to; `None` for a new
/// root, in a model whose window is `window`.
///
/// A new root is where every compaction starts, so the new context holds the
/// role as it is now, how the task began and what the agent brought, and
/// nothing it left behind; and it costs little, since every agent of the
/// role shares the root in the cache. Only a fork goes back to a checkpoint:
/// what it was forked with is what it works from, and it was cached. It
/// too starts from a new root once that context is no longer worth keeping
/// ([`reroot`]), or when it moves, since a root names its directory.
pub fn keeps(state: &State, task: &Task, window: u64) -> Option<EntryId> {
    if !forked(state, task) || task.moving.is_some() || reroot(state, task, window) {
        return None;
    }
    checkpoint(state, task)
}

/// Where `task` could go back to, among the checkpoints of its context
/// ([`State::checkpoint`]): the latest, or, for one that works from the
/// context it was forked with, the head of its first request, which holds
/// that context and its mandate and none of its own work, its earlier
/// packages among it.
pub fn checkpoint(state: &State, task: &Task) -> Option<EntryId> {
    if !forked(state, task) {
        return state.checkpoint(task);
    }
    let start = task.context()?.start;
    (state.context(task.head()?).iter())
        .map(|(id, _)| *id)
        .find(|id| (state.request(*id)).is_some_and(|request| request.call.base == start))
}

/// Whether a fork's context is no longer worth keeping, for a model whose
/// window is `window`: its role, its tool sets' or its directory's
/// instructions, or its model changed since its root was rendered, or what
/// its checkpoint keeps is past [`keep_at`].
pub fn reroot(state: &State, task: &Task, window: u64) -> bool {
    let Some(context) = task.context() else {
        return false;
    };
    let entries = state.context(context.head);
    let model = state.role(task.role).map(|role| task.tuning.model(role));
    let remodelled = match entries.first() {
        Some((_, Entry::Root(root))) => model.is_some_and(|m| m != root.model),
        _ => false,
    };
    let moved = context.knows.iter().any(|(resource, known)| {
        rooted(resource)
            && state
                .resource(resource)
                .is_some_and(|now| now.version != known.has)
    });
    if remodelled || moved {
        return true;
    }
    // The first request whose prompt reached the checkpoint measures what
    // compacting onto it keeps.
    let Some(checkpoint) = checkpoint(state, task) else {
        return false;
    };
    let kept = (entries.iter())
        .skip_while(|(id, _)| *id != checkpoint)
        .find_map(|(id, _)| {
            [state.request(*id), state.response(*id)]
                .into_iter()
                .flatten()
                .find_map(|r| r.ended.as_ref()?.usage.as_ref())
        });
    kept.is_some_and(|kept| {
        kept.input + kept.cache_read + kept.cache_write_short + kept.cache_write_long
            > keep_at(window)
    })
}
