//! The process half of cancellation: blocking primitives that a request to
//! stop reaches in band, on Linux, with threads and no async runtime.
//!
//! **Concept.** The harness stops work by one protocol at every level
//! ([`harness_core::cancel`]): an owner asks with a deadline; the work makes a
//! hard kill safe, passes the request on with an earlier deadline to what it
//! owns, waits for each to exit, finishes its own cleanup and exits; at the
//! deadline its owner kills it.
//! The core states that protocol for durable work, as facts. This crate is
//! the same protocol for work that lives only in a process: a request's
//! socket, a command's processes, a limb process, the brain itself.
//!
//! A stop reaches work through whatever the work is blocked on, never
//! through a flag polled on a timer:
//! - [`Cancel`] is one piece of work's request to stop. Each [`Waiter`]
//!   made from it is an eventfd that `poll` watches beside the descriptors
//!   the work is blocked on, so a request wakes it at once. Compute loops
//!   call [`Cancel::is_requested`] between steps.
//! - [`Socket`] is a TCP connection whose connect, reads and writes end in
//!   [`Cancelled`] as soon as a stop is requested.
//! - [`Group`] is a tree of processes an owner started, found by its
//!   process group and by a mark in its environment, asked to stop by
//!   signal or in band, killed at the deadline, and confirmed gone through
//!   pidfds ([`end`]).
//! - [`reaper`] puts a process below a parent that adopts and reaps every
//!   orphan of what it starts, so the process waits only on its own
//!   children and [`held`] still finds the orphans.
//! - [`keep`] and [`take`] hand descriptors to the image an `execve`
//!   starts, and [`below`] and [`Group::adopt`] take up the reaper and the
//!   commands an earlier image started.
//! - [`errln!`] and [`outln!`] print what may be lost, and never panic.
//! - [`signals`] turns the process's own signals into messages in its
//!   owner's inbox.
//! - [`watchdog`] has systemd end a process that hangs, and start it again.
//!
//! **Vision.** Structured concurrency all the way down: nothing a task
//! starts outlives it, a stop takes effect while the work is blocked, a
//! second Ctrl-C or a deadline is a hard kill that needs no cooperation, and
//! the harness leaves nothing in the process table.
//!
//! **Not covered.** Name resolution (`getaddrinfo`) blocks a connect and
//! cannot be cancelled. A process that leaves its group and clears its
//! environment is found only once the [`reaper`] adopts it, and a process in
//! uninterruptible sleep can outlive `SIGKILL`; [`Ended`] names it.
//! A cgroup per limb would close the first escape.

/// Print a line to stdout, dropping it when it can't be written: `println!`
/// panics then, on a closed pipe or a log on a full disk, and what a process
/// says must never stop what it does.
#[macro_export]
macro_rules! outln {
    ($($line:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), $($line)*);
    }};
}

/// Print a line to stderr, dropping it when it can't be written, as [`outln!`].
#[macro_export]
macro_rules! errln {
    ($($line:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), $($line)*);
    }};
}

mod cancel;
mod exec;
mod group;
mod reaper;
pub mod signals;
mod socket;
pub mod watchdog;

pub use cancel::{Cancel, Cancelled, Waiter, Wake};
pub use exec::{keep, take};
pub use group::{Ended, Group, MARK, Member, Process, end, inside, marked, process};
pub use reaper::{below, held, reaper, reaper_pid};
pub use socket::Socket;
