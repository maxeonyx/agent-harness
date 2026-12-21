//! Relaunching a brain's service onto a target build: the procedure the
//! `relaunch` tool and the command line share.
//!
//! A brain runs as the durable systemd user unit `harness-NAME.service`
//! (see [`start`]), from a build in the store `dev/build` keeps:
//! `$XDG_DATA_HOME/agent-harness/builds/COMMIT/`, its executables and
//! `roles/`, read-only and never overwritten. What the unit runs is read
//! off its process: its command line names the build's directory, the
//! database (`--db`), the port and its flags, and a relaunch starts the
//! same command line in another build's directory, or the one it is asked
//! for ([`Asked::args`]). The new build's gate on a copy runs with that
//! command line's flags, so a build is never started with one it does not
//! know, and the unit's restarts run it once the new build has opened:
//! until then, and after going back, they run the build before's.
//! `NAME/build` beside the database links to the build a restart or a
//! reboot runs: the last one to open the database. `NAME/previous` links
//! to the one it took over from: the target `previous`, which runs with
//! the running brain's flags unless asked for others, as any target does.
//!
//! A target is `main`, `previous` or a commit ([`target`]), resolved in
//! the machine's builder clone after fetching every branch, unless the
//! target is a hash already stored that the clone has ([`source`]),
//! and its build is taken from the store, which takes CI's artifact or
//! builds it in the builder clone ([`build`], the `dev/build` this build
//! was made with). A commit is
//! taken when it contains all of `main` (so an unmerged commit can be
//! relaunched once it is pushed), when it is on `main` and descends from
//! the running build (so a follower can stop short of `main`'s newest
//! commit), or when it is the build before, to go back ([`allowed`]).
//! Nothing merged is undone, except by going back on purpose.
//!
//! The relaunch from the running build A onto a new build B
//! ([`relaunch`]), each stage judged by A's code and by what any build
//! shows, never by B's records:
//!
//! ```mermaid
//! flowchart TD
//!   R["Rehearsal, beside A, which serves on:<br/>B --check on a copy (gate: lines),<br/>its page, served read-only, opened in headless Chrome<br/>at its map and each live chat: no exception,<br/>page error or control without a name;<br/>sign-in read alike by A and B;<br/>two scratch brains of B, through A's limb and B's own:<br/>spawn, a bash token, a copy A checks;<br/>A's limb moving onto B's in place<br/>while a bash runs on it;<br/>A folds what they wrote (readback)"]
//!   R -->|"a pathway fails, or one-way without one_way"| Refused["Refused: A never stopped"]
//!   R --> T["Takeover: A drains and stops writing;<br/>B starts with --candidate as A's child, on A's listener;<br/>A serves read-only until B has opened, then exits<br/>once its dictations end (a build before handovers:<br/>A stops, then B starts)"]
//!   T -->|"B's process ends; or A has not started B 330 s after the signal,<br/>or B has not opened 10 min after it started (killed)"| Failed["Failed: the unit restarts the link, A,<br/>on the bytes A left"]
//!   T -->|"the link names B"| W["Opened: watched for 3 min"]
//!   W -->|"B's process ends"| Back["Went back: the link is A again,<br/>and A starts, skipping and logging<br/>what it cannot read"]
//!   W -->|"B outlives the window"| Opened["Opened"]
//! ```
//!
//! A rehearsal pathway the new build predates, by its `--help`, is skipped
//! and said so, so that going back to an older build is never refused for
//! what it never had.
//!
//! A relaunch is two-way when A folds everything B's scratch brains wrote:
//! going back is then lossless. Otherwise it is one-way, and refused unless
//! asked for ([`Asked::one_way`]): a way back after it skips what A cannot
//! read and may run a call a second time. The way back is never refused.
//! Max (31 Oct): "Sending two is better than bricking."

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::os::fd::AsRawFd;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use harness_core::build::{BuildId, Pathway, Start, Through};
use harness_core::id::CallId;
use harness_core::schema;
use harness_provider::Login;
use harness_store::Store;
use harness_substrate::Open;
use serde_json::json;

/// How long a candidate gets to open the live database, from its start,
/// before it is killed: it folds every record (40 to 390 s on the work
/// brain under load, Dec 2026, until a candidate folds only what changed),
/// its gate's pathways take a few seconds, and it retries provider trouble
/// for a minute.
const OPENING: Duration = Duration::from_secs(10 * 60);
/// How long a handing-over brain gets, from the signal, to drain and start
/// the candidate: its requests in flight get 300 s
/// (`harness_program::policy::DRAIN`) and are then cut, its loop ends 2 s
/// after that at most, and the rest is margin for a loaded machine. So Max's
/// agents wait at most this plus [`OPENING`] before either build serves
/// them, and then the build before's restart.
const DRAINING: Duration = Duration::from_secs(330);
/// How long an opened build is watched, so that its process ending goes
/// back to the build before.
const WINDOW: Duration = Duration::from_secs(3 * 60);
/// How long a scratch brain gets to serve, and then to make its round trip.
const ROUND_TRIP: Duration = Duration::from_secs(90);
/// How long the rehearsal's page gets to open the live chats, most
/// recently active first; the rest are left unopened, and it says how many.
/// At about a second a chat it opens a few hundred, and keeps the stage well
/// inside the 600 s past which `dev/follow` wakes the loop's holder.
const PAGE: Duration = Duration::from_secs(3 * 60);
/// The most of what is wrong with a page that a refusal lists.
const LISTED: usize = 20;
/// How long Max has made no input on the page, and dictated nothing,
/// before a ready build takes over: 10 minutes while the takeover folds the
/// whole database (up to 390 s on the work brain), 2 once a standby has
/// folded it beforehand (docs/dev-loop.md 3.5).
const PAUSE: Duration = Duration::from_secs(10 * 60);
/// How long a ready build waits for that pause. After it, it takes the
/// first [`BREATH`] with no input and no dictation open, so a busy Max
/// delays a deploy but never blocks it.
const PATIENCE: Duration = Duration::from_secs(60 * 60);
const BREATH: Duration = Duration::from_secs(30);
/// How often a waiting relaunch asks the running brain's face about Max's
/// input, so his click to switch now takes about this long.
const ASK: Duration = Duration::from_secs(1);
/// How long the running brain's face may not answer before a waiting
/// relaunch switches without knowing Max's input.
const UNANSWERED: Duration = Duration::from_secs(30);
/// The room a rehearsal needs on the disk beyond a copy of the database:
/// its scratch brains, the checking brain's log, and a margin.
const MARGIN: u64 = 1 << 30;
/// The room a build in the store needs, with a margin.
const BUILD_ROOM: u64 = 2 << 30;
/// How often a stage looks at the unit.
const EVERY: Duration = Duration::from_millis(500);

/// Where builds and brains live: `$XDG_DATA_HOME/agent-harness`.
pub fn home() -> PathBuf {
    match std::env::var_os("XDG_DATA_HOME") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"),
    }
    .join("agent-harness")
}

/// A brain's service as it runs now.
#[derive(Clone, Debug)]
pub struct Running {
    pub unit: String,
    /// Its command line, the executable first, as an installed start: with
    /// no [`Start::FLAG`].
    argv: Vec<String>,
    /// The installed build it runs from.
    pub build: PathBuf,
    pub commit: String,
    db: PathBuf,
    pid: u32,
    /// Whether it hands over ([`Start::HANDOVER`]): its build says so in
    /// its `--help`, and its unit gave it a socket to say who its main
    /// process is.
    hands_over: bool,
}

impl Running {
    pub fn of(unit: &str) -> Result<Running, String> {
        let pid = main_pid(unit)?.ok_or_else(|| format!("{unit} is not running"))?;
        let cmdline = std::fs::read(format!("/proc/{pid}/cmdline"))
            .map_err(|e| format!("{unit}'s process {pid}: {e}"))?;
        let argv: Vec<String> = cmdline
            .split(|b| *b == 0)
            .filter(|a| !a.is_empty())
            .map(|a| String::from_utf8_lossy(a).into_owned())
            .filter(|a| a != Start::FLAG)
            .collect();
        let exe = std::fs::read_link(format!("/proc/{pid}/exe"))
            .map_err(|e| format!("{unit}'s process {pid}: {e}"))?;
        let build = exe
            .parent()
            .and_then(Path::parent)
            .filter(|b| b.parent() == Some(&home().join("builds")))
            .ok_or_else(|| format!("{unit} runs {}, not an installed build", exe.display()))?
            .to_path_buf();
        let commit = name(&build);
        let db = flag(&argv, "--db")
            .map(PathBuf::from)
            .ok_or_else(|| format!("{unit}'s command line names no --db"))?;
        // Started by the unit file, it names its build through the link.
        let link = db.with_file_name("build");
        let argv = argv
            .iter()
            .map(|a| rebase(a, &link.to_string_lossy(), &build.to_string_lossy()))
            .collect();
        let notifies = std::fs::read(format!("/proc/{pid}/environ")).is_ok_and(|env| {
            env.split(|b| *b == 0)
                .any(|v| v.starts_with(b"NOTIFY_SOCKET="))
        });
        let hands_over = notifies
            && run(Command::new(build.join("bin/harness-brain")).arg("--help"))
                .is_ok_and(|help| help.contains("SIGUSR2"));
        Ok(Running {
            unit: unit.into(),
            argv,
            build,
            commit,
            db,
            pid,
            hands_over,
        })
    }

