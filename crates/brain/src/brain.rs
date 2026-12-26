//! The loop: act on each item of the to-do list, commit what happened,
//! repeat.

use std::any::TypeId;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use harness_core::build::{BuildId, FoldId, Launch, Launched};
use harness_core::call::{Call, CallEvent, Caller, Outcome, Output, Owner, Until, Wait};
use harness_core::context::{Entry, EntryId, Message, Note, Rendered, Role, Span};
use harness_core::delivery::{Content, Delivery, Prompt};
use harness_core::fact::{Batch, Fact, Refusal, Taken};
use harness_core::id::{
    CallId, DeliveryId, Digest, LimbId, ModelCallId, ReplicaId, TaskId, Time, Timestamp, ToolUseId,
    ValueId,
};
use harness_core::legacy::LimbKind;
use harness_core::limb::{
    BROWSER, Defined, Hello, Host, Instruction, Limb, LimbKey, LimbRow, Offer, Prepared, Reach,
    SHELL, ToolSet, WORKSPACE, Workdir, kind, normal,
};
use harness_core::live::Live;
use harness_core::message;
use harness_core::model_call::{Cap, Ending, ModelCall, ModelCallEvent, Usage, Window};
use harness_core::redaction::{Mask, Matcher};
use harness_core::role::Tuning;
use harness_core::schema::{self, Record};
use harness_core::state::{State, TailRows, Todo};
use harness_core::task::{
    Abandoner, Compaction, Created, Drain, Draining, Input, Mandate, Mode, Move, Onto, Origin,
    Outcome as TaskOutcome, Scope, Start as TaskStart, Stuck, Task, TaskEvent,
};
use harness_core::value::Bytes;
use harness_face_web::{Feed, Folded, Running, Storing};
use harness_fetch::Page;
use harness_substrate::{Error, Folding, Publisher, Schema, View, What as Said};

use crate::attempt::{Acted, Held};
use crate::gate::Passed;
use crate::laps::{self, Laps};
use crate::link::{self, Conn, Wire};
use crate::process::{self, Ended, Process};
use harness_provider::{Client, Finished, Found, LoginError, Progress, ToolUse};
use harness_runtime::{Cancel, signals};
use harness_store::Store;

use crate::redacting::Redacting;
use crate::seeding::Seeding;
use crate::{looks, programs, redacting, roles};
use harness_program::meta::{self, How, Started, Waited};
use harness_program::onward::{Onward, onward};
use harness_program::run::{self, RUN};
use harness_program::settings::{self, SETTINGS, SETTINGS_READ, SETTINGS_WRITE};
use harness_program::{
    carry, filter, history, kept, limit, max, open, page, policy, redact, render, web,
};

/// How long the loop sleeps when nothing arrives: the resolution of backoff
/// and fan-out timing.
const TICK: Duration = Duration::from_millis(250);

/// How long the brain waits before attaching again to a limb it could not
/// reach.
const RESTART: Duration = Duration::from_secs(30);

/// How often the brain reads the plan's usage while the account's limit
/// holds every task, to learn of a reset before its time.
const LIMIT_CHECK: Duration = Duration::from_secs(10 * 60);

/// What reaches the loop from the threads it started, from its limbs'
/// links, and from faces.
pub enum Event {
    Link(Conn, link::Said),
    FirstByte(ModelCallId),
    Finished(ModelCallId, Result<Finished, harness_provider::Error>),
    /// A reading of the plan's usage, for Max's call, or for the brain's
    /// own while the account's limit holds.
    Usage(Option<CallId>, Result<BTreeMap<String, Window>, String>),
    /// What sending a waiting agent's last request again used, or why it
    /// failed ([`crate::warming`]).
    Refreshed(ModelCallId, Result<Usage, String>),
    /// A signal asking the brain's process to stop.
    Signal(libc::c_int),
    /// The role files as they read now, or why they cannot be read.
    Roles(Result<Vec<roles::File>, String>),
    /// A record from one of Max's tabs.
    Tab(Box<Record>),
    /// What the program of a `run` call said.
    Program(CallId, programs::Said),
    /// What a look-up found.
    Looked(CallId, looks::Looked),
    /// How the sweep of some redactions ended.
    Swept(Vec<CallId>, redacting::Ended),
    /// The page a `read` of a web address asked for, or why there is none.
    Fetched(CallId, Result<Page, String>),
    /// What an agent's web search found, with the model that searched, or
    /// why there is nothing.
    Searched(CallId, Result<(Found, String), String>),
}

/// The loop's inbox, made before the brain so a face can hold its sender.
pub struct Inbox {
    events: Sender<Event>,
    inbox: Receiver<Event>,
}

impl Inbox {
    pub fn new() -> Inbox {
        let (events, inbox) = mpsc::channel();
        Inbox { events, inbox }
    }

    /// Where Max's tabs' records go: the brain, which includes each.
    pub fn include(&self) -> Box<dyn Fn(Record) + Send + Sync> {
        let events = self.events.clone();
        Box::new(move |record| {
            let _ = events.send(Event::Tab(Box::new(record)));
        })
    }

    /// Have `SIGINT`, `SIGTERM` and `SIGHUP` reach the brain as events: the
    /// first shuts it down gracefully, the next at once.
    pub fn signals(&self) -> Result<(), String> {
        let events = self.events.clone();
        let stops = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP, HANDOVER];
        signals::forward(&stops, move |s| {
            let _ = events.send(Event::Signal(s));
        })
        .map_err(|e| format!("signals: {e}"))
    }
}

/// One limb's link, while it is connected.
struct Link {
    conn: Conn,
    replica: ReplicaId,
    wire: Wire,
    publisher: Publisher<LimbKey, LimbRow, Refusal>,
    /// Its watermark rows as last published, which the next share.
    tails: TailRows,
    /// How it connected, until it first speaks: recorded then, so a limb
    /// that says hello and fails before it can serve (its directory cannot
    /// be made) leaves only why.
    unsaid: Option<Reach>,
}

/// The face a brain serves.
pub struct Face {
    /// Handed the state after each change.
    pub folds: Sender<Folded>,
    /// The text of what was said, which its `/find` and agents' `history`
    /// calls search alike.
    pub index: Arc<history::Index>,
    /// Told while a record is being stored.
    pub storing: Storing,
}

/// One brain: the decider of everything its replicas say.
pub struct Brain {
    pub(crate) decider: schema::Brain<Store>,
    pub(crate) seeding: Seeding,
    pub(crate) face: Face,
    pub(crate) client: Arc<Client>,
    pub(crate) events: Sender<Event>,
    inbox: Receiver<Event>,
    /// The programs running here, by their `run` call.
    pub(crate) programs: HashMap<CallId, programs::Running>,
    /// The fetches and web searches running here, by the call that asked.
    pub(crate) fetches: HashMap<CallId, crate::fetches::Running>,
    /// The requests sent again of those due it now ([`crate::warming`]).
    pub(crate) warming: BTreeSet<ModelCallId>,
    /// The look-ups running here.
    pub(crate) looks: HashSet<CallId>,
    /// What agents may take out of the history, and the sweep under way.
    pub(crate) redacting: Redacting,
    /// The step of the loop under way.
    laps: Laps,
    /// Each request's streamed events, for the face.
    pub(crate) feed: Feed,
    /// The limb the brain is, which runs the calls of its own tool sets.
    pub(crate) brain: LimbId,
    /// What its roles' models resolve against.
    pub(crate) models: roles::Models,
    /// The links to limbs this brain is making or has, by id, until their
    /// `attach` exits.
    limbs: HashMap<LimbId, Process>,
    /// When the brain last failed to reach a limb.
    failed: HashMap<LimbId, Instant>,
    /// The limbs whose link ended while they were superseded: their
    /// ending is a move to the build the brain starts, not a failure.
    moving: HashSet<LimbId>,
    /// The limbs connected now.
    links: HashMap<LimbId, Link>,
    /// The next number for a link, counting up from 1.
    attached: Conn,
    /// When the loop last looked for a wake: a time after which what the
    /// brain shows changes with no new fact.
    woke: Timestamp,
    /// When each pending `wake` falls due and each `wait`'s own time comes,
    /// read from its input once: the end of time for one that has none.
    due: HashMap<CallId, Timestamp>,
    /// When the brain last asked for the plan's usage itself, while the
    /// account's limit held every task.
    checked: Option<Instant>,
    /// Each request in flight: the thread that sends it, joined when it
    /// reports how it ended, and its stop.
    requests: HashMap<ModelCallId, (Cancel, JoinHandle<()>)>,
    started: Instant,
    /// Whether its shutdown hands over to the next build ([`HANDOVER`]).
    handing_over: bool,
    /// When it was asked to hand over, until it shuts down for that
    /// ([`Brain::leave`]).
    leaving: Option<Instant>,
    /// What ends its limbs, once it is stopped for good
    /// ([`crate::process::stop`]).
    ending: Vec<Child>,
    /// The acts refused lately.
    pub(crate) held: Held,
}

/// The signal that shuts the brain down as [`SIGTERM`](libc::SIGTERM)
/// does, then hands over to the build `relaunch` named
/// ([`crate::handover`]).
pub const HANDOVER: libc::c_int = libc::SIGUSR2;

/// What a launch says first: its [`Launched`], and the brain's own limb and
/// the limb on its machine, defined anew where their offers changed.
/// Computed from the folded state without being said, so a gate can check
/// it before anything is written.
pub struct Opening {
    facts: Vec<Fact>,
    brain: LimbId,
    /// The role files the brain reads.
    roles: Option<PathBuf>,
}

impl Opening {
    /// What a launch on `state` says first, at `at`, its record's time,
    /// reading the role files in `roles`, or where the last launch read
    /// them; `signed_out` is whether the brain would send on a claude.ai
    /// login and the harness has none.
    pub fn of(
        state: &State,
        at: Time,
        roles: Option<&Path>,
        offered: &[Offer],
        signed_out: bool,
        cap: Cap,
    ) -> Result<Opening, String> {
        let mut facts = vec![Fact::Launched(Launched {
            build: own_build()?,
            source: crate::SOURCE.parse().ok(),
            limbs: limb_builds(),
            how: launch_how(state),
            cap,
        })];
        // Signed out with nothing refused yet: wait for a sign-in now.
        if signed_out && state.signed_out().is_none() {
            facts.push(Fact::SignedOut);
        }
        let roles = match roles {
            Some(dir) => Some(
                dir.canonicalize()
                    .map_err(|e| format!("the roles {dir:?}: {e}"))?,
            ),
            // Where the last launch read them.
            None => (state.brain().and_then(|b| b.offer(roles::SET)))
                .and_then(roles::Settings::of)
                .map(|s| s.dir),
        };
        let id = |facts: &Vec<Fact>, found: Option<&Limb>| {
            found.map_or_else(|| LimbId(at.event(facts.len() as u32)), |l| l.id)
        };
        let limb = brain_limb(id(&facts, state.brain()), roles.as_deref());
        let brain = define(state, &mut facts, limb);
        let found = state.limbs().find(|l| l.host == Host::Local);
        let limb = local_limb(id(&facts, found), found, roles.as_deref(), offered)?;
        define(state, &mut facts, limb);
        Ok(Opening {
            facts,
            brain,
            roles,
        })
    }

    /// The role files the launch reads.
    pub fn roles(&self) -> Option<&Path> {
        self.roles.as_deref()
    }

    /// `state` once this is said at `at`, or why the state refuses it.
    pub fn said(&self, state: &State, at: Time) -> Result<State, Refusal> {
        let mut state = state.clone();
        let batch = Batch {
            values: Vec::new(),
            facts: self.facts.clone(),
        };
        let clock = now();
        let folding = Folding {
            here: at,
            clock,
            at,
            said_clock: clock,
            said: &batch,
        };
        schema::Harness::fold(&mut state, folding)?;
        Ok(state)
    }
}

impl Brain {
    /// Launch on what `decider` folded: say `opening`, start reading the
    /// role files, and listen for limbs. What the last brain left in flight
    /// is on the to-do list.
    pub fn launch(
        Passed { decider, opening }: Passed,
        seeding: Seeding,
        face: Face,
        client: Arc<Client>,
        models: roles::Models,
        Inbox { events, inbox }: Inbox,
        feed: Feed,
    ) -> Brain {
        let Opening {
            facts,
            brain,
            roles,
        } = opening;
        let mut brain = Brain {
            decider,
            seeding,
            face,
            client,
            events,
            inbox,
            programs: HashMap::new(),
            fetches: HashMap::new(),
            warming: BTreeSet::new(),
            looks: HashSet::new(),
            redacting: Redacting::default(),
            laps: Laps::begin(),
            feed,
            brain,
            models,
            limbs: HashMap::new(),
            failed: HashMap::new(),
            moving: HashSet::new(),
            links: HashMap::new(),
            attached: 1,
            woke: now(),
            due: HashMap::new(),
            checked: None,
            requests: HashMap::new(),
            started: Instant::now(),
            handing_over: false,
            leaving: None,
            ending: Vec::new(),
            held: Held::default(),
        };
        let _ = brain.append(Batch {
            values: Vec::new(),
            facts,
        });
        // What its limbs still run prints on.
        for (call, _) in brain.state().open_calls() {
            brain.feed.start(Running::Call(call));
        }
        match roles {
            Some(dir) => brain.watch_roles(dir),
            None => errln!("harness-brain: no role files: a new database needs --roles"),
        }
        brain
    }

    /// Read the role files on a thread of their own, which hands each new
    /// reading to the loop.
    fn watch_roles(&self, dir: PathBuf) {
        let (events, offered) = (self.events.clone(), self.models.offered.clone());
        thread::spawn(move || {
            roles::watch(&dir, &offered, |read| {
                events.send(Event::Roles(read)).is_ok()
            });
        });
    }

