//! The loop: act on each item of the to-do list, commit what happened,
//! repeat.

use std::any::TypeId;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use harness_core::build::{BuildId, FoldId, Launch, Launched};
use harness_core::call::{Call, CallEvent, Caller, Outcome, Output, Owner};
use harness_core::context::{Entry, EntryId, Message, Note, Rendered, Role, Span};
use harness_core::delivery::{Content, Delivery, Prompt};
use harness_core::fact::{Batch, Fact, Refusal};
use harness_core::id::{
    CallId, DeliveryId, Digest, LimbId, ModelCallId, ReplicaId, TaskId, Time, Timestamp, ToolUseId,
    ValueId,
};
use harness_core::legacy::LimbKind;
use harness_core::limb::{
    BROWSER, Defined, Hello, Host, Limb, LimbKey, LimbRow, Offer, Prepared, Reach, SHELL, ToolSet,
    WORKSPACE, Workdir, kind, normal,
};
use harness_core::live::Live;
use harness_core::message;
use harness_core::model_call::{Cap, Ending, ModelCall, ModelCallEvent, Stop, Window};
use harness_core::role::Tuning;
use harness_core::schema::{self, Record};
use harness_core::state::{State, TailRows, Todo};
use harness_core::task::{
    Abandoner, Compaction, Created, Drain, Draining, Input, Mandate, Mode, Move, Onto, Origin,
    Outcome as TaskOutcome, Scope, Start as TaskStart, Task, TaskEvent,
};
use harness_core::value::Bytes;
use harness_face_web::{Feed, Folded, Running, Storing};
use harness_fetch::Page;
use harness_substrate::{Error, Folding, Publisher, Schema, Up, View, What as Said};

use crate::gate::Passed;
use crate::link::{self, Conn, Wire};
use crate::process::{self, Ended, Process};
use harness_provider::{Client, Finished, Found, LoginError, Progress, ToolUse};
use harness_runtime::{Cancel, signals};
use harness_store::Store;

