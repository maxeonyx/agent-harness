//! The agent's page: how an agent facing Max shows him its work.
//!
//! **Superseded in part** by goals ([`crate::goal::Goal`]): a task's end and
//! its plan are the goal it attempts and that goal's needs, which outlive
//! the task. Build task 5 deletes [`Description::end`],
//! [`Description::plan`], [`End`], [`Step`], [`Said`] and [`StepState`],
//! keeping a decoder for old records.
//!
//! **Concept.** A task's page is one markdown body ([`Sheet`]) that its
//! agent writes for Max and he reads in its chat window, dictating back
//! while he reads: the agent updates it and shows him again, over and over,
//! until they are on the same page. A task has one when it holds the `max`
//! tool set ([`crate::limb::MAX`]), whose page tools are `page_write`,
//! `page_edit` and `present`, which shows him the page and ends the turn.
//! The page has no enforced structure: what goes on it, and in what order,
//! is the agent's, in the body language's small vocabulary
//! ([`crate::body`]), and the design system ([`crate::design::Design`])
//! draws it.
//!
//! **Folded so far.** A page is [`crate::fact::Fact::Page`], held by
//! [`crate::state::State::page`]. A round that presents ends the turn on
//! Max's move once its calls have settled.
//!
//! **Kept for the records.** A task's [`Description`] (its end and plan),
//! the asks a page held ([`crate::ask`]) and [`Page::agreed`] come from a
//! page with fixed parts and answer pills, which Max rejected; no tool
//! makes them now, and records holding them still load.

use serde::{Deserialize, Deserializer, Serialize};

use crate::id::{CallId, TaskId, Timestamp, ValueId};
use crate::source::{ItemKey, Whose};

/// A task's page: the stage its agent edits, and the versions Max was shown.
///
/// **Concept.** One per task that holds the `max` set. A fork's page tools
/// act on the page of its nearest ancestor that is not a fork, since a
/// fork is its source doing a step, and can build its source's page with
/// that whole context. Not a file: the stage and every version are facts,
/// in every face's view like the rest of the brain's state, the same at
/// work and at home, and versioned without git.
///
/// **Where it sits.** In the task's chat, after the response that last
/// presented it, so scrolling up from the page shows the chat that led to
/// it, and what came after it follows it. The chat opens at the page's top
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
    /// The `present` call that last showed him the page: the response that
    /// made it holds the quick answer, the line above the page.
    pub presented: Option<CallId>,
    /// The end as Max last agreed with it ([`Page::agree`]), kept for the
    /// records.
    pub agreed: Option<End>,
    /// The asks it held, oldest first, each a call of `ask`
    /// ([`crate::ask`]): kept for the records.
    pub asks: Vec<CallId>,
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
    /// When it was presented: where it sits among the chat's entries, and
    /// what `Fact::Seen` is compared with for what changed since he looked.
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
/// should not have an enforced structure". Drawn whole in the chat window,
/// where the response that presented it sits.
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

/// Where the work ends: the eventual state Max agrees with before anything
/// else on the page matters.
///
/// **Concept.** The destination, stepped back far enough that he can tell
/// the work is aimed at the right thing, seen from where he stands: what he
/// wants it for ([`End::goal`]), the system as it will be, as a figure
/// ([`End::shows`]), and what he does with it once it's done
/// ([`End::uses`]). It is the agent's concrete model of what he asked for,
/// so he can point at the wrong part; where it departs from his words, it
/// quotes them and says why, so he sees that before he agrees. Not the
/// steps that get there: a list of changes can't show the system they add
/// up to, so the plan is drawn last. Each use carries whether it works
/// today, so the end also reads as the current state from his side, and
/// the now below only has to show the things themselves.
///
/// The task's own ([`Description::end`]), stated with `describe` and drawn
/// as it stands, like the plan: a use that starts working shows so without
/// a new version. An area's chat keeps one end for the area and changes it
/// when the aim moves, which the change bar shows him ([`Page::agreed`]).
/// An ask on the page is a step towards it, so a question whose end he
/// rejects he rejects with it.
///
/// Serves: "First thing should be eventual state. Like, what is the system
/// we're building? The diagram that explains the system we're building,
/// right? A list of use cases that we're aiming towards. What does Max want
/// to do? What's his ultimate goal? And as a user, what's he need to do?";
/// "Really step back so that I know we're aiming at the right thing"; "I
/// want to see that we agree on the eventual state"; "if I don't agree with
/// eventual state ... I'm going to reject the question".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct End {
    /// What Max wants it for, in a line: the reason the system exists, as
    /// the agent understands it ("Every agent's page puts you level with it
    /// in a minute's reading"). Drawn first, in the display face. Plain
    /// text; over about twenty words is listed as a problem.
    pub goal: String,
    /// The system as it will be, shown: a figure of its parts, how they
    /// connect and where he is in it, with what doesn't exist yet drawn
    /// dashed (`planned`), what is broken `failed` and what goes `gone`, or
    /// the mockup itself; then where it departs from his words, quoting
    /// them, with why. Body markdown. An end without a figure is listed as
    /// a problem.
    pub shows: Option<ValueId>,
    /// What he, or whoever uses it, does with it once it's done, most
    /// important first.
    pub uses: Vec<Use>,
}

