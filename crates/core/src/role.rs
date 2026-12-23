//! Roles: what a kind of agent is, in the abstract.

use serde::{Deserialize, Serialize};

use crate::id::{LimbId, ValueId};
use crate::limb::{SHELL, Tool, WORKSPACE};
use crate::resource::Observation;

pub use crate::id::RoleId;

/// A role: the abstract kind of agent. Its system prompt, its model and
/// request parameters, the tool sets its agents hold, and the roles they
/// can start.
///
/// **Concept.** Max (29 Oct): "A role is the abstract thing, and then an
/// agent is the concrete thing. An agent has a context and a working
/// directory and a role. The role includes the agent instructions, the
/// skill set, the tool set." So a role names no limb and no directory. Its
/// tool sets are names ([`Role::tools`]). Each of its agents finds each set
/// on a limb when it is created: the brain's own sets on the brain, every
/// other on the limb of the agent's working directory, or of the brain's
/// own machine for an agent with none. Its instructions and skills come
/// with the sets that carry them: Max's own with `config`, a directory's
/// `AGENTS.md` with the working directory. "Orchestrator", "designer",
/// "engineer" and "chat" are roles; a [`crate::task::Task`] is in exactly
/// one, for life.
///
/// A role that holds only the brain's sets is a meta role: its agents have
/// no working directory and need no process on any machine. Max: "Now that
/// I say meta lim, I think meta role makes more sense. A role can be hosted
/// in the brain."
///
/// What an agent cannot do is what it holds no set for: its role's sets are
/// the minimum every agent in it holds, and facing Max adds the
/// [`crate::limb::MAX`] set ([`crate::task::Mode`]). A role without
/// `meta` cannot spawn, and one without a workspace cannot read files:
/// there is no permission check to get wrong.
/// A tool an agent holds always works; a call can fail only because the
/// world said no or its input means nothing, never because the agent may
/// not.
///
/// Each tool's input holds only what its caller alone knows. What the
/// harness knows (where the caller works, what it holds, whether its root
/// is stale) it decides, and what a role should decide (whether its agents
/// work in a directory, which roles they start) is in the role, so no
/// agent is asked for it and none gets it wrong. What a task can start fresh is its own role's `starts`,
/// checked by the brain's fold against the task whose meta call creates it,
/// so "only the orchestrator launches designers" is the shape of each
/// one's world.
///
/// **Defined and changed.** A version is a fact, stated by the brain's
/// `roles` set when a role file in a repository changes, edited and
/// reviewed like code; the version records the file it came from
/// ([`Role::source`]). A new version takes effect for a task at its next
/// request for `params`, and at its next root for everything else, never
/// under a running context; a task whose root observed the old file is told
/// it changed, at its next request. Max overrides the model and effort for
/// one task ([`Tuning`]).
///
/// **Vision.** "An environment is not just a set of available tools, it is
/// also the context needed to use them"; no permission prompts ("an
/// environment is defined with its permissions; extending them means
/// changing that definition, possibly by another agent"); an agent that
/// "has available the tools, and only those"; effort and
/// model per role.
///
/// **Existing harnesses.** Claude Code's agent files (this repository's
/// `.claude/agents/designer.md`) give a kind a prompt, a model and an
/// effort, and Oh My Pi's add which kinds it may spawn and a thinking level
/// (`ref-oh-my-pi/packages/coding-agent/src/task/agents.ts:20`); both filter
/// one session's tool list per kind, and check the spawn list in the task
/// tool's own code. In each, a changed definition is either ignored by
/// running agents or silently re-rendered under them.
///
/// **Different here.** The definition is a versioned fact, checked by the
/// fold against the task that creates another, not by a filter in a tool;
/// and a change reaches running agents as a dated notice and takes effect
/// at their next root.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Role {
    pub id: RoleId,
    /// What Max and the agents call it: `orchestrator`, `designer`. Unique
    /// among roles.
    pub name: String,
    /// One line on what an agent in it does, for those who can start one.
    #[serde(default)]
    pub description: String,
    /// The role prompt: who an agent in it is and how it works. Rendered
    /// into every root, after the provider identity and before its tool
    /// sets' instructions.
    #[serde(alias = "role")]
    pub prompt: ValueId,
    /// The model every root names, unless the task is tuned to another.
    pub model: String,
    /// The request parameters every turn sends, as the exact JSON object:
    /// effort, thinking, the output limit. Not part of the context, so a new
    /// version applies from each task's next request.
    pub params: ValueId,
    /// The tool sets every agent in it holds, by name, in the order their
    /// tools are declared: `meta`, `web`, `config`, `workspace`, `shell`,
    /// `browser`, currently, or an instance of one (`browser:max`, see
    /// [`crate::limb::kind`]), at most one of each kind. Whether its agents
    /// work in a directory follows from them ([`Role::directory`]). Never
    /// [`crate::limb::MAX`], which facing Max adds.
    #[serde(default)]
    pub tools: Vec<String>,
    /// The roles a task in it can start fresh tasks in. A fork of itself can
    /// always be started: it cannot reach anything its source cannot.
    pub starts: Vec<RoleId>,
    /// The definition this version was read from: a role file at a version.
    /// `None` for a version Max stated directly.
    pub source: Option<Observation>,
}

