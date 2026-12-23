//! The brain's fold: every state anyone reads.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use imbl::{OrdMap, OrdSet};
use serde::{Deserialize, Serialize};

mod legs;

use crate::attention::Queued;
use crate::call::{Call, CallEvent, Caller, Outcome as CallOutcome, Owner, RUN, WAIT, Wait};
use crate::context::{Entry, EntryId, Legs, Note, Rendered, Span};
use crate::delivery::{Content, Delivery, Prompt};
use crate::message::{Kin, MESSAGE, Message, TOLD_AFTER};
use harness_substrate::{Durability, Folding, Schema};

use crate::build::{BuildId, Launch, Launched};
use crate::design::{FeedbackEvent, Identity, Look, THEMES};
use crate::draft::{Draft, DraftEvent, Sent, Typed};
use crate::fact::{Author, Fact, Refusal, Rejected, Stated};
use crate::id::{
    CallId, DeliveryId, EventId, FeedbackId, LimbId, ModelCallId, ReplicaId, RoleId, Seq, TaskId,
    Time, Timestamp, ValueId,
};
use crate::legacy::{self, LimbKind, Now};
use crate::limb::{
    Audience, Branch, Defined, Description, Host, Limb, LimbKey, LimbRow, Prepared, Reach, Workdir,
    kind,
};
use crate::model_call::{Cap, Ending, ModelCall, ModelCallEvent, Quota, Stop, Usage, Window};
use crate::page::Page;
use crate::resource::{Change, Observation, ResourceKey, Version};
use crate::role::{Binding, Role};
use crate::schema::Harness;
use crate::task::{
    Abandoner, Compaction, Created, Drain, Draining, Input, Life, Mandate, Mode, Move, Onto,
    Origin, PRESENT, Pause, Paused, Phase, Scope, Start, Step, Task, TaskEvent, ends,
};
use crate::value::Bytes;

mod reading;
mod sayings;

pub use reading::{Refused, TailRows};

/// Everything the brain's records say is true now.
///
/// **Concept.** The fold of every record the brain holds, and the only door
/// into the model. [`Harness`]'s fold derives who stated a record, checks
/// the values it names and folds each of its facts ([`crate::schema::Harness`]); the
/// brain's [`harness_substrate::Decider`] is the only caller, and folds a
/// new record into a copy it keeps only once the record is stored. Every view a face or the brain's loop needs is a
/// method here, computed from the folded identities rather than kept beside
/// them, so none can disagree with another: who reads a call is read off the
/// tasks ([`Task::awaited`]), what a task is waiting on is read off its life,
/// and the brain's whole to-do list is [`State::todo`].
///
/// It is persistent: every map shares structure with the state it was
/// folded from, so a clone costs nothing and never changes. That one choice
/// makes a record atomic for every author without rebuilding anything, and
/// lets the brain derive each follower's view from its state as of any of
/// its times.
///
/// It holds the context tree itself ([`State::entry`], [`State::context`]),
/// learned from the facts that carry entries, so a request's head, a
/// breakpoint and a move back are checked against the tree, and a face renders
/// any context from the fold and the value store alone.
///
/// What it guarantees, by refusing every record that would break it: a task
/// is in exactly one [`Life`], and a live one has a context; no request
/// leaves a tool use unanswered, is sent while its task drains, or grows a
/// context other than its task's; a scope's call settles only when every
/// member is done, and nothing joins a closed scope; only Max starts tasks
/// in his scope, and an agent starts only what its role lists, through its
/// own meta call; a task has a working directory exactly when its role
/// works in one, and a root routes only to the limbs hosting its task's
/// tool sets, and only tools those sets offer; a call by an agent goes only along its binding;
/// a standing task lives only in Max's scope; an aside joins only the scope
/// its source waits on; a fork starts where its source is; a settled call moves again only from unknown to its real outcome; a
/// meta call is never run twice; a limb never changes host; a limb states
/// only its own description, what it found in its directories, its own
/// calls' outcomes and its own resources' changes, and the brain only what is its to say; a quote is Max's words
/// ([`State::heard`]); and Max's facts say what he had
/// seen, through the face he used.
///
/// What it leaves to the brain, as policy over these views: what to render
/// and when (notes, wording, breakpoints), compaction timing, retry and
/// give-up thresholds, what to do after a stop short of a turn's end,
/// holding siblings until the first one's first byte.
///
/// **Vision.** "Strictly events + derived views"; the tree Max watches
/// ([`State::waiting_on`] is the throbber); his queue ([`State::queue`]);
/// restart (a fresh brain folds its records and carries on from
/// [`State::todo`] with nothing else to recover); structured concurrency
/// (stops cascade, scopes close).
///
/// **Existing harnesses.** Each keeps its live state in memory beside its
/// store and reconciles on load: Oh My Pi rebuilds a session's context from
/// its entry tree on resume, Codex reconstructs a thread from its rollout,
/// OpenCode's session status lives in memory only, so a restart forgets
/// which subagents were running. Here there is no live state but the fold.
///
/// **Bx.** Shared: a state that is a value, named by the brain time it
/// was folded to, which anyone can hold without it changing under them.
/// Not shared: it is not content-addressed; it is always re-derivable
/// from the records the brain holds, and stored only as a seed
/// ([`harness_substrate::Seed`]) that its build opens from instead of
/// folding them all.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct State {
    last: Option<Seq>,
    /// How many facts a later build said in words this build lacks, kept
    /// and folded as nothing ([`Fact::Unknown`]).
    unknown: u64,
    launch: Option<(Mark, Launched)>,
    /// When the current launch must have exited, once it is shutting down.
    shutdown: Option<Timestamp>,
    entries: OrdMap<EntryId, Entry>,
    /// Every compaction, by its carry's entry.
    compactions: OrdMap<EntryId, Compacted>,
    tasks: OrdMap<TaskId, Task>,
    /// Each task's legs, kept as the facts that begin them apply
    /// ([`State::legs`]).
    legs: OrdMap<TaskId, Legs>,
    calls: OrdMap<CallId, CallRecord>,
    model_calls: OrdMap<ModelCallId, ModelCallRecord>,
    deliveries: OrdMap<DeliveryId, Delivered>,
    roles: OrdMap<RoleId, Role>,
    limbs: OrdMap<LimbId, Limb>,
    /// Limbs as records from before limbs were per machine define them.
    legacy: OrdMap<LimbId, legacy::Limb>,
    described: OrdMap<LimbId, Described>,
    reach: OrdMap<LimbId, Reached>,
    /// What each limb last found in each working directory.
    prepared: OrdMap<(LimbId, PathBuf), Readied>,
    resources: OrdMap<ResourceKey, Current>,
    /// Max's words, each with when he first said them here.
    said: OrdMap<ValueId, Timestamp>,
    /// The outside world as read, and Max's words said elsewhere.
    outside: reading::Outside,
    /// What each task was given as Max's words. A task continuing another's
    /// context (a fork, resume or aside) starts with its source's set, shared.
    heard: OrdMap<TaskId, OrdSet<ValueId>>,
    /// The replicas the brain accepted as Max's faces.
    faces: OrdSet<ReplicaId>,
    /// When each finished task was first on Max's screen since it last
    /// finished ([`Fact::Shown`]), and when a face first said any was.
    shown: OrdMap<TaskId, Timestamp>,
    showing: Option<Timestamp>,
    drafts: OrdMap<DeliveryId, Draft>,
    /// Every value a kept record carried, so a later fact may name it
    /// without carrying it again. A value only a collected record carried
    /// ([`Durability::Latest`]) is not here: a fact naming it carries it.
    kept_values: OrdSet<ValueId>,
    limited_until: Option<Timestamp>,
    /// Since when the harness has had no claude.ai login, if it has none.
    signed_out: Option<Timestamp>,
    /// Each task's page, once it has one ([`crate::page`]).
    pages: OrdMap<TaskId, Page>,
    /// What reached the design keeper, each with what has happened to it
    /// since, oldest first.
    feedback: OrdMap<FeedbackId, Vec<FeedbackEvent>>,
    open: Open,
}

/// A compaction as the fold keeps it: the provenance of the entries it
/// appended, which no request did, and what they replaced.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Compacted {
    pub task: TaskId,
    /// The task's head before it: the branch ending here is what it
    /// replaced, from where it resumed ([`Onto`]) on.
    pub from: EntryId,
    /// The agent's compaction call; `None` when the harness compacted.
    pub by: Option<CallId>,
    /// What the carry's blocks were rendered from.
    pub renders: Vec<Span>,
}

/// What is still in motion, kept as the fold goes, so the views over live
/// work ([`State::todo`], settlement, the members of a scope) cost what
/// live work costs rather than what all history costs. Derived from the
/// facts in [`State::apply`], never stated beside them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Open {
    /// Tasks not done.
    tasks: OrdSet<TaskId>,
    /// Calls not settled.
    calls: OrdSet<CallId>,
    /// Model calls not ended.
    model_calls: OrdSet<ModelCallId>,
    /// Every task of each scope, in order of creation.
    scopes: OrdMap<Scope, Vec<TaskId>>,
    /// The model call each response came from.
    responses: OrdMap<EntryId, ModelCallId>,
    /// The first model call to send each request head; a resend of a head
    /// (a retry with nothing new) is not one.
    requests: OrdMap<EntryId, ModelCallId>,
    /// The model call whose response made each agent call.
    made_in: OrdMap<CallId, ModelCallId>,
    /// The calls of each label ([`CallId::label`]), in the order they were
    /// made: it is short, so one can name several.
    labels: OrdMap<String, Vec<CallId>>,
    /// The first model call to append each entry: what its blocks were
    /// rendered from, and whose request it was.
    appended: OrdMap<EntryId, ModelCallId>,
    /// Each entry's children, in the order they were made: an entry with
    /// more than one is where a context has versions.
    children: OrdMap<EntryId, Vec<EntryId>>,
    /// How many model calls gave each response, for one more than one gave.
    tries: OrdMap<EntryId, usize>,
    /// The heads at which Max's stop or interrupt ended a task's turn, and
    /// which it was: where his next words begin a turn, as after an answer.
    interrupted: OrdMap<EntryId, Draining>,
    /// The agent calls whose work changed a resource: each change's call,
    /// or the agent call its background work runs under.
    changed: OrdSet<CallId>,
    /// Each task's last model call to end.
    last_turn: OrdMap<TaskId, ModelCallId>,
    /// Tasks told they are lingering ([`Prompt::Lingering`]).
    lingered: OrdSet<TaskId>,
    /// The last model call to report the quota.
    quota: Option<ModelCallId>,
}

/// What a path Max moved a task off changed in the world
/// ([`State::left`]): what its next request tells it
/// ([`crate::context::Note::Moved`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Left {
    /// Its tool calls that changed files, directly or through their
    /// background work.
    pub wrote: Vec<CallId>,
    /// Background work started on it that still runs.
    pub running: Vec<CallId>,
    /// Tasks started on it.
    pub started: Vec<TaskId>,
}

impl Left {
    pub fn is_empty(&self) -> bool {
        self.wrote.is_empty() && self.running.is_empty() && self.started.is_empty()
    }
}

/// How a limb runs calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Runs {
    /// The brain, in its own process.
    Brain,
    /// A process of its own, which the brain links to.
    Process,
    /// Nothing: Max, from when he was a limb.
    Nothing,
}

/// Where and when something was recorded. The position orders it against
/// every other fact (was this sent before the current connection?); the
/// time is for people.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    pub seq: Seq,
    pub at: Timestamp,
}

impl Mark {
    pub(crate) fn of(record: &Stated) -> Mark {
        Mark {
            seq: record.seq,
            at: record.at,
        }
    }
}

/// A call and where it is in its life.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CallRecord {
    /// As it was made, with what an agent's call [expects](Call::expects)
    /// filled in here until it settles.
    pub call: Call,
    /// The limb that runs it: its caller's, or for an agent, its task's
    /// binding's route for the tool. `None` when the binding has no such
    /// tool, which the brain answers as a failed call
    /// ([`Todo::Unroutable`]).
    pub limb: Option<LimbId>,
    pub made: Mark,
    /// Who it is for now: its caller's, until it is passed on.
    pub owner: Owner,
    /// Each time it was passed up the tree, oldest first.
    pub passed: Vec<Handed>,
    /// Its owner no longer wants it ([`CallEvent::Abandon`]).
    pub abandoned: bool,
    /// When its round stopped waiting on it ([`CallEvent::Backgrounded`]).
    pub backgrounded: Option<Mark>,
    /// What it waits on, for a call to `wait` ([`CallEvent::Waits`]).
    pub waits: Option<Wait>,
    pub dispatched: Option<Dispatch>,
    /// When its limb was last asked to stop it, and by when.
    pub stopping: Option<CallStop>,
    pub settled: Option<Settlement>,
    /// The real outcome of a call first settled as unknown.
    pub late: Option<Settlement>,
    /// For a call to [`RUN`]: what its program reaches, of the context the
    /// call was made in, wherever its task's head has gone since.
    pub routes: Option<Binding>,
    /// The calls its program has made, in the order it asked for them.
    pub calls: Vec<CallId>,
}

/// One hand-off of a background call ([`CallEvent::Passed`]): the task that
/// owned it, who owns it since, and the passer's reason, which the receiver
/// is shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Handed {
    pub by: TaskId,
    pub to: Owner,
    pub why: String,
    pub at: Mark,
}

impl CallRecord {
    /// The outcome a context is shown: the real one, if it arrived late.
    pub fn outcome(&self) -> Option<&CallOutcome> {
        self.late
            .as_ref()
            .or(self.settled.as_ref())
            .map(|s| &s.outcome)
    }

    /// The record that moved it to the background, the same for every call
    /// moved with it.
    fn moved_at(&self) -> Option<u64> {
        self.backgrounded.map(|m| m.seq.n)
    }
}

/// A call's stop under way ([`CallEvent::Stopping`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallStop {
    /// When its limb was last asked.
    pub asked: Mark,
    /// When it must be gone: the earliest deadline it has been given.
    pub deadline: Timestamp,
}

/// A call's sends to its limb.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dispatch {
    /// The first send: since when it has been running.
    pub first: Mark,
    /// The latest dispatch.
    pub last: Mark,
    /// The replica (the limb's instance) it was first sent to; `None` for a
    /// limb the brain runs. A later instance with no record of it knows its
    /// state was lost since ([`LimbRow::Call`]).
    pub first_to: Option<ReplicaId>,
}

/// How a call ended, and when.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settlement {
    pub outcome: CallOutcome,
    pub at: Mark,
}

/// A request and what came of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelCallRecord {
    pub call: ModelCall,
    pub sent: Mark,
    pub first_byte: Option<Mark>,
    pub ended: Option<Ended>,
    /// When the provider last read its prefix again to keep it cached
    /// ([`ModelCallEvent::Refreshed`]).
    pub refreshed: Option<Mark>,
    /// The entry its response is, for a request that responded.
    pub response: Option<EntryId>,
    /// The calls of its response's tool uses, in order.
    pub calls: Vec<CallId>,
}

/// How a request ended, and when.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ended {
    pub at: Mark,
    pub ending: Ending,
    pub usage: Option<Usage>,
    pub quota: Option<Quota>,
}

/// A delivery, when, and by whom.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Delivered {
    pub delivery: Delivery,
    pub at: Mark,
    pub by: Author,
    /// What Max had seen when he wrote it, for his words.
    pub seen: Option<Time>,
}

/// A limb's description, and when it said it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Described {
    pub description: Description,
    pub at: Mark,
}

/// What a limb last found in a working directory, and when it said it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Readied {
    pub prepared: Prepared,
    pub at: Mark,
}

/// A resource's current version, who moved it there, and what its owner
/// said a context should be shown.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Current {
    pub version: Version,
    pub by: Option<CallId>,
    pub content: Option<ValueId>,
    /// Whether the change was news ([`Change::wakes`]).
    pub wakes: bool,
    pub at: Mark,
}

/// The brain's connection to a limb, as last recorded.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reached {
    pub reach: Reach,
    pub at: Mark,
}

/// Something a task's context embodies that has moved since, and that it
/// has not been told of: one line of its next request's notice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stale {
    pub resource: ResourceKey,
    pub has: Version,
    pub now: Version,
    /// The call that moved it, whose caller the notice names.
    pub by: Option<CallId>,
    /// What its limb said to show rather than announce.
    pub content: Option<ValueId>,
    /// Whether it is news, which wakes the task ([`Change::wakes`]).
    pub wakes: bool,
}

/// Why every ready task on the account waits: not any task's failure, so
/// it never counts towards giving up on one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// The subscription's limit, until it resets ([`Ending::Limited`]) or
    /// a reading shows it reset early ([`Fact::LimitLifted`]).
    Limited { until: Timestamp },
    /// No claude.ai login since `since`, found by a request
    /// ([`Ending::SignedOut`]) or at a launch ([`Fact::SignedOut`]): until
    /// Max signs in, which has no time of its own.
    SignedOut { since: Timestamp },
    /// Max's cap ([`Cap`]): the newest reading of the plan's usage is at or
    /// over it, until that window resets ([`State::capped`]).
    Capped { until: Timestamp },
}

/// What a task is waiting on, and since when: the throbber, and the answer
/// to "why is nothing happening?".
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Waiting {
    /// On its limbs, before its first root, or one in a directory it moves
    /// to: the limbs hosting its tool sets that have not connected and
    /// described themselves (a process starting), and the limb of that
    /// directory while it is not ready, or the calls that may make it still
    /// run. Empty when they all are, and the brain is rooting it. Each says
    /// why its last process failed, or why its directory could not be made
    /// ([`Reach::Failed`], [`Prepared::Failed`]): Max sees why it is stuck,
    /// and can stop it.
    Starting {
        limbs: Vec<(LimbId, Option<String>)>,
        since: Timestamp,
    },
    /// On the brain's own work between asynchronous calls: dispatching a
    /// response's calls.
    Brain {
        since: Timestamp,
    },
    /// Paused by Max, on itself or an ancestor ([`State::pause`]), between
    /// steps of its loop: nothing new of its own starts until he resumes it.
    Paused {
        since: Timestamp,
    },
    /// Stopped by Max ([`Phase::Stopped`]): it waits for his next act on
    /// its loop, and nothing else moves it.
    Stopped {
        since: Timestamp,
    },
    /// Ready: its next request is the brain's to build and send, at once
    /// unless the account holds every task ([`State::hold`]). Which of
    /// the two it is changes with time alone, as a limit or a cap lifts,
    /// so it is left to whoever reads the clock.
    Ready {
        since: Timestamp,
    },
    /// On the model: sent at `since`, streaming once its first byte came.
    Model {
        call: ModelCallId,
        since: Timestamp,
        streaming: bool,
    },
    /// On its round's calls: tools, its children (a spawn), attachments. A
    /// face shows a call whose limb is unreached as waiting on reconnect,
    /// and Max's words to it move what it waits on to the background
    /// ([`Todo::Background`]).
    Calls {
        calls: Vec<CallId>,
        since: Timestamp,
    },
    /// Facing Max, since `since`: its user-facing turn ended or he
    /// interrupted, and the move is his. Whatever it wants from him (a
    /// question, a report, a choice to make) is in its last message; there
    /// is no separate question. `background` is the work it owns that is
    /// still running, which wakes it too ([`Phase::AwaitingMax`]), so a
    /// face shows it beside his move.
    Max {
        background: Vec<CallId>,
        since: Timestamp,
    },
    /// On a change to what it embodies, or the background work it started.
    Listening {
        background: Vec<CallId>,
        since: Timestamp,
    },
    Done {
        since: Timestamp,
    },
}

/// How long, in milliseconds, Max's words wait for a task's round to end
/// by itself, and each call of it has had since it was made, before it
/// moves to the background ([`Todo::Background`]): a quick call answers
/// them in its own time, even one made after they came.
pub const HEARD_AFTER: u64 = 3_000;

