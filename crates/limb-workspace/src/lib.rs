//! The workspace tool set: file tools in any directory on the limb's
//! machine, the `shell` set that is part of it, and the `config` set of Max's own instructions and skills
//! ([`config`]).
//!
//! **Concept.** One [`Workspace`] per limb serves every working directory
//! its agents have ([`harness_core::limb::Workdir`]). It runs the file
//! tools (`read`, `write`) and the shell's `bash` (see [`tools`]),
//! which are two sets, since a role may hold the files alone, and one
//! [`Workspace`], since a command changes files. They run as [`harness_core::call::Call`]s, each in its caller's
//! directory (the row's `dir`), and its files are resources of kind `file`,
//! named by absolute canonical path, so two directories that nest see each
//! other's writes: a read's result observes the version it returned, a
//! write's the version it produced, and a write whose caller saw the file
//! before it changed is [refused](Outcome::Refused) before it touches
//! anything. Over a file its caller never saw, a write goes ahead and says
//! what it replaced. The refusal shows the file as a read would, which
//! counts as seeing it, so a retry written after it goes through. An edit
//! is checked by its text alone: each `old` must match. One made on a
//! stale view does not count as seeing the file it made, so a later write
//! on that view is still refused. Forks and siblings share a
//! directory; the notices and refusals are how they coordinate in it.
//!
//! Each directory the brain asks for ([`LimbRow::Workdir`]) is made ready on
//! a thread of its own (made, or cloned for its agent's branch), and the
//! limb says what it found as `Fact::Workdir`: its instructions, or why it
//! cannot be made, which fails only the agents starting there. It states
//! them again on each new link and whenever they change.
//!
//! What it keeps is per limb, not per directory: one table of the
//! resources live contexts have seen, rescanned after every call (`stat`
//! first, reading only what moved), so a command's writes, or Max's in his
//! editor, reach the contexts that read them; per agent, what its own calls
//! did ([`Own`]); and one lock held across a file tool's check and its
//! write. A change a rescan finds is the work of a command that was running
//! at the file's time ([`Command`]), whichever call's
//! rescan finds it, and its caller has seen what it made. To everyone else
//! who saw the file, it is a notice.
//!
//! Every command runs in a systemd scope of its own in its agent's slice
//! ([`harness_limb::scope`]), and ends, with everything it started, when
//! its call does. All of them yield to the harness itself
//! ([`shell::yield_to_the_harness`]): Max's page never waits on a build.
//! What an agent runs with `nice` yields to every other agent ([`nice`]).
//!
//! Access control is the definition and nothing else: the limb has no
//! prompts and no checks on what a command may touch, or on where a file
//! is. A role either holds a set or does not.
//!
//! **Vision.** No permission prompts; process trees owned by their call;
//! interrupted calls whose outcome is unknown kept distinct from failed
//! ones (critique §5); "trunc (head + tail + grep for avoiding context
//! overload) [...] use it by default for commands", with what it leaves
//! out kept where the agent can read it ([`trunc`]); the shared-workspace
//! race.
//!
//! The agent chooses what survives truncation; the
//! stale-write check costs the model nothing, because the brain sends what
//! the context has observed; and a limb that outlives the brain can still
//! say how a call ended.

#[macro_use]
extern crate harness_runtime;

pub mod config;
mod files;
mod git;
mod keyring;
mod nice;
pub mod path;
mod record;
mod shell;
mod tools;
mod trunc;

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs;
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime};

pub use files::{PDF, read_pdf};
use harness_core::call::{Call, Caller, Outcome, Owner};
use harness_core::fact::{Batch, Fact};
use harness_core::id::{CallId, Digest, TaskId};
pub use harness_core::limb::WORKSPACE;
use harness_core::limb::{
    self, Branch, Instruction, LimbKey, LimbRow, Moved, Offer, Prepared, SHELL,
};
use harness_core::resource::{Observation, ResourceKey, Version};
use harness_limb::{
    Limit, Opening, Ran, Report, Rows, Running, ToolSet, Voice, guard, lock, scope,
};
use harness_substrate::Time;
use serde::{Deserialize, Serialize};

use crate::record::{Marks, Outputs};

/// The resource kinds this set owns.
const FILE: &str = "file";
/// What a command had printed when it reached its time limit, named by its
/// call: read by `harness_program::limit`.
const OUTPUT: &str = "output";
const INSTRUCTIONS: &str = "instructions";

