//! The `config` tool set: Max's own agent configuration, which every role
//! holds.
//!
//! Its instructions are his `CLAUDE.md` and the index of his skills, from
//! his config directory (`~/.claude`). The parts of `CLAUDE.md` for an
//! agent that talks with him ([`FACING`] to [`EVERY`]) go only to a task
//! that holds the [`limb::MAX`] set. `skill` loads one skill and observes
//! the version it returned. It looks again every [`LOOK`] and after each
//! call, so when Max edits a skill, his `CLAUDE.md` or the skills it
//! offers, the set describes itself again and every context that read the
//! old version is told at its next turn: the next root renders what he
//! wrote.
//!
//! It also says when this machine waits for Max to unlock its keyring
//! ([`Keyring`]).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::Duration;

use harness_core::call::Outcome;
use harness_core::fact::{Batch, Fact};
use harness_core::id::{Digest, canonical};
use harness_core::limb::{self, Audience, Instruction, LimbKey, LimbRow, Offer, TEXT, Tool};
use harness_core::resource::{Change, Observation, ResourceKey, Version};
use harness_limb::{Opening, Ran, Report, Rows, Running, ToolSet, Voice, guard, lock};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::absolute;
use crate::keyring::Keyring;

/// The tool set's name.
pub const SET: &str = "config";

/// How often it looks for Max's edits between calls.
const LOOK: Duration = Duration::from_secs(2);

/// The file of Max's own instructions, relative to the directory, and the
/// name of the resource it is among the set's instructions.
const INSTRUCTIONS: &str = "CLAUDE.md";

/// The line in `CLAUDE.md` after which its text is for an agent that talks
/// with Max, until [`EVERY`]. The same file is every other harness's, whole,
/// so the split is marked in it rather than made with a second file.
const FACING: &str = "<!-- For agents that talk with me -->";

/// The line after which its text is for every agent again.
const EVERY: &str = "<!-- For every agent -->";

/// The resource name of the skills index among the set's instructions.
const INDEX: &str = "skills";

/// The resource name, among the set's instructions, of the fault naming
/// the skills offered that cannot be loaded here.
const MISSING: &str = "skills-missing";

/// The resource name, among the set's instructions, of the fault saying that
/// this machine's keyring waits for Max ([`Keyring`]).
const KEYRING: &str = "keyring";

/// The kind of a skill as a resource, named by the skill's name.
const SKILL: &str = "skill";

/// The `config` set's settings: its offer's `config`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// Max's config directory: absolute, or `~/…`.
    pub dir: PathBuf,
    /// A file naming the set of Max's skills it offers, a name a line
    /// (`#` for comments; `name?` for one that only some machines have):
    /// the index lists only these and `skill` loads only these. Every
    /// skill when absent, or when the file is ([`listed`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skills: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            dir: PathBuf::from("~/.claude"),
            skills: None,
        }
    }
}

impl Settings {
    /// The offer of the `config` set with these settings.
    pub fn offer(&self) -> Result<Offer, String> {
        harness_limb::offer(SET, self)
    }

    /// The settings of a `config` offer.
    pub fn parse(config: &str) -> Result<Settings, String> {
        let settings: Settings = harness_limb::settings(config)?;
        Ok(Settings {
            dir: absolute(&settings.dir).map_err(|e| e.to_string())?,
            skills: settings.skills,
        })
    }
}

/// Open the `config` set on its offer's settings.
pub fn open(offer: &Offer, opening: &Opening) -> Result<Arc<dyn ToolSet>, String> {
    let config = Arc::new(Config {
        voice: opening.voice.clone(),
        settings: Mutex::new(Settings::parse(&offer.config)?),
        watched: Mutex::default(),
        keyring: Keyring::default(),
    });
    let set = Arc::downgrade(&config);
    thread::Builder::new()
        .name("config-look".into())
        .spawn(move || look(&set))
        .map_err(|e| format!("cannot start looking for Max's edits: {e}"))?;
    Ok(config)
}

/// Look for Max's edits every [`LOOK`] while the set is open.
fn look(set: &Weak<Config>) {
    loop {
        thread::sleep(LOOK);
        let Some(set) = set.upgrade() else { return };
        if let Err(why) = guard(|| set.refresh()) {
            eprintln!("the tool set `{SET}`, looking for Max's edits: {why}");
        }
    }
}

