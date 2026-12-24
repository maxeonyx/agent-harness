//! Relaunching a brain's service onto a target build, as `harness-limb
//! relaunch` does for `dev/follow` and `dev/serve`.
//!
//! Its callers run it from the build that runs, and it outlives the brain it
//! relaunches, so the judge of the new build, and the way back, never run
//! the new build's code. A build whose own relaunch is broken is relaunched
//! by a later build's, by hand. [`harness_core::build`] holds the model.
//!
//! A brain runs as the durable systemd user unit `harness-NAME.service`
//! (see [`start`]), from a build in the store `dev/build` keeps:
//! `$XDG_DATA_HOME/agent-harness/builds/COMMIT/`, its executables and
//! `roles/`, read-only and never overwritten. What the unit runs is read
//! off its process: its command line names the build's directory, the
//! database (`--db`), the port and its flags, and a relaunch starts the
//! same command line in another build's directory, or the one it is asked
//! for ([`Asked::args`]). The new build's gate in the rehearsal runs with that
//! command line's flags, so a build is never started with one it does not
//! know, and the unit's restarts run it once the new build has opened:
//! until then, and after going back, they run the build before's.
//! `NAME/build` beside the database links to the build a restart or a
//! reboot runs: the last one to open the database. `NAME/previous` links
//! to the one it took over from, and going back puts both links as they
//! were: the target `previous`, which runs with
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
//! commit) ([`allowed`]).
//! Nothing merged is undone, except by the target `previous`.
//!
//! The relaunch from the running build A onto a new build B
//! ([`relaunch`]) is drawn in this crate's docs, "A deploy". Each stage is
//! judged by A's code and by what any build shows, never by B's records. The
//! rehearsal, while A serves on ([`rehearse`]):
//!
//! - B's gate on the live database, only reading it, which leaves a seed of
//!   B's fold if there is none (`--check`, [`check`]);
//! - B's page, served read-only and opened in headless Chrome at its map and
//!   each live chat: no exception, page error or control without a name, and
//!   no more than 30k DOM nodes ([`look`]);
//! - the sign-in, read alike by A and B;
//! - two scratch brains of B, one through A's limb and one through B's own:
//!   a spawn, whose `bash` writes a token, and a copy of it that A checks,
//!   then A's limb moving onto B's in place while a `bash` runs on it
//!   ([`round_trip`], [`moves`]);
//! - A folding what they wrote ([`readback`]).
//!
//! A build from before handovers is stopped before B starts; any later one
//! serves read-only until B has opened, then exits once its dictations end.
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
//!
//! Max's agents wait only for the takeover: A's drain, and B opening. B
//! opens from a seed of its own fold: A's, when both fold alike; else the
//! one its rehearsal left, which folded every record while A served
//! ([`adopt`]). So a relaunch stops them as briefly whatever it changes. B
//! writes only a file beside the database, and A names it a seed: until B
//! has opened, only A's code writes the database.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::os::fd::AsRawFd;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use harness_core::build::{BuildId, Pathway, Start, Through};
use harness_core::schema;
use harness_provider::Login;
use harness_runtime::{Cancel, MARK};
use harness_store::{Store, Written};
use harness_substrate::Open;
use serde_json::json;

