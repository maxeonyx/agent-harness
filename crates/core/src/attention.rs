//! Attention: Max's queue, and what he is looking at.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::id::{TaskId, Timestamp};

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
/// rule, applied where the link is served: it reads what Max has seen (the
/// [`crate::fact::Fact::Seen`] his acts carry) and the brain's clock, and
/// no device's clock decides what the brain sends.
///
/// **Vision.** "The harness schedules the user": Max is the scarce
/// resource. "Memory that scales with active work." The page is "a graph
/// of everything he is doing", where finished work folds away. Dalkaline,
/// which the harness moves onto, has the same shape: a read request is an
/// impulse folded into subscriptions, who is watching is an ordinary view,
/// and a view nobody watches is not computed.
///
/// Built: the page states it on its link, and the web face cuts each
/// link's rows, detail and live progress to it (`harness-face-web`'s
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
    /// The folded roots Max opened anyway. The page owns this set: what he
    /// opened, restated on each link. The brain folds by it and never keeps
    /// it.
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