    /// Bring the roles up to the role files as they read now. A reading
    /// refused, by the loader or the state, changes nothing, and says why:
    /// the brain runs on with the roles it had.
    fn roles(&mut self, read: Result<Vec<roles::File>, String>) {
        let batch = read.map_err(|why| vec![why]).and_then(|files| {
            let state = self.state();
            let current: Vec<&harness_core::role::Role> = state.roles().collect();
            let offered = state.limbs().flat_map(|l| &l.offers);
            let at = self.decider.next();
            let gone = |key: &harness_core::resource::ResourceKey| {
                (state.resource(key))
                    .is_some_and(|now| now.version == harness_core::resource::Version::Gone)
            };
            roles::batch(
                &files,
                &current,
                gone,
                offered,
                &self.models,
                self.brain,
                at,
            )
        });
        let refused = match batch {
            Ok(batch) if batch.facts.is_empty() => return,
            Ok(batch) => self.say(batch).map_err(|why| vec![format!("{why:?}")]),
            Err(whys) => Err(whys),
        };
        for why in refused.err().into_iter().flatten() {
            errln!("harness-brain: the role files: {why}");
        }
    }

    /// Run until a signal has shut the brain down.
    pub fn run(&mut self) {
        loop {
            self.leave();
            if self.down() {
                self.fetches.clear();
                return;
            }
            self.reap();
            let _ = self.pass_limits();
            self.lap("tidying");
            self.work();
            self.ring();
            self.end_waits();
            self.lap("ending waits");
            self.run_programs();
            self.lap("running programs");
            self.run_fetches();
            self.wake();
            self.check_limit();
            self.keep_warm();
            // Its last seed, or none, is decided once it has drained.
            match self.state().shutdown() {
                None => {
                    self.sweep_redactions();
                    self.seeding.tend(&self.decider);
                }
                Some(_) => {
                    self.face.index.stop();
                    self.redacting.stop();
                }
            }
            self.lap("keeping its seed");
            let mut next = match self.inbox.recv_timeout(TICK) {
                Ok(event) => Some(event),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => unreachable!("the brain holds a sender"),
            };
            self.laps = Laps::begin();
            while let Some(event) = next {
                let doing = laps::event(&event);
                self.handle(event);
                self.lap(doing);
                next = self.inbox.try_recv().ok();
            }
        }
    }

    fn lap(&mut self, doing: &str) {
        self.laps.lap(|| doing.to_owned());
    }

    pub(crate) fn state(&self) -> &State {
        self.decider.state()
    }

    /// Show the state again when one of its wakes has passed since the last
    /// look, so a rate limit ending or a sweep falling late reaches the face
    /// and the limbs with no new fact.
    fn wake(&mut self) {
        let now = now();
        // Not a range: two looks in one millisecond, or the wall clock
        // stepping back, would make its start pass its end, and it panics.
        let passed = (self.state().wakes().iter()).any(|&w| self.woke < w && w <= now);
        self.woke = now;
        if passed {
            self.publish();
        }
    }

    fn work(&mut self) {
        let now = now();
        for todo in self.state().todo(now) {
            // An earlier item may have moved this one on.
            if !self.held.has(&todo) && self.state().todo(now).contains(&todo) {
                self.lap("looking for work");
                self.attempt(todo.clone(), |brain| brain.act(todo.clone(), now));
                self.laps.lap(|| laps::todo(self.decider.state(), &todo));
            }
        }
        self.lap("looking for work");
    }

    fn act(&mut self, todo: Todo, now: Timestamp) -> Acted {
        match todo {
            Todo::Connect(limb) => self.connect(limb),
            Todo::Root(task) => self.root(task),
            Todo::Unmade(task, why) => self.fail_task(task, why),
            Todo::Send(task) => self.send(task, now),
            Todo::Lost(request) => self.fact(Fact::ModelCall(
                request,
                ModelCallEvent::Ended {
                    ending: Ending::Lost,
                    usage: None,
                    quota: None,
                },
            )),
            Todo::Dispatch(call) => self.dispatch(call),
            Todo::Unroutable(call) => {
                let made = self.call(call).clone();
                let task = made.caller.task().and_then(|t| self.state().task(t));
                let said = match task.and_then(Task::context) {
                    Some(c) => open::unrouted(&c.binding, &made.tool, &self.value(made.input)),
                    None => format!("There is no tool `{}` in this context.", made.tool),
                };
                self.fail_call(call, &said)
            }
            Todo::Interrupt(call) => self.interrupt(call),
            Todo::Cut(request) => {
                if let Some((cancel, _)) = self.requests.get(&request) {
                    cancel.now();
                }
                Ok(())
            }
            Todo::Abandon(task) => self.stop_member(task),
            Todo::Tidy(task) => self.prompt(task, Prompt::Tidy),
            Todo::Expire(task) => self.fact(Fact::Task(task, TaskEvent::Expired)),
            Todo::Settle(call) => {
                match self.state().call(call).is_some_and(|c| c.waits.is_some()) {
                    true => self.settle_wait(call, false),
                    false => self.settle_scope(call),
                }
            }
            Todo::Background(_, calls) => {
                // A held call an agent named with `background` starts under
                // that name, as any other does, and its own then settles.
                let named = |id: &CallId| {
                    let call = self.state().call(*id).map(|c| c.call.clone())?;
                    let started = meta::started(&call.tool, &self.value(call.input)).ok()??;
                    matches!(call.caller, Caller::Agent { .. }).then_some((*id, started))
                };
                if let Some((id, started)) = calls.iter().find_map(named) {
                    return self.start(id, started);
                }
                self.append(Batch {
                    values: Vec::new(),
                    facts: (calls.into_iter())
                        .map(|call| Fact::Call(call, CallEvent::Backgrounded))
                        .collect(),
                })
            }
            Todo::Linger(task) => self.prompt(task, Prompt::Lingering),
            Todo::Look(task) => match self.state().look_for(task) {
                Some(look) => self.say_task(task, TaskEvent::Looked(look)),
                None => Ok(()),
            },
            Todo::SignIn => match self.client.login().signed_in() {
                Ok(true) => self.fact(Fact::SignedIn),
                _ => Ok(()),
            },
        }
    }

    /// Move to the background the calls that reached their time limit, which
    /// their limbs keep running ([`limit`]).
    fn pass_limits(&mut self) -> Acted {
        let facts: Vec<Fact> = (limit::moves(self.state()).into_iter())
            .map(|call| Fact::Call(call, CallEvent::Backgrounded))
            .collect();
        if facts.is_empty() {
            return Ok(());
        }
        self.append(Batch {
            values: Vec::new(),
            facts,
        })
    }

    /// Ask a task for a turn.
    fn prompt(&mut self, to: TaskId, prompt: Prompt) -> Acted {
        self.fact(Fact::Delivery(Delivery {
            id: DeliveryId(self.decider.next().event(0)),
            to,
            content: Content::Prompt(prompt),
        }))
    }

    /// Stop a member of a scope whose owner is stopping, with three quarters
    /// of the time the owner has left, so the owner has the rest for its
    /// own tidy-up turn after its members' reports are in.
    fn stop_member(&mut self, task: TaskId) -> Acted {
        let state = self.state();
        let owner = state.owner(task).and_then(|o| state.task(o));
        let within = match owner.and_then(Task::drain) {
            Some(Draining::Abandoning(s)) if s.hard => 0,
            Some(Draining::Abandoning(s)) => policy::share(now(), s.deadline),
            _ => policy::ms(policy::MEMBER_STOP),
        };
        let stop = Drain::Abandon {
            by: Abandoner::Owner,
            within,
            said: None,
        };
        self.say_task(task, TaskEvent::Drain(stop))
    }

    // Shutting down.

    /// A signal to stop the brain's process: the first commits a shutdown
    /// that lets the requests in flight finish until its deadline, the next
    /// brings the deadline to now. Asked to hand over, it first
    /// [leaves](Brain::leave), unless it is asked twice. Tasks are not stopped: the next launch
    /// carries them on. A stop wins over a handover, whichever came first:
    /// a next build would never hear of it. When the machine is going down
    /// too, little time is left ([`policy::MACHINE_DRAIN`]).
    fn signal(&mut self, signal: libc::c_int) {
        let again = self.state().shutdown().is_some();
        self.handing_over = signal == HANDOVER && (self.handing_over || !again);
        if self.handing_over && !again && self.leaving.is_none() {
            self.leaving = Some(Instant::now());
            errln!(
                "harness-brain: {}: shutting down once the requests in flight finish, in {}s at most; until then only Max's chats go on",
                signals::name(signal),
                policy::DRAIN.as_secs()
            );
            return;
        }
        self.leaving = None;
        let stopped = (signal == libc::SIGTERM).then(stopped_for_good).flatten();
        let within = match stopped {
            _ if again => Duration::ZERO,
            Some(Stopped::Machine) => policy::MACHINE_DRAIN,
            Some(Stopped::Unit) | None => policy::DRAIN,
        };
        let name = signals::name(signal);
        if again {
            errln!("harness-brain: {name} again: stopping now");
        } else {
            errln!(
                "harness-brain: {name}: shutting down; requests in flight have {}s to finish (again to stop now)",
                within.as_secs()
            );
        }
        let _ = self.fact(Fact::Shutdown {
            within: policy::ms(within),
        });
        if stopped.is_some() && self.ending.is_empty() {
            errln!("harness-brain: stopped for good, so its limbs stop too, with their calls");
            let limbs: Vec<LimbId> = (self.state().limbs().map(|l| l.id))
                .filter(|l| on_a_machine(self.state(), *l).is_some())
                .collect();
            for limb in limbs {
                match process::stop(limb) {
                    Ok(child) => self.ending.push(child),
                    Err(e) => errln!("limb {limb}: cannot stop it: {e}"),
                }
            }
        }
    }

    /// Shut down to hand over, once no request but those of Max's chats is in
    /// flight, or it has gone on for [`policy::LEAVING`]. Until then his chats
    /// send theirs as ever, so he waits for no other agent's response, and
    /// no other agent sends one ([`Brain::send`]), so it comes to an end.
    fn leave(&mut self) {
        let Some(asked) = self.leaving.map(|at| at.elapsed()) else {
            return;
        };
        let others = (self.requests.keys())
            .filter_map(|id| self.state().model_call(*id))
            .filter_map(|m| self.state().task(m.call.task))
            .any(|task| task.mode != Mode::UserFacing);
        if others && asked < policy::LEAVING {
            return;
        }
        self.leaving = None;
        let _ = self.fact(Fact::Shutdown {
            within: policy::ms(policy::DRAIN.saturating_sub(asked)),
        });
    }

    /// Whether its shutdown hands over to the next build.
    pub fn handing_over(&self) -> bool {
        self.handing_over
    }

    /// Finish with its seeds, once it has shut down: the last one if it
    /// stops for good, none if it hands over.
    pub fn finish_seeding(&mut self) {
        if self.handing_over {
            self.seeding.give_up();
        } else {
            self.seeding.finish(&self.decider);
        }
    }

    /// End its links to limbs, which run on, with their calls, for the
    /// next brain: what exiting does, for a brain that stays to hand over.
    pub fn detach(&mut self) {
        for (_, mut process) in self.limbs.drain() {
            process.end();
        }
    }

    /// Whether the brain has shut down: no request is left, or its
    /// deadline and the grace after it have passed, leaving a request that
    /// will not end to the process's exit. Its limbs run on, with their
    /// calls, for the next brain, unless it is stopped for good: then every
    /// one has ended.
    fn down(&mut self) -> bool {
        let Some(deadline) = self.state().shutdown() else {
            return false;
        };
        self.ending
            .retain_mut(|child| matches!(child.try_wait(), Ok(None)));
        self.ending.is_empty()
            && (now().0 >= deadline.0 + policy::ms(policy::HARD_WAIT) as i64
                || self.requests.is_empty())
    }

    // Limbs.

    /// Attach to a limb on a machine, starting it if it is not running (a
    /// limb from before limbs were per machine only if it is): it says
    /// hello once it is ready. Not while a link to it is made or being made, nor soon after the
    /// brain failed to reach it, nor while the brain shuts down.
    fn connect(&mut self, limb: LimbId) -> Acted {
        let recently = |at: &Instant| at.elapsed() < RESTART;
        if self.links.contains_key(&limb)
            || self.limbs.contains_key(&limb)
            || self.failed.get(&limb).is_some_and(recently)
            || self.state().shutdown().is_some()
        {
            return Ok(());
        }
        // The brain's own sets run in its own process.
        let Some((host, existing)) = on_a_machine(self.state(), limb) else {
            return Ok(());
        };
        if let Host::Ssh { destination } = host {
            let why = format!("on {destination}: limbs on other machines are not built yet");
            return self.unreached(limb, why);
        }
        let conn = self.attached;
        self.attached += 1;
        let events = self.events.clone();
        let said = move |conn, said| {
            let _ = events.send(Event::Link(conn, said));
        };
        match Process::attach(limb, existing, conn, self.feed.clone(), said) {
            Ok(process) => {
                self.limbs.insert(limb, process);
                Ok(())
            }
            Err(e) => {
                errln!("limb {limb}: cannot attach: {e}");
                self.unreached(limb, format!("cannot attach: {e}"))
            }
        }
    }

    /// The brain could not reach `limb`: try again after [`RESTART`], and
    /// record why, unless that is already the last thing recorded of it.
    fn unreached(&mut self, limb: LimbId, why: String) -> Acted {
        self.failed.insert(limb, Instant::now());
        if self.state().failed(limb) == Some(why.as_str()) {
            return Ok(());
        }
        self.fact(Fact::Reach {
            limb,
            reach: Reach::Failed { why },
        })
    }

    /// Let go of the links whose `attach` has ended, recording why of each
    /// that failed. A limb moving onto a new build is attached to again at
    /// once, but for one whose link would end the same way.
    fn reap(&mut self) {
        let ended: Vec<(LimbId, Ended)> = self
            .limbs
            .iter_mut()
            .filter_map(|(id, p)| Some((*id, p.ended()?)))
            .collect();
        for (limb, ended) in ended {
            self.limbs.remove(&limb);
            let moving = self.moving.remove(&limb);
            match ended {
                Ended::Left | Ended::Failed(_) if moving => {
                    let _ = self.connect(limb);
                }
                Ended::Left => {}
                Ended::Failed(why) | Ended::Refused(why) => {
                    if self.state().shutdown().is_none() {
                        let _ = self.unreached(limb, why);
                    }
                }
            }
        }
    }

