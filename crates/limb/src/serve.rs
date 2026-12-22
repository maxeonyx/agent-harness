//! `serve <limb>`: the limb itself.
//!
//! It leaves the process group and session of whoever started it, goes on
//! below a reaper ([`harness_runtime::reaper`]) that adopts and reaps its
//! commands' orphans, so they stay the limb's to end and none is left a
//! zombie, and takes its state's lock (another instance holding it is an
//! error, so two instances never write one state). Then it listens on its
//! socket. Each connection is told [`Hello`] at once; the newest one to
//! ship a whole view becomes the link, closing the one before, so a link
//! the network dropped silently is replaced the moment the brain dials
//! again. Its tool sets open on the first view's [`LimbRow::Definition`].
//!
//! A brain that would start another build in its place
//! ([`LimbRow::Superseded`]) has it move onto that build in its own
//! process ([`harness_core::limb::Carried`]): it executes the bytes of the
//! `attach` that links it, hashed to the build asked for, at the first
//! moment every call that runs can move and no set says it must stay. It
//! tries whenever something happens and every second, saying once why it
//! stays. Before the exec it runs the new build as `serve <limb> --check
//! FILE`, which reads what it carries with the new build's types; if that
//! or the exec fails, its calls run on here, and it stays on its build for
//! that `by`, saying why. The new image starts as `serve <limb> --carried
//! FILE`, below the same reaper, on the same lock and socket.
//!
//! A brain going away is a link closing: it stops nothing. The limb exits
//! only when it cannot go on (another instance holds its lock, its socket
//! cannot be opened, or its records cannot be opened or written), on a
//! signal, or once no brain has
//! been linked for [`ABSENT`], and only once nothing it started is left:
//! it stops every running call (`SIGTERM`,
//! then `SIGKILL` at the deadline), waits for each to settle, and ends any
//! orphan it adopted. Asked again, it changes nothing: a scope being stopped
//! signals the limb and its reaper, which passes the signal on, so one stop
//! arrives twice.
//!
//! A brain that holds more of the limb's records than its state does
//! ([`harness_substrate::Restored`]) means the state was lost or restored
//! from a backup. The limb then, as when it finds its records damaged, starts again as a new replica, closing
//! every link, so the brain dials again and hears the new one. The brain
//! says which instance each call was first sent to, so none runs twice.

use std::collections::{HashMap, HashSet};
use std::ffi::CString;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::Shutdown;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use harness_core::build::BuildId;
use harness_core::id::LimbId;
use harness_core::limb::{Carried, CarriedSet, Hello, LimbDown, LimbKey, LimbRow, LimbUp, Moved};
use harness_core::live::Live;
use harness_core::schema::Harness;
use harness_runtime::{Cancel, signals};
use harness_store::Store;
use harness_substrate::{Log, Up};
use serde_json::Value;

use crate::calls::Moving;
use crate::set::Kind;
use crate::voice::{Carrying, Unapplied};
use crate::{ABSENT, Instance, SHUTDOWN, State};

/// One connection, numbered by the limb.
type Conn = u64;

/// The signals that end the limb, blocked across a move's exec so none
/// lands before the new image can take it.
const SIGNALS: [libc::c_int; 3] = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP];

/// How long the new build's `--check` may take.
const CHECK: Duration = Duration::from_secs(5);

enum Event {
    Accepted(Conn, UnixStream),
    Down(Conn, Box<LimbDown>),
    Ended(Conn),
    Up(Box<LimbUp>),
    Signal(libc::c_int),
    /// Every call has stopped and nothing is left.
    Stopped,
}

/// The build the brain would start in this one's place, and its bytes.
struct Target {
    by: BuildId,
    /// Its executable, open, to run as checked and executed.
    exe: File,
    /// Where it is, named in its command line.
    path: PathBuf,
}