impl Role {
    /// Whether its agents always have a working directory: it holds
    /// [`WORKSPACE`] or [`SHELL`] ([`Directory::Always`]).
    pub fn works_in_a_directory(&self) -> bool {
        self.tools.iter().any(|t| t == WORKSPACE || t == SHELL)
    }

    /// Whether its agents work in a directory, from the tool sets it holds.
    pub fn directory(&self) -> Directory {
        if self.works_in_a_directory() {
            Directory::Always
        } else if self
            .tools
            .iter()
            .any(|t| crate::limb::kind(t) == crate::limb::BROWSER)
        {
            Directory::Optional
        } else {
            Directory::Never
        }
    }
}

/// Whether an agent of a role works in a directory
/// ([`crate::limb::Workdir`]), given when it is created. It moves to
/// another with `compact_and_continue`'s `dir`, onto a fresh root whose
/// instructions are that directory's.
///
/// **Concept.** The directory is where an agent's files are: for a
/// [`WORKSPACE`] or [`SHELL`] holder, where its file tools and its shell
/// work; for an agent with a browser and neither, where what it downloads lands,
/// so the agent that started it can read the file there. Max's first case
/// (1 Dec): his financial planning chat starts a browser agent in Kibra's
/// profile to export her ChatGPT data, and needs the zip in its own
/// directory.
///
/// **Vision.** "An agent has a context and a working directory and a
/// role." A restricted world: a browser agent gets a place for its
/// downloads without a shell or file tools, which it does not need.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Directory {
    /// It works on files there, or has a shell there: given its parent's directory, or
    /// the one its spawn names, and it must have one.
    Always,
    /// It keeps files there but has no shell or file tools: given its
    /// parent's directory or the one its spawn names, if there is one. With
    /// none, a tool that needs one (a download) says so in band.
    Optional,
    /// Its tools keep no files.
    Never,
}

/// Which limb runs each tool of a task's context.
///
/// Made with the root's `tools` array by [`Binding::new`], from the same
/// tools, so a root cannot declare a tool its binding does not route or
/// route one it does not declare. Carried to every fork of the root, so the
/// same bytes (the root's tool names) mean the same limbs. Every route goes
/// to the limb that hosts one of the task's role's sets for this task,
/// which the brain's fold checks. An agent's call names only its tool and
/// is routed here, which is the whole of the harness's access control.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Binding {
    pub routes: Vec<Route>,
}

impl Binding {
    /// The binding of a new root and the root's exact `tools` array, from
    /// the tools it declares, in order. Tools only Max may call are routed
    /// nowhere and declared nowhere. Refused, with the name, when two sets
    /// offer the same tool name.
    pub fn new(declared: &[Declared]) -> Result<(Binding, String), Duplicate> {
        let mut routes: Vec<Route> = Vec::new();
        let mut tools = String::from("[");
        for Declared { tool, runs } in declared {
            if tool.audience == crate::limb::Audience::Max {
                continue;
            }
            if !routes.is_empty() {
                tools.push(',');
            }
            tools.push_str(&tool.definition);
            for (limb, run) in runs {
                if routes.iter().any(|r| r.tool == *run) {
                    return Err(Duplicate { tool: run.clone() });
                }
                routes.push(Route {
                    tool: run.clone(),
                    limb: *limb,
                    program: tool.returns.is_some(),
                    shown: tool.shown.clone(),
                    of: (*run != tool.name).then(|| tool.name.clone()),
                });
            }
        }
        tools.push(']');
        Ok((Binding { routes }, tools))
    }

    /// The limb that runs `tool` in this context, if the context has it.
    /// A limb from an older record is resolved by the state
    /// (`State::resolve`) before anything is sent to it.
    pub fn limb(&self, tool: &str) -> Option<LimbId> {
        self.routes.iter().find(|r| r.tool == tool).map(|r| r.limb)
    }

    /// What of it a program reaches.
    pub fn for_program(&self) -> Binding {
        Binding {
            routes: (self.routes.iter())
                .filter(|r| r.program)
                .cloned()
                .collect(),
        }
    }
}