    /// `build`'s brain with `args`, or with this one's flags: a path under
    /// this build's directory or the `build` link names `build`'s. It
    /// keeps this brain's database.
    fn command(&self, args: Option<&[String]>, build: &Path) -> Result<Vec<String>, String> {
        let args = args.unwrap_or(self.argv.get(1..).unwrap_or_default());
        let link = self.data().join("build");
        let new = build.to_string_lossy();
        let argv: Vec<String> = std::iter::once(build.join("bin/harness-brain"))
            .map(|exe| exe.to_string_lossy().into_owned())
            .chain(args.iter().map(|a| {
                let a = rebase(a, &link.to_string_lossy(), &new);
                rebase(&a, &self.build.to_string_lossy(), &new)
            }))
            .collect();
        match flag(&argv, "--db") {
            Some(db) if Path::new(db) == self.db => Ok(argv),
            db => Err(format!(
                "the command line names --db {}, but {} runs on {}: a relaunch keeps the database",
                db.unwrap_or("nothing"),
                self.unit,
                self.db.display()
            )),
        }
    }

    fn data(&self) -> PathBuf {
        self.db.parent().unwrap_or(Path::new("/")).to_path_buf()
    }
}

/// What a relaunch call asks.
#[derive(Clone, Debug)]
pub struct Asked {
    /// `main`, `previous` or a commit ([`target`]).
    pub target: String,
    /// Go ahead with a one-way relaunch: one the running build could not
    /// go back from without skipping what the new one writes.
    pub one_way: bool,
    /// The new build's command line after its executable, `--db` the
    /// running brain's, a path under `NAME/build` naming the new build;
    /// or the running brain's.
    pub args: Option<Vec<String>>,
    /// Take over as soon as the build is ready, rather than waiting for
    /// Max's pause ([`pause`]): for going back, and for testing relaunch.
    pub now: bool,
}

/// How a relaunch ended: the stage it reached, in words.
#[derive(Debug)]
pub enum Ended {
    /// This machine can't rehearse a build now, before anything was built
    /// or copied, with the fix: nothing changed, and the build is not
    /// judged.
    Held(String),
    /// Refused before the running build was stopped, for what the build
    /// did in its rehearsal (its gate on the copy failed, its page is bad,
    /// what it wrote does not read back) or what was asked: nothing
    /// changed.
    Refused(String),
    /// This machine couldn't finish checking the build, which is not
    /// judged: nothing changed, and trying again later may pass.
    Unchecked(String),
    /// The candidate did not open on the live database, and wrote nothing:
    /// the unit runs the build before again, on the bytes it left.
    Failed(String),
    /// The new build opened and outlived the window.
    Opened(String),
    /// The new build opened, then its process ended within the window, so
    /// the build before runs again.
    WentBack(String),
}

impl Ended {
    /// The stage, as the call's result begins: the face's view of the
    /// relaunch reads these words (`face-web`'s `view.rs`).
    pub fn stage(&self) -> &'static str {
        match self {
            Ended::Held(_) => "held",
            Ended::Refused(_) => "refused at rehearsal",
            Ended::Unchecked(_) => "not checked",
            Ended::Failed(_) => "failed its gate",
            Ended::Opened(_) => "opened",
            Ended::WentBack(_) => "went back",
        }
    }

    pub fn words(&self) -> &str {
        match self {
            Ended::Held(w)
            | Ended::Refused(w)
            | Ended::Unchecked(w)
            | Ended::Failed(w)
            | Ended::Opened(w)
            | Ended::WentBack(w) => w,
        }
    }
}

/// Relaunch `unit` onto the build `asked` targets, for the call `by` if
/// one asked: rehearse it beside the running build, then start it as a
/// candidate on the live database, then watch it for a window and go back
/// if its process ends. Returns once, after the window or at the stage
/// that ended it.
pub fn relaunch(unit: &str, asked: &Asked, by: Option<CallId>, say: &dyn Fn(&str)) -> Ended {
    let (_lock, old, next, one_way) = match prepare(unit, asked, say) {
        Ok(prepared) => prepared,
        Err(stopped) => return stopped.ended(unit),
    };
    let build = build_of(&next);
    let commit = name(&build);
    if !asked.now {
        pause(&old, &commit, say);
    }
    let since = SystemTime::now();
    let link = old.data().join("build");
    let before = std::fs::symlink_metadata(&link).ok().map(|m| m.ino());
    let mut candidate = next.clone();
    candidate.push(Start::FLAG.into());
    let opened = if old.hands_over {
        say(&format!(
            "handing {unit} over from {} to {commit}: its requests in flight drain, then \
             {commit} gates on its listener, and the face serves throughout",
            old.commit
        ));
        hand_over(unit, &old, &build, before, &candidate, by, say)
    } else {
        say(&format!(
            "stopping {unit} on {}: its requests in flight drain first",
            old.commit
        ));
        if let Err(why) = stop(unit) {
            return Ended::Failed(format!("{unit} would not stop: {why}"));
        }
        say(&format!("starting {commit} on {unit} as a candidate"));
        if let Err(why) = start(unit, &old.argv, &candidate, by) {
            let again = match start(unit, &old.argv, &old.argv, by) {
                Ok(()) => format!("{unit} runs {} again", old.commit),
                Err(e) => format!("nor would {} start again: {e}", old.commit),
            };
            return Ended::Failed(format!("{commit} would not start ({why}); {again}."));
        }
        open(unit, &old, &build, before, since)
    };
    let pid = match opened {
        Ok(pid) => pid,
        Err(why) => {
            return Ended::Failed(format!(
                "{commit} did not open: {why}\n{}",
                restarted(unit, &old)
            ));
        }
    };
    // Restarts run the new build's command line from now on.
    let unwritten = unit_file(unit, &next)
        .and_then(|()| systemctl(&["daemon-reload"]).map(|_| ()))
        .err()
        .map(|why| {
            format!(
                " But {unit}'s file still names {}'s command line, so a restart runs {commit} \
                 with that: {why}",
                old.commit
            )
        })
        .unwrap_or_default();
    say(&format!(
        "{commit} opened; watching it for {}s",
        WINDOW.as_secs()
    ));
    if let Some(why) = died(unit, pid, since) {
        say(&format!("{commit} {why}; going back to {}", old.commit));
        return Ended::WentBack(format!(
            "{commit} opened, then {why}.\n{}",
            back(unit, &old, by)
        ));
    }
    Ended::Opened(format!(
        "{unit} runs {commit}, which took over from {} and ran for {}s after opening; every \
         session carries on, on it.{one_way}{unwritten}",
        old.commit,
        WINDOW.as_secs()
    ))
}

/// The installed build a brain's command line runs.
fn build_of(argv: &[String]) -> PathBuf {
    Path::new(&argv[0])
        .parent()
        .and_then(Path::parent)
        .unwrap_or(Path::new("/"))
        .to_path_buf()
}

/// Why a relaunch stopped before the running brain was touched, as the
/// stage it ends at: by default a refusal of the build or of what was
/// asked.
enum Stopped {
    Held(String),
    Refused(String),
    Unchecked(String),
}

impl From<String> for Stopped {
    fn from(why: String) -> Stopped {
        Stopped::Refused(why)
    }
}

impl Stopped {
    fn ended(self, unit: &str) -> Ended {
        let unchanged = format!("\nNothing changed: {unit} was never stopped.");
        match self {
            Stopped::Held(why) => Ended::Held(why + &unchanged),
            Stopped::Refused(why) => Ended::Refused(why + &unchanged),
            Stopped::Unchecked(why) => Ended::Unchecked(why + &unchanged),
        }
    }
}