/// One thing Max does with the system once the work is done.
///
/// **Concept.** A use case from the user's side: who does what, and what
/// happens ("You pan the map on your phone and it keeps up"), concretely
/// enough that he could say "that's not what I want". With where it stands
/// today, so the uses are both the end and, from his side, the now. Drawn
/// aim first, unlike a step: what he does at full ink, then its mark and
/// where it stands in a column of their own, so the uses read as the end
/// and not as the first of the plan's steps.
///
/// Serves: "A list of use cases that we're aiming towards"; "as a user,
/// what's he need to do?"; "Then the current state, right? Could be
/// incorporated into the same diagrams".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Use {
    /// The agent's name for it, unique in the end: how the change bar knows
    /// a use across a new end. Never drawn.
    pub key: String,
    /// Who does what, and what happens, in their nouns: "You tap an area
    /// and its page opens on the news". Plain text; over about fifteen
    /// words is listed as a problem.
    pub does: String,
    pub stands: Stands,
    /// Where it stands, in a few words, the concrete thing first: "only in
    /// the mockups", "4 failures since 11:55", "unknown: no bank data after
    /// 3 Sep". Inline markdown. A use that doesn't work yet and has none is
    /// listed as a problem.
    pub now: Option<String>,
}

/// Whether a use works today: its mark, drawn in the tone of the step state
/// it matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stands {
    Works,
    Partly,
    NotYet,
    Broken,
    /// No one knows yet: its now says what couldn't be found out.
    Unknown,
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
    /// An `ask` for this page, made by the call `call`: by the task or one of
    /// its forks. One asked again under its key `revises` the old one, and
    /// takes its place.
    Asked {
        call: CallId,
        revises: Option<CallId>,
    },
}

impl Page {
    pub fn new(task: TaskId) -> Page {
        Page {
            task,
            stage: None,
            versions: Vec::new(),
            presented: None,
            agreed: None,
            asks: Vec::new(),
        }
    }

    /// Max's words reached the task: he agrees with its `end`, once it has
    /// shown him a page.
    pub fn agree(&mut self, end: Option<&End>) {
        if let (false, Some(end)) = (self.versions.is_empty(), end) {
            self.agreed = Some(end.clone());
        }
    }

