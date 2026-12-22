//! Running one command as a tree of processes the call owns, in a systemd
//! scope of its own.

use std::ffi::OsString;
use std::io;
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::ExitStatus;
use std::time::{Duration, Instant, SystemTime};

use regex::Regex;
use serde::{Deserialize, Serialize};

use harness_core::id::CallId;
use harness_limb::scope::{self, Scope};
use harness_limb::{Limit, SHUTDOWN};
use harness_runtime::{Cancel, Ended as TreeEnded, Group, Member, Wake};

use crate::trunc::{Truncated, Truncator};

/// How a command ended.
pub enum Ended {
    Exited(ExitStatus),
    /// Its call was stopped.
    Stopped,
    /// It reached this time limit.
    TimedOut(Duration),
}

pub struct Ran {
    pub ended: Ended,
    pub output: Truncated,
    /// How what was left of its tree ended.
    pub tree: TreeEnded,
    /// Why it ran without a scope of its own, if it did.
    pub unscoped: Option<String>,
}

/// How long what a command leaves behind gets to exit after `SIGTERM`,
/// when the command exits or reaches its time limit, before `SIGKILL`.
const GRACE: Duration = Duration::from_secs(2);

/// The mark a call's processes carry in their environment, which the
/// limb's next instance finds them by if this one is killed.
pub fn mark(call: CallId) -> String {
    call.to_string()
}

/// The scope a call's command runs in, without `.scope`.
pub fn unit(call: CallId) -> String {
    format!("harness-call-{call}")
}

