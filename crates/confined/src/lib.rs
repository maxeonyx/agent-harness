//! Reading a stranger's bytes in a process of its own, with no environment
//! and little memory, which ends at the time limit whether or not its
//! parent is there to end it. So bytes that crash, flood or stall their
//! parser cost one failed call, and a stop is a kill.
//!
//! The process is this same executable, started with a flag ([`command`])
//! on which it does nothing but [`answer`].

use std::fmt::Display;
use std::io::{self, Read, Write};
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use serde::Serialize;
use serde::de::DeserializeOwned;

/// How long a reading may take.
const SECONDS: u32 = 60;
const MEMORY: libc::rlim_t = 1 << 30;

/// A reading running in its own process. Dropped, it is killed.
pub struct Confined(Arc<Mutex<Child>>);

/// This executable again, with `flag` and no environment.
pub fn command(flag: &str) -> io::Result<Command> {
    let mut program = Command::new(std::env::current_exe()?);
    program.arg(flag).env_clear().stderr(Stdio::null());
    Ok(program)
}

impl Confined {
    /// Start `program`, a [`command`], and hand `done` what it answers.
    pub fn start<T: DeserializeOwned>(
        mut program: Command,
        done: impl FnOnce(Result<T, String>) + Send + 'static,
    ) -> io::Result<Confined> {
        let mut child = (program.stdin(Stdio::null()))
            .stdout(Stdio::piped())
            .spawn()?;
        let mut said = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let child = Arc::new(Mutex::new(child));
        let confined = Confined(Arc::clone(&child));
        thread::spawn(move || {
            let mut answer = Vec::new();
            let read = said.read_to_end(&mut answer);
            let ended = lock(&child).wait();
            done(read.and(ended).map_err(why).and_then(|e| told(&answer, e)));
        });
        Ok(confined)
    }
}

impl Drop for Confined {
    fn drop(&mut self) {
        let mut child = lock(&self.0);
        // Refused only once it has ended.
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn lock(child: &Mutex<Child>) -> MutexGuard<'_, Child> {
    child.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What `program`, a [`command`], answers when given `input`, waited for.
pub fn ask<T: DeserializeOwned>(mut program: Command, input: &[u8]) -> Result<T, String> {
    let mut child = (program.stdin(Stdio::piped()).stdout(Stdio::piped()))
        .spawn()
        .map_err(why)?;
    if let Some(mut stdin) = child.stdin.take() {
        // It reads all of this before it answers, so refusing it is dying,
        // which its end says.
        let _ = stdin.write_all(input);
    }
    let said = child.wait_with_output().map_err(why)?;
    told(&said.stdout, said.status)
}

fn why(e: impl Display) -> String {
    format!("its reader failed: {e}")
}

/// What a process that `ended` answered.
fn told<T: DeserializeOwned>(answer: &[u8], ended: ExitStatus) -> Result<T, String> {
    serde_json::from_slice(answer).unwrap_or_else(|_| {
        Err(match ended.signal() {
            Some(libc::SIGALRM) => format!("it took more than {SECONDS} seconds"),
            _ => format!("reading it failed ({ended})"),
        })
    })
}

/// What the process does: confine itself, `read`, and return what to print.
pub fn answer<T: Serialize>(read: impl FnOnce() -> Result<T, String>) -> String {
    let read = confine()
        .map_err(|e| format!("its reader could not be confined: {e}"))
        .and_then(|()| read());
    serde_json::to_string(&read)
        .unwrap_or_else(|e| format!("{{\"Err\":\"what was read can't be written ({e:?})\"}}"))
}

/// End this process at the time limit, and hold it to [`MEMORY`], below
/// the machine's other work. What asks its parent's whole tree to stop is
/// the parent's to answer.
fn confine() -> io::Result<()> {
    let limit = |what, most| {
        let limit = libc::rlimit {
            rlim_cur: most,
            rlim_max: most,
        };
        // SAFETY: setrlimit reads one rlimit.
        match unsafe { libc::setrlimit(what, &raw const limit) } {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    };
    limit(libc::RLIMIT_AS, MEMORY)?;
    limit(libc::RLIMIT_CORE, 0)?;
    // SAFETY: each takes integers and touches no memory.
    unsafe {
        for asked in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            libc::signal(asked, libc::SIG_IGN);
        }
        libc::setpriority(libc::PRIO_PROCESS, 0, 10);
        libc::alarm(SECONDS);
    }
    Ok(())
}
