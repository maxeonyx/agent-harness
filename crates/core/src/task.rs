//! Tasks: one agent's mandate over its whole life, and the agent loop as a
//! fold.

use std::collections::BTreeMap;

use imbl::{OrdMap, Vector};
use serde::{Deserialize, Serialize};

use crate::call::{CallEvent, Caller, Outcome as CallOutcome, Owner};
use crate::context::{Entry, EntryId, Message, Note, Rendered, Role, Root, Span};
use crate::delivery::{Content, Delivery, Prompt};
use crate::design::Look;
use crate::fact::{Author, Fact, Rejected, Stated};
use crate::id::{CallId, DeliveryId, LimbId, ModelCallId, RoleId, TaskId, Timestamp, ValueId};
use crate::limb::Workdir;
use crate::model_call::{Ending, ModelCallEvent, Stop};
use crate::resource::{Change, Observation, ResourceKey, Version};
use crate::role::{Binding, Tuning};
use crate::state::{Mark, State};

/// The fold of the facts about one task: everything the brain or a face
/// needs to know about it now.
///
/// **Concept.** A task is the unit of structured concurrency and the thing
/// Max watches, talks to, and is asked to attend to. It has a [`Mandate`],
/// a [`Scope`] that owns it, a [`Mode`] that says what the end of a turn
/// means, a [role](crate::role::Role) for life, a
/// [working directory](Workdir) if its role works in one, and a
/// [`Life`]: starting, live in a [`Context`], or done. A task is an
/// identity; its context is a value. The head moves through the context tree
/// (a fork starts a task on its parent's response, a compaction starts it
/// again from a new root, or a fork from its checkpoint, with what it
/// brought, a resume starts a task on another's last entry, Max moves it
/// back to an entry it has been at: [`Move::Back`]), and none of that copies
/// or edits a context.
///
/// Creation and the first root are separate facts. A spawn creates its
/// members in the batch that dispatches it, so a scope's membership is
/// atomic with the call that owns it; a fresh member is then
/// [`Life::Starting`] until every limb hosting its tool sets has connected
/// and described itself and its working directory is ready (a clone made, a
/// process started), when the brain gives it its first root
/// ([`Move::Root`]).
///
/// Its life is folded from the facts that concern it (`Task::apply`, run
/// only by the brain's fold): its own events, its model calls, the
/// settlements of the calls it waits on, deliveries to it, and changes to
/// what it embodies. The life is never written down as a fact, so it cannot
/// disagree with its history; "what is it waiting on" and "is it waiting on
/// Max" are read off it. What only a live task has (a context, a phase, a
/// pending drain, Max owing it a word, its run of failed requests) lives in
/// [`Live`], so no reader re-proves that a running task has a context.
///
/// **Vision.** Structured concurrency (a parent waiting on children is
/// [`Phase::Acting`] on its spawn call, like waiting on any tool, and a task
/// is done only when nothing it started is still running and nothing sent
/// to it is unread); the A.1.3 problem (the mandate is data, so the harness
/// can state it at the fork, after each tool round and in a compaction's
/// carry);
/// user-facing, autonomous and standing tasks, which differ only in
/// [`Mode`]; the throbber; restart (the life says what to redo); and Max's
/// words never lost (a pending delivery stops a turn from completing the
/// task, and survives a compaction).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub id: TaskId,
    /// Short and descriptive, growing with depth (`tk-prodsync-findfiles`).
    pub name: String,
    /// What it was called before, oldest first: each still finds it
    /// ([`Task::called`]). A resume has its source's too.
    pub formerly: Vec<String>,
    /// Whether Max has ever typed it a name ([`TaskEvent::Renamed`] by him,
    /// here or in a task it resumes). From then on its name is his, whoever
    /// states the next: its agent changes it only when he asks. The name it
    /// was created with is not his: his page made it, or an agent.
    pub named_by_max: bool,
    /// Its role. Fixed for life, and inherited by forks, resumes and asides:
    /// models do not reliably honour a role that changes mid-context. A new
    /// version of the role reaches it at its next root.
    pub role: RoleId,
    /// Where its shell and file tools run, if its role works in a
    /// directory. Copied to its forks when they are made. It moves only
    /// with a fresh root that names another ([`Start::workdir`]), so the
    /// context always describes the directory it works in. A task from
    /// before limbs were per machine has its workspace limb's directory,
    /// naming that old limb, which [`State::workdir`] resolves.
    pub workdir: Option<Workdir>,
    /// Where its next compaction moves it ([`TaskEvent::Moving`]): the
    /// limb makes the directory ready meanwhile, and the compaction roots
    /// it there afresh. Max moving it back drops it with the round that
    /// asked for it.
    pub moving: Option<Workdir>,
    pub scope: Scope,
    pub origin: Origin,
    /// The meta call that created it; `None` when Max did. Whoever made
    /// that call gave the mandate ([`State::call_owner`]).
    pub by: Option<CallId>,
    pub mode: Mode,
    /// What it is told its job is, restated after each new root. Its
    /// creation's, unless Max has since edited the first message of its
    /// context ([`crate::draft::DraftEvent::Opened`] at its start).
    pub mandate: Mandate,
    /// The model and effort chosen for it, over its role's.
    pub tuning: Tuning,
    /// Whether Max chose its effort, here or in the card that started it.
    /// From then on its agent changes it only when he asks. As with its name, a
    /// resume carries this on and a fork does not.
    pub effort_by_max: bool,
    /// What Max last said here about pausing it and everything under it;
    /// `None` if he never has. Whether it is paused now is
    /// [`State::pause`], which also reads its ancestors.
    pub pause: Option<Paused>,
    /// When it was created: the order of siblings and of Max's projects.
    pub created: Mark,
    /// When its life or phase last changed: how long the throbber has shown
    /// what it shows.
    pub since: Timestamp,
    /// Inputs no request has rendered yet. A turn cannot complete over one
    /// that [wakes](Input::wakes). They are for the task, not its context, so
    /// they survive a new root and ride into a resume.
    pub pending: Vec<Input>,
    /// Calls it owns that no round waits on and that have not settled:
    /// started with `background`, moved out of its round
    /// ([`CallEvent::Backgrounded`]), or passed to it. It cannot finish
    /// while one runs, and each one's settlement wakes it.
    pub background: Vec<CallId>,
    /// Max's actions in its chat that have not settled. Each settlement
    /// rides into its next request without waking it.
    pub max_actions: Vec<CallId>,
    /// What it wears, once the harness has given it ([`TaskEvent::Looked`]).
    /// `None` for a fork, a resume or an aside, which wear their source's
    /// ([`State::look`]).
    pub look: Option<Look>,
    pub life: Life,
}

/// Where a task is in its life. Exactly one holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Life {
    /// Created, with no context yet: some limb hosting its tool sets has
    /// not connected or described itself, or its working directory is not
    /// ready (its clone is being made). The brain
    /// gives it its first root once every one has
    /// ([`crate::state::Todo::Root`]). Max can stop it; it cannot be
    /// interrupted, forked, resumed or moved back, and makes no calls.
    Starting,
    Live(Live),
    /// Finished. Its context is kept for a resume and for Max to read; a task
    /// stopped while starting never had one.
    Done {
        outcome: Outcome,
        context: Option<Context>,
    },
}

/// What a live task has, and only a live task.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Live {
    pub context: Context,
    pub phase: Phase,
    /// Set when the task must stop doing what it is doing. No request is
    /// sent while it is set, but a stopping task's one tidy-up turn. It is
    /// pending only while something is outstanding (a request, a round,
    /// background work, members, a tidy-up turn); otherwise it takes effect
    /// as it arrives.
    pub drain: Option<Draining>,
    /// Since when Max has owed this task a word: set when a user-facing turn
    /// ends or Max interrupts, cleared by his words or by a change of mode.
    /// It survives the harness's own turns (a compaction before the cache
    /// expires), so the task keeps its place in his queue through them.
    pub owed_since: Option<Timestamp>,
    /// Requests that failed in a row, which the brain's policy waits longer
    /// after. The account's limit is not a failure.
    pub failures: u32,
    /// Why the harness could not carry it on, until it goes on
    /// ([`TaskEvent::Stuck`]): a response, a compaction or a move back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stuck: Option<Stood>,
    /// In records from before only, when Max could park a task
    /// ([`Pause::Park`]): it had been asked to park, by this delivery of
    /// [`Prompt::Park`], and had not parked yet: the turn that read it ends
    /// [`Phase::Stopped`]. Cleared when it was resumed or interrupted.
    pub parking: Option<DeliveryId>,
    /// In records from before only: it parked ([`Pause::Park`]) and is
    /// [`Phase::Stopped`] until an interrupt or an abandon (or, in records
    /// from before, a resume: [`Prompt::Resume`]), as it was then: his words
    /// wait, and a move back keeps it there. Cleared when it leaves.
    #[serde(default)]
    pub parked: bool,
    /// Max said the work is done and its agent marked it so
    /// ([`TaskEvent::Close`]; in records from before, his
    /// [`crate::delivery::Prompt::Done`]): the end of a turn completes it as
    /// if it were autonomous ([`Task::closes`]).
    pub closing: bool,
}

/// A chat the harness could not carry on, and whether a request has been
/// sent since: one that has says what happened, and is the chat trying again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stood {
    pub stuck: Stuck,
    pub tried: bool,
}

impl Live {
    fn new(context: Context) -> Live {
        Live {
            context,
            phase: Phase::Ready,
            drain: None,
            owed_since: None,
            failures: 0,
            stuck: None,
            parking: None,
            parked: false,
            closing: false,
        }
    }
}

/// Whose move it is in a live task.
///
/// **Concept.** Ending a turn has one meaning per kind of task: an
/// autonomous task's is its result, and a chat's is Max's move. Waiting is
/// a call of a round: a round blocks on its own calls, a spawn included,
/// until Max's words move them to the background, and an agent waits on
/// its background work with a `wait` ([`crate::call::Wait`]). A chat whose
/// turn has ended is woken by its background work as well as by Max
/// ([`Phase::AwaitingMax`]). An autonomous turn that ends while its work
/// runs is not its result: it lingers, told once ([`Prompt::Lingering`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    /// The task's move: the brain builds and sends its next request, unless
    /// it is paused or the account is limited (derived, not stored here). An
    /// abandoned task is ready for its tidy-up turn.
    Ready,
    /// A request is in flight. The calls of its tool uses are made with its
    /// response and recorded on the request.
    Thinking(ModelCallId),
    /// The calls of one round are outstanding: a response's tool uses, or a
    /// fresh context's attachments. A spawn is one of them.
    Acting(Step),
    /// Max's move: a user-facing turn ended, or, in records from before, he
    /// interrupted ([`Drain::ToMax`]). Background
    /// work it owns runs on and wakes it as his words do, so a chat that
    /// answered him while its work runs is waiting on both
    /// ([`crate::state::Waiting::Max`]).
    AwaitingMax,
    /// The turn ended and the task waits for something that wakes it: a
    /// change to what a standing task embodies, or background work.
    Listening,
    /// Max stopped it ([`Drain::Stop`]), or, in records from before, parked
    /// it ([`Pause::Park`]), and nothing is outstanding: it waits for his
    /// next act on its loop, whatever its mode, so what it said is never
    /// taken for its result. Nothing else moves it: words he sent before he
    /// stopped it, background results, messages and the harness's prompts
    /// arrive and wait unread. His new words move it, as does an interrupt
    /// sending the words it has not read ([`Drain::Interrupt`]), a move back
    /// ([`Move::Back`]: what follows is read off the entry), or an abandon.
    /// One that parked waits as it did then ([`Live::parked`]), for an
    /// interrupt or an abandon.
    ///
    /// **Concept.** The floor is Max's until he takes it. A turn that ended
    /// ([`Phase::AwaitingMax`]) is his move too, but anything pending takes
    /// it back; a stopped task is held for him alone.
    ///
    /// **Vision.** "Stop that stops": he stops an agent to edit or redact
    /// his recent message, or to think, and nothing it was doing, nor
    /// anything that lands while he types, acts on what he means to change.
    Stopped,
}