    /// Whether a part of the end carries the change bar: Max agreed with an
    /// end, and `same` does not find the part in it as it is now.
    pub fn changed(&self, same: impl Fn(&End) -> bool) -> bool {
        self.agreed.as_ref().is_some_and(|agreed| !same(agreed))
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
            PageEvent::Asked { call, revises } => {
                match revises.and_then(|old| self.asks.iter().position(|a| *a == old)) {
                    Some(at) => self.asks[at] = *call,
                    None => self.asks.push(*call),
                }
            }
            PageEvent::Presented { by } => {
                self.presented = Some(*by);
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

impl Description {
    /// The values it names.
    pub fn values(&self, out: &mut Vec<ValueId>) {
        out.extend(self.end.iter().filter_map(|e| e.shows));
        out.extend(self.plan.iter().flatten().filter_map(|s| s.body));
    }

    /// This description with `newer`'s fields over it: each field given
    /// replaces only itself.
    pub fn and(&self, newer: &Description) -> Description {
        Description {
            title: newer.title.clone().or_else(|| self.title.clone()),
            end: newer.end.clone().or_else(|| self.end.clone()),
            plan: newer.plan.clone().or_else(|| self.plan.clone()),
        }
    }
}

/// Whether the page Max is about to read is current: carried by a turn that
/// ends on his move.
///
/// **Concept.** The gate that makes "current by construction" a state, not
/// a hope. A task holding the `max` set ends a turn on Max's move with
/// `present`, as an autonomous task ends with `compact_and_report`: the
/// page is the turn's ending, and [`Presented::Current`]. A turn that ends
/// in plain text instead gets one more turn (`Prompt::Present`: "your page
/// is version 4, from before Max's message at 10:02; update it, or present
/// it as it is if nothing on it changed"). A second that ends the same way
/// waits on Max, [`Presented::Stale`], drawn as such. It never loops, and a
/// stale page is never shown as current. The same rule serves a Claude
/// Code session the harness drives, whose `present` is a tool of its MCP
/// server and whose extra turn is a user message on its stream-json input,
/// so it needs no hook an enterprise policy could block.
///
/// What it can't prove is that the page is true, only that the agent
/// looked: the guide makes presenting it unchanged a judgement, and the
/// change bar shows Max what moved.
///
/// Serves: "when it ends its turn, it will be presented to me"; "it's up
/// to date because the harness is built with that just as a foundational
/// assumption".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Presented {
    Current {
        version: u32,
    },
    /// Not presented after a reminder: the newest version, if any, is
    /// drawn marked as from before the turn.
    Stale {
        version: Option<u32>,
    },
}

/// Something a page or an ask points at, whose state the harness knows
/// without the agent.
///
/// **Concept.** One pointer for every live thing: a name in a page's prose
/// drawn with its state now, a plan step's subject, an ask's subject, an
/// item node on the map, and what wakes an agent when it changes. In
/// markdown it is a link's target: `task:<id>`, or `<kind>:<name>` for an
/// item, such as `github.pr:maxeonyx/agent-harness#241`
/// ([`crate::body::Inline::Live`]). The brain resolves each when the stage
/// is edited. One it cannot resolve is drawn as the link's plain words and
/// listed as a problem, naming the kinds there are. A live name is drawn
/// with its state's mark ([`crate::design::Tone`]), never as a pill: in the
/// design language, a pill is an answer.
///
/// Serves: "the harness should be in charge of getting anything that can be
/// gotten automatically"; "it's up to date because the harness is built
/// with that just as a foundational assumption"; Underview's "what the
/// source knows, the source says".
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Ref {
    /// A task: its title (Max's rename wins), its lead, and whose move it
    /// is. An orchestrator's page names its children by these.
    Task(TaskId),
    /// A thing outside the harness that a source reads: a PR, a ticket.
    Item(ItemKey),
}

/// Where on a page Max was reading when he spoke.
///
/// **Concept.** His words carry what he was looking at (Underview's "know
/// what Max was looking at"), set by the face from the scroll as he sends:
/// the ask he last pressed in, else the part in the reading band. So "no,
/// that's not where this is going", said while a step fills the screen,
/// reaches the agent as a rejection of that step, with no button and no
/// form. It is what he was reading, for the agent to interpret, and never
/// routes anything: his words go to the agent whose page it is. Also where
/// a [`crate::body::Problem`] is, for the agent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Spot {
    Lead,
    /// The end's goal or figure.
    End,
    /// One of the end's uses, by its key.
    Use(String),
    #[serde(alias = "Facts")]
    Now,
    /// A plan step, by its key.
    Step(String),
    /// An ask, by its call.
    Ask(CallId),
    Why,
}

/// What a task says about itself: its name, where it ends, and its plan.
///
/// **Concept.** The task's metadata, chosen by its own agent (Max: "the
/// metadata of a chat and a stream and stuff should be chosen by the
/// agent"). Stated by the agent's `describe` call at any time, each field
/// replacing only itself (`None` leaves it as it was), and folded as
/// `TaskEvent::Described`. Every task has one, with or without a page, so
/// every node on the map has a face and every plan is drawn the same on
/// the map and on the page. Its look is not here: it is given, not chosen
/// per call ([`crate::design::Look`]).
///
/// Serves: chats that start alike no longer look alike; "easy for me to see
/// whereabouts I'm at"; the vision's plans as provisional nodes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Description {
    /// What the work does: "Claude Code under the harness". A name Max gave
    /// (`TaskEvent::Renamed`) is shown over it, and `describe`'s result says
    /// so. The window's header, not the page's lead.
    pub title: Option<String>,
    /// Where the work ends ([`End`]). Replaced whole.
    #[serde(default)]
    pub end: Option<End>,
    /// The route from the now to the end: the steps that make it true,
    /// done steps included, so the route reads whole. Replaced whole:
    /// a step left out is gone, and its node on the map with it. An open
    /// ask that named it moves to the first step not behind him, and
    /// `describe`'s result says so, for the agent to revise or withdraw it:
    /// never refused, since the ask still has a place.
    pub plan: Option<Vec<Step>>,
}