/// `serve <limb>`, or `serve <limb> --carried FILE` as the image a move
/// executes.
pub fn run(
    limb: LimbId,
    sets: &'static [Kind],
    carried: Option<&Path>,
) -> Result<ExitCode, String> {
    let (state, lock, listener, arrived) = match carried {
        None => begin(limb)?,
        Some(file) => {
            let (state, lock, listener, arrived) = arrive(limb, file)?;
            (state, lock, listener, Some(arrived))
        }
    };
    let build = std::env::current_exe()
        .and_then(std::fs::read)
        .ok()
        .map(|bytes| BuildId::of(&bytes));

    let (events, inbox) = mpsc::channel();
    let mut served = Served {
        instance: Arc::new(open(&state, limb, &events, sets)?),
        state,
        limb,
        sets,
        events: events.clone(),
        cancel: Cancel::new(),
        signalled: Arc::default(),
    };
    if let Some(Arrived {
        from,
        carrying,
        lost,
    }) = arrived
    {
        served.instance.carried(carrying);
        for (call, why) in lost {
            served.instance.fail(call, &why);
        }
        let told = events.clone();
        let signalled = served.signalled.clone();
        signals::forward(&SIGNALS, move |s| {
            signalled.store(true, Ordering::SeqCst);
            let _ = told.send(Event::Signal(s));
        })
        .map_err(|e| format!("signals: {e}"))?;
        mask(libc::SIG_UNBLOCK);
        let _ = std::fs::remove_file(served.state.carried());
        eprintln!(
            "harness-limb: moved from {} onto {}",
            named(from),
            named(build)
        );
    } else {
        let told = events.clone();
        let signalled = served.signalled.clone();
        signals::forward(&SIGNALS, move |s| {
            signalled.store(true, Ordering::SeqCst);
            let _ = told.send(Event::Signal(s));
        })
        .map_err(|e| format!("signals: {e}"))?;
    }
    let held = Held {
        lock: lock.as_raw_fd(),
        listener: listener.as_raw_fd(),
        build,
    };
    let accepted = events.clone();
    thread::spawn(move || {
        for (conn, stream) in (1..).zip(listener.incoming()) {
            let Ok(stream) = stream else {
                // Out of descriptors, which passes.
                thread::sleep(Duration::from_secs(1));
                continue;
            };
            if accepted.send(Event::Accepted(conn, stream)).is_err() {
                return;
            }
        }
    });

    let mut replica = served.instance.replica();
    // Every connection open, by number; `link` is the one that is the link.
    let mut conns: HashMap<Conn, UnixStream> = HashMap::new();
    let mut link: Option<Conn> = None;
    let mut alone_since = Instant::now();
    // The build the brain would start instead of this one, once it says so.
    let mut superseded: Option<BuildId> = None;
    // Its bytes, once found on the link that said so.
    let mut target: Option<Target> = None;
    // The link its bytes were last looked for on.
    let mut looked: Option<Conn> = None;
    // Builds a move onto failed, never tried again by this image.
    let mut refused: HashSet<BuildId> = HashSet::new();
    // Why it last said it stays.
    let mut stays: Option<String> = None;
    loop {
        if let Some(by) = superseded
            && target.is_none()
            && Some(by) != build
            && !refused.contains(&by)
            && link.is_some()
            && looked != link
        {
            looked = link;
            let stream = link.and_then(|l| conns.get(&l));
            match stream.map(peer).transpose() {
                Ok(Some(found)) if found.by == by => target = Some(found),
                Ok(Some(found)) => eprintln!(
                    "harness-limb: superseded by build {}, but the attach that links it \
                     runs {}: it stays on {}",
                    named(Some(by)),
                    named(Some(found.by)),
                    named(build)
                ),
                Ok(None) => {}
                Err(why) => eprintln!(
                    "harness-limb: superseded by build {}, whose executable cannot be found: \
                     {why}",
                    named(Some(by))
                ),
            }
        }
        if let Some(to) = &target
            && !served.stopping()
        {
            match served.move_onto(to, &held) {
                Attempt::Stays(why) => {
                    if stays.as_ref() != Some(&why) {
                        eprintln!("harness-limb: stays on {} for now: {why}", named(build));
                        stays = Some(why);
                    }
                }
                Attempt::Failed(why) => {
                    eprintln!(
                        "harness-limb: cannot move onto {}, so it stays on {}: {why}",
                        named(Some(to.by)),
                        named(build)
                    );
                    refused.insert(to.by);
                    target = None;
                }
            }
        }
        let event = match inbox.recv_timeout(Duration::from_secs(1)) {
            Ok(event) => event,
            Err(RecvTimeoutError::Timeout) => {
                if link.is_none() && alone_since.elapsed() >= ABSENT && !served.stopping() {
                    eprintln!(
                        "harness-limb: no brain for {}s: shutting down",
                        ABSENT.as_secs()
                    );
                    served.down();
                }
                continue;
            }
            // The loop holds a sender, so this never comes; if it did,
            // nothing could reach the loop again.
            Err(RecvTimeoutError::Disconnected) => {
                return Err("its events stopped coming".into());
            }
        };
        match event {
            Event::Accepted(conn, mut stream) => {
                let hello = Hello {
                    limb,
                    replica,
                    build,
                };
                if write_line(&mut stream, &hello).is_ok()
                    && let Ok(reader) = stream.try_clone()
                {
                    read(conn, reader, events.clone());
                    conns.insert(conn, stream);
                }
            }
            Event::Down(conn, down) => {
                if link != Some(conn) {
                    // A connection becomes the link with a whole view.
                    if !matches!(*down, LimbDown::View(_)) {
                        continue;
                    }
                    if let Some(old) = link.and_then(|l| conns.remove(&l)) {
                        let _ = old.shutdown(Shutdown::Both);
                    }
                    link = Some(conn);
                }
                superseded = superseded_by(&down, superseded);
                if target.as_ref().is_some_and(|t| Some(t.by) != superseded) {
                    target = None;
                }
                match served.apply(*down)? {
                    Applied::Ship(unsent) => {
                        for record in unsent {
                            ship(&mut conns, link, &Up::<Harness, Live>::Record(record));
                        }
                    }
                    Applied::Missed => {
                        if let Some(old) = link.take().and_then(|l| conns.remove(&l)) {
                            let _ = old.shutdown(Shutdown::Both);
                        }
                        alone_since = Instant::now();
                    }
                    Applied::Fresh => {
                        replica = served.instance.replica();
                        for (_, stream) in conns.drain() {
                            let _ = stream.shutdown(Shutdown::Both);
                        }
                    }
                }
            }
            Event::Ended(conn) => {
                conns.remove(&conn);
                if link == Some(conn) {
                    link = None;
                    alone_since = Instant::now();
                }
            }
            Event::Up(up) => ship(&mut conns, link, &*up),
            Event::Signal(signal) => {
                if !served.stopping() {
                    eprintln!("harness-limb: {}: shutting down", signals::name(signal));
                    served.down();
                }
            }
            Event::Stopped => return Ok(ExitCode::SUCCESS),
        }
    }
}

