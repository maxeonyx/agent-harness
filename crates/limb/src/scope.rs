//! Running a process in a systemd scope of its own, so what it and
//! everything it starts use counts as theirs, not the limb's, and stops
//! with them.
//!
//! Max (29 Oct): the limb "could create a scope for an agent who has bash
//! callability. And then that agent gets a scope per agent." Each command
//! is `harness-call-<call>.scope` in its agent's `harness-<task>.slice`, a
//! browser the limb launches is a scope of its own, and the limb itself is
//! `harness-limb-<limb>.scope`, each id as the limb names it
//! ([`crate::State::name`]), so it stays a few MiB in `systemd-cgtop`
//! however much its agents run. A scope given no slice is made in the slice
//! this process runs in, so whatever caps a brain (a long run's slice)
//! caps its limb and the browsers the limb launches.
//!
//! An agent's slice ends with the last scope in it ([`end_unused`]), so
//! the user manager holds those in use, not one for every agent there was.
//! Its `daemon-reload`, while it answers nobody and no command can start,
//! took 21 s with 2,900 of them, and takes under one with a few.
//!
//! `systemd-run --scope` makes the scope and then becomes the process, so
//! the process is still the limb's child, with the limb's descriptors.
//! Whether it got that far is told on a pipe of its own: a shell between
//! them says so on it before it runs the program with the real output.
//! Where `systemd-run` fails (no user manager, a unit of that name already
//! running), the program runs without a scope, and the caller says so.

use std::ffi::{OsStr, OsString};
use std::io::{self, PipeReader, Read};
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::Instant;

use harness_runtime::{Cancel, inside};

/// What the shell between `systemd-run` and the program says once the
/// scope is made.
const STARTED: &str = "harness-scope-started";

/// The shell between them: it says the scope is made, then runs the
/// program (`"$@"`) with the output the caller gave, on descriptor 3.
const WRAPPER: &str = "printf '%s\\n' harness-scope-started >&2; exec \"$@\" >&3 2>&3 3>&-";

/// A systemd scope to run a process in.
pub struct Scope {
    /// Its unit's name, without `.scope`.
    pub unit: String,
    /// The slice it is in, with `.slice`; [`own_slice`] when none.
    pub slice: Option<String>,
    /// What `systemctl` and `systemd-cgtop` show it as.
    pub description: String,
}

/// The slice this process runs in under the user manager, with `.slice`,
/// as its cgroup has it; none outside the user manager's tree.
pub fn own_slice() -> Option<String> {
    let (_, under) = own_cgroup()?;
    under
        .rsplit('/')
        .find(|part| part.ends_with(".slice"))
        .map(str::to_string)
}

/// The directory the cgroups of the user manager's units are in; none
/// where this process runs outside its tree.
pub fn units() -> Option<PathBuf> {
    let (manager, _) = own_cgroup()?;
    Some(PathBuf::from(format!("/sys/fs/cgroup{manager}")))
}

/// This process's cgroup: the user manager's, and the path under it.
fn own_cgroup() -> Option<(String, String)> {
    let cgroup = std::fs::read_to_string("/proc/self/cgroup").ok()?;
    let path = cgroup.lines().find_map(|line| line.strip_prefix("0::"))?;
    let (manager, under) = path
        .split_once(".service/")
        .filter(|(manager, _)| manager.contains("/user@"))?;
    Some((format!("{manager}.service"), under.to_string()))
}

/// Whether a systemd user manager runs this user's units.
pub fn user_manager() -> bool {
    std::env::var_os("XDG_RUNTIME_DIR")
        .is_some_and(|dir| Path::new(&dir).join("systemd/private").exists())
}

/// Have each agent's slice end once nothing is in it, for the user
/// manager's lifetime. Nothing where systemd is older than 258: there, a
/// scope started as its slice ends would be refused.
pub fn end_unused() -> io::Result<()> {
    let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR").filter(|_| replaces()) else {
        return Ok(());
    };
    // systemd reads it for every unit named `harness-*.slice`.
    let dir = Path::new(&runtime).join("systemd/user/harness-.slice.d");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("unused.conf"), "[Unit]\nStopWhenUnneeded=yes\n")
}

/// Whether `systemd-run` can start a scope in a slice that is about to
/// end, by replacing the slice's stop (systemd 258).
fn replaces() -> bool {
    static REPLACES: OnceLock<bool> = OnceLock::new();
    *REPLACES.get_or_init(|| {
        let asked = Command::new("systemd-run").arg("--job-mode=help").output();
        asked.is_ok_and(|said| said.status.success())
    })
}

/// A command to spawn, and how to know whether it is in its scope.
pub struct Spawn {
    pub command: Command,
    /// Why it runs without the scope it was given, if it does from the
    /// start.
    without: Option<String>,
    /// The pipe the shell says the scope is made on, while the scope is
    /// still to be confirmed.
    told: Option<PipeReader>,
    /// The output, kept open until the command has spawned.
    _out: Option<OwnedFd>,
}