struct Config {
    voice: Arc<Voice>,
    settings: Mutex<Settings>,
    /// The resources the brain asked to hear about, at the version last
    /// reported.
    watched: Mutex<HashMap<ResourceKey, Version>>,
    keyring: Keyring,
}

impl ToolSet for Config {
    fn describe(&self) -> limb::ToolSet {
        let root = self.root();
        let skills = self.skills();
        let mut instructions = Vec::new();
        if let Ok(own) = fs::read_to_string(root.join(INSTRUCTIONS)) {
            let observes = Observation {
                resource: self.key(INSTRUCTIONS),
                version: Version::Is(Digest::of(own.as_bytes())),
            };
            let (every, facing) = split(&own);
            instructions.push(Instruction {
                observes: observes.clone(),
                text: format!("Max's own instructions, for every agent:\n\n{every}"),
                with: None,
                fault: false,
            });
            if !facing.is_empty() {
                instructions.push(Instruction {
                    observes,
                    text: format!(
                        "Max's own instructions, for an agent that talks with him:\n\n{facing}"
                    ),
                    with: Some(limb::MAX.into()),
                    fault: false,
                });
            }
        }
        let read = [
            (INDEX, index(&skills.found), false),
            (MISSING, skills.fault(), true),
            (KEYRING, self.keyring.fault(), true),
        ];
        for (name, text, fault) in read {
            let Some(text) = text else { continue };
            instructions.push(Instruction {
                observes: Observation {
                    resource: self.key(name),
                    version: Version::Is(Digest::of(text.as_bytes())),
                },
                text,
                with: None,
                fault,
            });
        }
        limb::ToolSet {
            sight: Default::default(),
            name: SET.into(),
            instructions,
            tools: tool(&skills.found).into_iter().collect(),
        }
    }

    fn define(&self, config: &str) -> Result<(), String> {
        *lock(&self.settings) = Settings::parse(config)?;
        Ok(())
    }

    fn apply(&self, rows: &Rows, _connected: bool) {
        if let Some(LimbRow::Watch { known }) = rows.rows.get(&LimbKey::Watch) {
            self.watch(known);
        }
    }

    fn rerun(&self, _tool: &str) -> bool {
        true
    }

    fn run(&self, running: &Running<'_>, report: &mut Report) -> Ran {
        self.outcome(running, report).into()
    }
}

impl Config {
    fn outcome(&self, running: &Running<'_>, report: &mut Report) -> Outcome {
        let outcome = match running.call.tool.as_str() {
            "skill" => self.skill(running.input, report),
            other => report.failed(&format!("Max's config has no tool `{other}`")),
        };
        self.refresh();
        outcome
    }
}

impl Config {
    fn root(&self) -> PathBuf {
        lock(&self.settings).dir.clone()
    }

    fn key(&self, name: &str) -> ResourceKey {
        ResourceKey::Limb {
            limb: self.voice.limb(),
            kind: "instructions".into(),
            name: name.into(),
        }
    }

    /// A resource of this set as it is now; `None` for one it does not
    /// keep.
    fn version_of(&self, resource: &ResourceKey) -> Option<Version> {
        if resource.limb() != Some(self.voice.limb()) {
            return None;
        }
        let text = |path: &Path| match fs::read(path) {
            Ok(bytes) => Version::Is(Digest::of(&bytes)),
            Err(_) => Version::Gone,
        };
        let of = |text: Option<String>| {
            text.map_or(Version::Gone, |t| Version::Is(Digest::of(t.as_bytes())))
        };
        match (resource.kind(), resource.name()) {
            ("instructions", INSTRUCTIONS) => Some(text(&self.root().join(INSTRUCTIONS))),
            ("instructions", INDEX) => Some(of(index(&self.skills().found))),
            ("instructions", MISSING) => Some(of(self.skills().fault())),
            ("instructions", KEYRING) => Some(of(self.keyring.fault())),
            (SKILL, name) => Some(text(&self.skill_file(name))),
            _ => None,
        }
    }

