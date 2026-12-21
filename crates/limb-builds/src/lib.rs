//! The builds tool set: relaunches its brain onto a target build, as a
//! call of the harness's core model, through a rehearsal and a gated
//! opening, and goes back if the new build dies just after it opens
//! ([`harness_core::build`] holds the model, [`relaunch`] the procedure).
//!
//! **Concept.** Offered by the limb on the brain's machine, its resource is
//! the brain's own service, the systemd user unit its settings name
//! ([`Settings`]). Its `relaunch` tool names its target (`main`,
//! `previous` or a commit: [`relaunch`]), and refuses in band a commit no
//! branch has, one off `main` that lacks some of it, one on `main` that
//! doesn't descend from the running build (other than the build before),
//! a second relaunch while
//! one is under way, a build that fails its rehearsal, and a one-way
//! relaunch unless the call says `one_way`: each before anything touches
//! the live database, since the call's result arrives only after the
//! relaunch. Otherwise the running brain drains and stops, the new build
//! starts as a candidate, and the call settles once, after a window in which the limb watches the opened
//! build: with the stage it reached ([`Ended::stage`]), then its words,
//! which the face reads as where the relaunch stands.
//!
//! The limb is a process of the build that was running, and outlives the
//! brain it relaunches, so the judge of the new build, and the way back,
//! never run the new build's code.
//!
//! The limb's executable, `harness-limb`, also relaunches a unit by hand
//! (`relaunch`), and starts a stored build for a brain's first launch
//! (`start`): what `dev/serve` runs.

pub mod relaunch;

use std::sync::{Arc, Mutex};

use harness_core::call::Outcome;
use harness_core::id::Digest;
use harness_core::limb::{self, Audience, Instruction, Offer, Tool};
use harness_core::resource::{Observation, ResourceKey, Version};
use harness_limb::{Opening, Ran, Report, Running, ToolSet, Voice, lock};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::relaunch::{Asked, Ended};

/// The tool set's name.
pub const SET: &str = "builds";
/// Its one tool.
pub const RELAUNCH: &str = "relaunch";
/// The kind of its resource: the brain's service.
const SERVICE: &str = "service";
/// The environment variable that tells a brain the `relaunch` call that
/// started it: `Launch::Relaunched`'s `by`. In the unit's environment, not
/// its command line, which a way back starts again as it was.
pub const RELAUNCHED_BY: &str = "HARNESS_RELAUNCHED_BY";

/// The builds set's settings: its offer's `config`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// The brain's systemd user unit, `harness-NAME.service`. `None` for a
    /// brain no unit runs, such as a test brain: it cannot be relaunched.
    pub unit: Option<String>,
}

impl Settings {
    /// The settings for the brain this process is: the unit whose cgroup
    /// it is in, if that is a brain's.
    pub fn here() -> Settings {
        let cgroup = std::fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
        let unit = cgroup
            .lines()
            .filter_map(|l| l.rsplit('/').next())
            .find(|u| u.starts_with("harness-") && u.ends_with(".service"))
            .map(String::from);
        Settings { unit }
    }

    /// The offer of the builds set with these settings.
    pub fn offer(&self) -> Result<Offer, String> {
        harness_limb::offer(SET, self)
    }
}

/// Open the builds set on its offer's settings.
pub fn open(offer: &Offer, opening: &Opening) -> Result<Arc<dyn ToolSet>, String> {
    Ok(Arc::new(Builds {
        voice: opening.voice.clone(),
        settings: Mutex::new(harness_limb::settings(&offer.config)?),
    }))
}

/// The builds set of one limb.
struct Builds {
    voice: Arc<Voice>,
    settings: Mutex<Settings>,
}