    /// A limb connected as `hello.replica`: its records are the limb's from
    /// now on, and it is shipped a whole view.
    fn joined(&mut self, conn: Conn, hello: Hello, wire: Wire) {
        let Hello {
            limb,
            replica,
            build,
        } = hello;
        if on_a_machine(self.state(), limb).is_none() {
            return errln!("a link said it is limb {limb}, which is no limb on a machine here");
        }
        // Recorded again when the same replica runs another build: a limb
        // that moved onto a new build in its own process keeps its replica.
        let now = Reach::Connected {
            instance: replica,
            build,
        };
        let unsaid = (self.state().reach(limb) != Some(&now)).then_some(now);
        self.links.insert(
            limb,
            Link {
                conn,
                replica,
                wire,
                publisher: Publisher::default(),
                tails: TailRows::default(),
                unsaid,
            },
        );
        self.publish();
    }

    /// A record from link `conn`: the limb's, if the link is its current
    /// one, which is connected from its first record on.
    fn heard(&mut self, conn: Conn, record: Record) {
        let Some((&limb, link)) = self.links.iter_mut().find(|(_, l)| l.conn == conn) else {
            return;
        };
        if let Some(reach) = link.unsaid.take() {
            let _ = self.fact(Fact::Reach { limb, reach });
        }
        self.include(record);
    }

    /// A link ended. If it was its limb's current one, and it had spoken,
    /// the limb is lost until it connects again.
    fn left(&mut self, conn: Conn) {
        let Some(limb) = self
            .links
            .iter()
            .find_map(|(l, link)| (link.conn == conn).then_some(*l))
        else {
            return;
        };
        let link = self.links.remove(&limb).expect("found");
        errln!("limb {limb}: its link ended");
        if self.state().superseded(limb).is_some() {
            self.moving.insert(limb);
        }
        if link.unsaid.is_some() {
            return;
        }
        let _ = self.fact(Fact::Reach {
            limb,
            reach: Reach::Lost,
        });
    }

    /// The tool set `name` as `limb` gives it to a root of `task`: the
    /// brain's own as its code says, `meta` and `max` for the task's role; any other
    /// as its limb last described it. `None` for a set its limb has not
    /// described.
    fn tool_set(&self, task: &Task, name: &str, limb: LimbId) -> Option<ToolSet> {
        let state = self.state();
        if limb != self.brain {
            return state.described(limb)?.description.set(name).cloned();
        }
        let starts = || Some(startable(state, state.role(task.role)?));
        let dir = state.workdir(task).is_some();
        Some(match name {
            meta::SET => meta::set(self.brain, &starts()?, dir, state.faces_max(task.id)),
            max::SET => max::set(self.brain),
            web::SET => web::set(),
            history::SET => history::set(self.brain),
            // A set with nothing for an agent, such as `roles`.
            name => ToolSet {
                sight: Default::default(),
                name: name.to_owned(),
                instructions: Vec::new(),
                tools: Vec::new(),
            },
        })
    }

    /// A starting task's first root, once every limb it reaches has
    /// described itself.
    fn root(&mut self, id: TaskId) -> Acted {
        match self.restart(id)? {
            Some((start, values)) => self.moved(id, Move::Root(Box::new(start)), values),
            None => Ok(()),
        }
    }

    /// A new root for the task ([`Brain::start_of`]), or `None` while a limb
    /// has not described itself, or when it cannot be rendered: then the
    /// task fails.
    fn restart(&mut self, id: TaskId) -> Result<Option<(TaskStart, Vec<Bytes>)>, Refusal> {
        match self.start_of(id) {
            None => Ok(None),
            Some(Ok(start)) => Ok(Some(start)),
            Some(Err(why)) => {
                let way = "That is a fault in the harness or the role it runs as, not your words. Write anything to try again.";
                let way = way.to_owned();
                self.give_up_task(
                    id,
                    Stuck {
                        why,
                        said: None,
                        way,
                    },
                )
                .map(|()| None)
            }
        }
    }

    /// Give `id` up. A chat goes on being one, with everything under it: it
    /// waits for Max. Any other fails, and its owner hears why; so does a
    /// chat that has not begun, or is ending.
    pub(crate) fn give_up_task(&mut self, id: TaskId, stuck: Stuck) -> Acted {
        let chat = (self.state().task(id))
            .is_some_and(|t| t.mode == Mode::UserFacing && t.live().is_some() && !t.ends());
        match chat {
            true => self.say_task(id, TaskEvent::Stuck(stuck)),
            false => self.fail_task(id, stuck.whole()),
        }
    }

    pub(crate) fn fail_task(&mut self, id: TaskId, why: impl Into<String>) -> Acted {
        self.say_task(id, TaskEvent::Drain(Drain::Fail(why.into())))
    }

    /// What the task's working directory, or the one it is moving to, tells
    /// it: nothing, for a task with none; `None` while its limb has not tried
    /// to make it ready.
    fn instructions(&self, task: &Task) -> Option<&[Instruction]> {
        let state = self.state();
        let Some(w) = task.moving.clone().or_else(|| state.workdir(task)) else {
            return Some(&[]);
        };
        Some(match &state.prepared(w.limb, &w.dir)?.prepared {
            Prepared::Ready { instructions } => instructions,
            // Its files give it nothing, and its tools say why there.
            Prepared::Failed { .. } => &[],
        })
    }

    /// A new root for the task from its role's current version, its tool
    /// sets as their limbs describe them and the instructions of its working
    /// directory, or of the one it is moving to, with the bytes it names;
    /// `None` while a limb has not described a set or tried to make the
    /// directory ready.
    fn start_of(&self, id: TaskId) -> Option<Result<(TaskStart, Vec<Bytes>), String>> {
        let state = self.state();
        let task = state.task(id)?;
        let Some(role) = state.role(task.role) else {
            return Some(Err(format!("its role {} is not defined", task.role)));
        };
        let mut sets = Vec::new();
        for (name, limb) in state.sets_of(task) {
            sets.push((limb, self.tool_set(task, &name, limb)?));
        }
        let refs: Vec<(LimbId, &ToolSet)> = sets.iter().map(|(l, s)| (*l, s)).collect();
        let workdir = self.instructions(task)?;
        let prompt = String::from_utf8_lossy(&self.value(role.prompt)).into_owned();
        Some(
            render::root(
                harness_provider::IDENTITY,
                task.tuning.model(role),
                &prompt,
                &refs,
                workdir,
            )
            .map(|new| {
                let start = TaskStart {
                    root: new.root,
                    binding: new.binding,
                    observes: role.source.iter().cloned().chain(new.observes).collect(),
                    awaits: Vec::new(),
                    workdir: task.moving.clone(),
                };
                (start, new.values)
            }),
        )
    }

    /// Say a move of a task's head. Its limbs watch what it embodies
    /// through their rows.
    fn moved(&mut self, id: TaskId, movement: Move, values: Vec<Bytes>) -> Acted {
        self.append(Batch {
            values,
            facts: vec![Fact::Task(id, TaskEvent::Moved(movement))],
        })
    }

    /// Compact the task if the round of its compaction call is over: its
    /// context starts again where [`policy::keeps`] says, with what it
    /// packed. False when it packed nothing, or was told how compacting
    /// changed instead ([`carry::untold`]), or the state refused what it
    /// packed: it goes on with the context it has.
    fn compact(&mut self, task: &Task) -> Result<bool, Refusal> {
        let asked = task.pending.iter().find_map(|p| {
            let Input::Result(call) = *p else {
                return None;
            };
            let record = &self.state().call(call)?.call;
            if !meta::compacts(&record.tool)
                || self.state().has_compacted(call)
                || !matches!(
                    self.state().call(call)?.outcome(),
                    Some(Outcome::Completed(_))
                )
                || carry::told_changed(self.state(), &|v| self.value(v), call)
            {
                return None;
            }
            match meta::compaction(&record.tool, &self.value(record.input)) {
                Ok(meta::Ask::Compact(ask)) => Some((call, ask)),
                Ok(meta::Ask::How) => None,
                Err(why) => {
                    errln!("compaction call {call} was accepted but cannot compact: {why}");
                    None
                }
            }
        });
        let Some((call, ask)) = asked else {
            return Ok(false);
        };
        // A stopping task's tidy-up turn is its last: its report ends it,
        // and there is nothing to carry on into.
        if task.ends() && !(ask.report.is_some() && task.tidying()) {
            return Ok(false);
        }
        // A directory it cannot be moved to: it stays where it is, and its
        // carry says why.
        let unmoved = task.moving.as_ref().and_then(|w| {
            match &self.state().prepared(w.limb, &w.dir)?.prepared {
                Prepared::Failed { why } => Some((w.dir.clone(), why.clone())),
                Prepared::Ready { .. } => None,
            }
        });
        let refreshed;
        let task = match unmoved {
            Some(_) => {
                self.say_task(task.id, TaskEvent::Moving(None))?;
                refreshed = self.state().task(task.id).cloned();
                refreshed.as_ref().unwrap_or(task)
            }
            None => task,
        };
        let window = self.window(task);
        let state = self.state();
        // A compaction the build before accepted goes back where the agent's
        // instructions said it would.
        let untold = task.moving.is_none() && carry::untold(state, &|v| self.value(v), task);
        let checkpoint = policy::keeps(state, task, window)
            .or_else(|| policy::checkpoint(state, task).filter(|_| untold));
        let (onto, values) = match checkpoint {
            Some(at) => (Onto::Checkpoint(at), Vec::new()),
            None => match self.restart(task.id)? {
                None => return Ok(true),
                Some((start, values)) => (Onto::Fresh(Box::new(start)), values),
            },
        };
        let calls = round(self.state(), task, Some(call));
        let packed = Packed {
            why: carry::Why::Packed,
            by: Some(call),
            note: Some(&ask.note),
            calls: &calls,
            moved: match (&unmoved, &task.moving) {
                (Some((dir, why)), _) => Some(carry::Moved::Not { dir, why }),
                (None, Some(w)) => Some(carry::Moved::To(&w.dir)),
                (None, None) => None,
            },
        };
        let report = ask.report.map(|r| words(&r));
        Ok(self.compacted(task, packed, onto, values, report).is_ok())
    }

    /// State a compaction of `task` onto `onto`, opening with what it
    /// `packed`.
    fn compacted(
        &mut self,
        task: &Task,
        packed: Packed,
        onto: Onto,
        mut values: Vec<Bytes>,
        report: Option<Bytes>,
    ) -> Acted {
        let (at, binding) = match &onto {
            Onto::Checkpoint(at) => (Some(*at), task.context().map(|c| &c.binding)),
            Onto::Fresh(start) => (None, Some(&start.binding)),
        };
        let binding = binding.expect("only a task with a context compacts");
        let carry = carry::Carry {
            why: packed.why,
            at: now(),
            onto: at,
            binding,
            note: packed.note,
            calls: packed.calls,
            moved: packed.moved,
        };
        let turn = carry::carry(self.state(), &|v| self.value(v), &local, task, &carry);
        let content = render::blocks(&turn.blocks);
        let compaction = Compaction {
            by: packed.by,
            onto,
            carry: content.id(),
            renders: turn.renders,
            stands: report.is_some(),
            report: report.as_ref().map(Bytes::id),
        };
        values.push(content);
        values.extend(report);
        self.moved(task.id, Move::Compact(Box::new(compaction)), values)
    }

    /// Start `task`'s context again from a new root, for the harness's own
    /// reason `why`.
    fn afresh(&mut self, task: &Task, why: carry::Why) -> Acted {
        let Some((start, values)) = self.restart(task.id)? else {
            return Ok(());
        };
        let calls = round(self.state(), task, None);
        let packed = Packed {
            why,
            by: None,
            note: None,
            calls: &calls,
            moved: task.moving.as_ref().map(|w| carry::Moved::To(&w.dir)),
        };
        let onto = Onto::Fresh(Box::new(start));
        self.compacted(task, packed, onto, values, None)
    }

    /// How to pack for a compaction by `tool`, and what `task` has to pack.
    fn guide(&self, task: &Task, tool: &str) -> String {
        let state = self.state();
        let window = self.window(task);
        carry::guide(state, &|v| self.value(v), &local, window, task, tool)
    }

    /// How many tokens the task's model holds.
    fn window(&self, task: &Task) -> u64 {
        (self.state().role(task.role)).map_or(0, |role| {
            harness_provider::context_window(task.tuning.model(role))
        })
    }

    // Requests.

    fn send(&mut self, id: TaskId, now: Timestamp) -> Acted {
        let task = self.state().task(id).expect("a task to send for").clone();
        if self.leaving.is_some() && task.mode != Mode::UserFacing {
            return Ok(());
        }
        if self.compact(&task)? {
            return Ok(());
        }
        match onward(self.state(), &task) {
            Onward::Send { after } if after.is_some_and(|at| now < at) => return Ok(()),
            Onward::Send { .. } => {}
            Onward::Afresh(why) => return self.afresh(&task, why),
            Onward::Back { to, fail } => {
                self.moved(id, Move::Back { to }, Vec::new())?;
                return fail.map_or(Ok(()), |why| self.fail_task(id, why));
            }
            Onward::GiveUp(stuck) => return self.give_up_task(id, stuck),
        }
        if policy::hold(self.state(), &task, self.requests.keys().copied()) {
            return Ok(());
        }
        let Next { call, values, .. } = next(self.state(), &|v| self.value(v), &task, false);
        if values.iter().any(|v| v.0.len() > Bytes::LIMIT) {
            let most = Bytes::LIMIT >> 20;
            let why = format!(
                "what it was sent since its last turn is over {most} MiB, the most one turn holds"
            );
            let way = "Take back what you last sent, and send less at once.".into();
            return self.give_up_task(
                id,
                Stuck {
                    why,
                    said: None,
                    way,
                },
            );
        }

        let request = ModelCallId(self.decider.next().event(0));
        self.append(Batch {
            values,
            facts: vec![Fact::ModelCall(request, ModelCallEvent::Sent(call.clone()))],
        })?;

        let base: Vec<(EntryId, Entry)> = self
            .state()
            .context(call.base)
            .into_iter()
            .map(|(id, entry)| (id, entry.clone()))
            .collect();
        // As the directory's instructions are now: if they have changed in
        // number since the root was made, a little more or less is cached.
        let own = self.instructions(&task).map_or(0, <[_]>::len);
        let db = self.decider.storage().path().to_owned();
        let cancel = Cancel::new();
        let client = self.client.clone();
        let events = self.events.clone();
        let feed = self.feed.clone();
        let stop = cancel.clone();
        let thread = thread::spawn(move || {
            let base: Vec<(EntryId, &Entry)> = base.iter().map(|(id, e)| (*id, e)).collect();
            // It reads the whole context, megabytes of it with a few images.
            let send = |store: Store| {
                client.send(
                    &call,
                    &base,
                    own,
                    |id| store.value(id).ok().flatten(),
                    &stop,
                    |progress| match progress {
                        Progress::FirstByte => {
                            let _ = events.send(Event::FirstByte(request));
                        }
                        Progress::Text(chunk) => feed.push(Live::Model {
                            call: request,
                            chunk,
                        }),
                    },
                )
            };
            let finished = Store::read(&db)
                .map_err(|e| harness_provider::Error::Io(io::Error::other(e.to_string())))
                .and_then(send);
            let _ = events.send(Event::Finished(request, finished));
        });
        self.requests.insert(request, (cancel, thread));
        Ok(())
    }

