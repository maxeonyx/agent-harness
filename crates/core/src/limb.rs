//! Limbs: the processes the harness gets onto machines so that its agents
//! can do things there, and the brain, which is a limb too.
//!
//! A limb is infrastructure, not part of the agent model. The abstract
//! side of an agent is its [role](crate::role::Role); the concrete side is
//! the [task](crate::task::Task), with its context and its working
//! directory ([`Workdir`]). What crosses between the brain and a limb is
//! the substrate's link: the limb's own records up ([`LimbUp`]), and the
//! rows the brain derives for it down ([`LimbDown`]).

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::build::BuildId;
use crate::call::{Call, Owner};
use crate::id::{CallId, LimbId, ParseError, ReplicaId, TaskId, Timestamp, ValueId};
use crate::legacy;
use crate::outside::{Sight, Tail, Thing};
use crate::resource::Observation;
use crate::role::{Role, RoleId};
use crate::value::Bytes;

/// The tool set of file tools in the agent's working directory. A role that
/// holds it gives each of its agents a [`Workdir`].
pub const WORKSPACE: &str = "workspace";

/// The tool set of a shell in the agent's working directory, beside its
/// files. Apart from [`WORKSPACE`], so a role can work on files with no
/// shell: "I don't always want to give agents Bash" (Max, 22 Dec 2026).
pub const SHELL: &str = "shell";

/// The offered set that a limb runs `set` in, if it is part of another's:
/// a command changes files, so the shell and the file tools are one, which
/// knows what each did. The limb describes both, opens the one, and names
/// it in what it carries onto another build.
pub fn part_of(set: &str) -> Option<&'static str> {
    (set == SHELL).then_some(WORKSPACE)
}

/// The kind of tool set of a browser that agents drive with scripts. Its
/// instances are profiles ([`kind`]): `browser` a headless browser of the
/// harness's own on the limb's machine, `browser:max` Max's profile in his
/// own Edge, `browser:kibra` Kibra's, the last two reached through the Edge
/// keeper (`crates/edge`).
pub const BROWSER: &str = "browser";

/// The kind of tool set `set` is an instance of: `set` up to its first
/// `:`, or the whole of it.
///
/// **Concept.** A tool set instance is one kind of tool set bound to one
/// thing in the world: `browser:max` is the browser tools in Max's Edge
/// profile, logged in as him, and `browser:kibra` the same tools in
/// Kibra's. Every instance of a kind has the same tool names, so
/// [`crate::role::Binding`] refuses a role holding two: an agent holds at
/// most one profile, chosen by its role, and never names it in a call.
/// Max (1 Dec): "It should ask for a tab. It should get a tab. It should be
/// logged in. It should just do it."
///
/// **Vision.** Capability by construction: which profile an agent acts in
/// is a fact of its role, and so is who can start an agent in it (the
/// role's `starts`), with no filter on a tool it holds: "if an agent has a
/// tool, it should always be able to use the tool". A role for Kibra's
/// life admin can hold `browser:kibra` and nothing of Max's. The limb opens
/// an instance as its kind with the instance's own settings ([`Offer`]), so
/// a new instance is a setting, never code.
pub fn kind(set: &str) -> &str {
    set.split_once(':').map_or(set, |(kind, _)| kind)
}

/// The tool set of a task facing Max: the tools that reach him
/// (its page tools) and the
/// instructions for talking with him. The brain hosts it. No role names
/// it: a task holds it because of its [`crate::task::Mode`], on top of its
/// role's sets ([`crate::state::State::sets_of`]).
pub const MAX: &str = "max";

