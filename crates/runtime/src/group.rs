//! Trees of processes an owner started, and ending them.

use std::collections::HashSet;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Command, ExitStatus};
use std::time::{Duration, Instant};

use crate::cancel::Waiter;

/// The environment variable that marks a tree is this prefix and its mark.
pub const MARK: &str = "HARNESS_OWNER_";
/// How often an ending tree is looked at again, since a member can start
/// another while it is asked to stop.
const RESCAN: Duration = Duration::from_millis(100);
/// How long a tree killed at its deadline gets to vanish before what is
/// left is reported as surviving.
const KILL_WAIT: Duration = Duration::from_secs(2);

/// A tree of processes one owner started: a command a call runs.
///
/// **Concept.** The process level of the stop protocol
/// ([`harness_core::cancel`]). Its leader leads a process group of its own,
/// and its environment carries a mark unique on the machine that every
/// process it starts inherits. Its members are its leader until it is
/// reaped, every live process in the group and every process carrying the
/// mark, so a process that leaves the group (a daemon's double fork) is
/// still the owner's. What podman runs for containers ([`podmans`]) is not:
/// a container outlives the command that started it. It has ended only when
/// it has no members left: [`Group::end`] asks, waits on each member's
/// pidfd, kills at the deadline, and says what would not die.
///
/// Marks nest: a tree started inside another carries both marks, so a
/// limb's tree holds its calls' trees.
pub struct Group {
    leader: libc::pid_t,
    pidfd: OwnedFd,
    mark: String,
    status: Option<ExitStatus>,
}

/// How a tree ended.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Ended {
    /// The members it asked to end, as they were then: for a command whose
    /// leader has exited, what it left running.
    pub asked: Vec<Member>,
    /// Whether the deadline came and what was left was killed.
    pub killed: bool,
    /// What outlived `SIGKILL` (uninterruptible sleep): still running.
    pub survivors: Vec<Member>,
    /// The containers its commands started that run on, by name: podman
    /// passes the ask on, and a container's program may ignore it.
    pub containers: Vec<String>,
}

/// A process of a tree, and the command line it runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub pid: libc::pid_t,
    /// Its arguments joined by spaces; empty for a kernel thread or a
    /// process already gone.
    pub command: String,
}

impl Member {
    fn of(pid: libc::pid_t) -> Member {
        let command = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        let command = command
            .split(|b| *b == 0)
            .filter(|arg| !arg.is_empty())
            .map(String::from_utf8_lossy)
            .collect::<Vec<_>>()
            .join(" ");
        Member { pid, command }
    }
}

impl Group {
    /// Start `command` as the leader of a new process group, its environment
    /// marked with `mark`: an identity no other tree on the machine has,
    /// such as the id of the call it runs.
    pub fn spawn(command: &mut Command, mark: &str) -> io::Result<Group> {
        let mark = format!("{MARK}{mark}");
        command.env(&mark, "1").process_group(0);
        let leader = command.spawn()?.id() as libc::pid_t;
        // The leader is an unreaped child, so its pid is still its own.
        let pidfd = pidfd(leader)?;
        Ok(Group {
            leader,
            pidfd,
            mark,
            status: None,
        })
    }

    /// The tree `leader` leads, marked with `mark`, as [`Group::spawn`]
    /// started it in an earlier image of this process: after an `execve`,
    /// which keeps the leader a child of this process and its exit status
    /// this process's to collect. Fails unless `leader` is a child of this
    /// process not yet reaped.
    pub fn adopt(leader: libc::pid_t, mark: &str) -> io::Result<Group> {
        let pidfd = pidfd(leader)?;
        let me = std::process::id() as libc::pid_t;
        match stat(leader) {
            Some((p, _)) if p.parent == me => {}
            Some((p, _)) => {
                return Err(io::Error::other(format!(
                    "process {leader} is a child of {}, not of this process",
                    p.parent
                )));
            }
            None => return Err(io::Error::other(format!("process {leader} is gone"))),
        }
        Ok(Group {
            leader,
            pidfd,
            mark: format!("{MARK}{mark}"),
            status: None,
        })
    }