/// The context a task is working in, and everything that belongs to it
/// rather than to the task: where it began, where it ends now, which limb
/// runs each of its tools, and what it embodies. A compaction onto a fresh
/// root replaces all but what it embodies; Max's words and actions pending
/// for the task survive any compaction, since they are for the task.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Context {
    /// Where it began: its root, or the entry it was forked, resumed or
    /// opened at. A move back cannot go before it.
    pub start: EntryId,
    pub head: EntryId,
    /// Which limb runs each of its tools. Made with its root and kept until
    /// the next one, so a redefined role takes effect when the task
    /// next compacts onto a fresh root, never under it.
    pub binding: Binding,
    /// The version of each resource it embodies, and what it has been told
    /// since. Persistent, so a fork's copy shares it until either changes.
    pub knows: OrdMap<ResourceKey, Known>,
    /// What each request since `start` changed in `knows`, so a move back
    /// restores what the earlier context embodied. Persistent, so folding a
    /// fact into a long-lived task does not copy its history.
    learned: Vector<Learned>,
    /// Max moved it here from this entry ([`Move::Back`]), and the path it
    /// left changed the world, which its next request must say
    /// ([`Note::Moved`]). Kept across further moves until a request is sent,
    /// so the note names the furthest point it left.
    pub moved: Option<EntryId>,
}

impl Context {
    /// A new root's context.
    fn rooted(start: &Start) -> Context {
        Context {
            start: start.root.id(),
            head: start.root.id(),
            binding: start.binding.clone(),
            knows: start
                .observes
                .iter()
                .map(|o| {
                    let known = Known {
                        has: o.version,
                        told: None,
                    };
                    (o.resource.clone(), known)
                })
                .collect(),
            learned: Vector::new(),
            moved: None,
        }
    }

    /// A context that continues this one from its head: a fork's, a
    /// resume's, an aside's.
    fn continued(&self) -> Context {
        Context {
            start: self.head,
            head: self.head,
            binding: self.binding.clone(),
            knows: self.knows.clone(),
            learned: Vector::new(),
            moved: None,
        }
    }

    /// The context a compaction leaves, before it learns from its carry:
    /// this one with a new head, or a new root's that still embodies what
    /// this one did, where the root does not say otherwise. Keeping what it
    /// embodied keeps the notices and the stale-write refusals true: the
    /// summary was written from those versions.
    ///
    /// Onto a checkpoint, what the replaced branch learned is now learned
    /// at the carry: the summary was written from it, so the context still
    /// embodies it, until a move leaves the carry.
    fn compacted(&self, onto: &Onto, head: EntryId, world: &State) -> Context {
        let mut context = match onto {
            Onto::Checkpoint(at) => {
                let mut context = self.clone();
                let mut before: Vec<(ResourceKey, Option<Known>)> = Vec::new();
                while context
                    .learned
                    .last()
                    .is_some_and(|l| !world.descends(*at, l.head))
                {
                    let Some(learned) = context.learned.pop_back() else {
                        break;
                    };
                    // Popped latest first, so a later pop's value is the
                    // earlier one.
                    for (resource, old) in learned.before {
                        before.retain(|(k, _)| *k != resource);
                        before.push((resource, old));
                    }
                }
                if !before.is_empty() {
                    context.learned.push_back(Learned { head, before });
                }
                context
            }
            Onto::Fresh(start) => {
                let mut rooted = Context::rooted(start);
                rooted.knows = rooted.knows.union(self.knows.clone());
                rooted
            }
        };
        context.head = head;
        context
    }

    /// What a call to `limb` expects ([`Call::expects`](crate::call::Call::expects)):
    /// the version this context embodies of each resource the limb owns.
    pub(crate) fn expects(&self, limb: Option<LimbId>) -> Vec<Observation> {
        (self.knows.iter())
            .filter(|(resource, _)| resource.limb() == limb)
            .map(|(resource, known)| Observation {
                resource: resource.clone(),
                version: known.has,
            })
            .collect()
    }

    /// Whether `change` moves something this context embodies that it has
    /// not been told of.
    fn moved_by(&self, change: &Change) -> bool {
        self.knows
            .get(&change.resource)
            .is_some_and(|known| known.has != change.version && known.told != Some(change.version))
    }

    /// The context now embodies these versions.
    fn observe(
        &mut self,
        observations: &[Observation],
        before: &mut Vec<(ResourceKey, Option<Known>)>,
    ) {
        for o in observations {
            let old = self.knows.insert(
                o.resource.clone(),
                Known {
                    has: o.version,
                    told: None,
                },
            );
            if !before.iter().any(|(k, _)| *k == o.resource) {
                before.push((o.resource.clone(), old));
            }
        }
    }

    /// The context has been told these resources moved, without seeing them.
    fn tell(
        &mut self,
        observations: &[Observation],
        before: &mut Vec<(ResourceKey, Option<Known>)>,
    ) {
        for o in observations {
            if let Some(known) = self.knows.get_mut(&o.resource) {
                let old = *known;
                known.told = Some(o.version);
                if !before.iter().any(|(k, _)| *k == o.resource) {
                    before.push((o.resource.clone(), Some(old)));
                }
            }
        }
    }

    /// Move the head to `to`, on this path or another, and embody exactly
    /// what the context embodied there: undo what the requests and
    /// compactions it leaves learned, back to where the paths part, then
    /// learn again what those of `task` on the path to `to` learned.
    fn move_to(&mut self, to: EntryId, task: TaskId, world: &State) -> Result<(), Rejected> {
        self.head = to;
        while self
            .learned
            .last()
            .is_some_and(|l| !world.descends(to, l.head))
        {
            let Some(learned) = self.learned.pop_back() else {
                break;
            };
            for (resource, before) in learned.before.into_iter().rev() {
                match before {
                    Some(known) => self.knows.insert(resource, known),
                    None => self.knows.remove(&resource),
                };
            }
        }
        let known = self.learned.last().map_or(self.start, |l| l.head);
        for (entry, at) in world.path(task, to, &|e| e == known).into_iter().rev() {
            if let Some(renders) = world.rendered(task, entry) {
                learn(self, renders, at, world)?;
            }
        }
        Ok(())
    }
}

/// What a task's context knows of one resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Known {
    /// The version the context embodies.
    pub has: Version,
    /// The newest version it has been told of, if any: a notice already
    /// said "this changed after turn N", and need not say it again.
    pub told: Option<Version>,
}

/// What one request changed in what its context knows: each resource's
/// value before it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Learned {
    head: EntryId,
    before: Vec<(ResourceKey, Option<Known>)>,
}

/// Who owns a task: the nursery it lives in.
///
/// A scope is not stored as an identity of its own. A spawn call opens one
/// and owns it, and its members are the tasks whose scope it is. The call
/// settles, with every member's outcome, when the last member is done, and
/// that settlement is the scope's close. The call creates its members in the
/// batch that dispatches it, and only an aside joins later, while one of
/// them still runs, so completion and growth cannot race. No task outlives
/// its scope and no scope outlives its call.
///
/// A member's failure is one of the outcomes its parent reads, not an
/// exception that cancels its siblings: an agent's failure is information
/// the parent weighs (Trio's nurseries, without cancel-on-first-error).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Scope {
    /// Max's own scope. It never closes: the tasks he starts live in it, and
    /// so do resumes and standing tasks.
    Max,
    /// The scope the spawn call opened. Its members are the tasks the call
    /// created, any aside Max opened on the task waiting on it, and, in
    /// records from before only, what a member added ([`ADD_SIBLING`]).
    Spawn(CallId),
}

/// How a task came to be. It decides its role, where its first
/// context starts, how the first request is framed, and how the tree shows
/// the task.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Origin {
    /// A new task in a role, with a working directory exactly when the role
    /// works in one. It starts on a new root ([`Move::Root`]), then its
    /// attachments, its shared brief and its own mandate. Created by an
    /// agent, only in a role its own [starts](crate::role::Role::starts).
    Fresh {
        #[serde(alias = "environment")]
        role: RoleId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        workdir: Option<Workdir>,
        /// From before limbs were per machine: the limb filling each of its
        /// environment's places, by plugin kind. Read, never stated: its
        /// `workspace` is the task's working directory.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        places: BTreeMap<String, LimbId>,
    },
    /// The parent's spawning response, the source's head when the fork is
    /// made. The first request answers every tool use in it with the same
    /// neutral result, its own spawn included, so no fork waits on its
    /// parent's other work; the fork's mandate follows as user text in that
    /// message. The fork-framing spike measured this: a mandate put in a
    /// tool result does not override the identity Sonnet has from its
    /// parent's context, and user text does; and every fork it ran read its
    /// parent's cache.
    ///
    /// Max forks a chat too, from its head as it is then, to have it do
    /// something else while the first carries on. That fork is a chat of his
    /// own, in his scope, and lives and ends apart from its source.
    Fork { from: TaskId },
    /// A finished task's last entry, continued with a new mandate. It
    /// inherits what its source had not yet rendered, such as Max's edits
    /// in the finished chat. Max resumes any finished task; an agent resumes
    /// a task of a scope it owned, so an orchestrator can ask its designer a
    /// follow-up with the designer's context intact.
    Resume { from: TaskId },
    /// The head of a task waiting on its children, opened as a user-facing
    /// fork so Max could talk to it meanwhile, joining the scope the task
    /// waited on. In records from before only, some opened by the brain
    /// with his unread words: nothing opens one now, since his words reach
    /// a waiting task itself ([`CallEvent::Backgrounded`]).
    Aside { from: TaskId },
}

/// A new root, and what is decided with it: a fresh task's first context,
/// or the one a compaction starts afresh.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Start {
    pub root: Root,
    /// Made with the root's tools ([`Binding::new`]).
    pub binding: Binding,
    /// The versions the root embodies: the role's source, each tool set's
    /// and the working directory's instructions (an `AGENTS.md`, the skills index), each tool's
    /// schema.
    pub observes: Vec<Observation>,
    /// Empty: nothing runs before a first request, and the fold refuses a
    /// call here. Written because builds before this one cannot read a start
    /// without it.
    pub awaits: Vec<CallId>,
    /// The directory a compaction moves the task to, which the root's
    /// instructions describe: its [`Task::moving`]. `None` keeps the one it
    /// works in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workdir: Option<Workdir>,
}

impl Start {
    fn values(&self, out: &mut Vec<ValueId>) {
        let Start {
            root,
            binding: _,
            observes: _,
            awaits: _,
            workdir: _,
        } = self;
        let Root {
            model: _,
            system,
            tools,
        } = root;
        out.push(*system);
        out.push(*tools);
    }
}

/// The tool that starts agents. By its `chat` one facing Max
/// ([`crate::state::State::faces_max`]) opens a user-facing chat for him: a
/// fresh agent in a role its own role starts, the one member of a
/// background call's scope, so its opener owns it as background work and
/// hears its result when he marks it done.
pub const SPAWN: &str = "spawn";

/// The tool that opened a chat before `spawn` did, in contexts and records
/// from before.
pub const OPEN_CHAT: &str = "open_chat";

/// The brain's tool by which an agent put a task in its own scope, beside
/// itself. In records from before only: no agent has it now.
pub const ADD_SIBLING: &str = "add_sibling";

/// The `max` set's tool that shows Max the page and ends the turn on his
/// move ([`crate::page::PageEvent::Presented`]).
pub const PRESENT: &str = "present";

