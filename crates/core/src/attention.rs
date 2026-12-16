//! Attention: Max's queue, and what he is looking at.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::id::{TaskId, Timestamp};

/// What a face shows Max: whether he can see it, whose card is open over
/// the map, and how much finished work shows folded.
///
/// **Concept.** Demand: the one statement of who is looking at what. A
/// face's rows, the live progress it is sent and the folds of its map are
/// cut to its own `Focus`, so what a face costs the brain, the wire and
/// Max's laptop follows what is on his screen, not everything the harness
/// holds. The queue and the attention scheduler read the same statement, so
/// nothing moves the task he is in from under him. A view that needs less
/// (a phone showing only the queue) is a new field here, not a second
/// mechanism.
///
/// Each face states its own: the face is the replica that states it, so no
/// face can state another's, and faces differ (the phone can be on the map
/// while the desktop is in a chat). Only the newest per face is kept
/// ([`crate::schema::Key::Focus`]): clicking around all day does not grow
/// the database. A face that has stated none shows [`Focus::default`].
///
/// **Time.** What shows folded depends on the clock, and a view that read
/// the clock would change every instant with no fact changing. So the face
/// states the clock at the resolution it needs ([`Focus::folded_before`],
/// moved on every few minutes), and what is cut to it stays a function of
/// the facts alone.
///
/// **Vision.** "The harness schedules the user": Max is the scarce
/// resource. "Memory that scales with active work." The page is "a graph
/// of everything he is doing", where finished work folds away. Dalkaline,
/// which the harness moves onto, has the same shape: who is watching is an
/// ordinary view, and a view nobody watches is not computed.
///
/// No face states it yet, and nothing is cut to it: `docs/todo.md`'s *Fast
/// page* has what is left.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Focus {
    /// Whether Max can see the face: false while the page is hidden, and for
    /// a closed tab's replica that another tab ships records for. A face he
    /// cannot see is sent only what became of its own records; on showing
    /// again it is sent what changed while it was away.
    #[serde(default = "visible")]
    pub visible: bool,
    /// The task whose card is open over the map. Its detail and its live
    /// progress are sent to the faces that have it open, and no others.
    pub task: Option<TaskId>,
    /// Work that finished before this instant shows folded, unless Max
    /// unfolded it: its own rows are not sent, one row for each folded root
    /// is. `None` folds nothing.
    #[serde(default)]
    pub folded_before: Option<Timestamp>,
    /// The folded roots Max opened anyway.
    #[serde(default)]
    pub unfolded: BTreeSet<TaskId>,
}

impl Default for Focus {
    /// Seen, with no card open and nothing folded.
    fn default() -> Focus {
        Focus {
            visible: visible(),
            task: None,
            folded_before: None,
            unfolded: BTreeSet::new(),
        }
    }
}

fn visible() -> bool {
    true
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