/// A limb that starts afresh: out of its starter's session, below a reaper,
/// holding its state's lock, listening on its socket.
fn begin(limb: LimbId) -> Result<(State, File, UnixListener, Option<Arrived>), String> {
    // SAFETY: setsid takes no arguments. It fails only for a process that
    // already leads a group, which is then on its own anyway.
    unsafe { libc::setsid() };
    harness_runtime::reaper().map_err(|e| format!("its reaper: {e}"))?;
    let state = State::enter(limb).map_err(|e| e.to_string())?;
    let Some(lock) = state.lock().map_err(|e| format!("its lock: {e}"))? else {
        return Err(format!(
            "{} is held by another instance",
            state.dir().display()
        ));
    };
    // What a move that never ran left: its calls are cut off.
    let _ = std::fs::remove_file(state.carried());
    let socket = state.socket();
    let _ = std::fs::remove_file(socket);
    let listener = UnixListener::bind(socket)
        .map_err(|e| format!("{}: {e}", state.dir().join(socket).display()))?;
    Ok((state, lock, listener, None))
}

/// What the image a move executed takes on from the one before.
struct Arrived {
    from: Option<BuildId>,
    carrying: Carrying,
    /// Calls that moved whose descriptors did not, and why.
    lost: Vec<(harness_core::id::CallId, String)>,
}

