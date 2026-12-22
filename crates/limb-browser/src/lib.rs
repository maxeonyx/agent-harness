//! The browser tool set: a real browser that agents drive with scripts, as
//! calls of the harness's core model.
//!
//! **Concept.** A limb that offers a browser set shares one browser
//! profile among the agents whose roles hold it, as forks share a
//! directory. Each instance of the kind ([`harness_core::limb::kind`]) is
//! one profile, and its settings say how it is reached ([`Reach`]): a
//! browser it launches, in a systemd scope of its own and with a profile of
//! its own in the set's state (`browser`), or a profile of Max's own Edge
//! through the Edge keeper (`browser:max`, `browser:kibra`). Either way it
//! drives it over the Chrome DevTools Protocol ([`cdp`]). It connects at
//! the first call that needs it, so a browser that cannot be reached fails
//! only those calls, in band, with words that say what would fix it.
//!
//! A tab an agent opens is held by a running call: the `tab` tool, run in
//! the background, whose background name is the tab's name. So a tab is
//! owned as background work is ([`harness_core::call::Owner`]): it closes
//! when its owner stops the call, it keeps an agent from finishing until
//! it decides, and `pass` hands it, open, to the task that started its
//! owner or to Max. The brain says who owns each call in its row, so the
//! limb lets a script use only its own task's tabs and Max's: the tabs
//! passed to him, and those he opened himself, which no call holds and no
//! script can close. A popup a held tab opened (its opener, through any
//! popups between) is that tab's holder's. A tab is a resource of kind
//! `tab`, named by its target id, whose version is its URL: a result that
//! read a tab observes it, so Max navigating the tab is a notice at the
//! agent's next turn.
//!
//! The tools read pages with scripts rather than pictures: `browser` runs
//! a script that drives tabs in a QuickJS sandbox ([`harness_script`]),
//! `page` runs JavaScript in one tab, and `screenshot` is the costly
//! exception ([`tools`]).
//!
//! Beside the tool set, a [`Page`] in a headless browser of its own is
//! opened at one address after another, saying what is wrong at each (an
//! exception, a control with no accessible name): a relaunch's rehearsal
//! opening the new build's page at its map and each live chat.

mod cdp;
mod chrome;
mod load;
mod tools;

use std::collections::HashMap;
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use harness_core::call::{Caller, Outcome, Output, Owner};
use harness_core::fact::{Batch, Fact};
use harness_core::id::{CallId, Digest, TaskId};
use harness_core::limb::{self, Instruction, LimbKey, LimbRow, Moved, Offer};
use harness_core::resource::{Change, Observation, ResourceKey, Version};
use harness_limb::{Opening, Ran, Report, Rows, Running, ToolSet, Voice, lock};
use harness_runtime::{Cancel, Group};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

pub use crate::load::{Opened, Page};
use crate::tools::{BROWSER, PAGE, SCREENSHOT, TAB};

/// The tool set's kind.
pub const SET: &str = harness_core::limb::BROWSER;

/// How long one DevTools command may take.
const COMMAND: Duration = Duration::from_secs(30);
/// How long a `browser` script may run.
const SCRIPT: Duration = Duration::from_secs(120);
/// The most of a result a context is shown.
const SHOWN: usize = 40_000;

/// Where a browser set's profile is: its offer's `config`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reach {
    /// A browser the limb launches on a profile of the set's own:
    /// `chrome`, or Playwright's chrome-headless-shell; with
    /// `--headless=new` if `headless`, for a full Chrome on a machine with
    /// no display.
    Launch {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        chrome: Option<PathBuf>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        headless: bool,
    },
    /// A profile of Max's own Edge, through the Edge keeper on this
    /// machine, or at `ssh destination`: `profile` names it by its signed-in account, or
    /// by its name if none (`harness_edge::Hello::profile`).
    Keeper {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        destination: Option<String>,
        profile: String,
    },
}

impl Default for Reach {
    fn default() -> Reach {
        Reach::Launch {
            chrome: None,
            headless: false,
        }
    }
}

impl Reach {
    /// Where the browser is, in words for the instructions.
    fn place(&self) -> String {
        match self {
            Reach::Launch { .. } => {
                "a browser on this machine with no window: Max cannot see it".into()
            }
            Reach::Keeper { profile, .. } => format!(
                "Max's own Edge on his desktop, in the profile `{profile}`, logged in as its \
                 owner. The tabs you open are in the background of that profile's window: Max \
                 can see them and take over"
            ),
        }
    }
}