/// Open the workspace set: it has no settings of its own. Ends what an
/// earlier instance's commands left running, other than the commands that
/// moved with it from an earlier image, and takes on what each agent's own
/// calls did, which it carried.
pub fn open(_offer: &Offer, opening: &Opening) -> Result<Arc<dyn ToolSet>, String> {
    let state = &opening.state;
    let own = match opening.carried.as_deref() {
        Some(carried) if !carried.is_empty() => carried_own(carried)?,
        _ => HashMap::new(),
    };
    let inner = Inner {
        voice: opening.voice.clone(),
        marks: Marks::open(state.join("running")).map_err(|e| e.to_string())?,
        outputs: Outputs::open(state.join("outputs")).map_err(|e| e.to_string())?,
        dirs: Mutex::default(),
        agents: Mutex::default(),
        own: Mutex::new(own),
        commands: Mutex::default(),
        watched: Mutex::default(),
        files: Mutex::default(),
    };
    path::open(&state.join("bin"));
    // An instance that was killed mid-command left its processes running,
    // each marked with its call's name, in its call's scope.
    match inner.marks.orphans() {
        Ok(orphans) => {
            for (call, name) in orphans {
                if opening.moved.contains(&call) {
                    continue;
                }
                let ended = match name.as_str() {
                    // A build that named it by its id alone started it.
                    "" => shell::end_orphan(&call.to_string()),
                    name if name == inner.voice.name(call) => shell::end_orphan(name),
                    // This state is a copy of another limb's, whose it is.
                    _ => Ok(()),
                };
                if let Err(e) = ended {
                    errln!("ending what call {call} left running: {e}");
                }
                inner.marks.ran(call);
            }
        }
        Err(e) => errln!("the commands an earlier instance left running: {e}"),
    }
    shell::yield_to_the_harness();
    if let Err(e) = scope::end_unused() {
        errln!("agents' slices stay when nothing is in them: {e}");
    }
    let inner = Arc::new(inner);
    looking(WORKSPACE, &inner, Inner::restate_changed)?;
    Ok(Arc::new(Workspace { inner }))
}

/// How often a set looks at what a new root renders of it, for what changed
/// outside its calls, such as Max's edits.
const LOOK: Duration = Duration::from_secs(2);

/// Have `set`, named `name`, `look` every [`LOOK`] while it is open.
fn looking<T: Send + Sync + 'static>(
    name: &'static str,
    set: &Arc<T>,
    look: fn(&T),
) -> Result<(), String> {
    let set = Arc::downgrade(set);
    thread::Builder::new()
        .name(format!("{name}-look"))
        .spawn(move || {
            loop {
                thread::sleep(LOOK);
                let Some(set) = set.upgrade() else { return };
                if let Err(why) = guard(|| look(&set)) {
                    errln!("the tool set `{name}`, looking for changes: {why}");
                }
            }
        })
        .map(|_| ())
        .map_err(|e| format!("cannot start looking for changes: {e}"))
}

/// The workspace's [`harness_limb::Check`]: whether this build reads what
/// another build's workspace carried, and the `bash` calls that moved.
pub fn check(_offer: &Offer, state: &str, moved: &[&Moved]) -> Result<(), String> {
    if !state.is_empty() {
        carried_own(state)?;
    }
    for m in moved {
        if m.call.tool != "bash" {
            return Err(format!("the `{}` call {} cannot move", m.call.tool, m.id));
        }
        let moved: MovedCall = serde_json::from_str(&m.state)
            .map_err(|e| format!("what the call {} carried: {e}", m.id))?;
        shell::check(&moved.command)
            .map_err(|e| format!("what the command of call {} carried: {e}", m.id))?;
    }
    Ok(())
}

/// What each task's own calls did, as a workspace carried it.
fn carried_own(state: &str) -> Result<HashMap<TaskId, Own>, String> {
    let own: Vec<(TaskId, Own)> =
        serde_json::from_str(state).map_err(|e| format!("what its agents' own calls did: {e}"))?;
    Ok(own.into_iter().collect())
}

/// What a workspace call carries onto another build: when it began, and
/// what it had made and its command carried.
#[derive(Serialize, Deserialize)]
struct MovedCall {
    started: SystemTime,
    #[serde(default)]
    made: Vec<Observation>,
    command: String,
}

/// The workspace set of one limb.
pub struct Workspace {
    inner: Arc<Inner>,
}

struct Inner {
    voice: Arc<Voice>,
    marks: Marks,
    outputs: Outputs,
    /// Each directory the brain asks for, by the name it gave.
    dirs: Mutex<BTreeMap<PathBuf, Dir>>,
    /// The agents working in each directory, by name, which their commands'
    /// scopes say.
    agents: Mutex<BTreeMap<PathBuf, BTreeMap<TaskId, String>>>,
    /// What each task's own calls did, so that it is not refused for it.
    own: Mutex<HashMap<TaskId, Own>>,
    /// The commands running now.
    commands: Mutex<HashMap<CallId, Command>>,
    /// The resources the brain asked to hear about, as last seen.
    watched: Mutex<HashMap<ResourceKey, Seen>>,
    /// Held across a file tool's check and its write, so two calls cannot
    /// both pass the check on one version.
    files: Mutex<()>,
}

/// A directory the brain asked for.
#[derive(Clone)]
enum Dir {
    Preparing,
    Ready {
        /// Where it is: absolute and canonical.
        root: PathBuf,
        branch: Option<Branch>,
        /// As last stated.
        instructions: Vec<Instruction>,
    },
    Failed,
}

/// A resource as the rescan last saw it.
#[derive(Clone)]
struct Seen {
    version: Version,
    /// The file's identity and times, which unchanged mean its bytes are.
    stat: Option<Stat>,
    changed: Option<Changed>,
}