/// Whether the round of the response `entry` presented the page: one of its
/// calls is a `present` that completed, the one settling `now` included.
fn presented(world: &State, entry: EntryId, now: (CallId, Option<&CallOutcome>)) -> bool {
    let presents = |call: CallId| {
        (world.response(entry)).is_some_and(|r| r.calls.contains(&call))
            && (world.call(call)).is_some_and(|c| c.call.tool == PRESENT)
    };
    world.presented(entry)
        || matches!(now, (call, Some(CallOutcome::Completed(_))) if presents(call))
}

/// What the end of a model turn means for this task, and so whether it
/// faces Max and holds the [`crate::limb::MAX`] tool set.
///
/// **Concept.** The one difference between an autonomous subagent, a chat
/// with Max, and a standing agent. A standing task does not face Max: it
/// reaches him only through what its role's sets do. Each
/// time it wakes it starts again on a fresh root, which the harness makes
/// ([`Compaction::by`] empty): the root shows what it watches as it is now,
/// and what it did on earlier wakes is there in its effects, so a wake costs
/// the same however many came before, and its context never fills. A
/// user-facing task faces Max, and each of its roots holds the `max`
/// set on top of its role's sets: the tools that reach him (its page
/// tools, and `spawn`'s `chat` with them) and the instructions for talking with him (say what
/// you take him to want, talk as you go, end your turn when you have
/// answered him or need him). An autonomous task holds none of it, so it
/// reaches Max only through whoever started it, and no call of its is
/// refused for not having him: it has no such call. A fork or a resume
/// continues a context, so it holds what that context's root holds: a fork
/// of a chat can write the chat's page, and its own turn still ends its work.
/// A task that comes to face Max, such as a finished subagent he resumes,
/// holds the set from its next root.
///
/// Only Max and a `chat` he is in make a task face him: his chats, and the chats
/// opened by a task he is already talking to. What else `spawn` starts is
/// autonomous. So no role is facing in itself, and no role names the `max`
/// set: the same designer is Max's chat when he starts it and an
/// orchestrator's subagent when it starts one.
///
/// Marking a task done does not change its mode: it asks for one last turn
/// ([`Live::closing`]), which writes the result (with
/// [`crate::delivery::Prompt::Done`], so the model has seen it before it
/// does). So the mode of a finished task says who may continue it: Max one
/// that faced him, and only its owner an autonomous one, whose result went
/// there.
///
/// **Vision.** Max (12 Nov): "if we define an agent type has a minimum set
/// of plugins, but could have additional ones. And the presence or absence
/// of the user plugin decides a bunch of other things as well." A role's
/// sets are the minimum, and facing Max adds `max`. "Only his own action
/// makes a session user-facing" (28 Oct): `chat` is there only for a
/// task he is talking to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    /// The end of a turn completes the task, once nothing it started is
    /// still running; its last message is the result.
    Autonomous,
    /// The end of a turn gives the move to Max.
    UserFacing,
    /// The end of a turn waits for something its context embodies to change,
    /// or a word from Max, and the next turn starts on a fresh root. Only in
    /// Max's scope, since a scope holding one would never close.
    Standing,
}

/// What a task was asked to do.
///
/// The chain of mandates up the owner chain is the task's place in the
/// overall work: "A, then A.1, then A.1.3". Rendering that chain at a fork,
/// as a reminder after each tool round, and in a compaction's carry is how
/// a deeply forked agent knows to stop after A.1.3.
///
/// A mandate Max gives is his words: the brain counts its text among the
/// words he has said, heard by the task he gave it to, so the task can quote
/// it on ([`State::heard`]). Who gave any other mandate is the caller of the
/// meta call that created the task ([`Task::by`]).
///
/// A fresh task's mandate also carries what every fresh member of its
/// spawn shares, rendered before its own text and identical for each of
/// them, so N siblings are one cache prefix: the parent's brief, and Max's
/// words the parent quotes. A quote is the value of his words itself, so a
/// brief carries them verbatim by construction, the same words have the
/// same label wherever they are quoted, and the child can tell them from
/// its parent's paraphrase. A resume takes quotes of its own, since its
/// context has not heard what its parent has since: a resumed designer is
/// given Max's reaction to its page by its label, not retold. A fork takes
/// neither: its context holds every word of Max's its parent's does. So `spawn` keys its members by kind, and
/// each kind's items take exactly these: a `fork` a name and a mandate, a
/// `resume` its quotes, and a fresh member, under its role in `start`,
/// the brief and quotes its `start` shares (and, for a role that works in
/// a directory, a `dir`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mandate {
    pub text: ValueId,
    /// What every member of the spawn is told first.
    pub brief: Option<ValueId>,
    /// Max's words, whoever he said them to ([`State::heard`]).
    pub quotes: Vec<ValueId>,
}

/// An input waiting for a request to render it. Whether it ends a wait is
/// what it is, never a flag beside it: only a few things drive a request
/// (`context-and-agent-loop.md`): the agent's own tool loop, Max's words, a
/// harness prompt, work the agent asked to hear back from, and for a
/// standing task a change to what it embodies. A round's results and Max's
/// actions in the chat ride on the next request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Input {
    /// A settled call of the last round. The next request must render every
    /// one, since each tool use needs its result first.
    Result(CallId),
    /// A call the task owns that no round waits on has settled: background
    /// work, or a call moved out of its round ([`CallEvent::Backgrounded`]).
    /// Wakes it.
    Background(CallId),
    /// The real outcome of a call first settled as unknown. Wakes it.
    Late(CallId),
    /// One of Max's actions in its chat has settled. Rides along.
    MaxAction(CallId),
    /// A member passed it one of its running background calls
    /// ([`crate::call::CallEvent::Passed`]), which is its own from now on.
    /// Rides along.
    Passed(CallId),
    /// Max's words, another agent's message, or a turn the harness asks
    /// for. Wakes it.
    Delivery(DeliveryId),
}

impl Input {
    /// Whether it ends a wait, and keeps a turn from completing the task.
    pub fn wakes(&self) -> bool {
        match self {
            Input::Background(_) | Input::Late(_) | Input::Delivery(_) => true,
            Input::Result(_) | Input::MaxAction(_) | Input::Passed(_) => false,
        }
    }

    fn is(&self, rendered: &Rendered) -> bool {
        match (self, rendered) {
            (
                Input::Result(a) | Input::Background(a) | Input::Late(a) | Input::MaxAction(a),
                Rendered::Call(b),
            ) => a == b,
            (Input::Delivery(a), Rendered::Delivery(b)) => a == b,
            (Input::Passed(a), Rendered::Note(Note::Passed { call: b })) => a == b,
            (Input::Result(a), Rendered::Note(Note::Backgrounded { call: b })) => a == b,
            _ => false,
        }
    }
}

/// The outstanding calls of one round.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    /// The response whose tool uses these are; `None` for a fresh context's
    /// attachments, whose tool uses the harness writes when it renders them.
    pub response: Option<EntryId>,
    pub outstanding: Vec<CallId>,
}

/// What a task does once nothing is outstanding, instead of carrying on: the
/// fact that asks.
///
/// **Concept.** Max gets into a running loop in two ways, and both cut the
/// request in flight, which is never acted on: a [stop](Drain::Stop) takes
/// the floor and holds it, cancelling what the round runs; an
/// [interrupt](Drain::Interrupt) gets his waiting words heard now, keeping
/// what the round runs in the background. Ending the work is a third thing
/// ([`Drain::Abandon`]), and so is marking it done ([`TaskEvent::Close`]),
/// which is not a drain at all: neither is a way into the loop, so he says
/// them in words and his agent carries them out.
///
/// A cut request keeps what it had used and what it had shown
/// ([`crate::model_call::Ending::Cut`]); whether the provider still charges
/// for the rest of a cut response is unmeasured, and the brain's choice to
/// cut rather than read the stream to its end turns on it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Drain {
    /// Max interrupted, in records from before only, read as it was, so they
    /// replay. Its round's calls are stopped, except
    /// a spawn, which moves to the background; then the move is his
    /// ([`Phase::AwaitingMax`]), and anything pending, his words or a
    /// background result, wakes it at once. It names the turn he interrupts
    /// by one of its requests: one arriving once that turn has ended is
    /// refused ([`Rejected::Finished`]).
    ToMax { turn: ModelCallId },
    /// Max stops it: what it is doing is cut off, and it waits for him
    /// ([`Phase::Stopped`]). The request in flight is cut and never acted
    /// on; what it had shown is quoted to the model when he next moves it.
    /// Its round's calls are stopped, except a spawn, which moves to the
    /// background ([`CallEvent::Backgrounded`]) so its scope runs on; its
    /// background work runs on. Words he sent that it has not read stay
    /// unread: his to take back ([`TaskEvent::Unsent`]), or to send now
    /// ([`Drain::Interrupt`]).
    ///
    /// Never late: accepted whenever the task is live and neither being
    /// abandoned nor failing (which outrank it), between turns too, where
    /// it keeps a background result from waking the task; a second stop
    /// changes nothing. It names no turn, so a turn that began just before
    /// it landed is stopped as well, which is what he pressed it for.
    ///
    /// Its name in records is `Halt`: `Stop` is an abandon's in records
    /// from before ([`Drain::Abandon`]).
    ///
    /// **Vision.** "Stop is obviously supposed to interrupt" (1 Dec) and "I
    /// need to interrupt" (5 Dec): stop gets in the way of the loop at once,
    /// and the response he stopped "should never be executed". His fastest
    /// way to redact a message the agent is already answering: stop, then
    /// edit ([`Move::Back`]).
    ///
    /// Background work and a spawn's members run on: they are work he still
    /// wants.
    #[serde(rename = "Halt")]
    Stop,
    /// Max wants the words he sent and it has not read heard now, rather
    /// than riding along on the request its loop sends next. The request in
    /// flight is cut and never acted on; its round's calls move to the
    /// background at once ([`CallEvent::Backgrounded`]: the words' grace,
    /// [`crate::state::HEARD_AFTER`], made nothing), still running and the
    /// agent's to stop; and its next request goes at once, with everything
    /// pending. A stopped task sends them.
    ///
    /// Refused unless his words wait unread for the task
    /// ([`Rejected::Read`]): that is what it is for, so one landing after a
    /// request read them never cuts the turn answering them. Between turns
    /// his words have already woken it, and it changes nothing. A stop after
    /// it holds the task; it after a stop sends.
    ///
    /// **Vision.** "put the current tool call into the background or
    /// interrupt or abandon the currently streaming response and resend the
    /// request with my newest messages piggybacked" (5 Dec), offered while
    /// a message of his waits: "If there is a queued message, then we get
    /// an additional button". Fast feedback: today his words wait out a
    /// whole response, then its tool calls.
    Interrupt,
    /// The work is no longer wanted: abandon the task and everything it
    /// owns ([`crate::cancel`]), which must have exited `within`
    /// milliseconds of this fact. Its request is cut, its calls, background
    /// work and members are stopped with less time, and it takes one tidy-up
    /// turn ([`crate::delivery::Prompt::Tidy`]), if there is time, before it
    /// ends [`Outcome::Abandoned`]. A second abandon can only bring the
    /// deadline forward; `within: 0` is a hard stop, with no turn. It
    /// outranks a pause: the tidy-up turn runs paused or not.
    ///
    /// `said` is set when Max said so in words and the agent he said them
    /// to abandons its own task with its `abandon` tool: the brain states
    /// it, `by` [`Abandoner::Max`], and the fold takes it only if `said` is
    /// words he said to this task that one of its requests has read
    /// ([`Rejected::Unheard`]). So an agent can end its work only on his
    /// word, and the record says which. `None` when he abandons it from
    /// his face, a non-cooperative act kept for a task that is stuck,
    /// runaway or not facing him, and when its owner is being abandoned.
    #[serde(alias = "Stop")]
    Abandon {
        by: Abandoner,
        within: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        said: Option<ValueId>,
    },
    /// The brain cannot carry an agent on, or begin a chat ([`TaskEvent::Stuck`]
    /// is a begun chat's): the provider rejects its context,
    /// the model refused, a limb it needs cannot be made, retries are
    /// exhausted.
    Fail(String),
}