/// Open the browser set on its offer's settings. The browser itself is
/// found or launched by the first call that needs it; one the set launched
/// in an earlier image of the limb, which it carried, stays its own.
pub fn open(offer: &Offer, opening: &Opening) -> Result<Arc<dyn ToolSet>, String> {
    let reach: Reach = harness_limb::settings(&offer.config)?;
    let carried = match opening.carried.as_deref() {
        Some(state) if !state.is_empty() => carried_browser(state)?,
        _ => CarriedBrowser::default(),
    };
    let process = match carried.launched {
        Some(pid) => match Group::adopt(pid, &unit(&offer.set, opening.voice.limb())) {
            Ok(group) => Some(group),
            Err(e) => {
                eprintln!("the browser `{}` it launched: {e}", offer.set);
                None
            }
        },
        None => None,
    };
    let (events, inbox) = mpsc::channel();
    let inner = Arc::new(Inner {
        set: offer.set.clone(),
        voice: opening.voice.clone(),
        reach: Mutex::new(reach),
        state: opening.state.clone(),
        cdp: Mutex::default(),
        connections: AtomicU64::default(),
        process: Mutex::new(process),
        events,
        targets: Mutex::default(),
        sessions: Mutex::default(),
        loads: Mutex::default(),
        held: Mutex::default(),
        watched: Mutex::default(),
    });
    let weak = Arc::downgrade(&inner);
    thread::spawn(move || {
        for (connection, event) in inbox {
            let Some(inner) = weak.upgrade() else { return };
            if let Err(why) = harness_limb::guard(|| inner.event(connection, event)) {
                eprintln!("the browser's event: {why}");
            }
        }
    });
    Ok(Arc::new(Browser { inner }))
}

/// The browser's [`harness_limb::Check`]: whether this build reads what
/// another build's browser set carried, and the `tab` calls that moved.
pub fn check(_offer: &Offer, state: &str, moved: &[&Moved]) -> Result<(), String> {
    if !state.is_empty() {
        carried_browser(state)?;
    }
    for m in moved {
        if m.call.tool != TAB {
            return Err(format!("the `{}` call {} cannot move", m.call.tool, m.id));
        }
        serde_json::from_str::<CarriedTab>(&m.state)
            .map_err(|e| format!("what the tab of call {} carried: {e}", m.id))?;
    }
    Ok(())
}

/// What a browser set carries onto another build: the browser it
/// launched, by pid, which stays the limb's child. Its profile says how to
/// reach it.
#[derive(Default, Serialize, Deserialize)]
struct CarriedBrowser {
    #[serde(default)]
    launched: Option<i32>,
}

fn carried_browser(state: &str) -> Result<CarriedBrowser, String> {
    serde_json::from_str(state).map_err(|e| format!("what the browser set carried: {e}"))
}

/// What a `tab` call carries onto another build: its tab, which the
/// browser keeps.
#[derive(Serialize, Deserialize)]
struct CarriedTab {
    target: String,
    name: String,
    task: TaskId,
    #[serde(default)]
    released: bool,
    #[serde(default)]
    lost: Option<String>,
    /// Where it was last seen.
    url: String,
}

/// The systemd unit a launched browser runs in, without `.scope`, which
/// also marks its processes.
fn unit(set: &str, limb: harness_core::id::LimbId) -> String {
    format!("harness-{}-{limb}", set.replace(':', "-"))
}

/// The browser set of one limb.
struct Browser {
    inner: Arc<Inner>,
}

struct Inner {
    /// Its name: the kind, or an instance of it (`browser:max`).
    set: String,
    voice: Arc<Voice>,
    /// Its definition's settings: the latest the brain shipped.
    reach: Mutex<Reach>,
    state: PathBuf,
    /// The connection to the browser, made again when it has closed, with
    /// its number among this set's connections.
    cdp: Mutex<Option<(u64, Arc<cdp::Cdp>)>>,
    /// How many connections it has made.
    connections: AtomicU64,
    /// The browser it launched, if it did.
    process: Mutex<Option<Group>>,
    /// Where the browser's events go, with the connection they came on.
    events: Sender<(u64, cdp::Event)>,
    /// Every page the browser has, by target id.
    targets: Mutex<HashMap<String, Target>>,
    /// The session each attached page's commands go to, by target id.
    sessions: Mutex<HashMap<String, String>>,
    /// Each session's count of loads, to wait for the next one.
    loads: Mutex<HashMap<String, u64>>,
    /// The tabs running `tab` calls hold, by call.
    held: Mutex<HashMap<CallId, Held>>,
    watched: Mutex<HashMap<ResourceKey, Version>>,
}

#[derive(Clone)]
struct Target {
    url: String,
    title: String,
    /// The tab that opened it, for a popup or `window.open`.
    opener: Option<String>,
}

/// A tab a running `tab` call holds.
#[derive(Clone)]
struct Held {
    /// Its background name.
    name: String,
    /// The task whose call opened it.
    task: TaskId,
    owner: Option<Owner>,
    /// Its target, once open.
    target: Option<String>,
    /// Given up to Max's Edge ([`harness_edge::RELEASE`]), so the keeper
    /// never closes it.
    released: bool,
    /// Why it is gone with the browser it was in.
    lost: Option<String>,
}

impl ToolSet for Browser {
    fn describe(&self) -> limb::ToolSet {
        self.inner.describe()
    }

    fn define(&self, config: &str) -> Result<(), String> {
        self.inner.define(harness_limb::settings(config)?);
        Ok(())
    }

    fn apply(&self, rows: &Rows, _connected: bool) {
        let inner = &self.inner;
        // The owner of a call already running moves when it is passed. A
        // tab passed to Max in his own Edge is given up to him there.
        for row in inner.voice.calls(rows) {
            if let Some(held) = lock(&inner.held).get_mut(&row.id) {
                held.owner = row.owner;
                if row.owner == Some(Owner::Max) && !held.released {
                    inner.release(row.id);
                }
            }
        }
        if let Some(LimbRow::Watch { known }) = rows.rows.get(&LimbKey::Watch) {
            inner.watch(known);
        }
    }