/// When a file last changed, and where and by what name ([`changed`]).
#[derive(Clone)]
struct Changed {
    at: SystemTime,
    name: String,
    /// The root of the repository it is in, if it is in one.
    repo: Option<PathBuf>,
}

/// A command running, for what it makes ([`makers`]).
struct Command {
    /// The agent whose own call it is.
    task: Option<TaskId>,
    started: SystemTime,
    /// Its agent's directory, where it starts.
    dir: Option<PathBuf>,
    /// Its input, whose words name the files it means to change.
    input: String,
    /// It was started in the background.
    background: bool,
    /// Lifted once it moves there, or to Max.
    limit: Limit,
    /// The resources its caller has seen: only of these is what it made
    /// anything to tell its caller.
    knows: HashSet<ResourceKey>,
    /// What it has made so far, latest last.
    made: Vec<Observation>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Stat {
    dev: u64,
    ino: u64,
    len: u64,
    mtime: (i64, i64),
    ctime: (i64, i64),
}

impl Stat {
    fn of(meta: &fs::Metadata) -> Stat {
        Stat {
            dev: meta.dev(),
            ino: meta.ino(),
            len: meta.len(),
            mtime: (meta.mtime(), meta.mtime_nsec()),
            ctime: (meta.ctime(), meta.ctime_nsec()),
        }
    }
}

impl ToolSet for Workspace {
    fn describe(&self) -> limb::ToolSet {
        self.inner.set(WORKSPACE, tools::FILES, tools::files())
    }

    fn parts(&self) -> Vec<limb::ToolSet> {
        vec![self.inner.set(SHELL, tools::SHELL, vec![tools::bash()])]
    }

    /// Make each new directory ready, on a thread of its own, and forget
    /// those no longer asked for. One whose agents have all changed is new:
    /// the brain stopped asking for it between two views, and waits to hear
    /// of it again. A new link hears each again, and a directory that could
    /// not be made is tried again.
    fn apply(&self, rows: &Rows, connected: bool) {
        let inner = &self.inner;
        let mut wanted = BTreeMap::new();
        let mut agents = BTreeMap::new();
        for (key, row) in &rows.rows {
            if let (LimbKey::Workdir(dir), LimbRow::Workdir { branch, agents: a }) = (key, row) {
                wanted.insert(dir.clone(), branch.clone());
                agents.insert(dir.clone(), a.clone());
            }
        }
        let anew: Vec<PathBuf> = {
            let mut before = lock(&inner.agents);
            let stayed = |dir: &PathBuf, now: &BTreeMap<TaskId, String>| {
                now.is_empty()
                    || (before.get(dir)).is_some_and(|b| now.keys().any(|t| b.contains_key(t)))
            };
            let anew = (agents.iter())
                .filter(|(dir, now)| !stayed(dir, now))
                .map(|(dir, _)| dir.clone())
                .collect();
            *before = agents;
            anew
        };
        let mut restate = Vec::new();
        {
            let mut dirs = lock(&inner.dirs);
            dirs.retain(|dir, _| wanted.contains_key(dir));
            for (dir, branch) in wanted {
                match dirs.get(&dir) {
                    None => {}
                    Some(Dir::Failed) if connected => {}
                    Some(Dir::Failed | Dir::Ready { .. }) if anew.contains(&dir) => {}
                    Some(Dir::Ready { .. }) if connected => {
                        restate.push(dir);
                        continue;
                    }
                    Some(_) => continue,
                }
                dirs.insert(dir.clone(), Dir::Preparing);
                let inner = self.inner.clone();
                thread::spawn(move || inner.prepare(dir, branch));
            }
        }
        for dir in restate {
            inner.restate(&dir, true);
        }
        if let Some(LimbRow::Watch { known }) = rows.rows.get(&LimbKey::Watch) {
            inner.watch(known);
        }
    }

    fn rerun(&self, tool: &str) -> bool {
        tools::rerun(tool)
    }

    fn run(&self, running: &Running<'_>, report: &mut Report) -> Ran {
        match root(running) {
            Ok(root) => self.inner.run(&root, running, report),
            Err(why) => report.failed(&why).into(),
        }
    }

    fn moves(&self, tool: &str) -> bool {
        tool == "bash"
    }

    /// While a directory is being made ready: a clone dies with the limb.
    fn stays(&self) -> Option<String> {
        let dirs = lock(&self.inner.dirs);
        let (dir, _) = dirs.iter().find(|(_, d)| matches!(d, Dir::Preparing))?;
        Some(format!("it is making {} ready", dir.display()))
    }

    /// What each agent's own calls did. The rest it holds is the brain's
    /// rows and the disk, which a new image reads again.
    fn carry(&self) -> Result<String, String> {
        let own = lock(&self.inner.own);
        let own: Vec<(&TaskId, &Own)> = own.iter().collect();
        serde_json::to_string(&own).map_err(|e| format!("what its agents' own calls did: {e}"))
    }