/// `program args` as a command, its stdout and stderr both `out` (or
/// nothing), and its stdin nothing: in `scope` if it is given and there is
/// a user manager, otherwise as it is. The caller sets the rest (its
/// directory, its environment), spawns [`Spawn::command`], then asks
/// [`Spawn::scoped`] whether it is in its scope.
pub fn command(
    program: &OsStr,
    args: &[OsString],
    scope: Option<&Scope>,
    out: Option<OwnedFd>,
) -> io::Result<Spawn> {
    let without = match scope {
        Some(_) if !user_manager() => Some("there is no systemd user manager".to_string()),
        _ => None,
    };
    let Some(scope) = scope.filter(|_| without.is_none()) else {
        let mut command = Command::new(program);
        command.args(args).stdin(Stdio::null());
        match &out {
            Some(out) => command.stdout(out.try_clone()?).stderr(out.try_clone()?),
            None => command.stdout(Stdio::null()).stderr(Stdio::null()),
        };
        return Ok(Spawn {
            command,
            without,
            told: None,
            _out: out,
        });
    };
    let (told, tell) = io::pipe()?;
    let mut command = Command::new("systemd-run");
    command
        .args(["--user", "--scope", "--quiet", "--collect"])
        // Its arguments are the program's, as given, not `$VAR`s for it to expand.
        .arg("--expand-environment=no")
        .arg(format!("--unit={}", scope.unit))
        .arg(format!("--description={}", scope.description));
    if let Some(slice) = scope.slice.clone().or_else(own_slice) {
        command.arg(format!("--slice={slice}"));
    }
    if replaces() {
        command.arg("--job-mode=replace");
    }
    command
        .args(["--", "sh", "-c", WRAPPER, "sh"])
        .arg(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(tell.try_clone()?)
        .stderr(tell);
    let out_fd: Option<RawFd> = out.as_ref().map(AsRawFd::as_raw_fd);
    // SAFETY: between fork and exec, only dup2, fcntl and open, which are
    // async-signal-safe, on descriptors this process holds open.
    unsafe {
        command.pre_exec(move || {
            let fd = match out_fd {
                Some(fd) => fd,
                None => {
                    let null = libc::open(c"/dev/null".as_ptr(), libc::O_WRONLY);
                    if null < 0 {
                        return Err(io::Error::last_os_error());
                    }
                    null
                }
            };
            let done = if fd == 3 {
                libc::fcntl(3, libc::F_SETFD, 0)
            } else {
                libc::dup2(fd, 3)
            };
            if done < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    Ok(Spawn {
        command,
        without: None,
        told: Some(told),
        _out: out,
    })
}

/// Where a spawned command runs.
pub enum Scoped {
    /// In its scope, or it was given none.
    In,
    /// Without its scope, and why: it runs all the same.
    Without(String),
    /// `systemd-run` ended without running anything, saying this.
    Failed(String),
}

impl Spawn {
    /// Once spawned: where it runs.
    pub fn scoped(self) -> Scoped {
        let Spawn {
            command,
            without,
            told,
            _out,
        } = self;
        // The command holds the pipe's write ends: the pipe ends only once
        // they are closed here and in the process.
        drop(command);
        let Some(mut told) = told else {
            return without.map_or(Scoped::In, Scoped::Without);
        };
        let mut said = String::new();
        if let Err(e) = told.read_to_string(&mut said) {
            return Scoped::Failed(format!("reading what systemd-run said: {e}"));
        }
        match said.lines().any(|l| l == STARTED) {
            true => Scoped::In,
            false if said.trim().is_empty() => {
                Scoped::Failed("systemd-run ended saying nothing".into())
            }
            false => Scoped::Failed(said.trim().to_string()),
        }
    }
}

/// Kill whatever is still in the scope `unit` (without `.scope`): what a
/// command started that left its process group and cleared its environment,
/// and so escaped the limb's own ending of it. The scope ends with the last
/// process in it, which is podman's where the command started a container.
pub fn kill(unit: &str) {
    kill_in(&format!("{unit}.scope"));
}

/// Kill whatever is in the cgroup `name`.
pub fn kill_in(name: &str) {
    if let Ok(mut waiter) = Cancel::new().waiter() {
        let now = Instant::now();
        let _ = harness_runtime::end(&mut waiter, now, None, || inside(name), || None);
    }
}

/// [`kill`] it, and wait until its name is free.
pub fn end(unit: &str) {
    kill(unit);
    if !user_manager() {
        return;
    }
    let _ = systemctl(&["stop", &format!("{unit}.scope")]);
}

/// Have the user manager do `args`, or say why it did not.
pub fn systemctl(args: &[&str]) -> io::Result<()> {
    let ran = Command::new("systemctl")
        .arg("--user")
        .args(args)
        .stdin(Stdio::null())
        .output()?;
    match ran.status.success() {
        true => Ok(()),
        false => Err(io::Error::other(
            String::from_utf8_lossy(&ran.stderr).trim().to_string(),
        )),
    }
}