/// A limb that a move executed: take every descriptor it carried before
/// any thread or process starts, and go on below the same reaper.
fn arrive(limb: LimbId, file: &Path) -> Result<(State, File, UnixListener, Arrived), String> {
    let state = State::enter(limb).map_err(|e| e.to_string())?;
    let carried = read_carried(file)?;
    let lock = harness_runtime::take(carried.lock).map_err(|e| format!("its lock: {e}"))?;
    let listener =
        harness_runtime::take(carried.listener).map_err(|e| format!("its socket: {e}"))?;
    let mut calls = Vec::new();
    let mut lost = Vec::new();
    for moved in carried.calls {
        let fds: Result<Vec<_>, _> = moved
            .fds
            .iter()
            .map(|fd| harness_runtime::take(*fd))
            .collect();
        match fds {
            Ok(fds) => calls.push(Moving { moved, fds }),
            Err(e) => lost.push((
                moved.id,
                format!("The limb moved onto another build, and this call's {e}."),
            )),
        }
    }
    if let Some(reaper) = carried.reaper
        && let Err(why) = harness_runtime::below(reaper)
    {
        eprintln!("harness-limb: what its commands leave is not its own: {why}");
    }
    // Executed from a descriptor, the process is named by its number.
    // SAFETY: prctl with a terminated name.
    unsafe { libc::prctl(libc::PR_SET_NAME, c"harness-limb".as_ptr(), 0, 0, 0) };
    let arrived = Arrived {
        from: carried.from,
        carrying: Carrying {
            sets: carried.sets,
            calls,
        },
        lost,
    };
    Ok((
        state,
        File::from(lock),
        UnixListener::from(listener),
        arrived,
    ))
}

/// `serve <limb> --check FILE`: whether this build can take on what a
/// limb of another build carried in `file`. Reads it and touches nothing.
pub fn check(sets: &'static [Kind], file: &Path) -> Result<ExitCode, String> {
    let carried = read_carried(file)?;
    for CarriedSet { offer, state } in &carried.sets {
        // Part of another, which an older build could not open.
        if harness_core::limb::part_of(&offer.set).is_some() {
            continue;
        }
        let kind = harness_core::limb::kind(&offer.set);
        let Some(known) = sets.iter().find(|k| k.name == kind) else {
            return Err(format!("this build has no tool set `{}`", offer.set));
        };
        let moved: Vec<&Moved> = (carried.calls.iter())
            .filter(|m| m.set == offer.set)
            .collect();
        (known.check)(offer, state, &moved).map_err(|e| format!("the set `{}`: {e}", offer.set))?;
    }
    if let Some(m) =
        (carried.calls.iter()).find(|m| !carried.sets.iter().any(|s| s.offer.set == m.set))
    {
        return Err(format!("the call {} moved with no set `{}`", m.id, m.set));
    }
    Ok(ExitCode::SUCCESS)
}

fn read_carried(file: &Path) -> Result<Carried, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))
}

/// A build, as the log names it.
fn named(build: Option<BuildId>) -> String {
    match build {
        Some(build) => format!("build {:.12}", build.to_string()),
        None => "a build it cannot name".into(),
    }
}

/// The process at the other end of `stream`: the one that connected it, or
/// that listens on what it connected to.
pub fn peer_pid(stream: &UnixStream) -> Result<libc::pid_t, String> {
    // SAFETY: an empty ucred for getsockopt to fill.
    let mut cred = unsafe { std::mem::zeroed::<libc::ucred>() };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: getsockopt writes at most `len` bytes into `cred`.
    let r = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut cred).cast(),
            &mut len,
        )
    };
    if r < 0 {
        return Err(format!("the link's peer: {}", io::Error::last_os_error()));
    }
    Ok(cred.pid)
}

/// The executable of the process at the other end of a link, and its build.
fn peer(stream: &UnixStream) -> Result<Target, String> {
    let link = format!("/proc/{}/exe", peer_pid(stream)?);
    let mut exe = File::open(&link).map_err(|e| format!("{link}: {e}"))?;
    let path = std::fs::read_link(&link).map_err(|e| format!("{link}: {e}"))?;
    let mut bytes = Vec::new();
    exe.read_to_end(&mut bytes)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Target {
        by: BuildId::of(&bytes),
        exe,
        path,
    })
}

/// What the limb itself holds across a move.
struct Held {
    lock: RawFd,
    listener: RawFd,
    build: Option<BuildId>,
}

/// How a try to move ended, when it did not exec.
enum Attempt {
    /// Something it runs must stay for now.
    Stays(String),
    /// The move failed, and everything runs on here.
    Failed(String),
}

/// Block or unblock the signals that end the limb, in this thread.
fn mask(how: libc::c_int) {
    // SAFETY: an empty set, filled with valid signals, and no old mask.
    unsafe {
        let mut set = std::mem::zeroed::<libc::sigset_t>();
        libc::sigemptyset(&mut set);
        for s in SIGNALS {
            libc::sigaddset(&mut set, s);
        }
        libc::pthread_sigmask(how, &set, std::ptr::null_mut());
    }
}