    fn first_byte(&mut self, request: ModelCallId) {
        let _ = self.fact(Fact::ModelCall(request, ModelCallEvent::FirstByte));
    }

    fn finished(
        &mut self,
        request: ModelCallId,
        finished: Result<Finished, harness_provider::Error>,
    ) -> Acted {
        if let Some((_, thread)) = self.requests.remove(&request) {
            // Its last act was to send this event.
            thread.join().expect("a request's thread does not panic");
        }
        let task = self
            .state()
            .model_call(request)
            .expect("a request this brain sent")
            .call
            .task;
        let at = self.decider.next();
        let mut batch = Batch::default();
        let Finished {
            ending,
            value,
            usage,
            quota,
        } = finished.unwrap_or_else(|e| Finished {
            ending: match e {
                harness_provider::Error::Login(LoginError::SignedOut) => Ending::SignedOut,
                e => Ending::Failed {
                    status: None,
                    message: e.to_string(),
                    retry: None,
                    // It would be the same unusable request each time.
                    unreadable: matches!(e, harness_provider::Error::Request(_)),
                },
            },
            value: None,
            usage: None,
            quota: None,
        });
        if let (Ending::Responded { .. }, Some(content)) = (&ending, &value)
            && filter::stopped(&ending).is_none()
        {
            for (call, input) in self.tool_uses(task, content) {
                batch.values.push(input);
                let id = CallId(at.event(batch.facts.len() as u32));
                batch.facts.push(Fact::Call(id, CallEvent::Made(call)));
            }
        }
        batch.values.extend(value.map(Bytes::from));
        batch.facts.push(Fact::ModelCall(
            request,
            ModelCallEvent::Ended {
                ending,
                usage,
                quota,
            },
        ));
        self.append(batch)
    }

    /// A call for each tool use of a response, with its input's bytes: of the
    /// tool the use runs in the task's context ([`open::runs`]). Its limb is
    /// the context's binding's; a tool it does not route is answered as
    /// unroutable.
    fn tool_uses(&self, task: TaskId, content: &[u8]) -> Vec<(Call, Bytes)> {
        let context = self.state().task(task).and_then(Task::context);
        let runs = |name: String, input: &str| match context {
            Some(context) => open::runs(&context.binding, &name, input.as_bytes()),
            None => name,
        };
        harness_provider::tool_uses(content)
            .into_iter()
            .map(|ToolUse { id, name, input }| {
                let tool = runs(name, &input);
                let input = Bytes::from(input.as_str());
                let call = Call {
                    caller: Caller::Agent {
                        task,
                        tool_use: ToolUseId(id),
                    },
                    tool,
                    input: input.id(),
                    expects: Vec::new(),
                };
                (call, input)
            })
            .collect()
    }

    // Calls.

    fn dispatch(&mut self, id: CallId) -> Acted {
        if meta::cut_short(self.state(), &|v| self.value(v), id) {
            return self.fail_call(id, meta::CUT_SHORT);
        }
        let record = self.state().call(id).expect("a call to dispatch");
        let call = record.call.clone();
        let Some(limb) = record.limb else {
            return self.fail_call(id, "The harness routed this call nowhere.");
        };
        if let Some(instead) = removed(&call.tool) {
            return self.fail_call(id, instead);
        }
        let input = self.value(call.input);
        if self.state().resolve(limb) != Some(self.brain)
            && let Some(mask) = self.state().mask_in(&input)
        {
            let said = meta::masked(mask);
            return self.fail_call(id, &said);
        }
        let started = meta::started(&call.tool, &input);
        match (&call.caller, started) {
            (_, Ok(None)) | (Caller::Background { .. } | Caller::Max { .. }, _) => {}
            (Caller::Agent { .. }, Ok(Some(started))) => return self.start(id, started),
            (Caller::Agent { .. }, Err(why)) => {
                return self.fail_call(id, &format!("Not started: {why}."));
            }
            (Caller::Program { .. }, _) => {
                let said = "A program starts nothing in the `background`, and no chat for Max: start the call, and await it when you need it.";
                return self.fail_call(id, said);
            }
        }
        if self.state().resolve(limb) != Some(self.brain) {
            // The limb runs it from its row.
            return self.fact(Fact::Call(id, CallEvent::Dispatched));
        }
        // The brain's own sets are told apart by tool name: Max has only
        // his reading of the plan's usage, and agents have the rest.
        let tool = call.tool.as_str();
        let task = match call.caller.owner() {
            Owner::Max if tool == web::USAGE => {
                self.fact(Fact::Call(id, CallEvent::Dispatched))?;
                self.ask_usage(Some(id));
                return Ok(());
            }
            Owner::Max => {
                return self.fail_call(id, &format!("The harness offers Max no tool `{tool}`."));
            }
            Owner::Task(_) if tool == web::USAGE => {
                return self.fail_call(id, &format!("The harness offers agents no tool `{tool}`."));
            }
            Owner::Task(task) => self.state().task(task).expect("the calling task").clone(),
        };
        match tool {
            history::FIND | history::CONTEXT | meta::OUTPUT => self.look_up(id, &call, &task),
            _ if page::TOOLS.contains(&tool) => self.page(id, &call, &task),
            redact::REDACT => self.redact_call(id, &call, &task),
            meta::WAKE => self.set_wake(id, &call),
            kept::KEEP | kept::KEPT => self.kept(id, &call),
            // Started from the record ([`Brain::run_programs`],
            // [`Brain::run_fetches`]).
            RUN | web::FETCH | web::SEARCH => self.fact(Fact::Call(id, CallEvent::Dispatched)),
            _ => self.meta(id, &call, task),
        }
    }

    /// An agent's `wake`: dispatched and, as a call of its round, moved to
    /// the background in one batch, or failed saying why. It settles when
    /// it is due ([`Brain::ring`]).
    fn set_wake(&mut self, id: CallId, call: &Call) -> Acted {
        let Owner::Task(task) = call.caller.owner() else {
            return self.fail_call(id, "Only an agent can set a wake.");
        };
        if self.state().task(task).is_some_and(Task::ends) {
            return self.fail_call(id, "No wake set: you are being stopped.");
        }
        let set = self.state().call(id).expect("a call to dispatch").made.at;
        match meta::wake(&self.value(call.input), set) {
            Ok(wake) => {
                self.due.insert(id, wake.due);
                let mut facts = vec![Fact::Call(id, CallEvent::Dispatched)];
                if matches!(call.caller, Caller::Agent { .. }) {
                    facts.push(Fact::Call(id, CallEvent::Backgrounded));
                }
                let batch = Batch {
                    values: Vec::new(),
                    facts,
                };
                self.answer(id, batch)
            }
            Err(why) => self.fail_call(id, &format!("No wake set: {why}.")),
        }
    }

    /// Settle every `wait` whose time has come, its own or the harness's
    /// ([`meta::unanswered`]), and every `stop` that has waited its time
    /// ([`meta::STOP_WAITS`]). One that came while no
    /// brain ran settles at the first look after.
    fn end_waits(&mut self) {
        let now = now();
        let state = self.decider.state();
        let open = |id: &CallId| state.call(*id).is_some_and(|c| c.settled.is_none());
        self.due.retain(|id, _| open(id));
        let waits: Vec<(CallId, ValueId, Timestamp)> = (state.open_calls())
            .filter(|(_, r)| [meta::WAIT, meta::STOP].contains(&r.call.tool.as_str()))
            .filter(|(_, r)| r.dispatched.is_some())
            .filter(|(_, r)| r.limb.and_then(|l| state.resolve(l)) == Some(self.brain))
            .map(|(id, r)| (id, r.call.input, r.made.at))
            .collect();
        for (id, input, made) in waits {
            let due = match self.due.get(&id) {
                Some(due) => *due,
                None => {
                    // Checked when it was dispatched.
                    let ends = match self.state().call(id).map(|c| c.call.tool.as_str()) {
                        Some(meta::STOP) => Some(Timestamp(made.0 + meta::STOP_WAITS)),
                        _ => meta::wait_ends(&self.value(input), made).ok().flatten(),
                    };
                    let ends = ends.or_else(|| meta::unanswered(self.state(), id));
                    let due = ends.unwrap_or(Timestamp(i64::MAX));
                    self.due.insert(id, due);
                    due
                }
            };
            if due <= now || self.state().stopped(id) {
                self.due.remove(&id);
                self.attempt(Todo::Settle(id), |brain| brain.settle_wait(id, due <= now));
            }
        }
    }

    /// Settle every `wake` that has fallen due, saying why it was set, and
    /// every one its owner stopped or that is stopping with its owner. One
    /// that fell due while no brain ran settles at the first look after.
    fn ring(&mut self) {
        let now = now();
        let state = self.state();
        let wakes: Vec<(CallId, ValueId, Timestamp, bool)> = (state.open_calls())
            .filter(|(_, r)| r.call.tool == meta::WAKE && r.dispatched.is_some())
            .filter(|(_, r)| r.limb.and_then(|l| state.resolve(l)) == Some(self.brain))
            .map(|(id, r)| (id, r.call.input, r.made.at, state.stopped(id)))
            .collect();
        for (id, input, set, stopped) in wakes {
            if stopped {
                self.due.remove(&id);
                self.attempt(Todo::Settle(id), |brain| brain.interrupted(id));
                continue;
            }
            if self.due.get(&id).is_some_and(|due| *due > now) {
                continue;
            }
            // Its input was checked when it was set, by this build or one
            // before, so a wake that cannot be read is reported, not panicked.
            let said = meta::wake(&self.value(input), set).map(|wake| {
                let due = match now.0 - wake.due.0 > 10_000 {
                    true => format!("fell due at {}", local(wake.due)),
                    false => "is due".to_owned(),
                };
                let said = format!(
                    "[harness] Your wake set at {} {due}: {}",
                    local(set),
                    wake.why
                );
                (wake.due, said)
            });
            match said {
                Ok((due, _)) if due > now => {
                    self.due.insert(id, due);
                }
                said => {
                    self.due.remove(&id);
                    let said = said
                        .map(|(_, said)| words(&said))
                        .map_err(|why| format!("This wake cannot be read: {why}."));
                    let mut batch = Batch::default();
                    settle(id, said, &mut batch);
                    self.attempt(Todo::Settle(id), |brain| brain.append(batch));
                }
            }
        }
    }

    /// Read the plan's usage off the loop's thread, the way a request runs:
    /// for Max's call, which settles when it reports, or for the brain. It
    /// only reads, so it is not stopped at shutdown: a later brain runs
    /// Max's call again.
    fn ask_usage(&self, call: Option<CallId>) {
        let client = self.client.clone();
        let events = self.events.clone();
        thread::spawn(move || {
            let reading = client.usage(&Cancel::new());
            let _ = events.send(Event::Usage(call, reading));
        });
    }

    /// Run a program's `keep` or `kept`, settling it in the batch of its
    /// dispatch: what is kept is read off the record.
    fn kept(&mut self, id: CallId, call: &Call) -> Acted {
        let (said, value) = match kept::run(self.state(), &|v| self.value(v), call) {
            Ok((said, given)) => (Ok(said), Some(given)),
            Err(why) => (Err(why), None),
        };
        let mut batch = dispatched(id);
        settled(id, said, value, &mut batch);
        self.answer(id, batch)
    }

    /// Run an agent's page tool, settling it in the batch of its dispatch
    /// with what it did ([`page::run`]).
    fn page(&mut self, id: CallId, call: &Call, task: &Task) -> Acted {
        let mut batch = dispatched(id);
        let input = self.arguments(call.input);
        let done = page::run(
            self.state(),
            &|v| self.value(v),
            &local,
            task,
            id,
            &call.tool,
            &input,
        );
        match done {
            Ok(done) => {
                batch.values.extend(done.values);
                batch.facts.extend(done.facts);
                let settled = CallEvent::Settled(done.outcome);
                batch.facts.push(Fact::Call(id, settled));
            }
            Err(why) => settle(id, Err(why), &mut batch),
        }
        self.answer(id, batch)
    }

    /// While the account's limit holds every task, read the plan's usage
    /// every [`LIMIT_CHECK`], so a reset before its time ends the wait.
    fn check_limit(&mut self) {
        if self.state().limited(now()).is_none()
            || self.checked.is_some_and(|at| at.elapsed() < LIMIT_CHECK)
        {
            return;
        }
        self.checked = Some(Instant::now());
        self.ask_usage(None);
    }