/// A limb: a process the harness runs on one machine as one user, so that
/// agents can do things there; or the brain, which hosts the harness's own
/// tool sets.
///
/// **Concept.** Max (29 Oct): "I think a lim is an extension of the harness
/// infrastructure. It's not part of the agent model. We get a process onto
/// a remote machine so that we can do stuff on the remote machine. What
/// stuff? It varies." What a limb does is the tool sets it offers
/// ([`Limb::offers`]): files in any directory ([`WORKSPACE`]) and a shell
/// there ([`SHELL`]),
/// Max's own instructions and skills, a browser, the brain's service to
/// relaunch. A locked-down limb might offer only web fetches from its
/// network location. Max's own Edge is reached by no limb of its own: a
/// browser set's instance on any limb is a client of the Edge keeper on
/// his desktop (`crates/edge`), which holds the one connection Edge
/// approved.
///
/// There is one per brain, machine and user. Every agent of a brain that
/// works on a machine works through that machine's one limb, each in its
/// own working directory ([`Workdir`]), so the limb stays a few MiB however
/// many directories and agents it serves. Max: "The lim shouldn't have huge
/// memory usage itself, right?" What agents run is not the limb's: each
/// command runs in a systemd scope of its own, inside a slice for its agent
/// ("the lim could create a scope for an agent who has bash callability"),
/// so an agent's build shows as that agent's and stops with it. Another
/// brain on the same machine (another domain's, or a test brain trying a
/// change to limb code) defines a limb of its own there: each runs its own
/// brain's build, and one domain's calls never reach another's process.
///
/// The brain is a limb ([`Host::Brain`]): "A role can be hosted in the
/// brain. Given a tool set, instruction set, skill set, system prompt. The
/// brain is a lim." It offers the harness's own tool sets (`meta`, `web`,
/// `history`, `roles`) from its own process, so a role that holds only
/// those, a meta role, needs no process on any machine.
///
/// **Process.** A limb on a machine is `harness-limb serve <limb>`, started
/// by `harness-limb attach <limb>` when the brain dials it and finds it not
/// running, in `harness-limb-<limb>.scope` where there is a systemd user
/// manager. Each command an agent runs is `harness-call-<call>.scope` in
/// the slice `harness-<task>.slice`, and ends, with everything it started
/// whatever its session or environment, when its call ends. Its state is
/// one directory on its host, `$XDG_STATE_HOME/harness/limbs/<limb>`: its
/// lock, its socket, its records, and its log. It keeps, for all its
/// directories at once, the versions of the files live contexts have seen
/// (named by absolute path, so two directories that nest see each other's
/// writes), the rescan of those after each command, the order each agent's
/// calls run in, and what each agent's own calls did. Per directory it
/// keeps only what belongs to the directory: making it, or cloning it, once,
/// and its instructions ([`Prepared`]).
///
/// **Errors.** Max: "I'm not interested in the crash. I think that that's
/// bad code if we crash. ... Rust gives us the tools to gracefully handle
/// almost all error cases, so we should." A limb's process ends only when
/// it cannot exist (another instance holds its state, or its socket or
/// records cannot be opened), on a signal, with no brain for 15 minutes,
/// or superseded with nothing running. A directory that cannot be made, a
/// tool set that cannot open, a row it cannot read and a tool that panics
/// each fail only themselves, in band: a [`Prepared::Failed`], a call
/// settled as failed with what went wrong.
///
/// **Identity.** Three things, each named once: the limb, a [`LimbId`]
/// whose definition is a fact in one brain's records; its instance, a
/// [`ReplicaId`], the timeline of records kept in its state, new only if
/// that state was lost ([`Reach::Connected`]); and its build, a
/// [`BuildId`], which may be older than the brain's, since a limb outlives
/// a relaunch.
///
/// **Defined and changed.** The brain defines its own limb and its
/// machine's when it starts, from its options, and states a new version
/// when an offer's settings change: the limb hears it in its view
/// ([`LimbRow::Definition`]). A new version may change its name and its
/// offers, never its host.
///
/// **Existing harnesses.** Codex's exec-server is also a server the harness
/// connects to, one per machine, but it kills a connection's processes when
/// the connection closes (`ref-codex/codex-rs/exec-server/README.md:56`).
/// OpenCode, Pi and Goose run tools in the agent's own process, so a remote
/// tool means a remote agent.
///
/// **Different here.** The work outlives the connection and the brain: a
/// call's outcome is a record in the limb's own timeline, shipped to
/// whichever connection comes next. Reaching another machine is the SSH Max
/// already trusts, with no relay and no tokens of the harness's own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limb {
    pub id: LimbId,
    /// Unique among limbs: `brain` for the brain, a machine's limb by the
    /// machine's name, as Max and the agents call it.
    pub name: String,
    pub host: Host,
    /// The tool sets it offers, each with its settings: what this limb is
    /// for.
    pub offers: Vec<Offer>,
}

impl Limb {
    /// The offer of the tool set `set`, if this limb has one.
    pub fn offer(&self, set: &str) -> Option<&Offer> {
        self.offers.iter().find(|o| o.set == set)
    }
}