/// One thing the brain should do now. The whole of its loop: act on each,
/// commit what happened, repeat. Each item stays in the list until the fact
/// that does it is committed, so a restart needs nothing else, and an item
/// an earlier one made moot is refused by the brain rather than checked
/// again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Todo {
    /// Connect to this limb, starting its process if need be: it hosts a
    /// live task's tool sets or working directory, or a call to it is
    /// unsettled, and it is not connected. A limb from before limbs were
    /// per machine is needed only while a call to it is unsettled. A limb
    /// nobody needs is never on the list, so its process can be let go.
    Connect(LimbId),
    /// The task is starting, every limb hosting its tool sets has connected
    /// and described itself, and its working directory is ready: render its
    /// first root from their descriptions and commit [`Move::Root`].
    Root(TaskId),
    /// Build and send the task's next request, rendering every pending
    /// input that the policy includes (every result, always). If its last
    /// turn stopped short ([`Stop`]), the policy decides how to go on.
    Send(TaskId),
    /// The directory an agent another agent started works in cannot be made,
    /// for this reason: fail it, so its owner hears why. One Max started
    /// waits ([`Waiting::Starting`]).
    Unmade(TaskId, String),
    /// A request an earlier brain sent and never saw end: end it as
    /// [`Ending::Lost`], after which its task sends again.
    Lost(ModelCallId),
    /// Dispatch the call: one to a limb on a machine becomes a row of its
    /// limb's view ([`State::limb_rows`]), which the limb holds across
    /// reconnections, so it is dispatched once; for one to the brain, run
    /// it and commit its effects with the dispatch, or for one that only
    /// reads (Max's), commit the dispatch and run it off the brain's
    /// thread.
    Dispatch(CallId),
    /// The call's tool is not in its task's binding: settle it as failed,
    /// saying so.
    Unroutable(CallId),
    /// Stop the call. If it was dispatched and its limb is connected, commit
    /// [`CallEvent::Stopping`], with time to stop gracefully before
    /// [`State::stop_by`] where its readers have a deadline; its row in the
    /// limb's view shows the deadline. If its limb is unreached, settle it as
    /// unknown, so a dead limb never holds a task (its real outcome is still
    /// taken if it comes back); if it was never dispatched, settle it as
    /// interrupted. Due again when a reader's deadline comes before the
    /// call's.
    Interrupt(CallId),
    /// Cut the request: its task is abandoned or interrupted, or the
    /// brain's shutdown deadline has come.
    Cut(ModelCallId),
    /// Abandon a member of a scope whose owner is being abandoned: with less
    /// time than the owner has, and again whenever the owner's deadline
    /// comes sooner than the member's.
    Abandon(TaskId),
    /// An abandoned task has nothing of its own left running: deliver
    /// [`Prompt::Tidy`], asking for its tidy-up turn.
    Tidy(TaskId),
    /// An abandoned task's deadline has come: commit [`TaskEvent::Expired`].
    Expire(TaskId),
    /// The account waits for a sign-in ([`Hold::SignedOut`]): if the
    /// harness has a login now, commit [`Fact::SignedIn`]. Due until then.
    SignIn,
    /// A call the brain runs, which ends on something else, is due to
    /// settle: a spawn every member of whose scope is done, with their
    /// outcomes; or a wait ([`CallEvent::Waits`]) whose calls have settled
    /// as it asks, or that words (Max's, one of his acts, a message) or a
    /// member waiting to hear from its task end first, saying what still
    /// runs, or its task's stopping ends, as interrupted.
    Settle(CallId),
    /// Move these calls of the task's round to the background, in one
    /// batch ([`CallEvent::Backgrounded`]): every call still outstanding
    /// the words' grace after both it was made and words reached the task
    /// ([`State::backgrounds`]), a spawn with a member waiting to hear from
    /// it, or the spawns of a round Max interrupted.
    Background(TaskId, Vec<CallId>),
    /// An autonomous task ended its turn with background work running and
    /// has not been told what that means: deliver [`Prompt::Lingering`].
    Linger(TaskId),
    /// A task wearing a look of its own has none yet: give it
    /// [`State::look_for`]'s ([`TaskEvent::Looked`]). Listed for each live
    /// task's wearer, and for the top of its area first.
    Look(TaskId),
}

impl State {
    /// Store a task's new state, and whether it is still open.
    fn put(&mut self, task: Task) {
        if let Some(old) = self.tasks.get(&task.id)
            && let Some(drain @ (Draining::ToMax | Draining::Stopping | Draining::Interrupting)) =
                old.drain()
            && task.drain().is_none()
            && let Some(head) = task.head()
        {
            self.open.interrupted.insert(head, drain.clone());
        }
        if task.is_done() {
            self.open.tasks.remove(&task.id);
        } else {
            self.open.tasks.insert(task.id);
        }
        self.tasks.insert(task.id, task);
    }

    /// The tasks not done.
    fn live(&self) -> impl Iterator<Item = &Task> {
        self.open.tasks.iter().filter_map(|id| self.tasks.get(id))
    }

    /// Fold one record of the brain's, or refuse it: who stated it, from
    /// the replica it came from; the values its facts name, each carried with
    /// it or by a kept record; then each fact, in order. On a refusal this
    /// state may be part way through the record, and the decider drops it.
    pub(crate) fn fold(&mut self, folding: Folding<'_, Harness>) -> Result<(), Refusal> {
        let Folding {
            here,
            clock,
            at,
            said_clock,
            said,
        } = folding;
        let refuse = |fact: usize, why| Refusal {
            fact: fact as u32,
            why,
        };
        let mut seen = None;
        for (i, fact) in said.facts.iter().enumerate() {
            if let Fact::Seen(time) = fact {
                // A view of this brain, as of a time it has written.
                if seen.is_some() || time.replica != here.replica || time.n >= here.n {
                    return Err(refuse(i, Rejected::Author));
                }
                seen = Some(*time);
            }
        }
        let by = self
            .author(here.replica, at.replica)
            .ok_or(refuse(0, Rejected::Author))?;
        let given: BTreeMap<ValueId, usize> =
            said.values.iter().map(|v| (v.id(), v.len())).collect();
        for (i, fact) in said.facts.iter().enumerate() {
            for value in fact.values() {
                match given.get(&value) {
                    Some(len) if *len > Bytes::LIMIT => {
                        return Err(refuse(i, Rejected::TooLarge(value)));
                    }
                    Some(_) => {}
                    None if self.kept_values.contains(&value) => {}
                    None => return Err(refuse(i, Rejected::Missing(value))),
                }
            }
        }
        for (i, fact) in said.facts.iter().enumerate() {
            let stated = Stated {
                seq: Seq {
                    n: here.n,
                    i: i as u32,
                },
                at: clock,
                said_at: said_clock,
                by,
                fact,
                event: at.event(i as u32),
                seen,
                values: &said.values,
            };
            self.apply(&stated).map_err(|why| refuse(i, why))?;
        }
        if Harness::durability(at, said) == Durability::Kept {
            self.kept_values.extend(given.into_keys());
        }
        Ok(())
    }

    /// Admit a face's new record, or refuse it, before it folds: the rules
    /// that hold when Max asks, not on every later fold, so a record
    /// accepted under older rules folds as it did. Max continues what
    /// faced him; an autonomous task's result went to its owner, which
    /// alone continues it. A reader's fact comes from the limb that holds
    /// its source's grant ([`crate::outside::Sight`]).
    pub(crate) fn admit(&self, folding: Folding<'_, Harness>) -> Result<(), Refusal> {
        // Only what is already held reads leniently: a record arriving now
        // in a word this build lacks is refused, not kept as nothing.
        if let Some(i) = (folding.said.facts.iter()).position(|f| matches!(f, Fact::Unknown(_))) {
            return Err(Refusal {
                fact: i as u32,
                why: Rejected::Unknown,
            });
        }
        let by = self.author(folding.here.replica, folding.at.replica);
        for (i, fact) in folding.said.facts.iter().enumerate() {
            if let Some(source) = reading::source(fact)
                && (self.writer(source))
                    .is_none_or(|w| !matches!(by, Some(Author::Limb(l)) if l == w))
            {
                return Err(Refusal {
                    fact: i as u32,
                    why: Rejected::Author,
                });
            }
        }
        for (i, fact) in folding.said.facts.iter().enumerate() {
            let Fact::Task(_, TaskEvent::Created(created)) = fact else {
                continue;
            };
            if let (None, Origin::Resume { from }) = (created.by, &created.origin)
                && (self.tasks.get(from)).is_some_and(|t| t.is_done() && t.mode == Mode::Autonomous)
            {
                return Err(Refusal {
                    fact: i as u32,
                    why: Rejected::NotMax,
                });
            }
        }
        Ok(())
    }

    /// Fold a record the brain refused, as refused: a draft edit that raced
    /// another face's becomes a draft of its own, named by its event, with
    /// its words, beside the one it raced.
    pub(crate) fn refused(&mut self, folding: Folding<'_, Harness>, why: &Refusal) {
        let Folding {
            at, said, clock, ..
        } = folding;
        if let Some(fact) = said.facts.get(why.fact as usize) {
            self.refused_outside(clock, fact, &why.why);
        }
        let Some(Fact::Draft(from, DraftEvent::Text(text))) = said.facts.get(why.fact as usize)
        else {
            return;
        };
        let (Rejected::Concurrent, Some(raced)) = (&why.why, self.drafts.get(from)) else {
            return;
        };
        let id = DeliveryId(at.event(why.fact));
        let draft = Draft {
            id,
            session: raced.session,
            at: raced.at,
            text: Some(*text),
            typed: None,
            sent: None,
            held: None,
            discarded: false,
            from: Some(*from),
        };
        self.drafts.insert(id, draft);
        // The refused record is kept for good, and its words with it.
        self.kept_values
            .extend(said.values.iter().map(Bytes::id).filter(|v| v == text));
    }

    /// A brain began deciding at `mark`.
    fn launched(&mut self, mark: Mark, launched: Launched) {
        self.launch = Some((mark, launched));
        self.shutdown = None;
        // A connection belongs to the brain that made it.
        self.reach.clear();
        self.regrant();
    }

    /// Who speaks from `from` to the brain at `here`: the brain itself, the
    /// limb the brain last connected as that replica, or Max at a face.
    fn author(&self, here: ReplicaId, from: ReplicaId) -> Option<Author> {
        if from == here {
            return Some(Author::Brain);
        }
        let limb = self.reach.iter().find_map(|(limb, reached)| {
            matches!(reached.reach, Reach::Connected { instance, .. } if instance == from)
                .then_some(*limb)
        });
        match limb {
            Some(limb) => Some(Author::Limb(limb)),
            None => self.faces.contains(&from).then_some(Author::Max),
        }
    }

    /// Max's draft `id`. Never refused for a race: a Send folds as the
    /// delivery it makes, and when the session cannot take his words the
    /// draft keeps them and says why.
    fn fold_draft(
        &mut self,
        id: DeliveryId,
        event: &DraftEvent,
        record: &Stated,
    ) -> Result<(), Rejected> {
        match event {
            DraftEvent::Opened { session, at } => {
                minted(id.0, record)?;
                if self.drafts.contains_key(&id) || self.deliveries.contains_key(&id) {
                    return Err(Rejected::Exists);
                }
                if !self.tasks.contains_key(session) {
                    return Err(Rejected::Unknown);
                }
                let draft = Draft {
                    id,
                    session: *session,
                    at: *at,
                    text: None,
                    typed: None,
                    sent: None,
                    held: None,
                    discarded: false,
                    from: None,
                };
                self.drafts.insert(id, draft);
            }
            DraftEvent::Text(text) => {
                let draft = self.drafts.get_mut(&id).ok_or(Rejected::Unknown)?;
                let face = record.event.at.replica;
                if let Some(typed) = draft.typed
                    && typed.by != face
                    && record.seen.is_none_or(|seen| seen.n < typed.at.seq.n)
                {
                    return Err(Rejected::Concurrent);
                }
                draft.text = Some(*text);
                draft.typed = Some(Typed {
                    by: face,
                    at: Mark::of(record),
                });
                draft.discarded = false;
            }
            DraftEvent::Send { text } => {
                let mut draft = self.drafts.get(&id).ok_or(Rejected::Unknown)?.clone();
                match &draft.sent {
                    Some(sent) if sent.text == *text => {}
                    Some(_) => {
                        let successor = DeliveryId(record.event);
                        let new = Draft {
                            id: successor,
                            session: draft.session,
                            at: draft.at,
                            text: Some(*text),
                            typed: None,
                            sent: None,
                            held: None,
                            discarded: false,
                            from: Some(id),
                        };
                        self.drafts.insert(successor, new);
                    }
                    None => {
                        let delivery = Delivery {
                            id,
                            to: draft.session,
                            content: Content::Words(*text),
                        };
                        let fact = Fact::Delivery(delivery.clone());
                        let as_delivery = Stated {
                            fact: &fact,
                            ..record.clone()
                        };
                        draft.text = Some(*text);
                        draft.typed = Some(Typed {
                            by: record.event.at.replica,
                            at: Mark::of(record),
                        });
                        match self.send_words(draft.at, &delivery, &as_delivery) {
                            Ok(()) => {
                                draft.held = None;
                                draft.sent = Some(Sent {
                                    by: record.event,
                                    text: *text,
                                    at: Mark::of(record),
                                });
                            }
                            Err(why) => draft.held = Some(why),
                        }
                        self.drafts.insert(id, draft);
                    }
                }
            }
            DraftEvent::Discarded => {
                self.drafts.get_mut(&id).ok_or(Rejected::Unknown)?.discarded = true;
            }
        }
        Ok(())
    }

    /// Deliver a draft's words. An edit's (a draft opened at an entry) Send
    /// first moves its session back there, and at the session's start its
    /// words become the mandate rather than a delivery: all of it, or none.
    fn send_words(
        &mut self,
        at: Option<EntryId>,
        delivery: &Delivery,
        record: &Stated,
    ) -> Result<(), Rejected> {
        let Some(to) = at else {
            return self.deliver(delivery, record);
        };
        let session = delivery.to;
        let saved = self.tasks.get(&session).ok_or(Rejected::Unknown)?.clone();
        let event = TaskEvent::Moved(Move::Back { to });
        let fact = Fact::Task(session, event.clone());
        let back = Stated {
            fact: &fact,
            ..record.clone()
        };
        self.task_event(session, &event, &back)?;
        let at_start = saved.context().is_some_and(|c| c.start == to);
        let sent = match (at_start, &delivery.content) {
            (true, Content::Words(words)) => {
                let mut task = self.tasks.get(&session).ok_or(Rejected::Unknown)?.clone();
                task.mandate.text = *words;
                self.put(task);
                self.say(*words, session, record);
                Ok(())
            }
            _ => self.deliver(delivery, record),
        };
        if sent.is_err() {
            self.put(saved);
        }
        sent
    }

    /// Fold one fact, or refuse it. On a refusal this state may be part
    /// way through it.
    pub(crate) fn apply(&mut self, record: &Stated) -> Result<(), Rejected> {
        if !self.authorised(&record.by, record.fact) {
            return Err(Rejected::Author);
        }
        let mark = Mark::of(record);
        match record.fact {
            Fact::Launched(launched) => {
                if let Launch::Relaunched { by: Some(call), .. } = launched.how
                    && !self.calls.contains_key(&call)
                {
                    return Err(Rejected::Unknown);
                }
                self.launched(mark, launched.clone());
            }
            Fact::Shutdown { within } => {
                if self.launch.is_none() {
                    return Err(Rejected::Unknown);
                }
                let deadline = crate::cancel::deadline(record.at, *within);
                self.shutdown = Some(self.shutdown.map_or(deadline, |d| d.min(deadline)));
            }
            Fact::Task(id, TaskEvent::Created(created)) => {
                minted(id.0, record)?;
                self.create(*id, created, record)?
            }
            Fact::Task(id, event) => self.task_event(*id, event, record)?,
            Fact::ModelCall(id, event) => self.fold_model_call(*id, event, record)?,
            Fact::Call(id, event) => self.fold_call(*id, event, record)?,
            Fact::Delivery(delivery) => {
                minted(delivery.id.0, record)?;
                self.deliver(delivery, record)?
            }
            Fact::Change(change) => self.change(change, record)?,
            Fact::Reading(_)
            | Fact::Sweep(_)
            | Fact::Tail(_)
            | Fact::Said(_)
            | Fact::Fix(_)
            | Fact::Redacted(_)
            | Fact::Blind(_)
            | Fact::Person(_)
            | Fact::Attributed(_) => self.fold_outside(record)?,
            Fact::Role(role) => {
                if !self.roles.contains_key(&role.id) {
                    minted(role.id.0, record)?;
                }
                if (self.roles.values()).any(|r| r.id != role.id && r.name == role.name) {
                    return Err(Rejected::Exists);
                }
                self.roles.insert(role.id, role.clone());
            }
            Fact::Limb(Defined::Limb(limb)) => {
                if !self.limbs.contains_key(&limb.id) {
                    minted(limb.id.0, record)?;
                }
                if (self.limbs.values()).any(|l| l.id != limb.id && l.name == limb.name) {
                    return Err(Rejected::Exists);
                }
                if self.legacy.contains_key(&limb.id)
                    || self
                        .limbs
                        .get(&limb.id)
                        .is_some_and(|l| l.host != limb.host)
                {
                    return Err(Rejected::Redefined);
                }
                self.limbs.insert(limb.id, limb.clone());
            }
            Fact::Limb(Defined::Legacy(limb)) => {
                if !self.legacy.contains_key(&limb.id) {
                    minted(limb.id.0, record)?;
                }
                if (self.legacy.values()).any(|l| l.id != limb.id && l.name == limb.name) {
                    return Err(Rejected::Exists);
                }
                if self.limbs.contains_key(&limb.id)
                    || (self.legacy.get(&limb.id)).is_some_and(|l| !l.kind.same(&limb.kind))
                {
                    return Err(Rejected::Redefined);
                }
                self.legacy.insert(limb.id, limb.clone());
            }
            Fact::Described { limb, description } => {
                if self.runs(*limb).ok_or(Rejected::Unknown)? != Runs::Process {
                    return Err(Rejected::NotForTask);
                }
                if self.connected(*limb).is_none() {
                    return Err(Rejected::Unreached);
                }
                self.described.insert(
                    *limb,
                    Described {
                        description: description.clone(),
                        at: mark,
                    },
                );
                self.regrant();
            }
            Fact::Workdir {
                limb,
                dir,
                prepared,
            } => {
                if !self.limbs.get(limb).is_some_and(|l| l.host != Host::Brain) {
                    return Err(Rejected::NotForTask);
                }
                if self.connected(*limb).is_none() {
                    return Err(Rejected::Unreached);
                }
                self.prepared.insert(
                    (*limb, dir.clone()),
                    Readied {
                        prepared: prepared.clone(),
                        at: mark,
                    },
                );
            }
            Fact::Reach { limb, reach } => {
                if self.runs(*limb).ok_or(Rejected::Unknown)? != Runs::Process {
                    return Err(Rejected::NotForTask);
                }
                self.reach.insert(
                    *limb,
                    Reached {
                        reach: reach.clone(),
                        at: mark,
                    },
                );
                self.regrant();
            }
            Fact::Ranking(_) | Fact::Focus(_) => {}
            Fact::Face(replica) => {
                self.faces.insert(*replica);
            }
            Fact::Seen(_) => {}
            Fact::Unknown(_) => self.unknown += 1,
            // Said of a task this brain doesn't hold (a face's rows from
            // another database), it says nothing, and refuses nothing
            // said with it. Said of a task that has since gone on again,
            // it says nothing of how it ends next.
            Fact::Shown(task) => {
                if let Some(t) = self.tasks.get(task) {
                    if matches!(t.life, Life::Done { .. })
                        && self.shown.get(task).is_none_or(|at| *at < t.since)
                    {
                        self.shown.insert(*task, record.at);
                    }
                    self.showing.get_or_insert(record.at);
                }
            }
            // A sign-in may be another account, whose limit is its own: if
            // it is limited too, its first refused request says so again.
            Fact::SignedIn => {
                self.signed_out = None;
                self.limited_until = None;
            }
            Fact::SignedOut => {
                self.signed_out.get_or_insert(record.at);
            }
            // The reset made the last response's reading of the plan's
            // usage stale: kept, it would hold every task at Max's cap
            // until the window's old reset.
            Fact::LimitLifted => {
                self.limited_until = None;
                self.open.quota = None;
            }
            Fact::Draft(id, event) => self.fold_draft(*id, event, record)?,
            Fact::Page(task, event) => {
                if !self.tasks.contains_key(task) {
                    return Err(Rejected::Unknown);
                }
                let mut page = (self.pages.get(task).cloned()).unwrap_or_else(|| Page::new(*task));
                page.apply(event, record.at).ok_or(Rejected::NotForTask)?;
                self.pages.insert(*task, page);
            }
            Fact::Feedback(id, event) => {
                let events = match event {
                    FeedbackEvent::Given(_) => {
                        if self.feedback.contains_key(id) {
                            return Err(Rejected::Exists);
                        }
                        minted(id.0, record)?;
                        Vec::new()
                    }
                    _ => self.feedback.get(id).cloned().ok_or(Rejected::Unknown)?,
                };
                self.feedback
                    .insert(*id, [events, vec![event.clone()]].concat());
            }
        }
        self.last = Some(record.seq);
        Ok(())
    }