    /// A reading of the plan's usage: Max's call settles with it, and room
    /// in the plan's windows ends a limit's wait early.
    fn read(
        &mut self,
        id: Option<CallId>,
        reading: Result<BTreeMap<String, Window>, String>,
    ) -> Acted {
        // Room in the plan's own windows, as a response's quota names them,
        // and no full window that resets when the wait ends: that one, even
        // a per-model window, is the window that refused. A per-model
        // window full until another time limits only its own model.
        let room = |r: &BTreeMap<String, Window>, until: Timestamp| {
            let plan: Vec<_> = ["five_hour", "seven_day"]
                .iter()
                .filter_map(|n| r.get(*n))
                .collect();
            let refusing = |w: &Window| {
                w.used >= 1.0 && w.resets.is_some_and(|at| (at.0 - until.0).abs() < 60_000)
            };
            !plan.is_empty() && plan.iter().all(|w| w.used < 1.0) && !r.values().any(refusing)
        };
        let lifted = (self.state().limited(now()))
            .is_some_and(|until| reading.as_ref().is_ok_and(|r| room(r, until)));
        let mut batch = Batch {
            values: Vec::new(),
            facts: Vec::new(),
        };
        if lifted {
            batch.facts.push(Fact::LimitLifted);
        }
        match (id, reading) {
            (Some(id), Ok(reading)) => {
                let (values, outcome) = web::usage(&reading, now());
                batch.values = values;
                batch
                    .facts
                    .push(Fact::Call(id, CallEvent::Settled(outcome)));
            }
            (Some(id), Err(why)) => {
                return self.fail_call(id, &format!("Could not read the plan's usage: {why}"));
            }
            (None, Err(why)) => errln!("harness-brain: reading the plan's usage: {why}"),
            (None, Ok(_)) => {}
        }
        match batch.facts.is_empty() {
            true => Ok(()),
            false => self.append(batch),
        }
    }

    /// Run a meta call: what it does is said in the same batch as its
    /// dispatch, a spawn's members included, or it fails at once with
    /// nothing done. A tool the brain does not have only fails.
    /// Of an agent's background work, only a spawn comes here
    /// ([`meta::background_call`]).
    fn meta(&mut self, id: CallId, call: &Call, parent: Task) -> Acted {
        let mut batch = dispatched(id);
        let input = self.arguments(call.input);
        // Only a stopping task's tidy-up turn makes calls while it ends: it
        // can attach and report, but nothing new can start.
        let reports = call.tool == meta::COMPACT_AND_REPORT || call.tool == meta::ATTACH;
        // Words, or a call's time limit, moved it out of its round before it
        // was dispatched.
        let moved = (self.state().call(id)).is_some_and(|c| c.backgrounded.is_some());
        let said = if parent.ends() && !(reports && parent.tidying()) {
            Err(ENDING.to_owned())
        } else if meta::compacts(&call.tool) && moved {
            Err("Not compacted: your round moved on before this ran, behind another call of it, so \
your context is as it was. Compact again when you are ready to."
                .to_owned())
        } else if meta::compacts(&call.tool) {
            // A compaction happens once its round is over ([`Brain::compact`]).
            // One that moves resolves its directory now, so the limb makes it
            // ready meanwhile. One with nothing packed is told how to pack,
            // and so is one that packed as instructions from before this
            // build's say to, unless it is stopping: this is its last turn.
            let directory =
                (self.state().role(parent.role)).is_some_and(|r| r.works_in_a_directory());
            let ask = meta::compaction(&call.tool, &input);
            let read = |v| self.value(v);
            let predates = carry::predates(self.state(), &read, &parent);
            let untold = !parent.ends() && carry::untold(self.state(), &read, &parent);
            let how = untold || matches!(ask, Ok(meta::Ask::How));
            let dir = ask.map(|ask| match ask {
                meta::Ask::Compact(ask) if !untold => ask.dir,
                _ => None,
            });
            let asked = dir.and_then(|dir| {
                if dir.is_some() && !directory {
                    return Err("your role works in no directory, so `dir` means nothing to you".to_string());
                }
                let to = dir.map(|dir| self.workdir(&parent, Some(dir))).transpose()?;
                // Naming the directory it works in already moves it nowhere.
                let at = self.state().workdir(&parent);
                let to = to.filter(|to| !at.is_some_and(|at| at.limb == to.limb && at.dir == to.dir));
                if to.is_none()
                    && call.tool == meta::COMPACT_AND_CONTINUE
                    && !predates
                    && meta::repeats(self.state(), &parent)
                {
                    return Err("you compacted last and have made no other call since, so there is nothing to replace. \
Carry on with your next step, or, if your work is done, call `compact_and_report`"
                        .to_string());
                }
                Ok(to)
            });
            asked
                .map(|moving| {
                    if untold {
                        outln!("{:>7.1}s {}  told how compacting changed: its context began before it did", self.elapsed(), parent.name);
                    }
                    if how {
                        return words(&self.guide(&parent, &call.tool));
                    }
                    let said = match &moving {
                        Some(w) => format!(
                            "Moving to `{}` and compacting once this round is over.",
                            w.dir.display()
                        ),
                        None => "Compacting once this round is over.".to_owned(),
                    };
                    if moving.is_some() {
                        batch
                            .facts
                            .push(Fact::Task(parent.id, TaskEvent::Moving(moving)));
                    }
                    words(&said)
                })
                .map_err(|why| format!("Not compacted: {why}."))
        } else if call.tool == meta::ATTACH {
            meta::attach(self.state(), &|v| self.value(v), &parent, &input)
        } else if call.tool == meta::WAIT {
            let made = self.state().call(id).expect("a call to dispatch").made.at;
            let ends = match meta::wait_ends(&input, made) {
                Ok(ends) => ends,
                Err(why) => return self.fail_call(id, &format!("Not waiting: {why}.")),
            };
            if let Caller::Program { .. } = call.caller {
                let waits = meta::program_wait(self.state(), &parent, &input, ends.is_some());
                match waits {
                    Ok(Waited::On(wait)) => {
                        batch.facts.push(Fact::Call(id, CallEvent::Waits(wait)))
                    }
                    Ok(Waited::Time) => {}
                    Ok(Waited::Landed) => self.waited(id, &parent, &input, &mut batch),
                    Err(why) => settle(id, Err(why), &mut batch),
                }
                return self.answer(id, batch);
            }
            match meta::wait(self.state(), &parent, &input, ends.is_some()) {
                Ok(_) if moved => Err(format!(
                    "You were written to before this wait began, so it moved out of your round and \
waited on nothing: answer, then {}",
                    match parent.closes() {
                        true => "`wait` again",
                        false => "end your turn",
                    }
                )),
                Ok(meta::Waiting::Holds(said)) => Ok(words(&said)),
                // It settles once what it waits for holds ([`Todo::Settle`]).
                Ok(meta::Waiting::On(wait)) => {
                    batch.facts.push(Fact::Call(id, CallEvent::Waits(wait)));
                    return self.answer(id, batch);
                }
                Err(why) => Err(why),
            }
        } else if call.tool == message::MESSAGE {
            meta::message(self.state(), &parent, &input).map(|telling| {
                let (to, said, told, quotes) = match telling {
                    meta::Telling::Max => return words(meta::TOLD),
                    meta::Telling::Agent {
                        to,
                        words,
                        quotes,
                        said,
                    } => (to, words, said, quotes),
                };
                let text = Bytes::from(said.as_str());
                let message = message::Message {
                    call: id,
                    words: text.id(),
                    quotes,
                };
                batch.values.push(text);
                batch.facts.push(Fact::Delivery(Delivery {
                    id: DeliveryId(self.decider.next().event(batch.facts.len() as u32)),
                    to,
                    content: Content::Message(message),
                }));
                words(&told)
            })
        } else if call.tool == meta::STOP {
            // Moved out of its round, nothing reads what it would wait for.
            let waits = matches!(call.caller, Caller::Agent { .. }) && !moved;
            match meta::owned(self.state(), &parent, &input) {
                Ok((target, _)) => {
                    batch.facts.push(Fact::Call(target, CallEvent::Abandon));
                    if waits {
                        let wait = Wait {
                            on: vec![target],
                            until: Until::Any,
                            timed: true,
                        };
                        batch.facts.push(Fact::Call(id, CallEvent::Waits(wait)));
                        return self.answer(id, batch);
                    }
                    Ok(words(meta::STOPPING))
                }
                Err(why) => Err(why),
            }
        } else if call.tool == meta::PASS {
            self.hand(&parent, &input, &mut batch)
                .map(|said| words(&said))
        } else if [
            SETTINGS_READ,
            SETTINGS_WRITE,
            SETTINGS,
            max::DONE,
            max::ABANDON,
        ]
        .contains(&call.tool.as_str())
        {
            let asked = match call.tool.as_str() {
                max::DONE | max::ABANDON => max::end(self.state(), &parent, &call.tool, &input)
                    .map(|(event, said)| (vec![event], said)),
                tool => {
                    let role = self.state().role(parent.role).expect("the task's role");
                    let effort = (parent.tuning.effort)
                        .or_else(|| harness_provider::effort(&self.value(role.params)));
                    settings::run(self.state(), &parent, role, effort, tool, &input)
                }
            };
            match asked {
                // After its settlement, so an abandon stopping the round
                // finds this call settled.
                Ok((events, said)) => {
                    settle(id, Ok(words(&said)), &mut batch);
                    let facts = events.into_iter().map(|e| Fact::Task(parent.id, e));
                    batch.facts.extend(facts);
                    return self.answer(id, batch);
                }
                Err(why) => Err(why),
            }
        } else if call.tool == meta::SPAWN {
            match self.members(id, &parent, &input, false, &mut batch) {
                // A spawn settles when its scope does.
                Ok(()) => return self.answer(id, batch),
                Err(message) => {
                    // Of what the refused call wrote, only its dispatch stands.
                    batch.values.clear();
                    batch.facts.truncate(1);
                    Err(message)
                }
            }
        } else {
            // A tool a root declared that the harness does not have.
            Err(format!("The harness has no `{}`.", call.tool))
        };
        settle(id, said, &mut batch);
        self.answer(id, batch)
    }
    /// Say the batch a meta call's dispatch makes. What an agent asks for
    /// may be what the state refuses: then the call fails with why, and
    /// nothing else is written.
    pub(crate) fn answer(&mut self, id: CallId, batch: Batch) -> Acted {
        let Err(why) = self.say(batch) else {
            return Ok(());
        };
        let (model, failed) = render::failed(&format!("Nothing was done: {why}."));
        self.append(Batch {
            values: vec![model],
            facts: vec![
                Fact::Call(id, CallEvent::Dispatched),
                Fact::Call(id, CallEvent::Settled(failed)),
            ],
        })
    }

    /// Start the background work an agent's call `id` asks for, and settle
    /// it, never sent anywhere itself. A spawn's members are created with it,
    /// so a fork is of the context that asked for it, whatever its agent does
    /// next, and a mistake is the agent's to fix rather than a message later.
    fn start(&mut self, id: CallId, started: Started) -> Acted {
        let state = self.state();
        let task = state.call(id).and_then(|c| c.call.caller.task());
        let parent = (task.and_then(|t| state.task(t)))
            .expect("the calling task")
            .clone();
        let mut batch = Batch::default();
        let made = CallId(self.decider.next().event(0));
        let (name, chats) = (started.name.clone(), started.chats());
        let said = (|| {
            if parent.ends() {
                return Err(ENDING.trim_end_matches('.').to_owned());
            }
            let (call, input) = meta::background_call(state, &parent, id, self.brain, started)?;
            let spawns = (call.tool == meta::SPAWN).then(|| render::arguments(&input.0));
            // Sent with the calls written beside it, so its limb runs it in
            // their order.
            let limb = parent.context().and_then(|c| c.binding.limb(&call.tool));
            let limb = limb.and_then(|l| state.resolve(l));
            let sent = limb.is_some_and(|l| l != self.brain && state.connected(l).is_some());
            let held = (limb.and_then(|l| state.described(l)))
                .and_then(|d| {
                    (d.description.sets.iter().flat_map(|s| &s.tools)).find(|t| t.name == call.tool)
                })
                .is_some_and(|t| t.held);
            let tool = open::named(&call, &|_| input.to_vec()).to_owned();
            batch.values.push(input);
            batch.facts.push(Fact::Call(made, CallEvent::Made(call)));
            if sent || spawns.is_some() {
                batch.facts.push(Fact::Call(made, CallEvent::Dispatched));
            }
            if let Some(input) = spawns {
                // A fork of a chat holds the chat's tools, but Max is not
                // talking to it.
                let chats = parent.mode == Mode::UserFacing;
                self.members(made, &parent, &input, chats, &mut batch)?;
            }
            let label = made.label();
            let finish = match parent.closes() {
                true => "You cannot finish until it has.",
                false => "You can end your turn meanwhile.",
            };
            Ok(words(&match (chats, held) {
                (true, _) => format!(
                    "Opened `{name}` (`{label}`) for Max: it is in his queue, and when he marks it done its last \
message comes to you as a message. `stop` it to close it."
                ),
                (_, true) => format!(
                    "Opening `{name}` (`{tool}`, `{label}`): it stays open until you `stop` or `pass` it, which you \
must before you finish."
                ),
                _ => format!(
                    "Started `{name}` (`{tool}`, `{label}`) in the background: `wait` for it, or its result comes to \
you as a message when it settles. {finish}"
                ),
            }))
        })();
        let said = said.map_err(|why| {
            batch = Batch::default();
            format!("Not started: {why}.")
        });
        settle(id, said, &mut batch);
        match self.say(batch) {
            Ok(()) => Ok(()),
            Err(why) => self.fail_call(id, &format!("Not started: {why}.")),
        }
    }

