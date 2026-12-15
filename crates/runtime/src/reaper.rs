//! A parent that reaps what a process's commands leave behind.

use std::io;
use std::sync::OnceLock;

use crate::group::{Process, live};

/// The signals the reaper handles: an orphan exiting, and those it passes on.
const SIGNALS: [libc::c_int; 4] = [libc::SIGCHLD, libc::SIGINT, libc::SIGTERM, libc::SIGHUP];

/// The reaper's pid, in the process [`reaper`] returned in.
static REAPER: OnceLock<libc::pid_t> = OnceLock::new();

/// Go on below a reaper: fork, and return in the child, whose parent does
/// nothing but reap.
///
/// The parent is the subreaper of everything the child starts, so an
/// orphan below it (a command's double fork) is adopted by the parent, not
/// by init, and stays the child's to end ([`held`]). It reaps each orphan as
/// it exits, passes SIGINT, SIGTERM and SIGHUP on to the child, and exits
/// as the child does. The child waits only on what it started itself, so
/// reaping never takes a status a thread of it waits for. The child gets
/// SIGTERM if the reaper dies first.
///
/// Call it while the process has one thread: before it starts any.
pub fn reaper() -> io::Result<()> {
    // SAFETY: an empty set, filled with valid signals.
    let set = unsafe {
        let mut set = std::mem::zeroed::<libc::sigset_t>();
        libc::sigemptyset(&mut set);
        for s in SIGNALS {
            libc::sigaddset(&mut set, s);
        }
        set
    };
    // Blocked before the fork, so the reaper misses none of them; the child
    // unblocks them.
    // SAFETY: an empty set to receive the old mask.
    let mut old = unsafe { std::mem::zeroed::<libc::sigset_t>() };
    // SAFETY: both sets are valid.
    let e = unsafe { libc::pthread_sigmask(libc::SIG_BLOCK, &set, &mut old) };
    if e != 0 {
        return Err(io::Error::from_raw_os_error(e));
    }
    let restore = || {
        // SAFETY: the mask saved above.
        unsafe { libc::pthread_sigmask(libc::SIG_SETMASK, &old, std::ptr::null_mut()) };
    };
    // SAFETY: getpid takes no arguments.
    let me = unsafe { libc::getpid() };
    // SAFETY: prctl with integer arguments.
    if unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) } < 0 {
        let e = io::Error::last_os_error();
        restore();
        return Err(e);
    }
    // SAFETY: the process has one thread, so the child is whole.
    match unsafe { libc::fork() } {
        -1 => {
            let e = io::Error::last_os_error();
            restore();
            Err(e)
        }
        0 => {
            // SAFETY: prctl with integer arguments; getppid takes none.
            unsafe {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM, 0, 0, 0);
                // The reaper died before the death signal was asked for.
                if libc::getppid() != me {
                    libc::raise(libc::SIGTERM);
                }
            }
            let _ = REAPER.set(me);
            restore();
            Ok(())
        }
        child => reap(child, &set),
    }
}

/// Go on below `reaper`, the reaper an earlier image of this process went
/// below ([`reaper`]) before it `execve`d this one: the exec keeps the
/// parent and the orphans it adopted, but not the memory that named it.
/// Fails if `reaper` is not this process's parent.
pub fn below(reaper: libc::pid_t) -> Result<(), String> {
    // SAFETY: getppid takes no arguments.
    let parent = unsafe { libc::getppid() };
    if parent != reaper {
        return Err(format!(
            "its reaper was process {reaper}, but its parent is {parent}"
        ));
    }
    REAPER
        .set(reaper)
        .map_err(|_| "it is below a reaper already".to_string())
}

/// The reaper this process is below, if it is.
pub fn reaper_pid() -> Option<libc::pid_t> {
    REAPER.get().copied()
}

/// The reaper's life: reap whatever exits, pass the other signals to
/// `child`, and exit as it does.
fn reap(child: libc::pid_t, set: &libc::sigset_t) -> ! {
    loop {
        // SAFETY: the set is valid; no info is asked for.
        let s = unsafe { libc::sigwaitinfo(set, std::ptr::null_mut()) };
        if s < 0 {
            continue;
        }
        if s != libc::SIGCHLD {
            // SAFETY: kill with a pid and a signal.
            unsafe { libc::kill(child, s) };
            continue;
        }
        loop {
            let mut status = 0;
            // SAFETY: waitpid writes only the status.
            let pid = unsafe { libc::waitpid(-1, &mut status, libc::WNOHANG) };
            if pid <= 0 {
                break;
            }
            if pid == child {
                let code = if libc::WIFSIGNALED(status) {
                    128 + libc::WTERMSIG(status)
                } else {
                    libc::WEXITSTATUS(status)
                };
                // SAFETY: _exit ends the process at once.
                unsafe { libc::_exit(code) };
            }
        }
    }
}

/// What this process holds: its live children and, below a [`reaper`],
/// every live orphan the reaper adopted from what it started.
pub fn held() -> Vec<Process> {
    let me = std::process::id() as libc::pid_t;
    let reaper = REAPER.get().copied();
    live(|p| p.parent == me || Some(p.parent) == reaper)
}
