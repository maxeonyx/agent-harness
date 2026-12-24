//! The `roles` tool set the brain offers: the definitions of the kinds of
//! agent, read from role files into [`Role`] versions, which the brain
//! states. The files are read on a thread of the brain's process
//! ([`watch`]), and the brain turns what it read into facts ([`batch`]).
//!
//! A role file is Claude Code's agent file with the harness's keys added, so
//! one file defines a role for both while the work moves between them:
//!
//! ```text
//! ---
//! name: engineer
//! description: Builds one task …
//! model: opus
//! effort: medium
//! tools: [meta, web, user, workspace]
//! starts: []
//! ---
//! The role prompt.
//! ```
//!
//! `tools` names the tool sets its agents hold, in the order their tools
//! are declared: the brain's own (`meta`, `web`, `history`) and those of
//! the limb on a machine (`config`, `workspace`, `browser`);
//! never `max`, which a task facing Max holds on top of them. A role
//! holding `workspace` gives each agent a working directory. `starts` names the
//! roles it can start fresh tasks in. `extends` names a role whose prompt
//! comes before this one's own, so what several say is written once. Claude
//! Code ignores the keys it does not know.
//!
//! A role is a resource of the brain's limb ([`source`]), by its name, as
//! each build brings its role files in a directory of its own. Each version
//! of a role records which it is ([`Role::source`]), and the brain states
//! each new one as a change, so a task whose root embodies the old one is
//! told. A role is restated only when its file says something else.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use harness_core::fact::{Batch, Fact};
use harness_core::id::{Digest, LimbId, RoleId, Time};
use harness_core::limb::Offer;
use harness_core::resource::{Change, Observation, ResourceKey, Version};
use harness_core::role::{Effort, Role, UnknownEffort};
use harness_core::value::Bytes;
use harness_provider::Offered;
use serde::{Deserialize, Serialize};

/// The tool set's name, as the brain's limb offers it.
pub const SET: &str = "roles";

/// How often the role files are read again.
const EVERY: Duration = Duration::from_secs(2);

/// The `roles` offer's settings: where the role files are.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub dir: PathBuf,
}

impl Settings {
    pub fn offer(&self) -> Offer {
        Offer {
            set: SET.into(),
            config: serde_json::to_string(self).unwrap_or_default(),
        }
    }

    /// The settings of `offer`, if they parse.
    pub fn of(offer: &Offer) -> Option<Settings> {
        serde_json::from_str(&offer.config).ok()
    }
}

/// What a role's `model` resolves against, for one run of the brain.
#[derive(Clone, Debug, Default)]
pub struct Models {
    pub offered: Offered,
    /// The model every role runs on, over its file's: `--model scripted`
    /// for a brain that costs nothing.
    pub every: Option<String>,
    /// The effort every role runs at, over its file's: `--model sonnet/low`.
    pub effort: Option<Effort>,
}

impl Models {
    /// The provider's name for the model a role naming `named` runs on:
    /// [`resolved`](harness_provider::resolve) against the models on offer,
    /// then against the one its role had (`before`), so an alias
    /// keeps its model while the provider cannot be asked; else as named,
    /// for the provider to refuse.
    fn resolve(&self, named: &str, before: Option<&str>) -> String {
        let named = self.every.as_deref().unwrap_or(named);
        let offered = self.offered.now();
        let ids = offered.iter().map(|m| m.id.as_str()).chain(before);
        harness_provider::resolve(named, ids)
            .unwrap_or(named)
            .to_owned()
    }
}

/// Read the role files in `dir` every few seconds, handing `read` each
/// reading that differs from the last: the files, or why they cannot be
/// read; and again once the models `offered`, which the files' aliases
/// resolve against, are others. Returns once `read` says no one is
/// listening.
pub fn watch(dir: &Path, offered: &Offered, read: impl Fn(Result<Vec<File>, String>) -> bool) {
    let mut last = None;
    loop {
        // Before the files, so a list that lands as they are read is seen
        // the next time.
        let models = offered.now();
        let now = self::read(dir);
        let files: Result<Vec<(String, Version)>, String> = (now.as_ref())
            .map(|files| (files.iter().map(|f| (f.path.clone(), f.version))).collect())
            .map_err(String::clone);
        let seen = (models, files);
        if last.as_ref() != Some(&seen) {
            last = Some(seen);
            if !read(now) {
                return;
            }
        }
        std::thread::sleep(EVERY);
    }
}