    /// A `pass` of one of `parent`'s running background calls: its fact,
    /// appended to `batch`, and what the call says.
    fn hand(&self, parent: &Task, input: &[u8], batch: &mut Batch) -> Result<String, String> {
        let state = self.state();
        let (target, why) = meta::owned(state, parent, input)?;
        // A call of a round starts for the agent that made it, and no other.
        if (state.call(target)).is_some_and(|c| {
            c.dispatched.is_none() && matches!(c.call.caller, Caller::Agent { .. })
        }) {
            return Err(
                "it has not started yet, behind another call of its round: `stop` it, or pass it once it runs"
                    .into(),
            );
        }
        if state.call(target).is_some_and(|c| c.routes.is_some()) {
            return Err(
                "a running program calls with your tools, so it cannot be handed over: `wait` for it, or `stop` it"
                    .into(),
            );
        }
        let (to, whom) = match state.owner(parent.id) {
            Some(owner) => {
                let owner = state.task(owner).expect("the owning task");
                if owner.drain().is_some() {
                    return Err(format!(
                        "`{}`, which started you, is stopping, so it cannot take it",
                        owner.name
                    ));
                }
                (
                    Owner::Task(owner.id),
                    format!("`{}`, which started you", owner.name),
                )
            }
            None if parent.scope == Scope::Max => (Owner::Max, "Max".to_owned()),
            None => return Err("there is no one above you to pass it to".into()),
        };
        batch
            .facts
            .push(Fact::Call(target, CallEvent::Passed { to, why }));
        Ok(format!(
            "Passed it to {whom}: it keeps running, it is theirs to use and stop, and its outcome goes to them."
        ))
    }

    /// The facts creating a `spawn`'s members, appended to `batch`; one is
    /// a chat for Max only if its caller `chats`.
    fn members(
        &self,
        call: CallId,
        parent: &Task,
        input: &[u8],
        chats: bool,
        batch: &mut Batch,
    ) -> Result<(), String> {
        let spawn = meta::parse(input, chats)?;
        let mode = match spawn.chat {
            true => Mode::UserFacing,
            false => Mode::Autonomous,
        };
        let state = self.state();
        let at = self.decider.next();
        let brief = spawn.brief.map(Bytes::from);
        if meta::starts_one(input)
            && let Some(why) =
                (spawn.members.first()).and_then(|member| meta::taken(state, parent, &member.name))
        {
            return Err(why);
        }
        for mut member in spawn.members {
            let quotes = (member.quotes.iter())
                .map(|label| meta::quoted(state, parent, label))
                .collect::<Result<Vec<_>, String>>()?;
            let origin = match member.how {
                How::Fork => Origin::Fork { from: parent.id },
                How::Resume { agent } => {
                    let own_agents =
                        (state.tasks()).filter(|t| state.owner(t.id) == Some(parent.id));
                    let from = Task::named(own_agents, &agent)
                        .pop()
                        .ok_or(format!("you started no agent named `{agent}`"))?;
                    member.name.clone_from(&from.name);
                    Origin::Resume { from: from.id }
                }
                How::Fresh { role, dir } => {
                    let own = state.role(parent.role).ok_or("your role is not defined")?;
                    let starts = startable(state, own);
                    let role = *starts.iter().find(|r| r.name == role).ok_or_else(|| {
                        let names: Vec<&str> = starts.iter().map(|r| r.name.as_str()).collect();
                        let can = match names.is_empty() {
                            true => "only forks of itself".to_owned(),
                            false => names.join(", "),
                        };
                        format!(
                            "{} cannot start a fresh `{role}`: it can start {can}",
                            own.name
                        )
                    })?;
                    if spawn.chat && role.tools.is_empty() {
                        return Err(format!("a `{}` is no chat for Max", role.name));
                    }
                    let workdir = match (role.works_in_a_directory(), dir) {
                        (true, dir) => Some(self.workdir(parent, dir)?),
                        (false, None) => None,
                        (false, Some(_)) => {
                            return Err(format!(
                                "a `{}` works in no directory, so `dir` means nothing to it",
                                role.name
                            ));
                        }
                    };
                    Origin::Fresh {
                        role: role.id,
                        workdir,
                        places: BTreeMap::new(),
                    }
                }
            };
            let fresh = matches!(origin, Origin::Fresh { .. });
            let text = Bytes::from(member.mandate);
            let created = Created {
                tuning: Tuning {
                    model: None,
                    effort: member.effort,
                },
                name: member.name,
                by: Some(call),
                scope: Scope::Spawn(call),
                origin,
                mode,
                mandate: Mandate {
                    text: text.id(),
                    brief: brief.as_ref().filter(|_| fresh).map(Bytes::id),
                    quotes,
                },
            };
            batch.values.push(text);
            let id = TaskId(at.event(batch.facts.len() as u32));
            batch
                .facts
                .push(Fact::Task(id, TaskEvent::Created(Box::new(created))));
        }
        batch.values.extend(brief);
        Ok(())
    }

    /// A fresh member's working directory: its parent's, or the one `dir`
    /// names, relative to its parent's, absolute, or in the home of the
    /// user of the limb it is on: its parent's, or with no directory of
    /// its own, the brain's machine.
    fn workdir(&self, parent: &Task, dir: Option<String>) -> Result<Workdir, String> {
        let state = self.state();
        let own = state.workdir(parent);
        let Some(dir) = dir else {
            return own
                .map(|own| Workdir {
                    branch: None,
                    ..own
                })
                .ok_or("you have no directory of your own to give it: name its `dir`".into());
        };
        let named = PathBuf::from(&dir);
        let rooted = named.is_absolute() || named.starts_with("~");
        let (limb, dir) = match own {
            Some(own) if rooted => (own.limb, named),
            Some(own) => (own.limb, own.dir.join(named)),
            None if rooted => {
                let limb = (state.limbs().find(|l| l.host == Host::Local))
                    .ok_or("the brain's machine has no limb to work on")?;
                (limb.id, named)
            }
            None => {
                return Err(format!(
                    "you have no directory of your own for `{dir}` to be relative to: name it absolute or `~/…`"
                ));
            }
        };
        let dir = normal(&dir);
        let kept_out = |m: Matcher<Mask>| m.matches(dir.as_os_str().as_bytes()).next().is_some();
        if state.keeps_out().is_some_and(kept_out) {
            return Err("that directory's path holds a secret that was taken out of the harness's history, so it can't be recorded: use another".into());
        }
        Ok(Workdir {
            limb,
            dir,
            branch: None,
        })
    }

    /// Every member of a spawn's scope is done: settle it with their results,
    /// in the order they were created, which is the order the spawn named
    /// them. A spawn that starts one agent settles as that one ended, except
    /// for a program, which is told that beside what it said.
    fn settle_scope(&mut self, id: CallId) -> Acted {
        let mut observes = Vec::new();
        let input = self.state().call(id).expect("a spawn to settle").call.input;
        let input = self.value(input);
        let one = meta::starts_one(&input);
        let mut names = meta::names(&input).into_iter();
        let results: Vec<(String, Vec<String>)> = self
            .state()
            .members(Scope::Spawn(id))
            .map(|t| {
                let name = names.next().unwrap_or_else(|| t.name.clone());
                let mut said = match t.outcome() {
                    Some(TaskOutcome::Result { entry }) => {
                        let report = self.visible(*entry);
                        let mut brought = self.attached(*entry);
                        let mut said = vec![render::text(&report)];
                        for call in &brought {
                            said.extend(render::carried(
                                self.state(),
                                &|v| self.value(v),
                                "Its",
                                *call,
                            ));
                        }
                        let (named, evidence) = meta::evidence(
                            self.state(),
                            &|v| self.value(v),
                            t.id,
                            &report,
                            &brought,
                        );
                        said.extend(evidence);
                        brought.extend(named);
                        for call in brought {
                            if let Some(output) =
                                self.state().call(call).and_then(|c| c.outcome()?.output())
                            {
                                observes.extend(output.observes.iter().cloned());
                            }
                        }
                        said
                    }
                    Some(TaskOutcome::Failed { reason }) => {
                        vec![render::text(&format!("Failed: {reason}"))]
                    }
                    Some(TaskOutcome::Abandoned { by, report }) => {
                        vec![render::text(&self.cancelled(*by, *report))]
                    }
                    None => unreachable!("a scope settles when every member is done"),
                };
                let late: Vec<_> = (self.state().unread_words(t).into_iter())
                    .filter_map(|(id, words)| Some((self.state().delivery(id)?.at.at, words)))
                    .collect();
                said.extend(render::late_words(
                    self.state(),
                    &|v| self.value(v),
                    &local,
                    &t.name,
                    &late,
                ));
                let told = self.state().unread_messages(t);
                said.extend(render::late_told(
                    self.state(),
                    &|v| self.value(v),
                    &local,
                    &t.name,
                    &told,
                ));
                said.extend(render::late_landed(
                    self.state(),
                    &|v| self.value(v),
                    &t.name,
                    &t.unread_landed(),
                ));
                if let Some(now) = meta::now_called(t, &name) {
                    said.insert(0, render::text(&format!("[harness] {now}")));
                }
                (name, said)
            })
            .collect();
        let model = meta::result(&results, one);
        let ended = (self.state().members(Scope::Spawn(id)).next()).and_then(Task::outcome);
        let (failed, stopped) = (
            one && matches!(ended, Some(TaskOutcome::Failed { .. })),
            one && matches!(ended, Some(TaskOutcome::Abandoned { .. })),
        );
        let program = (self.state().call(id))
            .is_some_and(|c| matches!(c.call.caller, Caller::Program { .. }));
        let value = program.then(|| {
            if one {
                let said = run::text(&model.0);
                let told = serde_json::json!({ "ok": !failed && !stopped, "result": said });
                return Bytes::from(told.to_string());
            }
            let members = self.state().members(Scope::Spawn(id)).zip(&results);
            let value = members.map(|(t, (name, said))| {
                let outcome = match t.outcome() {
                    Some(TaskOutcome::Failed { .. }) => "failed",
                    Some(TaskOutcome::Abandoned { .. }) => "stopped",
                    _ => "done",
                };
                serde_json::json!({
                    "name": name,
                    "outcome": outcome,
                    "result": run::text(&render::blocks(said).0),
                })
            });
            Bytes::from(serde_json::Value::Array(value.collect()).to_string())
        });
        let output = Output {
            model: model.id(),
            full: None,
            value: value.as_ref().map(Bytes::id),
            observes,
        };
        let outcome = match (failed, stopped) {
            _ if program => Outcome::Completed(output),
            (true, _) => Outcome::Failed(output),
            (_, true) => Outcome::Interrupted {
                partial: Some(output),
            },
            _ => Outcome::Completed(output),
        };
        self.append(Batch {
            values: [Some(model), value].into_iter().flatten().collect(),
            facts: vec![Fact::Call(id, CallEvent::Settled(outcome))],
        })
    }

    /// A wait, or a `stop`, is due to settle: with the results of what it
    /// waits on that has landed, completed, or, for a wait whose task is
    /// stopping, interrupted. Its own time has come when `timed`.
    fn settle_wait(&mut self, id: CallId, timed: bool) -> Acted {
        let record = self.state().call(id).expect("a wait to settle");
        if let Caller::Program { task, .. } = record.call.caller {
            if self.state().stopped(id) {
                return self.interrupted(id);
            }
            let input = self.arguments(record.call.input);
            let task = self.state().task(task).expect("the calling task").clone();
            let mut batch = Batch::default();
            self.waited(id, &task, &input, &mut batch);
            return self.append(batch);
        }
        let waited = match record.call.tool == meta::STOP {
            true => Some((meta::stopped(self.state(), &|v| self.value(v), id), true)),
            false => meta::waited(self.state(), &|v| self.value(v), id, timed),
        };
        let Some((model, completed)) = waited else {
            return self.fail_call(id, "The harness lost what this wait was on.");
        };
        // What it gives the results of, it has seen as they did.
        let (landed, _) = self.state().waited(id).unwrap_or_default();
        let observes = (landed.iter())
            .filter_map(|landed| self.state().call(*landed)?.outcome()?.seen())
            .flat_map(|output| output.observes.clone())
            .collect();
        let output = Output {
            model: model.id(),
            full: None,
            value: None,
            observes,
        };
        let outcome = match completed {
            true => Outcome::Completed(output),
            false => Outcome::Interrupted {
                partial: Some(output),
            },
        };
        self.append(Batch {
            values: vec![model],
            facts: vec![Fact::Call(id, CallEvent::Settled(outcome))],
        })
    }

    /// Settle a program's wait, in `batch`, with what has landed of it.
    fn waited(&self, id: CallId, owner: &Task, input: &[u8], batch: &mut Batch) {
        let landed = meta::program_waited(self.state(), &|v| self.value(v), owner, input);
        let value = Bytes::from(landed.to_string());
        let model = words("(given to its program)");
        let output = Output {
            model: model.id(),
            full: None,
            value: Some(value.id()),
            observes: Vec::new(),
        };
        batch.values.extend([model, value]);
        let outcome = Outcome::Completed(output);
        batch
            .facts
            .push(Fact::Call(id, CallEvent::Settled(outcome)));
    }

    /// The calls a member's result carries whether or not it names them:
    /// those of the compaction it carries on from, if no response of its own
    /// came between, or else the `attach` calls of its last response before
    /// the report, in a context that has it.
    fn attached(&self, result: EntryId) -> Vec<CallId> {
        let state = self.state();
        let mut at = state.entry(result).and_then(Entry::parent);
        while let Some(entry) = at {
            if let Some(compacted) = state.compacted(entry) {
                return compacted
                    .renders
                    .iter()
                    .filter_map(|span| match span.from {
                        Rendered::Call(call) => Some(call),
                        _ => None,
                    })
                    .collect();
            }
            if let Some(request) = state.request(entry) {
                let attached: Vec<CallId> = request
                    .call
                    .renders
                    .iter()
                    .filter_map(|span| match span.from {
                        Rendered::Call(call)
                            if state
                                .call(call)
                                .is_some_and(|c| c.call.tool == meta::ATTACH) =>
                        {
                            Some(call)
                        }
                        _ => None,
                    })
                    .collect();
                if !attached.is_empty() {
                    return attached;
                }
            }
            at = match state.entry(entry) {
                Some(Entry::Message { parent, message }) if message.role == Role::User => {
                    Some(*parent)
                }
                _ => None,
            };
        }
        Vec::new()
    }

    /// What a cancelled member says to the task that reads its result.
    fn cancelled(&self, by: Abandoner, report: Option<EntryId>) -> String {
        let by = match by {
            Abandoner::Max => "Abandoned by Max",
            Abandoner::Owner => "Abandoned, because you stopped it or are being abandoned",
        };
        match report {
            Some(entry) => format!("{by}. Its report:\n\n{}", self.visible(entry)),
            None => format!("{by}, before it could write a report."),
        }
    }