use crate::seeding::Seeding;
use crate::{programs, roles};
use harness_program::meta::{self, How, Started, Waited};
use harness_program::policy::Resend;
use harness_program::run::{self, RUN};
use harness_program::{carry, filter, history, kept, limit, max, open, page, policy, render, web};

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
    /// A signal asking the brain's process to stop.
    Signal(libc::c_int),
    /// The role files as they read now, or why they cannot be read.
    Roles(Result<Vec<roles::File>, String>),
    /// A record from one of Max's tabs.
    Tab(Box<Record>),
    /// What the program of a `run` call said.
    Program(CallId, programs::Said),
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
    seeding: Seeding,
    face: Face,
    pub(crate) client: Arc<Client>,
    pub(crate) events: Sender<Event>,
    inbox: Receiver<Event>,
    /// The programs running here, by their `run` call.
    pub(crate) programs: HashMap<CallId, programs::Running>,
    /// The fetches and web searches running here, by the call that asked.
    pub(crate) fetches: HashMap<CallId, crate::fetches::Running>,
    /// Each request's streamed events, for the face.
    feed: Feed,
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
    /// The model and context of each request without a first byte yet:
    /// fan-out gating.
    cold: HashMap<ModelCallId, (String, HashSet<EntryId>)>,
    /// Each request in flight: the thread that sends it, joined when it
    /// reports how it ended, and its stop.
    requests: HashMap<ModelCallId, (Cancel, JoinHandle<()>)>,
    /// The first of Max's tasks this launch found unfinished: the one
    /// whose result it prints.
    root: Option<TaskId>,
    started: Instant,
    reported: bool,
    /// Whether its shutdown hands over to the next build ([`HANDOVER`]).
    handing_over: bool,
    /// What ends its limbs, once it is stopped for good
    /// ([`crate::process::stop`]).
    ending: Vec<Child>,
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
            cold: HashMap::new(),
            requests: HashMap::new(),
            root: None,
            started: Instant::now(),
            reported: false,
            handing_over: false,
            ending: Vec::new(),
        };
        brain.append(Batch {
            values: Vec::new(),
            facts,
        });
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
            roles::batch(&files, &current, offered, &self.models, self.brain, at)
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

    /// Run until a signal has shut the brain down. The root's result is
    /// printed when it is done; the face keeps serving.
    pub fn run(&mut self) {
        loop {
            if self.down() {
                self.fetches.clear();
                return;
            }
            self.reap();
            self.pass_limits();
            self.work();
            self.ring();
            self.end_waits();
            self.run_programs();
            self.run_fetches();
            self.wake();
            self.check_limit();
            self.report();
            // Its last seed, or none, is decided once it has drained.
            if self.state().shutdown().is_none() {
                self.seeding.tend(&self.decider);
            }
            match self.inbox.recv_timeout(TICK) {
                Ok(event) => self.handle(event),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => unreachable!("the brain holds a sender"),
            }
            while let Ok(event) = self.inbox.try_recv() {
                self.handle(event);
            }
        }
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
            if self.state().todo(now).contains(&todo) {
                self.act(todo, now);
            }
        }
    }

    fn act(&mut self, todo: Todo, now: Timestamp) {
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
            Todo::Dispatch(call) => {
                let dispatched = panic::catch_unwind(AssertUnwindSafe(|| self.dispatch(call)));
                if let Err(panicked) = dispatched {
                    // Left open, it would end every brain after this one too.
                    self.fail_call(call, "The harness broke on this call, a bug in it, so whether it ran is not known. Don't make the same call again.");
                    panic::resume_unwind(panicked);
                }
            }
            Todo::Unroutable(call) => {
                let made = self.call(call).clone();
                let task = made.caller.task().and_then(|t| self.state().task(t));
                let said = match task.and_then(Task::context) {
                    Some(c) => open::unrouted(&c.binding, &made.tool, &self.value(made.input)),
                    None => format!("There is no tool `{}` in this context.", made.tool),
                };
                self.fail_call(call, &said);
            }
            Todo::Interrupt(call) => self.interrupt(call),
            Todo::Cut(request) => {
                if let Some((cancel, _)) = self.requests.get(&request) {
                    cancel.now();
                }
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
                });
            }
            Todo::Linger(task) => self.prompt(task, Prompt::Lingering),
            Todo::Look(task) => {
                if let Some(look) = self.state().look_for(task) {
                    self.fact(Fact::Task(task, TaskEvent::Looked(look)));
                }
            }
            Todo::SignIn => {
                if let Ok(true) = self.client.login().signed_in() {
                    self.fact(Fact::SignedIn);
                }
            }
        }
    }

    /// Move to the background the calls that reached their time limit, which
    /// their limbs keep running ([`limit`]).
    fn pass_limits(&mut self) {
        let facts: Vec<Fact> = (limit::moves(self.state()).into_iter())
            .map(|call| Fact::Call(call, CallEvent::Backgrounded))
            .collect();
        if !facts.is_empty() {
            self.append(Batch {
                values: Vec::new(),
                facts,
            });
        }
    }

    /// Ask a task for a turn.
    fn prompt(&mut self, to: TaskId, prompt: Prompt) {
        self.fact(Fact::Delivery(Delivery {
            id: DeliveryId(self.decider.next().event(0)),
            to,
            content: Content::Prompt(prompt),
        }));
    }

    /// Stop a member of a scope whose owner is stopping, with three quarters
    /// of the time the owner has left, so the owner has the rest for its
    /// own tidy-up turn after its members' reports are in.
    fn stop_member(&mut self, task: TaskId) {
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
        self.fact(Fact::Task(task, TaskEvent::Drain(stop)));
    }

    // Shutting down.

    /// A signal to stop the brain's process: the first commits a shutdown
    /// that lets the requests in flight finish until its deadline, the next
    /// brings the deadline to now. Tasks are not stopped: the next launch
    /// carries them on.
    fn signal(&mut self, signal: libc::c_int) {
        self.handing_over |= signal == HANDOVER;
        let again = self.state().shutdown().is_some();
        let within = if again { Duration::ZERO } else { policy::DRAIN };
        let name = signals::name(signal);
        if again {
            errln!("harness-brain: {name} again: stopping now");
        } else {
            errln!(
                "harness-brain: {name}: shutting down; requests in flight have {}s to finish (again to stop now)",
                within.as_secs()
            );
        }
        self.fact(Fact::Shutdown {
            within: policy::ms(within),
        });
        if !again && signal == libc::SIGTERM && stopped_for_good() {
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
    fn connect(&mut self, limb: LimbId) {
        let recently = |at: &Instant| at.elapsed() < RESTART;
        if self.links.contains_key(&limb)
            || self.limbs.contains_key(&limb)
            || self.failed.get(&limb).is_some_and(recently)
            || self.state().shutdown().is_some()
        {
            return;
        }
        // The brain's own sets run in its own process.
        let Some((host, existing)) = on_a_machine(self.state(), limb) else {
            return;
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
        match Process::attach(limb, existing, conn, said) {
            Ok(process) => {
                self.limbs.insert(limb, process);
            }
            Err(e) => {
                errln!("limb {limb}: cannot attach: {e}");
                self.unreached(limb, format!("cannot attach: {e}"));
            }
        }
    }

    /// The brain could not reach `limb`: try again after [`RESTART`], and
    /// record why, unless that is already the last thing recorded of it.
    fn unreached(&mut self, limb: LimbId, why: String) {
        self.failed.insert(limb, Instant::now());
        if self.state().failed(limb) != Some(why.as_str()) {
            self.fact(Fact::Reach {
                limb,
                reach: Reach::Failed { why },
            });
        }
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
                Ended::Left | Ended::Failed(_) if moving => self.connect(limb),
                Ended::Left => {}
                Ended::Failed(why) | Ended::Refused(why) => {
                    if self.state().shutdown().is_none() {
                        self.unreached(limb, why);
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
            self.fact(Fact::Reach { limb, reach });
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
        self.fact(Fact::Reach {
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
    fn root(&mut self, id: TaskId) {
        if let Some((start, values)) = self.restart(id) {
            self.moved(id, Move::Root(Box::new(start)), values);
        }
    }

    /// A new root for the task ([`Brain::start_of`]), or `None` while a limb
    /// has not described itself, or when it cannot be rendered: then the
    /// task fails.
    fn restart(&mut self, id: TaskId) -> Option<(TaskStart, Vec<Bytes>)> {
        match self.start_of(id)? {
            Ok(start) => Some(start),
            Err(why) => {
                self.fail_task(id, why);
                None
            }
        }
    }

    fn fail_task(&mut self, id: TaskId, why: impl Into<String>) {
        self.fact(Fact::Task(id, TaskEvent::Drain(Drain::Fail(why.into()))));
    }

    /// A new root for the task from its role's current version, its tool
    /// sets as their limbs describe them and the instructions of its working
    /// directory, or of the one it is moving to, with the bytes it names;
    /// `None` while a limb has not described a set or the directory is not
    /// ready.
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
        let workdir = match task.moving.clone().or_else(|| state.workdir(task)) {
            None => Vec::new(),
            Some(w) => match &state.prepared(w.limb, &w.dir)?.prepared {
                Prepared::Ready { instructions } => instructions.clone(),
                Prepared::Failed { .. } => return None,
            },
        };
        let prompt = String::from_utf8_lossy(&self.value(role.prompt)).into_owned();
        Some(
            render::root(
                harness_provider::IDENTITY,
                task.tuning.model(role),
                &prompt,
                &refs,
                &workdir,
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
    fn moved(&mut self, id: TaskId, movement: Move, values: Vec<Bytes>) -> bool {
        self.append(Batch {
            values,
            facts: vec![Fact::Task(id, TaskEvent::Moved(movement))],
        })
    }

    /// Compact the task if the round of its compaction call is over: its
    /// context starts again where [`policy::keeps`] says, with what it
    /// packed. False when it packed nothing, or was told how compacting
    /// changed instead ([`carry::untold`]).
    fn compact(&mut self, task: &Task) -> bool {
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
            return false;
        };
        // A stopping task's tidy-up turn is its last: its report ends it,
        // and there is nothing to carry on into.
        if task.ends() && !(ask.report.is_some() && task.tidying()) {
            return false;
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
                self.fact(Fact::Task(task.id, TaskEvent::Moving(None)));
                refreshed = self.state().task(task.id).cloned();
                refreshed.as_ref().unwrap_or(task)
            }
            None => task,
        };
        let window = self.window(task);
        // Where the directory it works in can no longer be made ready, a
        // new root there would wait for ever.
        let stuck = |state: &State| {
            task.moving.is_none()
                && state.workdir(task).is_some_and(|w| {
                    (state.prepared(w.limb, &w.dir))
                        .is_some_and(|r| matches!(r.prepared, Prepared::Failed { .. }))
                })
        };
        let state = self.state();
        // A compaction the build before accepted goes back where the agent's
        // instructions said it would.
        let untold = task.moving.is_none() && carry::untold(state, &|v| self.value(v), task);
        let checkpoint = policy::keeps(state, task, window)
            .or_else(|| policy::checkpoint(state, task).filter(|_| untold || stuck(state)));
        let (onto, values) = match checkpoint {
            Some(at) => (Onto::Checkpoint(at), Vec::new()),
            None => match self.restart(task.id) {
                None => return true,
                Some((start, values)) => (Onto::Fresh(Box::new(start)), values),
            },
        };
        let calls = round(task, Some(call));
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
        if !self.compacted(task, packed, onto, values, report) {
            // Otherwise the next send would ask for the same compaction.
            self.fail_task(task.id, "its compaction was refused, a bug in the brain");
        }
        true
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
    ) -> bool {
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
    fn afresh(&mut self, task: &Task, why: carry::Why) {
        let Some((start, values)) = self.restart(task.id) else {
            return;
        };
        let calls = round(task, None);
        let packed = Packed {
            why,
            by: None,
            note: None,
            calls: &calls,
            moved: task.moving.as_ref().map(|w| carry::Moved::To(&w.dir)),
        };
        let onto = Onto::Fresh(Box::new(start));
        if !self.compacted(task, packed, onto, values, None) {
            // Otherwise the next send would start it again.
            self.fail_task(task.id, "its new root was refused, a bug in the brain");
        }
    }

    /// Whether `head`, a request's, is the first since its agent compacted.
    fn just_packed(&self, head: EntryId) -> bool {
        let state = self.state();
        // One that appended nothing ended at the carry itself.
        let base = state.request(head).map_or(head, |r| r.call.base);
        state.compacted(base).is_some_and(|c| c.by.is_some())
    }

    /// Whether the harness has already started `task` again for a request the
    /// provider refused, [`policy::STARTED_AGAIN`] responses or fewer before
    /// `head` in the same turn: what filled its context, or was refused in
    /// it, is likely back, and would be each time.
    fn started_again(&self, task: TaskId, head: EntryId) -> bool {
        let state = self.state();
        let (mut at, mut responses) = (Some(head), 0);
        while let Some(entry) = at
            && responses <= policy::STARTED_AGAIN
        {
            if let Some(c) = state.compacted(entry).filter(|c| c.task == task) {
                let woke = state.yielded(c.from);
                if c.by.is_none() || woke {
                    return !woke;
                }
                at = Some(c.from);
                continue;
            }
            if state.yielded(entry) {
                return false;
            }
            responses += u32::from(state.response(entry).is_some());
            at = state.entry(entry).and_then(Entry::parent);
        }
        false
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

    fn send(&mut self, id: TaskId, now: Timestamp) {
        let task = self.state().task(id).expect("a task to send for").clone();
        let ending = task.ends();
        if self.compact(&task) {
            return;
        }
        let head = task.head().expect("a ready task has a context");
        let failures = task.live().map_or(0, |l| l.failures);
        // Nothing is in flight for a ready task, so every turn has ended. One
        // that sent what the head is failed, and says how to go on; after a
        // compaction since, none has.
        let last = (self.state().last_request(id))
            .filter(|m| m.call.head() == head)
            .and_then(|m| m.ended.as_ref());
        match last.and_then(|e| policy::resend(e, failures)) {
            // Only what it brought can be to blame, since its role's root is
            // everyone's: it goes on without that, once.
            Some(Resend::Fail(_))
                if !ending && self.just_packed(head) && !self.started_again(id, head) =>
            {
                return self.afresh(&task, carry::Why::Refused);
            }
            Some(Resend::Fail(why)) => return self.fail_task(id, why),
            Some(Resend::At(at)) if now < at => return,
            _ => {}
        }
        // What follows is read off the head: the response it is, if any,
        // while nothing has moved on from it but its calls' results.
        let state = self.state();
        let said = state
            .response(head)
            .and_then(|m| Some((m, &m.ended.as_ref()?.ending)));
        match said {
            Some((
                _,
                Ending::Responded {
                    stop: Stop::Refused,
                    ..
                },
            )) => return self.filtered(&task),
            // A context the provider no longer accepts starts again from a
            // new root, with the note the agent last packed and what has
            // been said to it since.
            Some((
                _,
                Ending::Responded {
                    stop: Stop::ContextWindow,
                    ..
                },
            )) => {
                if ending || self.started_again(id, head) {
                    let reason = if ending {
                        "its context filled during its tidy-up turn"
                    } else {
                        "its context filled again soon after the harness had started it afresh"
                    };
                    return self.fail_task(id, reason);
                }
                return self.afresh(&task, carry::Why::Full);
            }
            // A standing task woken after its turn ended starts again from
            // a new root, which shows what it watches as it is now
            // ([`Mode::Standing`]).
            Some((
                _,
                Ending::Responded {
                    stop: Stop::EndTurn,
                    ..
                },
            )) if task.mode == Mode::Standing && !ending => {
                return self.afresh(&task, carry::Why::Woke);
            }
            _ => {}
        }
        let Next {
            call,
            values,
            model,
        } = next(self.state(), &|v| self.value(v), &task, false);
        if policy::hold(
            head,
            &model,
            self.cold.values().map(|(m, c)| (m.as_str(), c)),
        ) {
            return;
        }
        if values.iter().any(|v| v.0.len() > Bytes::LIMIT) {
            let most = Bytes::LIMIT >> 20;
            let why = format!(
                "what it was sent since its last turn is over {most} MiB, the most one turn holds"
            );
            return self.fail_task(id, why);
        }
        let appended: Vec<EntryId> = call.entries().into_iter().map(|(e, _)| e).collect();

        let request = ModelCallId(self.decider.next().event(0));
        if !self.append(Batch {
            values,
            facts: vec![Fact::ModelCall(request, ModelCallEvent::Sent(call.clone()))],
        }) {
            return self.fail_task(id, "its next request was refused, a bug in the brain");
        }

        let base: Vec<(EntryId, Entry)> = self
            .state()
            .context(head)
            .into_iter()
            .map(|(id, entry)| (id, entry.clone()))
            .collect();
        let mut named = vec![call.params];
        named.extend(call.appends.iter().map(|m| m.content));
        for (_, entry) in &base {
            match entry {
                Entry::Root(root) => named.extend([root.system, root.tools]),
                Entry::Message { message, .. } => named.push(message.content),
            }
        }
        let bytes: HashMap<ValueId, Vec<u8>> =
            named.into_iter().map(|v| (v, self.value(v))).collect();
        self.cold.insert(
            request,
            (
                model,
                base.iter().map(|(id, _)| *id).chain(appended).collect(),
            ),
        );
        let cancel = Cancel::new();
        let client = self.client.clone();
        let events = self.events.clone();
        let feed = self.feed.clone();
        let stop = cancel.clone();
        let thread = thread::spawn(move || {
            let base: Vec<(EntryId, &Entry)> = base.iter().map(|(id, e)| (*id, e)).collect();
            let finished = client.send(
                &call,
                &base,
                |id| bytes.get(&id).cloned(),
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
            );
            let _ = events.send(Event::Finished(request, finished));
        });
        self.requests.insert(request, (cancel, thread));
    }

    /// Go on from `task`'s last response, which a safety filter stopped
    /// ([`filter`]): from before what probably set it off. Stopped again soon
    /// after, a chat waits for Max, and goes on once something new reaches
    /// it; a task without him ends, its context back at a place it can be
    /// resumed from.
    fn filtered(&mut self, task: &Task) {
        let state = self.state();
        let head = task.head().expect("a task with a response has a head");
        let (turn, record) = (state.model_calls())
            .find(|(_, m)| m.response == Some(head) && m.call.task == task.id)
            .map_or((None, state.response(head)), |(id, m)| (Some(id), Some(m)));
        let record = record.expect("a response is a model call's");
        let said = (record.ended.as_ref())
            .and_then(|e| filter::stopped(&e.ending))
            .unwrap_or_default();
        if task.ends() {
            let why = "Anthropic's safety filter stopped its reply during its tidy-up turn";
            return self.fail_task(task.id, format!("{why}{}", filter::given(&said)));
        }
        let again = filter::again(state, record);
        // One it resumed from, which no move of its own goes back past.
        let Some(turn) = turn else {
            return self.afresh(task, carry::Why::Filtered);
        };
        if !again && self.just_packed(record.call.head()) {
            return self.afresh(task, carry::Why::Filtered);
        }
        let to = filter::back_to(state, task, record, again);
        let chat = task.mode == Mode::UserFacing;
        if again && chat && task.pending.is_empty() {
            return self.fact(Fact::Task(task.id, TaskEvent::Drain(Drain::ToMax { turn })));
        }
        if !self.moved(task.id, Move::Back { to }, Vec::new()) {
            // Otherwise the next send would go back again.
            return self.fail_task(
                task.id,
                format!(
                    "{}; going back was refused, a bug in the brain",
                    filter::ended(&said)
                ),
            );
        }
        if again && !chat {
            self.fail_task(task.id, filter::ended(&said));
        }
    }

    fn first_byte(&mut self, request: ModelCallId) {
        self.cold.remove(&request);
        self.fact(Fact::ModelCall(request, ModelCallEvent::FirstByte));
    }

    fn finished(
        &mut self,
        request: ModelCallId,
        finished: Result<Finished, harness_provider::Error>,
    ) {
        self.cold.remove(&request);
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
        // It would be the same unusable request each time.
        let unusable = match &finished {
            Err(e @ harness_provider::Error::Request(_)) => Some(e.to_string()),
            _ => None,
        };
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
                    unreadable: false,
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
        batch.values.extend(value.map(Bytes));
        batch.facts.push(Fact::ModelCall(
            request,
            ModelCallEvent::Ended {
                ending,
                usage,
                quota,
            },
        ));
        self.append(batch);
        if let Some(why) = unusable {
            self.fail_task(task, why);
        }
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

    fn dispatch(&mut self, id: CallId) {
        let record = self.state().call(id).expect("a call to dispatch");
        let call = record.call.clone();
        let Some(limb) = record.limb else {
            return self.fail_call(id, "The harness routed this call nowhere.");
        };
        if let Some(instead) = removed(&call.tool) {
            return self.fail_call(id, instead);
        }
        let started = meta::started(&call.tool, &self.value(call.input));
        match (&call.caller, started) {
            (_, Ok(None)) | (Caller::Background { .. } | Caller::Max { .. }, _) => {}
            (Caller::Agent { .. }, Ok(Some(started))) => return self.start(id, started),
            (Caller::Agent { .. }, Err(why)) => {
                return self.fail_call(id, &format!("Not started: {why}."));
            }
            (Caller::Program { .. }, _) => {
                let said = "A program has no `background` or `chat`: start the call, and await it when you need it.";
                return self.fail_call(id, said);
            }
        }
        // The brain's own sets are told apart by tool name: Max's reading of
        // the plan's usage, `history`'s reads, the page's, and the rest,
        // `meta`'s and `max`'s.
        if self.state().resolve(limb) == Some(self.brain) {
            return match call.tool.as_str() {
                web::USAGE => self.read_usage(id, &call),
                history::FIND | history::CONTEXT | meta::OUTPUT => self.history(id, &call),
                tool if page::TOOLS.contains(&tool) => self.page(id, &call),
                meta::WAKE => self.set_wake(id, &call),
                kept::KEEP | kept::KEPT => self.kept(id, &call),
                // Started from the record ([`Brain::run_programs`],
                // [`Brain::run_fetches`]).
                RUN | web::FETCH | web::SEARCH => self.fact(Fact::Call(id, CallEvent::Dispatched)),
                _ => self.meta(id, &call),
            };
        }
        // The limb runs it from its row.
        self.fact(Fact::Call(id, CallEvent::Dispatched));
    }

    /// An agent's `wake`: dispatched and, as a call of its round, moved to
    /// the background in one batch, or failed saying why. It settles when
    /// it is due ([`Brain::ring`]).
    fn set_wake(&mut self, id: CallId, call: &Call) {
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
                self.answer(id, batch);
            }
            Err(why) => self.fail_call(id, &format!("No wake set: {why}.")),
        }
    }

    /// Settle every `wait` whose own time has come. One that came while no
    /// brain ran settles at the first look after.
    fn end_waits(&mut self) {
        let now = now();
        let state = self.decider.state();
        let open = |id: &CallId| state.call(*id).is_some_and(|c| c.settled.is_none());
        self.due.retain(|id, _| open(id));
        let waits: Vec<(CallId, ValueId, Timestamp)> = (state.open_calls())
            .filter(|(_, r)| r.call.tool == meta::WAIT && r.dispatched.is_some())
            .filter(|(_, r)| r.limb.and_then(|l| state.resolve(l)) == Some(self.brain))
            .map(|(id, r)| (id, r.call.input, r.made.at))
            .collect();
        for (id, input, made) in waits {
            let due = match self.due.get(&id) {
                Some(due) => *due,
                None => {
                    // Checked when it was dispatched.
                    let ends = meta::wait_ends(&self.value(input), made).ok().flatten();
                    let due = ends.unwrap_or(Timestamp(i64::MAX));
                    self.due.insert(id, due);
                    due
                }
            };
            if due <= now || self.state().stopped(id) {
                self.due.remove(&id);
                self.settle_wait(id, due <= now);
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
                let outcome = Outcome::Interrupted { partial: None };
                self.fact(Fact::Call(id, CallEvent::Settled(outcome)));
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
                    self.append(batch);
                }
            }
        }
    }

    /// Run Max's call to the provider off the loop's thread, the way a
    /// request runs, and settle it when it reports. It only reads, so it is
    /// not stopped at shutdown: a later brain runs it again.
    fn read_usage(&mut self, id: CallId, call: &Call) {
        if !matches!(call.caller, Caller::Max { .. }) {
            let said = format!("The harness offers agents no tool `{}`.", call.tool);
            return self.fail_call(id, &said);
        }
        self.fact(Fact::Call(id, CallEvent::Dispatched));
        let client = self.client.clone();
        let events = self.events.clone();
        thread::spawn(move || {
            let reading = client.usage(&Cancel::new());
            let _ = events.send(Event::Usage(Some(id), reading));
        });
    }

    /// Run an agent's `find`, or its `read` of a chat, of Max's words or of a
    /// call's output, settling it in the batch of its
    /// dispatch: it only reads the state and the store.
    fn history(&mut self, id: CallId, call: &Call) {
        let mut value = None;
        let said = match call.caller.owner() {
            Owner::Task(task) => {
                let state = self.state();
                let input = self.arguments(call.input);
                let read = |v| self.decider.storage().value(v).ok().flatten();
                match call.tool.as_str() {
                    history::FIND => history::find(state, &self.face.index, &read, &local, &input),
                    meta::OUTPUT => {
                        let task = state.task(task).expect("the calling task");
                        open::output(state, &read, &|v| self.value(v), task, &input).map(|o| {
                            value = Some(o.value);
                            o.model
                        })
                    }
                    _ => history::context(state, &read, &local, &input),
                }
            }
            Owner::Max => Err(format!("The harness offers Max no tool `{}`.", call.tool)),
        };
        let mut batch = Batch {
            values: Vec::new(),
            facts: vec![Fact::Call(id, CallEvent::Dispatched)],
        };
        settled(id, said, value.filter(|_| open::programs(call)), &mut batch);
        self.answer(id, batch)
    }

    /// Run a program's `keep` or `kept`, settling it in the batch of its
    /// dispatch: what is kept is read off the record.
    fn kept(&mut self, id: CallId, call: &Call) {
        let (said, value) = match kept::run(self.state(), &|v| self.value(v), call) {
            Ok((said, given)) => (Ok(said), Some(given)),
            Err(why) => (Err(why), None),
        };
        let mut batch = Batch {
            values: Vec::new(),
            facts: vec![Fact::Call(id, CallEvent::Dispatched)],
        };
        settled(id, said, value, &mut batch);
        self.answer(id, batch)
    }

    /// Run an agent's page tool, settling it in the batch of its dispatch
    /// with what it did ([`page::run`]).
    fn page(&mut self, id: CallId, call: &Call) {
        let mut batch = Batch {
            values: Vec::new(),
            facts: vec![Fact::Call(id, CallEvent::Dispatched)],
        };
        let Owner::Task(task) = call.caller.owner() else {
            let said = format!("The harness offers Max no tool `{}`.", call.tool);
            return self.fail_call(id, &said);
        };
        let task = self.state().task(task).expect("the calling task").clone();
        let input = self.arguments(call.input);
        let done = page::run(
            self.state(),
            &|v| self.value(v),
            &local,
            &task,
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
        let client = self.client.clone();
        let events = self.events.clone();
        thread::spawn(move || {
            let reading = client.usage(&Cancel::new());
            let _ = events.send(Event::Usage(None, reading));
        });
    }

    /// A reading of the plan's usage: Max's call settles with it, and room
    /// in the plan's windows ends a limit's wait early.
    fn read(&mut self, id: Option<CallId>, reading: Result<BTreeMap<String, Window>, String>) {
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
        if !batch.facts.is_empty() {
            self.append(batch);
        }
    }

    /// Run a meta call: what it does is said in the same batch as its
    /// dispatch, a spawn's members included, or it fails at once with
    /// nothing done. A tool the brain does not have only fails.
    fn meta(&mut self, id: CallId, call: &Call) {
        // The state lets Max call any tool of the brain's, and `meta`
        // offers him none. Of an agent's background work, only a spawn
        // comes here ([`meta::background_call`]).
        let Owner::Task(parent) = call.caller.owner() else {
            let said = format!("The harness offers Max no tool `{}`.", call.tool);
            return self.fail_call(id, &said);
        };
        let parent = self
            .state()
            .task(parent)
            .expect("the spawning task")
            .clone();
        let mut batch = Batch {
            values: Vec::new(),
            facts: vec![Fact::Call(id, CallEvent::Dispatched)],
        };
        let input = self.arguments(call.input);
        // Only a stopping task's tidy-up turn makes calls while it ends: it
        // can attach and report, but nothing new can start.
        let reports = call.tool == meta::COMPACT_AND_REPORT || call.tool == meta::ATTACH;
        let said = if parent.ends() && !(reports && parent.tidying()) {
            Err(ENDING.to_owned())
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
            let asked = dir.and_then(|dir| match dir {
                Some(_) if !directory => {
                    Err("your role works in no directory, so `dir` means nothing to you".to_string())
                }
                Some(dir) => self.workdir(&parent, Some(dir)).and_then(|to| {
                    match self.state().workdir(&parent) {
                        Some(now) if now.limb == to.limb && now.dir == to.dir => Err(format!(
                            "you already work in `{}`",
                            to.dir.display()
                        )),
                        _ => Ok(Some(to)),
                    }
                }),
                None if call.tool == meta::COMPACT_AND_CONTINUE
                    && !predates
                    && meta::repeats(self.state(), &parent) =>
                {
                    Err("you compacted last and have made no other call since, so there is nothing to replace. \
Carry on with your next step, or, if your work is done, call `compact_and_report`"
                        .to_string())
                }
                None => Ok(None),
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
            // Max's words moved it out of its round before it was
            // dispatched, while its task was paused.
            let moved = self
                .state()
                .call(id)
                .is_some_and(|c| c.backgrounded.is_some());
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
                let text = Bytes::from(telling.words.as_str());
                let message = message::Message {
                    call: id,
                    words: text.id(),
                    quotes: telling.quotes,
                };
                batch.values.push(text);
                batch.facts.push(Fact::Delivery(Delivery {
                    id: DeliveryId(self.decider.next().event(batch.facts.len() as u32)),
                    to: telling.to,
                    content: Content::Message(message),
                }));
                words(&telling.said)
            })
        } else if call.tool == meta::STOP || call.tool == meta::PASS {
            self.hand(&call.tool, &parent, &input, &mut batch)
                .map(|said| words(&said))
        } else if [max::SETTINGS, max::DONE, max::ABANDON].contains(&call.tool.as_str()) {
            let asked = match call.tool == max::SETTINGS {
                true => max::settings(self.state(), &parent, &input),
                false => max::end(self.state(), &parent, &call.tool, &input),
            };
            match asked {
                // After its settlement, so an abandon stopping the round
                // finds this call settled.
                Ok((event, said)) => {
                    settle(id, Ok(words(&said)), &mut batch);
                    batch.facts.push(Fact::Task(parent.id, event));
                    return self.answer(id, batch);
                }
                Err(why) => Err(why),
            }
        } else if call.tool == meta::SPAWN {
            let chats = matches!(call.caller, Caller::Background { .. })
                && self.state().faces_max(parent.id);
            match self.members(id, &parent, &input, chats, &mut batch) {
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
    fn answer(&mut self, id: CallId, batch: Batch) {
        let Err(why) = self.say(batch) else {
            return;
        };
        let (model, failed) = render::failed(&format!("Nothing was done: {why}."));
        self.append(Batch {
            values: vec![model],
            facts: vec![
                Fact::Call(id, CallEvent::Dispatched),
                Fact::Call(id, CallEvent::Settled(failed)),
            ],
        });
    }

    /// Start the background work an agent's call `id` asks for, and settle
    /// it, never sent anywhere itself. What a spawn would create is checked now, so a mistake is the
    /// agent's to fix rather than a message later.
    fn start(&mut self, id: CallId, started: Started) {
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
            if call.tool == meta::SPAWN {
                let facing = state.faces_max(parent.id);
                let input = render::arguments(&input.0);
                self.members(made, &parent, &input, facing, &mut Batch::default())?;
            }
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
            if sent {
                batch.facts.push(Fact::Call(made, CallEvent::Dispatched));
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
        let said = said.map_err(|why| format!("Not started: {why}."));
        settle(id, said, &mut batch);
        if let Err(why) = self.say(batch) {
            self.fail_call(id, &format!("Not started: {why}."));
        }
    }

    /// A `stop` or `pass` of one of `parent`'s running background calls:
    /// its fact, appended to `batch`, and what the call says.
    fn hand(
        &self,
        tool: &str,
        parent: &Task,
        input: &[u8],
        batch: &mut Batch,
    ) -> Result<String, String> {
        let state = self.state();
        let (target, why) = meta::owned(state, parent, input)?;
        if tool == meta::STOP {
            batch.facts.push(Fact::Call(target, CallEvent::Abandon));
            return Ok(
                "Stopping it: its outcome comes to you as a message, with no need to `wait` for it.".into(),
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
        let quotes = spawn
            .quotes
            .iter()
            .map(|label| meta::quoted(state, parent, label))
            .collect::<Result<Vec<_>, String>>()?;
        for mut member in spawn.members {
            // A resume's own quotes.
            let mut own = Vec::new();
            let origin = match member.how {
                How::Fork => Origin::Fork { from: parent.id },
                How::Resume { agent, ref quotes } => {
                    let own_agents =
                        (state.tasks()).filter(|t| state.owner(t.id) == Some(parent.id));
                    let from = Task::named(own_agents, &agent)
                        .pop()
                        .ok_or(format!("you started no agent named `{agent}`"))?;
                    own = (quotes.iter())
                        .map(|label| meta::quoted(state, parent, label))
                        .collect::<Result<Vec<_>, String>>()?;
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
                    quotes: if fresh { quotes.clone() } else { own },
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
        Ok(Workdir {
            limb,
            dir: normal(&dir),
            branch: None,
        })
    }

    /// Every member of a spawn's scope is done: settle it with their results,
    /// in the order they were created, which is the order the spawn named
    /// them.
    fn settle_scope(&mut self, id: CallId) {
        let mut observes = Vec::new();
        let input = self.state().call(id).expect("a spawn to settle").call.input;
        let mut names = meta::names(&self.value(input)).into_iter();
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
        let model = meta::result(&results);
        let program = (self.state().call(id))
            .is_some_and(|c| matches!(c.call.caller, Caller::Program { .. }));
        let value = program.then(|| {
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
        self.append(Batch {
            values: [Some(model), value].into_iter().flatten().collect(),
            facts: vec![Fact::Call(
                id,
                CallEvent::Settled(Outcome::Completed(output)),
            )],
        });
    }

    /// A wait is due to settle: with the results of what it waits on that
    /// has landed, completed, or, if its task is stopping, interrupted. Its
    /// own time has come when `timed`.
    fn settle_wait(&mut self, id: CallId, timed: bool) {
        let record = self.state().call(id).expect("a wait to settle");
        if let Caller::Program { task, .. } = record.call.caller {
            if self.state().stopped(id) {
                let outcome = Outcome::Interrupted { partial: None };
                return self.fact(Fact::Call(id, CallEvent::Settled(outcome)));
            }
            let input = self.arguments(record.call.input);
            let task = self.state().task(task).expect("the calling task").clone();
            let mut batch = Batch::default();
            self.waited(id, &task, &input, &mut batch);
            self.append(batch);
            return;
        }
        let waited = meta::waited(self.state(), &|v| self.value(v), id, timed);
        let Some((model, completed)) = waited else {
            return self.fail_call(id, "The harness lost what this wait was on.");
        };
        let output = Output {
            model: model.id(),
            full: None,
            value: None,
            observes: Vec::new(),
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
        });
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
    /// went, or give it up as unknown if its limb cannot be reached to ask.
    fn interrupt(&mut self, id: CallId) {
        let record = self.state().call(id).expect("a call to interrupt");
        let limb = record.limb;
        if record.routes.is_some() && record.dispatched.is_some() {
            return self.stopped_program(id);
        }
        let settled = if record.dispatched.is_none() {
            Some(Outcome::Interrupted { partial: None })
        } else if limb.is_some_and(|l| self.state().connected(l).is_none()) {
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
        self.fact(Fact::Call(id, CallEvent::Stopping { within }));
    }

    /// Settle a call the brain answers itself as failed, saying why.
    pub(crate) fn fail_call(&mut self, id: CallId, said: &str) {
        let (model, failed) = render::failed(said);
        self.append(Batch {
            values: vec![model],
            facts: vec![Fact::Call(id, CallEvent::Settled(failed))],
        });
    }

    // What arrives.

    fn handle(&mut self, event: Event) {
        match event {
            Event::FirstByte(request) => self.first_byte(request),
            Event::Finished(request, finished) => self.finished(request, finished),
            Event::Usage(call, reading) => self.read(call, reading),
            Event::Program(run, said) => self.program_said(run, said),
            Event::Fetched(call, page) => self.fetched(call, page),
            Event::Searched(call, found) => self.searched(call, found),
            Event::Signal(signal) => self.signal(signal),
            Event::Roles(read) => self.roles(read),
            Event::Tab(record) => {
                // A tab new to the brain is one of Max's faces.
                let replica = record.at.replica;
                if !self.state().is_face(replica) {
                    self.fact(Fact::Face(replica));
                }
                self.include(*record);
            }
            Event::Link(conn, link::Said::Joined(hello, wire)) => self.joined(conn, hello, wire),
            Event::Link(conn, link::Said::Up(up)) => match *up {
                // Only the current link speaks for its limb.
                Up::Record(record) => self.heard(conn, record),
                Up::Live(live) => self.feed.push(live.live),
                // A limb states no want.
                Up::Want(want) => match want.want {},
            },
            Event::Link(conn, link::Said::Left) => self.left(conn),
        }
    }

    // The brain's records.

    /// Say one of the brain's own facts that names no value.
    pub(crate) fn fact(&mut self, fact: Fact) {
        self.append(Batch {
            values: Vec::new(),
            facts: vec![fact],
        });
    }

    /// Say the brain's own batch, at [`schema::Brain::next`], which the ids
    /// it creates are minted from. A refusal is a bug in the brain: nothing
    /// is written and it is logged, but the brain carries on, since one bad
    /// batch must not take down every chat. False when refused.
    pub(crate) fn append(&mut self, batch: Batch) -> bool {
        let shown: String = format!("{:?}", batch.facts).chars().take(600).collect();
        match self.say(batch) {
            Ok(()) => true,
            Err(why) => {
                errln!("harness-brain: a bug: it refused its own batch ({why:?}): {shown}");
                false
            }
        }
    }

    /// Say the brain's own batch, or, if the state refuses it, nothing.
    pub(crate) fn say(&mut self, batch: Batch) -> Result<(), Refusal> {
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
    fn include(&mut self, record: Record) {
        let from = record.at;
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
                if let Ok(Some(bytes)) = store.value(id) {
                    rows.insert(LimbKey::Value(id), LimbRow::Value(Bytes(bytes)));
                }
            }
            let view = View {
                as_of,
                standing: self.decider.standing(link.replica),
                rows,
            };
            // `Superseded` changes on a line of its own: a limb of a build
            // before it cannot read it, and drops that line whole.
            let mut before = view.clone();
            let held = link
                .publisher
                .shipped()
                .and_then(|v| v.rows.get(&LimbKey::Superseded))
                .cloned();
            match held {
                Some(row) => before.rows.insert(LimbKey::Superseded, row),
                None => before.rows.remove(&LimbKey::Superseded),
            };
            for view in [before, view] {
                if let Some(down) = link.publisher.publish(view) {
                    let _ = link.wire.send(down);
                }
            }
        }
    }

    fn elapsed(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    fn log(&self, at: Time, fact: &Fact) {
        let mut line = harness_face_web::describe(self.state(), fact);
        if let Fact::Call(id, CallEvent::Made(call)) = fact
            && self
                .state()
                .call(*id)
                .and_then(|c| c.limb)
                .is_some_and(|l| self.state().resolve(l) != Some(self.brain))
        {
            let input = String::from_utf8_lossy(&self.value(call.input))
                .chars()
                .take(200)
                .collect::<String>();
            line = format!("{line} {input}");
        }
        outln!("{:>7.1}s {at}  {line}", self.elapsed());
    }

    /// Print the result of the task this launch started once it is done.
    fn report(&mut self) {
        if self.reported {
            return;
        }
        if self.root.is_none() {
            let unfinished = self
                .state()
                .tasks()
                .find(|t| t.scope == Scope::Max && !t.is_done());
            self.root = unfinished.map(|t| t.id);
        }
        let Some(outcome) = self
            .root
            .and_then(|r| self.state().task(r))
            .and_then(Task::outcome)
        else {
            return;
        };
        let said = match outcome {
            TaskOutcome::Result { entry } => self.visible(*entry),
            TaskOutcome::Abandoned { by, report } => self.cancelled(*by, *report),
            other => format!("{other:?}"),
        };
        outln!("\n== the task is done; its result:\n\n{said}\n");
        self.reported = true;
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

/// The roles an agent in `role` can start: those it names whose every tool
/// set some limb offers. So one for a browser this machine doesn't have
/// (`browser:kibra`) is never offered, rather than started without it.
fn startable<'a>(
    state: &'a State,
    role: &harness_core::role::Role,
) -> Vec<&'a harness_core::role::Role> {
    let offered = |set: &String| state.limbs().any(|l| l.offer(set).is_some());
    (role.starts.iter())
        .filter_map(|id| state.role(*id))
        .filter(|r| r.tools.iter().all(offered))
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
    // Only a context that has changes already gets another: the build that may
    // take this one's place has to know them.
    let before = (state.last_sent(head))
        .filter(|sent| !sent.call.efforts.is_empty())
        .map(|sent| (&sent.call, value(sent.call.params)));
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
    if first && let Some(brief) = render::briefing(state, value, &local, task) {
        appends.push(user(render::blocks(&brief), &mut values));
        renders.push(Span {
            from: Rendered::Note(Note::Brief),
            blocks: brief.len(),
        });
    }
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
fn words(said: &str) -> Bytes {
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
/// what a compaction carries.
fn round(task: &Task, except: Option<CallId>) -> Vec<CallId> {
    task.pending
        .iter()
        .filter_map(|p| match *p {
            Input::Result(c) if Some(c) != except => Some(c),
            _ => None,
        })
        .collect()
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

/// Whether systemd is stopping this brain's unit rather than starting it
/// again: the job on the unit, which both signal alike, is a `stop`. A
/// brain no unit runs, or whose manager does not say, is taken to be
/// started again, which loses nothing.
fn stopped_for_good() -> bool {
    let Some(unit) = unit() else {
        return false;
    };
    let jobs = Command::new("systemctl")
        .args(["--user", "list-jobs", "--no-legend", "--plain", &unit])
        .output();
    // Its lines are `ID UNIT TYPE STATE`.
    jobs.is_ok_and(|out| {
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .any(|l| l.split_whitespace().nth(2) == Some("stop"))
    })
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