/// A drain under way on a live task: what its [`Drain`] facts asked, with
/// what has happened since.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Draining {
    /// In records from before ([`Drain::ToMax`]).
    ToMax,
    /// Once nothing is outstanding it is [`Phase::Stopped`] ([`Drain::Stop`]).
    Stopping,
    /// Once nothing is outstanding it sends ([`Drain::Interrupt`]).
    Interrupting,
    Abandoning(Abandoning),
    Failing(String),
}

/// A task being abandoned, and how far through the stop protocol it is
/// ([`crate::cancel`]): first everything it owns stops, then its tidy-up
/// turn, then it ends; or, from its deadline, nothing more of its own runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Abandoning {
    pub by: Abandoner,
    /// When it must have exited: the earliest deadline it has been given.
    pub deadline: Timestamp,
    /// It has been asked for its tidy-up turn.
    pub told: bool,
    /// Its tidy-up turn has begun: the calls it makes now are its cleanup,
    /// and run.
    pub tidying: bool,
    /// Nothing more of its own runs, and everything it owns is stopped now:
    /// its deadline came ([`TaskEvent::Expired`], or a stop with no time
    /// left), or its tidy-up turn cannot be had ([`Drain::Fail`]).
    pub hard: bool,
}

impl Abandoning {
    fn new(by: Abandoner, at: Timestamp, within: u64) -> Abandoning {
        Abandoning {
            by,
            deadline: crate::cancel::deadline(at, within),
            told: false,
            tidying: false,
            hard: within == 0,
        }
    }

    /// Bring the deadline forward to `within` of `at`, if that is sooner.
    fn tighten(&mut self, at: Timestamp, within: u64) {
        self.deadline = self.deadline.min(crate::cancel::deadline(at, within));
        self.hard |= at >= self.deadline;
    }
}

/// Who abandoned a task: only Max, or the abandoning of its owner. No agent
/// can abandon a task it does not own, and a parent waiting on its scope
/// makes no calls at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Abandoner {
    Max,
    /// The task that owns its scope is being abandoned.
    Owner,
}

/// How a task ended. Each reaches its owner as this member's result; an
/// abandonment says who, so a parent does not relaunch what Max abandoned.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    /// Its last message, the assistant entry `entry`.
    Result {
        entry: EntryId,
    },
    Failed {
        reason: String,
    },
    /// Done, but abandoned: nobody wants the work any more. `report` is the
    /// last message of its tidy-up turn: where it left things. `None` when
    /// it had no turn: abandoned before it started, or at or past its
    /// deadline.
    Abandoned {
        by: Abandoner,
        report: Option<EntryId>,
    },
}

/// A fact only the task itself owns. Everything else that moves it is a
/// fact of another identity, folded in by `Task::apply`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskEvent {
    Created(Box<Created>),
    ModeSet(Mode),
    /// Max renames it, or the brain does, for the agent of his chat, whose
    /// `settings` tool names it.
    Renamed(String),
    /// What its agent said about itself, in records only: it folds to
    /// nothing.
    Described {},
    /// The harness gives it what it wears ([`Look`]). Stated by the brain.
    Looked(Look),
    /// The model and effort its next requests run at ([`Tuning`]), the whole
    /// setting at once: Max's on his page, or the brain's, as its agent's
    /// `settings` tool sets the effort.
    Tuned(Tuning),
    Moved(Move),
    /// Its agent asked to move to another directory with its compaction
    /// (`compact_and_continue`'s `dir`), as the brain resolved it; `None`
    /// when the directory could not be made, so the compaction stays where
    /// it is. Stated by the brain.
    Moving(Option<Workdir>),
    Drain(Drain),
    /// The deadline of the task's abandonment has come: from now nothing
    /// more of its own runs, and everything it owns is stopped at once. The
    /// brain states it at or after the deadline; Max's equivalent is an
    /// abandon with no time left.
    Expired,
    /// Max pauses or resumes the task and everything under it ([`Pause`]).
    Pause(Pause),
    /// The brain cannot carry a chat of Max's on: it waits for him
    /// ([`Phase::AwaitingMax`]), and what it owns runs on. What it had not
    /// read stays unread, and wakes nothing; whatever reaches it next does.
    /// Of a task between steps: one that ends, or has not begun, fails
    /// ([`Drain::Fail`]).
    ///
    /// **Concept.** A chat ends on Max's word alone, so what goes wrong in
    /// one is told to him and waits. An agent's failure is its owner's to
    /// act on, so that one ends and says why.
    Stuck(Stuck),
    /// Max said the work is done, and the agent he said it to marked it so
    /// with its `done` tool: the end of the turn completes the task
    /// ([`Live::closing`]), its last message the result. `said` is his words
    /// saying so, which the fold takes only if he said them to this task and
    /// one of its requests has read them ([`Rejected::Unheard`]). Refused
    /// while anything it owns runs ([`Rejected::Busy`]): a member of one of
    /// its scopes, a background call, a chat it opened for him. The tool
    /// says which, so the agent waits for them, or stops them if he said
    /// to. Stated by the brain only; the tool is in the `max` set, which
    /// only a task facing him holds.
    ///
    /// **Concept.** Done is his word, and his agent is what hears his
    /// words: he says "this work is done" in the chat, the agent marks it,
    /// citing what he said. Holding the tool is not enough, since a tool
    /// held may always be used; his words are the capability, and nothing
    /// but him makes them.
    ///
    /// **Vision.** "Done is up to him"; "maybe done and abandon can just be
    /// like tool calls", which the agent never calls "without my say-so",
    /// so "I just dictate, let's abandon this work" (5 Dec). And "it
    /// doesn't make sense to have done available until all subagents are
    /// done" (5 Dec).
    Close {
        said: ValueId,
    },
    /// Max takes back words he sent the task that no request has read: they
    /// leave its pending inputs, so the model never sees them, and his face
    /// puts them back in his draft. Only his own words, and refused once a
    /// request has rendered them ([`Rejected::Read`]): then he stops it and
    /// edits ([`Move::Back`]). The delivery stays in the record, taken back.
    ///
    /// **Vision.** "I commonly want to redact a recent message" (1 Dec),
    /// and "it should never be executed".
    Unsent(DeliveryId),
}

/// Why the harness could not carry a chat on ([`TaskEvent::Stuck`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stuck {
    /// What happened and whose doing it was, a clause for Max and the agent.
    pub why: String,
    /// The words of whatever refused or broke, if it gave any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
    /// What Max can do beside writing to it, or what that will do: whole
    /// sentences, for him alone.
    pub way: String,
}

impl Stuck {
    /// What happened, with the words given for it: for an agent.
    pub fn whole(&self) -> String {
        match &self.said {
            Some(said) => format!("{}, {said}", self.why),
            None => self.why.clone(),
        }
    }
}

/// Max's control over whether a subtree's agent loops run, as he last set
/// it on one task. It applies to the task and everything under it, and
/// along any chain the newest word wins ([`State::pause`]), so he can pause
/// a whole tree and then resume one branch of it, or pause one branch
/// inside a paused tree.
///
/// **Concept.** Pausing is not ending, and not stopping. A paused task's
/// work is still wanted; nothing it owns is stopped, nothing running is
/// cut, and nothing is lost. A stop ([`Drain::Stop`]) is one task's, and
/// cuts what it is doing; a pause is a subtree's, and cuts nothing.
///
/// **Vision.** Max stays in charge of his usage and his attention without
/// cost to the work: near the usage limit he freezes a tree at once and
/// spends nothing more on it, and resumes it from exactly where it was.
/// Background work is the agent's to keep or stop, since its life is not
/// over; only an abandon closes everything.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pause {
    /// Resume: the loops run, each carrying on as if nothing happened (in
    /// records from before, a task that parked was told it had been resumed,
    /// [`crate::delivery::Prompt::Resume`]).
    Off,
    /// Nothing new starts under it: no request is sent and no call is
    /// dispatched. Nothing running is cut: a response in flight finishes and
    /// its tool uses wait undispatched, running calls finish and their
    /// results wait, background work runs on. No turn is spent, and the
    /// model is never told.
    Now,
    /// In records from before only: nothing writes it now. "Pause for now,
    /// please": as [`Pause::Now`], but each task under it that was in the
    /// middle of its own loop was asked to bring its work to a safe point
    /// ([`crate::delivery::Prompt::Park`]), and the turn that read it ended
    /// [`Phase::Stopped`] ([`Live::parking`]). It pauses as [`Pause::Now`]
    /// does.
    Park,
}

/// What Max last said about pausing a task, and when: the newest word on a
/// chain of tasks wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paused {
    pub pause: Pause,
    pub at: Timestamp,
}

impl TaskEvent {
    pub(crate) fn values(&self, out: &mut Vec<ValueId>) {
        match self {
            TaskEvent::Created(created) => {
                let Created {
                    name: _,
                    by: _,
                    scope: _,
                    origin: _,
                    mode: _,
                    mandate,
                    tuning: _,
                } = &**created;
                let Mandate {
                    text,
                    brief,
                    quotes,
                } = mandate;
                out.push(*text);
                out.extend(*brief);
                out.extend(quotes);
            }
            TaskEvent::Moved(Move::Root(start)) => start.values(out),
            TaskEvent::Moved(Move::Compact(compaction)) => {
                let Compaction {
                    by: _,
                    onto,
                    carry,
                    renders: _,
                    report,
                    stands: _,
                } = &**compaction;
                if let Onto::Fresh(start) = onto {
                    start.values(out);
                }
                out.push(*carry);
                out.extend(report);
            }
            TaskEvent::Drain(Drain::Abandon {
                said: Some(said), ..
            })
            | TaskEvent::Close { said } => out.push(*said),
            TaskEvent::Moved(Move::Back { to: _ })
            | TaskEvent::Moving(_)
            | TaskEvent::Tuned(_)
            | TaskEvent::ModeSet(_)
            | TaskEvent::Renamed(_)
            | TaskEvent::Drain(_)
            | TaskEvent::Expired
            | TaskEvent::Looked(_)
            | TaskEvent::Unsent(_)
            | TaskEvent::Pause(_)
            | TaskEvent::Stuck(_)
            | TaskEvent::Described {} => {}
        }
    }
}

/// A task begins. Its role and working directory, and for a fork, resume or
/// aside its context, follow from its origin.
///
/// Who may create one is checked by the brain's fold. Max creates in his own
/// scope, with `by` empty, and his mandate is his words. The brain creates
/// only as the effect of an agent's meta call, `by`: in the scope that call
/// opens, and only what the caller's role can start. So the tree records who
/// started each task, and the brain cannot put a task in Max's scope that he did not
/// start.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Created {
    pub name: String,
    /// The meta call that created it; `None` when Max did.
    pub by: Option<CallId>,
    pub scope: Scope,
    pub origin: Origin,
    pub mode: Mode,
    pub mandate: Mandate,
    /// The model and effort it runs at, over its role's: chosen by
    /// Max in the card that starts a chat, or the effort an agent's
    /// `spawn` names for it. A fork, an aside or a resume
    /// takes its source's where this says nothing.
    #[serde(default)]
    pub tuning: Tuning,
}