/// Everything before the running brain is stopped: the refusals, the
/// preflight, the build and the rehearsal. The lock held until the
/// relaunch ends, the running brain, the new build's command line, and
/// what the result says of a one-way relaunch it was asked to make.
fn prepare(
    unit: &str,
    asked: &Asked,
    say: &dyn Fn(&str),
) -> Result<(File, Running, Vec<String>, String), Stopped> {
    let old = Running::of(unit)?;
    let lock = lock(&old.data().join("relaunch.lock"))?
        .ok_or_else(|| format!("a relaunch of {unit} is under way; wait for it to end"))?;
    let login = flag(asked.args.as_deref().unwrap_or(&old.argv), "--login");
    preflight(&old, login, say).map_err(Stopped::Held)?;
    let build = target(&old, &asked.target, say)?;
    let next = old.command(asked.args.as_deref(), &build)?;
    let commit = name(&build);
    let help = run(Command::new(build.join("bin/harness-brain")).arg("--help"))?;
    if !help.contains(Start::FLAG) {
        return Err(format!(
            "{commit}'s harness-brain does not know `{}`, so it would open with no gate",
            Start::FLAG
        )
        .into());
    }
    let skipped = rehearse(&next, &help, &old, say)?;
    let one_way = match skipped.split_first() {
        None => String::new(),
        Some((first, rest)) => {
            let unread = match rest.len() {
                0 => format!("the record at {first}"),
                more => format!("the record at {first}, and {more} more"),
            };
            if !asked.one_way {
                return Err(Stopped::Refused(format!(
                    "this relaunch would be one-way: {} could not read what {commit} wrote in the \
                     rehearsal ({unread}), so going back after {commit} opens would skip those \
                     records and may run a call a second time. That is risky: don't deploy it. Go \
                     back to the design and make the change one {} can read back. Only if one-way \
                     cannot be avoided, call `relaunch` again with `one_way: true`",
                    old.commit, old.commit
                )));
            }
            format!(
                " It is one-way, as asked: {} could not read what {commit} wrote in the \
                 rehearsal ({unread}), so a way back would skip such records and may run a call \
                 a second time.",
                old.commit
            )
        }
    };
    Ok((lock, old, next, one_way))
}

/// What this machine needs to rehearse a build and judge it, checked before
/// anything is built or copied: the headless shell its page opens in, room
/// on the disk for a copy of the database and a build, and, signed in to
/// the login at `login` (the shared one if `None`), a provider that
/// answers. Why not, with the fix.
fn preflight(old: &Running, login: Option<&str>, say: &dyn Fn(&str)) -> Result<(), String> {
    harness_limb_browser::Page::shell()?;
    room(old)?;
    let asked = answers(login)?;
    say(&format!(
        "preflight: the headless shell is installed, the disk has room, and {asked}"
    ));
    Ok(())
}

/// Room on the disk for a rehearsal of `old`'s next build: a copy of its
/// database and [`MARGIN`] beside it, and [`BUILD_ROOM`] in the build store.
fn room(old: &Running) -> Result<(), String> {
    let db = std::fs::metadata(&old.db)
        .map_err(|e| format!("{}: {e}", old.db.display()))?
        .len();
    let (data, store) = (old.data(), home());
    let device = |dir: &Path| {
        std::fs::metadata(dir)
            .map(|m| m.dev())
            .map_err(|e| format!("{}: {e}", dir.display()))
    };
    let needs = match device(&data)? == device(&store)? {
        true => vec![(data, db + MARGIN + BUILD_ROOM)],
        false => vec![(data, db + MARGIN), (store, BUILD_ROOM)],
    };
    for (dir, need) in needs {
        let free = free(&dir)?;
        if free < need {
            return Err(format!(
                "the disk holding {} has {} free, and a rehearsal needs {}: a copy of the \
                 database ({}), a build, and a margin. Free some space on it: the build store \
                 prunes itself, so look at what else fills it (`df -h {}`)",
                dir.display(),
                gib(free),
                gib(need),
                gib(db),
                dir.display()
            ));
        }
    }
    Ok(())
}

/// The bytes free to this user on the disk holding `dir`.
fn free(dir: &Path) -> Result<u64, String> {
    let path = std::ffi::CString::new(dir.as_os_str().as_encoded_bytes())
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    // SAFETY: statvfs writes only into the struct it is given, which is
    // plain integers, so zeroed is a valid value of it.
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: a NUL-terminated path and a struct this function owns.
    if unsafe { libc::statvfs(path.as_ptr(), &mut stat) } != 0 {
        return Err(format!(
            "{}: {}",
            dir.display(),
            std::io::Error::last_os_error()
        ));
    }
    Ok(u64::from(stat.f_bavail).saturating_mul(u64::from(stat.f_frsize)))
}

fn gib(bytes: u64) -> String {
    format!("{:.1} GiB", bytes as f64 / f64::from(1u32 << 30))
}

/// Whether the provider answers a token count on the login at `login`
/// (the shared one if `None`), tried three times 5 s apart: what was asked,
/// or why it doesn't, with the fix. Signed out, it is not asked, as the
/// gate asks it nothing.
fn answers(login: Option<&str>) -> Result<&'static str, String> {
    let login = match login {
        Some(db) => Ok(Login::at(PathBuf::from(db))),
        None => Login::shared(std::env::var_os("XDG_DATA_HOME"), std::env::var_os("HOME")),
    }
    .map_err(|e| format!("the login: {e}"))?;
    if !login.signed_in().map_err(|e| format!("the login: {e}"))? {
        return Ok("the login is signed out, so the provider was not asked");
    }
    let client = harness_provider::Client::new(login).map_err(|e| format!("TLS: {e}"))?;
    let cancel = harness_runtime::Cancel::new();
    let mut tries = 0;
    loop {
        match client.answers(&cancel) {
            Ok(()) => return Ok("the provider answers a token count"),
            Err(_) if tries < 2 => {
                tries += 1;
                thread::sleep(Duration::from_secs(5));
            }
            Err(why) => {
                return Err(format!(
                    "the provider did not answer a token count on the login, tried 3 times: \
                     {why}. Signed out or revoked, sign in again from the page; otherwise it is \
                     the provider's or the network's trouble, which passes"
                ));
            }
        }
    }
}

/// Wait for Max's pause before `commit`, ready, takes over from `old`: until
/// he has made no input on the page and dictated nothing for [`PAUSE`], or
/// clicked to switch now; after [`PATIENCE`], until the first [`BREATH`]
/// with neither. The running brain's face says how long he has been quiet
/// and shows the waiting build (face-web's `pause`). A running build
/// without that, or a face that stops answering, can't say, so the build
/// takes over at once.
fn pause(old: &Running, commit: &str, say: &dyn Fn(&str)) {
    let Some(port) = flag(&old.argv, "--port") else {
        say(&format!(
            "switching to {commit} now: {}'s command line names no port to ask about Max's input",
            old.unit
        ));
        return;
    };
    say(&format!(
        "waiting for a pause: {commit} is ready, and takes over once Max has made no input on \
         the page and dictated nothing for {} min, or when he clicks it there; after {} min \
         waiting, in the first {} s with neither",
        PAUSE.as_secs() / 60,
        PATIENCE.as_secs() / 60,
        BREATH.as_secs()
    ));
    let waiting = format!("/pause?waiting={commit}");
    let began = Instant::now();
    let mut unanswered: Option<Instant> = None;
    let why = loop {
        match post(port, &waiting) {
            Ok((200, answer)) => {
                unanswered = None;
                let answer: serde_json::Value = serde_json::from_str(&answer).unwrap_or_default();
                let quiet = answer["quiet"].as_u64().map(Duration::from_secs);
                let dictating = answer["dictating"].as_u64().unwrap_or(0) > 0;
                let quiet_for = |long: Duration| !dictating && quiet.is_none_or(|q| q >= long);
                let input = match quiet {
                    Some(q) => format!("Max has made no input for {} s", q.as_secs()),
                    None => format!("Max has made no input since {} started", old.commit),
                };
                if answer["switch"].as_bool() == Some(true) {
                    break "Max clicked to switch now".to_string();
                }
                if quiet_for(PAUSE) {
                    break format!("{input}, and dictates nothing");
                }
                if began.elapsed() >= PATIENCE && quiet_for(BREATH) {
                    break format!(
                        "it has waited {} min, and {input}, and dictates nothing",
                        began.elapsed().as_secs() / 60
                    );
                }
            }
            Ok((404, _)) => {
                break format!("{} predates the pause, so it can't say whether Max is busy", old.commit);
            }
            Ok((status, said)) | Err((status, said)) => {
                let since = *unanswered.get_or_insert_with(Instant::now);
                if since.elapsed() > UNANSWERED {
                    break format!(
                        "{}'s face has not answered about Max's input for {} s ({status}: {said})",
                        old.unit,
                        UNANSWERED.as_secs()
                    );
                }
            }
        }
        thread::sleep(ASK);
    };
    // It waits no longer, so the page stops showing it.
    let _ = post(port, "/pause");
    say(&format!("switching to {commit}: {why}"));
}

