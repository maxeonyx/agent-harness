//! The agent's page: how an agent facing Max shows him its work.
//!
//! **Concept.** A task's page is one markdown body ([`Sheet`]) that its
//! agent writes for Max and he reads in its chat window, dictating back
//! while he reads: the agent updates it and shows him again, over and over,
//! until they are on the same page. A task has one when it holds the `max`
//! tool set ([`crate::limb::MAX`]), whose page tools are `page_write`,
//! `page_edit` and `page_read`, which `write`, `edit` and `read` run for the
//! path `page`, and `present`, which shows him the page and ends the turn.
//! The page has no enforced structure: what goes on it, and in what order,
//! is the agent's, in the body language's small vocabulary
//! ([`crate::body`]), and the design system ([`crate::design::Design`])
//! draws it.
//!
//! **Folded so far.** A page is [`crate::fact::Fact::Page`], held by
//! [`crate::state::State::page`]. A round that presents ends the turn on
//! Max's move once its calls have settled.

use serde::{Deserialize, Deserializer, Serialize};

use crate::id::{CallId, TaskId, Timestamp, ValueId};
use crate::outside::Thing;

/// A task's page: the stage its agent edits, and the versions Max was shown.
///
/// **Concept.** One per task that holds the `max` set. A fork's page tools
/// act on the page of its nearest ancestor that is not a fork, since a
/// fork is its source doing a step, and can build its source's page with
/// that whole context. Not a file: the stage and every version are facts,
/// in every face's view like the rest of the brain's state, the same at
/// work and at home, and versioned without git.
///
/// **Where it sits.** At the very bottom of the task's chat, below
/// everything the agent did, so scrolling up from the page, past its top
/// edge, shows the chat that led to it. The chat opens at the page's top
/// the first time it shows a new version.
///
/// Serves: "the agent
/// should get tools to edit, stage, test, iterate on these pages before it
/// ends its turn"; "it should start me at the top of the report and not the
/// bottom"; "if I scrolled above the page, I would get the chat".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page {
    pub task: TaskId,
    /// What the agent is editing, unseen by Max. `None` before its first
    /// write.
    pub stage: Option<Stage>,
    /// What Max was shown, oldest first, kept for the task's life.
    pub versions: Vec<Version>,
}

/// The page the agent is working on.
///
/// **Concept.** The page's working copy. `page_write` states the whole
/// body every time. `page_edit` changes text that occurs once in it, as
/// file edits do, so two forks building one page merge by text. A body
/// with problems is still taken: the call's result lists them, each
/// saying how to write it instead, so the agent iterates rather than
/// retries.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stage {
    pub sheet: Sheet,
    /// The call that made the newest edit: whose work a write would replace.
    pub by: CallId,
}

/// A page Max was shown.
///
/// **Concept.** Immutable once presented. Its body is markdown in the
/// language's small vocabulary ([`crate::body`]), never CSS or colours, so
/// an old version still draws after the design system changes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    pub n: u32,
    pub sheet: Sheet,
    /// When it was presented: what `Fact::Seen` is compared with for what
    /// changed since he looked.
    pub at: Timestamp,
    /// When a `present` last found it unchanged: whether it is current
    /// for the turn Max is answering. Never drawn: a current page needs no
    /// line saying so.
    pub held: Timestamp,
    /// The `present` call that made it.
    pub by: CallId,
}

/// What the agent writes on its page.
///
/// **Concept.** One body of markdown, free in structure: Max said "Pages
/// should not have an enforced structure". Drawn whole at the bottom of the
/// chat window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sheet {
    /// The body's markdown. `None` only on a page stored before pages had
    /// one body: its `now`, or its older `facts`, is read as the body, and
    /// its lead and why are dropped.
    #[serde(
        default,
        alias = "now",
        alias = "facts",
        deserialize_with = "stored_body"
    )]
    pub body: Option<ValueId>,
}

/// A body as a version stored it: its value, or a claim, a sentence and
/// the body showing it, of which the body is kept.
fn stored_body<'de, D: Deserializer<'de>>(stored: D) -> Result<Option<ValueId>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Body(ValueId),
        Claim { shows: Option<ValueId> },
    }
    Ok(
        Option::<Stored>::deserialize(stored)?.and_then(|s| match s {
            Stored::Body(body) => Some(body),
            Stored::Claim { shows } => shows,
        }),
    )
}

/// What happens to a page, stated by the brain in the batch that settles
/// the call `by`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PageEvent {
    /// The stage after a `page_write` or `page_edit`.
    Edited { sheet: Box<Sheet>, by: CallId },
    /// `present`: Max is shown the stage, and the turn ends on his move. A
    /// stage changed since the newest version makes a new version; an
    /// unchanged one keeps that version current ([`Version::held`]),
    /// which is the cheapest way to end a turn. A quick reply while he
    /// works turn by turn is the text of the response that presents: a
    /// line in the chat above the page.
    Presented { by: CallId },
    /// An ask a page held, in records only: it folds to nothing.
    Asked {},
}

impl Page {
    pub fn new(task: TaskId) -> Page {
        Page {
            task,
            stage: None,
            versions: Vec::new(),
        }
    }

    /// The page after `event`, at `at`; `None` when it makes no sense: a
    /// present with nothing staged.
    pub fn apply(&mut self, event: &PageEvent, at: Timestamp) -> Option<()> {
        match event {
            PageEvent::Edited { sheet, by } => {
                self.stage = Some(Stage {
                    sheet: (**sheet).clone(),
                    by: *by,
                });
            }
            PageEvent::Asked {} => {}
            PageEvent::Presented { by } => {
                let sheet = &self.stage.as_ref()?.sheet;
                match self.versions.last_mut() {
                    Some(newest) if newest.sheet == *sheet => newest.held = at,
                    _ => {
                        let n = self.versions.len() as u32 + 1;
                        self.versions.push(Version {
                            n,
                            sheet: sheet.clone(),
                            at,
                            held: at,
                            by: *by,
                        });
                    }
                }
            }
        }
        Some(())
    }
}

impl PageEvent {
    /// The values it names.
    pub fn values(&self, out: &mut Vec<ValueId>) {
        if let PageEvent::Edited { sheet, by: _ } = self {
            out.extend(sheet.body);
        }
    }
}

/// Something a page points at, whose state the harness knows without the
/// agent.
///
/// **Concept.** One pointer for every live thing: a name in a page's prose
/// drawn with its state now, an item node on the map, and what wakes an
/// agent when it changes. In
/// markdown it is a link's target: `task:<id>`, or `<source>/<kind>:<name>`
/// for an outside thing, such as `github.com/pr:maxeonyx/agent-harness#241`
/// ([`crate::body::Inline::Live`]). The brain resolves each when the stage
/// is edited. One it cannot resolve is drawn as the link's plain words and
/// listed as a problem, naming the kinds there are. A live name is drawn
/// with its state's mark ([`crate::design::Tone`]).
///
/// Serves: "the harness should be in charge of getting anything that can be
/// gotten automatically"; "it's up to date because the harness is built
/// with that just as a foundational assumption"; Underview's "what the
/// source knows, the source says".
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Ref {
    /// A task: its title (Max's rename wins), and whose move it is. An orchestrator's page names its children by these.
    Task(TaskId),
    /// A thing outside the harness that a source reads: a PR, a ticket.
    /// Drawn through its [`crate::outside::Known`]: the state, and its age.
    Thing(Thing),
}