    fn resume(
        &self,
        running: &Running<'_>,
        state: &str,
        fds: Vec<OwnedFd>,
        report: &mut Report,
    ) -> Ran {
        match root(running) {
            Ok(_) => self.inner.resume(running, state, fds, report),
            Err(why) => report.failed(&why).into(),
        }
    }
}

/// Where a call runs: its working directory, absolute and canonical.
fn root(running: &Running<'_>) -> Result<PathBuf, String> {
    let Some(dir) = running.dir else {
        return Err("the call names no working directory to run in".into());
    };
    absolute(dir)
        .and_then(|d| d.canonicalize())
        .map_err(|e| format!("its working directory {}: {e}", dir.display()))
}

/// `dir` as an absolute path: `~/…` in `$HOME`.
pub(crate) fn absolute(dir: &Path) -> io::Result<PathBuf> {
    if let Ok(rest) = dir.strip_prefix("~") {
        let home = std::env::var_os("HOME").ok_or_else(|| io::Error::other("no $HOME for `~`"))?;
        return Ok(PathBuf::from(home).join(rest));
    }
    if dir.is_absolute() {
        return Ok(dir.to_path_buf());
    }
    Err(io::Error::other(format!(
        "{} is not an absolute path",
        dir.display()
    )))
}

/// `path`, absolute, as one name however it was reached: the longest part
/// of it that exists resolved on disk (its links and `..`), and the rest
/// with `.` and `..` resolved by name.
fn canonical(path: &Path) -> PathBuf {
    let path = limb::normal(path);
    let mut existing = path.as_path();
    loop {
        if let Ok(real) = existing.canonicalize() {
            let rest = path.strip_prefix(existing).unwrap_or(Path::new(""));
            return match rest.as_os_str().is_empty() {
                true => real,
                false => real.join(rest),
            };
        }
        match existing.parent() {
            Some(parent) => existing = parent,
            None => return path,
        }
    }
}

impl Inner {
    /// Make `dir` ready and say what was found, unless the brain stopped
    /// asking for it meanwhile.
    fn prepare(&self, dir: PathBuf, branch: Option<Branch>) {
        let made = guard(|| make(&dir, branch.as_ref())).and_then(|r| r);
        let state = match made {
            Ok(root) => Dir::Ready {
                instructions: dir_instructions(self, &root, branch.as_ref()),
                root,
                branch,
            },
            Err(why) => {
                errln!("the directory {}: {why}", dir.display());
                self.say_workdir(&dir, Prepared::Failed { why });
                let mut dirs = lock(&self.dirs);
                if let Some(d @ Dir::Preparing) = dirs.get_mut(&dir) {
                    *d = Dir::Failed;
                }
                return;
            }
        };
        let mut dirs = lock(&self.dirs);
        let Some(d @ Dir::Preparing) = dirs.get_mut(&dir) else {
            return;
        };
        *d = state;
        drop(dirs);
        self.restate(&dir, true);
    }

    /// State a ready directory's instructions: `always`, or only if they
    /// changed since they were last stated.
    fn restate(&self, dir: &Path, always: bool) {
        let mut dirs = lock(&self.dirs);
        let Some(Dir::Ready {
            root,
            branch,
            instructions,
        }) = dirs.get_mut(dir)
        else {
            return;
        };
        let now = dir_instructions(self, root, branch.as_ref());
        if !always && now == *instructions {
            return;
        }
        instructions.clone_from(&now);
        // Said before another look can say what it finds, so the last said
        // is the newest.
        self.say_workdir(dir, Prepared::Ready { instructions: now });
    }

    fn say_workdir(&self, dir: &Path, prepared: Prepared) {
        self.voice.say(Batch {
            values: Vec::new(),
            facts: vec![Fact::Workdir {
                limb: self.voice.limb(),
                dir: dir.to_path_buf(),
                prepared,
            }],
        });
    }

    /// Run one call in `root`: as its caller wrote it, noting what it made
    /// and what it did.
    fn run(&self, root: &Path, running: &Running<'_>, report: &mut Report) -> Ran {
        let started = SystemTime::now();
        let written = self.as_written(running.id, running.call.clone());
        self.begun(running, &written, started, Vec::new());
        let ran = self.execute(root, running, &written, report);
        self.ran(running, started, ran, report)
    }

    /// Run on a call that moved from an earlier image of the limb.
    fn resume(
        &self,
        running: &Running<'_>,
        state: &str,
        fds: Vec<OwnedFd>,
        report: &mut Report,
    ) -> Ran {
        let moved: MovedCall = match serde_json::from_str(state) {
            Ok(moved) => moved,
            Err(e) => return report.failed(&format!("what the call carried: {e}")).into(),
        };
        let written = self.as_written(running.id, running.call.clone());
        self.begun(running, &written, moved.started, moved.made);
        let ran = (self.resume_bash(running, &moved.command, fds, report))
            .unwrap_or_else(|message| report.failed(&message).into());
        self.ran(running, moved.started, ran, report)
    }