    /// Stop a call: ask its limb, with time to stop gracefully before the
    /// tasks reading it must have stopped; settle it at once if it never
    /// went, or give it up as unknown if that time came with its limb not
    /// linked. A relaunched brain links its limbs again in well under it.
    fn interrupt(&mut self, id: CallId) -> Acted {
        let record = self.state().call(id).expect("a call to interrupt");
        let limb = record.limb;
        if record.routes.is_some() && record.dispatched.is_some() {
            return self.stopped_program(id);
        }
        let settled = if record.dispatched.is_none() {
            Some(Outcome::Interrupted { partial: None })
        } else if record.stopping.is_some_and(|s| now() >= s.deadline)
            && limb.is_some_and(|l| self.state().connected(l).is_none())
        {
            Some(Outcome::Unknown)
        } else {
            None
        };
        if let Some(outcome) = settled {
            return self.fact(Fact::Call(id, CallEvent::Settled(outcome)));
        }
        let within = match self.state().stop_by(id) {
            Some(by) => policy::share(now(), by),
            None => policy::ms(policy::CALL_GRACE),
        };
        // The limb stops it from its row.
        self.fact(Fact::Call(id, CallEvent::Stopping { within }))
    }

    /// Settle a call the brain runs that was stopped before it came to
    /// anything.
    pub(crate) fn interrupted(&mut self, id: CallId) -> Acted {
        let outcome = Outcome::Interrupted { partial: None };
        self.fact(Fact::Call(id, CallEvent::Settled(outcome)))
    }

    /// Settle a call the brain answers itself as failed, saying why.
    pub(crate) fn fail_call(&mut self, id: CallId, said: &str) -> Acted {
        let (model, failed) = render::failed(said);
        self.append(Batch {
            values: vec![model],
            facts: vec![Fact::Call(id, CallEvent::Settled(failed))],
        })
    }

    // What arrives.

    fn handle(&mut self, event: Event) {
        match event {
            Event::FirstByte(request) => self.first_byte(request),
            Event::Finished(request, finished) => self.attempt(Todo::Lost(request), |brain| {
                brain.finished(request, finished)
            }),
            Event::Usage(Some(call), reading) => {
                self.attempt(Todo::Settle(call), |brain| brain.read(Some(call), reading));
            }
            Event::Usage(None, reading) => {
                let _ = self.read(None, reading);
            }
            Event::Refreshed(request, used) => self.refreshed(request, used),
            Event::Program(run, said) => self.program_said(run, said),
            Event::Looked(call, looked) => {
                self.attempt(Todo::Settle(call), |brain| brain.looked(call, looked));
            }
            Event::Swept(of, ended) => self.swept(&of, &ended),
            Event::Fetched(call, page) => {
                self.attempt(Todo::Settle(call), |brain| brain.fetched(call, page));
            }
            Event::Searched(call, found) => {
                self.attempt(Todo::Settle(call), |brain| brain.searched(call, found));
            }
            Event::Signal(signal) => self.signal(signal),
            Event::Roles(read) => self.roles(read),
            Event::Tab(record) => {
                // A tab new to the brain is one of Max's faces.
                let replica = record.at.replica;
                if !self.state().is_face(replica) {
                    let _ = self.fact(Fact::Face(replica));
                }
                self.include(*record);
            }
            Event::Link(conn, link::Said::Joined(hello, wire)) => self.joined(conn, hello, wire),
            // Only the current link speaks for its limb.
            Event::Link(conn, link::Said::Record(record)) => self.heard(conn, *record),
            Event::Link(conn, link::Said::Left) => self.left(conn),
        }
    }

    // The brain's records.

    /// Say one of the brain's own facts that names no value.
    pub(crate) fn fact(&mut self, fact: Fact) -> Acted {
        self.append(Batch {
            values: Vec::new(),
            facts: vec![fact],
        })
    }

    /// Say the brain's own batch, at [`schema::Brain::next`], which the ids
    /// it creates are minted from. A refusal is a bug in the brain, logged
    /// here: nothing is written, and what the batch was for is given up
    /// ([`Brain::attempt`]).
    pub(crate) fn append(&mut self, mut batch: Batch) -> Acted {
        self.redact(&mut batch);
        let shown: String = format!("{:?}", batch.facts).chars().take(600).collect();
        self.say(batch).inspect_err(|why| {
            errln!("harness-brain: a bug: it refused its own batch ({why:?}): {shown}");
        })
    }

    /// Take out of `batch` what redactions keep out of the record, and return
    /// whether that was anything.
    fn redact(&self, batch: &mut Batch) -> bool {
        let Some(matcher) = self.state().keeps_out() else {
            return false;
        };
        let Taken { any, left } = batch.redact(&matcher);
        if left > 0 {
            errln!(
                "harness-brain: {left} facts hold a text that was redacted, where it can't be taken out"
            );
        }
        any
    }

    /// Say the brain's own batch, or, if the state refuses it, nothing.
    pub(crate) fn say(&mut self, mut batch: Batch) -> Acted {
        self.redact(&mut batch);
        let started: Vec<Running> = batch.facts.iter().filter_map(starts).collect();
        for running in &started {
            self.feed.start(*running);
        }
        let facts = batch.facts.clone();
        let said = (self.face.storing).during(|| self.decider.say(now(), |_| batch));
        match said {
            Ok(at) => {
                self.changed(at, &facts);
                Ok(())
            }
            Err(Error::Refused(why)) => {
                for running in started {
                    self.feed.end(running);
                }
                Err(why)
            }
            Err(Error::Storage(e)) => panic!("harness-brain: cannot store its own batch: {e}"),
        }
    }

    /// Include a record from a limb or a tab. A refusal is the replica's to
    /// see, in its standing; it is not a bug.
    fn include(&mut self, mut record: Record) {
        let from = record.at;
        if let Said::Said(batch) = &mut record.what
            && self.redact(batch)
        {
            // Whoever sent it has stored it as it was.
            self.redacting.limbs = Some(Instant::now());
        }
        let facts = match &record.what {
            Said::Said(batch) => batch.facts.clone(),
            Said::Unread(unread) => {
                outln!(
                    "{:>7.1}s {from}  held unread: {}",
                    self.elapsed(),
                    unread.why
                );
                Vec::new()
            }
            Said::Included(_) => Vec::new(),
        };
        let included = (self.face.storing).during(|| self.decider.include(now(), record));
        match included {
            Ok(None) => {}
            Ok(Some(_)) => match self.decider.standing(from.replica).refused.get(&from.n) {
                Some(why) => {
                    outln!("{:>7.1}s {from}  refused: {why}", self.elapsed());
                    self.publish();
                }
                None => self.changed(from, &facts),
            },
            // The next record from there would be taken over the gap, and
            // this one counted as in with it. Its sender still holds it,
            // and sends it to the brain that starts next.
            Err(e) => panic!("harness-brain: cannot store the record at {from}: {e}"),
        }
    }

    /// After the brain's state moved on by `facts`, said at `at`: log them,
    /// end the live progress of what they ended, and publish.
    fn changed(&mut self, at: Time, facts: &[Fact]) {
        for fact in facts {
            self.log(at, fact);
            if let Some(running) = ends(fact) {
                self.feed.end(running);
            }
        }
        self.publish();
    }

    /// Hand the face the state, and ship each linked limb what changed in
    /// its rows.
    fn publish(&mut self) {
        let state = self.state().clone();
        let as_of = self.decider.head();
        let _ = self.face.folds.send(Folded {
            state: state.clone(),
            as_of,
            standing: self.decider.standings().clone(),
        });
        let store = self.decider.storage();
        for (limb, link) in &mut self.links {
            let mut rows = state.limb_rows(*limb, &mut link.tails);
            let inputs: Vec<ValueId> = rows
                .values()
                .filter_map(|r| match r {
                    LimbRow::Call { call, .. } => Some(call.input),
                    _ => None,
                })
                .collect();
            for id in inputs {
                // A call sent but not begun when a secret was taken out of its
                // input isn't given the mask to run with: its limb fails it.
                if let Ok(Some(bytes)) = store.value(id)
                    && state.mask_in(&bytes).is_none()
                    && let Ok(bytes) = Bytes::held(id, bytes)
                {
                    rows.insert(LimbKey::Value(id), LimbRow::Value(bytes));
                }
            }
            let view = View {
                as_of,
                standing: self.decider.standing(link.replica),
                rows,
            };
            if let Some(down) = link.publisher.publish(view) {
                let _ = link.wire.send(down);
            }
        }
    }

    pub(crate) fn elapsed(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    fn log(&self, at: Time, fact: &Fact) {
        let mut line = harness_face_web::describe(self.state(), fact);
        // Which call it was, and never its input, which may hold a secret.
        if let Fact::Call(id, CallEvent::Made(call)) = fact {
            line = format!("{line} ({})", id.label());
            if let Some(summary) = render::summary(&self.value(call.input)) {
                let words: Vec<&str> = summary.split_whitespace().collect();
                line.push_str(": ");
                line.extend(words.join(" ").chars().take(200));
            }
        }
        outln!("{:>7.1}s {at}  {line}", self.elapsed());
    }

    /// A call's input as the harness's own tools read it ([`render::arguments`]).
    pub(crate) fn arguments(&self, input: ValueId) -> Vec<u8> {
        render::arguments(&self.value(input))
    }

    /// A stored value's bytes. Every value a fact names is stored.
    pub(crate) fn value(&self, id: ValueId) -> Vec<u8> {
        self.decider
            .storage()
            .value(id)
            .unwrap_or_else(|e| panic!("the store reads: {e}"))
            .unwrap_or_else(|| panic!("the value {id} is stored"))
    }

    fn call(&self, id: CallId) -> &Call {
        &self.state().call(id).expect("a known call").call
    }

    /// The visible text of an assistant entry.
    fn visible(&self, entry: EntryId) -> String {
        match self.state().entry(entry) {
            Some(Entry::Message { message, .. }) => render::visible(&self.value(message.content)),
            _ => String::new(),
        }
    }
}

/// Where `limb` runs, if it is a process on a machine, and whether it is a
/// limb from before limbs were per machine.
fn on_a_machine(state: &State, limb: LimbId) -> Option<(Host, bool)> {
    match (state.limb(limb), state.legacy(limb)) {
        (Some(now), _) => (now.host != Host::Brain).then(|| (now.host.clone(), false)),
        (None, Some(old)) => match &old.kind {
            LimbKind::Plugin { host, .. } if *host != Host::Brain => Some((host.clone(), true)),
            _ => None,
        },
        (None, None) => None,
    }
}

/// The roles an agent in `role` can start: those it names that can be
/// started here.
fn startable<'a>(
    state: &'a State,
    role: &harness_core::role::Role,
) -> Vec<&'a harness_core::role::Role> {
    (role.starts.iter())
        .filter_map(|id| state.role(*id))
        .filter(|r| policy::startable(state, r))
        .collect()
}

/// What a fact starts running, with live progress to show.
fn starts(fact: &Fact) -> Option<Running> {
    match fact {
        Fact::ModelCall(id, ModelCallEvent::Sent(_)) => Some(Running::Model(*id)),
        Fact::Call(id, CallEvent::Dispatched) => Some(Running::Call(*id)),
        _ => None,
    }
}

/// What a fact ends.
fn ends(fact: &Fact) -> Option<Running> {
    match fact {
        Fact::ModelCall(id, ModelCallEvent::Ended { .. }) => Some(Running::Model(*id)),
        Fact::Call(id, CallEvent::Settled(_)) => Some(Running::Call(*id)),
        _ => None,
    }
}

/// The request a task sends next, and the new values it names.
pub struct Next {
    pub call: ModelCall,
    pub values: Vec<Bytes>,
    /// The model it goes to: the task's, which its root may not name.
    pub model: String,
}

/// The request `task` sends next, rendered from `state` and the bytes
/// `value` reads. With `unanswered`, a tool use of its head with no result
/// yet is answered as done elsewhere, as a fork's first request answers its
/// parent's: what a check renders for a session still waiting on a call.
pub fn next(
    state: &State,
    value: &dyn Fn(ValueId) -> Vec<u8>,
    task: &Task,
    unanswered: bool,
) -> Next {
    let head = task.head().expect("a task that sends has a context");
    let role = state.role(task.role).expect("the task's role");
    let model = task.tuning.model(role).to_owned();
    // The effort is a difference: the level the task wants, against the one its
    // context was last sent at. So nothing is owed for two changes before one
    // request, or for a request that failed, and a context that a fork, a
    // compaction or Max goes back to carries on as it was sent.
    let named = value(role.params);
    let wanted = (task.tuning.effort).or_else(|| harness_provider::effort(&named));
    let before = (state.last_sent(head)).map(|sent| (&sent.call, value(sent.call.params)));
    let efforts = before
        .as_ref()
        .map_or(Vec::new(), |(call, _)| call.efforts.clone());
    let change = match &before {
        Some((call, params)) if harness_provider::ran_at(call, params) != wanted => wanted,
        _ => None,
    };
    let calls = || {
        state
            .response(head)
            .map(|m| m.calls.clone())
            .unwrap_or_default()
    };

    // The first request of a context renders its beginning: at its
    // start, however often it has been sent from there. A context
    // compacted onto a fresh root has its mandate in its carry.
    let first = task.context().is_some_and(|c| c.start == head);
    let mut values = Vec::new();
    let mut appends = Vec::new();
    let mut renders = Vec::new();
    let forked = match task.origin {
        Origin::Fork { .. } | Origin::Aside { .. } if first => calls(),
        _ if unanswered => calls()
            .into_iter()
            .filter(|c| !task.pending.contains(&Input::Result(*c)))
            .collect(),
        _ => Vec::new(),
    };
    let time = local(now());
    let window = harness_provider::context_window(&model);
    let turn = render::turn(
        state,
        value,
        task,
        first,
        &forked,
        &render::Now {
            time: &time,
            window,
            effort: change,
            local: &local,
        },
    );
    if !turn.blocks.is_empty() {
        appends.push(user(render::blocks(&turn.blocks), &mut values));
    }
    renders.extend(turn.renders);
    if first && let Some(brief) = render::briefing(state, value, &local, task) {
        // Before the rest, but after the results of a round, for an agent
        // resumed in the middle of one: the API takes no words before them.
        let (message, span) = match calls().is_empty() {
            true => (0, 0),
            false => (appends.len(), renders.len()),
        };
        appends.insert(message, user(render::blocks(&brief), &mut values));
        renders.insert(
            span,
            Span {
                from: Rendered::Note(Note::Brief),
                blocks: brief.len(),
            },
        );
    }
    // The parameters keep the effort the context began at, as parameters of
    // its own when that is not the role's.
    let began = match &before {
        Some((_, params)) => harness_provider::effort(params),
        None => wanted,
    };
    let params = match began {
        Some(effort) if harness_provider::effort(&named) != began => {
            let tuned = harness_provider::with_effort(&named, effort).map(Bytes::from);
            tuned.map_or(role.params, |tuned| {
                let id = tuned.id();
                values.push(tuned);
                id
            })
        }
        _ => role.params,
    };
    let context = state.context(head);
    let rooted = match &context[0].1 {
        Entry::Root(root) => root.model != model,
        Entry::Message { .. } => unreachable!("a context starts at a root"),
    };
    let mut call = ModelCall {
        model: rooted.then_some(model.clone()),
        task: task.id,
        base: head,
        appends,
        renders,
        params,
        efforts,
        breakpoints: Vec::new(),
    };
    if let Some(effort) = change {
        call.efforts.push((call.head(), effort));
    }
    let appended: Vec<EntryId> = call.entries().into_iter().map(|(e, _)| e).collect();
    let shared: Vec<EntryId> = [head]
        .into_iter()
        .chain(appended.iter().rev().skip(1).copied())
        .collect();
    let checkpoint = policy::checkpoint(state, task);
    call.breakpoints = policy::breakpoints(context[0].0, checkpoint, &shared, call.head());
    Next {
        call,
        values,
        model,
    }
}