/// One role file, parsed.
pub struct File {
    /// The file it was read from, and its version, with that of the file
    /// it extends.
    pub path: String,
    /// The line each frontmatter key is on.
    pub lines: BTreeMap<&'static str, usize>,
    pub version: Version,
    pub name: String,
    pub description: String,
    /// As the file names it: an alias, an id, or `scripted`.
    pub model: String,
    /// How hard it thinks: its request parameters' `output_config.effort`.
    pub effort: Effort,
    /// The tool sets it holds, by name.
    pub tools: Vec<String>,
    pub starts: Vec<String>,
    /// The role whose prompt comes first in `prompt`, once [`read`].
    extends: Option<String>,
    pub prompt: String,
}

/// Every `*.md` role file in `dir`.
pub fn read(dir: &Path) -> Result<Vec<File>, String> {
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| format!("the roles {dir:?}: {e}"))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "md"))
        .collect();
    paths.sort();
    let files: Vec<File> = paths
        .iter()
        .map(|p| {
            let path = p.display().to_string();
            let text = std::fs::read_to_string(p).map_err(|e| format!("{path}: {e}"))?;
            let mut role = parse(&text).map_err(|(line, e)| format!("{path}:{line}: {e}"))?;
            role.path = path;
            role.version = Version::Is(Digest::of(text.as_bytes()));
            Ok(role)
        })
        .collect::<Result<_, String>>()?;
    let extended = (files.iter()).map(|f| extended(f, &files));
    let extended: Vec<_> = extended.collect::<Result<_, _>>()?;
    Ok((files.into_iter().zip(extended))
        .map(|(file, extended)| match extended {
            Some((prompt, version)) => File {
                prompt,
                version,
                ..file
            },
            None => file,
        })
        .collect())
}

/// The prompt of a file that extends another, after the other's, and the
/// version of the two together.
fn extended(file: &File, files: &[File]) -> Result<Option<(String, Version)>, String> {
    let Some(name) = &file.extends else {
        return Ok(None);
    };
    let at = file.at("extends");
    let base = (files.iter().find(|f| f.name == *name))
        .ok_or_else(|| format!("{at}: no role `{name}` to extend"))?;
    if base.extends.is_some() {
        return Err(format!("{at}: `{name}` extends another role itself"));
    }
    let versions = format!("{:?} {:?}", base.version, file.version);
    Ok(Some((
        format!("{}\n\n{}", base.prompt, file.prompt),
        Version::Is(Digest::of(versions.as_bytes())),
    )))
}

/// The keys a role's frontmatter may have: a plain value each, except the
/// lists, which are written `[a, b]`.
const KEYS: [&str; 7] = [
    "name",
    "description",
    "model",
    "effort",
    "tools",
    "starts",
    "extends",
];
const LISTS: [&str; 2] = ["tools", "starts"];