/// One tool set a limb offers, and its settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    /// The tool set's name, as roles name it: on a machine, `workspace`,
    /// `shell`, `config` (Max's own instructions and skills), `browser`, `builds`; in
    /// the brain, `meta`, `web`, `history`, `max`, `roles`. Or
    /// an instance of one of those kinds ([`kind`]): `browser:max`.
    pub set: String,
    /// Its settings as JSON, read by the limb alone: Max's config
    /// directory, the browser to launch or the Edge profile to reach, the
    /// unit to relaunch, the roles' directory. Anything the brain or a face
    /// needs from a tool set, the limb says in its [`ToolSet`].
    pub config: String,
}

/// Where a limb runs, and so how the brain reaches it.
///
/// The brain dials, because it always knows where its limbs are and a limb
/// on another machine often cannot reach it: it runs `harness-limb attach
/// <limb>` on the limb's host, locally as it is and remotely through `ssh
/// <destination>`, which starts the limb if no instance holds its state
/// and then carries the link over its stdin and stdout. Who may connect is
/// whoever can run that command: the user on the machine, and over SSH,
/// whoever SSH lets in.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Host {
    /// The brain's own process: the limb the brain is.
    Brain,
    /// A process on the brain's machine, as the brain's user.
    #[default]
    Local,
    /// A process on another machine, as the user `ssh <destination>`
    /// logs in as, by Max's own SSH configuration.
    Ssh { destination: String },
}

/// An agent's working directory: where its [`WORKSPACE`] and [`SHELL`]
/// tools run and its relative paths resolve, on one limb.
///
/// **Concept.** Max (29 Oct): "An agent has a context and a working
/// directory and a role." Given when the agent is created
/// ([`crate::task::Origin::Fresh`]) and copied to its forks; it moves to
/// another only with a compaction onto a fresh root there
/// ([`crate::task::Start::workdir`]). A fresh agent works in its parent's
/// directory, or the one its spawn names; a clone of its own is one its
/// parent made first. Several agents may work in one directory, as forks
/// and siblings do: the stale-write refusal and the
/// notices are how they coordinate, and those are the limb's, by absolute
/// path, so they also reach an agent working in a directory that nests in
/// another's.
///
/// The limb makes a directory ready before an agent's first root there
/// (makes it, or clones it) and says what it found ([`Prepared`]), when the
/// brain asks for it ([`LimbRow::Workdir`]).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Workdir {
    pub limb: LimbId,
    /// As the brain named it: absolute, or `~/…` in the home of the limb's
    /// user, with no `.` or `..` in it ([`normal`]). The limb resolves it.
    pub dir: PathBuf,
    /// The branch it is a clone for, made if `dir` does not exist yet:
    /// only in records from when the brain made an agent's clone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<Branch>,
}

/// A branch of the agent's own, in a clone made for it: its instructions
/// say the clone is its own, and it commits and pushes there.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Branch {
    /// What `git clone` is given: a URL or a path.
    pub from: String,
    /// Checked out from `origin/<name>` if it exists, otherwise made from
    /// `origin/<base>`.
    pub name: String,
    pub base: String,
}

/// What a limb found making a working directory ready: stated as
/// `Fact::Workdir { limb, dir, prepared }` when it first makes the directory
/// ready, on each new link, and whenever its instructions change, so a new
/// root always has them as they are.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Prepared {
    /// It exists. Its instructions say where it is, which branch is the
    /// agent's own, and what its `AGENTS.md` says, each observing the
    /// version it was read at, so a root embodies them and a change is a
    /// notice.
    Ready { instructions: Vec<Instruction> },
    /// It cannot be made, in the words of what failed (git's, for a clone).
    /// The agents starting there wait, showing why, while every other
    /// agent on the limb carries on; the limb tries again on its next link.
    Failed { why: String },
}

/// `dir` with every `.` removed and every `..` taken back with the part
/// before it, without looking at the disk, so one directory has one name
/// however it was reached. A `..` with nothing before it to take back is
/// kept.
pub fn normal(dir: &Path) -> PathBuf {
    let mut parts: Vec<Component> = Vec::new();
    for part in dir.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => match parts.last() {
                Some(Component::Normal(_)) => {
                    parts.pop();
                }
                Some(Component::RootDir) => {}
                _ => parts.push(part),
            },
            part => parts.push(part),
        }
    }
    parts.iter().collect()
}

