//! Attention: Max's queue, and what he is looking at.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::id::{TaskId, Timestamp};
use crate::state::State;
use crate::task::{Abandoner, Outcome, Scope};

/// What a face shows Max: whether he can see it, whose card is open over
/// the map, and which folded work he opened.
///
/// **Concept.** Demand: who is looking at what. A face's rows, the live
/// progress it is sent and the folds of its map are to be cut to its own
/// `Focus`, so that what a face costs the brain, the wire and Max's laptop
/// follows what is on his screen, not everything the harness holds. A view
/// that needs less (a phone showing only the queue) is a new field here,
/// not a second mechanism.
///
/// It is the face's want as a follower: stated on its link, with the link's
/// first frame and again whenever it changes, and never stored. So it lasts
/// as long as the link. A face that crashed, slept or closed shows Max
/// nothing, with no record left behind to say otherwise; a relink states it
/// afresh, so no lost write can leave a face cut to what it no longer
/// shows. The face answers each statement with a Step, empty if nothing
/// differs, so a face that hears nothing back links again. Max is looking at a face while it is linked and its `Focus` is
/// visible, and at nothing else. A link that states no `Focus` (a tab on a
/// build from before it) is sent everything, as every tab is today, and is
/// not counted as Max looking.
///
/// Time is not in here. Which finished work shows folded is the brain's
/// rule ([`Folds`]), applied where the link is served: it reads which
/// finished tasks were on his screen (the [`crate::fact::Fact::Shown`] a
/// face says) and the brain's clock, and no device's clock decides what
/// the brain sends. A `Focus` only opens what the rule folds.
///
/// **Vision.** "The harness schedules the user": Max is the scarce
/// resource. "Memory that scales with active work." The page is "a graph
/// of everything he is doing", where finished work folds away. Dalkaline,
/// which the harness moves onto, has the same shape: a read request is an
/// impulse folded into subscriptions, who is watching is an ordinary view,
/// and a view nobody watches is not computed.
///
/// Built: the page states it on its link, and the web face cuts each
/// link's rows, detail, folds and live progress to it (`harness-face-web`'s
/// `link`). Not built: nothing else reads it, so no state says whether Max
/// is looking, and the brain still derives every row on each fold
/// (`docs/fast-page.md`, V6).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Focus {
    /// Whether Max can see the face: false while the page is hidden, and for
    /// a closed tab's replica that another tab ships records for. A face he
    /// cannot see is sent only what became of its own records; on showing
    /// again it is sent what changed while it was away.
    pub visible: bool,
    /// The task whose card is open over the map. Its detail and its live
    /// progress are sent to the faces that have it open, and no others.
    pub task: Option<TaskId>,
    /// The folded roots Max opened anyway, restated on each link; the
    /// brain folds by it ([`Folds::reopened`]) and never keeps it. The page
    /// states none: opening a card reopens its fold, and closing it folds it
    /// back. Kept on the wire while a build before that runs.
    pub unfolded: BTreeSet<TaskId>,
}

/// A task in Max's queue.
///
/// **Concept.** Max's queue is not stored. It is derived
/// ([`crate::state::State::queue`]): a task is in it while Max owes it a
/// word ([`crate::task::Task::owed_since`]: a user-facing turn ended, or he
/// interrupted), oldest first. An agent facing him says what it needs from
/// him in its message; a question is not a separate item. Each keeps the
/// time it started waiting, so a task keeps its place through a harness
/// turn (a compaction before its cache expires) and leaves only when Max
/// answers.
///
/// **Vision.** "The harness schedules the user" (Max is the scarce
/// resource every waiting task competes for); several tasks needing him
/// while he watches the tree; [`Focus`], so nothing moves the task he is in
/// from under him.
///
/// **Existing harnesses.** OpenCode, Codex, Pi and Oh My Pi each put one
/// user-facing session in front of Max at a time; a subagent that needs him
/// surfaces through its parent's session or not at all. None has a queue
/// across sessions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Queued {
    pub task: TaskId,
    /// Since when it has waited on him.
    pub since: Timestamp,
}