/// The head moved to an entry that does not extend it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Move {
    /// A starting task's first root, once every limb it reaches has
    /// described itself. A task has one: every later context is a
    /// [compaction](Move::Compact).
    Root(Box<Start>),
    Compact(Box<Compaction>),
    /// Max, or the harness after a response a safety filter stopped
    /// ([`Stop::Refused`]), puts the task back at an entry it has been at: its start, or an
    /// entry one of its own requests sent or received since. Edit, going
    /// back and choosing between versions of a reply are each this
    /// one move to a different entry; the path it leaves stays in the tree,
    /// where a face shows it as another version. What follows is read off
    /// the entry, so nothing beside it says what kind of move it was:
    ///
    /// - a response that ended a turn: Max's move ([`Phase::AwaitingMax`]),
    ///   whatever the mode. Going back, or picking another version.
    /// - the head of one of its requests: the model's move. The next
    ///   request extends it with nothing new unless something is pending,
    ///   so it is another sample of that response. On the head of the
    ///   request that rendered Max's message, the whole turn is sampled again.
    /// - a response with tool uses: the model's move, its round's results
    ///   rendered again from their settlements, not run again.
    /// - its start: the model's move, from the mandate.
    ///
    /// Only the context moves; the world keeps everything that happened.
    /// The context embodies again exactly what it embodied at the entry, so
    /// a file the left path read or wrote is a notice at the next request
    /// like any other change. Whatever a request rendered on the path it
    /// leaves that the path it lands on has not is pending again (a
    /// background result, Max's action in the chat, a harness prompt),
    /// except Max's own words, which he is leaving, and what came of calls
    /// started on the left path. When the left path changed the world (its
    /// calls wrote files, its background work still runs, it started
    /// tasks), the next request says so ([`Note::Moved`]); a move back in a
    /// chat that touched nothing is the same request as the first. Its
    /// background work runs on, the task's to keep or stop, as through a
    /// pause.
    ///
    /// Refused while a request or round is outstanding
    /// ([`Rejected::Busy`]): his face stops the task ([`Drain::Stop`]) the
    /// moment he starts an edit, so nothing the turn does acts on the
    /// message he is changing while he types, and the move lands once it
    /// is [`Phase::Stopped`], which it leaves as from any wait. Refused too
    /// while the task is starting, stopping, abandoning or failing, and
    /// once it is done.
    ///
    /// **Vision.** Max as a participant who "very, very frequently" changes
    /// his mind: edit and revert as in other chat apps, with nothing lost,
    /// since every version stays in the tree and he can move back to it.
    Back {
        to: EntryId,
    },
}

/// The task clears its desk without losing itself: its context starts again
/// with only what it brings.
///
/// **Concept.** A compaction is a move of the head that appends. The head
/// goes to where the context starts again ([`Onto`]), and one user message
/// is appended there, the carry: how the task began, the package the agent
/// made (its note, and the result of every other call of the round, whose
/// tool uses go), the background work it still owns, and the last that was
/// said to it. The agent carries on from it in the same turn: with its next
/// step, or, when its work is done, with its report, which ends the turn as
/// any answer does. So a report written with a compaction follows the
/// carry, and is what Max reads and an autonomous task's result. Nothing is
/// deleted: what was replaced is the branch that ended at the old head,
/// still in the tree for Max and the face to read, and the carry's renders
/// say where each block came from.
///
/// The agent makes the package, in its own time: a compaction tool called
/// with nothing packed only says how to pack and what there is to pack, so
/// the agent can tidy up first. What comes without its choosing is what it
/// may not have dealt with yet: the mandate, and what Max and its owner said
/// in the turn it is in. His older words come when it picks them, through
/// `read`, since old words standing in every new context read as news.
/// Where the harness compacts, the agent never got to pick, so everything
/// said to it since it last did comes too, with the note it packed then.
/// Whatever is said again is dated.
///
/// Every compaction starts from a new root, so nothing the agent left behind
/// comes back, and its role, model, instructions and tools are those of now.
/// It costs little: the new context is short, every agent of the role shares
/// the root's prefix, and a busy agent's cache never goes cold, so its
/// compaction is where a change to its role reaches it. Only a fork goes
/// back to its latest [checkpoint](crate::state::State::checkpoint), since
/// what it was forked with is what it works from, until that has gone stale
/// or grown long. The brain chooses, never the agent. The fold takes any
/// checkpoint of the context, so that a brain can go back past the latest.
/// **Not built yet:** an idle agent whose cache has gone cold re-rooted in
/// place, its messages kept under a new root, which the provider accepts at
/// no extra cost; it needs a record of its own.
///
/// **Vision.** "The agent can be considered the same despite the
/// compaction" (Max, 2026-10-17): the carry is the agent's own note, never
/// a handover to someone else. The fork-per-phase want ("the main context
/// is left with only the summaries … rather than many, many tool calls")
/// without having to foresee the phases: a compaction leaves the same tree
/// a returning fork does, a side branch summarised at its branch point.
/// Cache-aware compaction (`compaction.md`): the prefix is kept, not
/// re-sent. "Compaction never destroys the transcript" (critique §3). The
/// testimony's silent mutation: what the context embodied is kept through
/// it, so notices and stale-write refusals still hold.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Compaction {
    /// The task's own compaction call, settled, once the round that made it
    /// is over. `None` when the harness compacts: a context the provider no
    /// longer accepts, or a [standing](Mode::Standing) task waking.
    pub by: Option<CallId>,
    pub onto: Onto,
    /// The content of the user message appended after `onto`.
    pub carry: ValueId,
    /// What `carry`'s blocks were rendered from, in block order.
    pub renders: Vec<Span>,
    /// The content of an assistant message after the carry that ends the
    /// turn: the report the agent left with its compaction, its last
    /// message in the new context. `None` carries on in the same turn.
    pub report: Option<ValueId>,
    /// Whether `report` is the result once nothing the task started runs,
    /// whatever arrived unread during the turn that wrote it. The brain
    /// writes it with every report; a record that lacks it, written before
    /// 2 Dec 2026 (NZDT), folds as the turn's end its brain folded, which
    /// took another turn for anything unread, so replay reaches the state
    /// its brain reached.
    #[serde(default)]
    pub stands: bool,
}

/// Where a compaction resumes the context.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Onto {
    /// A checkpoint of the task's context: everything up to it is kept
    /// verbatim.
    Checkpoint(EntryId),
    /// A new root, rendered from the role's current version, where a
    /// changed role, model, instructions or tool set takes effect, and
    /// where the task moves to another directory
    /// ([`Start::workdir`]). It has no attachments of its own: they are in
    /// the carry.
    Fresh(Box<Start>),
}

impl Compaction {
    /// The entry the carry is: a user message after `onto`.
    pub(crate) fn carry_entry(&self) -> Entry {
        Entry::Message {
            parent: match &self.onto {
                Onto::Checkpoint(at) => *at,
                Onto::Fresh(start) => start.root.id(),
            },
            message: Message {
                role: Role::User,
                content: self.carry,
            },
        }
    }

    /// The entry the report is: an assistant message after the carry.
    pub(crate) fn report_entry(&self) -> Option<Entry> {
        Some(Entry::Message {
            parent: self.carry_entry().id(),
            message: Message {
                role: Role::Assistant,
                content: self.report?,
            },
        })
    }
}

/// How a name finds a task ([`Task::called`]). What one is called now comes
/// before what another used to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Called {
    Before,
    Now,
}

impl Task {
    /// The task its creation describes, reading its source from the
    /// brain's state. A fresh task starts with no context; any other
    /// continues its source's.
    pub(crate) fn new(
        id: TaskId,
        created: &Created,
        mark: Mark,
        world: &State,
    ) -> Result<Task, Rejected> {
        let mut pending = Vec::new();
        let mut max_actions = Vec::new();
        let mut formerly = Vec::new();
        let mut named_by_max = false;
        let mut tuning = created.tuning.clone();
        let chosen = created.tuning.effort.is_some();
        let mut effort_by_max = chosen && created.by.is_none();
        let (role, workdir, life) = match &created.origin {
            Origin::Fresh {
                role,
                workdir,
                places,
            } => {
                let workdir = workdir.clone().or_else(|| world.legacy_workdir(places));
                (*role, workdir, Life::Starting)
            }
            Origin::Fork { from } | Origin::Resume { from } | Origin::Aside { from } => {
                let source = world.task(*from).ok_or(Rejected::Unknown)?;
                tuning = source.tuning.or(&created.tuning);
                let resume = matches!(created.origin, Origin::Resume { .. });
                match (resume, source.is_done()) {
                    (true, false) => return Err(Rejected::NotFinished),
                    (false, true) => return Err(Rejected::Finished),
                    _ => {}
                }
                let context = source.context().ok_or(Rejected::Starting)?;
                if resume {
                    pending = source.pending.clone();
                    max_actions = source.max_actions.clone();
                    formerly = source.formerly.clone();
                    if source.name != created.name && !formerly.contains(&source.name) {
                        formerly.push(source.name.clone());
                    }
                    named_by_max = source.named_by_max;
                    effort_by_max |= source.effort_by_max && !chosen;
                }
                let life = Life::Live(Live::new(context.continued()));
                (source.role, source.workdir.clone(), life)
            }
        };
        Ok(Task {
            id,
            name: created.name.clone(),
            formerly,
            named_by_max,
            role,
            workdir,
            moving: None,
            scope: created.scope,
            origin: created.origin.clone(),
            by: created.by,
            mode: created.mode,
            mandate: created.mandate.clone(),
            tuning,
            effort_by_max,
            pause: None,
            created: mark,
            since: mark.at,
            pending,
            background: Vec::new(),
            max_actions,
            look: None,
            life,
        })
    }

    /// Whether `name` is what it is called, or was.
    pub fn called(&self, name: &str) -> Option<Called> {
        if self.name == name {
            return Some(Called::Now);
        }
        (self.formerly.iter().any(|n| n == name)).then_some(Called::Before)
    }