/// What a limb says it offers, as a fact on each new link and whenever a
/// set describes itself otherwise (`Fact::Described`): a [`ToolSet`] for
/// each of its offers. The brain's own limb is described by the brain's
/// code at each root instead, since what `meta` offers depends on the role
/// holding it.
///
/// A description from before limbs were per machine reads as offering no
/// set: only a limb linked to settle its old calls states one, and nothing
/// is rooted on it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Description {
    #[serde(default)]
    pub sets: Vec<ToolSet>,
}

impl Description {
    pub fn set(&self, name: &str) -> Option<&ToolSet> {
        self.sets.iter().find(|s| s.name == name)
    }
}

/// One tool set as its limb describes it: its tools, and the instructions
/// for using them, which every root of an agent that holds the set
/// renders. So tools and the knowledge to use them arrive together, and
/// change together through notices.
///
/// "Tool set" is Max's word for what a role holds: "The role includes the
/// agent instructions, the skill set, the tool set." The `config` set carries
/// his own instructions and the index of his skills, so a role holding it
/// has them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolSet {
    /// As roles and offers name it.
    pub name: String,
    /// Instructions for using it: its conventions, the machine and user it
    /// runs as, Max's instructions and the skills index. A working
    /// directory's own instructions are its [`Prepared::Ready`].
    pub instructions: Vec<Instruction>,
    pub tools: Vec<Tool>,
    /// The outside sources it reads, which makes its limb their one writer
    /// ([`crate::outside::Sight`]). Empty for a set that reads none.
    #[serde(default, skip_serializing_if = "Sight::is_empty")]
    pub sight: Sight,
}

/// Which row of a limb's view of the brain.
///
/// Written as a string (`call:{id}`, `workdir:{dir}`), since a JSON
/// object's keys are.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LimbKey {
    Call(CallId),
    /// The bytes of a value a call row names.
    Value(ValueId),
    Watch,
    Definition,
    Role(RoleId),
    Superseded,
    Workdir(PathBuf),
    /// An append-only log of a source the limb's description reads.
    Tail(Thing),
}

/// One row of what a limb holds of the brain: what the brain wants of it,
/// as state, derived from the brain's facts.
///
/// **Concept.** A limb is a follower like a face. It ships its own facts
/// (its description, what it found in each directory, its settlements, the
/// changes it saw) as records of its own replica; the brain ships back the
/// rows it should act on. There is no run message, so nothing is sent
/// again after a reconnection: the limb gets its whole view on connecting
/// and runs each call it holds a row for and has no record of, at most once
/// per id.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LimbRow {
    /// Run this call: dispatched to this limb and not settled. A limb that
    /// can check `call.expects` refuses it when they have moved, before it
    /// has any effect. `stopping`: stop it gracefully and end what is left
    /// at this deadline; it settles as interrupted once nothing it started
    /// is left. A deadline is only ever brought forward.
    ///
    /// `first_sent_to`: the instance it was first sent to. A limb that is
    /// not that instance and has no record of the call treats it as cut off
    /// mid-run (rerun if its tool may be, otherwise settled as unknown),
    /// never as new.
    ///
    /// `owner`: who the call is for now, which moves when it is passed up
    /// the tree. `None` from a brain that did not say.
    ///
    /// `dir`: the caller's working directory, for a [`WORKSPACE`] tool:
    /// the calling agent's, the chat's for Max's own calls. A command runs
    /// there and relative paths resolve against it.
    ///
    /// `set`: the tool set that runs it, the one the caller's role holds
    /// that has the tool: instances of a kind (`browser`, `browser:max`)
    /// have the same tools, so the tool's name alone does not say. `None`
    /// from a brain that did not say, or for a caller with no role.
    ///
    /// `backgrounded`: the brain's record at which its round stopped waiting
    /// on it ([`crate::call::CallEvent::Backgrounded`]). Those moved together keep
    /// their order, and the task's later calls don't wait for them.
    Call {
        call: Call,
        stopping: Option<Timestamp>,
        first_sent_to: ReplicaId,
        owner: Option<Owner>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dir: Option<PathBuf>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        set: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        backgrounded: Option<u64>,
    },
    /// Watch these resources: what live contexts embody. Report, as a
    /// [`crate::resource::Change`], each whose version is none of these,
    /// and from then on each change as it happens. An outside thing
    /// ([`ResourceKey::Outside`](crate::resource::ResourceKey::Outside)) is
    /// here, at the version of its newest reading, for the limb granted its
    /// source: it reports a change as a [`crate::outside::Reading`].
    Watch { known: Vec<Observation> },
    /// How far the brain's record holds a log of a source the limb's
    /// description reads, and by which code's rules: its newest
    /// [`crate::outside::Tail`]. An importer resumes from here, so it never
    /// runs ahead of the record: after a restore from an old backup it
    /// imports the lost part again, and after its rules change it reads
    /// the log again from the start.
    Tail(Tail),
    /// A value's bytes.
    Value(Bytes),
    /// The limb's current definition, so a new version reaches the running
    /// limb, and starting one needs nothing but its id. A limb from before
    /// limbs were per machine, linked only to settle the calls it was
    /// running, is shipped its own old definition.
    Definition(Defined),
    /// The current version of a role read from this limb's resources: what
    /// the `roles` set restates only when its files differ.
    Role(Role),
    /// The brain would start the executable `by` for this limb, not the
    /// one it runs: move onto it in its own process ([`Carried`]), keeping
    /// its pid, its calls and its state, once every call it runs can move.
    /// The brain links again and hears the new build in its [`Hello`].
    Superseded { by: BuildId },
    /// Make this directory ready, and keep its instructions current: a
    /// directory a live agent works in here, or that an unsettled call
    /// runs in. Gone when nothing needs it, and the limb forgets it.
    /// `agents`: those working there, by name, which is what their
    /// commands' scopes are described as.
    Workdir {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        branch: Option<Branch>,
        #[serde(default)]
        agents: BTreeMap<TaskId, String>,
    },
}