    /// The pid of its leader, which leads its process group.
    pub fn leader(&self) -> libc::pid_t {
        self.leader
    }

    /// The leader's pidfd, readable once it has exited.
    pub fn exits(&self) -> RawFd {
        self.pidfd.as_raw_fd()
    }

    /// The leader's status once it has exited. Reaps it.
    pub fn exited(&mut self) -> Option<ExitStatus> {
        if self.status.is_none() {
            let mut status = 0;
            // SAFETY: waitpid writes only the status.
            if unsafe { libc::waitpid(self.leader, &mut status, libc::WNOHANG) } == self.leader {
                self.status = Some(ExitStatus::from_raw(status));
            }
        }
        self.status
    }

    /// End the tree by `deadline`, or the earlier one the waiter's cancel
    /// is brought forward to: [`end`] over its members, and reap its leader.
    ///
    /// The leader is a member until it is reaped, even outside its group
    /// and without its mark. [`end`] returns once it sees no live member,
    /// and a member is seen exiting (its output ending) before it is a
    /// zombie, so the leader may become one after the look that reaped
    /// what it could: it is reaped again once the tree has ended.
    pub fn end(
        &mut self,
        waiter: &mut Waiter,
        deadline: Instant,
        ask: Option<libc::c_int>,
        serve: impl FnMut() -> Option<RawFd>,
    ) -> io::Result<Ended> {
        let (leader, mark) = (self.leader, self.mark.clone());
        let mut ended = end(
            waiter,
            deadline,
            ask,
            || {
                // Once reaped, its pid may be another process's.
                let unreaped = self.exited().is_none();
                live(|p| {
                    (unreaped && p.pid == leader) || p.group == leader || carries(p.pid, &mark)
                })
            },
            serve,
        )?;
        self.exited();
        ended.containers = containers(&self.mark);
        Ok(ended)
    }
}

/// One process, as `/proc` shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Process {
    pub pid: libc::pid_t,
    pub parent: libc::pid_t,
    pub group: libc::pid_t,
    /// When it started, in clock ticks since boot: with the pid, an
    /// identity no later process has.
    pub start: u64,
}

/// End a tree of processes by a deadline: ask the tree as it stands with
/// `ask` (a signal; `None` where the owner asked in band), wait until none
/// is left, and at the deadline (or the earlier one the waiter's cancel is
/// brought forward to) kill each one left.
///
/// Only the processes that started before it asked are asked, each once,
/// including one a scan missed because it was forked just as the scan ran.
/// What starts after is the cleanup's own work (a trap's `sleep`, a build
/// tool reaping its jobs), its to finish: asking it too would cut the
/// cleanup short. It is killed at the deadline with the rest.
///
/// `members` lists the tree's live processes, reaping what it must first;
/// it is called again on every wake, since members start others and adopted
/// orphans appear. `serve` runs on every wake too, and names a descriptor to
/// wake on: the output a member would otherwise block writing.
///
/// Every signal goes through a pidfd opened and checked against the
/// process's start time, so a pid reused meanwhile is never signalled.
pub fn end(
    waiter: &mut Waiter,
    deadline: Instant,
    ask: Option<libc::c_int>,
    mut members: impl FnMut() -> Vec<Process>,
    mut serve: impl FnMut() -> Option<RawFd>,
) -> io::Result<Ended> {
    let mut asked: HashSet<(libc::pid_t, u64)> = HashSet::new();
    let mut ended = Ended::default();
    // When it first asked, in the clock `/proc` gives start times in.
    let mut asked_at: Option<u64> = None;
    let mut killed: Option<Instant> = None;
    loop {
        let watch = serve();
        let pinned: Vec<(Process, OwnedFd)> = members()
            .into_iter()
            .filter_map(|p| Some((p, pin(&p)?)))
            .collect();
        if pinned.is_empty() {
            ended.killed = killed.is_some();
            return Ok(ended);
        }
        let now = Instant::now();
        let deadline = waiter
            .cancel()
            .deadline()
            .map_or(deadline, |d| d.min(deadline));
        let until = if now >= deadline {
            let since = *killed.get_or_insert(now);
            if now >= since + KILL_WAIT {
                ended.killed = true;
                ended.survivors = pinned.iter().map(|(p, _)| Member::of(p.pid)).collect();
                return Ok(ended);
            }
            for (_, fd) in &pinned {
                signal(fd, libc::SIGKILL);
            }
            (now + RESCAN).min(since + KILL_WAIT)
        } else {
            if let Some(ask) = ask {
                let first = asked_at.is_none();
                let at = *asked_at.get_or_insert_with(ticks);
                for (p, fd) in &pinned {
                    if (first || p.start < at) && asked.insert((p.pid, p.start)) {
                        ended.asked.push(Member::of(p.pid));
                        signal(fd, ask);
                    }
                }
            }
            (now + RESCAN).min(deadline)
        };
        let mut fds: Vec<(RawFd, i16)> = pinned
            .iter()
            .map(|(_, fd)| (fd.as_raw_fd(), libc::POLLIN))
            .collect();
        fds.extend(watch.map(|fd| (fd, libc::POLLIN)));
        waiter.wait(&fds, Some(until))?;
    }
}