/// POST `path` to the face on 127.0.0.1:`port`, which answers each request
/// on its own connection and closes it: its status and body, or why there
/// is none, as status 0.
fn post(port: &str, path: &str) -> Result<(u16, String), (u16, String)> {
    use std::io::{Read, Write};
    let failed = |e: std::io::Error| (0, e.to_string());
    let addr = format!("127.0.0.1:{port}");
    let mut tcp = std::net::TcpStream::connect(&addr).map_err(failed)?;
    tcp.set_read_timeout(Some(Duration::from_secs(10))).map_err(failed)?;
    tcp.set_write_timeout(Some(Duration::from_secs(10))).map_err(failed)?;
    write!(
        tcp,
        "POST {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )
    .map_err(failed)?;
    let mut response = String::new();
    tcp.read_to_string(&mut response).map_err(failed)?;
    let (head, body) = response.split_once("\r\n\r\n").unwrap_or((&response, ""));
    let status = head.split(' ').nth(1).and_then(|s| s.parse().ok());
    match status {
        Some(status) => Ok((status, body.to_string())),
        None => Err((0, format!("not HTTP: {head:.80}"))),
    }
}

/// Prove the new build's command line `next` beside the running brain
/// without touching it, in `NAME/rehearsal/`: what the running build could
/// not read of what the new one wrote, or why it failed, as
/// `{pathway}: {why}` in the words of the program that failed. The
/// directory is deleted once the build passes; when it fails it is kept,
/// with the logs its words name, until the next rehearsal. A pathway the new build predates, by its `--help`
/// ([`predates`]), is skipped and said so: going back to an older build is
/// never refused for what it never had.
fn rehearse(
    next: &[String],
    help: &str,
    running: &Running,
    say: &dyn Fn(&str),
) -> Result<Vec<String>, Stopped> {
    let build = &build_of(next);
    let dir = running.data().join("rehearsal");
    remove(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    say(&format!(
        "rehearsing {} beside {}",
        name(build),
        running.unit
    ));
    let commit = name(build);
    let checks = |pathway: Pathway| {
        let older = predates(help, pathway);
        if older {
            say(&format!("{pathway}: not checked: {commit} predates it"));
        }
        !older
    };
    // The running build's limb moving onto the new one's, which it can
    // only from a build that has `--carried`.
    let moves = carries(&running.build.join("bin/harness-limb"));
    if !moves {
        say(&format!(
            "the move onto {commit}'s limb: not checked: {} predates it",
            running.commit
        ));
    }
    let done = rehearse_in(&dir, next, running, &checks, moves, say);
    if done.is_ok() {
        remove(&dir);
    }
    done
}

/// Whether `build`, by its `--help`, is older than the rehearsal's
/// `pathway`: than the flag or the line the rehearsal needs of it for that.
fn predates(help: &str, pathway: Pathway) -> bool {
    let needs = match pathway {
        Pathway::Page => "plain HTTP",
        Pathway::RoundTrip(_) => "--limbs",
        Pathway::SignIn => "signed in",
        _ => return false,
    };
    !help.contains(needs)
}

fn rehearse_in(
    dir: &Path,
    next: &[String],
    running: &Running,
    checks: &dyn Fn(Pathway) -> bool,
    moves: bool,
    say: &dyn Fn(&str),
) -> Result<Vec<String>, Stopped> {
    let build = &build_of(next);
    let commit = name(build);
    let next_login = flag(next, "--login");
    let login: Vec<&str> = next_login.map(|l| vec!["--login", l]).unwrap_or_default();
    // The gate, on a copy of the live database.
    let copy = dir.join("copy.sqlite");
    Store::open(&running.db)
        .and_then(|store| store.copy_to(&copy))
        .map_err(|e| Stopped::Unchecked(format!("copying {}: {e}", running.db.display())))?;
    let said = check(dir, next, &copy, checks(Pathway::Page), say)?;
    // Both builds read the new build's login alike.
    if checks(Pathway::SignIn) {
        let theirs = said.lines().find_map(|l| l.strip_prefix("signed in: "));
        let ours = match next_login {
            Some(db) => Ok(Login::at(PathBuf::from(db))),
            None => Login::shared(std::env::var_os("XDG_DATA_HOME"), std::env::var_os("HOME")),
        }
        .and_then(|login| login.signed_in())
        .map(|signed_in| if signed_in { "yes" } else { "no" })
        .map_err(|e| {
            format!(
                "{}: {} reading the login: {e}",
                Pathway::SignIn,
                running.commit
            )
        })?;
        if theirs != Some(ours) {
            return Err(Stopped::Refused(format!(
                "{}: {} reads the login as signed in: {ours}, and {commit} as {}",
                Pathway::SignIn,
                running.commit,
                theirs.map_or("nothing: it printed no `signed in:` line".into(), |t| {
                    format!("signed in: {t}")
                })
            )));
        }
    }
    // A round trip through each build's limb, and the readback of what
    // each scratch brain wrote.
    let mut skipped = Vec::new();
    for (through, limbs) in [
        (Through::Running, running.build.join("bin")),
        (Through::Own, build.join("bin")),
    ] {
        let pathway = Pathway::RoundTrip(through);
        if !checks(pathway) {
            continue;
        }
        let at = dir.join(match through {
            Through::Running => "through-running",
            Through::Own => "through-own",
        });
        let mark = format!("HARNESS_OWNER_rehearsal_{}", std::process::id());
        let new = build.join("bin");
        let onto = (through == Through::Running && moves).then_some(new.as_path());
        let done = round_trip(&at, build, &limbs, onto, &login, &mark);
        end(&mark);
        done.map_err(|why| format!("{pathway}: {commit}'s scratch brain {why}"))?;
        skipped.extend(readback(&at.join("scratch.sqlite"))?);
    }
    Ok(skipped)
}

/// Run the gate of the command line `next` on `copy`, with its flags but
/// its database and port, then, with `page`, open the page it serves
/// read-only in headless Chrome ([`look`]), and stop it: what it printed,
/// or why it failed. Its stderr, its log, is kept in `dir`.
fn check(
    dir: &Path,
    next: &[String],
    copy: &Path,
    page: bool,
    say: &dyn Fn(&str),
) -> Result<String, Stopped> {
    let commit = name(&build_of(next));
    let mut flags = Vec::new();
    let mut args = next.iter().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--db" | "--port" => {
                args.next();
            }
            Start::FLAG => {}
            _ => flags.push(arg),
        }
    }
    let errors = dir.join("check.log");
    let mut child = Command::new(&next[0])
        .arg("--check")
        .arg(copy)
        .args(page.then_some("--serve"))
        .args(flags)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(File::create(&errors).map_err(|e| format!("{}: {e}", errors.display()))?)
        .spawn()
        .map_err(|e| format!("{commit}'s harness-brain --check: {e}"))?;
    let mut said = String::new();
    // A serving build says this line once it passes, and serves on: one
    // from before `--serve` serves anyway. Any other exits once its gate
    // passed or failed.
    let mut serving = false;
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            said.push_str(&line);
            said.push('\n');
            if line.starts_with("gate: passed;") {
                serving = true;
                break;
            }
        }
    }
    let stop = |child: &mut std::process::Child| {
        // SIGTERM, which a checking brain ends at.
        unsafe { libc::kill(child.id() as libc::pid_t, libc::SIGTERM) };
        let _ = child.wait();
    };
    let passed = serving || (!page && child.wait().is_ok_and(|status| status.success()));
    if !passed {
        let _ = child.wait();
        let why = std::fs::read_to_string(&errors).unwrap_or_default();
        return Err(Stopped::Refused(format!(
            "{commit} failed its gate on a copy of the database:\n{}",
            why.trim()
        )));
    }
    if !page {
        if serving {
            stop(&mut child);
        }
        return Ok(said);
    }
    let url = said
        .lines()
        .find_map(|l| l.strip_prefix("face: "))
        .unwrap_or_default();
    let looked = look(url, &dir.join("chrome"), say);
    stop(&mut child);
    let pathway = Pathway::Page;
    let unchecked = |why: String| {
        Stopped::Unchecked(format!(
            "{pathway}: this machine can't check {commit}'s page now, so the build is not judged: {why}"
        ))
    };
    let mut looked = looked.map_err(unchecked)?;
    // What the page reported to its brain, as `dev/drive.mjs` fails a demo
    // on: the line face-web's `PageReport` writes, which
    // `dev/log-lines.mjs` classifies as a page error.
    let log = std::fs::read_to_string(&errors).unwrap_or_default();
    looked.wrong.extend(
        log.lines()
            .filter(|l| l.starts_with("harness-brain: page error in tab "))
            .map(|l| format!("its brain logged: {l}")),
    );
    let opened = format!(
        "opened at its map and {} of its {} live chats{}",
        looked.opened,
        looked.live,
        match (looked.live - looked.opened, &looked.stopped) {
            (0, _) | (_, Some(_)) => String::new(),
            (unopened, None) => format!(
                " (the {unopened} least recently active were not opened in the {}s it gets)",
                PAGE.as_secs()
            ),
        }
    );
    if looked.wrong.is_empty() {
        if let Some(why) = looked.stopped {
            return Err(unchecked(format!("it {opened}, finding nothing wrong, then {why}")));
        }
        say(&format!(
            "{pathway}: {commit}'s page {opened}: no exception, page error or control without a name"
        ));
        return Ok(said);
    }
    let more = looked.wrong.len().saturating_sub(LISTED);
    looked.wrong.truncate(LISTED);
    if more > 0 {
        looked.wrong.push(format!("and {more} more"));
    }
    // What it found is the build's, even when the browser then stopped
    // answering: a page bug that then holds the page's thread is still bad.
    let stopped = (looked.stopped)
        .map(|why| format!("\nThen {why}."))
        .unwrap_or_default();
    Err(Stopped::Refused(format!(
        "{pathway}: {commit}'s page is bad: {opened}, served read-only on a copy of the database, and:\n  {}{stopped}",
        looked.wrong.join("\n  ")
    )))
}

