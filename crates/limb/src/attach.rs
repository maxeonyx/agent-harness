//! `attach [--existing] <limb>`: how a brain reaches a limb on this
//! machine, starting it if it is not running (unless `--existing`). A limb
//! on another machine, through `ssh`, is not built yet: the brain refuses
//! one.
//!
//! It connects to the limb's socket. If nothing is listening, it starts
//! `serve` and waits for it to listen; with `--existing` it fails instead. Then it carries the link: its stdin
//! to the socket and the socket to its stdout, until either closes. A
//! brain closing its end ends only the link; the limb runs on.
//!
//! It fails, printing why on stderr, if the limb cannot start or ends while
//! linked: what the limb printed last, from its log. A link the limb closed
//! while it runs on (a newer link replaced it, or it moved onto another
//! build and listens again) ends quietly, at once once its socket accepts
//! again, so the brain links again on its next tick.
//!
//! While it carries the link it asks the limb for its hello now and then
//! ([`watch`]), and kills one that has hung: its calls would never end, and
//! every agent that works through it would wait on them for good.
//!
//! Where there is a systemd user manager, the limb runs in a scope of its
//! own (`harness-limb-<limb>.scope`, by its [`State::name`]), so it is no
//! part of the brain's service: restarting the service leaves it running,
//! and `systemctl --user stop` stops it like any unit. The scope is in the
//! brain's slice, so what caps the brain caps the limb.
//!
//! The scope is named for the limb alone, so a brain on a copy of another's
//! database, with a state directory of its own, finds that brain's limb in
//! it: it fails, and leaves that limb and its commands running
//! ([`elsewhere`]).

use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use harness_core::id::LimbId;
use harness_runtime::{Cancel, inside, process};

use crate::scope::{end, own_slice, user_manager};
use crate::serve::peer_pid;
use crate::{BRAIN, State};

/// How long a starting limb gets to listen.
const START: Duration = Duration::from_secs(30);
/// How often a starting limb's socket is tried.
const POLL: Duration = Duration::from_millis(50);
/// How long a limb that closed the link gets to release its lock, if it is
/// ending, or to accept again, if it is not.
const ENDING: Duration = Duration::from_secs(2);

/// How often the limb is asked for its hello.
const ASK: Duration = Duration::from_secs(60);
/// How long it may take to say it. To end it loses the commands it runs, so
/// far longer than a machine short of everything holds one up.
const HUNG: Duration = Duration::from_secs(5 * 60);

pub fn run(limb: LimbId, start_it: bool) -> Result<ExitCode, String> {
    let state = State::reach(limb).map_err(|e| e.to_string())?;
    let from = std::fs::metadata(state.log()).map(|m| m.len()).unwrap_or(0);
    let stream = match UnixStream::connect(state.socket()) {
        Ok(stream) => stream,
        Err(_) if start_it => start(limb, &state, from)?,
        Err(e) => return Err(format!("the limb {limb} is not running: {e}")),
    };
    let socket = state.socket();
    thread::spawn(move || watch(socket));
    if relay(stream).map_err(|e| format!("the link: {e}"))? == Closed::ByBrain {
        return Ok(ExitCode::SUCCESS);
    }
    // The limb closed the link. If it is ending, say why; if it accepts
    // again, it runs on.
    let until = Instant::now() + ENDING;
    while Instant::now() < until {
        if !state.running() {
            return Err(format!(
                "the limb ended; the last thing it said: {}",
                state.last_words(from)
            ));
        }
        if UnixStream::connect(state.socket()).is_ok() {
            break;
        }
        thread::sleep(POLL);
    }
    Ok(ExitCode::SUCCESS)
}