    /// A call that began at `started` ran: if it settled, note what it made
    /// and what it did; if it moved, carry when it began.
    fn ran(
        &self,
        running: &Running<'_>,
        started: SystemTime,
        ran: Ran,
        report: &mut Report,
    ) -> Ran {
        let outcome = match ran {
            Ran::Settled(outcome) => outcome,
            Ran::Moved { state, fds } => {
                let command = lock(&self.commands).remove(&running.id);
                let moved = MovedCall {
                    started,
                    made: command.map(|c| c.made).unwrap_or_default(),
                    command: state,
                };
                return match serde_json::to_string(&moved) {
                    Ok(state) => Ran::Moved { state, fds },
                    // Unreachable for these types; the command runs on
                    // unowned, as a crash would leave it.
                    Err(e) => Ran::Settled(
                        report.failed(&format!("cannot carry the call onto the new build: {e}")),
                    ),
                };
            }
        };
        Ran::Settled(self.settled(running, started, outcome, report))
    }

    /// Note what a call that began at `started` and settled made and did.
    fn settled(
        &self,
        running: &Running<'_>,
        started: SystemTime,
        mut outcome: Outcome,
        report: &mut Report,
    ) -> Outcome {
        let ended = SystemTime::now();
        self.rescan(report, running.id);
        let command = lock(&self.commands).remove(&running.id);
        let ran = (command.as_ref())
            .filter(|c| c.waited_on())
            .map(|_| (started, ended));
        let made = command.map(|c| c.made).unwrap_or_default();
        if let Outcome::Completed(output)
        | Outcome::Failed(output)
        | Outcome::Interrupted {
            partial: Some(output),
        } = &mut outcome
        {
            output.observes.extend(made);
        }
        self.did(running.id, running.call, &outcome, ran);
        self.restate_changed();
        outcome
    }

    /// State the instructions of each ready directory where they changed.
    fn restate_changed(&self) {
        let dirs: Vec<PathBuf> = lock(&self.dirs).keys().cloned().collect();
        for dir in dirs {
            self.restate(&dir, false);
        }
    }

    /// Watch what the brain's live contexts embody: report each resource
    /// whose version is none the brain knows, and from then on each change.
    fn watch(&self, known: &[Observation]) {
        let mut report = Report::new(None);
        let mut watched = lock(&self.watched);
        watched.retain(|resource, _| known.iter().any(|o| o.resource == *resource));
        for o in known {
            if watched.contains_key(&o.resource) {
                continue;
            }
            let Some(seen) = self.current(&o.resource, None) else {
                continue;
            };
            let new = known
                .iter()
                .all(|k| k.resource != o.resource || k.version != seen.version);
            if new {
                report.changed(o.resource.clone(), seen.version, None);
            }
            watched.insert(o.resource.clone(), seen);
        }
        drop(watched);
        if !report.changes().is_empty() {
            self.voice.say(report.batch(Vec::new()));
        }
    }

    fn key(&self, kind: &str, name: &str) -> ResourceKey {
        ResourceKey::Limb {
            limb: self.voice.limb(),
            kind: kind.into(),
            name: name.into(),
        }
    }

    /// The set `name`, whose one instruction is `use_it`.
    fn set(&self, name: &str, use_it: &str, tools: Vec<limb::Tool>) -> limb::ToolSet {
        limb::ToolSet {
            sight: Default::default(),
            name: name.into(),
            instructions: vec![Instruction {
                with: None,
                fault: false,
                observes: Observation {
                    resource: self.key(INSTRUCTIONS, name),
                    version: Version::Is(Digest::of(use_it.as_bytes())),
                },
                text: use_it.into(),
            }],
            tools,
        }
    }

    /// The ready directories' roots.
    fn roots(&self) -> Vec<PathBuf> {
        lock(&self.dirs)
            .values()
            .filter_map(|d| match d {
                Dir::Ready { root, .. } => Some(root.clone()),
                _ => None,
            })
            .collect()
    }

    /// Every resource a file is: the file, and a directory's instructions
    /// when it is a ready directory's `AGENTS.md`.
    fn keys(&self, name: &str) -> Vec<ResourceKey> {
        let mut keys = vec![self.key(FILE, name)];
        if self
            .roots()
            .iter()
            .any(|root| root.join("AGENTS.md").as_os_str() == name)
        {
            keys.push(self.key(INSTRUCTIONS, name));
        }
        keys
    }

    /// A resource as it is now, reading a file only if its `stat` moved
    /// since `before`. `None` for one this set does not keep, or cannot
    /// read.
    fn current(&self, resource: &ResourceKey, before: Option<&Seen>) -> Option<Seen> {
        if resource.limb() != Some(self.voice.limb()) {
            return None;
        }
        let text = |text: &str| Seen {
            version: Version::Is(Digest::of(text.as_bytes())),
            stat: None,
            changed: None,
        };
        match resource.kind() {
            INSTRUCTIONS if resource.name() == WORKSPACE => Some(text(tools::FILES)),
            INSTRUCTIONS if resource.name() == SHELL => Some(text(tools::SHELL)),
            FILE | INSTRUCTIONS if resource.name().starts_with('/') => {
                let path = canonical(Path::new(&resource.name()));
                // A whole output is written once, then dropped for newer ones.
                if self.outputs.holds(&path) {
                    return None;
                }
                if resource.kind() == INSTRUCTIONS
                    && let Some(Dir::Ready { root, branch, .. }) = lock(&self.dirs)
                        .values()
                        .find(|d| matches!(d, Dir::Ready { root, .. } if *root == path))
                {
                    return Some(text(&tools::instructions(root, branch.as_ref())));
                }
                seen(&path, before)
            }
            _ => None,
        }
    }