/// Every agent's slice, `harness-<task>.slice`, sits in `harness.slice`.
/// Make what runs there yield to the brains and the tunnel the page comes
/// through: a fifth of their CPU share, a tenth of their disk share where
/// the host enforces it (`dev/host-io`), its memory reclaimed before theirs
/// once it passes 60% of the machine's, and a quota of the machine's CPUs
/// less one (at least one), so together they never take every CPU, whatever
/// the weights say. On a VM, the host's share is kept by the VM's own CPU
/// limit, which a quota here cannot see past. Agents' builds and copies
/// had swapped the live brain out and stalled the disk for tens of
/// seconds, dropping Max's page and dictation. For the user manager's
/// lifetime, so each limb that starts sets it again.
pub fn yield_to_the_harness() {
    if !scope::user_manager() {
        return;
    }
    // The machine's CPUs, not this process's share of them.
    let cpus = unsafe { libc::sysconf(libc::_SC_NPROCESSORS_ONLN) };
    let quota = format!("CPUQuota={}%", (cpus - 1).max(1) * 100);
    let set = std::process::Command::new("systemctl")
        .args(["--user", "set-property", "--runtime", "harness.slice"])
        .args(["CPUWeight=20", "IOWeight=10", "MemoryHigh=60%", &quota])
        .output();
    match set {
        Ok(out) if out.status.success() => {}
        Ok(out) => eprintln!(
            "agents' commands do not yield to the harness: systemctl said {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ),
        Err(e) => eprintln!("agents' commands do not yield to the harness: systemctl: {e}"),
    }
}

/// End what the command of `call` left running when an earlier instance of
/// the limb was killed: its marked processes, then what is left in its
/// scope.
pub fn end_orphan(call: CallId) -> io::Result<()> {
    let mark = mark(call);
    let mut waiter = Cancel::new().waiter()?;
    let deadline = Instant::now() + SHUTDOWN;
    let members = || harness_runtime::marked(&mark);
    harness_runtime::end(&mut waiter, deadline, Some(libc::SIGTERM), members, || None)?;
    scope::kill(&unit(call));
    Ok(())
}

/// A command running: its tree, its output, and when it must end.
pub struct Command {
    group: Group,
    output: Output,
    /// When it reaches its time limit, unless that is lifted by then.
    until: Option<Instant>,
    timeout: Option<Duration>,
    /// Its scope's unit, without `.scope`.
    unit: String,
    unscoped: Option<String>,
}

/// How watching a command ended.
pub enum Watched {
    Ran(Ran),
    /// Its call is moving onto another build: what it carries, and its
    /// output's read end.
    Moved(Carried, OwnedFd),
}

/// What a running command carries onto another build: its tree's leader,
/// which stays this process's child, and what the limb's memory held of it.
#[derive(Serialize, Deserialize)]
pub struct Carried {
    leader: libc::pid_t,
    unit: String,
    #[serde(default)]
    unscoped: Option<String>,
    /// When it reaches its time limit, by the wall clock.
    #[serde(default)]
    until: Option<SystemTime>,
    #[serde(default)]
    timeout: Option<Duration>,
    /// Its output's view so far.
    truncator: String,
    /// A character split across two reads, held until it is whole.
    #[serde(default)]
    tail: Vec<u8>,
}

/// Start `command` with `bash -c` in `dir` as the tree of processes `call`
/// owns ([`Group`]), in `scope` (or, if `systemd-run` fails, without one,
/// saying why), its stdout and stderr merged as a terminal shows them,
/// held to `timeout` if it has one.
pub fn start(
    call: CallId,
    command: &str,
    dir: &Path,
    scope: &Scope,
    timeout: Option<Duration>,
    cancel: &Cancel,
    truncator: Truncator,
) -> io::Result<Command> {
    let (reader, writer) = io::pipe()?;
    let out = OwnedFd::from(writer);
    let args: [OsString; 2] = ["-c".into(), command.into()];
    let spawn = |scope: Option<&Scope>| -> io::Result<(Group, scope::Spawn)> {
        let mut spawn = scope::command("bash".as_ref(), &args, scope, Some(out.try_clone()?))?;
        spawn.command.current_dir(dir);
        // Git's upkeep of a repository, which it leaves running after a
        // commit, would be stopped with the command, and begun again by the
        // next one.
        (spawn.command)
            .env("GIT_CONFIG_COUNT", "1")
            .env("GIT_CONFIG_KEY_0", "maintenance.autoDetach")
            .env("GIT_CONFIG_VALUE_0", "false");
        Ok((Group::spawn(&mut spawn.command, &mark(call))?, spawn))
    };
    let (mut group, spawned) = spawn(Some(scope))?;
    let unscoped = match spawned.scoped() {
        scope::Scoped::In => None,
        scope::Scoped::Without(why) => Some(why),
        scope::Scoped::Failed(why) => {
            // `systemd-run` ended without running the command.
            let mut waiter = cancel.waiter()?;
            group.end(&mut waiter, Instant::now() + GRACE, None, || None)?;
            let (plain, spawned) = spawn(None)?;
            let _ = spawned.scoped();
            group = plain;
            Some(why)
        }
    };
    // Held here, the pipe's write end would keep the output from ending.
    drop(out);
    Ok(Command {
        group,
        output: Output::new(OwnedFd::from(reader), truncator, Vec::new()),
        until: timeout.map(|t| Instant::now() + t),
        timeout,
        unit: scope.unit.clone(),
        unscoped,
    })
}

/// Whether [`resume`] can read what a command carried, its output's view
/// included, so a build that can't is not moved onto while it runs.
pub fn check(carried: &str) -> Result<(), String> {
    let carried: Carried = serde_json::from_str(carried).map_err(|e| e.to_string())?;
    Truncator::carried(&carried.truncator, None).map(drop)
}

/// Take up the command `call` that an earlier image of the limb started,
/// from what it carried and its output's read end, its output's view
/// picking lines by `pattern` as it did.
pub fn resume(
    call: CallId,
    carried: &str,
    output: OwnedFd,
    pattern: Option<Regex>,
) -> Result<Command, String> {
    let carried: Carried =
        serde_json::from_str(carried).map_err(|e| format!("what the command carried: {e}"))?;
    let group = Group::adopt(carried.leader, &mark(call))
        .map_err(|e| format!("its process {}: {e}", carried.leader))?;
    let truncator = Truncator::carried(&carried.truncator, pattern)?;
    let now = (Instant::now(), SystemTime::now());
    let until = (carried.until).map(|u| now.0 + u.duration_since(now.1).unwrap_or_default());
    Ok(Command {
        group,
        output: Output::new(output, truncator, carried.tail),
        until,
        timeout: carried.timeout,
        unit: carried.unit,
        unscoped: carried.unscoped,
    })
}

/// Watch a command until it exits, reaches its time limit (unless `limit`
/// is lifted by then, or `outlives`, given its output so far, lets it run
/// on), or `cancel` is requested, handing each whole piece
/// of its output to `progress`; then end what is left of the tree:
/// `SIGTERM` to each process, and `SIGKILL` at the deadline (the cancel's,
/// or a short grace), and kill what is left in its scope, `setsid` or not.
/// Returns only once nothing of the tree is left, or what is left has
/// outlived `SIGKILL`. If `moving` is requested first, it returns at once
/// with what the command carries instead, leaving it running.
///
/// One thread does it all, waiting in `poll` on the output, the leader's
/// exit, the cancel and the move at once.
pub fn watch(
    mut command: Command,
    limit: &Limit,
    cancel: &Cancel,
    moving: &Cancel,
    outlives: impl Fn(&Truncator) -> bool,
    mut progress: impl FnMut(String),
) -> io::Result<Watched> {
    let mut waiter = cancel.waiter()?;
    let moved = moving.waiter()?;
    let ended = loop {
        command.output.drain(&mut progress);
        if let Some(status) = command.group.exited() {
            break Ended::Exited(status);
        }
        if cancel.is_requested() {
            break Ended::Stopped;
        }
        if moving.is_requested() {
            return command.carry();
        }
        let mut fds = vec![
            (command.group.exits(), libc::POLLIN),
            (moved.fd(), libc::POLLIN),
        ];
        fds.extend(command.output.watch().map(|fd| (fd, libc::POLLIN)));
        if waiter.wait(&fds, command.until)? == Wake::TimedOut {
            command.output.drain(&mut progress);
            if limit.is_lifted() || outlives(&command.output.truncator) {
                command.until = None;
                continue;
            }
            break Ended::TimedOut(command.timeout.unwrap_or_default());
        }
    };
    let deadline = match ended {
        Ended::Stopped => cancel.deadline().unwrap_or_else(Instant::now),
        Ended::Exited(_) | Ended::TimedOut(_) => Instant::now() + GRACE,
    };
    let Command {
        mut group,
        mut output,
        unit,
        unscoped,
        ..
    } = command;
    let tree = group.end(&mut waiter, deadline, Some(libc::SIGTERM), || {
        output.drain(&mut progress);
        output.watch()
    })?;
    if unscoped.is_none() {
        scope::kill(&unit);
    }
    // A process that left the tree's reach may hold the output open; it
    // does not hold the call.
    output.drain(&mut progress);
    Ok(Watched::Ran(Ran {
        ended,
        output: output.truncator.finish(),
        tree,
        unscoped,
    }))
}

impl Command {
    /// What it carries onto another build, leaving it running.
    fn carry(self) -> io::Result<Watched> {
        let now = (Instant::now(), SystemTime::now());
        let carried = Carried {
            leader: self.group.leader(),
            unit: self.unit,
            unscoped: self.unscoped,
            until: (self.until).map(|u| now.1 + u.saturating_duration_since(now.0)),
            timeout: self.timeout,
            truncator: self.output.truncator.carry().map_err(io::Error::other)?,
            tail: self.output.tail,
        };
        Ok(Watched::Moved(carried, self.output.fd))
    }
}

/// A command's output as it arrives.
struct Output {
    fd: OwnedFd,
    /// Until every writer has closed it.
    open: bool,
    truncator: Truncator,
    /// A character split across two reads, held until it is whole.
    tail: Vec<u8>,
}

impl Output {
    fn new(fd: OwnedFd, truncator: Truncator, tail: Vec<u8>) -> Output {
        // SAFETY: fcntl on the pipe's read end, which this owns.
        unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK) };
        Output {
            fd,
            open: true,
            truncator,
            tail,
        }
    }

    /// Take everything the pipe holds now, each whole piece of text to
    /// `progress`.
    fn drain(&mut self, progress: &mut impl FnMut(String)) {
        let mut buffer = [0; 8192];
        while self.open {
            // SAFETY: a read into a buffer of its length, on a descriptor
            // this owns.
            let n = unsafe { libc::read(self.fd.as_raw_fd(), buffer.as_mut_ptr().cast(), 8192) };
            match n {
                0 => self.open = false,
                n if n > 0 => {
                    let bytes = &buffer[..n as usize];
                    self.truncator.feed(bytes);
                    self.tail.extend_from_slice(bytes);
                    let whole = match std::str::from_utf8(&self.tail) {
                        Err(e) if e.error_len().is_none() => e.valid_up_to(),
                        _ => self.tail.len(),
                    };
                    progress(String::from_utf8_lossy(&self.tail[..whole]).into_owned());
                    self.tail.drain(..whole);
                }
                _ => match io::Error::last_os_error().kind() {
                    io::ErrorKind::WouldBlock => return,
                    io::ErrorKind::Interrupted => {}
                    _ => self.open = false,
                },
            }
        }
    }

    /// The descriptor to wake on for more.
    fn watch(&self) -> Option<RawFd> {
        self.open.then_some(self.fd.as_raw_fd())
    }
}