/// A role file: frontmatter of one `key: value` per line, then the prompt.
/// The frontmatter is a subset of YAML, and anything outside it (a quoted,
/// folded or multi-line value, an unknown or repeated key) is refused
/// rather than misread, with the line it is on.
fn parse(text: &str) -> Result<File, (usize, String)> {
    let rest = (text.strip_prefix("---\n")).ok_or((1, "no frontmatter".into()))?;
    let (front, prompt) =
        (rest.split_once("\n---\n")).ok_or((1, "unterminated frontmatter".into()))?;
    let mut keys: BTreeMap<&'static str, (usize, &str)> = BTreeMap::new();
    for (i, line) in front.lines().enumerate() {
        // The file's first line is the opening `---`.
        let at = i + 2;
        if line.trim().is_empty() {
            continue;
        }
        let outside = || {
            (
                at,
                format!("`{line}` is outside the frontmatter this harness reads"),
            )
        };
        let (key, value) = line.split_once(':').ok_or_else(outside)?;
        let key = *KEYS.iter().find(|k| **k == key).ok_or_else(outside)?;
        let value = value.trim();
        let ok = if LISTS.contains(&key) {
            value.starts_with('[') && value.ends_with(']')
        } else {
            !value.starts_with(['"', '\'', '|', '>', '[', '{', '&', '*', '!', '#'])
        };
        if !ok || keys.insert(key, (at, value)).is_some() {
            return Err(outside());
        }
    }
    let at = |k: &str| keys.get(k).map_or(1, |(at, _)| *at);
    let one = |k: &str| keys.get(k).map(|(_, v)| v.to_string());
    let list = |k: &str| -> Vec<String> {
        keys.get(k)
            .map(|(_, v)| &v[1..v.len() - 1])
            .into_iter()
            .flat_map(|v| v.split(','))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    };
    let model = one("model").ok_or((1, "no `model`".to_owned()))?;
    let tools = list("tools");
    for (i, set) in tools.iter().enumerate() {
        if set == harness_core::limb::MAX {
            return Err((
                at("tools"),
                format!("`tools` holds `{set}`, which no role names: a task facing Max holds it"),
            ));
        }
        // Every instance of a kind has the same tools: a role holds at most one.
        let kind = harness_core::limb::kind(set);
        if let Some(other) = tools[..i]
            .iter()
            .find(|t| harness_core::limb::kind(t) == kind)
        {
            return Err((
                at("tools"),
                format!(
                    "`tools` holds both `{other}` and `{set}`: a role holds at most one tool set of a kind"
                ),
            ));
        }
    }
    let effort: Effort = match one("effort") {
        Some(named) => named
            .parse()
            .map_err(|e: UnknownEffort| (at("effort"), e.to_string()))?,
        None => Effort::Medium,
    };
    Ok(File {
        path: String::new(),
        lines: keys.iter().map(|(k, (at, _))| (*k, *at)).collect(),
        version: Version::Gone,
        name: one("name").ok_or((1, "no `name`".to_owned()))?,
        description: one("description").unwrap_or_default(),
        model,
        effort,
        tools,
        starts: list("starts"),
        extends: one("extends"),
        prompt: prompt.trim().to_string(),
    })
}

impl File {
    /// Where the file says `key`: `path:line`.
    fn at(&self, key: &str) -> String {
        format!(
            "{}:{}",
            self.path,
            self.lines.get(key).copied().unwrap_or(1)
        )
    }
}

/// Why the role files cannot be the roles, a line each naming the file and
/// line: a role named twice, a tool set of a kind none of `offered` is, or
/// a role to start that no file defines.
pub fn refused<'a>(files: &[File], offered: impl IntoIterator<Item = &'a Offer>) -> Vec<String> {
    // `max` is no role's to name: `parse` refused it.
    let kinds: Vec<&str> = (offered.into_iter())
        .map(|o| harness_core::limb::kind(&o.set))
        .filter(|kind| *kind != harness_core::limb::MAX)
        .collect();
    let mut whys = Vec::new();
    for (i, f) in files.iter().enumerate() {
        if let Some(first) = files[..i].iter().find(|o| o.name == f.name) {
            whys.push(format!(
                "{}: the role `{}` again, after {}",
                f.at("name"),
                f.name,
                first.at("name")
            ));
        }
        for set in &f.tools {
            if !kinds.contains(&harness_core::limb::kind(set)) {
                whys.push(format!(
                    "{}: no tool set `{set}`: the limbs offer only {}",
                    f.at("tools"),
                    kinds.join(", ")
                ));
            }
        }
        for role in &f.starts {
            if !files.iter().any(|o| o.name == *role) {
                whys.push(format!("{}: no role `{role}` to start", f.at("starts")));
            }
        }
    }
    whys
}