    fn rerun(&self, tool: &str) -> bool {
        tools::rerun(tool)
    }

    fn run(&self, running: &Running<'_>, report: &mut Report) -> Ran {
        let inner = &self.inner;
        let ran = inner.execute(running, report);
        lock(&inner.held).remove(&running.id);
        ran
    }

    fn moves(&self, tool: &str) -> bool {
        tool == TAB
    }

    /// The browser it launched. Its connection closes, the keeper's `ssh`
    /// with it, so the keeper holds the tabs for the same client's return.
    fn carry(&self) -> Result<String, String> {
        let inner = &self.inner;
        *lock(&inner.cdp) = None;
        let launched = lock(&inner.process).take().map(|g| g.leader());
        serde_json::to_string(&CarriedBrowser { launched })
            .map_err(|e| format!("what the browser set carries: {e}"))
    }

    fn resume(
        &self,
        running: &Running<'_>,
        state: &str,
        _fds: Vec<OwnedFd>,
        report: &mut Report,
    ) -> Ran {
        let tab: CarriedTab = match serde_json::from_str(state) {
            Ok(tab) => tab,
            Err(e) => return report.failed(&format!("what the tab carried: {e}")).into(),
        };
        let inner = &self.inner;
        let held = Held {
            name: tab.name,
            task: tab.task,
            owner: running.owner,
            target: Some(tab.target.clone()),
            released: tab.released,
            lost: tab.lost,
        };
        let seen = Target {
            url: tab.url,
            title: String::new(),
            opener: None,
        };
        let ran = inner.hold(running, held, tab.target, seen, report);
        lock(&inner.held).remove(&running.id);
        ran
    }

    fn close(&self) {
        *lock(&self.inner.cdp) = None;
        if let Some(process) = lock(&self.inner.process).take() {
            chrome::end(process);
        }
    }
}

/// Who a call acts for: which tabs it may use.
#[derive(Clone, Copy)]
enum Who {
    Task(TaskId),
    Max,
}

impl Inner {
    /// Take new settings: a browser elsewhere is reached from the next call
    /// on, and the tabs in the old one are gone.
    fn define(&self, reach: Reach) {
        let mut current = lock(&self.reach);
        if *current == reach {
            return;
        }
        eprintln!("the browser `{}` is now {}", self.set, reach.place());
        *current = reach;
        drop(current);
        *lock(&self.cdp) = None;
        if let Some(old) = lock(&self.process).take() {
            chrome::end(old);
        }
    }

    /// The browser's connection, made (and the browser found or launched)
    /// if there is none: one it launched that still listens is connected
    /// to again. A tab held from before that the browser no longer has went
    /// away with the browser it was in.
    fn connect(&self) -> Result<Arc<cdp::Cdp>, String> {
        let mut cdp = lock(&self.cdp);
        if let Some((_, cdp)) = &*cdp {
            return Ok(cdp.clone());
        }
        let mut process = lock(&self.process);
        let number = self.connections.fetch_add(1, Ordering::SeqCst) + 1;
        let events = self.events.clone();
        let events = move |e| {
            let _ = events.send((number, e));
        };
        let reach = lock(&self.reach).clone();
        let connection = Arc::new(match &reach {
            Reach::Launch { chrome, headless } => {
                let limb = self.voice.limb();
                let unit = unit(&self.set, limb);
                let browser = chrome::open(chrome.as_deref(), *headless, &self.state, unit, limb)?;
                // One it launched that no longer listens is ended.
                if let Some(launched) = browser.process
                    && let Some(old) = process.replace(launched)
                {
                    chrome::end(old);
                }
                cdp::Cdp::connect(&browser.url, events)?
            }
            Reach::Keeper {
                destination,
                profile,
            } => {
                if let Some(old) = process.take() {
                    chrome::end(old);
                }
                let hello = harness_edge::Hello {
                    client: format!("{}/{}", self.voice.limb(), self.set),
                    profile: profile.clone(),
                };
                cdp::Cdp::keeper(destination.as_deref(), &hello, events)?.0
            }
        });
        lock(&self.targets).clear();
        lock(&self.sessions).clear();
        let targets = connection.call(None, "Target.getTargets", json!({}), COMMAND)?;
        for info in targets["targetInfos"].as_array().into_iter().flatten() {
            self.target_info(info);
        }
        connection.call(
            None,
            "Target.setDiscoverTargets",
            json!({ "discover": true }),
            COMMAND,
        )?;
        // `held` before `targets`, the order `tabs` takes them in.
        let mut held = lock(&self.held);
        let targets = lock(&self.targets);
        for held in held.values_mut() {
            if let Some(target) = &held.target
                && !targets.contains_key(target)
                && held.lost.is_none()
            {
                held.lost = Some(format!(
                    "The browser went away with the tab `{}` in it.",
                    held.name
                ));
            }
        }
        drop((targets, held));
        *cdp = Some((number, connection.clone()));
        Ok(connection)
    }