/// Start the limb and connect once it listens.
fn start(limb: LimbId, state: &State, from: u64) -> Result<UnixStream, String> {
    let exe = std::env::current_exe().map_err(|e| format!("its own executable: {e}"))?;
    let log = std::fs::File::options()
        .create(true)
        .append(true)
        .open(state.log())
        .map_err(|e| format!("{}: {e}", state.log().display()))?;
    let unit = format!("harness-limb-{}", state.name(limb));
    let spawn = || {
        let mut command = if user_manager() {
            let mut c = Command::new("systemd-run");
            c.args(["--user", "--scope", "--quiet", "--collect"])
                .arg(format!("--unit={unit}"));
            if let Some(slice) = own_slice() {
                c.arg(format!("--slice={slice}"));
            }
            c.arg("--").arg(&exe);
            c
        } else {
            Command::new(&exe)
        };
        if let Some(home) = &state.home {
            command.env("XDG_STATE_HOME", home);
        }
        command
            .env_remove(BRAIN)
            .arg("serve")
            .arg(limb.to_string())
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log.try_clone()?)
            .spawn()
    };
    let failed = |e: io::Error| format!("{} serve: {e}", exe.display());
    let mut child = spawn().map_err(failed)?;
    let mut again = true;
    let until = Instant::now() + START;
    loop {
        if let Ok(stream) = UnixStream::connect(state.socket()) {
            return Ok(stream);
        }
        // Ended, and no other instance holds the state: it could not start.
        if matches!(child.try_wait(), Ok(Some(_))) && !state.running() {
            if !std::mem::take(&mut again) {
                return Err(state.last_words(from));
            }
            // The scope of one that was killed lasts as long as anything it
            // left there does, and no other can take its name. One that is
            // only just starting gets a moment to say it runs.
            thread::sleep(ENDING);
            if !state.running() {
                if let Some(dir) = elsewhere(limb, &unit, state) {
                    return Err(format!(
                        "the limb {limb} already runs for another brain, with its state in {}. \
                         This brain's database is probably a copy of that one's. Starting the \
                         limb here would end that one and every command it runs, so this brain \
                         goes without it",
                        dir.display()
                    ));
                }
                end(&unit);
                child = spawn().map_err(failed)?;
            }
        }
        if Instant::now() >= until {
            return Err(format!(
                "it did not listen within {}s; see {}",
                START.as_secs(),
                state.log().display()
            ));
        }
        thread::sleep(POLL);
    }
}

/// The state directory of a `limb` that serves in the scope `unit` from
/// another directory than `state`, if one does. A limb works in its state's
/// directory ([`State::enter`]).
fn elsewhere(limb: LimbId, unit: &str, state: &State) -> Option<PathBuf> {
    let serve = format!("\0serve\0{limb}\0");
    let ours = std::fs::canonicalize(state.dir()).ok()?;
    inside(&format!("{unit}.scope")).into_iter().find_map(|p| {
        let command = std::fs::read(format!("/proc/{}/cmdline", p.pid)).ok()?;
        if !String::from_utf8_lossy(&command).contains(&serve) {
            return None;
        }
        let dir = std::fs::read_link(format!("/proc/{}/cwd", p.pid)).ok()?;
        (dir != ours).then_some(dir)
    })
}

/// Kill the limb that listens at `socket` once it has hung, so that the
/// link ends, and the brain starts it again and settles what it ran.
fn watch(socket: &Path) {
    loop {
        thread::sleep(ASK);
        // One that takes no connection has ended, or is ending.
        let Ok(mut stream) = UnixStream::connect(socket) else {
            continue;
        };
        let _ = stream.set_read_timeout(Some(HUNG));
        match stream.read(&mut [0]) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
            _ => continue,
        }
        let Some(limb) = peer_pid(&stream).ok().and_then(process) else {
            continue;
        };
        errln!(
            "the limb (PID {}) has answered nothing for {}s: killing it, to start another",
            limb.pid,
            HUNG.as_secs()
        );
        let still = || {
            let now = process(limb.pid).filter(|p| p.start == limb.start);
            now.into_iter().collect()
        };
        if let Ok(mut waiter) = Cancel::new().waiter() {
            let _ = harness_runtime::end(&mut waiter, Instant::now(), None, still, || None);
        }
    }
}

/// Which end closed the link.
#[derive(PartialEq, Eq)]
enum Closed {
    ByBrain,
    ByLimb,
}

/// Carry the link until either side closes it.
fn relay(stream: UnixStream) -> io::Result<Closed> {
    let mut up = stream.try_clone()?;
    let closer = stream.try_clone()?;
    let by_brain = Arc::new(AtomicBool::new(false));
    let closed = by_brain.clone();
    // The brain's end closing ends the link, whichever side the limb is on.
    thread::spawn(move || {
        let _ = io::copy(&mut io::stdin().lock(), &mut up);
        closed.store(true, Ordering::SeqCst);
        let _ = closer.shutdown(Shutdown::Both);
    });
    let mut down = stream;
    let mut out = io::stdout().lock();
    let mut buf = [0; 64 * 1024];
    loop {
        let n = down.read(&mut buf)?;
        if n == 0 {
            return Ok(match by_brain.load(Ordering::SeqCst) {
                true => Closed::ByBrain,
                false => Closed::ByLimb,
            });
        }
        out.write_all(&buf[..n])?;
        out.flush()?;
    }
}