    /// The call `by` wrote a file.
    pub(crate) fn changed(&self, report: &mut Report, name: &str, version: Version, by: CallId) {
        for resource in self.keys(name) {
            report.changed(resource, version, Some(by));
        }
    }

    /// A command began: what it changes is its caller's from now on.
    fn begun(
        &self,
        running: &Running<'_>,
        written: &Call,
        started: SystemTime,
        made: Vec<Observation>,
    ) {
        if written.tool != "bash" {
            return;
        }
        let command = Command {
            task: Written::of(running.id, &written.caller).map(|(task, _)| task),
            started,
            dir: running.dir.and_then(|dir| absolute(dir).ok()),
            input: String::from_utf8_lossy(running.input).into_owned(),
            background: matches!(written.caller, Caller::Background { .. }),
            limit: running.limit.clone(),
            knows: (written.expects.iter())
                .map(|o| o.resource.clone())
                .collect(),
            made,
        };
        lock(&self.commands).insert(running.id, command);
    }

    /// After call `id`: add every watched resource that moved, which is how
    /// a command's writes, and anyone's outside the harness, reach the
    /// contexts that read them. Each [`Command`] that made a change is
    /// credited with it, whichever call found it, and the change names it (the
    /// finder, of several), so its caller is not told of its own writes. Where
    /// that is only the likeliest story, its caller still hasn't seen the
    /// file, so it can't overwrite someone else's change unshown.
    fn rescan(&self, report: &mut Report, id: CallId) {
        let mut watched = lock(&self.watched);
        for change in report.changes() {
            if let Some(seen) = watched.get_mut(&change.resource) {
                seen.version = change.version;
                seen.stat = None;
            }
        }
        for (resource, before) in watched.iter_mut() {
            let Some(now) = self.current(resource, Some(before)) else {
                continue;
            };
            if now.version != before.version {
                let mut commands = lock(&self.commands);
                let (by, sure) = makers(&commands, id, &now);
                let one = by.iter().find(|by| **by == id).or(by.first());
                report.changed(resource.clone(), now.version, one.copied());
                for command in by {
                    if let Some(command) = commands.get_mut(&command)
                        && command.knows.contains(resource)
                    {
                        let made = Observation {
                            resource: resource.clone(),
                            version: now.version,
                        };
                        if let (false, Some(task)) = (sure, command.task) {
                            let mut own = lock(&self.own);
                            let unseen = &mut own.entry(task).or_default().unseen;
                            unseen.retain(|o| o.resource != *resource);
                            unseen.push(made.clone());
                        }
                        command.made.push(made);
                    }
                }
            }
            *before = now;
        }
    }
}

impl Command {
    /// Whether its caller waits on it now.
    fn waited_on(&self) -> bool {
        !self.background && !self.limit.is_lifted()
    }