/// One step of a task's plan: a piece of the work from the now to the end,
/// and where it stands.
///
/// **Concept.** A thing the task does or produces on the way to its end,
/// the size Max would recognise: a PR, a child task, a piece of the
/// agent's own work that changes something he would notice. Titled by
/// what it makes true once it is done, beside where it stands now
/// ([`Step::now`]), so the plan reads as a checklist at a glance. The end
/// it adds up to is not in the steps: it is [`End`], drawn first, since a
/// list of changes can't show the system it builds. One value, drawn twice: as a node on the map
/// (planned ones dashed, as everything that will exist is), and as a line
/// on the page's plan rail, with the asks it waits on inside it. A step
/// bound to a live thing ([`Step::of`]) takes its state from it
/// ([`StepState`]), so a merged PR shows its step done without the agent
/// saying so. A step bound to a child task shows the child's lead as where
/// it stands, if it has a page, else its phase, and each of the child's
/// open asks as one line, its question, which opens the child's page at
/// that ask: the orchestrator never retells a child's question, and sends
/// Max to each agent for its part.
///
/// What an answer unblocks is its step and every step after it
/// ([`Step::after`]): how the queue ranks an ask, since some unblock hours
/// of agent work and others unblock nothing.
///
/// Drawn by relevance: each step is one line, its mark, its title and
/// where it stands; the steps in play add their body and asks; the steps
/// behind him are that line alone, and more than three fold into one line
/// of their titles.
///
/// Serves: "And then finally, yes, we can do checklist and plan and things
/// on how to get there"; "then the plan, the current plan on how to get
/// from A to B, and including then asks"; "less is more"; the vision's
/// "planned pull requests, planned design agents, planned user questions"
/// as provisional nodes; "dependency diagrams, essentially, on actions for
/// me, on chats, on agents to each other".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    /// The agent's name for it, unique in the plan: how an ask names the
    /// step it sits in ([`crate::ask::Ask::step`]), how `after` names it,
    /// and how a new plan keeps a step's node on the map. Never drawn.
    pub key: String,
    /// What it makes true once it is done, in Max's nouns, concretely
    /// enough that he could point at it and say "no", and short enough for
    /// a node: "Pages open on the end", not "T6" or "Rewrite the
    /// guide". His words where they set it. `None`: the name of what it is
    /// bound to, so a child task's step shows the child's own title,
    /// renamed or not.
    pub title: Option<String>,
    /// The steps that must be done before it starts, by key. `None`: the
    /// step before it in the plan, so a plain list is a route with no more
    /// said; `Some` with none: it can start at once, beside the others.
    pub after: Option<Vec<String>>,
    /// The PR, child task or other live thing this step is, once there is
    /// one.
    pub of: Option<Ref>,
    pub said: Said,
    /// Where what the title names stands now, in a few words, the concrete
    /// thing first: "opens on a request", "#284, live since 10:14",
    /// "unknown: the agent browser isn't signed in". A done step's is its
    /// proof. Inline markdown, naming live things ([`Ref`]). A step bound
    /// to a live thing that has a reading shows that instead. About the
    /// step's own work: a use already says where Max stands, so the same
    /// words as a use's now are listed as a problem. Over about fifteen
    /// words is listed as a problem: the detail goes in the body; and so is
    /// none, on a step done or in progress and bound to nothing.
    ///
    /// `default`: plans described before steps had one have none.
    #[serde(default)]
    pub now: Option<String>,
    /// Body markdown: what the step changes and how, and why it is there
    /// when it is the agent's own addition rather than Max's. Drawn while
    /// the step is in play or ahead; not once it is behind him.
    pub body: Option<ValueId>,
}

/// Where the agent says a step stands.
///
/// **Concept.** The agent's word, for what no machine knows. A step bound
/// to a live thing is drawn by that thing's state when it has one, and the
/// agent's word only fills the gaps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Said {
    Planned,
    Doing,
    Done,
    /// It failed or was abandoned, and stays on the page with why, so the
    /// plan shows what was tried.
    Failed {
        why: String,
    },
}

/// Where a step stands as drawn: derived, never stored.
///
/// **Concept.** The step's mark on the rail and on the map. Derived in
/// order: a bound thing that ended done makes it [`StepState::Done`]; a
/// step holding an open ask that is Max's move is his move; a bound
/// thing's reading gives whose move it is; else the agent's [`Said`]
/// (`Doing` is the asker's own move). Filled marks are reached, hollow ones
/// are not, and the rail into a step is solid once it is reached and dashed
/// before.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StepState {
    Done,
    Failed {
        why: String,
    },
    /// Someone is moving it: drawn in that party's tone.
    Moving(Whose),
    /// Not started; `until` when it can't start before a date.
    Planned {
        until: Option<Timestamp>,
    },
}