/// What the rehearsal's page showed: what is wrong, each with where, how
/// many live chats it opened of how many, and why the browser stopped
/// answering, if it did, before it opened all it had time for.
#[derive(Default)]
struct Looked {
    wrong: Vec<String>,
    opened: usize,
    live: usize,
    stopped: Option<String>,
}

/// The live chats of the page's own view (`/view`): each task row with no
/// outcome yet, most recently active first, as `[id, name]`.
const LIVE: &str = r#"fetch("/view")
  .then((r) => r.ok ? r.json() : Promise.reject(new Error(`/view: HTTP ${r.status}`)))
  .then((v) => Object.values(v.rows).flatMap((r) => r.Task?.outcome === null ? [r.Task] : [])
    .map((t) => ({ t, at: Math.max(t.ended ?? 0, t.created.seq) }))
    .sort((a, b) => b.at - a.at)
    .map(({ t }) => [t.id, t.name ?? ""]))"#;

/// Open the page at `url` in headless Chrome, at its map and then at each
/// live chat, most recently active first, for as long as [`PAGE`] allows:
/// what is wrong there, each thing once, with where it was first seen, and
/// why the browser stopped answering if it did. Or why this machine can't
/// run the browser now, which says nothing of the build.
fn look(url: &str, profile: &Path, say: &dyn Fn(&str)) -> Result<Looked, String> {
    let page = harness_limb_browser::Page::launch(profile)?;
    let mut looked = Looked::default();
    if let Err(why) = walk(&page, url, &mut looked, say) {
        looked.stopped = Some(why);
    }
    Ok(looked)
}

/// [`look`]'s walk through the page, into `looked`: why a command to the
/// browser failed, if one did.
fn walk(
    page: &harness_limb_browser::Page,
    url: &str,
    looked: &mut Looked,
    say: &dyn Fn(&str),
) -> Result<(), String> {
    let started = Instant::now();
    let mut seen = std::collections::HashSet::new();
    let mut note = |wrong: &mut Vec<String>, at: &str, found: Vec<String>| {
        for found in found {
            if seen.insert(found.clone()) {
                wrong.push(format!("{at}: {found}"));
            }
        }
    };
    // A command that failed is a machine too loaded to answer or a page
    // holding its thread: alone, it says nothing sure of the build.
    let failed = |at: &str, why: String| {
        format!(
            "{at}, the browser stopped answering: {why} (a loaded machine, or a page holding its thread)"
        )
    };
    let map = page
        .open(&format!("{url}/"))
        .map_err(|why| failed("at its map", why))?;
    note(&mut looked.wrong, "at its map", map);
    let listed = page
        .eval(LIVE)
        .map_err(|why| failed("listing its live chats", why))?;
    let live: Vec<(String, String)> = match listed.and_then(|live| {
        serde_json::from_value(live).map_err(|e| format!("its /view's live chats: {e}"))
    }) {
        Ok(live) => live,
        Err(why) => {
            note(&mut looked.wrong, "listing its live chats", vec![why]);
            Vec::new()
        }
    };
    looked.live = live.len();
    say(&format!(
        "{}: opening each of its {} live chats in the page",
        Pathway::Page,
        live.len()
    ));
    for (id, name) in &live {
        if started.elapsed() > PAGE {
            break;
        }
        let at = match name.as_str() {
            "" => format!("in chat {id}"),
            name => format!("in chat {id} ({name})"),
        };
        let found = page
            .open(&format!("{url}/#{id}"))
            .map_err(|why| failed(&at, why))?;
        note(&mut looked.wrong, &at, found);
        looked.opened += 1;
    }
    Ok(())
}

/// What this build, the running one, could not read of the database at
/// `db`: each record it skips, by its position and why.
fn readback(db: &Path) -> Result<Vec<String>, String> {
    let store = Store::read(db).map_err(|e| format!("{}: {e}", db.display()))?;
    // Folded by this executable's code, which wrote none of its seeds, so
    // every record is folded.
    let build = std::env::current_exe()
        .and_then(std::fs::read)
        .map_err(|e| format!("this executable: {e}"))?;
    let build = BuildId::of(&build).to_string();
    let (_, opened) = schema::Brain::open(store.replica(), store, &build, Open::Seeded)
        .map_err(|e| format!("reading back {}: {e}", db.display()))?;
    Ok(opened
        .divergences
        .iter()
        .map(|d| format!("{}: {}", d.at, d.why))
        .collect())
}

/// Serve a scratch brain of `build` on a new database in `dir`, starting
/// the `harness-limb` in `limbs`, every process of it carrying `mark`: its
/// root spawns a child, whose `bash` writes a token to a file, and the
/// root's next call copies it. Then this build checks the copy. With
/// `onto`, the limb then moves onto the `harness-limb` there ([`moves`]).
/// Why not, as the brain's own words end.
fn round_trip(
    dir: &Path,
    build: &Path,
    limbs: &Path,
    onto: Option<&Path>,
    login: &[&str],
    mark: &str,
) -> Result<(), String> {
    let ws = dir.join("ws");
    std::fs::create_dir_all(&ws).map_err(|e| format!("{}: {e}", ws.display()))?;
    let scratch = Scratch {
        dir,
        build,
        login,
        mark,
    };
    let log_path = dir.join("scratch.log");
    let (mut brain, port) = scratch.serve(limbs, &log_path)?;
    let token = format!("{mark}_{}", harness_limb::now().0);
    let child = json!({ "command": format!("printf %s {token} > token") });
    let spawn = json!({ "fork": [{
        "name": "child",
        "mandate": format!("tool bash {child}\nsay done"),
    }]});
    let copy = json!({ "command": "cp token copy" });
    scratch.chat(
        &port,
        &ws,
        &format!("tool spawn {spawn}\ntool bash {copy}\nsay done"),
    )?;
    awaits(&mut brain, &log_path, "during its round trip", || {
        std::fs::read_to_string(ws.join("copy")).is_ok_and(|c| c == token)
    })?;
    match onto {
        Some(onto) => moves(&scratch, brain, &port, &ws, onto),
        None => Ok(()),
    }
}

/// The move onto the `harness-limb` in `onto`, on the scratch brain of a
/// [`round_trip`] that runs `brain` on `port`: a chat starts a `bash` in
/// the background, the brain restarts with its limbs in `onto`, and the
/// limb must move onto it in place, under the same pid, saying so in its
/// Hello, with the call settling once it ends.
fn moves(
    scratch: &Scratch,
    mut brain: std::process::Child,
    port: &str,
    ws: &Path,
    onto: &Path,
) -> Result<(), String> {
    let new = std::fs::read(onto.join("harness-limb"))
        .map(|bytes| BuildId::of(&bytes).to_string())
        .map_err(|e| format!("{}: {e}", onto.display()))?;
    let call = json!({ "name": "moving", "tool": "bash", "input": {
        "command": "echo > begun; sleep 5 && echo done > ended" } });
    let log_path = scratch.dir.join("scratch.log");
    scratch.chat(port, ws, &format!("tool background {call}\nsay started"))?;
    awaits(&mut brain, &log_path, "before its bash began", || {
        ws.join("begun").exists()
    })?;
    let state = scratch.dir.join("state");
    let before = limb_pid(&state).ok_or("has no limb holding its lock")?;
    // SAFETY: kill takes plain integers.
    unsafe { libc::kill(brain.id() as libc::pid_t, libc::SIGTERM) };
    let until = Instant::now() + ROUND_TRIP;
    while brain.try_wait().is_ok_and(|s| s.is_none()) && Instant::now() < until {
        thread::sleep(EVERY);
    }
    if brain.try_wait().is_ok_and(|s| s.is_none()) {
        return Err(format!(
            "did not shut down in {}s for its limb's move",
            ROUND_TRIP.as_secs()
        ));
    }
    let log_path = scratch.dir.join("scratch-moved.log");
    let (mut brain, _) = scratch.serve(onto, &log_path)?;
    let hello = format!("connected, build {new:.12}");
    awaits(&mut brain, &log_path, "after its limb's move", || {
        std::fs::read_to_string(&log_path)
            .is_ok_and(|l| l.contains(&hello) && l.contains("bash `moving` completed"))
            && std::fs::read_to_string(ws.join("ended")).is_ok_and(|e| e == "done\n")
    })
    .map_err(|why| {
        let limb = std::fs::read_dir(state.join("harness/limbs"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| std::fs::read_to_string(e.path().join("log")).ok())
            .collect::<String>();
        let said = limb
            .lines()
            .filter(|l| l.starts_with("harness-limb:"))
            .collect::<Vec<_>>()
            .join("\n");
        format!("{why}\nits limb said:\n{said}")
    })?;
    match limb_pid(&state) {
        Some(after) if after == before => Ok(()),
        after => Err(format!(
            "had its limb, pid {before}, replaced by {after:?} rather than moved"
        )),
    }
}

/// A rehearsal's scratch brain: of `build`, in `dir`, every process
/// carrying `mark`.
struct Scratch<'a> {
    dir: &'a Path,
    build: &'a Path,
    login: &'a [&'a str],
    mark: &'a str,
}