/// One tool name in a root, and the limb that runs it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Route {
    pub tool: String,
    pub limb: LimbId,
    /// A program may call it ([`crate::limb::Tool::returns`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub program: bool,
    /// What it does in a program is always shown ([`crate::limb::Tool::shown`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shown: Option<String>,
    /// The tool the root declares it as, where that is another
    /// ([`Declared::runs`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<String>,
}

impl Route {
    /// The name its root declares it under.
    pub fn declared(&self) -> &str {
        self.of.as_deref().unwrap_or(&self.tool)
    }
}

/// One tool as a root declares it, and the offered tools its calls run, each
/// with the limb that hosts it for the task: itself, or, for a tool that
/// opens several kinds of thing, the tool of each kind.
///
/// **Concept.** An agent has one word for one idea: `read` opens a file, its
/// page, a chat. What does each is a tool of its own set, on its own limb. A
/// call is recorded and routed as that tool, so a kind whose set the role
/// lacks has no route, and nothing has to refuse it.
pub struct Declared {
    pub tool: Tool,
    pub runs: Vec<(LimbId, String)>,
}

/// The model and effort chosen for one task, over its role's.
///
/// **Concept.** How a task's requests run, as distinct from what it is:
/// its role and tool sets are its role's for life, but the model and
/// effort are a dial turned while it works, as Max does in any chat app.
/// A field left `None` is the role's. Max sets it on a task
/// ([`crate::task::TaskEvent::Tuned`]) or as he creates one
/// ([`crate::task::Created::tuning`]); an agent sets its own effort, unless
/// he chose it ([`crate::task::Task::effort_by_max`]), and that of one
/// it starts. It takes effect at the task's
/// next request, mid-turn included; a fork, an aside and a resume start
/// with their source's. The brain renders a new root with its model, and
/// each request with its model ([`crate::model_call::ModelCall::model`]) and
/// where its effort changed ([`crate::model_call::ModelCall::efforts`]), so
/// what each response ran at is on its record.
///
/// **Vision.** Effort and model per role, and Max in charge of his usage:
/// a quick question on a cheaper model, a hard problem raised to `xhigh`
/// halfway through, without a new chat or a new role.
///
/// **Cost.** A change of model makes the next request reread the whole context
/// without its cache, which the provider keeps per model. A change of effort
/// keeps it: it is sent as a message where it happens, and what came before
/// is sent as it was. A model that takes no such message rereads the context.
/// The face shows the cost before Max makes such a change on a warm context.
///
/// **Existing harnesses.** Claude Code's `/model` and `/effort` change the
/// session and warn when the cache is warm; claude.ai applies a change from
/// the next response. Both keep it as session state; here it is a fact of
/// the task, so the phone and the PC show and change the same setting.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tuning {
    /// The provider's name for the model, as a root names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<Effort>,
}

impl Tuning {
    /// The model a request of a task in `role` names now.
    pub fn model<'a>(&'a self, role: &'a Role) -> &'a str {
        self.model.as_deref().unwrap_or(&role.model)
    }

    /// This tuning, with `over`'s choices where it makes them: a new task's
    /// own choices over its source's.
    pub fn or(&self, over: &Tuning) -> Tuning {
        Tuning {
            model: over.model.clone().or_else(|| self.model.clone()),
            effort: over.effort.or(self.effort),
        }
    }
}

/// How hard the model thinks: the provider's `output_config.effort`.
///
/// The provider has a level above `xhigh`; it is never used, so it is not
/// here, and a role file that names it is refused (its `FromStr`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Low,
    Medium,
    High,
    XHigh,
}

impl Effort {
    /// Every level, lowest first: what a face offers.
    pub const ALL: [Effort; 4] = [Effort::Low, Effort::Medium, Effort::High, Effort::XHigh];

    /// The provider's name for it.
    pub fn as_str(self) -> &'static str {
        match self {
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
            Effort::XHigh => "xhigh",
        }
    }
}

impl std::fmt::Display for Effort {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// An effort level the harness does not use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownEffort(pub String);

impl std::fmt::Display for UnknownEffort {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0.as_str() {
            "max" => f.write_str("effort `max` is never used: `xhigh` is the ceiling"),
            other => write!(f, "no effort named {other:?}: low, medium, high or xhigh"),
        }
    }
}

impl std::error::Error for UnknownEffort {}

impl std::str::FromStr for Effort {
    type Err = UnknownEffort;

    fn from_str(text: &str) -> Result<Effort, UnknownEffort> {
        Effort::ALL
            .into_iter()
            .find(|e| e.as_str() == text)
            .ok_or_else(|| UnknownEffort(text.to_owned()))
    }
}

/// Two tool sets of one root offer a tool of the same name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Duplicate {
    pub tool: String,
}

impl std::fmt::Display for Duplicate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "two tool sets offer the tool `{}`", self.tool)
    }
}

impl std::error::Error for Duplicate {}