/// A limb's definition as a record holds it: one from before limbs were
/// per machine (each tool set its own limb, a workspace a limb per
/// directory), which a brain reads and never states, or one now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Defined {
    Legacy(legacy::Limb),
    Limb(Limb),
}

impl std::fmt::Display for LimbKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LimbKey::Call(id) => write!(f, "call:{id}"),
            LimbKey::Value(id) => write!(f, "value:{id}"),
            LimbKey::Watch => f.write_str("watch"),
            LimbKey::Definition => f.write_str("definition"),
            LimbKey::Role(id) => write!(f, "role:{id}"),
            LimbKey::Superseded => f.write_str("superseded"),
            LimbKey::Workdir(dir) => write!(f, "workdir:{}", dir.display()),
            LimbKey::Tail(log) => write!(f, "tail:{log}"),
        }
    }
}

impl std::str::FromStr for LimbKey {
    type Err = ParseError;

    /// Also reads `environment:{id}`, what a role's row was called before.
    fn from_str(text: &str) -> Result<LimbKey, ParseError> {
        let invalid = ParseError {
            expected: "a row: call:{id}, value:{id}, watch, definition, superseded, role:{id}, workdir:{dir} or tail:{thing}",
        };
        Ok(match text.split_once(':') {
            None if text == "watch" => LimbKey::Watch,
            None if text == "definition" => LimbKey::Definition,
            None if text == "superseded" => LimbKey::Superseded,
            Some(("call", id)) => LimbKey::Call(id.parse()?),
            Some(("value", id)) => LimbKey::Value(id.parse()?),
            Some(("role" | "environment", id)) => LimbKey::Role(id.parse()?),
            Some(("workdir", dir)) if !dir.is_empty() => LimbKey::Workdir(PathBuf::from(dir)),
            Some(("tail", log)) => LimbKey::Tail(log.parse().map_err(|_| invalid)?),
            _ => return Err(invalid),
        })
    }
}

impl Serialize for LimbKey {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for LimbKey {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}

/// What the brain ships a limb over its link.
pub type LimbDown = harness_substrate::Down<LimbKey, LimbRow, crate::fact::Refusal, ()>;

/// What a limb ships the brain over its link: its own records, and a
/// running command's output so far.
pub type LimbUp = harness_substrate::Up<crate::schema::Harness, crate::live::Live>;

/// One piece of a tool set's or a working directory's instructions, and
/// the version it was read at, which the root then embodies.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Instruction {
    pub text: String,
    pub observes: Observation,
    /// A tool set the root must also hold for this piece to be in it:
    /// Max's instructions for talking with him go only to a task that
    /// holds [`MAX`]. In every root of its set's when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with: Option<String>,
    /// It says what the set cannot do here (it could not open, a skill it
    /// offers is missing on this machine): an agent reads it at its start
    /// like any other, and Max sees it among the harness's faults in the
    /// face's view, so it is never a silent skip.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fault: bool,
}