    /// Report each resource of this set the brain watches whose version is
    /// none it knows, and from then on each change.
    fn watch(&self, known: &[Observation]) {
        let mut changes = Vec::new();
        let mut watched = lock(&self.watched);
        watched.retain(|resource, _| known.iter().any(|o| o.resource == *resource));
        for o in known {
            if watched.contains_key(&o.resource) {
                continue;
            }
            let Some(version) = self.version_of(&o.resource) else {
                continue;
            };
            watched.insert(o.resource.clone(), version);
            if known
                .iter()
                .all(|k| k.resource != o.resource || k.version != version)
            {
                changes.push(change(o.resource.clone(), version));
            }
        }
        drop(watched);
        if !changes.is_empty() {
            self.voice.say(Batch {
                values: Vec::new(),
                facts: changes,
            });
        }
    }

    /// Say each watched resource that moved, after describing the set
    /// again if what it says moved too: a root built on hearing of the
    /// change renders the new version.
    fn refresh(&self) {
        let mut changes = Vec::new();
        for (resource, known) in lock(&self.watched).iter_mut() {
            if let Some(version) = self.version_of(resource)
                && version != *known
            {
                *known = version;
                changes.push(change(resource.clone(), version));
            }
        }
        self.voice.redescribe(self.describe(), changes);
    }

    fn skill_file(&self, name: &str) -> PathBuf {
        self.root().join("skills").join(name).join("SKILL.md")
    }

    fn skills(&self) -> Skills {
        skills(&lock(&self.settings))
    }

    fn skill(&self, input: &[u8], report: &mut Report) -> Outcome {
        /// Named as `read`'s path, `skill:NAME`, or by itself, as a context
        /// that has a `skill` tool of its own does.
        #[derive(Deserialize)]
        struct Skill {
            #[serde(alias = "path")]
            name: String,
        }
        let loaded = serde_json::from_slice::<Skill>(input)
            .map_err(|e| format!("invalid input: {e}"))
            .and_then(|Skill { name }| {
                let name = canonical(&name);
                let name = name.strip_prefix("skill:").unwrap_or(&name).to_owned();
                if !self
                    .skills()
                    .found
                    .iter()
                    .any(|(offered, _)| *offered == name)
                {
                    return Err(format!("no skill `{name}`; the index lists them all"));
                }
                let bytes = fs::read(self.skill_file(&name))
                    .map_err(|e| format!("cannot read skill `{name}`: {e}"))?;
                let version = Version::Is(Digest::of(&bytes));
                Ok((String::from_utf8_lossy(&bytes).into_owned(), name, version))
            });
        match loaded {
            Ok((text, name, version)) => {
                let resource = ResourceKey::Limb {
                    limb: self.voice.limb(),
                    kind: SKILL.into(),
                    name,
                };
                report.completed(&text, vec![Observation { resource, version }])
            }
            Err(message) => report.failed(&message),
        }
    }
}

/// One name the skills file offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    /// Where the file names it: `path:line`.
    pub at: String,
    /// Written `name?`: only some of Max's machines have it, so its absence
    /// here is no mistake in the file.
    pub somewhere: bool,
}

/// The names the skills file at `path` offers; `None` when there is no
/// file there, which offers every skill. A line that is not one name, or
/// names one twice, is refused, naming it.
pub fn listed(path: &Path) -> Result<Option<Vec<Listed>>, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let mut names: Vec<Listed> = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let at = format!("{}:{}", path.display(), i + 1);
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let (name, somewhere) = line.strip_suffix('?').map_or((line, false), |n| (n, true));
        let word = |c: char| c.is_ascii_alphanumeric() || "-_.:".contains(c);
        if name.is_empty() || !name.chars().all(word) {
            return Err(format!(
                "{at}: `{line}` is not a skill's name, nor one with `?`"
            ));
        }
        if let Some(first) = names.iter().find(|l| l.name == name) {
            return Err(format!("{at}: `{name}` again, after {}", first.at));
        }
        names.push(Listed {
            name: name.into(),
            at,
            somewhere,
        });
    }
    Ok(Some(names))
}

/// The skills `settings` offer, read now from Max's config directory.
#[derive(Clone, Debug, Default)]
pub struct Skills {
    /// Each one offered that is here, by name, with when to load it from
    /// its `SKILL.md` frontmatter.
    pub found: Vec<(String, String)>,
    /// Each one the skills file names that is not here.
    pub missing: Vec<Listed>,
    /// Why the skills file cannot be read, which offers none.
    pub unreadable: Option<String>,
}