    /// Those of `tasks` that `name` finds, the one it means last: the newest
    /// called that now, or else the newest that was. One that another of them
    /// resumes comes before them all, since its work goes on in that one.
    pub fn named<'a>(tasks: impl Iterator<Item = &'a Task>, name: &str) -> Vec<&'a Task> {
        let mut found: Vec<(Called, &Task)> =
            tasks.filter_map(|t| Some((t.called(name)?, t))).collect();
        let resumed: Vec<TaskId> = (found.iter())
            .filter_map(|(_, t)| match t.origin {
                Origin::Resume { from } => Some(from),
                _ => None,
            })
            .collect();
        found.sort_by_key(|(called, t)| (!resumed.contains(&t.id), *called, t.created.seq));
        found.into_iter().map(|(_, t)| t).collect()
    }

    fn rename(&mut self, name: &str, by: &Author) {
        if self.name != name {
            let before = std::mem::replace(&mut self.name, name.to_owned());
            if !self.formerly.contains(&before) {
                self.formerly.push(before);
            }
        }
        self.named_by_max |= *by == Author::Max;
    }

    /// Its live part, once it has started and until it is done.
    pub fn live(&self) -> Option<&Live> {
        match &self.life {
            Life::Live(live) => Some(live),
            Life::Starting | Life::Done { .. } => None,
        }
    }

    /// Its phase, while it is live.
    pub fn phase(&self) -> Option<&Phase> {
        self.live().map(|l| &l.phase)
    }

    /// The context it works in, or finished in.
    pub fn context(&self) -> Option<&Context> {
        match &self.life {
            Life::Live(live) => Some(&live.context),
            Life::Done { context, .. } => context.as_ref(),
            Life::Starting => None,
        }
    }

    /// Where its context ends now, once it has one.
    pub fn head(&self) -> Option<EntryId> {
        self.context().map(|c| c.head)
    }

    pub fn is_done(&self) -> bool {
        matches!(self.life, Life::Done { .. })
    }

    pub fn outcome(&self) -> Option<&Outcome> {
        match &self.life {
            Life::Done { outcome, .. } => Some(outcome),
            Life::Starting | Life::Live(_) => None,
        }
    }

    /// The drain pending on it, if any.
    pub fn drain(&self) -> Option<&Draining> {
        self.live().and_then(|l| l.drain.as_ref())
    }

    /// Whether it is being stopped or failed: nothing new may start under
    /// it, and it ends once what it owns has.
    pub fn ends(&self) -> bool {
        ends(self.drain())
    }

    /// Whether its tidy-up turn is under way: it is being stopped, and
    /// what it does now is its last turn, which its report ends.
    pub fn tidying(&self) -> bool {
        matches!(self.drain(), Some(Draining::Abandoning(s)) if s.tidying && !s.hard)
    }

    /// Since when Max has owed it a word, if he does.
    pub fn owed_since(&self) -> Option<Timestamp> {
        self.live().and_then(|l| l.owed_since)
    }

    /// The calls whose settlement its fold reads: its round's, its
    /// background work, and Max's actions in its chat. This is the whole of
    /// "who reads a call", derived rather than indexed.
    pub fn awaited(&self) -> impl Iterator<Item = CallId> + '_ {
        let round = match self.phase() {
            Some(Phase::Acting(step)) => step.outstanding.as_slice(),
            _ => &[],
        };
        round
            .iter()
            .chain(&self.background)
            .chain(&self.max_actions)
            .copied()
    }

    pub(crate) fn awaits(&self, call: CallId) -> bool {
        self.awaited().any(|c| c == call)
    }

    fn live_mut(&mut self) -> Result<&mut Live, Rejected> {
        match &mut self.life {
            Life::Live(live) => Ok(live),
            Life::Starting => Err(Rejected::Starting),
            Life::Done { .. } => Err(Rejected::Finished),
        }
    }

    /// Fold one fact that concerns this task, or refuse it. The caller folds
    /// into a copy and keeps it only on success.
    ///
    /// This is the whole agent loop. Three properties hold by construction:
    /// no request is sent while a drain is pending or a tool use of the last
    /// response is unanswered; a task is done only when nothing it started
    /// is outstanding and nothing waking is unread, but for Max's words to an
    /// autonomous task, which go up with its result; and Max's words are never
    /// lost, to a turn that ends first or to a compaction.
    pub(crate) fn apply(&mut self, record: &Stated, world: &State) -> Result<(), Rejected> {
        let at = record.at;
        if self.is_done() {
            return self.after_done(record);
        }
        match &record.fact {
            Fact::Task(id, event) if *id == self.id => self.event(event, &record.by, at, world),
            Fact::ModelCall(id, event) => self.model_call(*id, event, at, world),
            Fact::Call(id, event) => self.call(*id, event, at, world),
            Fact::Delivery(delivery) if delivery.to == self.id => {
                self.deliver(delivery, &record.by, at)
            }
            Fact::Change(change) => {
                if self.woken_by(change) {
                    self.enter(Phase::Ready, at);
                }
                Ok(())
            }
            _ => Err(Rejected::NotForTask),
        }
    }

    /// A finished task folds only a new name, and Max's actions in its chat,
    /// which ride into a resume of it. Provisional: Max's choice between
    /// that and refusing them is open.
    fn after_done(&mut self, record: &Stated) -> Result<(), Rejected> {
        match &record.fact {
            Fact::Task(id, TaskEvent::Renamed(name)) if *id == self.id => {
                self.rename(name, &record.by);
                Ok(())
            }
            // A finished chat is still the top of the area its resumes and
            // the work under them carry on, and its look is theirs.
            Fact::Task(id, TaskEvent::Looked(look)) if *id == self.id => {
                self.look = Some(look.clone());
                Ok(())
            }
            Fact::Call(id, CallEvent::Made(call)) if matches!(call.caller, Caller::Max { chat: Some(t), .. } if t == self.id) =>
            {
                self.max_actions.push(*id);
                Ok(())
            }
            Fact::Call(id, CallEvent::Settled(_)) => {
                let i = self
                    .max_actions
                    .iter()
                    .position(|c| c == id)
                    .ok_or(Rejected::Finished)?;
                self.max_actions.remove(i);
                self.pending.push(Input::MaxAction(*id));
                Ok(())
            }
            _ => Err(Rejected::Finished),
        }
    }

    fn event(
        &mut self,
        event: &TaskEvent,
        by: &Author,
        at: Timestamp,
        world: &State,
    ) -> Result<(), Rejected> {
        match event {
            TaskEvent::Created(_) => return Err(Rejected::Exists),
            TaskEvent::ModeSet(mode) => {
                if *mode == Mode::Standing && self.scope != Scope::Max {
                    return Err(Rejected::WrongScope);
                }
                self.mode = *mode;
                if let Life::Live(live) = &mut self.life {
                    if *mode != Mode::UserFacing {
                        live.owed_since = None;
                    }
                    // A waiting task waits for what its new mode waits for.
                    // It never completes here: the model has not seen the
                    // change.
                    if matches!(live.phase, Phase::AwaitingMax | Phase::Listening)
                        && live.drain.is_none()
                    {
                        self.wait(at, world);
                        // An autonomous task left waiting on nothing would
                        // never move again: mark it done instead, or say
                        // something with the change.
                        if *mode == Mode::Autonomous
                            && self.phase() == Some(&Phase::Listening)
                            && self.background.is_empty()
                        {
                            return Err(Rejected::Idle);
                        }
                    }
                }
            }
            TaskEvent::Renamed(name) => self.rename(name, by),
            TaskEvent::Described {} => {}
            TaskEvent::Looked(look) => self.look = Some(look.clone()),
            TaskEvent::Tuned(tuning) => {
                // His pick is one setting at a time. With a new model, a level
                // that is the role's comes as `None`, whoever chose it.
                self.effort_by_max |= *by == Author::Max
                    && tuning.model == self.tuning.model
                    && tuning.effort != self.tuning.effort;
                self.tuning = tuning.clone();
            }
            TaskEvent::Moved(Move::Root(start)) => {
                if self.life != Life::Starting {
                    return Err(Rejected::Exists);
                }
                self.root(start, at, world)?;
            }
            TaskEvent::Moved(Move::Compact(compaction)) => {
                self.compact(compaction, at, world)?;
            }
            TaskEvent::Moved(Move::Back { to }) => self.back(*to, at, world)?,
            TaskEvent::Moving(workdir) => {
                self.live_mut()?;
                self.moving.clone_from(workdir);
            }
            TaskEvent::Drain(drain) => match &mut self.life {
                Life::Starting => match drain {
                    Drain::ToMax { .. } | Drain::Stop | Drain::Interrupt => {
                        return Err(Rejected::Starting);
                    }
                    Drain::Abandon { by, .. } => {
                        let outcome = Outcome::Abandoned {
                            by: *by,
                            report: None,
                        };
                        self.finish(outcome, at);
                    }
                    Drain::Fail(reason) => self.finish(
                        Outcome::Failed {
                            reason: reason.clone(),
                        },
                        at,
                    ),
                },
                Life::Live(live) => {
                    live.drain = Some(match (live.drain.take(), drain) {
                        // A stop under way can only be made harder.
                        (Some(Draining::Abandoning(mut s)), Drain::Abandon { within, .. }) => {
                            s.tighten(at, *within);
                            Draining::Abandoning(s)
                        }
                        // Its tidy-up turn cannot be had.
                        (Some(Draining::Abandoning(mut s)), Drain::Fail(_)) => {
                            s.hard = true;
                            Draining::Abandoning(s)
                        }
                        // An ending outranks an interrupt; the first ending
                        // stands.
                        (Some(ending @ (Draining::Abandoning(_) | Draining::Failing(_))), _) => {
                            ending
                        }
                        (_, Drain::ToMax { .. }) => Draining::ToMax,
                        (_, Drain::Stop) => Draining::Stopping,
                        (_, Drain::Interrupt) => Draining::Interrupting,
                        (_, Drain::Abandon { by, within, .. }) => {
                            Draining::Abandoning(Abandoning::new(*by, at, *within))
                        }
                        (_, Drain::Fail(reason)) => Draining::Failing(reason.clone()),
                    });
                    if !matches!(live.phase, Phase::Thinking(_) | Phase::Acting(_)) {
                        self.drained(at);
                    }
                }
                Life::Done { .. } => return Err(Rejected::Finished),
            },
            TaskEvent::Stuck(stuck) => {
                if self.mode != Mode::UserFacing {
                    return Err(Rejected::NotForTask);
                }
                let live = self.live_mut()?;
                if live.drain.is_some() {
                    return Err(Rejected::Draining);
                }
                if live.phase != Phase::Ready {
                    return Err(Rejected::Busy);
                }
                live.stuck = Some(Stood {
                    stuck: stuck.clone(),
                    tried: false,
                });
                live.owed_since.get_or_insert(at);
                self.enter(Phase::AwaitingMax, at);
            }
            // His done, which his agent marked mid-turn: that turn is its last.
            TaskEvent::Close { .. } => {
                let live = self.live_mut()?;
                live.closing = true;
                live.owed_since = None;
            }
            TaskEvent::Unsent(delivery) => {
                let taken = Input::Delivery(*delivery);
                if !self.pending.contains(&taken) {
                    return Err(Rejected::Read);
                }
                self.pending.retain(|p| *p != taken);
                // The words were what moved it on, and nothing else waiting
                // would: it waits for him again, as it did.
                let moved = world.delivery(*delivery).map(|d| d.at.at) == Some(self.since);
                if moved && self.phase() == Some(&Phase::Ready) && !self.wakes() {
                    let stopped = self.head().and_then(|h| world.interrupted(h));
                    if matches!(stopped, Some(Draining::Stopping)) {
                        self.live_mut()?.owed_since.get_or_insert(at);
                        self.enter(Phase::Stopped, at);
                    } else {
                        self.await_max(at);
                    }
                }
            }
            TaskEvent::Expired => {
                let live = self.live_mut()?;
                let Some(Draining::Abandoning(stopping)) = &mut live.drain else {
                    return Err(Rejected::NotForTask);
                };
                if at < stopping.deadline {
                    return Err(Rejected::Early);
                }
                stopping.hard = true;
                if !matches!(live.phase, Phase::Thinking(_) | Phase::Acting(_)) {
                    self.drained(at);
                }
            }
            TaskEvent::Pause(pause) => {
                self.pause = Some(Paused { pause: *pause, at });
            }
        }
        Ok(())
    }

    /// Begin the task's first context at `start`'s root, with its
    /// attachments to run first.
    fn root(&mut self, start: &Start, at: Timestamp, world: &State) -> Result<(), Rejected> {
        let mut live = Live::new(Context::rooted(start));
        if !start.awaits.is_empty() {
            live.phase = Phase::Acting(Step {
                response: None,
                outstanding: start.awaits.clone(),
            });
        }
        self.life = Life::Live(live);
        self.since = at;
        for call in &start.awaits {
            if world
                .call(*call)
                .ok_or(Rejected::Unknown)?
                .settled
                .is_some()
            {
                self.settled(*call, None, at, world)?;
            }
        }
        Ok(())
    }

    /// Replace what the task did since `compaction.onto` with its carry.
    /// The agent compacts once the round of its compaction call is over,
    /// carrying every other result of that round; the harness compacts a
    /// task between turns. Neither while it is stopping, except to end its
    /// tidy-up turn with a report: that turn is its last, with no next
    /// context. The task carries on, or keeps waiting.
    fn compact(
        &mut self,
        compaction: &Compaction,
        at: Timestamp,
        world: &State,
    ) -> Result<(), Rejected> {
        let Task { pending, life, .. } = self;
        let Life::Live(live) = life else {
            return Err(Rejected::Starting);
        };
        let reports = compaction.report.is_some()
            && matches!(&live.drain, Some(Draining::Abandoning(s)) if s.tidying && !s.hard);
        if live.drain.is_some() && !reports {
            return Err(Rejected::Draining);
        }
        match compaction.by {
            Some(call) if live.phase != Phase::Ready || !pending.contains(&Input::Result(call)) => {
                return Err(Rejected::Busy);
            }
            None if !waiting(&live.phase) => return Err(Rejected::Busy),
            _ => {}
        }
        // Nothing of the round is dropped unseen: its tool uses go, so
        // their outputs are carried. The compaction call's own is the
        // compaction.
        let carried = |p: &Input| compaction.renders.iter().any(|r| p.is(&r.from));
        let dropped = pending.iter().any(|p| match p {
            Input::Result(call) => Some(*call) != compaction.by && !carried(p),
            _ => false,
        });
        if dropped {
            return Err(Rejected::Unanswered);
        }
        let carry = compaction.carry_entry().id();
        let mut context = live.context.compacted(&compaction.onto, carry, world);
        learn(&mut context, &compaction.renders, carry, world)?;
        live.context = context;
        live.stuck = None;
        pending.retain(|p| !matches!(p, Input::Result(_)));
        if let Onto::Fresh(start) = &compaction.onto
            && let Some(workdir) = &start.workdir
        {
            self.workdir = Some(workdir.clone());
        }
        self.moving = None;
        if let Some(report) = compaction.report_entry() {
            let entry = report.id();
            self.live_mut()?.context.head = entry;
            self.turn_ended(entry, compaction.stands, at, world);
        }
        Ok(())
    }

    fn model_call(
        &mut self,
        id: ModelCallId,
        event: &ModelCallEvent,
        at: Timestamp,
        world: &State,
    ) -> Result<(), Rejected> {
        match event {
            ModelCallEvent::Sent(call) => {
                if call.task != self.id {
                    return Err(Rejected::NotForTask);
                }
                let Task { pending, life, .. } = self;
                let Life::Live(live) = life else {
                    return Err(Rejected::Starting);
                };
                match &mut live.drain {
                    None => {}
                    // Its tidy-up turn, once it has been asked for it.
                    Some(Draining::Abandoning(s)) if s.told && !s.hard => s.tidying = true,
                    Some(_) => return Err(Rejected::Draining),
                }
                if live.phase != Phase::Ready {
                    return Err(Rejected::Busy);
                }
                if live.context.head != call.base {
                    return Err(Rejected::Detached);
                }
                let rendered = |p: &Input| call.renders.iter().any(|r| p.is(&r.from));
                if pending
                    .iter()
                    .any(|p| matches!(p, Input::Result(_)) && !rendered(p))
                {
                    return Err(Rejected::Unanswered);
                }
                if call.renders.iter().any(|r| {
                    matches!(r.from, Rendered::Delivery(d) if !pending.contains(&Input::Delivery(d)))
                }) {
                    return Err(Rejected::NotForTask);
                }
                if let Some(from) = live.context.moved
                    && !call
                        .renders
                        .iter()
                        .any(|r| r.from == Rendered::Note(Note::Moved { from }))
                {
                    return Err(Rejected::Unanswered);
                }
                let head = call.head();
                learn(&mut live.context, &call.renders, head, world)?;
                pending.retain(|p| !rendered(p));
                live.context.head = head;
                live.context.moved = None;
                if let Some(stood) = &mut live.stuck {
                    stood.tried = true;
                }
                self.enter(Phase::Thinking(id), at);
            }
            ModelCallEvent::FirstByte => {}
            ModelCallEvent::Ended { ending, .. } => {
                let live = self.live_mut()?;
                if live.phase != Phase::Thinking(id) {
                    return Err(Rejected::Busy);
                }
                match ending {
                    Ending::Responded { content, stop, .. } => {
                        let entry = Message {
                            role: Role::Assistant,
                            content: *content,
                        }
                        .id_after(live.context.head);
                        live.context.head = entry;
                        live.failures = 0;
                        live.stuck = None;
                        let calls = world
                            .model_call(id)
                            .map(|m| m.calls.clone())
                            .unwrap_or_default();
                        if !calls.is_empty() {
                            self.enter(
                                Phase::Acting(Step {
                                    response: Some(entry),
                                    outstanding: calls,
                                }),
                                at,
                            );
                        } else if *stop == Stop::EndTurn {
                            self.turn_ended(entry, false, at, world);
                        } else {
                            // Stopped short of ending its turn: the brain
                            // carries on with a continue note, roots a
                            // context too long anew, or goes back from a
                            // response a safety filter stopped.
                            self.drained(at);
                        }
                    }
                    Ending::Failed { .. } => {
                        live.failures += 1;
                        self.drained(at);
                    }
                    Ending::Limited { .. }
                    | Ending::SignedOut
                    | Ending::Cut { .. }
                    | Ending::Lost => {
                        self.drained(at);
                    }
                }
            }
            // The provider's cache is no part of a task.
            ModelCallEvent::Refreshed { .. } => {}
        }
        Ok(())
    }

    fn call(
        &mut self,
        id: CallId,
        event: &CallEvent,
        at: Timestamp,
        world: &State,
    ) -> Result<(), Rejected> {
        match event {
            CallEvent::Made(call) => match &call.caller {
                Caller::Background { task, .. } if *task == self.id => {
                    if self.live_mut()?.drain.is_some() {
                        return Err(Rejected::Draining);
                    }
                    self.background.push(id);
                    Ok(())
                }
                Caller::Max {
                    chat: Some(task), ..
                } if *task == self.id => {
                    self.max_actions.push(id);
                    Ok(())
                }
                _ => Err(Rejected::NotForTask),
            },
            // Folded by the state alone: the task reads it off the call.
            CallEvent::Waits(_) => Err(Rejected::NotForTask),
            CallEvent::Settled(_) if world.call(id).is_some_and(|c| c.settled.is_some()) => {
                self.pending.push(Input::Late(id));
                if self.drain().is_none() {
                    self.woken(at);
                }
                Ok(())
            }
            CallEvent::Settled(outcome) => self.settled(id, Some(outcome), at, world),
            CallEvent::Passed { to, .. } => {
                if let Some(i) = self.background.iter().position(|c| *c == id) {
                    self.background.remove(i);
                } else if *to == Owner::Task(self.id) {
                    if self.drain().is_some() {
                        return Err(Rejected::Draining);
                    }
                    self.background.push(id);
                    self.pending.push(Input::Passed(id));
                } else {
                    return Err(Rejected::NotForTask);
                }
                Ok(())
            }
            CallEvent::Backgrounded => {
                let live = self.live_mut()?;
                if matches!(
                    live.drain,
                    Some(Draining::Abandoning(_) | Draining::Failing(_))
                ) {
                    return Err(Rejected::Draining);
                }
                let Phase::Acting(step) = &mut live.phase else {
                    return Err(Rejected::NotForTask);
                };
                let i = (step.outstanding.iter().position(|c| *c == id))
                    .filter(|_| step.response.is_some())
                    .ok_or(Rejected::NotForTask)?;
                step.outstanding.remove(i);
                let done = step.outstanding.is_empty();
                self.background.push(id);
                self.pending.push(Input::Result(id));
                if done {
                    self.drained(at);
                }
                Ok(())
            }
            CallEvent::Dispatched | CallEvent::Stopping { .. } | CallEvent::Abandon => {
                Err(Rejected::NotForTask)
            }
        }
    }

    /// A call this task waits on has settled: one of its round, its
    /// background work, or one of Max's actions in its chat.
    /// `outcome` is the one settling it now, which the world does not hold
    /// yet.
    fn settled(
        &mut self,
        call: CallId,
        outcome: Option<&CallOutcome>,
        at: Timestamp,
        world: &State,
    ) -> Result<(), Rejected> {
        if let Life::Live(live) = &mut self.life
            && let Phase::Acting(step) = &mut live.phase
            && let Some(i) = step.outstanding.iter().position(|c| *c == call)
        {
            step.outstanding.remove(i);
            let done = step.outstanding.is_empty();
            let response = step.response;
            self.pending.push(Input::Result(call));
            if done {
                // A round that presented its page ends the turn on Max's
                // move, as a response with no tool uses would.
                match response.filter(|r| presented(world, *r, (call, outcome))) {
                    Some(entry) if self.drain().is_none() => {
                        self.turn_ended(entry, false, at, world)
                    }
                    _ => self.drained(at),
                }
            }
            return Ok(());
        }
        if let Some(i) = self.background.iter().position(|c| *c == call) {
            self.background.remove(i);
            // A wait of its round reads it, in its output.
            let waited = matches!(self.phase(), Some(Phase::Acting(step)) if step
                .outstanding
                .iter()
                .filter_map(|w| world.call(*w)?.waits.as_ref())
                .any(|w| w.on.contains(&call)));
            if waited {
                return Ok(());
            }
            self.pending.push(Input::Background(call));
            if self.drain().is_some() {
                // Abandoning: the last background call to settle lets it finish.
                if self.phase() == Some(&Phase::Listening) && self.background.is_empty() {
                    self.drained(at);
                }
            } else {
                self.woken(at);
            }
            return Ok(());
        }
        let i = self
            .max_actions
            .iter()
            .position(|c| *c == call)
            .ok_or(Rejected::NotForTask)?;
        self.max_actions.remove(i);
        self.pending.push(Input::MaxAction(call));
        Ok(())
    }

    fn deliver(&mut self, delivery: &Delivery, by: &Author, at: Timestamp) -> Result<(), Rejected> {
        match delivery.content {
            Content::Prompt(Prompt::Tidy) => match &mut self.live_mut()?.drain {
                Some(Draining::Abandoning(s)) if !s.told && !s.hard => s.told = true,
                _ => return Err(Rejected::NotForTask),
            },
            Content::Prompt(Prompt::Park) => {
                let live = self.live_mut()?;
                if live.drain.is_some() || live.parking.is_some() || live.phase == Phase::Stopped {
                    return Err(Rejected::NotForTask);
                }
                live.parking = Some(delivery.id);
            }
            Content::Prompt(Prompt::Resume) => {
                let live = self.live_mut()?;
                if live.parking.is_none() && !live.parked {
                    return Err(Rejected::NotForTask);
                }
                live.parking = None;
                self.pending.push(Input::Delivery(delivery.id));
                if self.phase() == Some(&Phase::Stopped) {
                    self.enter(Phase::Ready, at);
                }
                return Ok(());
            }
            _ => {}
        }
        self.pending.push(Input::Delivery(delivery.id));
        // Marking a task done hands it its last turn: it finishes when that
        // turn ends.
        if delivery.content == Content::Prompt(Prompt::Done)
            && let Life::Live(live) = &mut self.life
        {
            live.closing = true;
            live.owed_since = None;
        }
        if matches!(delivery.content, Content::Words(_))
            && matches!(by, Author::Max)
            && let Life::Live(live) = &mut self.life
        {
            live.owed_since = None;
            // His new words move on a task he stopped; nothing else does.
            if live.phase == Phase::Stopped && live.drain.is_none() && !live.parked {
                self.enter(Phase::Ready, at);
            }
        }
        if self.drain().is_none() {
            self.woken(at);
        }
        Ok(())
    }

    /// Something that wakes arrived: if the task is waiting, it is its move
    /// again.
    fn woken(&mut self, at: Timestamp) {
        if matches!(self.phase(), Some(Phase::AwaitingMax | Phase::Listening)) {
            self.enter(Phase::Ready, at);
        }
    }

    pub(crate) fn wakes(&self) -> bool {
        self.pending.iter().any(Input::wakes)
    }

    /// Whether `change` ends this task's wait: a standing task listens to
    /// everything its context embodies, any task to news
    /// ([`Change::wakes`]). Read off the change itself, so the fold of a
    /// change never depends on whether the world has recorded it yet.
    pub(crate) fn woken_by(&self, change: &Change) -> bool {
        self.live().is_some_and(|l| {
            let waiting = match l.phase {
                Phase::Listening => true,
                Phase::AwaitingMax => change.wakes,
                _ => false,
            };
            waiting
                && (change.wakes || self.mode == Mode::Standing)
                && l.drain.is_none()
                && l.context.moved_by(change)
        })
    }

    /// Whether something its context embodies has moved in a way that ends
    /// a wait: news, or anything for a standing task.
    pub(crate) fn news(&self, world: &State) -> bool {
        world
            .stale(self)
            .iter()
            .any(|s| s.wakes || self.mode == Mode::Standing)
    }

    /// The model ended its turn at `entry`, a compaction's report that
    /// stands if `reported` ([`Compaction::stands`]): complete, wait, or
    /// carry on.
    fn turn_ended(&mut self, entry: EntryId, reported: bool, at: Timestamp, world: &State) {
        match self.drain() {
            // The tidy-up turn is over: its last message is the report.
            Some(Draining::Abandoning(s)) if s.tidying && !s.hard && self.background.is_empty() => {
                let outcome = Outcome::Abandoned {
                    by: s.by,
                    report: Some(entry),
                };
                return self.finish(outcome, at);
            }
            Some(_) => return self.drained(at),
            None => {}
        }
        // The turn that read the request to park ends parked.
        if let Life::Live(live) = &mut self.life
            && let Some(asked) = live.parking
            && !self.pending.contains(&Input::Delivery(asked))
        {
            live.parking = None;
            live.parked = true;
            return self.enter(Phase::Stopped, at);
        }
        let completes = self.closes() && self.background.is_empty();
        // A report is the agent's word that its work is done: once nothing
        // it started runs, it is the result, and what arrived unread during
        // the turn that wrote it (a stopped call's outcome, a prompt) earns
        // no turn whose answer would replace it: it goes up with the result
        // ([`Task::unread_landed`]). Only Max's words to a chat he marked
        // done still reopen it.
        let reopens = if reported && completes {
            self.mode != Mode::Autonomous && !world.unread_words(self).is_empty()
        } else {
            self.carries_on(world) || self.news(world)
        };
        if reopens {
            // Max's words, a prompt, or news arrived during the turn.
            return self.enter(Phase::Ready, at);
        }
        if completes {
            return self.finish(Outcome::Result { entry }, at);
        }
        self.wait(at, world);
    }

    /// Whether what arrived during the turn that ended asks for another.
    /// Words do not, to an autonomous task: Max and its owner can tell it
    /// things while it works, not once it is done. They stay unread, and go
    /// up to its owner with its result ([`State::unread_words`],
    /// [`State::unread_messages`]).
    fn carries_on(&self, world: &State) -> bool {
        let late: Vec<DeliveryId> = match self.mode {
            Mode::Autonomous => (world.unread_words(self).into_iter().map(|(d, _)| d))
                .chain(world.unread_messages(self).iter().map(|d| d.delivery.id))
                .collect(),
            _ => Vec::new(),
        };
        (self.pending.iter()).any(|p| p.wakes() && !late.iter().any(|d| *p == Input::Delivery(*d)))
    }

    /// Calls whose outcome landed for it and no request has read: of a
    /// finished task, what landed while it wrote its report, which goes up
    /// to its owner with its result.
    pub fn unread_landed(&self) -> Vec<CallId> {
        (self.pending.iter())
            .filter_map(|p| match p {
                Input::Background(call) | Input::Late(call) => Some(*call),
                _ => None,
            })
            .collect()
    }

    /// Whether the end of a turn completes it, once nothing it started
    /// runs: it is autonomous, or Max marked it done.
    pub fn closes(&self) -> bool {
        self.mode == Mode::Autonomous || self.live().is_some_and(|l| l.closing)
    }

    /// Enter the wait the mode asks for, unless something already ends it.
    fn wait(&mut self, at: Timestamp, world: &State) {
        if self.news(world) {
            return self.enter(Phase::Ready, at);
        }
        if self.mode == Mode::UserFacing && !self.closes() {
            return self.await_max(at);
        }
        let phase = if self.wakes() {
            Phase::Ready
        } else {
            Phase::Listening
        };
        self.enter(phase, at);
    }

    fn await_max(&mut self, at: Timestamp) {
        if self.wakes() {
            return self.enter(Phase::Ready, at);
        }
        if let Life::Live(live) = &mut self.life {
            live.owed_since.get_or_insert(at);
        }
        self.enter(Phase::AwaitingMax, at);
    }

    /// Nothing in the round is outstanding: carry on, or do what the drain
    /// says. A stopping task waits for its background work to stop, then is
    /// ready for its tidy-up turn, or ends if its deadline has come.
    fn drained(&mut self, at: Timestamp) {
        let Life::Live(live) = &mut self.life else {
            return;
        };
        match live.drain.clone() {
            None => self.enter(Phase::Ready, at),
            Some(Draining::ToMax) => {
                live.drain = None;
                live.parking = None;
                self.await_max(at);
            }
            Some(Draining::Stopping) => {
                live.drain = None;
                live.parking = None;
                live.parked = false;
                live.owed_since.get_or_insert(at);
                self.enter(Phase::Stopped, at);
            }
            Some(Draining::Interrupting) => {
                live.drain = None;
                self.enter(Phase::Ready, at);
            }
            Some(Draining::Abandoning(_) | Draining::Failing(_)) if !self.background.is_empty() => {
                self.enter(Phase::Listening, at);
            }
            Some(Draining::Abandoning(s)) if s.hard => {
                let outcome = Outcome::Abandoned {
                    by: s.by,
                    report: None,
                };
                self.finish(outcome, at);
            }
            Some(Draining::Abandoning(_)) => self.enter(Phase::Ready, at),
            Some(Draining::Failing(reason)) => self.finish(Outcome::Failed { reason }, at),
        }
    }

    fn finish(&mut self, outcome: Outcome, at: Timestamp) {
        let context = match std::mem::replace(&mut self.life, Life::Starting) {
            Life::Live(live) => Some(live.context),
            Life::Starting => None,
            Life::Done { context, .. } => context,
        };
        self.life = Life::Done { outcome, context };
        self.since = at;
    }

    fn enter(&mut self, phase: Phase, at: Timestamp) {
        if let Life::Live(live) = &mut self.life
            && live.phase != phase
        {
            live.parked &= phase == Phase::Stopped;
            live.phase = phase;
            self.since = at;
        }
    }

    /// Max puts the task at `to` ([`Move::Back`]), which the brain's state
    /// has checked it has been at. What follows is read off the entry.
    fn back(&mut self, to: EntryId, at: Timestamp, world: &State) -> Result<(), Rejected> {
        let id = self.id;
        let Task {
            pending,
            life,
            moving,
            ..
        } = self;
        let Life::Live(live) = life else {
            return Err(Rejected::Finished);
        };
        if live.drain.is_some() {
            return Err(Rejected::Draining);
        }
        // His face stops a busy task first, as he starts the edit.
        if !waiting(&live.phase) {
            return Err(Rejected::Busy);
        }
        let context = &mut live.context;
        let at_start = to == context.start;
        let response = world
            .response(to)
            .filter(|m| m.call.task == id && !at_start);
        // A response with tool uses: its round's results, rendered again.
        let round = response.map(|m| m.calls.clone()).unwrap_or_default();
        if round
            .iter()
            .any(|c| world.call(*c).and_then(|c| c.outcome()).is_none())
        {
            return Err(Rejected::Busy);
        }
        let ended_turn = world.reported(to)
            || round.is_empty()
                && response.is_some_and(|m| {
                    matches!(
                        m.ended.as_ref().map(|e| &e.ending),
                        Some(Ending::Responded {
                            stop: Stop::EndTurn,
                            ..
                        })
                    )
                });

        // What the path it lands on rendered, and what the path it leaves
        // rendered after the two part.
        let landed = renders(world, id, to, None);
        let left = renders(world, id, context.head, Some(to));
        pending.retain(|p| !matches!(p, Input::Result(_)) && !landed.iter().any(|r| p.is(r)));
        for r in &left {
            if landed.contains(r) {
                continue;
            }
            if let Some(input) = requeue(world, r, to, &round)
                && !pending.contains(&input)
            {
                pending.push(input);
            }
        }
        pending.extend(round.iter().map(|c| Input::Result(*c)));

        let from = context.moved.unwrap_or(context.head);
        context.move_to(to, id, world)?;
        context.moved = (!world.left(id, from, to).is_empty()).then_some(from);
        live.failures = 0;
        live.stuck = None;
        // The move it asked for went with the round that asked for it.
        *moving = None;
        if live.parked {
            return Ok(());
        }
        if ended_turn {
            self.await_max(at);
        } else {
            self.enter(Phase::Ready, at);
        }
        Ok(())
    }
}