/// How long a candidate gets to open the live database, from the moment the
/// running brain is asked to hand over, before it is killed. That brain
/// drains for 300 s at most (`harness_program::policy::DRAIN`), and the
/// candidate opens in seconds from a seed, but with none that loads folds
/// every record (40 to 390 s on the work brain under load, Dec 2026). It is
/// the longest Max's agents wait before the build before is started again.
const OPENING: Duration = Duration::from_secs(15 * 60);
/// How long an opened build is watched, so that its process ending goes
/// back to the build before.
const WINDOW: Duration = Duration::from_secs(3 * 60);
/// How long a scratch brain gets to serve, and then to make its round trip.
const ROUND_TRIP: Duration = Duration::from_secs(90);
/// How long the rehearsal's page gets to open the live chats, most
/// recently active first; the rest are left unopened, and it says how many.
/// At about a second a chat it opens the ones he is using.
const PAGE: Duration = Duration::from_secs(30);
/// How many times the rehearsal looks at the page before this machine can't
/// check it. On a Windows host, a connection to a server in its Linux VM is
/// now and then accepted and never carried (the VM's kernel finds no
/// contiguous memory for its socket), and others are reset with it. That
/// comes in bursts of a few minutes, and a look that meets one takes about
/// one.
const LOOKS: usize = 5;
/// The most of what is wrong with a page that a refusal lists.
const LISTED: usize = 20;
/// The most DOM nodes the rehearsal's page may hold at any address it
/// opens: a count, so it reads alike on a loaded machine and an idle one,
/// where how long its thread was held does not. On work's database on
/// 22 Dec, cf6435b's map held 2.5k and its five live chats 3.3k to 4.6k;
/// 9f95ece, whose page drew a chat's whole history and held its thread
/// for about 10 s, held 128k in Information management design. 30k sits
/// about midway between the two by ratio, 6 times today's biggest chat.
const NODES: u64 = 30_000;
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
    /// The build it took over from, while that is stored.
    previous: Option<PathBuf>,
    /// Whether it can hand over ([`Start::HANDOVER`]): its unit gave it a
    /// socket to say who its main process is.
    hands_over: bool,
}

impl Running {
    /// Read off its process.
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
        let hands_over = std::fs::read(format!("/proc/{pid}/environ")).is_ok_and(|env| {
            env.split(|b| *b == 0)
                .any(|v| v.starts_with(b"NOTIFY_SOCKET="))
        });
        Ok(Running {
            unit: unit.into(),
            argv,
            previous: std::fs::canonicalize(db.with_file_name("previous")).ok(),
            build,
            commit,
            db,
            pid,
            hands_over,
        })
    }

    /// `build`'s brain with `args`, or with this one's flags: a path under
    /// this build's directory or the `build` link names `build`'s. It
    /// keeps this brain's database, and names the login's where it is
    /// ([`Login::file`]), for a build that only looks where it is told.
    fn command(&self, args: Option<&[String]>, build: &Path) -> Result<Vec<String>, String> {
        let args = args.unwrap_or(self.argv.get(1..).unwrap_or_default());
        let link = self.data().join("build");
        let new = build.to_string_lossy();
        let mut argv: Vec<String> = std::iter::once(build.join("bin/harness-brain"))
            .map(|exe| exe.to_string_lossy().into_owned())
            .chain(args.iter().map(|a| {
                let a = rebase(a, &link.to_string_lossy(), &new);
                rebase(&a, &self.build.to_string_lossy(), &new)
            }))
            .collect();
        if let Some(at) = argv.iter().position(|a| a == "--login")
            && let Some(login) = argv.get_mut(at + 1)
        {
            let file = Login::at(PathBuf::from(&*login)).file();
            *login = (file.map_err(|e| e.to_string())?)
                .to_string_lossy()
                .into_owned();
        }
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
}

/// How a relaunch ended: the stage it reached, in words.
#[derive(Debug)]
pub enum Ended {
    /// Refused before the running build was stopped: nothing changed.
    Refused(String),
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
    /// The stage, as `dev/follow` reads it off the last line said.
    pub fn stage(&self) -> &'static str {
        match self {
            Ended::Refused(_) => "refused at rehearsal",
            Ended::Failed(_) => "failed its gate",
            Ended::Opened(_) => "opened",
            Ended::WentBack(_) => "went back",
        }
    }

    pub fn words(&self) -> &str {
        match self {
            Ended::Refused(w) | Ended::Failed(w) | Ended::Opened(w) | Ended::WentBack(w) => w,
        }
    }
}

