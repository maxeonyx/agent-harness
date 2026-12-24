//! Running a limb's calls, each at most once.
//!
//! A call is run on its own thread, after the calls its task made before it
//! on the same limb have ended, whichever of its tool sets they went to: a model writes one response's tool uses in
//! the order it means them to happen (write a file, then commit it), so
//! they run in that order. A call of a held tool
//! ([`harness_core::limb::Tool::held`]) or one started in the background runs
//! after them too, but nothing waits on it. Calls moved to the background
//! ([`harness_core::call::CallEvent::Backgrounded`]) keep their order among
//! those moved with them, and later calls don't wait for them. Other tasks'
//! calls run alongside.
//!
//! Each call is marked on disk as started before it has any effect, and
//! settled in the log before it stops running. So a call row runs at most
//! once, however often a crash of the brain or of the limb makes it arrive:
//! it is left to the settlement the log holds, left running, run for the
//! first time, rerun if its tool allows, or settled as
//! [`Outcome::Unknown`] when the instance running it was cut off. Never a
//! failure that did not happen.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, PipeReader, PipeWriter};
use std::os::fd::{AsRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use harness_core::call::{Call, Caller, Outcome, Owner};
use harness_core::id::{CallId, TaskId};
use harness_core::limb::{LimbKey, Moved};
use harness_core::value::Bytes;
use harness_runtime::Cancel;

use crate::set::Ran;
use crate::{CallRow, Report, Rows, SHUTDOWN, Voice, guard, instant, lock};

/// A limb's running calls, and its marks of those it started.
pub struct Calls {
    voice: Arc<Voice>,
    /// A file per call started and not yet known settled by the brain.
    started: PathBuf,
    running: Arc<Mutex<HashMap<CallId, Running>>>,
    /// For each task, the end of its latest call: it hangs up when that
    /// call ends, and the task's next call waits for that. Those moved to
    /// the background together, by the record that did, are a line of their
    /// own, and so is each [`Tool::line`] of its programs'.
    latest: Mutex<HashMap<Line, PipeReader>>,
    /// Shutting down: no new call runs, and a stopped one says why.
    shutting_down: Arc<AtomicBool>,
    /// Moving onto another build: no new call runs. Changed only under
    /// `running`'s lock.
    moving: AtomicBool,
}

/// The calls of a task that run one after another.
type Line = (TaskId, Option<u64>, Option<String>);

struct Running {
    tool: String,
    /// Its set says a call of its tool can move.
    moves: bool,
    /// It has begun: the task's earlier calls had ended. Changed only
    /// under `running`'s lock, so a move sees every call as begun or not.
    begun: bool,
    /// The brain's record at which its round stopped waiting on it, if any.
    backgrounded: Option<u64>,
    cancel: Cancel,
    limit: Limit,
    moving: Cancel,
    thread: Option<JoinHandle<Option<Moving>>>,
}

/// How the set that has a call's tool runs it.
pub struct Tool {
    /// The set, by its offer's name.
    pub set: String,
    /// Running its tool again after an instance was cut off running it is
    /// the same as running it once.
    pub rerun: bool,
    /// Its tool is held ([`harness_core::limb::Tool::held`]), so the task's
    /// later calls do not wait for it.
    pub held: bool,
    /// A call of its tool can move onto another build.
    pub moves: bool,
    /// Which of its program's calls it runs after ([`crate::ToolSet::line`]).
    pub line: Option<String>,
}

/// A call stopped to move onto another build, and the descriptors it
/// holds, which [`Moved::fds`] numbers once they are kept across the exec.
pub struct Moving {
    pub moved: Moved,
    pub fds: Vec<OwnedFd>,
}

/// What a call's set runs it with: its input, its stop, its time limit and
/// its move.
pub type Run = Box<dyn FnOnce(&Bytes, &Cancel, &Limit, &Cancel, &mut Report) -> Ran + Send>;

/// One call as its thread runs it.
struct Job {
    id: CallId,
    call: Call,
    input: Bytes,
    owner: Option<Owner>,
    dir: Option<PathBuf>,
    set: String,
    cancel: Cancel,
    limit: Limit,
    moving: Cancel,
    /// The end of the task's call before it, which it runs after.
    before: Option<PipeReader>,
    /// Its own end, held until it has settled.
    ended: Option<PipeWriter>,
    /// The mark to make once it begins; `None` for a call that moved, which
    /// has one.
    mark: Option<PathBuf>,
    run: Run,
}

impl Calls {
    /// The calls of a limb that says them through `voice`, marked in
    /// `started`.
    pub fn open(voice: Arc<Voice>, started: &Path) -> io::Result<Calls> {
        fs::create_dir_all(started)?;
        Ok(Calls {
            voice,
            started: started.to_path_buf(),
            running: Arc::default(),
            latest: Mutex::default(),
            shutting_down: Arc::default(),
            moving: AtomicBool::new(false),
        })
    }

    /// One call row: run it at most once, however often it arrives, and
    /// stop it when the row says so, and lift its time limit once it is
    /// moved to the background or passed to Max ([`Limit`]). `run` runs it on its input, once the
    /// task's earlier calls have ended, to the report it settles with and
    /// how it ran; a panic in it settles the call as failed, saying so.
    pub fn call(&self, row: CallRow, tool: Tool, run: Run) {
        let CallRow {
            id,
            call,
            input,
            stopping,
            owner,
            earlier,
            dir,
            backgrounded,
            ..
        } = row;
        let kept = owner == Some(Owner::Max) && matches!(call.caller, Caller::Background { .. });
        let voice = &self.voice;
        let mut running = lock(&self.running);
        if let Some(running) = running.get_mut(&id) {
            if running.backgrounded.is_none() && backgrounded.is_some() {
                running.backgrounded = backgrounded;
                running.limit.lift();
                self.step_aside(call, backgrounded);
            }
            if let Some(by) = stopping {
                running.cancel.request(instant(by));
            }
            if kept {
                running.limit.lift();
            }
            return;
        }
        // Checked after `running`: a call's thread settles before it stops
        // running.
        if voice.settled(id) {
            return;
        }
        let mark = self.started.join(id.to_string());
        let started = earlier || mark.exists();
        if stopping.is_some() {
            let outcome = if started {
                Outcome::Unknown
            } else {
                Outcome::Interrupted { partial: None }
            };
            return voice.settle(Report::new(Some(id)), outcome);
        }
        // A limb shutting down or moving starts nothing; the next instance
        // or image runs it.
        if self.shutting_down() || self.moving.load(Ordering::SeqCst) {
            return;
        }
        // Cut off while an earlier instance ran it.
        if started && !tool.rerun {
            return voice.settle(Report::new(Some(id)), Outcome::Unknown);
        }
        let Some(input) = input.cloned() else {
            let mut report = Report::new(Some(id));
            let outcome = report.failed("the brain sent the call without its input");
            return voice.settle(report, outcome);
        };
        let limit = Limit::default();
        if kept || backgrounded.is_some() {
            limit.lift();
        }
        let (before, ended) = self.order(call, tool.held, backgrounded, tool.line);
        let job = Job {
            id,
            call: call.clone(),
            input,
            owner,
            dir: dir.map(Path::to_path_buf),
            set: tool.set,
            cancel: Cancel::new(),
            limit,
            moving: Cancel::new(),
            before,
            ended,
            mark: Some(mark),
            run,
        };
        let entry = self.start(job, &call.tool, tool.moves, false, backgrounded);
        running.insert(id, entry);
    }

    /// Run on calls that moved from an earlier image or build, before any
    /// brain links: each its task's latest call, which the task's next
    /// waits for. `held` says whether a call's tool is held; `run` runs it
    /// on, from what it moved with. Then calls run again as they arrive.
    pub fn resume(&self, moved: Vec<(Moving, bool, Run)>) {
        let mut running = lock(&self.running);
        for (Moving { moved, .. }, held, run) in moved {
            let limit = Limit::default();
            if moved.lifted {
                limit.lift();
            }
            let backgrounded = moved.backgrounded;
            let (_, ended) = self.order(&moved.call, held, backgrounded, None);
            let job = Job {
                id: moved.id,
                call: moved.call.clone(),
                input: moved.input,
                owner: moved.owner,
                dir: moved.dir,
                set: moved.set,
                cancel: Cancel::new(),
                limit,
                moving: Cancel::new(),
                before: None,
                ended,
                mark: None,
                run,
            };
            let entry = self.start(job, &moved.call.tool, true, true, backgrounded);
            running.insert(moved.id, entry);
        }
        self.moving.store(false, Ordering::SeqCst);
    }

    /// What a call of a task runs after, and its own end: the later calls of
    /// its line wait on it unless its tool is `held` or it was started in the
    /// background. A program's calls wait only on those of their own `line`.
    fn order(
        &self,
        call: &Call,
        held: bool,
        backgrounded: Option<u64>,
        line: Option<String>,
    ) -> (Option<PipeReader>, Option<PipeWriter>) {
        let (task, held, line) = match &call.caller {
            Caller::Agent { task, .. } => (task, held, None),
            Caller::Background { task, .. } => (task, true, None),
            Caller::Program { task, .. } if line.is_some() => (task, false, line),
            Caller::Program { .. } | Caller::Max { .. } => return (None, None),
        };
        let line = (*task, backgrounded, line);
        let mut latest = lock(&self.latest);
        latest.retain(|_, end| !hung_up(end));
        if held {
            let before = latest.get(&line).map(PipeReader::try_clone);
            return (before.and_then(Result::ok), None);
        }
        match io::pipe() {
            Ok((reader, writer)) => (latest.insert(line, reader), Some(writer)),
            // Without a pipe it runs at once, unordered.
            Err(e) => {
                errln!("the order of task {task}'s calls: {e}");
                (latest.remove(&line), None)
            }
        }
    }

    /// A round moved to the background: its line is no longer the one the
    /// task's next call joins. Its first call to be heard of takes it all.
    fn step_aside(&self, call: &Call, backgrounded: Option<u64>) {
        let Some(task) = call.caller.task() else {
            return;
        };
        let mut latest = lock(&self.latest);
        if !latest.contains_key(&(task, backgrounded, None))
            && let Some(end) = latest.remove(&(task, None, None))
        {
            latest.insert((task, backgrounded, None), end);
        }
    }

    /// Start a call's thread, under `running`'s lock.
    fn start(
        &self,
        job: Job,
        tool: &str,
        moves: bool,
        begun: bool,
        backgrounded: Option<u64>,
    ) -> Running {
        let entry = Running {
            tool: tool.to_string(),
            moves,
            begun,
            backgrounded,
            cancel: job.cancel.clone(),
            limit: job.limit.clone(),
            moving: job.moving.clone(),
            thread: None,
        };
        let voice = self.voice.clone();
        let running = self.running.clone();
        let thread = thread::spawn(move || run(job, &voice, &running));
        Running {
            thread: Some(thread),
            ..entry
        }
    }

    /// Let go of the calls the brain no longer asks for, which it holds
    /// settled: stop those still running, which it gave up as lost while it
    /// could not reach this limb, and forget the marks of the others.
    pub fn forget(&self, rows: &Rows) {
        let asked = |call: &CallId| rows.rows.contains_key(&LimbKey::Call(*call));
        let running = lock(&self.running);
        for (_, given_up) in running.iter().filter(|(id, _)| !asked(id)) {
            given_up.cancel.request(Instant::now() + SHUTDOWN);
        }
        let Ok(entries) = fs::read_dir(&self.started) else {
            return;
        };
        for entry in entries.filter_map(|e| e.ok()) {
            let Some(call) = entry.file_name().to_str().and_then(|n| n.parse().ok()) else {
                continue;
            };
            if !running.contains_key(&call) && !asked(&call) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    pub fn shutting_down(&self) -> bool {
        self.shutting_down.load(Ordering::SeqCst)
    }

    /// What says whether the limb is shutting down, for a running call.
    pub fn shutting_down_flag(&self) -> Arc<AtomicBool> {
        self.shutting_down.clone()
    }

    /// Stop every call to move onto another build, if every call that has
    /// begun can move and none is being stopped: run no new call, ask each
    /// to move, and wait until each has moved or settled. A call that was
    /// waiting on its task's earlier ones leaves without beginning, for
    /// the new image to run. Otherwise why the limb stays, and nothing
    /// changes.
    pub fn move_out(&self) -> Result<Vec<Moving>, String> {
        let threads: Vec<_> = {
            let mut running = lock(&self.running);
            if self.shutting_down() {
                return Err("it is shutting down".into());
            }
            for (id, r) in running.iter() {
                if r.begun && !r.moves {
                    return Err(format!("`{}` call {id} runs", r.tool));
                }
                if r.cancel.is_requested() {
                    return Err(format!("`{}` call {id} is stopping", r.tool));
                }
            }
            self.moving.store(true, Ordering::SeqCst);
            running
                .values_mut()
                .filter_map(|r| {
                    r.moving.now();
                    Some((r.backgrounded, r.thread.take()?))
                })
                .collect()
        };
        let mut moved = Vec::new();
        for (backgrounded, thread) in threads {
            if let Ok(Some(mut moving)) = thread.join() {
                moving.moved.backgrounded = backgrounded;
                moved.push(moving);
            }
        }
        Ok(moved)
    }

    /// Stop every running call, each to be gone `within` from now, and run
    /// no new one.
    pub fn stop_all(&self, within: Duration) {
        self.shutting_down.store(true, Ordering::SeqCst);
        let deadline = Instant::now() + within;
        for running in lock(&self.running).values() {
            running.cancel.request(deadline);
        }
    }

    /// Wait until every call has settled.
    pub fn join(&self) {
        loop {
            let thread = lock(&self.running)
                .values_mut()
                .find_map(|r| r.thread.take());
            let Some(thread) = thread else {
                return;
            };
            let _ = thread.join();
        }
    }
}

/// A call's thread: wait for the task's earlier calls, mark it begun, and
/// run it to its settlement, or to its move.
fn run(job: Job, voice: &Voice, running: &Mutex<HashMap<CallId, Running>>) -> Option<Moving> {
    let Job {
        id,
        call,
        input,
        owner,
        dir,
        set,
        cancel,
        limit,
        moving,
        before,
        ended,
        mark,
        run,
    } = job;
    let leave = || {
        lock(running).remove(&id);
    };
    let mut report = Report::new(Some(id));
    match after(before.as_ref(), &cancel, &moving) {
        Ok(After::Ended) => {}
        // It had not begun: the new image runs it from the brain's rows.
        Ok(After::Moving) => {
            leave();
            return None;
        }
        Err(_) => {
            voice.settle(report, Outcome::Interrupted { partial: None });
            leave();
            // The call after it still waits for the one before it to end.
            if let Some(mut before) = before {
                let _ = io::copy(&mut before, &mut io::sink());
            }
            return None;
        }
    }
    {
        let mut running = lock(running);
        if moving.is_requested() {
            running.remove(&id);
            return None;
        }
        if let Some(r) = running.get_mut(&id) {
            r.begun = true;
        }
    }
    if let Some(mark) = mark
        && let Err(e) = File::create(&mark).and_then(|f| f.sync_all())
    {
        let outcome = report.failed(&format!("cannot record the call: {e}"));
        voice.settle(report, outcome);
        leave();
        return None;
    }
    let ran = match guard(|| run(&input, &cancel, &limit, &moving, &mut report)) {
        Ok(ran) => ran,
        Err(why) => {
            report = Report::new(Some(id));
            Ran::Settled(report.failed(&format!("The tool failed: {why}.")))
        }
    };
    let moved = match ran {
        Ran::Settled(outcome) => {
            voice.settle(report, outcome);
            None
        }
        Ran::Moved { state, fds } => Some(Moving {
            moved: Moved {
                id,
                call,
                input,
                owner,
                dir,
                set,
                lifted: limit.is_lifted(),
                // [`Calls::move_out`] says.
                backgrounded: None,
                fds: fds.iter().map(AsRawFd::as_raw_fd).collect(),
                state,
            },
            fds,
        }),
    };
    drop(ended);
    leave();
    moved
}

enum After {
    /// The call before it ended, or there was none.
    Ended,
    /// The limb is moving before it began.
    Moving,
}

/// Wait until the call `before` ends (its pipe hangs up), unless this call
/// is asked to stop (an error) or to move first.
fn after(before: Option<&PipeReader>, cancel: &Cancel, moving: &Cancel) -> io::Result<After> {
    let Some(before) = before else {
        return Ok(After::Ended);
    };
    let mut waiter = cancel.waiter()?;
    let moved = moving.waiter()?;
    let fds = [
        (before.as_raw_fd(), libc::POLLIN),
        (moved.fd(), libc::POLLIN),
    ];
    loop {
        if cancel.is_requested() {
            return Err(harness_runtime::Cancelled::error());
        }
        if moving.is_requested() {
            return Ok(After::Moving);
        }
        let ready = waiter.wait(&fds, None)? == harness_runtime::Wake::Ready;
        if ready && !moving.is_requested() {
            return Ok(After::Ended);
        }
    }
}

/// Whether the call that `end` is the end of has ended.
fn hung_up(end: &PipeReader) -> bool {
    let mut poll = libc::pollfd {
        fd: end.as_raw_fd(),
        events: 0,
        revents: 0,
    };
    // SAFETY: poll reads and writes the one entry it is given.
    unsafe { libc::poll(&mut poll, 1, 0) == 1 }
}

/// Whether a call is still held to its own time limit (a command's
/// `timeout_ms`). Clones share it.
///
/// A time limit is for someone waiting on the call's result, so a
/// background call has one only if its input sets it, and one moved to the
/// background ([`harness_core::call::CallEvent::Backgrounded`]) no longer
/// has one. A background
/// call passed to Max ([`harness_core::call::CallEvent::Passed`]) is kept
/// for its lifetime instead, a dev server he goes on using, so its limit is
/// lifted and it runs until he stops it. A call passed to an agent keeps
/// its limit: that agent still waits on its result.
#[derive(Clone, Default)]
pub struct Limit(Arc<AtomicBool>);

impl Limit {
    pub fn lift(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_lifted(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}