    /// Give the tab a call holds up to Max, in his own Edge: the keeper
    /// never closes it. On a thread of its own, since the brain's rows
    /// wait for no browser.
    fn release(self: &Arc<Self>, call: CallId) {
        if !matches!(*lock(&self.reach), Reach::Keeper { .. }) {
            return;
        }
        let this = self.clone();
        thread::spawn(move || {
            let Some(target) = lock(&this.held).get(&call).and_then(|h| h.target.clone()) else {
                return;
            };
            let released = this.connect().and_then(|cdp| {
                cdp.call(
                    None,
                    harness_edge::RELEASE,
                    json!({ "targetId": target }),
                    COMMAND,
                )
            });
            match released {
                Ok(_) => {
                    if let Some(held) = lock(&this.held).get_mut(&call) {
                        held.released = true;
                    }
                }
                Err(e) => eprintln!("cannot give the tab {target} up to Max: {e}"),
            }
        });
    }

    fn target_info(&self, info: &Json) {
        if info["type"] != "page" {
            return;
        }
        let Some(id) = info["targetId"].as_str() else {
            return;
        };
        let target = Target {
            url: info["url"].as_str().unwrap_or_default().into(),
            title: info["title"].as_str().unwrap_or_default().into(),
            opener: info["openerId"].as_str().map(Into::into),
        };
        lock(&self.targets).insert(id.into(), target);
    }

    /// One event from the browser.
    fn event(&self, connection: u64, event: cdp::Event) {
        let changed = match event.method.as_str() {
            "Target.targetCreated" | "Target.targetInfoChanged" => {
                self.target_info(&event.params["targetInfo"]);
                event.params["targetInfo"]["targetId"]
                    .as_str()
                    .map(str::to_string)
            }
            "Target.targetDestroyed" => {
                let id = event.params["targetId"].as_str().unwrap_or_default();
                lock(&self.targets).remove(id);
                lock(&self.sessions).remove(id);
                Some(id.to_string())
            }
            "Target.detachedFromTarget" => {
                let session = event.params["sessionId"].as_str().unwrap_or_default();
                lock(&self.sessions).retain(|_, s| s != session);
                None
            }
            "Page.loadEventFired" => {
                if let Some(session) = event.session {
                    *lock(&self.loads).entry(session).or_default() += 1;
                }
                None
            }
            harness_edge::CLOSING => {
                let closing = serde_json::from_value::<harness_edge::Closing>(event.params);
                eprintln!("the Edge keeper is closing `{}`: {closing:?}", self.set);
                if let Ok(harness_edge::Closing {
                    why: harness_edge::Gone::EdgeClosed,
                }) = closing
                {
                    for held in lock(&self.held).values_mut() {
                        if held.target.is_some() && held.lost.is_none() {
                            held.lost = Some(format!(
                                "Max's Edge restarted; tab `{}` is gone.",
                                held.name
                            ));
                        }
                    }
                }
                None
            }
            cdp::CLOSED => {
                let mut cdp = lock(&self.cdp);
                // A connection already replaced says nothing of the new one.
                if cdp.as_ref().is_some_and(|(n, _)| *n == connection) {
                    eprintln!(
                        "the browser `{}`: its connection closed: {}",
                        self.set,
                        event.params["why"].as_str().unwrap_or("no reason given")
                    );
                    *cdp = None;
                    lock(&self.targets).clear();
                    lock(&self.sessions).clear();
                }
                None
            }
            _ => None,
        };
        if let Some(target) = changed {
            let key = self.key(&target);
            let mut watched = lock(&self.watched);
            if let Some(known) = watched.get_mut(&key) {
                let version = self.version_of(&target);
                if version != *known {
                    *known = version;
                    drop(watched);
                    self.voice.say(Batch {
                        values: Vec::new(),
                        facts: vec![Fact::Change(Change {
                            resource: key,
                            version,
                            by: None,
                            content: None,
                            wakes: false,
                        })],
                    });
                }
            }
        }
    }

    fn key(&self, target: &str) -> ResourceKey {
        ResourceKey::Limb {
            limb: self.voice.limb(),
            kind: TAB.into(),
            name: target.into(),
        }
    }

    fn version_of(&self, target: &str) -> Version {
        match lock(&self.targets).get(target) {
            Some(t) => Version::Is(Digest::of(t.url.as_bytes())),
            None => Version::Gone,
        }
    }

    fn observe(&self, target: &str) -> Observation {
        Observation {
            resource: self.key(target),
            version: self.version_of(target),
        }
    }

