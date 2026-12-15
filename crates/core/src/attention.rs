//! Attention: Max's queue, and what he is looking at.

use serde::{Deserialize, Serialize};

use crate::id::{TaskId, Timestamp};

/// Which task the face stating it shows Max, if any. Faces differ: the
/// phone can be on the queue while the desktop is in a chat. The face is the
/// replica that states it, so no face can state another's. Only the newest per
/// face is kept ([`crate::schema::Key::Focus`]): clicking around all day
/// does not grow the database.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Focus {
    pub task: Option<TaskId>,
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