/// The live processes carrying `mark`: a tree whose owner is gone, such as
/// the commands of a limb instance that was killed.
pub fn marked(mark: &str) -> Vec<Process> {
    let mark = format!("{MARK}{mark}");
    live(|p| carries(p.pid, &mark))
}

/// The process `pid` is now, unless it is a zombie.
pub fn process(pid: libc::pid_t) -> Option<Process> {
    stat(pid).and_then(|(p, zombie)| (!zombie).then_some(p))
}

/// The live (not zombie) processes `keep` keeps, other than this one and
/// podman's own ([`podmans`]).
pub(crate) fn live(keep: impl Fn(&Process) -> bool) -> Vec<Process> {
    (processes())
        .filter(|p| keep(p) && !podmans(p.pid))
        .collect()
}

/// The live (not zombie) processes other than this one.
fn processes() -> impl Iterator<Item = Process> {
    let me = std::process::id() as libc::pid_t;
    (std::fs::read_dir("/proc").into_iter().flatten())
        .filter_map(|e| e.ok()?.file_name().to_str()?.parse().ok())
        .filter(move |pid| *pid != me)
        .filter_map(stat)
        .filter_map(|(p, zombie)| (!zombie).then_some(p))
}

/// A process as `/proc/<pid>/stat` describes it, and whether it is a zombie.
fn stat(pid: libc::pid_t) -> Option<(Process, bool)> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The fields after the command's closing parenthesis start at field 3.
    let fields: Vec<&str> = stat[stat.rfind(')')? + 1..].split_whitespace().collect();
    let process = Process {
        pid,
        parent: fields.get(1)?.parse().ok()?,
        group: fields.get(2)?.parse().ok()?,
        start: fields.get(19)?.parse().ok()?,
    };
    Some((process, *fields.first()? == "Z"))
}

/// The live processes in the cgroup named `name`, or one below it.
pub fn inside(name: &str) -> Vec<Process> {
    let within = |cgroup: String| cgroup.trim_end().split('/').any(|part| part == name);
    live(|p| std::fs::read_to_string(format!("/proc/{}/cgroup", p.pid)).is_ok_and(within))
}

/// Whether the process's environment carries `var`.
fn carries(pid: libc::pid_t, var: &str) -> bool {
    let Ok(environ) = std::fs::read(format!("/proc/{pid}/environ")) else {
        return false;
    };
    let var = var.as_bytes();
    environ.split(|b| *b == 0).any(|kv| {
        kv.strip_prefix(var)
            .is_some_and(|rest| rest.first() == Some(&b'='))
    })
}