/// The limb as the loop holds it.
struct Served {
    instance: Arc<Instance>,
    state: State,
    limb: LimbId,
    sets: &'static [Kind],
    events: Sender<Event>,
    /// The shutdown's own stop: requested once it begins.
    cancel: Cancel,
    /// Whether a signal has come, maybe not yet taken from the inbox.
    signalled: Arc<AtomicBool>,
}

/// What the instance made of what the brain shipped.
enum Applied {
    /// Records to ship.
    Ship(Vec<harness_core::schema::Record>),
    /// The state was lost: the limb is a new replica now.
    Fresh,
    /// A step was missed: the link ends, and the next begins with a whole
    /// view.
    Missed,
}

impl Served {
    fn stopping(&self) -> bool {
        self.cancel.is_requested()
    }

    /// Hand a down to the instance. An error is the records of a new
    /// replica that cannot be opened: the limb cannot go on.
    fn apply(&mut self, down: LimbDown) -> Result<Applied, String> {
        let restored = match self.instance.apply(down) {
            Ok(unsent) => return Ok(Applied::Ship(unsent)),
            Err(Unapplied::Missed(missed)) => {
                eprintln!("{missed}: this link ends, and the next starts from a whole view");
                return Ok(Applied::Missed);
            }
            Err(Unapplied::Restored(restored)) => restored,
        };
        eprintln!(
            "the brain holds this limb's records up to {}, past its state's {}: \
             its state was lost or restored, so it starts again as a new replica",
            restored.upto, restored.next
        );
        self.instance.stop_all(SHUTDOWN);
        self.instance.join();
        for file in record_files(&self.state.records()) {
            let _ = std::fs::remove_file(file);
        }
        self.instance = Arc::new(open(&self.state, self.limb, &self.events, self.sets)?);
        Ok(Applied::Fresh)
    }

    /// Move onto `to` if nothing it runs must stay: move every call out,
    /// write what it carries, have the new build check it, and execute it.
    /// Returns only if it did not: then every call runs on here.
    fn move_onto(&mut self, to: &Target, held: &Held) -> Attempt {
        let carrying = match self.instance.move_out() {
            Ok(carrying) => carrying,
            Err(why) => return Attempt::Stays(why),
        };
        let file = self.state.carried();
        let carried = Carried {
            from: held.build,
            lock: held.lock,
            listener: held.listener,
            reaper: harness_runtime::reaper_pid(),
            sets: carrying.sets.clone(),
            calls: carrying.calls.iter().map(|m| m.moved.clone()).collect(),
        };
        let mut fds = vec![held.lock, held.listener];
        fds.extend(
            carrying
                .calls
                .iter()
                .flat_map(|m| m.moved.fds.iter().copied()),
        );
        let why =
            match write_carried(&file, &carried).and_then(|()| run_check(to, self.limb, &file)) {
                Ok(()) => self.instance.quiet(|| {
                    // Executing now would forget it.
                    match self.signalled.load(Ordering::SeqCst) {
                        true => "it is asked to stop".to_owned(),
                        false => exec(to, self.limb, &file, &fds),
                    }
                }),
                Err(why) => why,
            };
        let _ = std::fs::remove_file(&file);
        self.instance.carried(carrying);
        Attempt::Failed(why)
    }

    /// Stop every call, each to be gone [`SHUTDOWN`] from now, and once
    /// nothing is left, end what it adopted and say so.
    fn down(&mut self) {
        self.cancel.request(Instant::now() + SHUTDOWN);
        self.instance.stop_all(SHUTDOWN);
        let instance = self.instance.clone();
        let events = self.events.clone();
        let cancel = self.cancel.clone();
        thread::spawn(move || {
            instance.join();
            end_adopted(&cancel);
            let _ = events.send(Event::Stopped);
        });
    }
}

/// Write what the limb carries, and sync it, so the new image reads it whole.
fn write_carried(file: &Path, carried: &Carried) -> Result<(), String> {
    let text = serde_json::to_vec(carried).map_err(|e| format!("what it carries: {e}"))?;
    File::create(file)
        .and_then(|mut f| f.write_all(&text).and_then(|()| f.sync_all()))
        .map_err(|e| format!("{}: {e}", file.display()))
}