    /// Whether it works in `repo`: it starts there, or names its directory.
    /// Clones of one repository hold files of the same names, so a file's
    /// name alone doesn't say whose a change is.
    fn works_in(&self, repo: &Path) -> bool {
        self.dir.as_ref().is_some_and(|dir| dir.starts_with(repo))
            || (repo.file_name()).is_some_and(|name| self.input.contains(&*name.to_string_lossy()))
    }
}

/// The commands that made a change `finder`'s rescan found: of those running
/// in the file's repository at its time, the ones that name the file. Commands also change
/// files they don't name (`git pull`, a script): where none names it, it is
/// the only one running that an agent waits on, or of several, the finder's
/// own. A command in the background may run for hours beside other people's
/// changes, so it makes only what it names. It is sure only of the one
/// command that names the file.
fn makers(commands: &HashMap<CallId, Command>, finder: CallId, now: &Seen) -> (Vec<CallId>, bool) {
    let Some(changed) = &now.changed else {
        return (Vec::new(), false);
    };
    let ran = |c: &Command| {
        c.started - COARSE <= changed.at
            && (changed.repo.as_ref()).is_none_or(|repo| c.works_in(repo))
    };
    let running: Vec<(CallId, &Command)> = (commands.iter())
        .filter(|(_, c)| ran(c))
        .map(|(id, c)| (*id, c))
        .collect();
    let named: Vec<CallId> = (running.iter())
        .filter(|(_, c)| c.input.contains(&changed.name))
        .map(|(id, _)| *id)
        .collect();
    if !named.is_empty() {
        let sure = named.len() == 1;
        return (named, sure);
    }
    let waited: Vec<CallId> = (running.iter())
        .filter(|(_, c)| c.waited_on())
        .map(|(id, _)| *id)
        .collect();
    let likely = match waited.as_slice() {
        [one] => vec![*one],
        several if several.contains(&finder) => vec![finder],
        _ => Vec::new(),
    };
    (likely, false)
}

/// When the file at `path` last changed, as far as the disk says, and the
/// name a command that changed it would use: its inode's time, which a
/// rename moves too, or once it is gone that of the nearest directory left,
/// which lost the part of its path named.
fn changed(path: &Path) -> Option<Changed> {
    let mut at = path;
    let mut name = at.file_name()?;
    loop {
        match fs::symlink_metadata(at) {
            Ok(meta) => {
                let nanos = u32::try_from(meta.ctime_nsec()).ok()?;
                let since = Duration::new(u64::try_from(meta.ctime()).ok()?, nanos);
                return Some(Changed {
                    at: SystemTime::UNIX_EPOCH + since,
                    name: name.to_string_lossy().into_owned(),
                    repo: (at.ancestors().find(|dir| dir.join(".git").exists()))
                        .map(Path::to_path_buf),
                });
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                name = at.file_name()?;
                at = at.parent()?;
            }
            Err(_) => return None,
        }
    }
}

/// A file as it is now, read only if its `stat` moved since `before`.
fn seen(path: &Path, before: Option<&Seen>) -> Option<Seen> {
    match fs::metadata(path) {
        Ok(meta) => {
            let stat = Stat::of(&meta);
            if let Some(before) = before.filter(|b| b.stat == Some(stat)) {
                return Some(before.clone());
            }
            let version = files::version(path).ok()?;
            Some(Seen {
                version,
                stat: Some(stat),
                changed: changed(path),
            })
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Some(Seen {
            version: Version::Gone,
            stat: None,
            changed: changed(path),
        }),
        Err(_) => None,
    }
}

/// Make the directory the brain named: its clone if it has a branch and
/// does not exist yet, otherwise the directory. Where it is.
fn make(dir: &Path, branch: Option<&Branch>) -> Result<PathBuf, String> {
    let path = absolute(dir).map_err(|e| e.to_string())?;
    match branch {
        Some(branch) => git::clone(branch, &path).map_err(|e| e.to_string())?,
        None => {
            fs::create_dir_all(&path).map_err(|e| format!("cannot make {}: {e}", path.display()))?
        }
    }
    path.canonicalize()
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// A directory's own instructions: where it is and whose branch it is,
/// and what its `AGENTS.md` says.
fn dir_instructions(inner: &Inner, root: &Path, branch: Option<&Branch>) -> Vec<Instruction> {
    let text = tools::instructions(root, branch);
    let name = root.to_string_lossy();
    let mut instructions = vec![Instruction {
        with: None,
        fault: false,
        observes: Observation {
            resource: inner.key(INSTRUCTIONS, &name),
            version: Version::Is(Digest::of(text.as_bytes())),
        },
        text,
    }];
    let agents = root.join("AGENTS.md");
    if let Ok(text) = fs::read_to_string(&agents) {
        instructions.push(Instruction {
            with: None,
            fault: false,
            observes: Observation {
                resource: inner.key(INSTRUCTIONS, &agents.to_string_lossy()),
                version: Version::Is(Digest::of(text.as_bytes())),
            },
            text: format!("Contents of AGENTS.md:\n\n{text}"),
        });
    }
    instructions
}

/// The calls that were written knowing what the earlier ones of them would
/// do, so what those observed, the later ones have seen: one response's, or
/// one program's, by its run.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Written {
    Response(Time),
    Program(CallId),
}

impl Written {
    fn of(id: CallId, caller: &Caller) -> Option<(TaskId, Written)> {
        match caller {
            Caller::Agent { task, .. } => Some((*task, Written::Response(id.0.at))),
            Caller::Program { task, run } => Some((*task, Written::Program(*run))),
            Caller::Background { .. } | Caller::Max { .. } => None,
        }
    }
}

/// What one task's own calls did.
#[derive(Default, Serialize, Deserialize)]
struct Own {
    /// Its latest response's calls and its latest programs', oldest first.
    #[serde(default)]
    written: VecDeque<Together>,
    /// When its latest commands ran, oldest first.
    commands: VecDeque<(SystemTime, SystemTime)>,
    /// Files its commands likely changed ([`makers`]), at the version its
    /// context holds for that, until a call of its own shows it one.
    #[serde(default)]
    unseen: Vec<Observation>,
}

/// What the calls [written](Written) together have done so far.
#[derive(Serialize, Deserialize)]
struct Together {
    by: Written,
    /// What they have observed.
    observed: Vec<Observation>,
    /// What their refusals have shown, which later ones need not show again.
    shown: Vec<Observation>,
}

/// Responses and programs remembered for each task: more than it runs side
/// by side.
const WRITTEN: usize = 16;

/// Commands remembered for each task.
const COMMANDS: usize = 50;

/// How far a file's time may lag the clock: the kernel stamps files from
/// a coarse clock, a tick behind the one a command's start is read from.
const COARSE: Duration = Duration::from_millis(20);

impl Inner {
    /// `call` as its caller wrote it: one response's tool uses, or one
    /// program's calls, run in the
    /// order written, so each was written knowing what the earlier ones
    /// would leave. It expects what its context knew when the response was
    /// made, updated by what those calls observed: an agent's `write` of a
    /// file after another of it in one response is not refused for it.
    fn as_written(&self, id: CallId, mut call: Call) -> Call {
        // A read asks nothing of what its caller has seen.
        if call.tool == "read" {
            return call;
        }
        let Some((task, by)) = Written::of(id, &call.caller) else {
            return call;
        };
        let own = lock(&self.own);
        let Some(own) = own
            .get(&task)
            .and_then(|o| o.written.iter().find(|w| w.by == by))
        else {
            return call;
        };
        for o in &own.observed {
            call.expects.retain(|e| e.resource != o.resource);
            call.expects.push(o.clone());
        }
        call
    }

    /// Remember what `call` did: what its outcome observed, for the later
    /// calls of its response, and when it `ran`, if it was a command its
    /// caller waited on to the end.
    fn did(
        &self,
        id: CallId,
        call: &Call,
        outcome: &Outcome,
        ran: Option<(SystemTime, SystemTime)>,
    ) {
        let Some((task, by)) = Written::of(id, &call.caller) else {
            return;
        };
        let mut own = lock(&self.own);
        let own = own.entry(task).or_default();
        // The latest last, so the first is the one to forget.
        let at = own.written.iter().position(|w| w.by == by);
        let mut together = at
            .and_then(|at| own.written.remove(at))
            .unwrap_or(Together {
                by,
                observed: Vec::new(),
                shown: Vec::new(),
            });
        let (seen, output) = match outcome {
            Outcome::Refused { shown, .. } => (&mut together.shown, shown.as_ref()),
            outcome => (&mut together.observed, outcome.output()),
        };
        if let Some(output) = output {
            if call.tool != "bash" {
                own.unseen.retain(|o| !output.observes.contains(o));
            }
            seen.extend(output.observes.iter().cloned());
        }
        own.written.push_back(together);
        if own.written.len() > WRITTEN {
            own.written.pop_front();
        }
        if let Some(ran) = ran {
            own.commands.push_back(ran);
            if own.commands.len() > COMMANDS {
                own.commands.pop_front();
            }
        }
    }

    /// Whether an earlier refusal of call `id`'s response showed what
    /// `observes` names.
    pub(crate) fn shown_before(
        &self,
        id: CallId,
        caller: &Caller,
        observes: &[Observation],
    ) -> bool {
        let Some((task, by)) = Written::of(id, caller) else {
            return false;
        };
        lock(&self.own)
            .get(&task)
            .and_then(|own| own.written.iter().find(|w| w.by == by))
            .is_some_and(|own| observes.iter().all(|o| own.shown.contains(o)))
    }

    /// Whether `caller`'s context holds `known` only as what its commands
    /// likely left ([`Own::unseen`]).
    pub(crate) fn unseen(&self, caller: &Caller, known: &Observation) -> bool {
        let (Caller::Agent { task, .. } | Caller::Program { task, .. }) = caller else {
            return false;
        };
        (lock(&self.own).get(task)).is_some_and(|own| own.unseen.contains(known))
    }

    /// Whether `caller`'s own command made the file at `path`, which it has
    /// not seen: it changed while one ran that it waited on. Its changes to
    /// a file some context has seen are found by [`Inner::rescan`].
    pub(crate) fn made_by(&self, caller: &Caller, path: &Path) -> bool {
        let (Caller::Agent { task, .. } | Caller::Program { task, .. }) = caller else {
            return false;
        };
        let Some(changed) = changed(path) else {
            return false;
        };
        lock(&self.own).get(task).is_some_and(|own| {
            own.commands
                .iter()
                .any(|(start, end)| (*start - COARSE..=*end).contains(&changed.at))
        })
    }

    /// What a command `call` makes is in the scope `harness-call-<call>`, by
    /// its name ([`Voice::name`]), in its agent's slice, described as its
    /// agent's, by its label: systemd writes the description to the journal,
    /// and a command may hold a secret.
    pub(crate) fn scope(&self, call: CallId, caller: &Caller) -> harness_limb::scope::Scope {
        let who = match caller.owner() {
            Owner::Max => "Max".to_string(),
            Owner::Task(task) => lock(&self.agents)
                .values()
                .find_map(|agents| agents.get(&task))
                .cloned()
                .unwrap_or_else(|| task.to_string()),
        };
        harness_limb::scope::Scope {
            unit: shell::unit(&self.voice.name(call)),
            slice: Some(match caller.task() {
                Some(task) => format!("harness-{}.slice", self.voice.name(task)),
                None => format!("harness-{}.slice", self.voice.name("max")),
            }),
            description: format!("{who}: {}", call.label()),
        }
    }
}
