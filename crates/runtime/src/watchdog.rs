//! What the process tells systemd of itself, and systemd's watchdog.
//!
//! A process can hang without ending, and then nothing starts it again. So
//! the thread others wait for has systemd watch it ([`watch`]) and says it
//! is alive ([`alive`]) after each step of its work. When it has said
//! nothing for as long as it named, systemd ends the process with `SIGABRT`,
//! on which it says where it hung ([`say_where`]), and starts it again as
//! its unit says.
//!
//! The process asks for this itself, not its unit's `WatchdogSec=`: one that
//! is still starting, or that predates this, says nothing, and would be
//! ended for that again and again. What it asked for ends with it, so the
//! next start is watched only once it asks. systemd times it on
//! `CLOCK_MONOTONIC`, which stops while the machine sleeps.

use std::backtrace::Backtrace;
use std::cell::RefCell;
use std::io;
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixDatagram};
use std::time::{Duration, Instant};

/// How many times it says it is alive in the time it has.
const SAYS: u32 = 10;

/// How long, in seconds, a process that hung has to say where.
const SAYING: libc::c_uint = 10;

struct Watched {
    systemd: UnixDatagram,
    every: Duration,
    said: Instant,
}

thread_local! {
    static WATCHED: RefCell<Option<Watched>> = const { RefCell::new(None) };
}

/// Have systemd end this process once this thread has not been [`alive`]
/// for `within`. An error where no unit runs it that hears it. It is for
/// the main thread, which the kernel gives the process's `SIGABRT` to.
pub fn watch(within: Duration) -> io::Result<()> {
    let systemd = tell(&format!("WATCHDOG_USEC={}\nWATCHDOG=1", within.as_micros()))?;
    // systemd reads nothing while it reloads, which must not hold this up.
    systemd.set_nonblocking(true)?;
    let watched = Watched {
        systemd,
        every: within / SAYS,
        said: Instant::now(),
    };
    WATCHED.set(Some(watched));
    let handler: extern "C" fn(libc::c_int) = say_where;
    // SAFETY: `say_where` is a handler, and says what it may do.
    unsafe { libc::signal(libc::SIGABRT, handler as libc::sighandler_t) };
    Ok(())
}

/// Print where this thread is, and end the process. What prints it may wait
/// for a lock the thread itself holds, since a signal can come anywhere: the
/// alarm then ends the process, having said less.
extern "C" fn say_where(_: libc::c_int) {
    // SAFETY: both are async-signal-safe, and take integers.
    unsafe {
        libc::signal(libc::SIGABRT, libc::SIG_DFL);
        libc::alarm(SAYING);
    }
    errln!("aborted, at:\n{}", Backtrace::force_capture());
    std::process::abort();
}

/// Say this thread goes on, if it is watched. It costs nothing to say often.
pub fn alive() {
    WATCHED.with_borrow_mut(|watched| {
        if let Some(watched) = watched
            && watched.said.elapsed() >= watched.every
            && watched.systemd.send(b"WATCHDOG=1").is_ok()
        {
            watched.said = Instant::now();
        }
    });
}

/// Be watched no longer, if this thread is.
pub fn unwatch() -> io::Result<()> {
    match WATCHED.take() {
        Some(_) => tell("WATCHDOG_USEC=0").map(|_| ()),
        None => Ok(()),
    }
}

/// Tell systemd `what` of this process's unit, which `NotifyAccess=` must
/// allow: the socket it was told on. See `sd_notify(3)`.
pub fn tell(what: &str) -> io::Result<UnixDatagram> {
    let at = std::env::var("NOTIFY_SOCKET")
        .map_err(|_| io::Error::new(io::ErrorKind::NotFound, "the unit gives no NOTIFY_SOCKET"))?;
    let told = || {
        let address = match at.strip_prefix('@') {
            Some(name) => SocketAddr::from_abstract_name(name),
            None => SocketAddr::from_pathname(&at),
        }?;
        let systemd = UnixDatagram::unbound()?;
        systemd.connect_addr(&address)?;
        systemd.send(what.as_bytes())?;
        Ok(systemd)
    };
    told().map_err(|e: io::Error| io::Error::new(e.kind(), format!("NOTIFY_SOCKET={at}: {e}")))
}
