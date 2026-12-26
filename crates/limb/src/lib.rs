//! A limb as a server on its machine ([`Host`](harness_core::limb::Host)):
//! one process per brain, machine and user, running the tool sets its
//! definition offers.
//!
//! `harness-limb` is one executable (`crates/limb-machine`) with three
//! commands for the limb, besides the builds' own:
//! - `attach [--existing] <limb>` is how the brain reaches the limb. It starts the limb if no instance holds its state
//!   (unless `--existing`: then it only reaches one that runs, as for a limb
//!   from before limbs were per machine, linked only to settle its calls),
//!   then carries the link over its own stdin and stdout until either end
//!   closes. What it prints on stderr when it fails is why ([`attach`]).
//! - `serve <limb>` is the limb itself, started by `attach` and never by
//!   hand: it holds the limb's state, listens on its socket, and runs its
//!   tool sets for whichever brain links to it ([`serve`]).
//! - `stop <limb>` ends it, and its calls, when the brain is stopped for
//!   good ([`stop`]).
//!
//! A limb's state is one directory on its host, named by its id
//! ([`State`]): the lock one instance holds while it runs, the socket it
//! listens on, its records, the log of what it printed, and a directory
//! per tool set. So the state is the limb's address and its lock at once.
//!
//! A database gets copied, to try a build on it or to restore it, and the
//! brain on the copy has the same limbs, tasks and calls, by the same ids.
//! Neither brain reaches the other's limb:
//! - A state is one brain's, the first to reach it, whose database its link
//!   `brain` names. A brain on another database has a state of its own
//!   beside that database ([`State::reach`]).
//! - What a limb names where every limb of this user can see it (its
//!   systemd units, the marks on its processes, itself to Max's Edge) has
//!   its state in it ([`State::name`]).
//!
//! An [`Instance`] holds the brain's rows for the limb, its records, which
//! it says through its [`Voice`], and its tool sets, each a [`ToolSet`]
//! opened from one of the definition's offers on its own, so one that
//! cannot open fails only itself. It runs every call with [`Calls`],
//! dispatched to the set that has its tool by name, in the order each agent
//! wrote them. What a call runs on the machine runs in a systemd scope of
//! its own ([`scope`]).
//!
//! Max: "I'm not interested in the crash. I think that that's bad code if
//! we crash." The limb crates deny `unwrap`, `expect`, `panic!` and
//! `unreachable!`; a panic in a tool set all the same fails only the call
//! or the set it was in.
//!
//! # A limb's setup
//!
//! How the brain comes to use a limb, from needing it to the limb's description, which makes it reached (`State::reached`) so that a task's first root can be made. A limb outlives the brain that started it, so after a brain's restart only the second branch of the `alt` runs.
//!
//! ```mermaid
//! ---
//! title: "What a new agent waits for: the brain reaching the limb it works on"
//! ---
//! sequenceDiagram
//!   participant brain as The brain
//!   participant attach as attach LIMB
//!   participant serve as serve LIMB, the limb
//!   participant sets as Its tool sets
//!   Note over brain: A task needs a limb that is not connected<br/>State::todo: Todo::Connect
//!   brain->>attach: Start the link, whose stdin and stdout are the brain's end<br/>harness-limb attach LIMB
//!   attach->>attach: Look for the limb's socket<br/>attach::run: State::reach, connect
//!   alt Nothing is listening
//!     attach->>serve: Start the limb in a scope of its own, if there is a user manager<br/>attach::start: serve LIMB
//!     serve->>serve: Detach below a reaper, take the lock, listen on the socket, open its records<br/>serve::run: setsid, reaper, Instance::open
//!     attach->>serve: Connect, tried every 50 ms for up to 30 s
//!   else A limb already runs, as it does after a brain restart
//!     attach->>serve: Connect
//!   end
//!   serve->>brain: The limb says Hello<br/>Hello, through attach::relay
//!   brain->>serve: A whole view, with LimbRow::Definition and a LimbRow::Workdir per directory
//!   Note over serve: That connection is now the link<br/>Instance::apply
//!   serve->>sets: Open each offer's set on its own, then hand every set the rows<br/>Instance::define, ToolSet::apply
//!   serve->>brain: The limb describes its sets, a record on the link<br/>Fact::Described
//!   sets->>brain: The workspace prepares each directory on a thread of its own, and says what it found<br/>Fact::Workdir
//!   Note over brain: State::reached is now true, and a task whose directory is Ready can be rooted
//! ```
//!
//! # Each call at most once
//!
//! A push or an email sent twice is worse than one an agent has to look into. So a call is marked on disk before it has any effect, its outcome is stored before it stops running, and the brain may send its row any number of times: after a lost link, or a crash of either end ([`Calls`]). A row that asks for a stop ends a running call, and settles one that isn't running: interrupted if it never began, else unknown. A limb shutting down or moving onto another build begins nothing, and leaves the row for the next.
//!
//! ```mermaid
//! ---
//! title: "Could a command run twice?"
//! ---
//! flowchart TB
//!   row(["The brain sends a call,<br/>and again on every new link"]) --> running{"Is it running?"}
//!   running -->|"Yes"| leave["It runs on"]
//!   running -->|"No"| settled{"Did it end, unheard<br/>by the brain?"}
//!   settled -->|"Yes"| ship["The brain is sent<br/>the outcome it had"]
//!   settled -->|"No"| marked{"Is it marked<br/>as begun?"}
//!   marked -->|"Yes: the limb was<br/>cut off running it"| unknown["Never run again: its agent<br/>is told it may have run"]
//!   marked -->|"Yes, but its tool is<br/>safe to repeat"| wait
//!   marked -->|"No"| wait["It waits for the calls<br/>its agent wrote before it"]
//!   wait --> mark["Marked as begun, on disk"] --> run["It runs"] --> log["Its outcome is stored, then sent"]
//! ```