/// How long finished work stays open once Max has seen it finished.
pub const FOLD_AFTER_SHOWN: i64 = 30 * 60 * 1000;
/// How long finished work Max hasn't been shown stays open: then it folds,
/// marked new to him.
pub const FOLD_UNSHOWN: i64 = 24 * 60 * 60 * 1000;

/// Which finished work shows folded at an instant of the brain's clock: each
/// folded root, and every task folded under one.
///
/// **Concept.** Finished work folds once Max has seen it. The unit is a
/// task with everything it started, and theirs ([`State::owner`]): a whole
/// project when its root is one of his chats, a subtree inside a live one
/// otherwise. It folds once every task in it is done and none of its
/// background work runs, at the earliest of
///
/// - 30 minutes after it finished and he has seen it: its root was shown
///   to him finished ([`State::shown`]), and so was each task in it that
///   failed or finished after its root was first shown,
/// - a day after it finished, seen or not: then it is `new` to him,
/// - at once, if he abandoned its root,
///
/// and never while a task in it has a draft of his that can still be sent,
/// nor while its root's result is still due to its owner, a failure
/// included. (A task in his queue is live, so no finished work holds one.)
/// Folds are maximal: a folded root's owner is not folded. A face showing
/// [`Focus`] sees a root open anyway while its card is open on a task in
/// it, or Max unfolded it or a task above it ([`Folds::reopened`]).
///
/// A function of the state and the instant, so every face agrees, and a
/// relaunch keeps what was shown. `next` is when the next fold falls due,
/// for whoever applies them to wake at.
///
/// **Vision.** "Memory that scales with active work"; the page is "a graph
/// of everything he is doing", where finished work folds away, and nothing
/// that needs him does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Folds {
    pub roots: BTreeMap<TaskId, Fold>,
    /// Each task folded away, its root's own included, by its root.
    pub of: BTreeMap<TaskId, TaskId>,
    pub next: Option<Timestamp>,
}

/// One folded root: what its summary shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fold {
    /// How many tasks it folds, itself included.
    pub tasks: usize,
    /// When the last of them finished.
    pub last: Timestamp,
    /// Folded a day after it finished, not seen by Max.
    pub new: bool,
}

/// What a subtree is, read once: whether all of it is done with no work
/// running, whether any of it holds a draft of Max's, when its last task
/// finished, and what of it was shown to him.
#[derive(Clone, Copy)]
struct Subtree {
    done: bool,
    drafted: bool,
    last: Timestamp,
    /// When the last of its tasks shown to Max was first shown.
    shown: Option<Timestamp>,
    /// When the last of its tasks not shown to him finished.
    unshown: Option<Timestamp>,
    /// Whether a task in it failed and was not shown to him.
    failed_unshown: bool,
}

impl Folds {
    /// The folds at `now`.
    pub fn of(state: &State, now: Timestamp) -> Folds {
        let mut members: BTreeMap<TaskId, Vec<TaskId>> = BTreeMap::new();
        let mut tops = Vec::new();
        for t in state.tasks() {
            match state.owner(t.id) {
                Some(owner) => members.entry(owner).or_default().push(t.id),
                None => tops.push(t.id),
            }
        }
        let drafted: BTreeSet<TaskId> = (state.drafts())
            .filter(|d| d.sent.is_none() && !d.discarded && d.text.is_some())
            .map(|d| d.session)
            .collect();
        let subtrees = Self::read(state, &members, &drafted, &tops);
        let mut folds = Folds::default();
        let mut stack = tops;
        while let Some(root) = stack.pop() {
            let s = subtrees[&root];
            let due = Self::due(state, root, s);
            if s.done && !s.drafted && !Self::owed(state, root) {
                if due <= now {
                    let mut tasks = vec![root];
                    let mut i = 0;
                    while let Some(t) = tasks.get(i) {
                        tasks.extend(members.get(t).into_iter().flatten());
                        i += 1;
                    }
                    for t in &tasks {
                        folds.of.insert(*t, root);
                    }
                    let new = Self::seen(state, root, s).is_none() && !Self::abandoned(state, root);
                    let fold = Fold {
                        tasks: tasks.len(),
                        last: s.last,
                        new,
                    };
                    folds.roots.insert(root, fold);
                    continue;
                }
                folds.next = Some(folds.next.map_or(due, |n| n.min(due)));
            }
            stack.extend(members.get(&root).into_iter().flatten());
        }
        folds
    }