/// Relaunch `unit` onto the build `asked` targets: rehearse it beside the running build, then start it as a
/// candidate on the live database, then watch it for a window and go back
/// if its process ends. Returns once, after the window or at the stage
/// that ended it.
pub fn relaunch(unit: &str, asked: &Asked, say: &dyn Fn(&str)) -> Ended {
    let (_lock, old, next, one_way) = match prepare(unit, asked, say) {
        Ok(prepared) => prepared,
        Err(why) => {
            return Ended::Refused(format!("{why}\nNothing changed: {unit} was never stopped."));
        }
    };
    let build = build_of(&next);
    let commit = name(&build);
    let since = SystemTime::now();
    let before = std::fs::symlink_metadata(old.data().join("build"))
        .ok()
        .map(|m| m.ino());
    let mut candidate = next.clone();
    candidate.push(Start::FLAG.into());
    // The unit's main process until the candidate has opened.
    let asked = if old.hands_over {
        say(&format!(
            "handing {unit} over from {} to {commit}: its requests in flight drain, then \
             {commit} gates on its listener, and the face serves throughout",
            old.commit
        ));
        hand_over(unit, &old, &candidate).map(|()| old.pid)
    } else {
        say(&format!(
            "stopping {unit} on {}: its requests in flight drain first",
            old.commit
        ));
        if let Err(why) = stop(unit) {
            return Ended::Failed(format!("{unit} would not stop: {why}"));
        }
        say(&format!("starting {commit} on {unit} as a candidate"));
        if let Err(why) = start(unit, &old.argv, &candidate) {
            let again = match start(unit, &old.argv, &old.argv) {
                Ok(()) => format!("{unit} runs {} again", old.commit),
                Err(e) => format!("nor would {} start again: {e}", old.commit),
            };
            return Ended::Failed(format!("{commit} would not start ({why}); {again}."));
        }
        Ok(started(unit, &build.join("bin/harness-brain"), old.pid))
    };
    let opened = asked.and_then(|main| open(unit, &old, &build, before, main, since));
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
        .and_then(|()| reread(unit))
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
            back(unit, &old)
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

/// Everything before the running brain is stopped: the refusals, the
/// build and the rehearsal. The lock held until the relaunch ends, the
/// running brain, the new build's command line, and what the result says
/// of a one-way relaunch it was asked to make.
fn prepare(
    unit: &str,
    asked: &Asked,
    say: &dyn Fn(&str),
) -> Result<(File, Running, Vec<String>, String), String> {
    let mut old = Running::of(unit)?;
    let lock = lock(&old.data().join("relaunch.lock"))?
        .ok_or_else(|| format!("a relaunch of {unit} is under way; wait for it to end"))?;
    if let Err(why) = separate(&mut old, say) {
        say(&format!("moving the login out of {unit}'s database: {why}"));
    }
    let build = target(&old, &asked.target, say)?;
    let next = old.command(asked.args.as_deref(), &build)?;
    let commit = name(&build);
    let help = run(Command::new(build.join("bin/harness-brain")).arg("--help"))?;
    if !help.contains(Start::FLAG) {
        return Err(format!(
            "{commit}'s harness-brain does not know `{}`, so it would open with no gate",
            Start::FLAG
        ));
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
                return Err(format!(
                    "this relaunch would be one-way: {} could not read what {commit} wrote in the \
                     rehearsal ({unread}), so going back after {commit} opens would skip those \
                     records and may run a call a second time. That is risky: don't deploy it. Go \
                     back to the design and make the change one {} can read back. Only if one-way \
                     cannot be avoided, relaunch with `--one-way`",
                    old.commit, old.commit
                ));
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

/// Move the login out of `old`'s database, if it is told to keep it there
/// ([`Login::separate`]), so that nothing that reads or copies the records
/// comes upon it, and name its new place on the unit's command line. Only the
/// running build's own relaunch may: a build that doesn't follow the move
/// would be signed out.
fn separate(old: &mut Running, say: &dyn Fn(&str)) -> Result<(), String> {
    let ours = std::env::current_exe().is_ok_and(|exe| exe.starts_with(&old.build));
    if !ours || flag(&old.argv, "--login").map(Path::new) != Some(&old.db) {
        return Ok(());
    }
    let done = Login::at(old.db.clone()).separate();
    let argv = old.command(None, &old.build)?;
    if argv != old.argv {
        old.argv = argv;
        unit_file(&old.unit, &old.argv).and_then(|()| reread(&old.unit))?;
        say("the login has a database of its own now, login.sqlite");
    }
    done.map_err(|e| e.to_string())
}

/// A state a build folded, in its file beside the database.
struct Folded {
    written: Written,
    fold: String,
}

impl Folded {
    /// Read off the line `--check --keep-seed` prints: `seed: RECORD DIGEST FOLD`.
    fn said(line: &str) -> Option<Folded> {
        let mut words = line.strip_prefix("seed: ")?.split_whitespace();
        Some(Folded {
            written: Written {
                n: words.next()?.parse().ok()?,
                id: words.next()?.parse().ok()?,
            },
            fold: words.next()?.to_owned(),
        })
    }
}

/// Name what the new build folded a seed, beside `old`'s own, as soon as it
/// is whole, since `old` deletes files that no seed names, so that its
/// candidate folds only the records since. Without it the candidate folds
/// every record: it costs time, not the relaunch, so it is only said.
fn adopt(old: &Running, seed: &Folded, say: &dyn Fn(&str)) {
    let named =
        run(Command::new(old.build.join("bin/harness-brain")).arg("--fold")).and_then(|running| {
            Store::open(&old.db)
                .and_then(|store| store.name(&seed.written, &seed.fold, Some(&running)))
                .map_err(|e| e.to_string())
        });
    if let Err(why) = named {
        say(&format!(
            "the state it folded is not kept, so it folds every record again as it opens: {why}"
        ));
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
) -> Result<Vec<String>, String> {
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
    let seeds = help.contains("--keep-seed");
    let done = rehearse_in(&dir, next, running, &checks, seeds, say);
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
    seeds: bool,
    say: &dyn Fn(&str),
) -> Result<Vec<String>, String> {
    let build = &build_of(next);
    let commit = name(build);
    let next_login = flag(next, "--login");
    let login: Vec<&str> = next_login.map(|l| vec!["--login", l]).unwrap_or_default();
    let page = checks(Pathway::Page);
    let said = check(dir, next, running, page, seeds, say)?;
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
            return Err(format!(
                "{}: {} reads the login as signed in: {ours}, and {commit} as {}",
                Pathway::SignIn,
                running.commit,
                theirs.map_or("nothing: it printed no `signed in:` line".into(), |t| {
                    format!("signed in: {t}")
                })
            ));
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
        let mark = format!("rehearsal_{}", std::process::id());
        let new = build.join("bin");
        let onto = (through == Through::Running).then_some(new.as_path());
        let done = round_trip(&at, build, &limbs, onto, &login, &mark);
        end(&mark, say);
        done.map_err(|why| format!("{pathway}: {commit}'s scratch brain {why}"))?;
        skipped.extend(readback(&at.join("scratch.sqlite"))?);
    }
    Ok(skipped)
}

/// Run the gate of the command line `next` on `running`'s live database,
/// which it only reads, with its flags but its database and port, taking the
/// state it folded as a seed if it `seeds` ([`adopt`]), then, with `page`, open the page it serves read-only in headless Chrome ([`look`]), and stop it: what it printed,
/// or why it failed. Its stderr, its log, is kept in `dir`.
fn check(
    dir: &Path,
    next: &[String],
    running: &Running,
    page: bool,
    seeds: bool,
    say: &dyn Fn(&str),
) -> Result<String, String> {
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
        .arg(&running.db)
        .args(page.then_some("--serve"))
        .args(seeds.then_some("--keep-seed"))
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
            if let Some(seed) = Folded::said(&line) {
                adopt(running, &seed, say);
            }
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
        return Err(format!(
            "{commit} failed its gate on the database:\n{}",
            why.trim()
        ));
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
    let log = || std::fs::read_to_string(&errors).unwrap_or_default();
    // Each look is judged on its own: what an earlier one, which said nothing
    // sure of the build, made the page report is not counted.
    let mut before = log().len();
    let mut looked = look(url, &dir.join("chrome"), say);
    for _ in 1..LOOKS {
        let Err(why) = &looked else { break };
        say(&format!("{}: looking again: {why}", Pathway::Page));
        before = log().len();
        looked = look(url, &dir.join("chrome"), say);
    }
    stop(&mut child);
    let pathway = Pathway::Page;
    let mut looked = looked.map_err(|why| {
        format!("{pathway}: this machine can't check {commit}'s page now, so the build is not judged: looked {LOOKS} times, and {why}")
    })?;
    // What the page reported to its brain, as `dev/drive.mjs` fails a demo
    // on: the line face-web's `PageReport` writes, which
    // `dev/log-lines.mjs` classifies as a page error.
    let log = log();
    looked.wrong.extend(
        log.get(before..)
            .unwrap_or(&log)
            .lines()
            .filter(|l| l.starts_with("harness-brain: page error in tab "))
            .map(|l| format!("its brain logged: {l}")),
    );
    let opened = format!(
        "opened at its map and {} of its {} live chats{}",
        looked.opened,
        looked.live,
        match looked.live - looked.opened {
            0 => String::new(),
            unopened => format!(
                " (the {unopened} least recently active were not opened in the {}s it gets)",
                PAGE.as_secs()
            ),
        }
    );
    let (nodes, tree, held) = (&looked.nodes, &looked.tree_bytes, &looked.held);
    let measured = format!(
        "at most {} DOM nodes (the limit is {NODES}), {}; an accessibility tree of at most {:.1} MB, {}; {}",
        nodes.0,
        nodes.1,
        tree.0 as f64 / 1e6,
        tree.1,
        match held.0.as_millis() {
            0 => "no task over 50 ms".to_owned(),
            ms => format!("a longest task of {ms} ms, {}", held.1),
        }
    );
    if looked.wrong.is_empty() {
        say(&format!(
            "{pathway}: {commit}'s page {opened}: no exception, page error or control without a name; {measured}"
        ));
        return Ok(said);
    }
    let more = looked.wrong.len().saturating_sub(LISTED);
    looked.wrong.truncate(LISTED);
    if more > 0 {
        looked.wrong.push(format!("and {more} more"));
    }
    Err(format!(
        "{pathway}: {commit}'s page is bad: {opened}, served read-only on the database, and:\n  {}\n{measured}",
        looked.wrong.join("\n  ")
    ))
}

/// What the rehearsal's page showed: what is wrong, each with where; how
/// many live chats it opened of how many; and at which address it was
/// biggest, by each measure, with where.
struct Looked {
    wrong: Vec<String>,
    opened: usize,
    live: usize,
    nodes: (u64, String),
    tree_bytes: (usize, String),
    held: (Duration, String),
}

/// The live chats of the page's own view (`/view`): each task row with no
/// outcome yet, most recently active first, as `[id, name]`.
const LIVE: &str = r#"fetch("/view")
  .then((r) => r.ok ? r.json() : Promise.reject(new Error(`/view: HTTP ${r.status}`)))
  .then((v) => Object.values(v.rows).flatMap((r) => r.Task?.outcome === null ? [r.Task] : [])
    .map((t) => ({ t, at: Math.max(t.ended ?? 0, t.created.seq) }))
    .sort((a, b) => b.at - a.at)
    .map(({ t }) => [t.id, t.name ?? ""]))"#;

/// Open the page at `url` in a headless browser, at its map and then at each
/// live chat, most recently active first, for as long as [`PAGE`] allows:
/// what is wrong there, each thing once, with where it was first seen, an
/// address over [`NODES`] included, and its biggest. Or why this machine
/// can't run the browser now, or what it asked failed on the way, which says
/// nothing sure of the build.
fn look(url: &str, profile: &Path, say: &dyn Fn(&str)) -> Result<Looked, String> {
    let page = harness_limb_browser::Page::launch(profile)?;
    let mut wrong: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut nodes = (0, String::new());
    let mut tree_bytes = (0, String::new());
    let mut held = (Duration::ZERO, String::new());
    let mut note = |at: &str, opened: harness_limb_browser::Opened| {
        let mut found = opened.wrong;
        if opened.nodes > NODES {
            found.push(format!(
                "{} DOM nodes, over the rehearsal's limit of {NODES}",
                opened.nodes
            ));
        }
        for found in found {
            if seen.insert(found.clone()) {
                wrong.push(format!("{at}: {found}"));
            }
        }
        if opened.nodes > nodes.0 {
            nodes = (opened.nodes, at.to_owned());
        }
        if opened.tree_bytes > tree_bytes.0 {
            tree_bytes = (opened.tree_bytes, at.to_owned());
        }
        if opened.held > held.0 {
            held = (opened.held, at.to_owned());
        }
    };
    // A command that failed says why: one not answered in time is a machine
    // too loaded to answer or a page holding its thread, and a connection
    // closed is a browser that ended, or a way to the page that broke. A false refusal blamed on the page
    // holds deploys as surely as a true one, so it is the machine's.
    let failed = |at: &str, why: String| format!("{at}, {why}");
    let map = page
        .open(&format!("{url}/"))
        .map_err(|why| failed("at its map", why))?;
    note("at its map", map);
    let started = Instant::now();
    let listed = page
        .eval(LIVE)
        .map_err(|why| failed("listing its live chats", why))?;
    let (live, unlisted): (Vec<(String, String)>, _) = match listed.and_then(|live| {
        serde_json::from_value(live).map_err(|e| format!("its /view's live chats: {e}"))
    }) {
        Ok(live) => (live, None),
        Err(why) => (Vec::new(), Some(format!("listing its live chats: {why}"))),
    };
    say(&format!(
        "{}: opening each of its {} live chats in the page",
        Pathway::Page,
        live.len()
    ));
    let mut opened = 0;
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
        note(&at, found);
        opened += 1;
    }
    wrong.extend(unlisted);
    Ok(Looked {
        wrong,
        opened,
        live: live.len(),
        nodes,
        tree_bytes,
        held,
    })
}

/// What this build, the running one, could not read of the database at
/// `db`: each record it skips, by its position and why.
fn readback(db: &Path) -> Result<Vec<String>, String> {
    let store = Store::read(db).map_err(|e| format!("{}: {e}", db.display()))?;
    // Under a fold that no seed is of, so every record is folded: a scratch
    // brain that folds as this build does leaves seeds of this one's fold.
    let (_, opened) = schema::Brain::open(store.replica(), store, "readback", Open::Seeded)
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
    let call =
        json!({ "command": "echo > begun; sleep 5 && echo done > ended", "background": "moving" });
    let log_path = scratch.dir.join("scratch.log");
    scratch.chat(port, ws, &format!("tool bash {call}\nsay started"))?;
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
            .env(format!("{MARK}{}", self.mark), "1")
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
                .env(format!("{MARK}{}", self.mark), "1")
                .stdin(Stdio::null())
                .output()
                .map_err(|e| format!("could not be acted on: {e}"))?;
            if chat.status.success() {
                return Ok(());
            }
            let refused = String::from_utf8_lossy(&chat.stdout);
            if !refused.contains("no role engineer") || Instant::now() > until {
                let failed = String::from_utf8_lossy(&chat.stderr);
                let why = format!("{refused}{failed}");
                return Err(format!("refused a chat: {}", why.trim()));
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

/// End every process carrying `mark`: SIGTERM, and SIGKILL to what is
/// left after 10 s. One that won't end is said and left: it is no fault of
/// the build rehearsed.
fn end(mark: &str, say: &dyn Fn(&str)) {
    let until = Instant::now() + Duration::from_secs(10);
    let marked = || harness_runtime::marked(mark);
    let ended = (Cancel::new().waiter()).and_then(|mut waiter| {
        harness_runtime::end(&mut waiter, until, Some(libc::SIGTERM), marked, || None)
    });
    match ended {
        Ok(ended) => ended.survivors.iter().for_each(|m| {
            say(&format!(
                "the rehearsal's process {} outlived SIGKILL: {}",
                m.pid, m.command
            ));
        }),
        Err(e) => say(&format!(
            "the rehearsal's processes could not be ended: {e}"
        )),
    }
}

/// Wait for the candidate in `build` to open: it has linked itself
/// ([`linked`]). Its process, which is then the unit's main one, or why it
/// did not open: the unit's main process until then, `main`, ended (the
/// candidate's own, or the brain before's, which ends if its candidate
/// does), or [`OPENING`] passed and it was killed, and all the unit runs
/// with it.
fn open(
    unit: &str,
    old: &Running,
    build: &Path,
    before: Option<u64>,
    main: u32,
    since: SystemTime,
) -> Result<u32, String> {
    let link = old.data().join("build");
    let opened = || linked(&link, build, before);
    let until = Instant::now() + OPENING;
    loop {
        if opened() {
            return match started(unit, &build.join("bin/harness-brain"), old.pid) {
                0 => Err("it opened, but the unit never named it its main process".into()),
                pid => Ok(pid),
            };
        }
        // The candidate links itself before it names itself the main
        // process, so a main process that changed since a look at the link
        // is the candidate's only if the link names it now.
        if main_pid(unit).is_ok_and(|now| now != Some(main)) && !opened() {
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

/// Have the brain `old` hand `unit` over to the `candidate` command line:
/// name it in [`Start::HANDOVER`] and signal that brain, which drains and
/// starts it.
fn hand_over(unit: &str, old: &Running, candidate: &[String]) -> Result<(), String> {
    let asked = json!({ "argv": candidate });
    write(&old.data().join(Start::HANDOVER), &asked.to_string())?;
    systemctl(&["kill", "--kill-whom=main", "-s", "SIGUSR2", unit]).map(|_| ())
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
/// drain (it is not trusted), point the links `build` and `previous` where
/// they pointed before, and start the old build, as an installed start, which is never refused: it folds
/// what it can of what the new build wrote, and skips and logs the rest.
/// What it says is how it went.
fn back(unit: &str, old: &Running) -> String {
    let _ = systemctl(&["kill", "--kill-whom=main", "-s", "SIGKILL", unit]);
    let _ = systemctl(&["stop", unit]);
    let previous = old.data().join("previous");
    let relinked = link(&old.data().join("build"), &old.build).and_then(|()| match &old.previous {
        Some(build) => link(&previous, build),
        None => std::fs::remove_file(&previous)
            .or_else(|e| match e.kind() {
                std::io::ErrorKind::NotFound => Ok(()),
                _ => Err(e),
            })
            .map_err(|e| format!("{}: {e}", previous.display())),
    });
    match relinked.and_then(|()| start(unit, &old.argv, &old.argv)) {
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
fn target(old: &Running, target: &str, say: &dyn Fn(&str)) -> Result<PathBuf, String> {
    if target == "previous" {
        return (old.previous.clone())
            .ok_or_else(|| format!("{} has run no build before {}", old.unit, old.commit));
    }
    let (builder, main) = source(old, (target != "main").then_some(target), say)?;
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
    build(&[&full], say)
}

/// Whether a relaunch of `old` may take `commit`, with `main` at `main`:
/// one that contains all of `main`, which undoes nothing merged; one on
/// `main` that descends from the build `old` runs, which undoes nothing
/// that runs, so a follower can move to main's newest commit that passed
/// its checks, or to the commit before a one-way change. Any other would
/// undo merged work, which only the target `previous` does.
fn allowed(source: &Path, main: &str, old: &Running, commit: &str) -> Result<(), String> {
    if descends(source, main, commit)? {
        return Ok(());
    }
    let on_main = descends(source, commit, main)?;
    if on_main && descends(source, &old.commit, commit)? {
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

/// Start `unit` running `argv`, an installed build's brain; its restarts
/// run `restarts`, an installed build's brain too ([`unit_file`]). This one
/// start runs `argv` itself, through a drop-in in `$XDG_RUNTIME_DIR` that
/// is deleted once it has started.
pub fn start(unit: &str, restarts: &[String], argv: &[String]) -> Result<(), String> {
    unit_file(unit, restarts)?;
    let once = runtime().join(format!("systemd/user/{unit}.d/start.conf"));
    write(
        &once,
        &format!("[Service]\nExecStart=\nExecStart={}\n", exec_line(argv)),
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
///
/// It runs outside `harness.slice`, the agents' commands' slice and their
/// cap, yet is part of it: `systemctl --user stop harness.slice` stops the
/// whole harness, not only the commands, which its agents would start again.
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
            "[Unit]\nDescription=agent-harness brain {name}\nPartOf=harness.slice\n\n\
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

/// Write `text` to `path`, unless that is what it holds.
fn write(path: &Path, text: &str) -> Result<(), String> {
    if std::fs::read_to_string(path).is_ok_and(|held| held == text) {
        return Ok(());
    }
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

/// Have systemd read `unit`'s file again, if it changed since it last did.
/// While it reloads, the user manager answers nobody: no agent's command
/// can start.
fn reread(unit: &str) -> Result<(), String> {
    if systemctl(&["show", "-p", "NeedDaemonReload", "--value", unit])? != "no" {
        systemctl(&["daemon-reload"])?;
    }
    Ok(())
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