impl Scratch<'_> {
    /// Start it on its database with the `harness-limb` in `limbs`,
    /// logging to `log_path`: its process and port, once it serves.
    fn serve(
        &self,
        limbs: &Path,
        log_path: &Path,
    ) -> Result<(std::process::Child, String), String> {
        let log = File::create(log_path).map_err(|e| format!("{}: {e}", log_path.display()))?;
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .map_err(|e| format!("found no free port: {e}"))?
            .port()
            .to_string();
        let mut brain = Command::new(self.build.join("bin/harness-brain"))
            .arg("--db")
            .arg(self.dir.join("scratch.sqlite"))
            .args(["--port", &port, "--model", "scripted", "--roles"])
            .arg(self.build.join("roles"))
            .arg("--limbs")
            .arg(limbs)
            .args(self.login)
            .env(self.mark, "1")
            .env("XDG_STATE_HOME", self.dir.join("state"))
            .current_dir(self.dir)
            .stdin(Stdio::null())
            .stdout(log.try_clone().map_err(|e| e.to_string())?)
            .stderr(log)
            .spawn()
            .map_err(|e| format!("would not start: {e}"))?;
        let serves = || std::fs::read_to_string(log_path).is_ok_and(|l| l.contains("face: "));
        awaits(&mut brain, log_path, "before it served", serves)?;
        Ok((brain, port))
    }

    /// Start a chat in the `engineer` role, working in `ws`, with `script`
    /// as its mandate. The brain serves before it has read its role files,
    /// so a chat is refused until it has.
    fn chat(&self, port: &str, ws: &Path, script: &str) -> Result<(), String> {
        let until = Instant::now() + ROUND_TRIP;
        loop {
            let chat = Command::new(self.build.join("bin/act"))
                .args([port, "chat", "engineer"])
                .arg(ws)
                .arg(script)
                .env(self.mark, "1")
                .stdin(Stdio::null())
                .output()
                .map_err(|e| format!("could not be acted on: {e}"))?;
            if chat.status.success() {
                return Ok(());
            }
            let refused = String::from_utf8_lossy(&chat.stdout);
            if !refused.contains("no role engineer") || Instant::now() > until {
                return Err(format!("refused a chat: {}", refused.trim()));
            }
            thread::sleep(EVERY);
        }
    }
}

/// Wait up to [`ROUND_TRIP`] for `done`, while `brain`, logging to
/// `log_path`, runs: why not, its last words if it exited `when`.
fn awaits(
    brain: &mut std::process::Child,
    log_path: &Path,
    when: &str,
    done: impl Fn() -> bool,
) -> Result<(), String> {
    let until = Instant::now() + ROUND_TRIP;
    loop {
        if done() {
            return Ok(());
        }
        if let Ok(Some(status)) = brain.try_wait() {
            let said = std::fs::read_to_string(log_path).unwrap_or_default();
            let lines: Vec<&str> = said.lines().collect();
            let tail = lines[lines.len().saturating_sub(5)..].join("\n");
            let saying = match tail.is_empty() {
                true => String::new(),
                false => format!(", saying:\n{tail}"),
            };
            return Err(format!("exited ({status}) {when}{saying}"));
        }
        if Instant::now() > until {
            return Err(format!(
                "did not get there {when} in {}s; its log: {}",
                ROUND_TRIP.as_secs(),
                log_path.display()
            ));
        }
        thread::sleep(EVERY);
    }
}

/// The limb whose state is under `state`: the process holding its lock.
fn limb_pid(state: &Path) -> Option<u32> {
    let mut procs = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    procs.find_map(|e| {
        let pid = e.file_name().to_str()?.parse().ok()?;
        let fds = std::fs::read_dir(e.path().join("fd")).ok()?;
        fds.flatten()
            .filter_map(|fd| std::fs::read_link(fd.path()).ok())
            .any(|to| to.starts_with(state) && to.ends_with("lock"))
            .then_some(pid)
    })
}

/// Whether the `harness-limb` at `exe` can move onto another build in
/// place: its `serve --help` names `--carried`.
fn carries(exe: &Path) -> bool {
    Command::new(exe)
        .args(["serve", "--help"])
        .stdin(Stdio::null())
        .output()
        .is_ok_and(|out| {
            String::from_utf8_lossy(&out.stdout).contains("--carried")
                || String::from_utf8_lossy(&out.stderr).contains("--carried")
        })
}

/// End every process carrying `mark`: SIGTERM, and SIGKILL to what is
/// left after 10 s.
fn end(mark: &str) {
    let marked = || -> Vec<i32> {
        let procs = std::fs::read_dir("/proc").into_iter().flatten().flatten();
        procs
            .filter_map(|e| {
                let pid = e.file_name().to_str()?.parse().ok()?;
                let environ = std::fs::read(e.path().join("environ")).ok()?;
                let wanted = format!("{mark}=1");
                environ
                    .split(|b| *b == 0)
                    .any(|v| v == wanted.as_bytes())
                    .then_some(pid)
            })
            .collect()
    };
    let signal = |sig| {
        marked().into_iter().for_each(|pid| {
            // SAFETY: kill takes plain integers.
            unsafe { libc::kill(pid, sig) };
        })
    };
    signal(libc::SIGTERM);
    let until = Instant::now() + Duration::from_secs(10);
    while !marked().is_empty() && Instant::now() < until {
        thread::sleep(Duration::from_millis(200));
    }
    signal(libc::SIGKILL);
}

/// Wait for the candidate `unit` runs from `build` to open: it has linked
/// itself ([`linked`]). Its process, or why it did not open: its process ended
/// (in its own words), or [`OPENING`] passed and it was killed.
fn open(
    unit: &str,
    old: &Running,
    build: &Path,
    before: Option<u64>,
    since: SystemTime,
) -> Result<u32, String> {
    let link = old.data().join("build");
    let opened = || linked(&link, build, before);
    let pid = started(unit, &build.join("bin/harness-brain"), old.pid);
    let until = Instant::now() + OPENING;
    loop {
        if opened() {
            return Ok(pid);
        }
        let gone = pid == 0 || main_pid(unit).is_ok_and(|now| now != Some(pid));
        if gone && !opened() {
            return Err(format!("its process ended{}", last_words(unit, since)));
        }
        if Instant::now() > until {
            let _ = systemctl(&["kill", "--kill-whom=main", "-s", "SIGKILL", unit]);
            return Err(format!(
                "it had not opened in {}s, so it was killed{}",
                OPENING.as_secs(),
                last_words(unit, since)
            ));
        }
        thread::sleep(EVERY);
    }
}

/// Whether a candidate in `build` has opened: it has linked itself, by a
/// new link in place of the one whose inode was `before`, so a relaunch
/// onto the build that runs opens too.
fn linked(link: &Path, build: &Path, before: Option<u64>) -> bool {
    std::fs::symlink_metadata(link).is_ok_and(|m| Some(m.ino()) != before)
        && std::fs::canonicalize(link).is_ok_and(|to| to == build)
}