    /// The roots a face showing `focus` sees open anyway: the one its card
    /// is open on a task in, and those Max unfolded, or a task above.
    pub fn reopened(&self, state: &State, focus: &Focus) -> BTreeSet<TaskId> {
        let mut open: BTreeSet<TaskId> = (focus.task)
            .and_then(|t| self.of.get(&t))
            .copied()
            .into_iter()
            .collect();
        for root in self.roots.keys() {
            let mut at = Some(*root);
            while let Some(t) = at {
                if focus.unfolded.contains(&t) {
                    open.insert(*root);
                    break;
                }
                at = state.owner(t);
            }
        }
        open
    }

    /// Every subtree under `tops`, each read after its members.
    fn read(
        state: &State,
        members: &BTreeMap<TaskId, Vec<TaskId>>,
        drafted: &BTreeSet<TaskId>,
        tops: &[TaskId],
    ) -> BTreeMap<TaskId, Subtree> {
        let mut out: BTreeMap<TaskId, Subtree> = BTreeMap::new();
        let mut stack: Vec<(TaskId, bool)> = tops.iter().map(|t| (*t, false)).collect();
        while let Some((task, members_read)) = stack.pop() {
            let under = members.get(&task).into_iter().flatten();
            if !members_read {
                stack.push((task, true));
                stack.extend(under.map(|m| (*m, false)));
                continue;
            }
            let t = state
                .task(task)
                .expect("a member the state names is one of its tasks");
            let outcome = t.outcome();
            let running = state.legs(task).is_some_and(|l| {
                l.work.iter().any(|w| {
                    state
                        .call(w.call)
                        .is_some_and(|r| r.settled.is_none() && r.call.tool != "ask")
                })
            });
            let shown = state.shown(task);
            let mut s = Subtree {
                done: outcome.is_some() && !running,
                drafted: drafted.contains(&task),
                last: t.since,
                shown,
                unshown: shown.is_none().then_some(t.since),
                failed_unshown: shown.is_none() && matches!(outcome, Some(Outcome::Failed { .. })),
            };
            for m in under {
                let m = out[m];
                s.done &= m.done;
                s.drafted |= m.drafted;
                s.last = s.last.max(m.last);
                s.shown = s.shown.max(m.shown);
                s.unshown = s.unshown.max(m.unshown);
                s.failed_unshown |= m.failed_unshown;
            }
            out.insert(task, s);
        }
        out
    }

    /// When Max had seen a finished subtree: its root shown to him, and
    /// each task in it that failed or finished after that shown too, by the
    /// last of those showings. `None` while he hasn't.
    fn seen(state: &State, root: TaskId, s: Subtree) -> Option<Timestamp> {
        let root_shown = state.shown(root)?;
        let later = s.unshown.is_some_and(|u| u > root_shown);
        (!s.failed_unshown && !later).then(|| s.shown.map_or(root_shown, |at| at.max(root_shown)))
    }

    /// When a finished subtree folds, needs aside.
    fn due(state: &State, root: TaskId, s: Subtree) -> Timestamp {
        if Self::abandoned(state, root) {
            return s.last;
        }
        let unseen = Timestamp(s.last.0 + FOLD_UNSHOWN);
        match Self::seen(state, root, s) {
            Some(seen) => Timestamp(seen.max(s.last).0 + FOLD_AFTER_SHOWN).min(unseen),
            None => unseen,
        }
    }

    fn abandoned(state: &State, task: TaskId) -> bool {
        state.task(task).is_some_and(|t| {
            matches!(
                t.outcome(),
                Some(Outcome::Abandoned {
                    by: Abandoner::Max,
                    ..
                })
            )
        })
    }

    /// Whether its result is still to reach its owner.
    fn owed(state: &State, task: TaskId) -> bool {
        state.task(task).is_some_and(|t| match t.scope {
            Scope::Max => false,
            Scope::Spawn(call) => state.due(call),
        })
    }
}