/// The role `file` defines as its agents' roots embody it: its version moves
/// only with what a root holds of it, its prompt, its tools and the roles it
/// starts. The model and effort are each request's, and the description is
/// for whoever starts one.
fn source(file: &File, owner: LimbId) -> Observation {
    let embodied = serde_json::json!([file.prompt, file.tools, file.starts]);
    Observation {
        resource: ResourceKey::Limb {
            limb: owner,
            kind: "role".into(),
            name: file.name.clone(),
        },
        version: Version::Is(Digest::of(embodied.to_string().as_bytes())),
    }
}

/// The batch that brings the roles up to the role files: each role that
/// is new or says something else, as a new version, with the change to
/// what its agents hold of it, and each whose file is gone, as gone (`gone`
/// says which are already). Ids are kept by name from `current`; a new role's is its fact's
/// event at `at`, the record the batch is said in. `owner` is the brain's
/// limb, whose resources the roles are; the tool sets the roles name are
/// of the kinds the limbs `offered`. Refused as [`refused`] says.
pub fn batch<'a>(
    files: &[File],
    current: &[&Role],
    gone: impl Fn(&ResourceKey) -> bool,
    offered: impl IntoIterator<Item = &'a Offer>,
    models: &Models,
    owner: LimbId,
    at: Time,
) -> Result<Batch, Vec<String>> {
    let whys = refused(files, offered);
    if !whys.is_empty() {
        return Err(whys);
    }
    let existing = |name: &str| current.iter().find(|r| r.name == name).copied();
    // New roles first, so each one's fact is at the index its id names.
    let mut order: Vec<&File> = files
        .iter()
        .filter(|f| existing(&f.name).is_none())
        .collect();
    let fresh = order.len();
    order.extend(files.iter().filter(|f| existing(&f.name).is_some()));
    let ids: BTreeMap<&str, RoleId> = order
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let id = existing(&f.name).map_or_else(|| RoleId(at.event(i as u32)), |r| r.id);
            (f.name.as_str(), id)
        })
        .collect();
    let mut batch = Batch::default();
    let mut changes = Vec::new();
    for (i, f) in order.into_iter().enumerate() {
        let prompt = Bytes::from(f.prompt.as_str());
        let effort = models.effort.unwrap_or(f.effort);
        let params = serde_json::json!({
            "max_tokens": 64000,
            "thinking": {"type": "adaptive", "display": "summarized"},
            "output_config": {"effort": effort},
        });
        let params = Bytes::from(params.to_string());
        let source = source(f, owner);
        let old = existing(&f.name);
        let role = Role {
            id: ids[f.name.as_str()],
            name: f.name.clone(),
            description: f.description.clone(),
            prompt: prompt.id(),
            model: models.resolve(&f.model, old.map(|r| r.model.as_str())),
            params: params.id(),
            tools: f.tools.clone(),
            starts: f
                .starts
                .iter()
                // Each is a file's: `refused` said so.
                .filter_map(|s| ids.get(s.as_str()).copied())
                .collect(),
            source: Some(source.clone()),
        };
        let back = gone(&source.resource);
        if i >= fresh && old == Some(&role) && !back {
            continue;
        }
        if old.and_then(|r| r.source.as_ref()) != Some(&source) || back {
            changes.push(Fact::Change(Change {
                resource: source.resource,
                version: source.version,
                by: None,
                content: None,
                wakes: false,
            }));
        }
        batch.values.extend([prompt, params]);
        batch.facts.push(Fact::Role(role));
    }
    let left = (current.iter())
        .filter(|r| !files.iter().any(|f| f.name == r.name))
        .filter_map(|r| Some(&r.source.as_ref()?.resource))
        .filter(|key| matches!(key, ResourceKey::Limb { limb, .. } if *limb == owner))
        .filter(|key| !gone(key));
    changes.extend(left.map(|key| {
        Fact::Change(Change {
            resource: key.clone(),
            version: Version::Gone,
            by: None,
            content: None,
            wakes: false,
        })
    }));
    batch.facts.extend(changes);
    Ok(batch)
}