/// The line a command's result ends with.
pub fn describe(ran: &Ran, shutdown: bool) -> String {
    let ended = match &ran.ended {
        Ended::Exited(status) => match (status.code(), status.signal()) {
            (Some(code), _) => format!("[exit code {code}]"),
            (None, Some(signal)) => format!("[killed by signal {signal}]"),
            (None, None) => "[ended]".into(),
        },
        Ended::TimedOut(timeout) => format!(
            "[stopped after {}s, the call's time limit; `timeout_ms` sets a longer one]",
            timeout.as_secs()
        ),
        Ended::Stopped if shutdown => "[interrupted: the harness shut down]".into(),
        Ended::Stopped => "[interrupted]".into(),
    };
    let tree = &ran.tree;
    let left = match (&ran.ended, members(&tree.asked), tree.killed) {
        (Ended::Exited(_), Some(left), false) => {
            format!(" [what it left running was stopped: {left}]")
        }
        (Ended::Exited(_), Some(left), true) => {
            format!(" [what it left running did not exit on SIGTERM and was killed: {left}]")
        }
        _ => String::new(),
    };
    let survivors = match members(&tree.survivors) {
        Some(left) => format!(" [still running after SIGKILL: {left}]"),
        None => String::new(),
    };
    let unscoped = match &ran.unscoped {
        Some(why) => format!(" [it ran without a systemd scope of its own: {why}]"),
        None => String::new(),
    };
    format!("{ended}{left}{survivors}{unscoped}")
}

/// Processes as PID and command line, each cut to a line: the first few, and
/// how many more. One with no command line had already gone. `None` if all had.
fn members(members: &[Member]) -> Option<String> {
    const WIDTH: usize = 120;
    const NAMED: usize = 3;
    let member = |m: &Member| {
        let command = match m.command.char_indices().nth(WIDTH) {
            Some((cut, _)) => format!("{}…", &m.command[..cut]),
            None => m.command.clone(),
        };
        format!("PID {} `{command}`", m.pid)
    };
    let there: Vec<&Member> = (members.iter()).filter(|m| !m.command.is_empty()).collect();
    let named: Vec<String> = there.iter().take(NAMED).map(|m| member(m)).collect();
    let more = match there.len().saturating_sub(NAMED) {
        0 => String::new(),
        n => format!(" and {n} more"),
    };
    (!there.is_empty()).then(|| named.join(", ") + &more)
}