/// Whether a live task is waiting for a move rather than running one.
fn waiting(phase: &Phase) -> bool {
    matches!(
        phase,
        Phase::Ready | Phase::AwaitingMax | Phase::Listening | Phase::Stopped
    )
}

/// Whether a drain ends the task, rather than handing the move to Max.
pub(crate) fn ends(drain: Option<&Draining>) -> bool {
    matches!(drain, Some(Draining::Abandoning(_) | Draining::Failing(_)))
}

/// Update what a context embodies from what a request newly included,
/// remembering what it was before.
fn learn(
    context: &mut Context,
    renders: &[Span],
    head: EntryId,
    world: &State,
) -> Result<(), Rejected> {
    let mut before = Vec::new();
    for Span { from, .. } in renders {
        match from {
            Rendered::Call(call) => {
                let outcome = world
                    .call(*call)
                    .ok_or(Rejected::Unknown)?
                    .outcome()
                    .ok_or(Rejected::Busy)?;
                if let CallOutcome::Refused { current, .. } = outcome {
                    context.tell(current, &mut before);
                }
                if let Some(seen) = outcome.seen() {
                    context.observe(&seen.observes, &mut before);
                }
            }
            Rendered::Delivery(_) => {}
            Rendered::Note(Note::Kept { words }) => {
                world.said(*words).ok_or(Rejected::Unknown)?;
            }
            Rendered::Note(Note::Stale { told, shown }) => {
                context.tell(told, &mut before);
                context.observe(shown, &mut before);
            }
            Rendered::Note(_) => {}
        }
    }
    if !before.is_empty() {
        context.learned.push_back(Learned { head, before });
    }
    Ok(())
}