/// Run the new build as `serve <limb> --check FILE`, which reads what the
/// limb carries with its own types.
fn run_check(to: &Target, limb: LimbId, file: &Path) -> Result<(), String> {
    // The child resolves its own descriptor before closing it on exec.
    let program = format!("/proc/self/fd/{}", to.exe.as_raw_fd());
    let mut child = Command::new(&program)
        .args(["serve", &limb.to_string(), "--check"])
        .arg(file)
        .stdin(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot run its check: {e}"))?;
    let until = Instant::now() + CHECK;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => return Err(format!("its check failed ({status}): see above")),
            Ok(None) if Instant::now() >= until => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("its check did not end within {}s", CHECK.as_secs()));
            }
            Ok(None) => thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(format!("its check: {e}")),
        }
    }
}

/// Execute `to` in this process as `serve <limb> --carried FILE`, keeping
/// `fds` open across it, with the signals that end the limb blocked until
/// the new image takes them. Returns only if it failed, saying why, with
/// the descriptors and signals as they were.
fn exec(to: &Target, limb: LimbId, file: &Path, fds: &[RawFd]) -> String {
    let arg = |bytes: &[u8]| CString::new(bytes).map_err(|e| format!("its command line: {e}"));
    let argv: Result<Vec<CString>, String> = [
        to.path.as_os_str().as_bytes(),
        b"serve",
        limb.to_string().as_bytes(),
        b"--carried",
        file.as_os_str().as_bytes(),
    ]
    .into_iter()
    .map(arg)
    .collect();
    let argv = match argv {
        Ok(argv) => argv,
        Err(why) => return why,
    };
    // A variable with a NUL in it cannot be passed on, and none can be set.
    let envp: Vec<CString> = std::env::vars_os()
        .filter_map(|(k, v)| CString::new([k.as_bytes(), b"=", v.as_bytes()].concat()).ok())
        .collect();
    let pointers = |strings: &[CString]| -> Vec<*const libc::c_char> {
        (strings.iter().map(|s| s.as_ptr()))
            .chain([std::ptr::null()])
            .collect()
    };
    let (argv_p, envp_p) = (pointers(&argv), pointers(&envp));
    mask(libc::SIG_BLOCK);
    let kept = fds
        .iter()
        .try_for_each(|fd| harness_runtime::keep(*fd, true));
    let why = match kept {
        Err(e) => format!("cannot keep its descriptors: {e}"),
        Ok(()) => {
            // SAFETY: argv and envp are null-terminated arrays of strings
            // that live past the call; it returns only on failure.
            unsafe { libc::fexecve(to.exe.as_raw_fd(), argv_p.as_ptr(), envp_p.as_ptr()) };
            format!("cannot execute it: {}", io::Error::last_os_error())
        }
    };
    for fd in fds {
        let _ = harness_runtime::keep(*fd, false);
    }
    mask(libc::SIG_UNBLOCK);
    why
}

/// An instance on the limb's records, shipping what it says as events.
fn open(
    state: &State,
    limb: LimbId,
    events: &Sender<Event>,
    sets: &'static [Kind],
) -> Result<Instance, String> {
    let events = events.clone();
    let out = Box::new(move |up| {
        let _ = events.send(Event::Up(Box::new(up)));
    });
    Instance::open(limb, open_log(state)?, state.dir(), out, sets)
        .map_err(|e| format!("{}: {e}", state.dir().display()))
}

/// Open the limb's records. Records a power cut damaged are moved aside, and
/// the limb starts again as a new replica: the brain holds all but the last
/// moments of them, and settles the calls those would have.
fn open_log(state: &State) -> Result<Log<Harness, Store>, String> {
    let records = state.records();
    let open = || {
        let store = Store::open(&records)?;
        Log::open(store.replica(), store)
    };
    let failed = |e: harness_store::Error| format!("{}: {e}", records.display());
    match open() {
        Err(e) if e.damaged() => {
            eprintln!(
                "harness-limb: {}, so it starts again as a new replica; what is left of them is \
                 beside it, in `*.damaged`",
                failed(e)
            );
            for file in record_files(&records) {
                let mut aside = file.clone().into_os_string();
                aside.push(".damaged");
                let _ = std::fs::rename(file, aside);
            }
            open().map_err(failed)
        }
        opened => opened.map_err(failed),
    }
}

/// The files that hold a limb's records: the database and SQLite's own two
/// beside it.
fn record_files(records: &Path) -> [PathBuf; 3] {
    ["", "-wal", "-shm"].map(|suffix| {
        let mut path = records.as_os_str().to_owned();
        path.push(suffix);
        path.into()
    })
}