/// What a tool [returns](Tool::returns) when a program is given the text its
/// agent would be.
pub const TEXT: &str = "text";

/// One tool of a tool set.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tool {
    /// The name in `definition`. Stated beside it so the core reads no JSON;
    /// a limb builds both from one source.
    pub name: String,
    /// The provider's exact tool definition: name, description, input
    /// schema, and whether it is deferred.
    pub definition: String,
    pub audience: Audience,
    /// Whether an agent's call holds something open for as long as it runs,
    /// as `tab` holds a browser tab, so it only ever runs in the
    /// background: called directly, it moves there as soon as its response
    /// is whole ([`crate::call::CallEvent::Backgrounded`]), named by its
    /// label ([`CallId::label`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub held: bool,
    /// What it returns to a program ([`crate::call::Caller::Program`]), in
    /// the words its agent is told it in: with it the tool is a function
    /// there, without it is not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returns: Option<String>,
}

/// Who may call a tool. Max's face renders his tools as controls; an
/// agent's root declares the agent's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Audience {
    Agent,
    Max,
    Both,
}

/// What the brain knows of its connection to a limb on a machine, and which
/// replica speaks for it. Three lifetimes are distinct: the resources (a
/// directory's files outlive everything), the instance (a process: a
/// replica, whose records are the limb's while it is connected) and the
/// connection to it. A connection belongs to the brain that made it, so every limb is
/// unreached from a [`crate::build::Launched`] until the new brain connects
/// to it, and a record from a replica no longer connected is refused.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reach {
    /// Connected as the replica `instance`, running `build`: its records
    /// are the limb's. An instance other than the last one means the limb's
    /// state was lost and it started again with no memory of its calls; a
    /// build older than the brain's is a limb that outlived a relaunch and
    /// has yet to move onto the new build; the same instance on a new build
    /// is a limb that moved, recorded again.
    Connected {
        instance: ReplicaId,
        build: Option<BuildId>,
    },
    /// The connection dropped. Calls sent to it stay sent; the throbber says
    /// "waiting on reconnect" rather than "running".
    Lost,
    /// The brain could not reach it, saying why in the words of whatever
    /// failed: its process could not start, or ended before it connected
    /// (the program is missing, its state is held by another instance), or
    /// its host cannot be reached. The brain tries again while
    /// a task needs it; a task starting on it shows why it is stuck.
    Failed { why: String },
}

/// The first thing a limb says when a brain connects to it: which limb it
/// is, the replica its records are of, and the build it runs. Then
/// [`LimbUp`]s one way and [`LimbDown`]s the other. The brain checks the
/// limb is the one it dialled, and ships it a whole view; a brain that
/// connects again, restarted or rebuilt, is shipped one again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    pub limb: LimbId,
    pub replica: ReplicaId,
    pub build: Option<BuildId>,
}

/// What a limb carries into the build it moves onto: its memory, which
/// `execve` loses.
///
/// **Concept.** A limb superseded by another build
/// ([`LimbRow::Superseded`]) moves onto it in its own process. It executes
/// the bytes of the `attach` that links it (its link's peer's executable,
/// hashed to the build it was asked for), so its pid and everything the
/// kernel holds for it stay: its children and their exit statuses, the
/// reaper above it and the orphans that reaper adopted, its systemd scope,
/// and the descriptors it keeps open across the exec. Only its threads and
/// its memory are lost, and this is that memory: written to `carried.json`
/// in the limb's state directory just before the exec, read by the new
/// image at once, and deleted once its calls run again. The old image
/// first runs the new executable as `serve <limb> --check carried.json`,
/// which reads it with the new build's types and touches nothing; if that
/// fails, the limb stays on its build, saying why, and its calls carry on.
///
/// It crosses between two builds either way round, since a relaunch that
/// goes back moves the limb back: a field one of them may lack has a
/// default and unknown fields are ignored, as in facts. A descriptor never
/// has a default. The new image takes every descriptor, setting
/// close-on-exec, before it starts any thread or process: one leaked into
/// a command's daemon would hold the limb's lock after the limb ended.
///
/// **Vision.** "relaunch the harness with no disruption to me and with no
/// disruption to even agents that are currently executing" (It upgrades
/// itself), reaching the limbs as well as the brain: a server passed to
/// Max, a browser agent's held tab or a four-minute build carries on
/// through a relaunch, and the new build's fixes reach it, while there
/// stays one limb process per brain on each machine (S4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Carried {
    /// The build it moved from, for the line the new image logs.
    #[serde(default)]
    pub from: Option<BuildId>,
    /// The descriptor of the limb's `flock`ed state lock, held through the
    /// exec, so no other instance starts on its state in between.
    pub lock: i32,
    /// The descriptor of its listening socket: a brain that dials during
    /// the exec waits in its backlog.
    pub listener: i32,
    /// The pid of the reaper above it, which the new image does not fork
    /// again: it is still its parent, and the orphans it adopted are still
    /// its children.
    #[serde(default)]
    pub reaper: Option<i32>,
    #[serde(default)]
    pub sets: Vec<CarriedSet>,
    #[serde(default)]
    pub calls: Vec<Moved>,
}