impl Skills {
    /// What an agent and Max are told of the skills offered that cannot be
    /// loaded here; none when every one can.
    pub fn fault(&self) -> Option<String> {
        if let Some(why) = &self.unreadable {
            return Some(format!(
                "The skills file offers no skills, since it cannot be read: {why}"
            ));
        }
        // One marked as only on some machines is not missed, so it is no
        // fault.
        let names: Vec<String> = (self.missing.iter())
            .filter(|l| !l.somewhere)
            .map(|l| format!("`{}`", l.name))
            .collect();
        (!names.is_empty()).then(|| {
            format!(
                "Max's skills file offers skills this machine does not have, and that it does not mark as only on some machines, so you cannot read them: {}.",
                names.join(", ")
            )
        })
    }
}

/// The skills `settings` offer, and which of those named are missing here.
pub fn skills(settings: &Settings) -> Skills {
    let only = match settings.skills.as_deref().map(listed) {
        None | Some(Ok(None)) => None,
        Some(Ok(Some(only))) => Some(only),
        Some(Err(why)) => {
            return Skills {
                unreadable: Some(why),
                ..Skills::default()
            };
        }
    };
    let mut found: Vec<(String, String)> = fs::read_dir(settings.dir.join("skills"))
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let text = fs::read_to_string(e.path().join("SKILL.md")).ok()?;
            let front = text.strip_prefix("---\n")?.split_once("\n---")?.0;
            let field = |k: &str| {
                front
                    .lines()
                    .find_map(|l| l.strip_prefix(k)?.strip_prefix(':'))
                    .map(|v| v.trim().trim_matches('"').to_string())
            };
            let name = e.file_name().into_string().ok()?;
            (field("name")? == name).then_some((name, field("description").unwrap_or_default()))
        })
        .filter(|(name, _)| (only.as_ref()).is_none_or(|only| only.iter().any(|l| l.name == *name)))
        .collect();
    found.sort();
    let missing = (only.into_iter().flatten())
        .filter(|l| !found.iter().any(|(name, _)| *name == l.name))
        .collect();
    Skills {
        found,
        missing,
        unreadable: None,
    }
}

fn change(resource: ResourceKey, version: Version) -> Fact {
    Fact::Change(Change {
        resource,
        version,
        by: None,
        content: None,
        wakes: false,
    })
}

/// Max's instructions split into those for every agent and those for an
/// agent that talks with him, each without the marker lines and with no
/// run of blank lines where a part was taken out.
fn split(own: &str) -> (String, String) {
    let (mut every, mut facing) = (Vec::new(), Vec::new());
    let mut to_facing = false;
    for line in own.lines() {
        match line.trim() {
            FACING => to_facing = true,
            EVERY => to_facing = false,
            _ if to_facing => facing.push(line),
            _ => every.push(line),
        }
    }
    let join = |mut lines: Vec<&str>| {
        lines.dedup_by(|a, b| a.trim().is_empty() && b.trim().is_empty());
        lines.join("\n").trim().to_owned()
    };
    (join(every), join(facing))
}

/// The skills index: each skill offered and when to load it; none when
/// none is.
fn index(skills: &[(String, String)]) -> Option<String> {
    let lines: Vec<String> = skills
        .iter()
        .map(|(name, when)| format!("- {name}: {when}"))
        .collect();
    if lines.is_empty() {
        return None;
    }
    Some(format!(
        "Max's skills: load one with `read`, as `skill:NAME`, when its description says to, before doing what it covers.\n\n{}",
        lines.join("\n")
    ))
}

/// What reads a skill, when any is offered: its description is what `read`'s
/// `path` says of it.
fn tool(skills: &[(String, String)]) -> Option<Tool> {
    if skills.is_empty() {
        return None;
    }
    let definition = json!({
        "name": "skill",
        "description": "`skill:NAME`: one of Max's skills, its full instructions.",
        "input_schema": {
            "type": "object",
            "properties": { "path": { "type": "string" } },
            "required": ["path"]
        }
    });
    Some(Tool {
        name: "skill".into(),
        definition: definition.to_string(),
        audience: Audience::Both,
        held: false,
        returns: Some(TEXT.into()),
        shown: None,
    })
}