/// Hand `unit` over from `old` to the `candidate` command line in `build`:
/// name it in [`Start::HANDOVER`] and signal the running brain, which
/// drains and starts it as its child. Each stage has a window of its own,
/// so a long drain takes nothing from the candidate's: [`DRAINING`] from the
/// signal until the candidate's process runs, then [`OPENING`] from there.
/// Then wait as [`open`] does: the candidate's process, which the unit
/// names its main once it has opened, or why it did not open: the brain
/// before ended, as it does once the candidate has, or a window passed and
/// the brain before was killed, which stops the candidate with it.
fn hand_over(
    unit: &str,
    old: &Running,
    build: &Path,
    before: Option<u64>,
    candidate: &[String],
    by: Option<CallId>,
    say: &dyn Fn(&str),
) -> Result<u32, String> {
    let since = SystemTime::now();
    let asked = json!({ "argv": candidate, "by": by.map(|c| c.to_string()) });
    write(&old.data().join(Start::HANDOVER), &asked.to_string())?;
    systemctl(&["kill", "--kill-whom=main", "-s", "SIGUSR2", unit])?;
    let exe = build.join("bin/harness-brain");
    let link = old.data().join("build");
    let opened = || linked(&link, build, before);
    // The candidate links itself before it names itself the main process,
    // so a main process that changed since a look at the link is the
    // candidate's only if the link names it now.
    let ended = || main_pid(unit).is_ok_and(|now| now != Some(old.pid)) && !opened();
    let kill = || {
        let _ = systemctl(&["kill", "--kill-whom=main", "-s", "SIGKILL", unit]);
    };
    let signalled = Instant::now();
    // A candidate that opened between two looks has ended the brain
    // before, so it is no child to find: the link says it opened.
    while !opened() {
        if let Some(child) = child_running(old.pid, &exe) {
            say(&format!(
                "{} drained in {}s and started {} as process {child}, which has {}s to open",
                old.commit,
                signalled.elapsed().as_secs(),
                name(build),
                OPENING.as_secs()
            ));
            break;
        }
        if ended() {
            return Err(format!(
                "the brain before ended, with no candidate open{}",
                last_words(unit, since)
            ));
        }
        if signalled.elapsed() > DRAINING {
            kill();
            return Err(format!(
                "the brain before had not drained and started it {}s after the handover began, \
                 so the brain before was killed{}",
                DRAINING.as_secs(),
                last_words(unit, since)
            ));
        }
        thread::sleep(EVERY);
    }
    let until = Instant::now() + OPENING;
    loop {
        if opened() {
            return match started(unit, &exe, old.pid) {
                0 => Err("it opened, but the unit never named it its main process".into()),
                pid => Ok(pid),
            };
        }
        if ended() {
            return Err(format!("its process ended{}", last_words(unit, since)));
        }
        if Instant::now() > until {
            kill();
            return Err(format!(
                "it had not opened {}s after it started, so the brain before was killed, and \
                 it with it{}",
                OPENING.as_secs(),
                last_words(unit, since)
            ));
        }
        thread::sleep(EVERY);
    }
}

/// A child of process `parent` running `exe`, if one runs.
fn child_running(parent: u32, exe: &Path) -> Option<u32> {
    let threads = std::fs::read_dir(format!("/proc/{parent}/task")).ok()?;
    let children: Vec<u32> = (threads.flatten())
        .filter_map(|t| std::fs::read_to_string(t.path().join("children")).ok())
        .flat_map(|c| {
            c.split_whitespace()
                .filter_map(|p| p.parse().ok())
                .collect::<Vec<_>>()
        })
        .collect();
    (children.into_iter())
        .find(|pid| std::fs::read_link(format!("/proc/{pid}/exe")).is_ok_and(|e| e == exe))
}

/// Once a candidate has ended unopened, the unit's restart runs the
/// installed link, still the build before: whether it did.
fn restarted(unit: &str, old: &Running) -> String {
    let exe = old.build.join("bin/harness-brain");
    match started(unit, &exe, 0) {
        0 => format!(
            "{} has not started again within 30s: see `systemctl --user status {unit}`.",
            old.commit
        ),
        _ => format!(
            "{unit} runs {} again, on the bytes it left: the candidate wrote nothing.",
            old.commit
        ),
    }
}

/// Watch the opened build's process `pid` for [`WINDOW`]: why it ended,
/// if it did.
fn died(unit: &str, pid: u32, since: SystemTime) -> Option<String> {
    let until = Instant::now() + WINDOW;
    while Instant::now() < until {
        thread::sleep(EVERY);
        if main_pid(unit).is_ok_and(|now| now != Some(pid)) {
            return Some(format!("its process ended{}", last_words(unit, since)));
        }
    }
    None
}

/// Go back to the build before: end the new build's brain without its
/// drain (it is not trusted), point the installed link at the old build,
/// and start it, as an installed start, which is never refused: it folds
/// what it can of what the new build wrote, and skips and logs the rest.
/// What it says is how it went.
fn back(unit: &str, old: &Running, by: Option<CallId>) -> String {
    let _ = systemctl(&["kill", "--kill-whom=main", "-s", "SIGKILL", unit]);
    let _ = systemctl(&["stop", unit]);
    let relinked = link(&old.data().join("build"), &old.build);
    match relinked.and_then(|()| start(unit, &old.argv, &old.argv, by)) {
        Ok(()) => format!(
            "{unit} runs {} again; it skips any record it cannot read of what the new build \
             wrote, logging each, and may run a call a second time.",
            old.commit
        ),
        Err(e) => format!("{} would not start again: {e}", old.commit),
    }
}

/// The value of `name` on a command line.
fn flag<'a>(argv: &'a [String], name: &str) -> Option<&'a str> {
    argv.iter()
        .skip_while(|a| *a != name)
        .nth(1)
        .map(String::as_str)
}

/// The stored build `target` names for the brain `old` runs: `main`, the
/// latest commit of its `main` ([`source`]); `previous`, the build it ran
/// before this one; or a commit of any branch of the builder clone that
/// [`allowed`] takes, as a hash or anything else `git rev-parse` reads.
fn target(old: &Running, target: &str, say: &dyn Fn(&str)) -> Result<PathBuf, Stopped> {
    if target == "previous" {
        return std::fs::canonicalize(old.data().join("previous"))
            .map_err(|_| format!("{} has run no build before {}", old.unit, old.commit).into());
    }
    let (builder, main) = source(old, (target != "main").then_some(target), say)
        .map_err(Stopped::Unchecked)?;
    let main = git(&builder, &["rev-parse", "--short=12", &main])?;
    let commit = match target {
        "main" => main.clone(),
        _ => git(
            &builder,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                "--short=12",
                &format!("{target}^{{commit}}"),
            ],
        )
        .map_err(|_| {
            format!(
                "no branch of {} has the commit {target}: push it first",
                git(&builder, &["remote", "get-url", "origin"]).unwrap_or_default()
            )
        })?,
    };
    allowed(&builder, &main, old, &commit)?;
    let full = git(&builder, &["rev-parse", &commit])?;
    // A commit of main passed CI, so a build of it that fails here is this
    // machine's trouble: fetching CI's artifact, or building.
    build(&[&full], say).map_err(Stopped::Unchecked)
}

/// Whether a relaunch of `old` may take `commit`, with `main` at `main`:
/// one that contains all of `main`, which undoes nothing merged; one on
/// `main` that descends from the build `old` runs, which undoes nothing
/// that runs, so a follower can move to main's newest commit that passed
/// its checks, or to the commit before a one-way change; or the build
/// before, to go back. Any other commit would undo merged work.
fn allowed(source: &Path, main: &str, old: &Running, commit: &str) -> Result<(), String> {
    if descends(source, main, commit)? {
        return Ok(());
    }
    let on_main = descends(source, commit, main)?;
    if on_main && descends(source, &old.commit, commit)? {
        return Ok(());
    }
    let previous = std::fs::canonicalize(old.data().join("previous")).ok();
    if previous.is_some_and(|build| name(&build) == commit) {
        return Ok(());
    }
    Err(if on_main {
        format!(
            "{commit} is on main, which is at {main}, but does not descend from {}, which {} \
             runs: relaunching it would undo work that runs. Target a later commit of main, or \
             `previous` to go back to the build before",
            old.commit, old.unit
        )
    } else {
        format!(
            "{commit} is not on main and does not contain all of main, which is at {main}: \
             relaunching it would undo merged work. Merge main into it and push it, or target \
             `main`"
        )
    })
}

/// The machine's builder clone, fetched unless `commit` is a hash whose
/// build is stored and which the clone has, and the ref of the brain's
/// `main` in it: the remote named for the brain's directory, when the
/// builder has one (a demo's scratch upstream), else `origin`, GitHub's
/// repository.
fn source(
    old: &Running,
    commit: Option<&str>,
    say: &dyn Fn(&str),
) -> Result<(PathBuf, String), String> {
    let remote = name(&old.data());
    let mut args = vec!["fetch", remote.as_str()];
    args.extend(commit);
    let builder = build(&args, say)?;
    let own = format!("refs/remotes/{remote}/main");
    let main = match git(&builder, &["rev-parse", "--verify", "--quiet", &own]) {
        Ok(_) => own,
        Err(_) => "origin/main".to_string(),
    };
    Ok((builder, main))
}

/// The build store, `dev/build`, as this build was made with it, so the
/// running build decides how the next is made.
const BUILD: &str = include_str!("../../../dev/build");