#[macro_use]
extern crate harness_runtime;

mod attach;
mod calls;
pub mod scope;
mod serve;
mod set;
mod stop;
mod voice;

pub use calls::{Calls, Limit, Moving, Run, Tool};
pub use set::{
    Check, Kind, Open, Opening, Ran, Running, ToolSet, carries_nothing, offer, settings,
};
pub use voice::{CallRow, Carrying, Instance, Outside, Report, Rows, Voice, instant, lock, now};

use std::fmt::Display;
use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use harness_core::id::{LimbId, ValueId};
use harness_core::limb::LimbUp;

/// How long a limb runs on with no brain linked: long enough for a crashed
/// brain to be restarted by hand, so a restart never costs a limb its
/// running calls.
pub const ABSENT: Duration = Duration::from_secs(15 * 60);

/// How long its calls get to stop when the limb shuts down without being
/// told how long: no brain for [`ABSENT`], or a signal.
pub const SHUTDOWN: Duration = Duration::from_secs(5);

/// What a limb ships, in order: to the link while there is one.
pub type Out = Box<dyn Fn(LimbUp) + Send + Sync>;

/// The environment variable that tells `attach` and `stop` which brain
/// reaches the limb: its database's real path.
pub const BRAIN: &str = "HARNESS_BRAIN_DB";

/// How the limb's own commands are run.
const USAGE: &str = "usage: harness-limb attach [--existing] <limb> | serve <limb> [--carried FILE | --check FILE] | stop <limb>";

/// Run the limb's own commands, `attach [--existing] <limb>`, `stop <limb>` or
/// `serve <limb>` (with `--carried FILE` as the image a move executes, or
/// `--check FILE` to check what a move would carry), from `args` (the
/// arguments after the program's name), with the kinds of tool set `sets`
/// it can open.
pub fn main(args: &[&str], sets: &'static [Kind]) -> ExitCode {
    let ran = match args {
        ["attach", limb] => parse(limb).and_then(|l| attach::run(l, true)),
        ["attach", "--existing", limb] => parse(limb).and_then(|l| attach::run(l, false)),
        ["stop", limb] => parse(limb).and_then(stop::run),
        ["serve", "--help"] => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        ["serve", limb] => parse(limb).and_then(|l| serve::run(l, sets, None)),
        ["serve", limb, "--carried", file] => {
            parse(limb).and_then(|l| serve::run(l, sets, Some(Path::new(file))))
        }
        ["serve", limb, "--check", file] => {
            parse(limb).and_then(|_| serve::check(sets, Path::new(file)))
        }
        _ => Err(USAGE.into()),
    };
    match ran {
        Ok(code) => code,
        // What `attach` says is the limb's own last words, or its own.
        Err(e) if args.first() == Some(&"attach") => {
            errln!("{e}");
            ExitCode::FAILURE
        }
        Err(e) => {
            errln!("harness-limb: {e}");
            ExitCode::FAILURE
        }
    }
}

fn parse(limb: &str) -> Result<LimbId, String> {
    limb.parse().map_err(|e| format!("the limb {limb}: {e:?}"))
}

/// `$XDG_STATE_HOME`.
fn base() -> io::Result<PathBuf> {
    match std::env::var_os("XDG_STATE_HOME") {
        Some(dir) if !dir.is_empty() => Ok(PathBuf::from(dir)),
        _ => {
            let home = std::env::var_os("HOME").ok_or_else(|| io::Error::other("no $HOME"))?;
            Ok(PathBuf::from(home).join(".local/state"))
        }
    }
}

/// What stands in its place for the limbs of the brain whose database is
/// `brain`, where another brain's have it.
fn beside(brain: &Path) -> PathBuf {
    let mut home = brain.as_os_str().to_owned();
    home.push("-state");
    home.into()
}