    /// Whether `by` may state `fact`.
    ///
    /// The brain states what it decides and observes, but never Max's words,
    /// his marking a task done, his stop, a task no
    /// agent's call created (but, in records from before his words reached
    /// a waiting task, the aside his unread words opened), a limb's
    /// description or what it found in a
    /// directory, how a call a limb was sent ended, or a change to a
    /// resource it does not own (its own resources, such as the role files
    /// its `roles` set reads, are its to state). A limb states only its own
    /// description, what it found in its own directories, how its own
    /// dispatched calls ended and how its own resources changed. Max states
    /// his words, his calls, his controls over the tree, the tasks of his
    /// own scope, his presence, and the
    /// definitions of roles and limbs; never what a model or a limb did.
    fn authorised(&self, by: &Author, fact: &Fact) -> bool {
        // Who may say it is the later build's rule, which this one lacks.
        if let Fact::Unknown(_) = fact {
            return true;
        }
        let brains = |limb: LimbId| self.runs(limb) == Some(Runs::Brain);
        if let Fact::Reading(_)
        | Fact::Sweep(_)
        | Fact::Tail(_)
        | Fact::Said(_)
        | Fact::Fix(_)
        | Fact::Redacted(_)
        | Fact::Blind(_)
        | Fact::Person(_)
        | Fact::Attributed(_) = fact
        {
            return self.authorised_outside(by, fact);
        }
        match by {
            Author::Brain => match fact {
                Fact::Delivery(Delivery {
                    content: Content::Words(_) | Content::Prompt(Prompt::Done),
                    ..
                })
                // An abandon on his say-so carries his words, which the fold
                // checks; one without them is his own act.
                | Fact::Task(
                    _,
                    TaskEvent::Drain(
                        Drain::Stop
                        | Drain::Interrupt
                        | Drain::Abandon {
                            by: Abandoner::Max,
                            said: None,
                            ..
                        },
                    )
                    | TaskEvent::Unsent(_),
                )
                | Fact::Focus(_)
                | Fact::Seen(_)
                | Fact::Shown(_)
                | Fact::Draft(..)
                | Fact::Described { .. }
                | Fact::Workdir { .. } => false,
                Fact::Task(_, TaskEvent::Created(created)) => {
                    created.by.is_some() || self.carries_words(created)
                }
                Fact::Call(_, CallEvent::Made(call)) => !matches!(call.caller, Caller::Max { .. }),
                Fact::Call(id, CallEvent::Settled(outcome)) => {
                    self.calls.get(id).is_some_and(|c| {
                        let Some(limb) = c.limb else {
                            return c.dispatched.is_none();
                        };
                        match self.runs(limb) {
                            None => c.dispatched.is_none(),
                            // Nothing else can settle it: the brain withdraws it.
                            Some(Runs::Brain | Runs::Nothing) => true,
                            // A process's outcome is its own, unless it was never
                            // sent, or the brain gives up on it while the limb is
                            // unreached; the limb's real outcome is still taken
                            // when it reconnects.
                            Some(Runs::Process) => {
                                c.dispatched.is_none()
                                    || (c.settled.is_none()
                                        && *outcome == CallOutcome::Unknown
                                        && self.connected(limb).is_none())
                            }
                        }
                    })
                }
                Fact::Change(change) => change.resource.limb().is_some_and(brains),
                _ => true,
            },
            Author::Limb(limb) => match fact {
                Fact::Call(id, CallEvent::Settled(_)) => self
                    .calls
                    .get(id)
                    .is_some_and(|c| c.limb == Some(*limb) && c.dispatched.is_some()),
                Fact::Change(change) => {
                    change.resource.limb() == Some(*limb)
                        && change.by.is_none_or(|call| {
                            self.calls.get(&call).is_some_and(|c| c.limb == Some(*limb))
                        })
                }
                Fact::Described { limb: of, .. } | Fact::Workdir { limb: of, .. } => of == limb,
                // A limb from before that held role definitions stated the
                // roles read from them.
                Fact::Role(role) => role
                    .source
                    .as_ref()
                    .is_some_and(|s| s.resource.limb() == Some(*limb)),
                _ => false,
            },
            Author::Max => match fact {
                Fact::Task(_, event) => match event {
                    TaskEvent::Created(created) => {
                        created.by.is_none()
                            && (created.scope == Scope::Max
                                || matches!(created.origin, Origin::Aside { .. }))
                    }
                    TaskEvent::Drain(drain) => matches!(
                        drain,
                        Drain::ToMax { .. }
                            | Drain::Stop
                            | Drain::Interrupt
                            | Drain::Abandon {
                                by: Abandoner::Max,
                                said: None,
                                ..
                            }
                    ),
                    // His words make a done; his agent marks it.
                    TaskEvent::Close { .. } => false,
                    TaskEvent::Unsent(_) => true,
                    TaskEvent::Expired => false,
                    TaskEvent::Moved(movement) => matches!(movement, Move::Back { .. }),
                    TaskEvent::Described {} | TaskEvent::Looked(_) | TaskEvent::Moving(_) => false,
                    TaskEvent::ModeSet(_)
                    | TaskEvent::Renamed(_)
                    | TaskEvent::Tuned(_)
                    | TaskEvent::Pause(_) => true,
                },
                Fact::Delivery(delivery) => matches!(
                    delivery.content,
                    Content::Words(_) | Content::Prompt(Prompt::Done)
                ),
                Fact::Call(_, CallEvent::Made(call)) => {
                    matches!(call.caller, Caller::Max { .. })
                }
                Fact::Call(_, CallEvent::Abandon | CallEvent::Backgrounded) => true,
                Fact::Focus(_) | Fact::Seen(_) | Fact::Shown(_) | Fact::Draft(..) => true,
                Fact::Page(..) | Fact::Feedback(..) => false,
                Fact::Role(_) | Fact::Limb(_) | Fact::Ranking(_) | Fact::Unknown(_) => true,
                Fact::Launched(_)
                | Fact::Shutdown { .. }
                | Fact::SignedIn
                | Fact::SignedOut
                | Fact::LimitLifted
                | Fact::ModelCall(..)
                | Fact::Call(..)
                | Fact::Change(_)
                | Fact::Described { .. }
                | Fact::Workdir { .. }
                | Fact::Reach { .. }
                | Fact::Face(_) => false,
                Fact::Reading(_)
                | Fact::Sweep(_)
                | Fact::Tail(_)
                | Fact::Said(_)
                | Fact::Fix(_)
                | Fact::Redacted(_)
                | Fact::Blind(_)
                | Fact::Person(_)
                | Fact::Attributed(_) => unreachable!("decided above"),
            },
        }
    }

    /// Max said `words` to `to` first-hand, in the fact `record`: a saying
    /// at its time, which `to` has heard.
    fn say(&mut self, words: ValueId, to: TaskId, record: &Stated) {
        let mark = Mark::of(record);
        if !self.said.contains_key(&words) {
            self.said.insert(words, mark.at);
        }
        self.spoke(words, to, mark, record.event);
        self.hear(to, words);
    }

    /// `to` has heard Max's `words`, carried to it by something other than
    /// his saying them: a quote, a scope's result. No saying of its own.
    fn hear(&mut self, to: TaskId, words: ValueId) {
        self.heard.entry(to).or_default().insert(words);
    }

    fn create(&mut self, id: TaskId, created: &Created, record: &Stated) -> Result<(), Rejected> {
        if self.tasks.contains_key(&id) {
            return Err(Rejected::Exists);
        }
        let creator = match created.by {
            Some(by) => Some(self.creator(by, created)?),
            None => None,
        };
        // A stopping task starts nothing.
        if creator.is_some_and(|c| ends(self.tasks.get(&c).and_then(Task::drain))) {
            return Err(Rejected::Draining);
        }
        match &created.origin {
            Origin::Fresh {
                role,
                workdir,
                places,
            } => self.check_workdir(*role, workdir.as_ref(), places)?,
            Origin::Aside { from } => self.check_aside(*from, created)?,
            Origin::Fork { .. } | Origin::Resume { .. } => {}
        }
        for quote in &created.mandate.quotes {
            let heard = match creator {
                Some(creator) => self.heard(creator, *quote),
                None => self.said(*quote).is_some(),
            };
            if !heard {
                return Err(Rejected::Unheard);
            }
        }
        let mark = Mark::of(record);
        let mut task = Task::new(id, created, mark, self)?;
        // The aside his unread words opened, in records from before they
        // reached a waiting task, took them all with it: the talk they were
        // for went on there. Words the same as its mandate are its
        // mandate. Any other aside leaves them to its source, which reads
        // them once its scope closes.
        if let Origin::Aside { from } = created.origin
            && self.carries_words(created)
            && let Some(source) = self.tasks.get(&from)
        {
            let unread = self.unread_words(source);
            let mut source = source.clone();
            (source.pending).retain(|p| !unread.iter().any(|(d, _)| *p == Input::Delivery(*d)));
            self.put(source);
            (task.pending).extend(
                (unread.into_iter())
                    .filter(|(_, words)| *words != created.mandate.text)
                    .map(|(d, _)| Input::Delivery(d)),
            );
        }
        // What its context holds, it has heard.
        if let Origin::Fork { from } | Origin::Resume { from } | Origin::Aside { from } =
            created.origin
            && let Some(heard) = self.heard.get(&from).cloned()
        {
            self.heard.insert(id, heard);
        }
        if creator.is_none() {
            // A mandate Max gives is his words.
            self.say(created.mandate.text, id, record);
        }
        for quote in &created.mandate.quotes {
            self.heard.entry(id).or_default().insert(*quote);
        }
        self.open.scopes.entry(task.scope).or_default().push(id);
        self.leg_start(&task, creator, record.at);
        if let Some(workdir) = self.workdir(&task) {
            self.forget(&workdir);
        }
        self.put(task);
        Ok(())
    }

    /// Before a task asks for `workdir`: if its limb is not asked for the
    /// directory now, it has forgotten it, and makes it ready afresh for the
    /// task, so what it found there before is stale.
    fn forget(&mut self, workdir: &Workdir) {
        if !self.workdirs(workdir.limb).contains_key(&workdir.dir) {
            self.prepared.remove(&(workdir.limb, workdir.dir.clone()));
        }
    }

    /// The task whose meta call `by` creates a task, if that call may: it
    /// is still running, it is an agent's call to the brain, the new task
    /// joins the scope the call opens (or, in records from before, the
    /// caller's own: [`crate::task::ADD_SIBLING`]), and it is a fork of the
    /// caller, a resume of a task the caller owned, or fresh in a role the
    /// caller's own role starts. It is user-facing only as a chat that a
    /// task facing Max opens in the background, and never standing.
    fn creator(&self, by: CallId, created: &Created) -> Result<TaskId, Rejected> {
        let call = self.calls.get(&by).ok_or(Rejected::Unknown)?;
        if call.settled.is_some() {
            return Err(Rejected::Finished);
        }
        let meta = match call.limb {
            Some(limb) => match self.legacy.get(&limb) {
                Some(old) => old.kind == LimbKind::Meta,
                None => self.runs(limb) == Some(Runs::Brain),
            },
            None => false,
        };
        let Owner::Task(caller) = call.call.caller.owner() else {
            return Err(Rejected::CannotStart);
        };
        if !meta {
            return Err(Rejected::CannotStart);
        }
        let task = self.tasks.get(&caller).ok_or(Rejected::Unknown)?;
        let scope = match call.call.tool.as_str() {
            crate::task::ADD_SIBLING if task.scope != Scope::Max => task.scope,
            _ => Scope::Spawn(by),
        };
        if created.scope != scope {
            return Err(Rejected::WrongScope);
        }
        let origin = match &created.origin {
            Origin::Fresh { role, .. } => {
                (self.roles.get(&task.role)).is_some_and(|r| r.starts.contains(role))
            }
            Origin::Fork { from } => *from == caller,
            Origin::Resume { from } => self.owner(*from) == Some(caller),
            Origin::Aside { .. } => false,
        };
        // A chat for Max is a fresh agent that one facing him opens, as
        // background work of its own, and nothing else an agent starts is.
        let old = call.call.tool == crate::task::OPEN_CHAT;
        let chat = (old || call.call.tool == crate::task::SPAWN)
            && matches!(call.call.caller, Caller::Background { .. })
            && matches!(created.origin, Origin::Fresh { .. })
            && self.faces_max(caller);
        let mode = match created.mode {
            Mode::Autonomous => !old,
            Mode::UserFacing => chat,
            Mode::Standing => false,
        };
        if !origin || !mode {
            return Err(Rejected::CannotStart);
        }
        Ok(caller)
    }

    /// An aside joins the scope its source's round waits on while members
    /// of it still run, and is a chat with Max.
    fn check_aside(&self, from: TaskId, created: &Created) -> Result<(), Rejected> {
        let source = self.tasks.get(&from).ok_or(Rejected::Unknown)?;
        let waits = match (created.scope, source.phase()) {
            (Scope::Spawn(call), Some(Phase::Acting(step))) => {
                step.outstanding.contains(&call)
                    && self.members(created.scope).any(|m| !m.is_done())
            }
            _ => false,
        };
        if !waits {
            return Err(Rejected::WrongScope);
        }
        if created.mode != Mode::UserFacing {
            return Err(Rejected::CannotStart);
        }
        Ok(())
    }

    /// A fresh task has a working directory, on a limb on a machine,
    /// exactly when its role works in one. One from before limbs were per
    /// machine, with places, was checked when it was stated.
    fn check_workdir(
        &self,
        role: RoleId,
        workdir: Option<&Workdir>,
        places: &BTreeMap<String, LimbId>,
    ) -> Result<(), Rejected> {
        let role = self.roles.get(&role).ok_or(Rejected::Unknown)?;
        if !places.is_empty() {
            return match workdir {
                None => Ok(()),
                Some(_) => Err(Rejected::Unplaced(Vec::new())),
            };
        }
        match (role.works_in_a_directory(), workdir) {
            (true, None) => Err(Rejected::Unplaced(vec![crate::limb::WORKSPACE.to_owned()])),
            (false, Some(_)) => Err(Rejected::Unplaced(Vec::new())),
            (true, Some(workdir)) => match self.limbs.get(&workdir.limb) {
                Some(limb) if limb.host != Host::Brain => Ok(()),
                Some(_) => Err(Rejected::NotForTask),
                None => Err(Rejected::Unknown),
            },
            (false, None) => Ok(()),
        }
    }

    /// Whether `limb`'s current description offers `tool` to Max (`to_max`)
    /// or to agents, in one of `sets`, or in any set when `sets` is `None`.
    fn offered(&self, limb: LimbId, tool: &str, to_max: bool, sets: Option<&[&str]>) -> bool {
        self.described.get(&limb).is_some_and(|d| {
            (d.description.sets.iter())
                .filter(|s| sets.is_none_or(|sets| sets.contains(&s.name.as_str())))
                .flat_map(|s| &s.tools)
                .any(|t| {
                    t.name == tool
                        && match t.audience {
                            Audience::Agent => !to_max,
                            Audience::Max => to_max,
                            Audience::Both => true,
                        }
                })
        })
    }

    /// A task's new root must route only to the limbs hosting its tool
    /// sets, only tools those sets offer agents, each tool once, and await
    /// nothing ([`Start::awaits`]). A route to a limb from before limbs were per machine is in a record of then, checked when
    /// it was stated.
    fn check_start(&self, task: &Task, start: &Start) -> Result<(), Rejected> {
        let hosts = self.sets_of(task);
        let mut tools = BTreeSet::new();
        for route in &start.binding.routes {
            if !tools.insert(route.tool.as_str()) {
                return Err(Rejected::Ambiguous);
            }
            if self.legacy.contains_key(&route.limb) {
                continue;
            }
            let sets: Vec<&str> = (hosts.iter())
                .filter(|(_, limb)| *limb == route.limb)
                .map(|(set, _)| set.as_str())
                .collect();
            if sets.is_empty() {
                return Err(Rejected::WrongEnvironment);
            }
            let brain = self.runs(route.limb) == Some(Runs::Brain);
            if !brain && !self.offered(route.limb, &route.tool, false, Some(&sets)) {
                return Err(Rejected::Unoffered);
            }
        }
        match start.awaits.is_empty() {
            true => Ok(()),
            false => Err(Rejected::NotForTask),
        }
    }

    fn task_event(
        &mut self,
        id: TaskId,
        event: &TaskEvent,
        record: &Stated,
    ) -> Result<(), Rejected> {
        let task = self.tasks.get(&id).ok_or(Rejected::Unknown)?;
        let mut root = None;
        let mut compacted = None;
        let mut asks = None;
        match event {
            TaskEvent::Moved(Move::Root(start)) => {
                self.check_start(task, start)?;
                // A first root is where the task was created.
                if start.workdir.is_some() {
                    return Err(Rejected::NotForTask);
                }
                root = Some(&start.root);
            }
            TaskEvent::Moved(Move::Compact(compaction)) => {
                compacted = Some(self.check_compaction(id, task, compaction)?);
                if let Onto::Fresh(start) = &compaction.onto {
                    root = Some(&start.root);
                }
            }
            TaskEvent::Moving(Some(workdir)) => {
                self.check_workdir(task.role, Some(workdir), &BTreeMap::new())?;
                asks = Some(workdir.clone());
            }
            TaskEvent::Moved(Move::Back { to }) => {
                if !self.been_at(task, *to) {
                    return Err(Rejected::Detached);
                }
            }
            TaskEvent::Drain(Drain::Interrupt) => {
                if self.unread_words(task).is_empty() {
                    return Err(Rejected::Read);
                }
            }
            // His words are what ends the work, so the agent names them; an
            // owner's abandon is no one's words.
            TaskEvent::Drain(Drain::Abandon {
                by,
                said: Some(said),
                ..
            }) => {
                if *by != Abandoner::Max {
                    return Err(Rejected::Author);
                }
                if !self.read_words(task, *said) {
                    return Err(Rejected::Unheard);
                }
            }
            TaskEvent::Close { said } => {
                if !self.read_words(task, *said) {
                    return Err(Rejected::Unheard);
                }
                let scopes = task.awaited().map(Scope::Spawn);
                if !task.background.is_empty()
                    || scopes
                        .into_iter()
                        .any(|s| self.members(s).any(|t| !t.is_done()))
                {
                    return Err(Rejected::Busy);
                }
            }
            // Only his own words, and only while no request has read them.
            TaskEvent::Unsent(delivery) => {
                let delivered = self.deliveries.get(delivery).ok_or(Rejected::Unknown)?;
                if delivered.delivery.to != id {
                    return Err(Rejected::NotForTask);
                }
                if !self.unread_words(task).iter().any(|(d, _)| d == delivery) {
                    return Err(match (&delivered.by, &delivered.delivery.content) {
                        (Author::Max, Content::Words(_)) => Rejected::Read,
                        _ => Rejected::Author,
                    });
                }
            }
            TaskEvent::Drain(Drain::ToMax { turn }) => {
                let named = self.model_calls.get(turn).ok_or(Rejected::Unknown)?;
                if named.call.task != id {
                    return Err(Rejected::NotForTask);
                }
                let ended = self.model_calls.values().any(|m| {
                    m.call.task == id
                        && m.sent.seq >= named.sent.seq
                        && matches!(
                            m.ended.as_ref().map(|e| &e.ending),
                            Some(Ending::Responded {
                                stop: Stop::EndTurn,
                                ..
                            })
                        )
                });
                if ended {
                    return Err(Rejected::Finished);
                }
            }
            TaskEvent::Drain(Drain::Abandon {
                by: Abandoner::Owner,
                within,
                ..
            }) => {
                let owner = self.owner(id).and_then(|o| self.tasks.get(&o));
                match owner.and_then(Task::drain) {
                    // Nothing a task owns outlives it.
                    Some(Draining::Abandoning(s)) => {
                        let deadline = crate::cancel::deadline(record.at, *within);
                        if deadline > s.deadline.max(record.at) {
                            return Err(Rejected::Late);
                        }
                    }
                    Some(Draining::Failing(_)) => {}
                    // Its owner stopped the spawn it is a member of.
                    Some(Draining::ToMax | Draining::Stopping | Draining::Interrupting) | None
                        if matches!(task.scope, Scope::Spawn(spawn)
                            if self.stopped(spawn)) => {}
                    Some(Draining::ToMax | Draining::Stopping | Draining::Interrupting) | None => {
                        return Err(Rejected::NotForTask);
                    }
                }
            }
            _ => {}
        }
        let mut task = task.clone();
        task.apply(record, self)?;
        match event {
            TaskEvent::Moved(Move::Root(start)) => self.leg_root(id, start.root.id()),
            TaskEvent::Moved(Move::Back { to }) => self.leg_back(id, *to),
            _ => {}
        }
        if let Some(root) = root {
            self.insert_entry(root.id(), Entry::Root(root.clone()));
        }
        if let Some(workdir) = asks {
            self.forget(&workdir);
        }
        if let Some((carry, kept, report)) = compacted {
            let last = report.as_ref().unwrap_or(&carry).id();
            self.leg_carry(id, carry.id(), kept.from, &kept.renders, last, record.at);
            self.compactions.insert(carry.id(), kept);
            self.insert_entry(carry.id(), carry);
            if let Some(report) = report {
                self.insert_entry(report.id(), report);
            }
        }
        self.put(task);
        Ok(())
    }