/// Read what a connection ships until it closes. Detached.
fn read(conn: Conn, stream: UnixStream, events: Sender<Event>) {
    thread::spawn(move || {
        for line in BufReader::new(stream).lines() {
            let Ok(line) = line else { break };
            match parse(&line) {
                Ok(down) => {
                    let _ = events.send(Event::Down(conn, Box::new(down)));
                }
                Err(e) => eprintln!("from the brain: {e}: {line}"),
            }
        }
        let _ = events.send(Event::Ended(conn));
    });
}

/// Whether the brain would start another build in this limb's place, as of
/// `down`, if it was `before`.
fn superseded_by(down: &LimbDown, before: Option<BuildId>) -> Option<BuildId> {
    let by = |row: &LimbRow| match row {
        LimbRow::Superseded { by } => Some(*by),
        _ => None,
    };
    match down {
        LimbDown::View(view) => view.rows.get(&LimbKey::Superseded).and_then(by),
        LimbDown::Step(step) => match step.set.iter().find(|(k, _)| *k == LimbKey::Superseded) {
            Some((_, row)) => by(row),
            None if step.gone.contains(&LimbKey::Superseded) => None,
            None => before,
        },
        LimbDown::Live(_) => before,
    }
}

/// A line from the brain, without the rows this build cannot read: a brain
/// of a later build may ship kinds of rows it has no idea of, and the rest
/// of the line still holds.
fn parse(line: &str) -> Result<LimbDown, serde_json::Error> {
    serde_json::from_str(line).or_else(|whole| {
        let mut value: Value = serde_json::from_str(line)?;
        let mut skipped = Vec::new();
        let mut known = |key: &Value, row: Option<&Value>| {
            let ok = serde_json::from_value::<LimbKey>(key.clone()).is_ok()
                && row.is_none_or(|r| serde_json::from_value::<LimbRow>(r.clone()).is_ok());
            if !ok {
                skipped.push(key.to_string());
            }
            ok
        };
        if let Some(rows) = value
            .pointer_mut("/View/rows")
            .and_then(Value::as_object_mut)
        {
            rows.retain(|k, r| known(&Value::String(k.clone()), Some(r)));
        }
        if let Some(set) = value.pointer_mut("/Step/set").and_then(Value::as_array_mut) {
            set.retain(|pair| known(&pair[0], Some(&pair[1])));
        }
        if let Some(gone) = value
            .pointer_mut("/Step/gone")
            .and_then(Value::as_array_mut)
        {
            gone.retain(|k| known(k, None));
        }
        if skipped.is_empty() {
            return Err(whole);
        }
        eprintln!(
            "from the brain: skipping rows this build cannot read: {}",
            skipped.join(", ")
        );
        serde_json::from_value(value)
    })
}

/// Write one value to the link, if there is one. A write that fails drops
/// it: the brain hears the rest when it links again.
fn ship(conns: &mut HashMap<Conn, UnixStream>, link: Option<Conn>, value: &impl serde::Serialize) {
    let Some(stream) = link.and_then(|l| conns.get_mut(&l)) else {
        return;
    };
    if write_line(stream, value).is_err() {
        let _ = stream.shutdown(Shutdown::Both);
    }
}

fn write_line(stream: &mut UnixStream, value: &impl serde::Serialize) -> io::Result<()> {
    let mut line = serde_json::to_vec(value)?;
    line.push(b'\n');
    stream.write_all(&line)
}

/// End every process the limb still holds: what its commands left that no
/// mark accounts for, adopted by its reaper. It has no calls by now, so
/// every such process is an orphan.
fn end_adopted(cancel: &Cancel) {
    let Ok(mut waiter) = cancel.waiter() else {
        return;
    };
    let deadline = cancel.deadline().unwrap_or_else(Instant::now);
    match harness_runtime::end(
        &mut waiter,
        deadline,
        Some(libc::SIGTERM),
        harness_runtime::held,
        || None,
    ) {
        Ok(ended) => {
            for survivor in ended.survivors {
                eprintln!(
                    "PID {} `{}` survived SIGKILL",
                    survivor.pid, survivor.command
                );
            }
        }
        Err(e) => eprintln!("ending what was left: {e}"),
    }
}