/// What the requests and compactions of `task` on the path to `head`
/// rendered, back to where it meets the path to `stop` (or to its root),
/// counting each carry's replaced branch as on the path.
fn renders(world: &State, task: TaskId, head: EntryId, stop: Option<EntryId>) -> Vec<Rendered> {
    let stop = |e: EntryId| stop.is_some_and(|s| world.descends(s, e));
    world
        .path(task, head, &stop)
        .into_iter()
        .filter_map(|(entry, _)| world.rendered(task, entry))
        .flat_map(|renders| renders.iter().map(|s| s.from.clone()))
        .collect()
}

/// What a request on a path Max left rendered becomes when the path he
/// lands on (at `to`) has not: pending again, except his own words, which he
/// is leaving, what came of work started on the left path, and the task's
/// pause, which the move does not change.
fn requeue(world: &State, rendered: &Rendered, to: EntryId, round: &[CallId]) -> Option<Input> {
    match rendered {
        Rendered::Call(call) => {
            if round.contains(call) {
                return None;
            }
            let origin = world.origin(*call);
            if origin.is_some_and(|response| !world.descends(to, response)) {
                return None;
            }
            Some(match world.call(*call)?.call.caller {
                Caller::Max { .. } => Input::MaxAction(*call),
                // A tool use on the path it lands on, whose real outcome
                // came late.
                Caller::Agent { .. } if origin.is_some() => Input::Late(*call),
                Caller::Background { .. } => Input::Background(*call),
                _ => return None,
            })
        }
        Rendered::Delivery(id) => match world.delivery(*id)?.delivery.content {
            Content::Words(_) | Content::Prompt(Prompt::Park | Prompt::Resume) => None,
            // Another agent's words are not Max's to write again.
            Content::Message(_) | Content::Prompt(_) => Some(Input::Delivery(*id)),
        },
        Rendered::Note(Note::Passed { call }) => Some(Input::Passed(*call)),
        Rendered::Note(_) => None,
    }
}