/// Run `dev/build ARGS`, saying each line it says: the path it prints.
fn build(args: &[&str], say: &dyn Fn(&str)) -> Result<PathBuf, String> {
    let mut child = Command::new("bash")
        .arg("-c")
        .arg(BUILD)
        .arg("dev/build")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("dev/build: {e}"))?;
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        return Err("dev/build's output was not piped".into());
    };
    let printed = thread::spawn(move || std::io::read_to_string(stdout));
    let mut last = String::new();
    for line in BufReader::new(stderr).lines().map_while(Result::ok) {
        say(&line);
        last = line;
    }
    let status = child.wait().map_err(|e| format!("dev/build: {e}"))?;
    let printed = printed
        .join()
        .map_err(|_| "reading what dev/build printed panicked".to_string())?
        .map_err(|e| format!("dev/build's output: {e}"))?;
    if !status.success() {
        return Err(format!("dev/build {} failed: {last}", args.join(" ")));
    }
    Ok(PathBuf::from(printed.trim()))
}

fn descends(clone: &Path, ancestor: &str, commit: &str) -> Result<bool, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(clone)
        .args(["merge-base", "--is-ancestor", ancestor, commit])
        .output()
        .map_err(|e| format!("git: {e}"))?;
    match out.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(format!(
            "{} cannot tell whether {commit} descends from {ancestor}: {}",
            clone.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        )),
    }
}

fn remove(dir: &Path) {
    if dir.exists() {
        let _ = Command::new("chmod").arg("-R").arg("u+w").arg(dir).status();
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Start `unit` running `argv`, an installed build's brain, telling it the
/// `relaunch` call `by` that started it, if one did; its restarts run
/// `restarts`, an installed build's brain too ([`unit_file`]). This one
/// start runs `argv` itself, with `by` in its environment, through a
/// drop-in in `$XDG_RUNTIME_DIR` that is deleted once it has started.
pub fn start(
    unit: &str,
    restarts: &[String],
    argv: &[String],
    by: Option<CallId>,
) -> Result<(), String> {
    unit_file(unit, restarts)?;
    let once = runtime().join(format!("systemd/user/{unit}.d/start.conf"));
    write(
        &once,
        &format!(
            "[Service]\nExecStart=\nExecStart={}\n{}",
            exec_line(argv),
            by.map(|call| format!(
                "Environment={}\n",
                exec_quote(&format!("{}={call}", crate::RELAUNCHED_BY))
            ))
            .unwrap_or_default()
        ),
    )?;
    let started = systemctl(&["daemon-reload"])
        .and_then(|_| systemctl(&["enable", "--quiet", unit]))
        .and_then(|_| {
            let _ = systemctl(&["reset-failed", unit]);
            systemctl(&["start", unit])
        });
    let _ = std::fs::remove_file(&once);
    let _ = once.parent().map(std::fs::remove_dir);
    systemctl(&["daemon-reload"])?;
    started.map(|_| ())
}

/// Write `unit`'s file to run `argv`, an installed build's brain, on its
/// restarts. A daemon-reload reads it.
///
/// The unit is durable: `$XDG_CONFIG_HOME/systemd/user/UNIT`, enabled for
/// `default.target`, so it starts at boot (with lingering, before a login)
/// and again after any exit systemd did not ask for: a crash, or a signal
/// from anything but `systemctl stop`, which a relaunch uses. Its command
/// line runs the build `NAME/build` links to, the last to open the
/// database, as an installed start (no [`Start::FLAG`]), so it is the same
/// file whatever build `argv` names.
///
/// Its stop sends SIGTERM to the brain alone, which ends its links to
/// limbs itself (the limbs run in units of their own), and gives it 330 s
/// to drain. Any process in it may say which is its main one, as a
/// candidate a brain hands over to does ([`Start::HANDOVER`]).
fn unit_file(unit: &str, argv: &[String]) -> Result<(), String> {
    if argv.is_empty() {
        return Err("nothing to start".into());
    }
    let build = build_of(argv);
    let data = flag(argv, "--db")
        .and_then(|db| Path::new(db).parent())
        .ok_or("the command line names no --db")?;
    let linked: Vec<String> = argv
        .iter()
        .filter(|a| *a != Start::FLAG)
        .map(|a| {
            rebase(
                a,
                &build.to_string_lossy(),
                &data.join("build").to_string_lossy(),
            )
        })
        .collect();
    let name = unit
        .trim_start_matches("harness-")
        .trim_end_matches(".service");
    write(
        &config().join("systemd/user").join(unit),
        &format!(
            "[Unit]\nDescription=agent-harness brain {name}\n\n\
             [Service]\nWorkingDirectory={}\nExecStart={}\n\
             KillMode=mixed\nTimeoutStopSec=330\nRestart=always\nRestartSec=5\n\
             NotifyAccess=all\n\n\
             [Install]\nWantedBy=default.target\n",
            data.to_string_lossy().replace('%', "%%"),
            exec_line(&linked),
        ),
    )
}

/// `arg` with the leading directory `from` replaced by `to`.
fn rebase(arg: &str, from: &str, to: &str) -> String {
    match arg.strip_prefix(from) {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("{to}{rest}"),
        _ => arg.to_string(),
    }
}

/// A command line as systemd reads `ExecStart=`.
fn exec_line(argv: &[String]) -> String {
    argv.iter()
        .map(|a| exec_quote(a))
        .collect::<Vec<_>>()
        .join(" ")
}

/// One word, quoted for a unit file: no specifier, variable or escape in
/// it is expanded.
fn exec_quote(word: &str) -> String {
    let escaped = word
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('%', "%%")
        .replace('$', "$$");
    format!("\"{escaped}\"")
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    path.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(path, text))
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn config() -> PathBuf {
    match std::env::var_os("XDG_CONFIG_HOME") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"),
    }
}

fn runtime() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        // SAFETY: getuid has no preconditions.
        .unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", unsafe { libc::getuid() })))
}

/// Stop `unit`: SIGTERM, and the brain drains.
fn stop(unit: &str) -> Result<(), String> {
    systemctl(&["stop", unit]).map(|_| ())
}

/// The process `unit` runs once it has become `exe`, and not the process
/// `before`, or 0 (no process) if it does not within 30 s.
fn started(unit: &str, exe: &Path, before: u32) -> u32 {
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        if let Ok(Some(pid)) = main_pid(unit)
            && pid != before
            && std::fs::read_link(format!("/proc/{pid}/exe")).is_ok_and(|e| e == exe)
        {
            return pid;
        }
        thread::sleep(Duration::from_millis(100));
    }
    0
}

fn main_pid(unit: &str) -> Result<Option<u32>, String> {
    let pid = systemctl(&["show", "-p", "MainPID", "--value", unit])?;
    Ok(pid.parse().ok().filter(|p| *p != 0))
}

fn systemctl(args: &[&str]) -> Result<String, String> {
    run(Command::new("systemctl").arg("--user").args(args))
}

/// Why the unit's process ended since `since`, after a colon: its `gate:`
/// lines, a panic if it printed one, and systemd's word on how it exited.
fn last_words(unit: &str, since: SystemTime) -> String {
    // The journal has its last lines a moment after it ends.
    thread::sleep(Duration::from_secs(1));
    let secs = (since.duration_since(UNIX_EPOCH)).map_or(0, |d| d.as_secs());
    let out = Command::new("journalctl")
        .args(["--user", "-u", unit, "--no-pager", "-o", "cat"])
        .arg(format!("--since=@{secs}"))
        .output();
    let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let said: Vec<&str> = text
        .as_deref()
        .unwrap_or_default()
        .lines()
        .filter(|l| {
            l.contains("gate: ") || l.contains("panicked") || l.contains("Main process exited")
        })
        .map(|l| l.trim_start_matches(&format!("{unit}: ")).trim())
        .collect();
    match said.is_empty() {
        true => String::new(),
        false => format!(", saying:\n{}", said.join("\n")),
    }
}

/// Point `at` to `to`, in one step.
fn link(at: &Path, to: &Path) -> Result<(), String> {
    let staging = at.with_extension("new");
    let _ = std::fs::remove_file(&staging);
    std::os::unix::fs::symlink(to, &staging)
        .and_then(|()| std::fs::rename(&staging, at))
        .map_err(|e| format!("{}: {e}", at.display()))
}

/// The lock at `path`, if no one else holds it.
fn lock(path: &Path) -> Result<Option<File>, String> {
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    // SAFETY: flock on a descriptor this function owns.
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        return Ok(Some(file));
    }
    Ok(None)
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    run(Command::new("git").arg("-C").arg(dir).args(args))
}

/// Run a command to its end: what it printed, or why it failed.
fn run(command: &mut Command) -> Result<String, String> {
    let out = command
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{:?}: {e}", command.get_program()))?;
    if !out.status.success() {
        return Err(format!(
            "{:?} failed: {}",
            command.get_program(),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}