impl ToolSet for Builds {
    fn describe(&self) -> limb::ToolSet {
        let unit = lock(&self.settings).unit.clone();
        let text = format!(
            "## Relaunching the harness\n\n\
`relaunch` moves the brain you run on ({}) onto a target build, and every session, yours included, \
carries on from the same records on the new build. The target is `main`, the latest commit of the \
harness's `main`; a commit of any pushed branch that contains all of `main`, so you can relaunch work \
before it merges; a commit of `main` that descends from the running build; or `previous`, the build \
this brain ran before the one it runs, to go back. It takes \
the commit's build from the build store (CI's, or built on this machine), and rehearses it beside the running brain: the new build's gate on a copy of the \
database, two scratch brains of it making a tool round trip through the running build's limb and its \
own, and the running build reading back what they wrote. Then the brain stops (its requests in flight \
finish first), and the new build opens only once its gate has passed on the live database, writing \
nothing before. For a few minutes after it opens, if its process ends, the harness goes back to the \
build before. The call returns once, after that, saying how it went; your next turn may be on either \
build.\n\n\
A relaunch the running build can read back needs nothing more. One it cannot is one-way: going back \
after it skips what the older build cannot read and may run a call a second time. It is refused, naming \
what could not be read; that is a sign to go back to the design and make the change readable by the \
running build. Say `one_way` only when one-way cannot be avoided. Relaunch only at a moment no other \
agent's work would be lost.\n",
            unit.as_deref()
                .unwrap_or("no systemd unit: it cannot be relaunched")
        );
        limb::ToolSet {
            sight: Default::default(),
            name: SET.into(),
            instructions: vec![Instruction {
                with: None,
                fault: false,
                observes: Observation {
                    resource: ResourceKey::Limb {
                        limb: self.voice.limb(),
                        kind: "instructions".into(),
                        name: SET.into(),
                    },
                    version: Version::Is(Digest::of(text.as_bytes())),
                },
                text,
            }],
            tools: vec![tool()],
        }
    }

    fn define(&self, config: &str) -> Result<(), String> {
        *lock(&self.settings) = harness_limb::settings(config)?;
        Ok(())
    }

    /// The relaunch, to its end ([`relaunch::relaunch`]). Never stopped
    /// part way: stopping the brain mid-way is the one thing it must not
    /// leave half done.
    fn run(&self, running: &Running<'_>, report: &mut Report) -> Ran {
        self.outcome(running, report).into()
    }
}

impl Builds {
    fn outcome(&self, running: &Running<'_>, report: &mut Report) -> Outcome {
        if running.call.tool != RELAUNCH {
            return report.failed(&format!(
                "the builds set has no tool `{}`",
                running.call.tool
            ));
        }
        let request = match serde_json::from_slice::<Request>(running.input) {
            Ok(request) => request,
            Err(e) => return report.failed(&format!("the input: {e}")),
        };
        let Some(unit) = lock(&self.settings).unit.clone() else {
            return report.failed("no systemd unit runs this brain, so it cannot be relaunched");
        };
        let say = {
            let unit = unit.clone();
            move |line: &str| eprintln!("{unit}: {line}")
        };
        let asked = Asked {
            target: request.target,
            one_way: request.one_way,
            args: None,
            now: request.now,
        };
        let ended = relaunch::relaunch(&unit, &asked, Some(running.id), &say);
        let said = format!("{}: {}", ended.stage(), ended.words());
        say(&said);
        match ended {
            Ended::Opened(_) => {
                let commit =
                    relaunch::Running::of(&unit).map_or_else(|_| String::new(), |r| r.commit);
                report.completed(&said, vec![observe(&self.voice, &unit, &commit)])
            }
            Ended::Held(_)
            | Ended::Refused(_)
            | Ended::Unchecked(_)
            | Ended::Failed(_)
            | Ended::WentBack(_) => report.failed(&said),
        }
    }
}

/// The service as running `commit`.
fn observe(voice: &Voice, unit: &str, commit: &str) -> Observation {
    Observation {
        resource: ResourceKey::Limb {
            limb: voice.limb(),
            kind: SERVICE.into(),
            name: unit.into(),
        },
        version: Version::Is(Digest::of(commit.as_bytes())),
    }
}

/// A `relaunch` call's input.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    target: String,
    #[serde(default)]
    one_way: bool,
    #[serde(default)]
    now: bool,
}

fn tool() -> Tool {
    let definition = json!({
        "name": RELAUNCH,
        "description": "Relaunch the harness onto a target build, through a rehearsal and a gated opening. It \
    returns a few minutes after the new build opens, or when the relaunch is refused or fails, saying the stage \
    it reached and whether the harness went back.",
        "input_schema": { "type": "object", "properties": {
            "target": { "type": "string", "description": "`main`; a commit of a pushed branch that contains all of \
    `main`; a commit of `main` that descends from the running build; or `previous`, the build this brain ran \
    before this one." },
            "one_way": { "type": "boolean", "description": "Go ahead with a one-way relaunch, one the running build \
    cannot read back. Only when one-way cannot be avoided: a relaunch refused as one-way is a sign to change the \
    design instead." },
            "now": { "type": "boolean", "description": "Take over as soon as the new build is ready. Without it, \
    the takeover waits until Max has made no input for a while, or clicks to switch on his page. Say it to go back, \
    or when testing relaunch on a brain of your own." },
        }, "required": ["target"] },
    });
    Tool {
        name: RELAUNCH.into(),
        definition: definition.to_string(),
        audience: Audience::Agent,
        held: false,
    }
}
