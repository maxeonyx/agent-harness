//! Handing the face over to the next build, so it never drops.
//!
//! [`HANDOVER`](crate::brain::HANDOVER) shuts the running brain A down as
//! `SIGTERM` does, but Max's chats go on while the other agents' requests
//! finish. Once it has drained it stops writing but serves on,
//! read-only, and starts the candidate B that relaunch named in
//! [`Start::HANDOVER`] in the unit's cgroup, passing it A's listener and a
//! pipe. B is no child of A but of systemd, which would kill a main process
//! that isn't its own at once when it stops the unit. B gates on the database A left,
//! accepting on the same listener, then writes, tells systemd it is the
//! unit's main process (`MAINPID=`, which `NotifyAccess=all` allows), and
//! says so down the pipe. A then ends its links, so each tab reconnects to
//! B, takes no more connections, and exits once its dictations have ended.
//! A connection waits in the listener's queue and is never refused. If B
//! ends first, A exits, and the unit starts the installed link again.

use std::fs::File;
use std::io::{PipeReader, Read, Write};
use std::net::TcpListener;
use std::os::fd::AsRawFd;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use harness_core::build::Start;
use harness_face_web::{Face, Source};
use harness_runtime::watchdog;
use serde::Deserialize;

/// Tells B the descriptors A passed it: its listener, then the pipe's end.
const ENV: &str = "HARNESS_HANDOVER";

/// How long A waits for its dictations to end once B serves.
const DICTATING: Duration = Duration::from_secs(10 * 60);

/// The candidate relaunch asked for, in [`Start::HANDOVER`].
#[derive(Deserialize)]
struct Asked {
    argv: Vec<String>,
}

/// What B was passed, read before any thread starts.
pub struct Taking {
    pub listener: TcpListener,
    done: File,
}

/// What A passed this brain, if it was started to take over. Read once,
/// first thing: the descriptors are made close-on-exec again, so nothing
/// this brain starts holds them.
pub fn take() -> Result<Option<Taking>, String> {
    let Ok(fds) = std::env::var(ENV) else {
        return Ok(None);
    };
    // SAFETY: called first in `main`, before any other thread runs.
    unsafe { std::env::remove_var(ENV) };
    let taken = |fd: &str| {
        let fd = fd.parse().map_err(std::io::Error::other)?;
        harness_runtime::take(fd)
    };
    let (listener, done) = fds
        .split_once(' ')
        .ok_or_else(|| format!("{ENV}={fds}: not two descriptors"))?;
    let failed = |e| format!("{ENV}={fds}: {e}");
    Ok(Some(Taking {
        listener: taken(listener).map_err(failed)?.into(),
        done: taken(done).map_err(failed)?.into(),
    }))
}

impl Taking {
    /// B has opened: make it the unit's main process, and tell A.
    pub fn took_over(mut self) -> Result<(), String> {
        watchdog::tell(&format!("MAINPID={}", std::process::id())).map_err(|e| e.to_string())?;
        self.done
            .write_all(b"1")
            .map_err(|e| format!("telling the brain before: {e}"))
    }
}

/// A, drained and no longer writing: start the candidate named beside
/// `db` on `listener`, serve until it has opened, then close `face` and
/// wait for its dictations. Whether B took over.
pub fn hand_over<S: Source>(db: &Path, listener: &TcpListener, face: &Face<S>) -> bool {
    // B has the watchdog from when its loop runs, unless its build has none.
    let unwatched = watchdog::unwatch().map_err(|e| e.to_string());
    match unwatched.and_then(|()| start(db, listener)) {
        Ok(mut opened) => {
            let mut said = [0u8; 1];
            if opened.read(&mut said).is_ok_and(|n| n == 1) {
                outln!("harness-brain: handed over; dictations finish here");
                face.close();
                let until = Instant::now() + DICTATING;
                while face.dictating() > 0 && Instant::now() < until {
                    thread::sleep(Duration::from_millis(100));
                }
                return true;
            }
            errln!("harness-brain: the next build ended before it took over");
        }
        Err(why) => errln!("harness-brain: cannot hand over: {why}"),
    }
    false
}

/// Start the candidate with the listener and a pipe's writing end: the
/// pipe's reading end.
fn start(db: &Path, listener: &TcpListener) -> Result<PipeReader, String> {
    let at = db.with_file_name(Start::HANDOVER);
    let asked = std::fs::read(&at).map_err(|e| format!("{}: {e}", at.display()));
    let _ = std::fs::remove_file(&at);
    let asked: Asked =
        serde_json::from_slice(&asked?).map_err(|e| format!("{}: {e}", at.display()))?;
    let (program, args) = asked.argv.split_first().ok_or("it names no command")?;
    let (opened, done) = std::io::pipe().map_err(|e| format!("a pipe: {e}"))?;
    let passed = [listener.as_raw_fd(), done.as_raw_fd()];
    let mut command = Command::new(program);
    command
        .args(args)
        .env(ENV, format!("{} {}", passed[0], passed[1]));
    // SAFETY: between fork and exec only fcntl, fork and _exit run, which
    // are async-signal-safe.
    unsafe {
        command.pre_exec(move || {
            passed
                .into_iter()
                .try_for_each(|fd| harness_runtime::keep(fd, true))?;
            // The process between them ends at once, and systemd, which the
            // candidate is left to, adopts it.
            match libc::fork() {
                0 => Ok(()),
                -1 => Err(std::io::Error::last_os_error()),
                _ => libc::_exit(0),
            }
        });
    }
    let started = command.spawn().and_then(|mut between| between.wait());
    started.map_err(|e| format!("{program}: {e}"))?;
    drop(done);
    Ok(opened)
}