fn dir(base: &Path, limb: LimbId) -> PathBuf {
    base.join("harness/limbs").join(limb.to_string())
}

/// One limb's state on its host: `$XDG_STATE_HOME/harness/limbs/<limb>`.
pub struct State {
    dir: PathBuf,
    /// The `$XDG_STATE_HOME` it is in, if not this process's.
    home: Option<PathBuf>,
}

impl State {
    /// Make the limb's state, and work in it: its socket is named relative
    /// to it, since a socket's path is limited to 107 bytes and the state's
    /// is not.
    pub fn enter(limb: LimbId) -> io::Result<State> {
        State::within(&base()?, limb)
    }

    /// Where a limb of the brain whose database is `brain` keeps its state on
    /// this machine, if it has any: [`State::reach`], making and claiming
    /// nothing.
    pub fn of(limb: LimbId, brain: &Path) -> io::Result<State> {
        let mut dir = dir(&base()?, limb);
        if std::fs::read_link(dir.join("brain")).is_ok_and(|claim| claim != brain) {
            dir = self::dir(&beside(brain), limb);
        }
        Ok(State { dir, home: None })
    }

    /// [`State::enter`] it as the brain that [`BRAIN`] names: if another
    /// brain's limb has that state, in one beside the brain's database.
    pub fn reach(limb: LimbId) -> io::Result<State> {
        let state = State::enter(limb)?;
        let Some(brain) = std::env::var_os(BRAIN) else {
            return Ok(state);
        };
        let claim = state.dir.join("brain");
        let failed = |e: io::Error| io::Error::new(e.kind(), format!("{}: {e}", claim.display()));
        match std::os::unix::fs::symlink(&brain, &claim) {
            Ok(()) => return Ok(state),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(failed(e)),
        }
        if std::fs::read_link(&claim).map_err(failed)? == Path::new(&brain) {
            return Ok(state);
        }
        let home = beside(Path::new(&brain));
        let mut state = State::within(&home, limb)?;
        state.home = Some(home);
        Ok(state)
    }

    fn within(base: &Path, limb: LimbId) -> io::Result<State> {
        let dir = dir(base, limb);
        std::fs::create_dir_all(&dir)
            .and_then(|()| std::env::set_current_dir(&dir))
            .and_then(|()| dir.canonicalize())
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", dir.display())))
            .map(|dir| State { dir, home: None })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// `id` as this limb names it where every limb of this user can see it:
    /// `<id>_<its state's digest>`.
    pub fn name(&self, id: impl Display) -> String {
        name(&self.dir, id)
    }

    /// Its socket, relative to the state, which is the working directory.
    pub fn socket(&self) -> &'static Path {
        Path::new("sock")
    }

    /// What the limb printed, every instance of it.
    pub fn log(&self) -> PathBuf {
        self.dir.join("log")
    }

    /// What a limb moving onto another build carries into its new image
    /// ([`harness_core::limb::Carried`]).
    pub fn carried(&self) -> PathBuf {
        self.dir.join("carried.json")
    }

    /// Its records: the replica its state is.
    pub fn records(&self) -> PathBuf {
        self.dir.join("limb.sqlite")
    }

    /// The lock one instance holds while it runs, if no instance holds it.
    pub fn lock(&self) -> io::Result<Option<File>> {
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.dir.join("lock"))?;
        // SAFETY: flock on a descriptor this function owns.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            return Ok(Some(file));
        }
        match io::Error::last_os_error() {
            e if e.kind() == io::ErrorKind::WouldBlock => Ok(None),
            e => Err(e),
        }
    }

    /// Whether an instance is running: it holds the lock.
    pub fn running(&self) -> bool {
        matches!(self.lock(), Ok(None))
    }

    /// The last thing printed after byte `from` of the log: why an instance
    /// that ended did.
    pub fn last_words(&self, from: u64) -> String {
        let text = std::fs::read(self.log()).unwrap_or_default();
        let from = usize::try_from(from).unwrap_or(usize::MAX);
        let text = String::from_utf8_lossy(text.get(from..).unwrap_or_default());
        match text.lines().rev().find(|l| !l.trim().is_empty()) {
            Some(line) => line.trim().to_string(),
            None => format!("it ended saying nothing; see {}", self.log().display()),
        }
    }
}

/// [`State::name`], of the limb whose state is `dir`.
fn name(dir: &Path, id: impl Display) -> String {
    let state = ValueId::of(dir.as_os_str().as_encoded_bytes()).to_string();
    format!("{id}_{state:.8}")
}

/// What a panic said, for a call or a set that it failed.
pub fn panicked(payload: &(dyn std::any::Any + Send)) -> String {
    match payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
    {
        Some(message) => format!("it panicked: {message}"),
        None => "it panicked".into(),
    }
}

/// Run `f`, a panic in it becoming an error that says so.
pub fn guard<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).map_err(|p| panicked(&*p))
}