    /// A compaction is the task's own: by its own call, onto a checkpoint
    /// of its context or a root it may have, carrying only the outputs of
    /// its own calls, Max's words and its owner's. Its entries, and how the fold keeps it.
    fn check_compaction(
        &self,
        id: TaskId,
        task: &Task,
        compaction: &Compaction,
    ) -> Result<(Entry, Compacted, Option<Entry>), Rejected> {
        let context = task.context().ok_or(Rejected::Starting)?;
        if let Some(call) = compaction.by {
            let made = self.calls.get(&call).ok_or(Rejected::Unknown)?;
            if !matches!(made.call.caller, Caller::Agent { task, .. } if self.resumes(id, task)) {
                return Err(Rejected::NotForTask);
            }
        }
        match &compaction.onto {
            Onto::Checkpoint(at) => {
                if !self.checkpoints(task).any(|c| c == *at) {
                    return Err(Rejected::Detached);
                }
            }
            Onto::Fresh(start) => {
                self.check_start(task, start)?;
                // It moves only where it asked to.
                if start.workdir.is_some() && start.workdir != task.moving {
                    return Err(Rejected::NotForTask);
                }
            }
        }
        for Span { from, .. } in &compaction.renders {
            match from {
                Rendered::Call(call) => {
                    let made = self.calls.get(call).ok_or(Rejected::Unknown)?;
                    let Owner::Task(caller) = made.call.caller.owner() else {
                        return Err(Rejected::NotForTask);
                    };
                    if !self.resumes(id, caller) {
                        return Err(Rejected::NotForTask);
                    }
                }
                Rendered::Note(
                    Note::Compacted | Note::Kept { .. } | Note::Mandate | Note::Brief,
                ) => {}
                // Its own call still running in the background, answered
                // by the note as before the compaction.
                Rendered::Note(Note::Backgrounded { call })
                    if (self.calls.get(call)).is_some_and(|c| {
                        c.backgrounded.is_some()
                            && matches!(c.call.caller, Caller::Agent { task, .. } if self.resumes(id, task))
                    }) => {}
                // Its owner's message, kept as it was told: to it, or to a
                // task it resumes, which finished before reading it.
                Rendered::Delivery(d)
                    if (self.deliveries.get(d)).is_some_and(|d| {
                        self.resumes(id, d.delivery.to)
                            && self.teller(d).is_some_and(|(_, kin)| kin == Kin::Owner)
                    }) => {}
                Rendered::Delivery(_) | Rendered::Note(_) => return Err(Rejected::NotForTask),
            }
        }
        let kept = Compacted {
            task: id,
            from: context.head,
            by: compaction.by,
            renders: compaction.renders.clone(),
        };
        Ok((compaction.carry_entry(), kept, compaction.report_entry()))
    }

    /// Whether `task` is `of` or resumes it, at any remove: a resume takes
    /// on the results its source had yet to take in, a compaction call's
    /// among them.
    fn resumes(&self, mut task: TaskId, of: TaskId) -> bool {
        loop {
            if task == of {
                return true;
            }
            match self.tasks.get(&task).map(|t| &t.origin) {
                Some(Origin::Resume { from }) => task = *from,
                _ => return false,
            }
        }
    }

    /// The task's latest checkpoint: the last entry on its chain since its
    /// context's start that a compaction keeps, and so where it resumes.
    ///
    /// **Concept.** A checkpoint is an entry worth keeping verbatim: the
    /// head of the context's first request (its mandate, or a fork's), the
    /// head of each request that began a model turn (Max's message, or
    /// whatever woke it), and each compaction's carry. Derived from the tree and the requests, never
    /// stated, so a fork, a move back or a restart needs nothing kept for it.
    /// `None` until the context's first request has been sent.
    pub fn checkpoint(&self, task: &Task) -> Option<EntryId> {
        self.checkpoints(task).next()
    }