/// A user message of these bytes, which go in the batch.
fn user(content: Bytes, values: &mut Vec<Bytes>) -> Message {
    let message = Message {
        role: Role::User,
        content: content.id(),
    };
    values.push(content);
    message
}

/// A time in the machine's own zone, as an agent is told it: `Sun 18 Oct
/// 2026 10:42 NZDT`.
pub(crate) fn local(at: Timestamp) -> String {
    let secs = (at.0 / 1000) as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let mut out = [0u8; 64];
    // SAFETY: `tm` and `out` outlive the calls, and `out`'s length is passed.
    let n = unsafe {
        if libc::localtime_r(&secs, &mut tm).is_null() {
            return format!("{} ms after the epoch", at.0);
        }
        libc::strftime(
            out.as_mut_ptr().cast(),
            out.len(),
            c"%a %-d %b %Y %H:%M %Z".as_ptr(),
            &tm,
        )
    };
    String::from_utf8_lossy(&out[..n]).into_owned()
}

/// The day it is, as [`local`] tells it: `18 Oct 2026`.
pub(crate) fn today() -> String {
    let now = local(now());
    now.split(' ').skip(1).take(3).collect::<Vec<_>>().join(" ")
}

pub fn now() -> Timestamp {
    Timestamp(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64),
    )
}

/// The executable the brain starts for a limb on a machine
/// ([`crate::process::program`]), by digest, as [`Launched::limbs`]'s
/// `limb`. A limb connected with other bytes is superseded
/// ([`harness_core::state::State::superseded`]).
fn limb_builds() -> BTreeMap<String, BuildId> {
    let limb = crate::process::program();
    match limb.and_then(std::fs::read) {
        Ok(bytes) => BTreeMap::from([("limb".to_owned(), BuildId::of(&bytes))]),
        Err(_) => BTreeMap::new(),
    }
}

/// One text block saying `said`: what a call the brain runs answers.
pub(crate) fn words(said: &str) -> Bytes {
    render::blocks(&[render::text(said)])
}

/// What to do instead of a tool the harness no longer has, for a context
/// whose root still declares it.
fn removed(tool: &str) -> Option<&'static str> {
    match tool {
        harness_core::task::ADD_SIBLING => Some(
            "There is no `add_sibling` tool any more: ask the agent that started you, with `message`, \
to start the agents you need, or start your own with `spawn`.",
        ),
        "grep" => Some("There is no `grep` tool any more: search with `bash`."),
        _ => None,
    }
}

/// What an agent being stopped is told of anything new it asks for.
const ENDING: &str = "You are being stopped: nothing new can start, and there is no next context. \
Finish tidying up and end your turn with your report.";

/// The batch a call the brain runs is answered in: its dispatch, so far.
pub(crate) fn dispatched(id: CallId) -> Batch {
    Batch {
        values: Vec::new(),
        facts: vec![Fact::Call(id, CallEvent::Dispatched)],
    }
}

/// Settle a call the brain runs in `batch`: completed, saying what `said`
/// holds, or failed, saying why.
fn settle(id: CallId, said: Result<Bytes, String>, batch: &mut Batch) {
    settled(id, said, None, batch);
}

/// [`settle`], giving the program that made the call `value`.
pub(crate) fn settled(
    id: CallId,
    said: Result<Bytes, String>,
    value: Option<Bytes>,
    batch: &mut Batch,
) {
    let (model, outcome) = match said {
        Ok(model) => {
            let output = Output {
                model: model.id(),
                full: None,
                value: value.as_ref().map(Bytes::id),
                observes: Vec::new(),
            };
            batch.values.extend(value);
            (model, Outcome::Completed(output))
        }
        Err(why) => render::failed(&why),
    };
    batch.values.push(model);
    batch
        .facts
        .push(Fact::Call(id, CallEvent::Settled(outcome)));
}

/// What a compaction opens with, beside what comes by itself
/// ([`carry::Carry`]): the agent's package, or none of its own.
struct Packed<'a> {
    why: carry::Why,
    /// The agent's compaction call.
    by: Option<CallId>,
    note: Option<&'a str>,
    calls: &'a [CallId],
    moved: Option<carry::Moved<'a>>,
}

/// The results of a task's round that have not reached it, but `except`'s:
/// what a compaction carries, in the order the agent wrote them, whichever
/// ended first.
fn round(state: &State, task: &Task, except: Option<CallId>) -> Vec<CallId> {
    let mut calls: Vec<CallId> = (task.pending.iter())
        .filter_map(|p| match *p {
            Input::Result(c) if Some(c) != except => Some(c),
            _ => None,
        })
        .collect();
    calls.sort_by_key(|c| state.call(*c).map(|record| record.made.seq));
    calls
}

/// The id of `limb`, stating it in `facts` if it is new or differs from
/// what the state holds of it.
fn define(state: &State, facts: &mut Vec<Fact>, limb: Limb) -> LimbId {
    if state.limb(limb.id) != Some(&limb) {
        facts.push(Fact::Limb(Defined::Limb(limb.clone())));
    }
    limb.id
}

/// The brain's own limb, with the tool sets it offers: `meta`, `max`,
/// `web`, `history`, and `roles` over the role files in `roles`.
fn brain_limb(id: LimbId, roles: Option<&Path>) -> Limb {
    let mut offers = vec![
        offer(meta::SET, "{}"),
        offer(max::SET, "{}"),
        offer(web::SET, "{}"),
        offer(history::SET, "{}"),
    ];
    offers.extend(roles.map(|dir| {
        roles::Settings {
            dir: dir.to_path_buf(),
        }
        .offer()
    }));
    Limb {
        id,
        name: "brain".into(),
        host: Host::Brain,
        offers,
    }
}

/// The limb on the brain's machine, as its user, named for the machine,
/// with the tool sets it offers and their settings: `workspace` and the
/// `shell` in it; `config`
/// over Max's config directory, with the skills `skills.txt` beside the
/// role files names; the sets `offered` (`--browser`, `--offer`), with
/// `browser` as the harness's own unless they name it.
fn local_limb(
    id: LimbId,
    found: Option<&Limb>,
    roles: Option<&Path>,
    offered: &[Offer],
) -> Result<Limb, String> {
    let home = std::env::var("HOME").map_err(|e| format!("$HOME: {e}"))?;
    let mut config = serde_json::json!({ "dir": PathBuf::from(home).join(".claude") });
    if let Some(dir) = roles {
        config["skills"] = serde_json::json!(dir.join("skills.txt"));
    }
    let mut offers = vec![
        offer(WORKSPACE, "{}"),
        offer(SHELL, "{}"),
        offer("config", &config.to_string()),
    ];
    if !offered.iter().any(|o| o.set == BROWSER) {
        offers.push(offer(
            BROWSER,
            &serde_json::json!({ "launch": {} }).to_string(),
        ));
    }
    offers.extend(offered.iter().cloned());
    Ok(Limb {
        id,
        name: found.map_or_else(hostname, |l| l.name.clone()),
        host: Host::Local,
        offers,
    })
}

/// A browser set's offer from `--browser SET=REACH`: `SET` is `browser`
/// or an instance of it (`browser:max`), and `REACH` says where its browser
/// is, as `harness-brain --help` says, in the settings the browser set
/// reads (`harness_limb_browser::Reach`).
pub fn browser(word: &str) -> Result<Offer, String> {
    let (set, reach) = word
        .split_once('=')
        .ok_or_else(|| format!("`{word}` is not SET=REACH"))?;
    if kind(set) != BROWSER {
        return Err(format!("`{set}` is not `{BROWSER}` or an instance of it"));
    }
    let config = match reach.split_once(':') {
        None if reach == "launch" => serde_json::json!({ "launch": {} }),
        Some(("launch", chrome)) => serde_json::json!({ "launch": { "chrome": chrome } }),
        Some(("headless", chrome)) => {
            serde_json::json!({ "launch": { "chrome": chrome, "headless": true } })
        }
        Some(("keeper", place)) => match place.split_once('/') {
            Some(("", profile)) if !profile.is_empty() => {
                serde_json::json!({ "keeper": { "profile": profile } })
            }
            Some((destination, profile)) if !profile.is_empty() => {
                serde_json::json!({ "keeper": { "destination": destination, "profile": profile } })
            }
            _ => return Err(format!("`{reach}` is not keeper:[DEST]/PROFILE")),
        },
        _ => {
            return Err(format!(
                "`{reach}` is not launch, launch:PATH, headless:PATH or keeper:[DEST]/PROFILE"
            ));
        }
    };
    Ok(offer(set, &config.to_string()))
}

/// The code this brain folds records with: its seeds are keyed by it.
///
/// `HARNESS_FOLD` says what the fold is compiled from, but not which
/// features the packages built beside it turned on in its dependencies:
/// `serde_json` orders its maps one way in a build of this crate and another
/// in one of the store alone. A type's id does say: it holds the store
/// crate's identity, which cargo makes from the features, profile and
/// dependencies it was compiled with.
pub fn own_fold() -> FoldId {
    let mut compiled = DefaultHasher::new();
    TypeId::of::<Store>().hash(&mut compiled);
    let made = format!("{} {:016x}", env!("HARNESS_FOLD"), compiled.finish());
    FoldId(Digest::of(made.as_bytes()))
}

/// The build of this brain's own executable.
pub fn own_build() -> Result<BuildId, String> {
    std::env::current_exe()
        .and_then(|exe| build_of(&exe))
        .map_err(|e| format!("the brain's own executable: {e}"))
}

/// The build whose executable is at `exe`.
pub fn build_of(exe: &Path) -> std::io::Result<BuildId> {
    std::fs::read(exe).map(|bytes| BuildId::of(&bytes))
}

fn offer(set: &str, config: &str) -> Offer {
    Offer {
        set: set.into(),
        config: config.into(),
    }
}

/// The brain's systemd user unit, `harness-NAME.service`: the unit whose
/// cgroup this process is in, if that is a brain's. `None` for a brain no
/// unit runs, such as a test brain.
fn unit() -> Option<String> {
    let cgroup = std::fs::read_to_string("/proc/self/cgroup").ok()?;
    cgroup
        .lines()
        .filter_map(|l| l.rsplit('/').next())
        .find(|u| u.starts_with("harness-") && u.ends_with(".service"))
        .map(String::from)
}

/// What systemd is stopping, when it isn't to start this brain again.
#[derive(Clone, Copy)]
enum Stopped {
    /// The brain's unit alone.
    Unit,
    /// All the user runs: the machine is going down, or restarting.
    Machine,
}

/// What systemd is stopping for good, if it is: the job on the unit is a
/// `stop`, where one that starts it again signals it alike. None for a
/// brain no unit runs, or whose manager does not say, which loses nothing:
/// it is taken to be started again.
fn stopped_for_good() -> Option<Stopped> {
    let unit = unit()?;
    let said = |args: &[&str]| {
        let out = Command::new("systemctl").arg("--user").args(args).output();
        out.map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
            .unwrap_or_default()
    };
    // Its lines are `ID UNIT TYPE STATE`.
    let stopped = said(&["list-jobs", "--no-legend", "--plain", &unit])
        .lines()
        .any(|l| l.split_whitespace().nth(2) == Some("stop"));
    let machine = || said(&["is-system-running"]).trim() == "stopping";
    match stopped {
        false => None,
        true if machine() => Some(Stopped::Machine),
        true => Some(Stopped::Unit),
    }
}

/// This machine's name, as the limb on it is called.
fn hostname() -> String {
    let mut name = [0u8; 256];
    // SAFETY: `name` outlives the call, and its length is passed.
    let failed = unsafe { libc::gethostname(name.as_mut_ptr().cast(), name.len()) } != 0;
    let end = name.iter().position(|b| *b == 0).unwrap_or(name.len());
    match String::from_utf8_lossy(&name[..end]).into_owned() {
        name if !failed && !name.is_empty() => name,
        _ => "local".into(),
    }
}

/// How this launch came: [`Launch::Relaunched`] after a brain that shut
/// down; [`Launch::Started`] after a crash or on a new database. After a build whose [`Launched`] this one cannot read, `from`
/// is the last build it can.
fn launch_how(state: &State) -> Launch {
    match state.launch() {
        Some((_, before)) if state.shutdown().is_some() => Launch::Relaunched {
            from: before.build,
            by: None,
        },
        _ => Launch::Started,
    }
}