/// Whether podman runs the process for its containers, which are podman's
/// and not the command's that started them: a container without its
/// `conmon` runs on with no log, exit status or cleanup, and without what
/// connects it, cut off. The process that holds the user namespace, one
/// network's end and the DNS serve every container there is, so they carry
/// the mark of whichever command came first.
///
/// What a `podman exec` waits for in a container is its command's: stopped,
/// podman leaves it running, and asking its `conmon` ends it.
fn podmans(pid: libc::pid_t) -> bool {
    let is = runs(pid);
    match is[0].as_str() {
        "conmon" => !is.iter().any(|arg| arg == "--exec-attach"),
        "aardvark-dns" | "pasta" | "slirp4netns" | "rootlessport" | "rootlessport-child" => true,
        "catatonit" => is.iter().any(|arg| arg == "-P"),
        // Podman cleaning up after a container that has ended.
        "podman" => stat(pid).is_some_and(|(p, _)| runs(p.parent)[0] == "conmon"),
        _ => false,
    }
}

/// The names of the running containers that commands carrying `mark`
/// started. A `conmon` stays a moment after its container, to clean up, so
/// it is the container's own process that says.
fn containers(mark: &str) -> Vec<String> {
    (processes())
        .filter_map(|p| {
            let conmon = runs(p.pid);
            let after = |flag: &str| {
                let at = conmon.iter().position(|arg| arg == flag)?;
                conmon.get(at + 1)
            };
            if conmon[0] != "conmon" || !podmans(p.pid) || !carries(p.pid, mark) {
                return None;
            }
            let pid = std::fs::read_to_string(after("-p")?).ok()?;
            let (main, zombie) = stat(pid.trim().parse().ok()?)?;
            (!zombie && main.parent == p.pid).then(|| after("-n").cloned())?
        })
        .collect()
}

/// The arguments `pid` runs with, its program first and without its
/// directory.
fn runs(pid: libc::pid_t) -> Vec<String> {
    let command = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    let mut args: Vec<String> = (command.split(|b| *b == 0))
        .map(|arg| String::from_utf8_lossy(arg).into_owned())
        .collect();
    args[0] = args[0].rsplit('/').next().unwrap_or_default().to_string();
    args
}

/// Now, in clock ticks since boot: the clock of a process's start time in
/// `/proc/<pid>/stat`.
fn ticks() -> u64 {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: clock_gettime and sysconf only read the clock and a constant.
    let hz = unsafe {
        libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut now);
        libc::sysconf(libc::_SC_CLK_TCK)
    };
    let hz = u64::try_from(hz).unwrap_or(100);
    let secs = u64::try_from(now.tv_sec).unwrap_or(0);
    let nanos = u64::try_from(now.tv_nsec).unwrap_or(0);
    secs * hz + nanos * hz / 1_000_000_000
}

/// A pidfd for the process, if it is still the one `/proc` showed.
fn pin(process: &Process) -> Option<OwnedFd> {
    let fd = pidfd(process.pid).ok()?;
    let same = stat(process.pid).is_some_and(|(p, zombie)| p.start == process.start && !zombie);
    same.then_some(fd)
}

fn pidfd(pid: libc::pid_t) -> io::Result<OwnedFd> {
    // SAFETY: pidfd_open only makes a descriptor.
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a new descriptor nothing else owns.
    Ok(unsafe { OwnedFd::from_raw_fd(fd as RawFd) })
}

fn signal(pidfd: &OwnedFd, signal: libc::c_int) {
    // SAFETY: pidfd_send_signal with no siginfo.
    unsafe {
        libc::syscall(
            libc::SYS_pidfd_send_signal,
            pidfd.as_raw_fd(),
            signal,
            std::ptr::null::<libc::siginfo_t>(),
            0,
        )
    };
}