    /// Every checkpoint of the task's context since its start, latest first.
    fn checkpoints<'a>(&'a self, task: &Task) -> impl Iterator<Item = EntryId> + 'a {
        let context = task.context().map(|c| (c.start, c.head));
        let start = context.map(|(start, _)| start);
        let chain = std::iter::successors(context.map(|(_, head)| head), move |id| {
            (Some(*id) != start)
                .then(|| self.entries.get(id).and_then(Entry::parent))
                .flatten()
        });
        chain.filter(move |id| {
            self.compactions.contains_key(id)
                || self.request(*id).is_some_and(|request| {
                    Some(request.call.base) == start || self.ended_turn(request.call.base)
                })
        })
    }

    /// The compaction whose carry is `entry`.
    pub fn compacted(&self, entry: EntryId) -> Option<&Compacted> {
        self.compactions.get(&entry)
    }

    /// Whether `call` has compacted its task: moving back to the head it
    /// replaced undoes it, and does not compact again.
    pub fn has_compacted(&self, call: CallId) -> bool {
        self.compactions.values().any(|c| c.by == Some(call))
    }

    /// The entries on `task`'s chain from `head` back to where `stop` first
    /// holds, latest first, each with the entry of that chain it counts as:
    /// itself, or the carry of the task's compaction that replaced the
    /// branch it is on. A carry stands for the branch it replaced, since
    /// the summary was written from it, so the walk goes through that
    /// branch too, back to its checkpoint.
    pub fn path(
        &self,
        task: TaskId,
        head: EntryId,
        stop: &dyn Fn(EntryId) -> bool,
    ) -> Vec<(EntryId, EntryId)> {
        let mut out = Vec::new();
        let mut at = Some(head);
        while let Some(entry) = at.filter(|e| !stop(*e)) {
            out.push((entry, entry));
            at = self.entry(entry).and_then(Entry::parent);
            if let (Some(c), Some(checkpoint)) =
                (self.compactions.get(&entry).filter(|c| c.task == task), at)
                && !matches!(self.entry(checkpoint), Some(Entry::Root(_)))
            {
                let within = |e: EntryId| stop(e) || self.descends(checkpoint, e);
                let branch = self.path(task, c.from, &within);
                out.extend(branch.into_iter().map(|(e, _)| (e, entry)));
            }
        }
        out
    }

    /// What `task` rendered to reach `entry`: the spans of its request that
    /// appended up to it, or of its compaction whose carry it is.
    pub fn rendered(&self, task: TaskId, entry: EntryId) -> Option<&[Span]> {
        match self.compactions.get(&entry) {
            Some(c) => (c.task == task).then_some(c.renders.as_slice()),
            None => self
                .request(entry)
                .filter(|m| m.call.task == task)
                .map(|m| m.call.renders.as_slice()),
        }
    }

    /// How Max ended a turn at `entry`, the head it left, if he stopped or
    /// interrupted it: [`Draining::Stopping`], [`Draining::Interrupting`],
    /// or in records from before [`Draining::ToMax`].
    pub fn interrupted(&self, entry: EntryId) -> Option<&Draining> {
        self.open.interrupted.get(&entry)
    }

    /// Whether a model turn ended at `entry`: a response that ended it, a
    /// compaction's report, or the head an interrupt left.
    fn ended_turn(&self, entry: EntryId) -> bool {
        self.interrupted(entry).is_some() || self.finished_turn(entry)
    }

    /// Whether the agent ended its turn at `entry` with an answer: a
    /// response that ended it, or a compaction's report.
    fn finished_turn(&self, entry: EntryId) -> bool {
        self.reported(entry)
            || self.response(entry).is_some_and(|m| {
                matches!(
                    &m.ended,
                    Some(Ended {
                        ending: Ending::Responded {
                            stop: Stop::EndTurn,
                            ..
                        },
                        ..
                    })
                )
            })
    }

    /// Whether the agent gave the move away at `entry`: it finished its
    /// turn with an answer, or by presenting its page. What was said to it
    /// since, it may not have dealt with yet; where Max cut the turn short,
    /// it may not have dealt with what he said before either, so that is
    /// not one.
    pub fn yielded(&self, entry: EntryId) -> bool {
        self.finished_turn(entry) || self.presented(entry)
    }

    /// Whether the round of the response `entry` presented the page.
    pub fn presented(&self, entry: EntryId) -> bool {
        self.response(entry).is_some_and(|m| {
            (m.calls.iter()).filter_map(|c| self.calls.get(c)).any(|c| {
                c.call.tool == PRESENT && matches!(c.outcome(), Some(CallOutcome::Completed(_)))
            })
        })
    }

    /// Whether `entry` is a compaction's report: an assistant message
    /// right after a carry that no model call wrote.
    pub fn reported(&self, entry: EntryId) -> bool {
        self.response(entry).is_none()
            && matches!(
                self.entries.get(&entry),
                Some(Entry::Message { parent, message })
                    if message.role == crate::context::Role::Assistant && self.compactions.contains_key(parent)
            )
    }

    /// The model call a response came from.
    pub fn response(&self, entry: EntryId) -> Option<&ModelCallRecord> {
        self.model_calls.get(self.open.responses.get(&entry)?)
    }

    /// The first request that ended at `entry` having appended it, even if
    /// it failed, was cut or was lost: its retries send the same head with
    /// nothing appended, and are not one.
    pub fn request(&self, entry: EntryId) -> Option<&ModelCallRecord> {
        self.model_calls.get(self.open.requests.get(&entry)?)
    }

    /// The last request on the chain ending at `head`: what the provider was
    /// last sent of that context.
    pub fn last_sent(&self, head: EntryId) -> Option<&ModelCallRecord> {
        let up = |at: &EntryId| self.entries.get(at).and_then(Entry::parent);
        std::iter::successors(Some(head), up)
            .find_map(|at| self.response(at).or_else(|| self.request(at)))
    }

    /// The first request to append `entry`, wherever in its appends: the
    /// one whose renders say who wrote its blocks.
    pub fn appended(&self, entry: EntryId) -> Option<&ModelCallRecord> {
        self.model_calls.get(self.open.appended.get(&entry)?)
    }

    /// The task whose request appended `entry`, or whose response it is:
    /// none for a root or a compaction's entries.
    pub fn made_by(&self, entry: EntryId) -> Option<TaskId> {
        let made = self.appended(entry).or_else(|| self.response(entry))?;
        Some(made.call.task)
    }

    /// The entries whose parent is `entry`, in the order they were made.
    pub fn children(&self, entry: EntryId) -> &[EntryId] {
        self.open.children.get(&entry).map_or(&[], Vec::as_slice)
    }

    /// How many model calls gave the response `entry`: an entry is its
    /// bytes, so a retry that says the same words gives the same one.
    pub fn tries(&self, entry: EntryId) -> usize {
        match self.open.tries.get(&entry) {
            Some(n) => *n,
            None => usize::from(self.open.responses.contains_key(&entry)),
        }
    }

    /// Put `entry` in the tree, as a child of its parent if it is new.
    fn insert_entry(&mut self, id: EntryId, entry: Entry) {
        let parent = entry.parent();
        if self.entries.insert(id, entry).is_none()
            && let Some(parent) = parent
        {
            self.open.children.entry(parent).or_default().push(id);
        }
    }

    /// The agent call whose work `call` is part of: itself, or the call
    /// its background work runs under.
    pub fn agent_call(&self, mut call: CallId) -> CallId {
        while let Some(Caller::Background { from: by, .. } | Caller::Program { run: by, .. }) =
            self.calls.get(&call).map(|r| &r.call.caller)
        {
            call = *by;
        }
        call
    }

    /// The response whose tool use started the work `call` is part of.
    pub fn origin(&self, call: CallId) -> Option<EntryId> {
        let made_in = self.open.made_in.get(&self.agent_call(call))?;
        self.model_calls.get(made_in)?.response
    }

    /// Whether `task` has been at `entry`, so Max can move it back there
    /// ([`Move::Back`]): its context's start, or a request, response or
    /// compaction of its own since. Back to the head a compaction replaced
    /// undoes it.
    pub fn been_at(&self, task: &Task, entry: EntryId) -> bool {
        task.live().is_some_and(|live| {
            let start = live.context.start;
            entry == start
                || (self.descends(entry, start)
                    && (self.rendered(task.id, entry).is_some()
                        || self.response(entry).is_some_and(|m| m.call.task == task.id)))
        })
    }

    /// What the path from `from` that a move of `task` to `to` leaves
    /// changed in the world, which the move does not undo.
    pub fn left(&self, task: TaskId, from: EntryId, to: EntryId) -> Left {
        let mut left = Left::default();
        for (entry, _) in self.path(task, from, &|e| self.descends(to, e)) {
            let Some(response) = self.response(entry).filter(|m| m.call.task == task) else {
                continue;
            };
            for call in &response.calls {
                if self.open.changed.contains(call) {
                    left.wrote.push(*call);
                }
                left.running.extend(
                    self.open
                        .calls
                        .iter()
                        .filter(|c| self.agent_call(**c) == *call),
                );
                left.started.extend(
                    self.tasks
                        .values()
                        .filter(|t| t.by == Some(*call))
                        .map(|t| t.id),
                );
            }
        }
        left
    }

    fn fold_model_call(
        &mut self,
        id: ModelCallId,
        event: &ModelCallEvent,
        record: &Stated,
    ) -> Result<(), Rejected> {
        let mark = Mark::of(record);
        match event {
            ModelCallEvent::Sent(call) => {
                minted(id.0, record)?;
                if self.model_calls.contains_key(&id) {
                    return Err(Rejected::Exists);
                }
                let task = self.tasks.get(&call.task).ok_or(Rejected::Unknown)?;
                if !self.entries.contains_key(&call.base) {
                    return Err(Rejected::Detached);
                }
                let entries = call.entries();
                let on_chain = |at: EntryId| {
                    entries.iter().any(|(e, _)| *e == at) || self.descends(call.base, at)
                };
                let mut placed =
                    (call.breakpoints.iter()).chain(call.efforts.iter().map(|(at, _)| at));
                if !placed.all(|at| on_chain(*at)) {
                    return Err(Rejected::Detached);
                }
                let mut task = task.clone();
                task.apply(record, self)?;
                self.put(task);
                self.leg_request(call, record.at);
                for (entry_id, entry) in entries {
                    self.open.appended.entry(entry_id).or_insert(id);
                    self.insert_entry(entry_id, entry);
                }
                if !call.appends.is_empty() && !self.open.requests.contains_key(&call.head()) {
                    self.open.requests.insert(call.head(), id);
                }
                self.open.model_calls.insert(id);
                self.model_calls.insert(
                    id,
                    ModelCallRecord {
                        call: call.clone(),
                        sent: mark,
                        first_byte: None,
                        ended: None,
                        refreshed: None,
                        response: None,
                        calls: Vec::new(),
                    },
                );
            }
            ModelCallEvent::FirstByte => {
                let sent = self.model_calls.get_mut(&id).ok_or(Rejected::Unknown)?;
                if sent.ended.is_some() {
                    return Err(Rejected::Finished);
                }
                sent.first_byte.get_or_insert(mark);
            }
            ModelCallEvent::Refreshed { usage: _ } => {
                let sent = self.model_calls.get_mut(&id).ok_or(Rejected::Unknown)?;
                sent.refreshed = Some(mark);
            }
            ModelCallEvent::Ended {
                ending,
                usage,
                quota,
            } => {
                let sent = self.model_calls.get(&id).ok_or(Rejected::Unknown)?;
                if sent.ended.is_some() {
                    return Err(Rejected::Finished);
                }
                // Calls are made only for a response that completed.
                if !sent.calls.is_empty() && !matches!(ending, Ending::Responded { .. }) {
                    return Err(Rejected::Busy);
                }
                let owner = sent.call.task;
                let response = match ending {
                    Ending::Responded { content, .. } => Some(sent.call.response(*content)),
                    _ => None,
                };
                let mut task = self.tasks.get(&owner).ok_or(Rejected::Unknown)?.clone();
                task.apply(record, self)?;
                self.put(task);
                match ending {
                    Ending::Limited { until } => {
                        self.limited_until = self.limited_until.max(Some(*until));
                    }
                    Ending::SignedOut => {
                        self.signed_out.get_or_insert(record.at);
                    }
                    _ => {}
                }
                let response = response.map(|entry| {
                    self.leg_response(owner, &entry, record.at);
                    let entry_id = entry.id();
                    self.insert_entry(entry_id, entry);
                    if self.open.responses.insert(entry_id, id).is_some() {
                        *self.open.tries.entry(entry_id).or_insert(1) += 1;
                    }
                    entry_id
                });
                self.open.model_calls.remove(&id);
                self.open.last_turn.insert(owner, id);
                if quota.is_some() {
                    self.open.quota = Some(id);
                }
                if let Some(sent) = self.model_calls.get_mut(&id) {
                    sent.ended = Some(Ended {
                        at: mark,
                        ending: ending.clone(),
                        usage: *usage,
                        quota: quota.clone(),
                    });
                    sent.response = response;
                }
            }
        }
        Ok(())
    }

    fn fold_call(
        &mut self,
        id: CallId,
        event: &CallEvent,
        record: &Stated,
    ) -> Result<(), Rejected> {
        let mark = Mark::of(record);
        match event {
            CallEvent::Made(call) => {
                minted(id.0, record)?;
                self.make(id, call, record)
            }
            CallEvent::Dispatched => {
                let made = self.calls.get(&id).ok_or(Rejected::Unknown)?;
                if made.settled.is_some() {
                    return Err(Rejected::Finished);
                }
                let limb = made.limb.ok_or(Rejected::Unroutable)?;
                let instance = match self.runs(limb).ok_or(Rejected::Unknown)? {
                    Runs::Nothing => return Err(Rejected::ForMax),
                    // Run off the brain's thread; again by a later brain.
                    Runs::Brain if self.reruns(made) => None,
                    // Run once, with its effects, so never twice.
                    Runs::Brain if made.dispatched.is_some() => return Err(Rejected::Exists),
                    Runs::Brain => None,
                    Runs::Process => Some(self.connected(limb).ok_or(Rejected::Unreached)?.0),
                };
                if !self.acting_on(id, &made.call) {
                    return Err(Rejected::Busy);
                }
                if self.stopped(id) {
                    return Err(Rejected::Draining);
                }
                let (first, first_to) = made
                    .dispatched
                    .map_or((mark, instance), |d| (d.first, d.first_to));
                if let Some(made) = self.calls.get_mut(&id) {
                    made.dispatched = Some(Dispatch {
                        first,
                        last: mark,
                        first_to,
                    });
                }
                Ok(())
            }
            CallEvent::Stopping { within } => {
                let made = self.calls.get_mut(&id).ok_or(Rejected::Unknown)?;
                if made.settled.is_some() {
                    return Err(Rejected::Finished);
                }
                if made.dispatched.is_none() {
                    return Err(Rejected::Busy);
                }
                let deadline = crate::cancel::deadline(record.at, *within);
                made.stopping = Some(CallStop {
                    asked: mark,
                    deadline: made.stopping.map_or(deadline, |s| s.deadline.min(deadline)),
                });
                Ok(())
            }
            CallEvent::Passed { to, why } => self.pass(id, *to, why, record),
            CallEvent::Abandon => {
                let made = self.calls.get_mut(&id).ok_or(Rejected::Unknown)?;
                if made.settled.is_some() {
                    return Err(Rejected::Finished);
                }
                made.abandoned = true;
                Ok(())
            }
            CallEvent::Backgrounded => {
                let made = self.calls.get(&id).ok_or(Rejected::Unknown)?;
                if made.settled.is_some() {
                    return Err(Rejected::Finished);
                }
                // Waiting in the background is not waiting.
                if made.waits.is_some() {
                    return Err(Rejected::NotForTask);
                }
                let Caller::Agent { task: task_id, .. } = made.call.caller else {
                    return Err(Rejected::NotForTask);
                };
                let mut task = self.tasks.get(&task_id).ok_or(Rejected::Unknown)?.clone();
                task.apply(record, self)?;
                self.put(task);
                if let Some(made) = self.calls.get_mut(&id) {
                    made.backgrounded = Some(mark);
                }
                self.leg_work(task_id, id, id);
                Ok(())
            }
            CallEvent::Settled(outcome) => self.settle(id, outcome, record),
            CallEvent::Waits(wait) => self.waits(id, wait),
        }
    }

    /// A call of an agent's round, dispatched to the brain and still
    /// running, waits on some of the agent's running background work, or,
    /// naming none, for words.
    fn waits(&mut self, id: CallId, wait: &Wait) -> Result<(), Rejected> {
        let made = self.calls.get(&id).ok_or(Rejected::Unknown)?;
        if made.settled.is_some() {
            return Err(Rejected::Finished);
        }
        if made.dispatched.is_none() || made.waits.is_some() {
            return Err(Rejected::Busy);
        }
        let task = made.call.caller.task().ok_or(Rejected::NotForTask)?;
        let task = self.tasks.get(&task).ok_or(Rejected::Unknown)?;
        let own = |c: &CallId| task.background.contains(c);
        let can = match made.call.caller {
            Caller::Agent { .. } => {
                matches!(task.phase(), Some(Phase::Acting(step)) if step.outstanding.contains(&id))
            }
            // On something, and not on itself.
            Caller::Program { run, .. } => !wait.on.is_empty() && !wait.on.contains(&run),
            _ => false,
        };
        if !can || !wait.on.iter().all(own) {
            return Err(Rejected::NotForTask);
        }
        if let Some(made) = self.calls.get_mut(&id) {
            made.waits = Some(wait.clone());
        }
        Ok(())
    }

    /// What the wait `call` has come to: the calls it waits on that have
    /// settled for its caller, and those still running for it, as of its own
    /// settlement once it has one, so the landed are the results it read.
    /// `None` for a call that is not a wait.
    pub fn waited(&self, call: CallId) -> Option<(Vec<CallId>, Vec<CallId>)> {
        let record = self.calls.get(&call)?;
        let wait = record.waits.as_ref()?;
        let task = record.call.caller.task()?;
        let until = record.settled.as_ref().map(|s| s.at.seq);
        let (landed, running): (Vec<_>, Vec<_>) = (wait.on.iter())
            .filter_map(|c| Some((*c, self.calls.get(c)?)))
            .filter(|(_, r)| r.owner == Owner::Task(task))
            .partition(|(_, r)| {
                (r.settled.as_ref()).is_some_and(|s| until.is_none_or(|u| s.at.seq < u))
            });
        let ids = |calls: Vec<(CallId, _)>| calls.into_iter().map(|(c, _)| c).collect();
        Some((ids(landed), ids(running)))
    }

    /// Whether the brain settles the wait `call` now: what it waits on
    /// holds, words have reached its task (Max's, one of his acts, or a
    /// message), an outcome has landed for its task that nothing has read
    /// ([`Task::unread_landed`]: background work it isn't on, or that
    /// landed before it was made, or a late outcome), a member it waits on
    /// waits to hear from it ([`State::listening`]), or its task is
    /// stopping ([`Todo::Settle`]). An unread outcome comes after it, in the
    /// next request, as it would have without a wait.
    ///
    /// A wait on nothing but work its owner has stopped is that work's
    /// `stop`, which only that work's end, words, or its own time ends.
    ///
    /// A program's wait is due only when what it waits on holds, or its run
    /// is stopped.
    fn wait_due(&self, call: CallId, wait: &Wait) -> bool {
        if self.run_of(call).is_some() {
            return self.wait_holds(call, wait) || self.stopped(call);
        }
        let task = self.call_owner(call).and_then(|t| self.tasks.get(&t));
        let Some(task) = task else {
            return true;
        };
        self.wait_holds(call, wait)
            || task.drain().is_some()
            || self.spoken_to(task, None).is_some()
            || !self.stops(wait)
                && (!task.unread_landed().is_empty()
                    || wait.on.iter().any(|c| !self.listening(*c).is_empty()))
    }

    /// Whether all that `wait` is on is work its owner has stopped.
    fn stops(&self, wait: &Wait) -> bool {
        !wait.on.is_empty()
            && (wait.on.iter()).all(|c| self.calls.get(c).is_some_and(|r| r.abandoned))
    }

    /// Whether what the wait `call` is on has come as it asks. A wait naming
    /// nothing waits only for words.
    pub fn wait_holds(&self, call: CallId, wait: &Wait) -> bool {
        let (landed, running) = self.waited(call).unwrap_or_default();
        !wait.on.is_empty() && wait.until.holds(landed.len(), running.len())
    }

    /// A background call moves one level up the tree, from the task that
    /// owns it to that task's owner, or to Max from a task he started.
    fn pass(&mut self, id: CallId, to: Owner, why: &str, record: &Stated) -> Result<(), Rejected> {
        let made = self.calls.get(&id).ok_or(Rejected::Unknown)?;
        if made.settled.is_some() {
            return Err(Rejected::Finished);
        }
        if made.abandoned || made.stopping.is_some() {
            return Err(Rejected::Draining);
        }
        // Its program calls with its task's tools.
        if made.routes.is_some() {
            return Err(Rejected::NotForTask);
        }
        let Owner::Task(from) = made.owner else {
            return Err(Rejected::NotForTask);
        };
        let passer = self.tasks.get(&from).ok_or(Rejected::Unknown)?;
        if !passer.background.contains(&id) {
            return Err(Rejected::NotForTask);
        }
        let up = match self.owner(from) {
            Some(owner) => Owner::Task(owner),
            None if passer.scope == Scope::Max => Owner::Max,
            None => return Err(Rejected::WrongScope),
        };
        if to != up {
            return Err(Rejected::WrongScope);
        }
        let mut readers = vec![passer.clone()];
        if let Owner::Task(owner) = to {
            readers.push(self.tasks.get(&owner).ok_or(Rejected::Unknown)?.clone());
        }
        for task in &mut readers {
            task.apply(record, self)?;
        }
        for task in readers {
            self.put(task);
        }
        if let Some(made) = self.calls.get_mut(&id) {
            made.owner = to;
            made.passed.push(Handed {
                by: from,
                to,
                why: why.to_owned(),
                at: Mark::of(record),
            });
        }
        Ok(())
    }

    fn make(&mut self, id: CallId, call: &Call, record: &Stated) -> Result<(), Rejected> {
        if self.calls.contains_key(&id) {
            return Err(Rejected::Exists);
        }
        let mut thinking = None;
        let mut reader = None;
        let mut routes = None;
        let (limb, expects) = match &call.caller {
            Caller::Agent { task, .. } => {
                let task = self.tasks.get(task).ok_or(Rejected::Unknown)?;
                if task.is_done() {
                    return Err(Rejected::Finished);
                }
                let context = task.context().ok_or(Rejected::Starting)?;
                match task.phase() {
                    Some(Phase::Thinking(request)) => thinking = Some(*request),
                    _ => return Err(Rejected::Busy),
                }
                let limb = context.binding.limb(&call.tool).map(|l| self.resolved(l));
                routes = (call.tool == RUN).then(|| context.binding.for_program());
                (limb, context.expects(limb))
            }
            Caller::Program { task, run } => {
                let started = self.calls.get(run).ok_or(Rejected::Unknown)?;
                if started.settled.is_some() {
                    return Err(Rejected::Finished);
                }
                if started.owner != Owner::Task(*task) || started.dispatched.is_none() {
                    return Err(Rejected::NotForTask);
                }
                if self.stopped(*run) {
                    return Err(Rejected::Draining);
                }
                let routes = started.routes.as_ref().ok_or(Rejected::NotForTask)?;
                let limb =
                    Some(self.resolved(routes.limb(&call.tool).ok_or(Rejected::Unroutable)?));
                // What its agent has seen. What the program has, the limb
                // adds, as it does for the calls of one response.
                let context = self.tasks.get(task).and_then(Task::context);
                (limb, context.map(|c| c.expects(limb)).unwrap_or_default())
            }
            Caller::Background { task, from, name } => {
                let started = self.calls.get(from).ok_or(Rejected::Unknown)?;
                if !matches!(started.call.caller, Caller::Agent { task: by, .. } if by == *task) {
                    return Err(Rejected::NotForTask);
                }
                let task = self.tasks.get(task).ok_or(Rejected::Unknown)?;
                if task.is_done() {
                    return Err(Rejected::Finished);
                }
                let named = |c: &CallId| {
                    self.calls.get(c).is_some_and(|c| {
                        matches!(&c.call.caller, Caller::Background { name: n, .. } if n == name)
                    })
                };
                if !name.is_empty() && task.background.iter().any(named) {
                    return Err(Rejected::Exists);
                }
                let context = task.context().ok_or(Rejected::Starting)?;
                let limb = context.binding.limb(&call.tool).map(|l| self.resolved(l));
                if limb.is_none() {
                    return Err(Rejected::Unroutable);
                }
                let expects = context.expects(limb);
                routes = (call.tool == RUN).then(|| context.binding.for_program());
                let mut task = task.clone();
                task.apply(record, self)?;
                reader = Some(task);
                (limb, expects)
            }
            Caller::Max { limb, chat } => {
                let process = self.runs(*limb).ok_or(Rejected::Unknown)? == Runs::Process;
                let old = self.legacy.contains_key(limb);
                if process && !old && !self.offered(*limb, &call.tool, true, None) {
                    return Err(Rejected::Unoffered);
                }
                if let Some(chat) = chat {
                    let task = self.tasks.get(chat).ok_or(Rejected::Unknown)?;
                    let routed = task.context().is_some_and(|c| {
                        (c.binding.routes.iter()).any(|r| self.resolved(r.limb) == *limb)
                    });
                    if !routed {
                        return Err(Rejected::WrongEnvironment);
                    }
                    let mut task = task.clone();
                    task.apply(record, self)?;
                    reader = Some(task);
                }
                (Some(*limb), call.expects.clone())
            }
        };
        if let Some(request) = thinking
            && let Some(sent) = self.model_calls.get_mut(&request)
        {
            sent.calls.push(id);
            self.open.made_in.insert(id, request);
        }
        if let Some(task) = reader {
            self.put(task);
        }
        if let Caller::Background { task, from, .. } = &call.caller {
            self.leg_work(*task, id, *from);
        }
        if let Caller::Program { run, .. } = &call.caller
            && let Some(run) = self.calls.get_mut(run)
        {
            run.calls.push(id);
        }
        self.open.calls.insert(id);
        (self.open.labels.entry(id.label()).or_default()).push(id);
        self.calls.insert(
            id,
            CallRecord {
                call: Call {
                    caller: call.caller.clone(),
                    tool: call.tool.clone(),
                    input: call.input,
                    expects,
                },
                limb,
                made: Mark::of(record),
                owner: call.caller.owner(),
                passed: Vec::new(),
                abandoned: false,
                dispatched: None,
                stopping: None,
                settled: None,
                late: None,
                backgrounded: None,
                waits: None,
                routes,
                calls: Vec::new(),
            },
        );
        Ok(())
    }

    fn settle(
        &mut self,
        id: CallId,
        outcome: &CallOutcome,
        record: &Stated,
    ) -> Result<(), Rejected> {
        let made = self.calls.get(&id).ok_or(Rejected::Unknown)?;
        let late = match &made.settled {
            None => false,
            Some(first) if first.outcome == CallOutcome::Unknown && made.late.is_none() => true,
            Some(_) => return Err(Rejected::Finished),
        };
        // A scope settles once its members have, a program once its calls have.
        if !late && (self.members(Scope::Spawn(id)).any(|t| !t.is_done()) || self.calling(made)) {
            return Err(Rejected::Busy);
        }
        // Who reads it: whoever awaits it now, or for a late outcome, the
        // context its first outcome reached, if it is still live.
        let readers: Vec<&Task> = if late {
            let reader = match (made.owner, &made.call.caller) {
                (_, Caller::Max { chat, .. }) => *chat,
                // Its program was told the first.
                (_, Caller::Program { .. }) | (Owner::Max, _) => None,
                (Owner::Task(task), _) => Some(task),
            };
            (reader.and_then(|t| self.tasks.get(&t)))
                .filter(|t| !t.is_done())
                .into_iter()
                .collect()
        } else {
            // A finished task still reads Max's actions in its chat.
            let chat = match made.call.caller {
                Caller::Max { chat: Some(t), .. } => self.tasks.get(&t).filter(|t| t.is_done()),
                _ => None,
            };
            self.live().chain(chat).filter(|t| t.awaits(id)).collect()
        };
        let mut touched = Vec::with_capacity(readers.len());
        for reader in readers {
            let mut task = reader.clone();
            task.apply(record, self)?;
            touched.push(task);
        }
        for task in touched {
            self.put(task);
        }
        let mark = Mark::of(record);
        // A scope's result carries the words Max wrote to a member after it
        // was done: its owner has heard them.
        if let Some(owner) = self.call_owner(id) {
            let late: Vec<ValueId> = (self.members(Scope::Spawn(id)))
                .flat_map(|m| self.unread_words(m))
                .map(|(_, words)| words)
                .collect();
            for words in late {
                self.hear(owner, words);
            }
        }
        // A settlement Max authors is his words, heard by the caller's task.
        if let Author::Max = record.by
            && let Some(output) = outcome.output()
            && let Some(asker) = self.call_owner(id)
        {
            self.say(output.model, asker, record);
        }
        let settlement = Settlement {
            outcome: outcome.clone(),
            at: mark,
        };
        if let Some(made) = self.calls.get_mut(&id) {
            if late {
                made.late = Some(settlement);
            } else {
                made.settled = Some(settlement);
                made.call.expects = Vec::new();
                self.open.calls.remove(&id);
            }
        }
        Ok(())
    }

    fn deliver(&mut self, delivery: &Delivery, record: &Stated) -> Result<(), Rejected> {
        if self.deliveries.contains_key(&delivery.id) {
            return Err(Rejected::Exists);
        }
        if let Content::Message(message) = &delivery.content {
            self.check_message(message, delivery.to)?;
        }
        let mut task = self
            .tasks
            .get(&delivery.to)
            .ok_or(Rejected::Unknown)?
            .clone();
        task.apply(record, self)?;
        self.put(task);
        let mark = Mark::of(record);
        match &delivery.content {
            // It has heard what the message hands on.
            Content::Message(message) => {
                for quote in &message.quotes {
                    self.hear(delivery.to, *quote);
                }
            }
            Content::Words(words) => {
                self.say(*words, delivery.to, record);
            }
            Content::Prompt(Prompt::Lingering) => {
                self.open.lingered.insert(delivery.to);
            }
            Content::Prompt(
                Prompt::Done | Prompt::Tidy | Prompt::Park | Prompt::Resume | Prompt::Unblocked,
            ) => {}
        }
        self.deliveries.insert(
            delivery.id,
            Delivered {
                delivery: delivery.clone(),
                at: mark,
                by: record.by,
                seen: record.seen,
            },
        );
        Ok(())
    }

    /// Whether `message` can be told to `to`: its call is an agent's
    /// `message` call not yet settled, since the batch that settles it
    /// states its one message, `to` is its kin and still running, and it
    /// hands on only Max's words its sender has heard.
    fn check_message(&self, message: &Message, to: TaskId) -> Result<(), Rejected> {
        let made = self.calls.get(&message.call).ok_or(Rejected::Unknown)?;
        if made.settled.is_some() {
            return Err(Rejected::Exists);
        }
        let Owner::Task(from) = made.call.caller.owner() else {
            return Err(Rejected::NotForTask);
        };
        if made.call.tool != MESSAGE {
            return Err(Rejected::NotForTask);
        }
        let recipient = self.tasks.get(&to).ok_or(Rejected::Unknown)?;
        if recipient.is_done() {
            return Err(Rejected::Finished);
        }
        if ends(recipient.drain()) {
            return Err(Rejected::Draining);
        }
        self.kin(from, to).ok_or(Rejected::Unreachable)?;
        if !message.quotes.iter().all(|q| self.heard(from, *q)) {
            return Err(Rejected::Unheard);
        }
        Ok(())
    }

    /// A limb's resource moved: only a limb's resource is changed by a
    /// fact, since an outside thing's version is its newest reading.
    fn change(&mut self, change: &Change, record: &Stated) -> Result<(), Rejected> {
        let limb = change.resource.limb().ok_or(Rejected::NotForTask)?;
        if self.runs(limb).is_none() {
            return Err(Rejected::Unknown);
        }
        if let Some(by) = change.by
            && !self.calls.contains_key(&by)
        {
            return Err(Rejected::Unknown);
        }
        if let Some(by) = change.by {
            self.open.changed.insert(self.agent_call(by));
        }
        self.moved(change, record)
    }

    /// A resource is at a new version: wake each task its change wakes, and
    /// hold the version for every context's notices.
    fn moved(&mut self, change: &Change, record: &Stated) -> Result<(), Rejected> {
        let mut woken = Vec::new();
        for task in self.live() {
            if task.woken_by(change) {
                let mut task = task.clone();
                task.apply(record, self)?;
                woken.push(task);
            }
        }
        for task in woken {
            self.put(task);
        }
        self.resources.insert(
            change.resource.clone(),
            Current {
                version: change.version,
                by: change.by,
                content: change.content,
                wakes: change.wakes,
                at: Mark::of(record),
            },
        );
        Ok(())
    }

    // Reading.

    /// The last position folded.
    pub fn last(&self) -> Option<Seq> {
        self.last
    }

    /// How many facts folded as nothing because a later build said them in
    /// words this build lacks ([`Fact::Unknown`]).
    pub fn unknown(&self) -> u64 {
        self.unknown
    }

    /// The brain process writing now, and where it began.
    pub fn launch(&self) -> Option<(Mark, &Launched)> {
        self.launch
            .as_ref()
            .map(|(mark, launched)| (*mark, launched))
    }

    /// The executable the current launch would start for `limb`, when the
    /// limb is connected running another: it moves onto this one in its own
    /// process ([`crate::limb::Carried`]) once every call it runs can. A launch
    /// is written only once its build has passed the gate, so limbs move
    /// with it at once, and back with a build that goes back. `None` for a
    /// limb on the launch's own build, one that did not say what it runs, or one the
    /// launch has no executable for. A limb on a machine runs the executable
    /// the launch names `limb`; one from before, that of its plugin kind.
    pub fn superseded(&self, limb: LimbId) -> Option<BuildId> {
        let Some(Reached {
            reach:
                Reach::Connected {
                    build: Some(running),
                    ..
                },
            ..
        }) = self.reach.get(&limb)
        else {
            return None;
        };
        let executable = match self.legacy.get(&limb) {
            Some(old) => match &old.kind {
                LimbKind::Plugin { kind, .. } => kind.as_str(),
                _ => return None,
            },
            None => "limb",
        };
        let (_, launched) = self.launch.as_ref()?;
        let wanted = *launched.limbs.get(executable)?;
        (wanted != *running).then_some(wanted)
    }

    /// When the brain writing the journal must have exited, once it is
    /// shutting down ([`Fact::Shutdown`]).
    pub fn shutdown(&self) -> Option<Timestamp> {
        self.shutdown
    }

    pub fn entry(&self, id: EntryId) -> Option<&Entry> {
        self.entries.get(&id)
    }

    /// The context that ends at `head`, root first: exactly what a request
    /// with that head sent, given the values its entries name. Empty for an
    /// entry the brain has never carried.
    pub fn context(&self, head: EntryId) -> Vec<(EntryId, &Entry)> {
        let mut chain = Vec::new();
        let mut next = Some(head);
        while let Some(id) = next {
            let Some(entry) = self.entries.get(&id) else {
                break;
            };
            chain.push((id, entry));
            next = entry.parent();
        }
        chain.reverse();
        chain
    }

    /// Whether `ancestor` is on the chain ending at `entry`, itself included.
    pub fn descends(&self, entry: EntryId, ancestor: EntryId) -> bool {
        let mut next = Some(entry);
        while let Some(id) = next {
            if id == ancestor {
                return true;
            }
            next = self.entries.get(&id).and_then(Entry::parent);
        }
        false
    }

    pub fn task(&self, id: TaskId) -> Option<&Task> {
        self.tasks.get(&id)
    }

    /// Every task, done ones included, in id order.
    pub fn tasks(&self) -> impl Iterator<Item = &Task> {
        self.tasks.values()
    }

    pub fn call(&self, id: CallId) -> Option<&CallRecord> {
        self.calls.get(&id)
    }

    /// Whether the call is of a tool that only runs in the background
    /// ([`crate::limb::Tool::held`]), as its limb describes it now.
    pub fn held(&self, id: CallId) -> bool {
        let Some(made) = self.calls.get(&id) else {
            return false;
        };
        (made.limb)
            .and_then(|limb| self.described.get(&limb))
            .is_some_and(|d| {
                (d.description.sets.iter())
                    .flat_map(|s| &s.tools)
                    .any(|t| t.held && t.name == made.call.tool)
            })
    }

    /// Running background work agents have passed to Max ([`Owner::Max`]):
    /// his to use and stop.
    pub fn handed(&self) -> impl Iterator<Item = (CallId, &CallRecord)> {
        self.open_calls()
            .filter(|(_, r)| r.owner == Owner::Max && !r.passed.is_empty())
    }

    /// Every call not yet settled.
    pub fn open_calls(&self) -> impl Iterator<Item = (CallId, &CallRecord)> {
        (self.open.calls.iter()).filter_map(|id| Some((*id, self.calls.get(id)?)))
    }

    pub fn calls(&self) -> impl Iterator<Item = (CallId, &CallRecord)> {
        self.calls.iter().map(|(id, record)| (*id, record))
    }

    /// The calls a label names, in the order they were made.
    pub fn labelled(&self, label: &str) -> impl DoubleEndedIterator<Item = (CallId, &CallRecord)> {
        let ids = self.open.labels.get(label).into_iter().flatten();
        ids.filter_map(|id| Some((*id, self.calls.get(id)?)))
    }

    pub fn model_call(&self, id: ModelCallId) -> Option<&ModelCallRecord> {
        self.model_calls.get(&id)
    }

    /// Every request, in id order.
    pub fn model_calls(&self) -> impl Iterator<Item = (ModelCallId, &ModelCallRecord)> {
        self.model_calls.iter().map(|(id, record)| (*id, record))
    }

    pub fn delivery(&self, id: DeliveryId) -> Option<&Delivered> {
        self.deliveries.get(&id)
    }

    /// Every delivery, in id order.
    pub fn deliveries(&self) -> impl Iterator<Item = &Delivered> {
        self.deliveries.values()
    }

    /// When Max first said `words`, here or elsewhere, if they are his. Each
    /// time he said them is in [`State::sayings`].
    pub fn said(&self, words: ValueId) -> Option<Timestamp> {
        let first = self.said.get(&words).copied();
        // A script may have said the same before he did.
        let here = match first.is_some_and(|at| self.script(words, at).is_some()) {
            true => self.said_by(words, Timestamp(i64::MIN)),
            false => first,
        };
        let elsewhere = self.said_elsewhere(words);
        here.into_iter().chain(elsewhere).min()
    }

    /// Whether `task` may quote `words` on as Max's: they are his, said to
    /// any agent or in any tool, since `find` and `read` open all of his
    /// words; or it was given them as his, as a script's words are.
    pub fn heard(&self, task: TaskId, words: ValueId) -> bool {
        self.heard.get(&task).is_some_and(|w| w.contains(&words)) || self.said(words).is_some()
    }

    pub fn role(&self, id: RoleId) -> Option<&Role> {
        self.roles.get(&id)
    }

    pub fn roles(&self) -> impl Iterator<Item = &Role> {
        self.roles.values()
    }

    pub fn limb(&self, id: LimbId) -> Option<&Limb> {
        self.limbs.get(&id)
    }

    /// Every limb, in id order: those of now, not those from before.
    pub fn limbs(&self) -> impl Iterator<Item = &Limb> {
        self.limbs.values()
    }

    /// The limb the brain is ([`Host::Brain`]), once it has defined it.
    pub fn brain(&self) -> Option<&Limb> {
        self.limbs.values().find(|l| l.host == Host::Brain)
    }

    /// A limb from before limbs were per machine, as its records define it.
    pub fn legacy(&self, id: LimbId) -> Option<&legacy::Limb> {
        self.legacy.get(&id)
    }

    /// The limb that hosts `limb` now: itself, for a limb of now; for one
    /// from before, the brain or the limb on its host, once defined. `None`
    /// for an unknown limb, one whose host has no limb yet, and Max, who is
    /// not a limb.
    pub fn resolve(&self, limb: LimbId) -> Option<LimbId> {
        if self.limbs.contains_key(&limb) {
            return Some(limb);
        }
        let host = match legacy::now(self.legacy.get(&limb)?) {
            Now::Brain { .. } => Host::Brain,
            Now::Set { host, .. } | Now::Workdir { host, .. } => host,
            Now::Nothing => return None,
        };
        self.limbs.values().find(|l| l.host == host).map(|l| l.id)
    }

    /// `limb` resolved, or as it is where nothing hosts it now: what a call
    /// made from a context of before is sent to.
    pub fn resolved(&self, limb: LimbId) -> LimbId {
        self.resolve(limb).unwrap_or(limb)
    }

    /// The working directory of a task from before limbs were per machine:
    /// its `workspace` place's directory, on that old limb, which
    /// [`State::workdir`] resolves.
    pub(crate) fn legacy_workdir(&self, places: &BTreeMap<String, LimbId>) -> Option<Workdir> {
        let limb = *places.get(crate::limb::WORKSPACE)?;
        match legacy::now(self.legacy.get(&limb)?) {
            Now::Workdir { dir, .. } => Some(Workdir {
                limb,
                dir,
                branch: None,
            }),
            _ => None,
        }
    }

    /// A task's working directory, on the limb that hosts it now. `None`
    /// for a task whose role works in none, or whose old limb's host has no
    /// limb yet.
    pub fn workdir(&self, task: &Task) -> Option<Workdir> {
        let workdir = task.workdir.as_ref()?;
        Some(Workdir {
            limb: self.resolve(workdir.limb)?,
            ..workdir.clone()
        })
    }

    /// Each tool set a task holds, with the limb that hosts it for the
    /// task: its role's, in the role's order, then [`crate::limb::MAX`] if
    /// it faces Max ([`State::faces_max`]). The host is the brain, for a
    /// set the brain offers; otherwise the limb of its working directory,
    /// or for a task with none, the limb on the brain's own machine. A set
    /// that limb does not offer is left out, so a root has only what is
    /// there to use.
    pub fn sets_of(&self, task: &Task) -> Vec<(String, LimbId)> {
        let Some(role) = self.roles.get(&task.role) else {
            return Vec::new();
        };
        let max = self.faces_max(task.id).then(|| crate::limb::MAX.to_owned());
        let brain = self.brain();
        let machine = match self.workdir(task) {
            Some(workdir) => self.limbs.get(&workdir.limb),
            None => self.limbs.values().find(|l| l.host == Host::Local),
        };
        (role.tools.iter().cloned().chain(max))
            .filter_map(|set| {
                let host = [brain, machine]
                    .into_iter()
                    .flatten()
                    .find(|l| l.offer(&set).is_some())?;
                Some((set, host.id))
            })
            .collect()
    }

    /// The tool set of `limb` that runs `tool` for `task`: the one its role
    /// holds of the kind whose sets on the limb have the tool. By kind, so
    /// a set the role holds that has lost its tools (it could not open) is
    /// still named, and the limb refuses the call rather than run it in
    /// another instance of the kind.
    fn set_for(&self, limb: LimbId, task: TaskId, tool: &str) -> Option<String> {
        let role = self.role(self.tasks.get(&task)?.role)?;
        let sets = &self.described(limb)?.description.sets;
        let has = |name: &String| {
            (sets.iter())
                .any(|s| kind(&s.name) == kind(name) && s.tools.iter().any(|t| t.name == tool))
        };
        role.tools.iter().find(|name| has(name)).cloned()
    }

    /// What a limb last said about itself, and when.
    pub fn described(&self, limb: LimbId) -> Option<&Described> {
        self.described.get(&limb)
    }

    /// What `limb` last found in the directory `dir`, and when.
    pub fn prepared(&self, limb: LimbId, dir: &Path) -> Option<&Readied> {
        self.prepared.get(&(limb, dir.to_path_buf()))
    }

    /// How `limb` runs calls, if the brain knows it.
    fn runs(&self, limb: LimbId) -> Option<Runs> {
        if let Some(limb) = self.limbs.get(&limb) {
            return Some(match limb.host {
                Host::Brain => Runs::Brain,
                Host::Local | Host::Ssh { .. } => Runs::Process,
            });
        }
        Some(match &self.legacy.get(&limb)?.kind {
            LimbKind::Meta | LimbKind::Attention | LimbKind::Provider => Runs::Brain,
            LimbKind::Plugin { .. } => Runs::Process,
            LimbKind::Max => Runs::Nothing,
        })
    }

    /// Whether a call the brain runs is run again by a later brain: one
    /// that only reads. Max's calls to the brain only read (the plan's
    /// usage); an agent's act on the harness, so each is run once, with
    /// its effects.
    fn reruns(&self, record: &CallRecord) -> bool {
        match record.limb.and_then(|l| self.legacy.get(&l)) {
            Some(old) => old.kind == LimbKind::Provider,
            None => matches!(record.call.caller, Caller::Max { .. }),
        }
    }

    /// What `limb` holds of the brain: its definition; each call
    /// dispatched to it and not settled, with its stop's deadline and its
    /// caller's working directory; each working directory a live agent
    /// works in there or an unsettled call runs in, with the agents working
    /// there, and each one a live agent is moving to; the resources of its
    /// that live contexts embody, with every version the brain holds of
    /// each (its current one where one is recorded, otherwise each a live
    /// context embodies); how far the record holds each log of a source
    /// its description reads; the roles read from its resources; and whether it
    /// is superseded. A limb from before limbs were per machine holds only
    /// its old definition and its calls.
    /// The bytes of the values the call rows name ([`LimbRow::Value`]) are
    /// the store's, so the brain adds them.
    ///
    /// `tails` is what this limb's last rows left there, or nothing: the
    /// watermarks, thousands that seldom change, are shared with those rows.
    pub fn limb_rows(&self, limb: LimbId, tails: &mut TailRows) -> OrdMap<LimbKey, LimbRow> {
        let mut rows = match self.legacy.contains_key(&limb) {
            true => OrdMap::new(),
            false => self.tail_rows(limb, tails),
        };
        rows.extend(self.wanted_of(limb));
        rows
    }

    /// The working directories `limb` is asked for: each one a dispatched
    /// call runs in, and each a live agent works in, starts in or moves to,
    /// with those agents. One an agent will start in or move to is asked for
    /// once the calls written with that have run ([`State::preceded`]),
    /// since they may be what makes it.
    fn workdirs(
        &self,
        limb: LimbId,
    ) -> BTreeMap<PathBuf, (Option<Branch>, BTreeMap<TaskId, String>)> {
        let mut dirs: BTreeMap<PathBuf, (Option<Branch>, BTreeMap<TaskId, String>)> =
            BTreeMap::new();
        let mut ask = |workdir: Option<Workdir>, task: Option<&Task>| {
            let Some(workdir) = workdir.filter(|w| w.limb == limb) else {
                return;
            };
            let (branch, agents) = dirs.entry(workdir.dir).or_default();
            if let Some(task) = task {
                if branch.is_none() {
                    *branch = workdir.branch;
                }
                agents.insert(task.id, task.name.clone());
            }
        };
        for call in self.open.calls.iter().filter_map(|c| self.calls.get(c)) {
            if call.limb == Some(limb) && call.dispatched.is_some_and(|d| d.first_to.is_some()) {
                let caller = call.call.caller.task().and_then(|t| self.tasks.get(&t));
                ask(caller.and_then(|t| self.workdir(t)), None);
            }
        }
        for task in self.live() {
            if task.life != Life::Starting {
                ask(self.workdir(task), Some(task));
            }
            if !self.preceded(task) {
                ask(self.destination(task), Some(task));
            }
        }
        dirs
    }

    /// [`State::limb_rows`] but the watermarks.
    fn wanted_of(&self, limb: LimbId) -> BTreeMap<LimbKey, LimbRow> {
        let mut rows: BTreeMap<LimbKey, LimbRow> = BTreeMap::new();
        for id in self.open.calls.iter() {
            let Some(c) = self.calls.get(id).filter(|c| c.limb == Some(limb)) else {
                continue;
            };
            let Some(first_sent_to) = c.dispatched.and_then(|d| d.first_to) else {
                continue;
            };
            let caller = c.call.caller.task();
            let dir = (caller.and_then(|t| self.workdir(self.tasks.get(&t)?)))
                .filter(|w| w.limb == limb)
                .map(|w| w.dir);
            let set = caller.and_then(|t| self.set_for(limb, t, &c.call.tool));
            let row = LimbRow::Call {
                call: c.call.clone(),
                stopping: c.stopping.map(|s| s.deadline),
                first_sent_to,
                owner: Some(c.owner),
                dir,
                set,
                backgrounded: c.moved_at(),
            };
            rows.insert(LimbKey::Call(*id), row);
        }
        if let Some(old) = self.legacy.get(&limb) {
            rows.insert(
                LimbKey::Definition,
                LimbRow::Definition(Defined::Legacy(old.clone())),
            );
            return rows;
        }
        if let Some(definition) = self.limbs.get(&limb) {
            rows.insert(
                LimbKey::Definition,
                LimbRow::Definition(Defined::Limb(definition.clone())),
            );
        }
        rows.extend(
            (self.workdirs(limb).into_iter()).map(|(dir, (branch, agents))| {
                (LimbKey::Workdir(dir), LimbRow::Workdir { branch, agents })
            }),
        );
        let mut known: Vec<Observation> = Vec::new();
        for context in self.live().filter_map(Task::context) {
            // Its own resources, and the outside things whose source it
            // holds the grant for, at their newest reading.
            let watches = |r: &ResourceKey| match r {
                ResourceKey::Limb { limb: of, .. } => *of == limb,
                ResourceKey::Outside(thing) => self.writer(&thing.source) == Some(limb),
            };
            for (resource, embodied) in (context.knows.iter()).filter(|(r, _)| watches(r)) {
                let version = self.resource(resource).map_or(embodied.has, |c| c.version);
                let observation = Observation {
                    resource: resource.clone(),
                    version,
                };
                if !known.contains(&observation) {
                    known.push(observation);
                }
            }
        }
        for observation in self.still_open(limb) {
            if !known.contains(&observation) {
                known.push(observation);
            }
        }
        if !known.is_empty() {
            rows.insert(LimbKey::Watch, LimbRow::Watch { known });
        }
        if let Some(by) = self.superseded(limb) {
            rows.insert(LimbKey::Superseded, LimbRow::Superseded { by });
        }
        for role in self.roles.values() {
            if role
                .source
                .as_ref()
                .is_some_and(|s| s.resource.limb() == Some(limb))
            {
                rows.insert(LimbKey::Role(role.id), LimbRow::Role(role.clone()));
            }
        }
        rows
    }

    /// The replica a limb is connected as under this brain, and since when.
    pub fn connected(&self, limb: LimbId) -> Option<(ReplicaId, Mark)> {
        match self.reach.get(&limb)? {
            Reached {
                reach: Reach::Connected { instance, .. },
                at,
            } => Some((*instance, *at)),
            Reached {
                reach: Reach::Lost | Reach::Failed { .. },
                ..
            } => None,
        }
    }

    /// What the brain last recorded of its connection to a limb.
    pub fn reach(&self, limb: LimbId) -> Option<&Reach> {
        Some(&self.reach.get(&limb)?.reach)
    }

    /// Why a limb's process ended before it connected, if its last one did.
    pub fn failed(&self, limb: LimbId) -> Option<&str> {
        match &self.reach.get(&limb)?.reach {
            Reach::Failed { why } => Some(why),
            _ => None,
        }
    }

    pub fn resource(&self, key: &ResourceKey) -> Option<&Current> {
        self.resources.get(key)
    }

    /// Whether the brain accepted `replica` as one of Max's faces.
    pub fn is_face(&self, replica: ReplicaId) -> bool {
        self.faces.contains(&replica)
    }

    /// When a finished task counts as first shown to Max since it last
    /// finished: the earliest [`Fact::Shown`] of it since then, or when it
    /// finished, if that was more than [`crate::attention::FOLD_UNSHOWN`]
    /// before any face first said `Shown`: nothing could say so of it then,
    /// and unshown it would have folded by then, so the history a brain
    /// had before its faces said `Shown` folds as seen rather than new.
    /// `None` while it runs, and while it is not shown.
    pub fn shown(&self, task: TaskId) -> Option<Timestamp> {
        let t = self.tasks.get(&task)?;
        if !matches!(t.life, Life::Done { .. }) {
            return None;
        }
        let before = |first: &Timestamp| t.since.0 + crate::attention::FOLD_UNSHOWN < first.0;
        (self.shown.get(&task).filter(|at| **at >= t.since).copied())
            .or_else(|| self.showing.filter(before).map(|_| t.since))
    }

    /// The task whose page `task` works on: its nearest ancestor that is
    /// not a fork, since a fork is its source doing a step.
    pub fn page_of(&self, task: TaskId) -> TaskId {
        let mut at = task;
        while let Some(Origin::Fork { from }) = self.tasks.get(&at).map(|t| &t.origin) {
            if !self.tasks.contains_key(from) {
                break;
            }
            at = *from;
        }
        at
    }

    /// A task's page, once it has one.
    pub fn page(&self, task: TaskId) -> Option<&Page> {
        self.pages.get(&task)
    }

    /// What `task` wears: its wearer's look, once it has been given one.
    pub fn look(&self, task: TaskId) -> Option<&Look> {
        self.tasks.get(&self.wearer(task))?.look.as_ref()
    }

    /// The task whose look `task` wears: itself, or for a fork, a resume or
    /// an aside, its source's, since each carries on its source's context.
    fn wearer(&self, mut task: TaskId) -> TaskId {
        loop {
            match self.tasks.get(&task).map(|t| &t.origin) {
                Some(Origin::Fork { from } | Origin::Resume { from } | Origin::Aside { from }) => {
                    task = *from
                }
                _ => return task,
            }
        }
    }

    /// The wearer above `task` in its area: its owner's.
    fn wears_under(&self, task: TaskId) -> Option<TaskId> {
        self.owner(task).map(|o| self.wearer(o))
    }

    /// The wearers from `task` up to the top of its area, `task` first.
    fn area_line(&self, task: TaskId) -> Vec<TaskId> {
        let mut line = vec![task];
        while let Some(up) = self.wears_under(line[line.len() - 1]) {
            if line.contains(&up) {
                break;
            }
            line.push(up);
        }
        line
    }

    /// The look the harness gives `task`, a wearer with none yet; `None`
    /// while the top of its area has none.
    ///
    /// An area is a chat Max started and everything under it. Its top is
    /// given the theme no live area wears, else the one worn least
    /// recently, so areas look as unlike each other as the themes allow;
    /// everything under it wears the same theme. Each takes the lowest
    /// identity slot no live task wearing that theme holds, so the agents
    /// on the map at once wear the slots the art made most distinct.
    pub fn look_for(&self, task: TaskId) -> Option<Look> {
        let up = self.area_line(task);
        let top = *up.last().expect("a line holds its task");
        let theme = match top == task {
            true => self.least_worn(),
            false => self.look(top)?.theme.clone(),
        };
        let held: BTreeSet<u8> = (self.live_wearers().into_iter())
            .filter_map(|w| self.tasks.get(&w)?.look.as_ref())
            .filter(|l| l.theme == theme)
            .map(|l| l.identity.slot)
            .collect();
        let slot = (0..=u8::MAX).find(|s| !held.contains(s)).unwrap_or(0);
        // Each step down, the child's place among its siblings by creation.
        let line = (up.windows(2).rev())
            .map(|pair| {
                let (child, parent) = (pair[0], pair[1]);
                let mut siblings: Vec<&Task> = (self.tasks.values())
                    .filter(|t| matches!(t.origin, Origin::Fresh { .. }))
                    .filter(|t| self.wears_under(t.id) == Some(parent))
                    .collect();
                siblings.sort_by_key(|t| t.created.seq);
                siblings.iter().position(|t| t.id == child).unwrap_or(0) as u32
            })
            .collect();
        Some(Look {
            theme,
            identity: Identity {
                slot,
                seed: task,
                root: top,
                line,
            },
        })
    }

    /// The theme for a new area: one no live task wears, else the one worn
    /// least recently; the earlier in [`THEMES`] on a tie.
    fn least_worn(&self) -> String {
        let live = self.live_wearers();
        let mut worn: BTreeMap<&str, (i64, usize)> = BTreeMap::new();
        for t in self.tasks.values() {
            let Some(look) = &t.look else { continue };
            let e = worn.entry(look.theme.as_str()).or_default();
            match live.contains(&t.id) {
                false => e.0 = e.0.max(t.since.0),
                true => (e.0, e.1) = (i64::MAX, e.1 + 1),
            }
        }
        let at = |name: &str| worn.get(name).copied().unwrap_or_default();
        let pick = (THEMES.iter().enumerate()).min_by_key(|(i, name)| (at(name), *i));
        pick.expect("there are themes").1.to_string()
    }

    /// The wearers of the live tasks: a finished chat whose resume runs
    /// still wears its look on the map.
    fn live_wearers(&self) -> BTreeSet<TaskId> {
        self.live().map(|t| self.wearer(t.id)).collect()
    }

    /// The looks the brain should give now: each live task's wearer that
    /// has none, or the top of its area while that has none.
    fn looks_due(&self) -> BTreeSet<TaskId> {
        let mut due = BTreeSet::new();
        for t in self.live() {
            let w = self.wearer(t.id);
            let Some(wearer) = self.tasks.get(&w) else {
                continue;
            };
            if wearer.look.is_some() || !matches!(wearer.origin, Origin::Fresh { .. }) {
                continue;
            }
            let top = *self.area_line(w).last().expect("a line holds its task");
            due.insert(match self.look(top) {
                Some(_) => w,
                None => top,
            });
        }
        due
    }

    /// What reached the design keeper, each with what has happened to it.
    pub fn feedback(&self) -> impl Iterator<Item = (&FeedbackId, &Vec<FeedbackEvent>)> {
        self.feedback.iter()
    }

    pub fn draft(&self, id: DeliveryId) -> Option<&Draft> {
        self.drafts.get(&id)
    }

    /// Every draft, sent or not, in id order.
    pub fn drafts(&self) -> impl Iterator<Item = &Draft> {
        self.drafts.values()
    }

    /// Until when the account is limited, if it is at `now`.
    pub fn limited(&self, now: Timestamp) -> Option<Timestamp> {
        self.limit().filter(|until| *until > now)
    }

    /// Until when the account was last limited: it is while that is ahead.
    pub fn limit(&self) -> Option<Timestamp> {
        self.limited_until
    }

    /// Since when the account waits for a sign-in ([`Hold::SignedOut`]).
    pub fn signed_out(&self) -> Option<Timestamp> {
        self.signed_out
    }

    /// The cap the brain was launched under.
    pub fn cap(&self) -> Cap {
        self.launch.as_ref().map(|(_, l)| l.cap).unwrap_or_default()
    }

    /// Until when the account is held at Max's cap, if it is at `now`: the
    /// newest reading of the plan's usage ([`State::quota`]) has a window
    /// at or over its cap that has not reset, and the latest of those
    /// resets is when. A window that names no reset holds for five hours
    /// from its reading. The cap is compared as a fraction, as the headers
    /// report it: 0.57 * 100.0 is 56.99999999999999, so a window at
    /// exactly 57% would pass a cap of 57 compared in percent. Only a
    /// response's headers are a reading here, not the usage Max asks for
    /// at the gauges, and nothing sends while every task waits. A
    /// [`Fact::LimitLifted`] drops the reading, which the reset made stale.
    pub fn capped(&self, now: Timestamp) -> Option<Timestamp> {
        self.cap_lifts().filter(|until| *until > now)
    }

    /// When the newest reading stops holding the account at Max's cap, if
    /// it has a window at or over it: it holds while that is ahead
    /// ([`State::capped`]).
    pub fn cap_lifts(&self) -> Option<Timestamp> {
        let cap = self.cap();
        let ended = self.quota()?;
        let quota = ended.quota.as_ref()?;
        let over = |window: &Option<Window>, cap: Option<u8>| {
            let (window, cap) = (window.as_ref()?, cap?);
            let until = window
                .resets
                .unwrap_or(Timestamp(ended.at.at.0 + 5 * 60 * 60 * 1000));
            (window.used >= f64::from(cap) / 100.0).then_some(until)
        };
        over(&quota.five_hour, cap.five_hour).max(over(&quota.seven_day, cap.seven_day))
    }

    /// What every ready task waits on at `now`, if anything: a sign-in
    /// first, since it has no end of its own, then the plan's own limit,
    /// then Max's cap.
    pub fn hold(&self, now: Timestamp) -> Option<Hold> {
        match self.signed_out {
            Some(since) => Some(Hold::SignedOut { since }),
            None => (self.limited(now).map(|until| Hold::Limited { until }))
                .or_else(|| self.capped(now).map(|until| Hold::Capped { until })),
        }
    }

    /// Whether the task faces Max, and so holds the [`crate::limb::MAX`]
    /// set: it is user-facing, or an autonomous fork or resume of one that
    /// does, which continues a context whose root holds it.
    pub fn faces_max(&self, task: TaskId) -> bool {
        let Some(t) = self.tasks.get(&task) else {
            return false;
        };
        match (t.mode, &t.origin) {
            (Mode::UserFacing, _) => true,
            (Mode::Standing, _) => false,
            (Mode::Autonomous, Origin::Fork { from } | Origin::Resume { from }) => {
                self.faces_max(*from)
            }
            (Mode::Autonomous, _) => false,
        }
    }

    /// The task that owns this one: the caller of its scope's spawn. `None`
    /// in Max's scope.
    pub fn owner(&self, task: TaskId) -> Option<TaskId> {
        match self.tasks.get(&task)?.scope {
            Scope::Max => None,
            Scope::Spawn(call) => self.call_owner(call),
        }
    }

    /// What `other` is to `of`, when they can tell each other things: `of`'s
    /// owner, an agent `of` started (a chat it opened for Max among them),
    /// or, when both are Max's live chats, a peer. Max and a standing task
    /// are no one's kin. Whether a member is still running is the
    /// recipient's to say, as for every message.
    pub fn kin(&self, of: TaskId, other: TaskId) -> Option<Kin> {
        let (a, b) = (self.tasks.get(&of)?, self.tasks.get(&other)?);
        if of == other || a.mode == Mode::Standing || b.mode == Mode::Standing {
            return None;
        }
        if self.starter(of) == Some(other) {
            return Some(Kin::Owner);
        }
        if self.starter(other) == Some(of) {
            return Some(Kin::Member);
        }
        let chat = |t: &Task| t.scope == Scope::Max && t.mode == Mode::UserFacing && !t.is_done();
        (chat(a) && chat(b)).then_some(Kin::Peer)
    }

    /// The task that started this one: its owner, or the agent that opened
    /// it for Max.
    fn starter(&self, task: TaskId) -> Option<TaskId> {
        let t = self.tasks.get(&task)?;
        match t.scope {
            Scope::Spawn(_) => self.owner(task),
            Scope::Max => t.by.and_then(|c| self.call_owner(c)),
        }
    }

    /// Who told a message delivery, and what it is to the task it told.
    /// `None` for anything else delivered.
    pub fn teller(&self, delivered: &Delivered) -> Option<(TaskId, Kin)> {
        let Content::Message(message) = &delivered.delivery.content else {
            return None;
        };
        let from = self.call_owner(message.call)?;
        Some((from, self.kin(delivered.delivery.to, from)?))
    }

    /// The task a call belongs to now ([`Owner`]): its agent, or the task it
    /// was passed to. `None` for Max's: his own, and what was passed to him.
    pub fn call_owner(&self, call: CallId) -> Option<TaskId> {
        match self.calls.get(&call)?.owner {
            Owner::Task(task) => Some(task),
            Owner::Max => None,
        }
    }

    /// How many tokens the task's context holds after its last response
    /// ([`crate::model_call::Usage::context`]), unless a compaction has
    /// replaced that context since: the head is its carry, or the report
    /// after it.
    pub fn context_used(&self, task: &Task) -> Option<u64> {
        let used = self.last_turn(task.id)?.usage?.context();
        let replaced = task
            .head()
            .is_some_and(|h| self.compacted(h).is_some() || self.reported(h));
        (!replaced).then_some(used)
    }

    /// The task's last model call to end.
    pub fn last_request(&self, task: TaskId) -> Option<&ModelCallRecord> {
        self.model_calls.get(&self.last_requested(task)?)
    }

    pub fn last_requested(&self, task: TaskId) -> Option<ModelCallId> {
        self.open.last_turn.get(&task).copied()
    }

    /// How the task's last model call to end, ended.
    pub fn last_turn(&self, task: TaskId) -> Option<&Ended> {
        self.last_request(task)?.ended.as_ref()
    }

    /// The last report of the account's quota.
    pub fn quota(&self) -> Option<&Ended> {
        self.model_calls
            .get(self.open.quota.as_ref()?)?
            .ended
            .as_ref()
    }

    /// The tasks in a scope, in order of creation.
    pub fn members(&self, scope: Scope) -> impl Iterator<Item = &Task> {
        let ids = self.open.scopes.get(&scope).map_or(&[][..], Vec::as_slice);
        ids.iter().filter_map(|id| self.tasks.get(id))
    }

    /// Whether Max has paused the task: the newest of what he said about
    /// pausing it or any of its ancestors, with the task he said it on.
    /// `None` when nothing pauses it.
    pub fn pause(&self, task: TaskId) -> Option<(Pause, TaskId)> {
        let mut newest: Option<(Paused, TaskId)> = None;
        let mut next = Some(task);
        while let Some(id) = next {
            if let Some(said) = self.tasks.get(&id).and_then(|t| t.pause)
                && newest.is_none_or(|(n, _)| said.at > n.at)
            {
                newest = Some((said, id));
            }
            next = self.owner(id);
        }
        newest
            .filter(|(said, _)| said.pause != Pause::Off)
            .map(|(said, id)| (said.pause, id))
    }

    /// Whether nothing new of the task's own may start now, because Max
    /// paused it: no request, and no dispatch of its calls. An abandoned
    /// task's tidy-up turn runs paused or not.
    fn gated(&self, task: &Task) -> bool {
        self.pause(task.id).is_some() && !matches!(task.drain(), Some(Draining::Abandoning(_)))
    }

    /// Where a live task is in its loop, to whoever acts on it or shows it:
    /// the phase its records left it in, except that one ready with nothing
    /// to say is waiting. Max taking his words back leaves it so, its last
    /// turn over and nothing new since.
    fn phase<'a>(&self, task: &'a Task) -> Option<&'a Phase> {
        let phase = task.phase()?;
        if *phase != Phase::Ready || task.drain().is_some() || task.wakes() || task.news(self) {
            return Some(phase);
        }
        // A request is owed for a mandate not sent yet, and after a move.
        let context = task.context()?;
        if context.head == context.start || context.moved.is_some() {
            return Some(phase);
        }
        Some(match self.interrupted(context.head) {
            Some(Draining::Stopping) => &Phase::Stopped,
            _ if !self.finished_turn(context.head) => phase,
            _ if task.mode == Mode::UserFacing && !task.closes() => &Phase::AwaitingMax,
            // Its next turn is what finishes it, once nothing it started runs.
            _ if task.closes() && task.background.is_empty() => phase,
            _ => &Phase::Listening,
        })
    }

    /// The limbs a task needs now: those hosting its tool sets, and its
    /// working directory's. A new root is made from these.
    fn hosts(&self, task: &Task) -> BTreeSet<LimbId> {
        let mut limbs: BTreeSet<LimbId> = self.sets_of(task).into_iter().map(|(_, l)| l).collect();
        limbs.extend(self.workdir(task).map(|w| w.limb));
        limbs
    }

    /// The directory the task's next new root is for: the one it moves to,
    /// or else its own.
    fn destination(&self, task: &Task) -> Option<Workdir> {
        task.moving.clone().or_else(|| self.workdir(task))
    }

    /// Whether calls written with what starts or moves the task still run,
    /// so its directory may not be there yet. A fresh agent takes its turn
    /// among its parent's calls as another call to the machine would: it
    /// starts once those written before its spawn on its limb have ended,
    /// but for any that only runs in the background. A task moves once its
    /// round is over.
    pub fn preceded(&self, task: &Task) -> bool {
        match (&task.life, task.scope) {
            (Life::Starting, Scope::Spawn(spawn)) => {
                let limb = self.workdir(task).map(|w| w.limb);
                limb.is_some()
                    && (self.earlier(self.agent_call(spawn)))
                        .any(|(id, c)| c.settled.is_none() && c.limb == limb && !self.held(id))
            }
            (Life::Live(_), _) => {
                task.moving.is_some() && matches!(task.phase(), Some(Phase::Acting(_)))
            }
            _ => false,
        }
    }

    /// Why the task's working directory could not be made, as its limb's
    /// current connection found.
    fn unmade(&self, task: &Task) -> Option<&str> {
        let workdir = self.destination(task).filter(|_| !self.preceded(task))?;
        let (_, since) = self.connected(workdir.limb)?;
        match self.prepared(workdir.limb, &workdir.dir)? {
            Readied {
                prepared: Prepared::Failed { why },
                at,
            } if at.seq >= since.seq => Some(why),
            _ => None,
        }
    }

    /// The limbs a task waits on before a new root, each with why its last
    /// process failed or its directory could not be made: each hosting its
    /// tool sets that is not [reached](State::reached), and that of the
    /// directory the root is for while what makes it still runs
    /// ([`State::preceded`]), or it has not been ready since the limb's
    /// current connection.
    fn unready(&self, task: &Task) -> Vec<(LimbId, Option<String>)> {
        let workdir = self.destination(task);
        let mut waits = Vec::new();
        for limb in self.hosts(task) {
            if !self.reached(limb) {
                waits.push((limb, self.failed(limb).map(str::to_owned)));
                continue;
            }
            let Some(workdir) = workdir.as_ref().filter(|w| w.limb == limb) else {
                continue;
            };
            if self.preceded(task) {
                waits.push((limb, None));
                continue;
            }
            let since = self.connected(limb).map(|(_, mark)| mark.seq);
            match self.prepared(limb, &workdir.dir) {
                Some(Readied {
                    prepared: Prepared::Ready { .. },
                    at,
                }) if since.is_some_and(|since| at.seq >= since) => {}
                Some(Readied {
                    prepared: Prepared::Failed { why },
                    ..
                }) => waits.push((limb, Some(why.clone()))),
                _ => waits.push((limb, None)),
            }
        }
        waits
    }

    /// Whether a ready task that is moving waits for the directory it moves
    /// to. One that cannot be made does not hold it: it stays where it is,
    /// and is told why.
    fn arriving(&self, task: &Task) -> bool {
        task.moving.is_some() && self.unmade(task).is_none() && !self.unready(task).is_empty()
    }

    /// Whether the brain can use a limb now: the brain itself, or a limb on
    /// a machine connected to it that has described itself on that
    /// connection.
    fn reached(&self, limb: LimbId) -> bool {
        match self.runs(limb) {
            Some(Runs::Brain) => true,
            Some(Runs::Process) => match (self.connected(limb), self.described.get(&limb)) {
                (Some((_, since)), Some(described)) => described.at.seq >= since.seq,
                _ => false,
            },
            Some(Runs::Nothing) | None => false,
        }
    }

    /// Whether words wait for the task's next request: Max's, a turn one of
    /// his acts asks for, or an agent's message. Each waits its grace for
    /// the round to end by itself, Max's [`HEARD_AFTER`] and a message
    /// [`TOLD_AFTER`]: given `now`, the shortest grace of those that have
    /// waited it, and otherwise of any.
    fn spoken_to(&self, task: &Task, now: Option<Timestamp>) -> Option<u64> {
        (task.pending.iter())
            .filter_map(|p| match p {
                Input::Delivery(d) => self.deliveries.get(d),
                _ => None,
            })
            .filter_map(|d| match (&d.by, &d.delivery.content) {
                (Author::Max, _) => Some((d, HEARD_AFTER)),
                (_, Content::Message(_)) => Some((d, TOLD_AFTER)),
                _ => None,
            })
            .filter(|(d, grace)| {
                now.is_none_or(|now| now >= crate::cancel::deadline(d.at.at, *grace))
            })
            .map(|(_, grace)| grace)
            .min()
    }

    /// The members of the spawn `call` that wait to hear from its task: each
    /// in a `wait` naming nothing, not even a time. A wait on them, or a round
    /// on the spawn, would close a circle, so it ends at once instead.
    pub fn listening(&self, call: CallId) -> Vec<&Task> {
        let waits_for_words = |t: &&Task| match t.phase() {
            Some(Phase::Acting(step)) => step.outstanding.iter().any(|c| {
                (self.calls.get(c))
                    .and_then(|r| r.waits.as_ref())
                    .is_some_and(|w| w.on.is_empty() && !w.timed)
            }),
            _ => false,
        };
        self.members(Scope::Spawn(call))
            .filter(waits_for_words)
            .collect()
    }

    /// The calls of the task's round the brain moves to the background now
    /// ([`Todo::Background`]): its held calls ([`State::held`]) and a spawn
    /// with a member waiting to hear from it ([`State::listening`]) at once;
    /// each that has had the words' grace since it was made, once words
    /// have waited as long for the round to end by itself
    /// ([`State::spoken_to`]), so a quick call made after they came (a last
    /// response's report among them) ends in its own time; while Max
    /// interrupts it, its spawns, whose scopes his interrupt never stops.
    /// Never a fresh context's attachments, and never a wait, which words
    /// settle instead ([`Todo::Settle`]).
    fn backgrounds(&self, task: &Task, now: Timestamp) -> Vec<CallId> {
        let Some(Phase::Acting(step)) = task.phase() else {
            return Vec::new();
        };
        if step.response.is_none() {
            return Vec::new();
        }
        let now_due = |c: CallId| self.held(c) || !self.listening(c).is_empty();
        match task.drain() {
            None => {
                let grace = self.spoken_to(task, Some(now));
                (step.outstanding.iter())
                    .filter(|c| {
                        now_due(**c)
                            || grace.is_some_and(|grace| {
                                self.calls.get(*c).is_none_or(|r| {
                                    r.waits.is_none()
                                        && now >= crate::cancel::deadline(r.made.at, grace)
                                })
                            })
                    })
                    .copied()
                    .collect()
            }
            Some(Draining::ToMax | Draining::Stopping) => (step.outstanding.iter())
                .filter(|c| self.open.scopes.contains_key(&Scope::Spawn(**c)) || self.held(**c))
                .copied()
                .collect(),
            // Every call of the round at once, but a wait, which his words
            // settle instead.
            Some(Draining::Interrupting) => (step.outstanding.iter())
                .filter(|c| self.calls.get(*c).is_none_or(|r| r.waits.is_none()))
                .copied()
                .collect(),
            Some(_) => Vec::new(),
        }
    }

    /// Max's words to the task that no request has read yet, oldest first.
    /// What an aside the brain opened for them took with it, in records
    /// from before his words reached a waiting task directly; and, of a
    /// finished task, what Max wrote to it after it was done, which goes
    /// up to its owner with its result.
    pub fn unread_words(&self, task: &Task) -> Vec<(DeliveryId, ValueId)> {
        (task.pending.iter())
            .filter_map(|p| match p {
                Input::Delivery(id) => self.deliveries.get(id),
                _ => None,
            })
            .filter_map(|d| match (&d.by, &d.delivery.content) {
                (Author::Max, Content::Words(words)) => Some((d.delivery.id, *words)),
                _ => None,
            })
            .collect()
    }

    /// Whether Max said `words` to `task` and one of its requests has read
    /// them.
    pub fn read_words(&self, task: &Task, words: ValueId) -> bool {
        let his = |d: &DeliveryId| {
            self.deliveries.get(d).is_some_and(|d| {
                d.delivery.to == task.id
                    && d.by == Author::Max
                    && d.delivery.content == Content::Words(words)
            })
        };
        (self.model_calls.values())
            .filter(|m| m.call.task == task.id)
            .flat_map(|m| &m.call.renders)
            .any(|r| matches!(&r.from, Rendered::Delivery(d) if his(d)))
    }

    /// Messages to the task that no request has read yet, oldest first: of
    /// a finished task, what its owner told it after it was done, which goes
    /// back to the owner with its result.
    pub fn unread_messages(&self, task: &Task) -> Vec<&Delivered> {
        (task.pending.iter())
            .filter_map(|p| match p {
                Input::Delivery(id) => self.deliveries.get(id),
                _ => None,
            })
            .filter(|d| matches!(d.delivery.content, Content::Message(_)))
            .collect()
    }

    /// Whether `created` is the aside Max's unread words to a task opened
    /// once it waited on a scope: his, with the first of them as its
    /// mandate, which the brain stated for him in records from before his
    /// words reached a waiting task directly ([`Todo::Background`]).
    fn carries_words(&self, created: &Created) -> bool {
        let Origin::Aside { from } = created.origin else {
            return false;
        };
        let Mandate {
            text,
            brief,
            quotes,
        } = &created.mandate;
        self.tasks
            .get(&from)
            .is_some_and(|source| self.unread_words(source).first().map(|(_, w)| w) == Some(text))
            && created.by.is_none()
            && brief.is_none()
            && quotes.is_empty()
    }

    /// Whether a call waits undispatched because Max paused the task whose
    /// work it is. His own calls are never withheld.
    fn withheld(&self, call: CallId) -> bool {
        (self.call_owner(call))
            .and_then(|t| self.tasks.get(&t))
            .is_some_and(|t| self.gated(t))
    }

    /// A tool use is acted on only once its response is complete and its
    /// task is acting on it.
    fn acting_on(&self, id: CallId, call: &Call) -> bool {
        match call.caller {
            // Its round's, or moved out of it to the background.
            Caller::Agent { task, .. } => self.tasks.get(&task).is_some_and(|t| {
                t.background.contains(&id)
                    || matches!(t.phase(), Some(Phase::Acting(step)) if step.outstanding.contains(&id))
            }),
            _ => true,
        }
    }

    /// Whether the brain owes `id` its dispatch now: its limb can take it
    /// and its task is acting on it. Between a response's end and its calls
    /// reaching their limbs, the task waits on the brain.
    fn owes_dispatch(&self, id: CallId, record: &CallRecord) -> bool {
        let Some(limb) = record.limb else {
            return false;
        };
        let due = match self.runs(limb) {
            None | Some(Runs::Nothing) => false,
            // It only reads, so one an earlier brain was running is run again.
            Some(Runs::Brain) if self.reruns(record) => record
                .dispatched
                .is_none_or(|d| (self.launch.as_ref()).is_some_and(|(l, _)| d.last.seq < l.seq)),
            Some(Runs::Brain) => record.dispatched.is_none(),
            Some(Runs::Process) => self.connected(limb).is_some() && record.dispatched.is_none(),
        };
        due && self.acting_on(id, &record.call) && !self.withheld(id) && !self.behind(id, record)
    }

    /// Whether a call waits for an earlier one of its response: a [`RUN`] or
    /// a [`PRESENT`] for every one before it, any call for a [`RUN`] before
    /// it, since a program may do anything the calls around it do, and any
    /// for a wait before it ([`CallRecord::waits`]), since what is written
    /// after a wait is for once it is over. A wait for words alone, once
    /// sent, holds nothing up: what follows it may be all that would ever
    /// end it. A [`WAIT`] itself waits for each before it to have been sent,
    /// since it may name work they start. One moved to the background holds up only those moved there with it, so
    /// their order stands when Max's words move a round out.
    fn behind(&self, id: CallId, record: &CallRecord) -> bool {
        let whole = [RUN, PRESENT].contains(&record.call.tool.as_str());
        (self.earlier(id))
            .filter(|(_, c)| {
                let waits = (c.waits.as_ref()).is_some_and(|w| w.timed || !w.on.is_empty());
                let waiting = record.call.tool == WAIT || c.call.tool == WAIT;
                let unsent = waiting && c.dispatched.is_none();
                whole || waits || unsent || c.call.tool == RUN
            })
            .any(|(_, c)| {
                c.settled.is_none()
                    && (c.backgrounded.is_none() || c.moved_at() == record.moved_at())
            })
    }

    /// The calls written before `id` in its response, in order.
    pub fn earlier(&self, id: CallId) -> impl Iterator<Item = (CallId, &CallRecord)> {
        (self.open.made_in.get(&id))
            .and_then(|m| self.model_calls.get(m))
            .into_iter()
            .flat_map(|response| &response.calls)
            .take_while(move |c| **c != id)
            .filter_map(|c| Some((*c, self.calls.get(c)?)))
    }

    /// Whether a run's program has calls that have not settled.
    fn calling(&self, record: &CallRecord) -> bool {
        record.calls.iter().any(|c| self.open.calls.contains(c))
    }

    /// The run whose program made `call`, if one did.
    fn run_of(&self, call: CallId) -> Option<CallId> {
        match self.calls.get(&call)?.call.caller {
            Caller::Program { run, .. } => Some(run),
            _ => None,
        }
    }

    /// Whether the brain owes any of a round's calls its dispatch.
    fn dispatching(&self, step: &Step) -> bool {
        step.outstanding
            .iter()
            .any(|id| (self.call(*id)).is_some_and(|record| self.owes_dispatch(*id, record)))
    }

    /// Whether none of a round's outstanding calls has started: none is
    /// dispatched or has a scope of tasks. A paused task's round rests in the
    /// brain like this until he resumes it.
    fn unsent(&self, step: &Step) -> bool {
        step.outstanding.iter().all(|id| {
            self.call(*id).is_none_or(|r| r.dispatched.is_none())
                && !self.open.scopes.contains_key(&Scope::Spawn(*id))
        })
    }

    /// What a task is waiting on.
    pub fn waiting_on(&self, task: TaskId) -> Option<Waiting> {
        let t = self.tasks.get(&task)?;
        let since = t.since;
        let phase = match &t.life {
            Life::Starting => {
                return Some(Waiting::Starting {
                    limbs: self.unready(t),
                    since,
                });
            }
            Life::Done { .. } => return Some(Waiting::Done { since }),
            Life::Live(_) => self.phase(t)?,
        };
        Some(match phase {
            Phase::Ready if self.gated(t) => Waiting::Paused { since },
            Phase::Ready if self.arriving(t) => Waiting::Starting {
                limbs: self.unready(t),
                since,
            },
            Phase::Ready => Waiting::Ready { since },
            Phase::Thinking(call) => {
                let sent = self.model_calls.get(call)?;
                Waiting::Model {
                    call: *call,
                    since: sent.sent.at,
                    streaming: sent.first_byte.is_some(),
                }
            }
            Phase::Acting(step) if self.gated(t) && self.unsent(step) => Waiting::Paused { since },
            Phase::Acting(step) if self.dispatching(step) => Waiting::Brain { since },
            Phase::Acting(step) => Waiting::Calls {
                calls: step.outstanding.clone(),
                since,
            },
            Phase::AwaitingMax => Waiting::Max {
                background: t.background.clone(),
                since: t.owed_since().unwrap_or(since),
            },
            Phase::Listening => Waiting::Listening {
                background: t.background.clone(),
                since,
            },
            Phase::Stopped => Waiting::Stopped { since },
        })
    }

    /// Max's queue, oldest first: every live task facing him, whose move is
    /// his.
    pub fn queue(&self) -> Vec<Queued> {
        let mut queued: Vec<Queued> = self
            .live()
            .filter_map(|t| {
                let facing = matches!(self.phase(t), Some(Phase::AwaitingMax | Phase::Stopped));
                Some(Queued {
                    task: t.id,
                    since: t.owed_since().or(facing.then_some(t.since))?,
                })
            })
            .collect();
        queued.sort_by_key(|q| q.since);
        queued
    }

    /// What a task's context embodies that has moved since, and that it has
    /// not been told of: the next request's notice.
    pub fn stale(&self, task: &Task) -> Vec<Stale> {
        task.context()
            .into_iter()
            .flat_map(|c| c.knows.iter())
            .filter_map(|(resource, known)| {
                let current = self.resources.get(resource)?;
                let moved = current.version != known.has && Some(current.version) != known.told;
                moved.then(|| Stale {
                    resource: resource.clone(),
                    has: known.has,
                    now: current.version,
                    by: current.by,
                    content: current.content,
                    wakes: current.wakes,
                })
            })
            .collect()
    }

    /// Everything the brain should do now.
    ///
    /// Restart is not a mode: it is read off the brain's positions. A request
    /// sent before the current [`Launched`] with no end was lost. A call to
    /// a limb on a machine is due once its limb is connected and it has not been
    /// dispatched, so a restart of the brain, of the limb, or of the network
    /// between them resends none: the limb is shipped its whole view again,
    /// and answers each row from its own record.
    pub fn todo(&self, now: Timestamp) -> Vec<Todo> {
        let launch = self.launch.as_ref().map(|(mark, _)| mark.seq);
        let lost = |sent: &ModelCallRecord| {
            sent.ended.is_none() && launch.is_some_and(|l| sent.sent.seq < l)
        };
        let mut todo: Vec<Todo> = self
            .open
            .model_calls
            .iter()
            .filter(|id| self.model_calls.get(*id).is_some_and(lost))
            .map(|id| Todo::Lost(*id))
            .collect();
        if self.signed_out.is_some() {
            todo.push(Todo::SignIn);
        }
        let mut readers: BTreeMap<CallId, Vec<&Task>> = BTreeMap::new();
        let mut needed: BTreeSet<LimbId> = BTreeSet::new();
        let mut starting = Vec::new();
        for task in self.live() {
            for call in task.awaited() {
                readers.entry(call).or_default().push(task);
            }
            if task.life == Life::Starting {
                if self.unready(task).is_empty() {
                    starting.push(Todo::Root(task.id));
                } else if task.scope != Scope::Max
                    && let Some(why) = self.unmade(task)
                {
                    starting.push(Todo::Unmade(task.id, why.to_owned()));
                }
            }
            needed.extend(self.hosts(task));
            let lingering = task.closes()
                && !task.background.is_empty()
                && !self.open.lingered.contains(&task.id);
            match (self.phase(task), task.drain()) {
                (Some(Phase::Listening), None) if lingering => {
                    todo.push(Todo::Linger(task.id));
                }
                (Some(Phase::Ready), None)
                    if !self.gated(task) && self.hold(now).is_none() && !self.arriving(task) =>
                {
                    todo.push(Todo::Send(task.id));
                }
                // The tidy-up turn: asked for once, then sent, paused or not.
                (Some(Phase::Ready), Some(Draining::Abandoning(s))) if !s.hard => {
                    if !s.told {
                        todo.push(Todo::Tidy(task.id));
                    } else if self.hold(now).is_none() {
                        todo.push(Todo::Send(task.id));
                    }
                }
                // Every request but a tidy-up turn's.
                (Some(Phase::Thinking(call)), Some(drain))
                    if !self.model_calls.get(call).is_some_and(lost)
                        && !matches!(drain, Draining::Abandoning(s) if s.tidying && !s.hard) =>
                {
                    todo.push(Todo::Cut(*call));
                }
                _ => {}
            }
            let backgrounds = self.backgrounds(task, now);
            if !backgrounds.is_empty() {
                todo.push(Todo::Background(task.id, backgrounds));
            }
            if let Some(Draining::Abandoning(s)) = task.drain()
                && !s.hard
                && now >= s.deadline
            {
                todo.push(Todo::Expire(task.id));
            }
        }
        // In the order they were made, so a limb is sent one response's
        // calls in the order the model wrote them.
        let mut open: Vec<(&CallId, &CallRecord)> = (self.open.calls.iter())
            .filter_map(|id| self.calls.get(id).map(|record| (id, record)))
            .collect();
        open.sort_by_key(|(_, record)| record.made.seq);
        for (id, record) in open {
            if let Some(wait) = &record.waits {
                if self.wait_due(*id, wait) {
                    todo.push(Todo::Settle(*id));
                }
                continue;
            }
            let readers =
                (readers.get(&self.run_of(*id).unwrap_or(*id))).map_or(&[][..], Vec::as_slice);
            if self.open.scopes.contains_key(&Scope::Spawn(*id)) {
                let owner = self
                    .call_owner(*id)
                    .and_then(|o| self.tasks.get(&o))
                    .and_then(Task::drain);
                let live: Vec<&Task> = self
                    .members(Scope::Spawn(*id))
                    .filter(|m| !m.is_done())
                    .collect();
                if live.is_empty() {
                    todo.push(Todo::Settle(*id));
                } else if self.stopped_for(*id, readers) {
                    let due = |m: &&&Task| match (m.drain(), owner) {
                        (Some(Draining::Abandoning(m)), Some(Draining::Abandoning(o))) => {
                            !m.hard && m.deadline > o.deadline
                        }
                        (drain, _) => !ends(drain),
                    };
                    todo.extend(live.iter().filter(due).map(|m| Todo::Abandon(m.id)));
                }
                continue;
            }
            let Some((limb, runs)) = record.limb.and_then(|l| Some((l, self.runs(l)?))) else {
                todo.push(Todo::Unroutable(*id));
                continue;
            };
            needed.insert(limb);
            let connection = self.connected(limb).map(|(_, mark)| mark.seq);
            if self.stopped_for(*id, readers) {
                let due = match (&record.dispatched, runs) {
                    (None, _) => true,
                    // A program is gone once its calls are.
                    (Some(_), Runs::Brain) if record.routes.is_some() => !self.calling(record),
                    (Some(_), Runs::Process) => match connection {
                        Some(_) => record.stopping.is_none_or(|s| {
                            needed_by(readers).is_some_and(|by| s.deadline > by.max(s.asked.at))
                        }),
                        None => true,
                    },
                    (Some(_), _) => false,
                };
                if due {
                    todo.push(Todo::Interrupt(*id));
                }
                continue;
            }
            if self.owes_dispatch(*id, record) {
                todo.push(Todo::Dispatch(*id));
            }
        }
        needed.extend(self.reading_limbs());
        let connect = needed
            .into_iter()
            .filter(|l| self.runs(*l) == Some(Runs::Process) && self.connected(*l).is_none());
        todo.extend(connect.map(Todo::Connect));
        todo.extend(starting);
        todo.extend(self.looks_due().into_iter().map(Todo::Look));
        // A brain shutting down starts nothing, and cuts what it has not
        // been able to finish by its deadline.
        if let Some(deadline) = self.shutdown {
            todo.retain(|t| {
                !matches!(
                    t,
                    Todo::Send(_) | Todo::Dispatch(_) | Todo::Root(_) | Todo::Connect(_)
                )
            });
            if now >= deadline {
                for task in self.live() {
                    if let Some(Phase::Thinking(call)) = task.phase()
                        && !self.model_calls.get(call).is_some_and(lost)
                        && !todo.contains(&Todo::Cut(*call))
                    {
                        todo.push(Todo::Cut(*call));
                    }
                }
            }
        }
        todo
    }

    /// By when every task reading the call needs it gone: the latest of
    /// their stops' deadlines, or `None` where one has none (an interrupt, a
    /// failure), when the brain's grace applies.
    pub fn stop_by(&self, call: CallId) -> Option<Timestamp> {
        needed_by(&self.readers(call))
    }

    /// The live tasks reading a call ([`Task::awaited`]), or, for a
    /// program's, its run.
    fn readers(&self, call: CallId) -> Vec<&Task> {
        let call = self.run_of(call).unwrap_or(call);
        self.live().filter(|t| t.awaits(call)).collect()
    }

    /// Whether a call is stopped: nothing of it starts any more, and what
    /// runs of it, a spawn's members included, is to end. Its owner said so
    /// ([`CallEvent::Abandon`]), or every live task reading it is stopping
    /// in a way that stops it. The one answer to this question.
    pub fn stopped(&self, call: CallId) -> bool {
        self.stopped_for(call, &self.readers(call))
    }

    /// [`State::stopped`], of a call whose readers are at hand.
    ///
    /// Max's stop and his interrupt end the round, not background work, and
    /// his stop moves a round's spawn to the background
    /// ([`Todo::Background`]) rather than end it. Abandoning a task ends
    /// both, but for the calls of its tidy-up turn, until its deadline.
    /// Max's own calls are never stopped for an agent.
    fn stopped_for(&self, id: CallId, readers: &[&Task]) -> bool {
        let Some(record) = self.calls.get(&id) else {
            return false;
        };
        if record.abandoned {
            return true;
        }
        if let Caller::Program { run, .. } = record.call.caller {
            return self.stopped_for(run, readers);
        }
        if record.call.caller.owner() == Owner::Max || readers.is_empty() {
            return false;
        }
        readers.iter().all(|t| match t.drain() {
            None | Some(Draining::Interrupting) => false,
            Some(Draining::ToMax | Draining::Stopping) => {
                matches!(t.phase(), Some(Phase::Acting(step)) if step.outstanding.contains(&id))
                    && !self.open.scopes.contains_key(&Scope::Spawn(id))
            }
            Some(Draining::Abandoning(s)) => !s.tidying || s.hard,
            Some(Draining::Failing(_)) => true,
        })
    }
}

fn needed_by(readers: &[&Task]) -> Option<Timestamp> {
    let deadlines = readers.iter().map(|t| match t.drain() {
        Some(Draining::Abandoning(s)) => Some(s.deadline),
        _ => None,
    });
    deadlines.collect::<Option<Vec<_>>>()?.into_iter().max()
}

/// Whether `id`, which `record` creates, is `record`'s own event: an id is
/// made only by the fact that creates its thing.
fn minted(id: EventId, record: &Stated) -> Result<(), Rejected> {
    if id == record.event {
        Ok(())
    } else {
        Err(Rejected::Minted)
    }
}