    fn watch(&self, known: &[Observation]) {
        let mut changes = Vec::new();
        let mut watched = lock(&self.watched);
        watched.retain(|resource, _| known.iter().any(|o| o.resource == *resource));
        for o in known {
            if o.resource.limb().is_none()
                || o.resource.kind() != TAB
                || watched.contains_key(&o.resource)
            {
                continue;
            }
            let version = self.version_of(o.resource.name());
            watched.insert(o.resource.clone(), version);
            if known
                .iter()
                .all(|k| k.resource != o.resource || k.version != version)
            {
                changes.push(Fact::Change(Change {
                    resource: o.resource.clone(),
                    version,
                    by: None,
                    content: None,
                    wakes: false,
                }));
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

    fn describe(&self) -> limb::ToolSet {
        let text = tools::instructions(&lock(&self.reach).place());
        limb::ToolSet {
            sight: Default::default(),
            name: self.set.clone(),
            instructions: vec![Instruction {
                with: None,
                fault: false,
                observes: Observation {
                    resource: ResourceKey::Limb {
                        limb: self.voice.limb(),
                        kind: "instructions".into(),
                        name: self.set.clone(),
                    },
                    version: Version::Is(Digest::of(text.as_bytes())),
                },
                text,
            }],
            tools: tools::tools(),
        }
    }

    /// Run one call to its outcome, or a `tab` call to its move.
    fn execute(self: &Arc<Self>, running: &Running<'_>, report: &mut Report) -> Ran {
        let (call, input, cancel) = (running.call, running.input, running.cancel);
        let input: Json = match serde_json::from_slice(input) {
            Ok(input) => input,
            Err(e) => return report.failed(&format!("the input is not JSON: {e}")).into(),
        };
        let who = match call.caller.owner() {
            Owner::Task(task) => Who::Task(task),
            Owner::Max => Who::Max,
        };
        let mut touched = Vec::new();
        let done = match call.tool.as_str() {
            TAB => return self.tab(running, &input, report),
            BROWSER => self.browser(who, &input, cancel, &mut touched),
            PAGE => self.page(who, &input, &mut touched).map(|v| shown(&v)),
            SCREENSHOT => {
                return Ran::Settled(match self.screenshot(who, &input, &mut touched) {
                    Ok(jpeg) => {
                        let content = json!([{ "type": "image", "source": {
                            "type": "base64", "media_type": "image/jpeg", "data": jpeg } }]);
                        Outcome::Completed(Output {
                            model: report.value(content.to_string().into_bytes()),
                            full: None,
                            value: None,
                            observes: touched.iter().map(|t| self.observe(t)).collect(),
                        })
                    }
                    Err(e) => report.failed(&e),
                });
            }
            other => Err(format!("the browser has no tool `{other}`")),
        };
        let observes = touched.iter().map(|t| self.observe(t)).collect();
        match done {
            Ok(text) => report.completed(&text, observes),
            Err(e) => report.failed(&e),
        }
        .into()
    }

    /// A `tab` call: open a tab and hold it until the call is stopped or
    /// the tab is closed.
    fn tab(&self, running: &Running<'_>, input: &Json, report: &mut Report) -> Ran {
        let (id, call, owner) = (running.id, running.call, running.owner);
        // Called directly, it runs in the background named by its label.
        let (task, name) = match &call.caller {
            Caller::Background { task, name, .. } => (*task, name.clone()),
            Caller::Agent { task, .. } | Caller::Program { task, .. } => (*task, id.label()),
            Caller::Max { .. } => {
                return report
                    .failed("a tab is an agent's: Max opens his own in the browser")
                    .into();
            }
        };
        let url = input["url"].as_str().unwrap_or("about:blank");
        let opened = self
            .connect()
            .and_then(|cdp| cdp.call(None, "Target.createTarget", json!({ "url": url }), COMMAND));
        let target = match opened {
            Ok(created) => created["targetId"].as_str().unwrap_or_default().to_string(),
            Err(e) => return report.failed(&format!("cannot open a tab: {e}")).into(),
        };
        let seen = Target {
            url: url.into(),
            title: String::new(),
            opener: None,
        };
        // Its own, before the browser says it was created.
        (lock(&self.targets).entry(target.clone())).or_insert_with(|| seen.clone());
        let held = Held {
            name,
            task,
            owner,
            target: Some(target.clone()),
            released: false,
            lost: None,
        };
        self.hold(running, held, target, seen, report)
    }

    /// Hold the tab `target`, last seen as `seen`, for a `tab` call until
    /// the call is stopped or the tab is closed, or until the limb moves.
    fn hold(
        &self,
        running: &Running<'_>,
        held: Held,
        target: String,
        mut seen: Target,
        report: &mut Report,
    ) -> Ran {
        let (id, cancel) = (running.id, running.cancel);
        let name = held.name.clone();
        let task = held.task;
        lock(&self.held).insert(id, held);
        // When the connection closes it is made again (at most every 2s,
        // three tries), to see whether the tab is still there: at once for
        // a tab that moved, whose connection was closed by the move.
        let mut tried = Instant::now()
            .checked_sub(Duration::from_secs(2))
            .unwrap_or_else(Instant::now);
        let mut failed = 0;
        let outcome = loop {
            let held = lock(&self.held).get(&id).cloned();
            let released = held.as_ref().is_some_and(|h| h.released);
            // Stopping the call is how a tab is closed or let go: its
            // plain end, not an interruption.
            if cancel.is_requested() {
                if released {
                    let text = format!(
                        "Let go of the tab `{name}`, at {}: it stays open in Max's Edge.",
                        seen.url
                    );
                    break report.completed(&text, Vec::new());
                }
                let closed = self.connect().and_then(|cdp| {
                    let params = json!({ "targetId": target });
                    cdp.call(None, "Target.closeTarget", params, COMMAND)
                });
                break match closed {
                    Ok(_) => {
                        let text = format!("Closed the tab `{name}`, at {}.", seen.url);
                        report.completed(&text, Vec::new())
                    }
                    // Closed already, by Max or with its window.
                    Err(_) if !lock(&self.targets).contains_key(&target) => {
                        let text = format!("The tab `{name}` was closed, at {}.", seen.url);
                        report.completed(&text, Vec::new())
                    }
                    Err(e) => report.failed(&format!(
                        "Could not close the tab `{name}`, at {}: {e}",
                        seen.url
                    )),
                };
            }
            // Moving onto another build: the browser keeps the tab.
            if running.moving.is_requested()
                && let Some(held) = &held
            {
                let tab = CarriedTab {
                    target: target.clone(),
                    name: name.clone(),
                    task,
                    released: held.released,
                    lost: held.lost.clone(),
                    url: seen.url.clone(),
                };
                match serde_json::to_string(&tab) {
                    Ok(state) => {
                        return Ran::Moved {
                            state,
                            fds: Vec::new(),
                        };
                    }
                    Err(e) => eprintln!("the tab `{name}` cannot move: {e}"),
                }
            }
            if let Some(lost) = held.and_then(|h| h.lost) {
                break report.failed(&lost);
            }
            let connected = lock(&self.cdp).is_some();
            let now = lock(&self.targets).get(&target).cloned();
            match now {
                Some(now) => seen = now,
                None if connected => {
                    let text = format!("The tab `{name}` was closed, at {}.", seen.url);
                    break report.completed(&text, Vec::new());
                }
                None if tried.elapsed() >= Duration::from_secs(2) => {
                    tried = Instant::now();
                    if let Err(e) = self.connect() {
                        failed += 1;
                        if failed == 3 {
                            let text =
                                format!("The browser went away with the tab `{name}` in it: {e}");
                            break report.failed(&text);
                        }
                    }
                }
                None => {}
            }
            thread::sleep(Duration::from_millis(200));
        };
        outcome.into()
    }

    /// The tabs `who` may use: `(name, target, whose)`.
    fn tabs(&self, who: Who) -> Vec<(String, String, &'static str)> {
        let held = lock(&self.held);
        let targets = lock(&self.targets);
        let holder = |target: &String| held.values().find(|h| h.target.as_ref() == Some(target));
        // `None` for a tab `who` may not use. A task may still use a tab it
        // opened and passed on: its own calls after the `pass` in one
        // response run after it.
        let whose = |h: &Held| match (who, h.owner.unwrap_or(Owner::Task(h.task))) {
            (Who::Task(t), Owner::Task(o)) if t == o => Some("yours"),
            (Who::Task(t), _) if t == h.task => Some("yours, passed on"),
            (_, Owner::Max) => Some("Max's"),
            (Who::Max, Owner::Task(_)) => Some("an agent's"),
            (Who::Task(_), Owner::Task(_)) => None,
        };
        let mut tabs = Vec::new();
        for h in held.values() {
            let Some(target) = &h.target else { continue };
            if let (true, Some(whose)) = (targets.contains_key(target), whose(h)) {
                tabs.push((h.name.clone(), target.clone(), whose));
            }
        }
        for (target, info) in targets.iter() {
            if holder(target).is_some() {
                continue;
            }
            // A popup is whoever's tab opened it, through popups it opened;
            // a tab no held tab opened is Max's.
            let mut opener = info.opener.as_ref();
            let mut by = None;
            for _ in 0..targets.len() {
                let Some(o) = opener else { break };
                by = holder(o);
                if by.is_some() {
                    break;
                }
                opener = targets.get(o).and_then(|t| t.opener.as_ref());
            }
            let Some(whose) = by.map_or(Some("Max's"), whose) else {
                continue;
            };
            tabs.push((target[..8.min(target.len())].into(), target.clone(), whose));
        }
        tabs.sort_by(|a, b| {
            let others = |t: &(String, String, &str)| !t.2.starts_with("yours");
            (others(a), &a.0).cmp(&(others(b), &b.0))
        });
        tabs
    }

    /// The target of the tab `name` that `who` may use: its own first.
    fn find(&self, who: Who, name: &str) -> Result<String, String> {
        let tabs = self.tabs(who);
        tabs.iter()
            .find(|t| t.0 == name)
            .or_else(|| {
                tabs.iter()
                    .find(|t| t.1.starts_with(name) && name.len() >= 4)
            })
            .map(|t| t.1.clone())
            .ok_or_else(|| {
                let names: Vec<_> = tabs.iter().map(|t| format!("`{}`", t.0)).collect();
                format!(
                    "no tab `{name}` you can use; yours and Max's: {}",
                    if names.is_empty() {
                        "none".into()
                    } else {
                        names.join(", ")
                    }
                )
            })
    }

    /// The session a tab's commands go to, attaching to it once.
    fn session(&self, cdp: &cdp::Cdp, target: &str) -> Result<String, String> {
        if let Some(session) = lock(&self.sessions).get(target) {
            return Ok(session.clone());
        }
        let attached = cdp.call(
            None,
            "Target.attachToTarget",
            json!({ "targetId": target, "flatten": true }),
            COMMAND,
        )?;
        let session = attached["sessionId"]
            .as_str()
            .ok_or("the browser gave no session")?
            .to_string();
        cdp.call(Some(&session), "Page.enable", json!({}), COMMAND)?;
        lock(&self.sessions).insert(target.into(), session.clone());
        Ok(session)
    }

    /// Send a command to a tab.
    fn command(&self, target: &str, method: &str, params: Json) -> Result<Json, String> {
        let cdp = self.connect()?;
        let session = self.session(&cdp, target)?;
        cdp.call(Some(&session), method, params, COMMAND)
    }

    /// Evaluate `expression` in a tab, awaiting a promise, and return its
    /// value as JSON, or what it threw.
    fn evaluate(&self, target: &str, expression: &str) -> Result<Json, String> {
        let mut result = self.command(
            target,
            "Runtime.evaluate",
            json!({
                "expression": expression,
                "awaitPromise": true,
                "returnByValue": true,
                "userGesture": true,
                "timeout": COMMAND.as_millis() as u64,
            }),
        )?;
        if let Some(details) = result.get("exceptionDetails") {
            let said = details["exception"]["description"]
                .as_str()
                .or(details["text"].as_str())
                .unwrap_or("the script threw");
            return Err(said.to_string());
        }
        Ok(result["result"]["value"].take())
    }

    fn page(&self, who: Who, input: &Json, touched: &mut Vec<String>) -> Result<Json, String> {
        let target = self.find(who, input["tab"].as_str().unwrap_or_default())?;
        touched.push(target.clone());
        let body = input["script"].as_str().unwrap_or_default();
        self.evaluate(&target, &format!("(async () => {{\n{body}\n}})()"))
    }

    fn screenshot(
        &self,
        who: Who,
        input: &Json,
        touched: &mut Vec<String>,
    ) -> Result<String, String> {
        let target = self.find(who, input["tab"].as_str().unwrap_or_default())?;
        touched.push(target.clone());
        let metrics = self.command(&target, "Page.getLayoutMetrics", json!({}))?;
        let view = &metrics["cssVisualViewport"];
        let width = view["clientWidth"].as_f64().unwrap_or(1280.0);
        let height = view["clientHeight"].as_f64().unwrap_or(900.0);
        let shot = self.command(
            &target,
            "Page.captureScreenshot",
            json!({
                "format": "jpeg",
                "quality": 70,
                "clip": {
                    "x": view["pageX"].as_f64().unwrap_or(0.0),
                    "y": view["pageY"].as_f64().unwrap_or(0.0),
                    "width": width,
                    "height": height,
                    "scale": (1280.0 / width).min(1.0),
                },
            }),
        )?;
        shot["data"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| "the browser returned no picture".into())
    }

    /// A `browser` call: the agent's script, with the tabs it may use.
    fn browser(
        self: &Arc<Self>,
        who: Who,
        input: &Json,
        cancel: &Cancel,
        touched: &mut Vec<String>,
    ) -> Result<String, String> {
        let body = input["script"].as_str().unwrap_or_default();
        let touched_ = Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
        let this = self.clone();
        let target = {
            let touched = touched_.clone();
            let this = this.clone();
            move |args: &[Json]| -> Result<String, String> {
                let name = args.first().and_then(Json::as_str).unwrap_or_default();
                let target = this.find(who, name)?;
                touched.borrow_mut().push(target.clone());
                Ok(target)
            }
        };
        let target = Rc::new(target);
        let arg = |args: &[Json], i: usize| -> String {
            args.get(i)
                .and_then(Json::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let stop = cancel.clone();
        let functions: Vec<(&str, harness_script::Host)> = vec![
            ("__tabs", {
                let this = this.clone();
                Rc::new(move |_: &[Json]| {
                    // A browser that cannot be reached says why.
                    this.connect()?;
                    let targets = lock(&this.targets).clone();
                    Ok(json!(
                        this.tabs(who)
                            .into_iter()
                            .map(|(tab, target, whose)| {
                                let t = targets.get(&target);
                                json!({ "tab": tab, "whose": whose,
                        "url": t.map(|t| t.url.clone()), "title": t.map(|t| t.title.clone()) })
                            })
                            .collect::<Vec<_>>()
                    ))
                })
            }),
            ("__find", {
                let target = target.clone();
                Rc::new(move |args: &[Json]| {
                    target(args)?;
                    Ok(args[0].clone())
                })
            }),
            ("__goto", {
                let target = target.clone();
                let this = this.clone();
                let cancel = cancel.clone();
                Rc::new(move |args: &[Json]| this.goto(&target(args)?, &arg(args, 1), &cancel))
            }),
            ("__eval", {
                let target = target.clone();
                let this = this.clone();
                Rc::new(move |args: &[Json]| this.evaluate(&target(args)?, &arg(args, 1)))
            }),
            ("__click", {
                let target = target.clone();
                let this = this.clone();
                Rc::new(move |args: &[Json]| {
                    let target = target(args)?;
                    match (
                        args.get(1).and_then(Json::as_f64),
                        args.get(2).and_then(Json::as_f64),
                    ) {
                        (Some(x), Some(y)) => this.click_at(&target, x, y),
                        _ => this.click(&target, &arg(args, 1)),
                    }
                })
            }),
            ("__type", {
                let target = target.clone();
                let this = this.clone();
                Rc::new(move |args: &[Json]| this.type_text(&target(args)?, &arg(args, 1)))
            }),
            ("__front", {
                let target = target.clone();
                let this = this.clone();
                Rc::new(move |args: &[Json]| {
                    let params = json!({ "targetId": target(args)? });
                    this.connect()?
                        .call(None, "Target.activateTarget", params, COMMAND)?;
                    Ok(Json::Null)
                })
            }),
            ("__fill", {
                let target = target.clone();
                let this = this.clone();
                Rc::new(move |args: &[Json]| {
                    this.fill(&target(args)?, &arg(args, 1), &arg(args, 2))
                })
            }),
            ("__press", {
                let target = target.clone();
                let this = this.clone();
                Rc::new(move |args: &[Json]| this.press(&target(args)?, &arg(args, 1)))
            }),
            ("__wait", {
                let target = target.clone();
                let this = this.clone();
                let cancel = cancel.clone();
                Rc::new(move |args: &[Json]| {
                    let ms = args.get(2).and_then(Json::as_u64).unwrap_or(10_000);
                    this.wait(
                        &target(args)?,
                        &arg(args, 1),
                        Duration::from_millis(ms),
                        &cancel,
                    )
                })
            }),
        ];
        let ran = harness_script::run(
            tools::PRELUDE,
            body,
            &functions,
            Instant::now() + SCRIPT,
            move || stop.is_requested(),
        );
        drop(functions);
        touched.extend(touched_.take());
        touched.sort();
        touched.dedup();
        let printed = ran.printed.join("\n");
        match ran.value {
            Ok(value) => {
                let mut text = shown(&value);
                if !printed.is_empty() {
                    text = format!("{printed}\n\nReturned: {text}");
                }
                Ok(text)
            }
            Err(e) if printed.is_empty() => Err(e),
            Err(e) => Err(format!("{printed}\n\n{e}")),
        }
    }

    fn goto(&self, target: &str, url: &str, cancel: &Cancel) -> Result<Json, String> {
        let cdp = self.connect()?;
        let session = self.session(&cdp, target)?;
        let before = lock(&self.loads).get(&session).copied().unwrap_or(0);
        let went = cdp.call(
            Some(&session),
            "Page.navigate",
            json!({ "url": url }),
            COMMAND,
        )?;
        if let Some(error) = went["errorText"].as_str() {
            return Err(format!("{url}: {error}"));
        }
        // A navigation within the document loads nothing.
        if went["loaderId"].is_null() {
            return Ok(Json::Null);
        }
        let deadline = Instant::now() + COMMAND;
        while lock(&self.loads).get(&session).copied().unwrap_or(0) == before {
            if cancel.is_requested() {
                return Err("stopped".into());
            }
            if Instant::now() >= deadline {
                return Err(format!("{url} did not finish loading within 30s"));
            }
            thread::sleep(Duration::from_millis(50));
        }
        Ok(Json::Null)
    }

    fn click(&self, target: &str, selector: &str) -> Result<Json, String> {
        let at = self.evaluate(target, &tools::centre_script(selector))?;
        let centre = |axis: &str| at[axis].as_f64().ok_or("the page gave no centre");
        self.click_at(target, centre("x")?, centre("y")?)
    }

    /// A click as a person's, at `x`, `y` in the viewport: the page sees
    /// trusted events, as it would not from a script's `click()`.
    fn click_at(&self, target: &str, x: f64, y: f64) -> Result<Json, String> {
        for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
            self.command(
                target,
                "Input.dispatchMouseEvent",
                json!({ "type": kind, "x": x, "y": y, "button": "left", "clickCount": 1 }),
            )?;
        }
        Ok(Json::Null)
    }

    fn fill(&self, target: &str, selector: &str, text: &str) -> Result<Json, String> {
        if self.evaluate(target, &tools::fill_script(selector, text))? == "select" {
            return Ok(Json::Null);
        }
        if text.is_empty() {
            self.press(target, "Delete")?;
        } else {
            self.type_text(target, text)?;
        }
        Ok(Json::Null)
    }

    /// Typing `text` into what has focus, in whichever frame.
    fn type_text(&self, target: &str, text: &str) -> Result<Json, String> {
        self.command(target, "Input.insertText", json!({ "text": text }))?;
        Ok(Json::Null)
    }

    fn press(&self, target: &str, name: &str) -> Result<Json, String> {
        let (key, code, number, text) =
            tools::key(name).ok_or_else(|| format!("no key `{name}`"))?;
        let mut down = json!({ "type": "keyDown", "key": key, "code": code,
            "windowsVirtualKeyCode": number, "nativeVirtualKeyCode": number });
        if let Some(text) = text {
            down["text"] = json!(text);
        }
        self.command(target, "Input.dispatchKeyEvent", down)?;
        self.command(
            target,
            "Input.dispatchKeyEvent",
            json!({ "type": "keyUp", "key": key, "code": code,
                "windowsVirtualKeyCode": number, "nativeVirtualKeyCode": number }),
        )?;
        Ok(Json::Null)
    }

    fn wait(
        &self,
        target: &str,
        expression: &str,
        within: Duration,
        cancel: &Cancel,
    ) -> Result<Json, String> {
        let deadline = Instant::now() + within;
        loop {
            // A page between documents throws; that is not yet.
            if let Ok(Json::Bool(true)) = self.evaluate(target, &format!("!!({expression})")) {
                return Ok(Json::Null);
            }
            if cancel.is_requested() {
                return Err("stopped".into());
            }
            if Instant::now() >= deadline {
                return Err(format!("waited {}ms for {expression}", within.as_millis()));
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
}

/// A value as a context is shown it: JSON, a string as its text, cut to
/// [`SHOWN`].
fn shown(value: &Json) -> String {
    let text = match value {
        Json::String(s) => s.clone(),
        Json::Null => "null".into(),
        other => serde_json::to_string_pretty(other).unwrap_or_default(),
    };
    if text.len() <= SHOWN {
        return text;
    }
    let mut end = SHOWN;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!(
        "{}\n… cut: {} more characters. Return less: select what you need in the script.",
        &text[..end],
        text.len() - end
    )
}