/// A tool set a moving limb had open: its offer, so the new image opens it
/// before any brain links again, and what the set itself remembers.
///
/// **Concept.** `state` is read by the set alone, as its offer's settings
/// are: for the workspace, each agent's own commands and observations, so a
/// `write` after the move isn't refused for the agent's own change; for a
/// browser, the one it launched, by pid, and how it reaches it.
///
/// **Vision.** A move must look like nothing happened, to the agents as to
/// Max: memory left behind would surface as a refused write or a leaked
/// browser rather than as a lost call.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarriedSet {
    pub offer: Offer,
    #[serde(default)]
    pub state: String,
}

/// A call that was running when its limb moved: stopped where all it waits
/// on is outside the limb's memory, and run on from there by the new
/// image's set. It settles once, with its whole outcome, as if no move
/// happened.
///
/// **Concept.** Only a call to a tool its set says can move is moved: a
/// command (`bash`), whose process tree and output pipe the kernel keeps,
/// and a held `tab`, whose target the browser keeps. Any other running
/// call keeps the limb on its build until it settles: most end within
/// moments, and `relaunch`, whose judge must never run the build it
/// judges, within minutes. A call that was only queued behind another of
/// its task's is not moved: it had not started, and the new image starts
/// it from the brain's view.
///
/// **Vision.** A relaunch disrupts no running agent: its call runs on and
/// settles as it would have, never as `Unknown`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Moved {
    pub id: CallId,
    pub call: Call,
    /// Its input's bytes, which the new image needs before any brain ships
    /// it a view.
    pub input: Bytes,
    #[serde(default)]
    pub owner: Option<Owner>,
    #[serde(default)]
    pub dir: Option<PathBuf>,
    /// The tool set that runs it, by its offer's name.
    pub set: String,
    /// Whether its time limit was lifted, as it is for a call passed to Max,
    /// so the new image doesn't stop it at its old deadline.
    #[serde(default)]
    pub lifted: bool,
    /// As its row had it ([`LimbRow::Call`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backgrounded: Option<u64>,
    /// The descriptors it holds across the exec, such as its command's
    /// output pipe. The new image takes them with the limb's own, and closes
    /// those of a call its set cannot run on, which then settles as failed,
    /// saying why.
    #[serde(default)]
    pub fds: Vec<i32>,
    /// What its set needs to run it on, read by the set alone: for a
    /// command, its process group's leader and scope, its deadline, and its
    /// output so far as its truncation holds it; for a tab, its target and
    /// whether it was let go.
    #[serde(default)]
    pub state: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carried_reads_what_another_build_wrote() {
        let newer = r#"{"lock": 3, "listener": 4, "reaper": 17, "next": [1]}"#;
        let carried: Carried = serde_json::from_str(newer).unwrap();
        assert_eq!((carried.lock, carried.listener), (3, 4));
        assert_eq!(carried.reaper, Some(17));
        assert!(carried.sets.is_empty() && carried.calls.is_empty());

        let without_lock = r#"{"listener": 4}"#;
        let refused = serde_json::from_str::<Carried>(without_lock).unwrap_err();
        assert!(refused.to_string().contains("lock"), "{refused}");
    }
}
