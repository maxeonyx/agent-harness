//! A limb the brain is linked to: `harness-limb attach <limb>`, found
//! beside the brain's own executable or in the directory `--limbs` names
//! ([`program`]), run as a child whose stdin and stdout
//! are the link ([`crate::link`]) and whose stderr is why, if it fails. It
//! starts the limb if it is not running, or with `--existing`, for a limb
//! from before limbs were per machine, only attaches to one that is; the
//! limb lives on its own after that, and the brain knows nothing of it but
//! its definition and its link.
//!
//! The child leads a process group of its own, so Ctrl-C in the brain's
//! terminal reaches only the brain. The brain exiting closes the child's
//! stdin, which ends the link and nothing else.

use std::io::{self, BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};

use harness_core::id::LimbId;
use harness_face_web::Feed;
use harness_limb::BRAIN;

use crate::link::{self, Conn, Said};

/// The directory `--limbs` named, set once as the brain starts.
pub static LIMBS: OnceLock<PathBuf> = OnceLock::new();

/// The brain's database, by its real path, set once it is open: whose the
/// limbs it reaches are ([`harness_limb::BRAIN`]).
pub static DB: OnceLock<PathBuf> = OnceLock::new();

/// The `harness-limb` the brain starts: in [`LIMBS`] if it was named, so a
/// rehearsal can meet another build's limb, and beside its own otherwise.
pub fn program() -> io::Result<PathBuf> {
    match LIMBS.get() {
        Some(dir) => Ok(dir.join("harness-limb")),
        None => Ok(std::env::current_exe()?.with_file_name("harness-limb")),
    }
}

/// `harness-limb`, told whose limbs it reaches.
fn harness_limb() -> io::Result<Command> {
    let program = program()?;
    let mut command = Command::new(program);
    command.envs(DB.get().map(|db| (BRAIN, db)));
    Ok(command)
}

/// Have `limb` stopped, with its calls, by a child that ends once it has.
pub fn stop(limb: LimbId) -> io::Result<Child> {
    harness_limb()?
        .arg("stop")
        .arg(limb.to_string())
        .stdin(Stdio::null())
        .process_group(0)
        .spawn()
}

/// One link to a limb, through the `attach` child carrying it.
pub struct Process {
    child: Child,
    /// The last line it printed on stderr.
    said: Arc<Mutex<String>>,
    /// Follows what the limb says until the link ends: an error if the brain
    /// ended it, over something it could not take in.
    follower: Option<JoinHandle<io::Result<()>>>,
}

/// How a link's `attach` ended.
pub enum Ended {
    /// The limb ended the link.
    Left,
    /// `attach` failed: why. The limb could not start, or ended.
    Failed(String),
    /// The brain ended it, over something the limb said that it could not
    /// take in, and would be told again: why.
    Refused(String),
}

impl Process {
    /// Attach to `limb`, starting it unless `existing`, saying what the
    /// link says to `said` as connection `conn`, and what its calls print
    /// to `feed`.
    pub fn attach(
        limb: LimbId,
        existing: bool,
        conn: Conn,
        feed: Feed,
        said: impl Fn(Conn, Said) + Send + 'static,
    ) -> io::Result<Process> {
        let mut command = harness_limb()?;
        let mut child = command
            .arg("attach")
            .args(existing.then_some("--existing"))
            .arg(limb.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
            .map_err(|e| {
                io::Error::new(
                    e.kind(),
                    format!("{}: {e}", command.get_program().display()),
                )
            })?;
        let (Some(stdin), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            unreachable!("all three are piped");
        };
        let last = Arc::new(Mutex::new(String::new()));
        let heard = last.clone();
        thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if !line.trim().is_empty() {
                    errln!("limb {limb}: {line}");
                    *heard.lock().unwrap_or_else(|e| e.into_inner()) = line.trim().to_string();
                }
            }
        });
        let follower = thread::spawn(move || {
            let followed = link::follow(conn, stdout, stdin, &feed, &said);
            if let Err(e) = &followed {
                errln!("limb {limb}'s link: {e}");
            }
            said(conn, Said::Left);
            followed
        });
        Ok(Process {
            child,
            said: last,
            follower: Some(follower),
        })
    }

    /// The last thing it printed: why, for one that failed.
    fn last_words(&self) -> String {
        let said = self.said.lock().unwrap_or_else(|e| e.into_inner());
        match said.as_str() {
            "" => "it ended saying nothing".into(),
            said => said.to_string(),
        }
    }

    /// End the link, as the brain exiting does: the limb runs on.
    pub fn end(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    /// How it ended, once it has and all the limb said is followed.
    pub fn ended(&mut self) -> Option<Ended> {
        let status = self.child.try_wait().ok().flatten()?;
        let follower = self.follower.take_if(|f| f.is_finished())?;
        Some(match follower.join() {
            Ok(Ok(())) if status.success() => Ended::Left,
            Ok(Ok(())) => Ended::Failed(self.last_words()),
            Ok(Err(why)) => Ended::Refused(why.to_string()),
            Err(_) => Ended::Refused("the thread following it panicked".into()),
        })
    }
}
