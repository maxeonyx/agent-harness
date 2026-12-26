//! The browser tool set: a real browser that agents drive, as calls of the
//! harness's core model.
//!
//! **Concept.** A limb that offers a browser set shares one browser
//! profile among the agents whose roles hold it, as forks share a
//! directory. Each instance of the kind ([`harness_core::limb::kind`]) is
//! one profile, and its settings say how it is reached ([`Reach`]): a
//! browser it launches, in a systemd scope of its own and with a profile of
//! its own in the set's state, or, on a machine that keeps a browser for the
//! harness ([`machine`]), a browser context of its own there (`browser`); or
//! a profile of Max's own Edge through the Edge keeper (`browser:max`,
//! `browser:kibra`). Either way it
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
//! limb lets an agent use only its own task's tabs and Max's: the tabs
//! passed to him, and those he opened himself, which no call holds and no
//! agent can close. A popup a held tab opened (its opener, through any
//! popups between) is that tab's holder's. A tab is a resource of kind
//! `tab`, named by its target id, whose version is its URL: a result that
//! read a tab observes it, so Max navigating the tab is a notice at the
//! agent's next turn.
//!
//! Each action is a tool ([`tools`]), called directly or as a function of
//! the brain's `run`. `page.js` reads a page as text with a ref on each
//! control, and finds the one element an action means, or refuses. An
//! action waits for the page to settle, then its result says what it hit
//! and what that caused ([`step`]), so an agent needs no call of its own to
//! see it. Calls in one tab run one at a time, in the order made. `browser`
//! and `page` ([`script`]) serve contexts from before.
//!
//! A dialog holds its page, and every page that opened it or that it
//! opened, until it is answered. One that opens while a call uses any of
//! them is answered as that call said to, and a question it said nothing
//! of is dismissed and fails it, quoted. One that opens while none does
//! waits, since Max may be there to answer it in his own Edge; the next
//! call that needs the page dismisses it, and says what was asked. When
//! the limb moves onto another build, it dismisses those in agents' tabs
//! and leaves those in Max's for him; the next call there says so.
//!
//! Beside the tool set, a [`Page`] in a browser or browser context of its own is
//! opened at one address after another, saying what is wrong at each (an
//! exception, a control with no accessible name): a relaunch's rehearsal
//! opening the new build's page at its map and each live chat.

#[macro_use]
extern crate harness_runtime;

mod cdp;
mod chrome;
mod load;
mod machine;
mod script;
mod step;
mod tools;

use std::collections::{HashMap, HashSet};
use std::net::TcpStream;
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use harness_core::call::{Caller, Outcome, Output, Owner};
use harness_core::fact::{Batch, Fact};
use harness_core::id::{CallId, Digest, TaskId, canonical};
use harness_core::limb::{self, Instruction, LimbKey, LimbRow, Moved, Offer};
use harness_core::resource::{Change, Observation, ResourceKey, Version};
use harness_core::value::Bytes;
use harness_limb::{Opening, Ran, Report, Rows, Running, ToolSet, Voice, lock};
use harness_runtime::{Cancel, Group};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

pub use crate::load::{Opened, Page};
use crate::machine::Context;
use crate::step::{Answer, Report as Happened, Seen, Used};
use crate::tools::{
    BROWSER, CLICK, EVALUATE, FILL, FRONT, GOTO, LOOK, PAGE, PRESS, SCREENSHOT, TAB, TABS, TYPE,
    WAIT_FOR,
};

/// The tool set's kind.
pub const SET: &str = harness_core::limb::BROWSER;

/// How long one DevTools command may take.
const COMMAND: Duration = Duration::from_secs(30);
/// How long a tab a script names has to start opening.
const STARTS: Duration = Duration::from_secs(10);
/// How long a page may take to load before a call goes on with what it has.
const LOAD: Duration = Duration::from_secs(10);
/// How long a page must have nothing in flight to have done what a call made
/// it do, and the longest a call waits for that.
const QUIET: Duration = Duration::from_millis(100);
const SETTLE: Duration = Duration::from_secs(2);
/// [`QUIET`] after filling a field, which rarely sets anything off.
const MOMENT: Duration = Duration::from_millis(20);
/// How long a tab stays watched after a call used it.
const WATCHED: Duration = Duration::from_secs(60);
/// The most of a page `look` shows.
const LOOKED: usize = 15_000;
/// The most of a result a context is shown.
const SHOWN: usize = 40_000;

/// Where a browser set's profile is: its offer's `config`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reach {
    /// The harness's own: a browser the limb launches on a profile of the
    /// set's own, `chrome`, or Playwright's chrome-headless-shell; with
    /// `--headless=new` if `headless`, for a full Chrome on a machine with
    /// no display. On a machine that keeps a browser for the harness
    /// ([`machine`]), a context in that one, and naming a `chrome` is
    /// refused.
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
            Reach::Launch { .. } => match machine::shared() {
                Ok(None) => "a browser on this machine with no window: Max cannot see it".into(),
                Ok(Some(_)) | Err(_) => {
                    "a browser of the harness's own with no window: Max cannot see it. It starts \
                     signed in to nothing, and a login made there lasts only while a tab is open"
                        .into()
                }
            },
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
    let limb = opening.voice.limb();
    let name = match opening.carried.as_deref() {
        // One from a build that named it by its id alone keeps that name:
        // Max's Edge keeps its tabs for it.
        Some(state) if !state.is_empty() => carried.name.unwrap_or_else(|| limb.to_string()),
        _ => opening.voice.name(limb),
    };
    let process = match carried.launched {
        Some(pid) => match Group::adopt(pid, &unit(&offer.set, &name)) {
            Ok(group) => Some(group),
            Err(e) => {
                errln!("the browser `{}` it launched: {e}", offer.set);
                None
            }
        },
        None => None,
    };
    // One an older build launched, on a machine that now keeps a browser.
    let process = match process {
        Some(old) if machine::shared()?.is_some() => {
            chrome::end(old);
            None
        }
        process => process,
    };
    let (events, inbox) = mpsc::channel();
    let inner = Arc::new(Inner {
        set: offer.set.clone(),
        name,
        voice: opening.voice.clone(),
        reach: Mutex::new(reach),
        state: opening.state.clone(),
        cdp: Mutex::default(),
        connections: AtomicU64::default(),
        process: Mutex::new(process),
        context: Mutex::new((carried.context).map(|id| Context { id, held: None })),
        events,
        targets: Mutex::default(),
        listed: AtomicBool::default(),
        sessions: Mutex::default(),
        loads: Mutex::default(),
        worlds: Mutex::default(),
        seen: Mutex::default(),
        told: Mutex::new(carried.told),
        turns: Mutex::default(),
        held: Mutex::default(),
        watched: Mutex::default(),
    });
    let weak = Arc::downgrade(&inner);
    thread::spawn(move || {
        for (connection, event) in inbox {
            let Some(inner) = weak.upgrade() else { return };
            if let Err(why) = harness_limb::guard(|| inner.event(connection, event)) {
                errln!("the browser's event: {why}");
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
    /// [`Inner::name`].
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    launched: Option<i32>,
    /// The context its tabs are in, which each `tab` call that moves with
    /// it holds.
    #[serde(default)]
    context: Option<String>,
    /// [`Inner::told`].
    #[serde(default)]
    told: HashMap<String, Vec<String>>,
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
fn unit(set: &str, name: &str) -> String {
    format!("harness-{}-{name}", set.replace(':', "-"))
}

/// The browser set of one limb.
struct Browser {
    inner: Arc<Inner>,
}

struct Inner {
    /// Its name: the kind, or an instance of it (`browser:max`).
    set: String,
    /// Its limb's, to systemd and to the keeper of Max's Edge
    /// ([`harness_limb::State::name`]).
    name: String,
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
    /// The context it works in, in a browser it shares.
    context: Mutex<Option<Context>>,
    /// Where the browser's events go, with the connection they came on.
    events: Sender<(u64, cdp::Event)>,
    /// Every page the browser has, by target id.
    targets: Mutex<HashMap<String, Target>>,
    /// Whether `targets` is all of them, as it is while there is a
    /// connection: with none, a tab that isn't there may still be open.
    /// Changed with `targets` locked.
    listed: AtomicBool,
    /// The session each attached page's commands go to, by target id.
    sessions: Mutex<HashMap<String, String>>,
    /// Each session's count of loads, to wait for the next one.
    loads: Mutex<HashMap<String, u64>>,
    /// The world of each session's page `page.js` runs in, until its page
    /// is another document.
    worlds: Mutex<HashMap<String, i64>>,
    /// What the page of each session a call is using has done.
    seen: Mutex<HashMap<String, Seen>>,
    /// What each tab's page asked that was dismissed as the set moved onto
    /// this build, for the next call there to say, by target id.
    told: Mutex<HashMap<String, Vec<String>>>,
    /// Whose turn it is in each tab, by target id: a call has it to itself
    /// while it acts.
    turns: Mutex<HashMap<String, Arc<Mutex<()>>>>,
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
    /// Its target, once the browser has it.
    target: Option<String>,
    /// Still loading its URL, so no call uses it yet.
    opening: bool,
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
        inner.ended(running.id, inner.execute(running, report))
    }

    fn moves(&self, tool: &str) -> bool {
        tool == TAB
    }

    /// A tab's calls run in the order its program made them.
    fn line(&self, _tool: &str, input: &[u8]) -> Option<String> {
        let input: Json = serde_json::from_slice(input).ok()?;
        let tab = canonical(input["tab"].as_str()?);
        Some(format!("{}/{tab}", self.inner.set))
    }

    /// The browser it launched, and what its pages asked that no call has
    /// said yet. Its connection closes, the keeper's `ssh`
    /// with it, so the keeper holds the tabs for the same client's return.
    fn carry(&self) -> Result<String, String> {
        let inner = &self.inner;
        // The browser lets only the connection that heard a question answer
        // it, so those in agents' tabs are answered now. One of Max's may be
        // on his screen, and he can still answer it.
        let agents: HashSet<String> = (inner.tabs(Who::Max).into_iter())
            .filter(|(_, _, whose)| *whose == AGENTS)
            .map(|(_, target, _)| target)
            .collect();
        let attached: Vec<String> = lock(&inner.sessions).keys().cloned().collect();
        for target in attached {
            let asked = if agents.contains(&target) {
                inner.free(&target)
            } else {
                inner.leave(&target)
            };
            if !asked.is_empty() {
                lock(&inner.told).insert(target, asked);
            }
        }
        let told = std::mem::take(&mut *lock(&inner.told));
        *lock(&inner.cdp) = None;
        let launched = lock(&inner.process).take().map(|g| g.leader());
        // With no tab to hold it, it goes with this image.
        let tabs = lock(&inner.held).values().any(|h| h.target.is_some());
        let context = lock(&inner.context).take();
        let carried = CarriedBrowser {
            name: Some(inner.name.clone()),
            launched,
            context: context.filter(|_| tabs).map(|c| c.id),
            told,
        };
        serde_json::to_string(&carried).map_err(|e| format!("what the browser set carries: {e}"))
    }

    fn resume(
        &self,
        running: &Running<'_>,
        state: &str,
        fds: Vec<OwnedFd>,
        report: &mut Report,
    ) -> Ran {
        let tab: CarriedTab = match serde_json::from_str(state) {
            Ok(tab) => tab,
            Err(e) => return report.failed(&format!("what the tab carried: {e}")).into(),
        };
        let inner = &self.inner;
        if let (Some(fd), Some(context)) = (fds.into_iter().next(), &mut *lock(&inner.context)) {
            context.held.get_or_insert(TcpStream::from(fd));
        }
        let held = Held {
            name: tab.name,
            task: tab.task,
            owner: running.owner,
            target: Some(tab.target.clone()),
            opening: false,
            released: tab.released,
            lost: tab.lost,
        };
        lock(&inner.held).insert(running.id, held);
        let seen = Target {
            url: tab.url,
            title: String::new(),
            opener: None,
        };
        let ran = inner.hold(running, tab.target, seen, report);
        inner.ended(running.id, ran)
    }

    fn close(&self) {
        *lock(&self.inner.cdp) = None;
        *lock(&self.inner.context) = None;
        if let Some(process) = lock(&self.inner.process).take() {
            chrome::end(process);
        }
    }
}

/// Whose a tab is that an agent holds, as Max is told.
const AGENTS: &str = "an agent's";

/// Who a call acts for: which tabs it may use.
#[derive(Clone, Copy)]
enum Who {
    Task(TaskId),
    Max,
}

impl Inner {
    /// A call ended, and lets go of the tab it held. One that moves still
    /// holds its tab, so that `carry` knows whose it is.
    fn ended(&self, call: CallId, ran: Ran) -> Ran {
        if !matches!(ran, Ran::Moved { .. }) {
            lock(&self.held).remove(&call);
        }
        ran
    }

    /// Take new settings: a browser elsewhere is reached from the next call
    /// on, and the tabs in the old one are gone.
    fn define(&self, reach: Reach) {
        let mut current = lock(&self.reach);
        if *current == reach {
            return;
        }
        errln!("the browser `{}` is now {}", self.set, reach.place());
        *current = reach;
        drop(current);
        *lock(&self.cdp) = None;
        *lock(&self.context) = None;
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
        let shared = match &reach {
            Reach::Launch { .. } => machine::shared()?,
            Reach::Keeper { .. } => None,
        };
        if shared.is_none() {
            *lock(&self.context) = None;
        }
        let connection = Arc::new(match (&reach, shared) {
            (Reach::Launch { chrome, .. }, Some(shared)) => {
                if let Some(old) = process.take() {
                    chrome::end(old);
                }
                if let Some(chrome) = chrome {
                    return Err(format!(
                        "the set `{}` names {} to launch, on a machine that keeps a browser for \
                         the harness and launches none (browser.json): name `launch` alone",
                        self.set,
                        chrome.display()
                    ));
                }
                let url = shared.url()?;
                let cdp = cdp::Cdp::connect(&url, events)?;
                let known = cdp.call(None, "Target.getBrowserContexts", json!({}), COMMAND)?;
                let known = known["browserContextIds"].as_array();
                let mut context = lock(&self.context);
                if !(context.as_ref())
                    .is_some_and(|c| known.is_some_and(|known| known.contains(&json!(c.id))))
                {
                    *context = Some(Context::new(&url)?);
                }
                cdp
            }
            (Reach::Launch { chrome, headless }, None) => {
                let limb = self.voice.limb();
                let unit = unit(&self.set, &self.name);
                let browser = chrome::open(chrome.as_deref(), *headless, &self.state, unit, limb)?;
                // One it launched that no longer listens is ended.
                if let Some(launched) = browser.process
                    && let Some(old) = process.replace(launched)
                {
                    chrome::end(old);
                }
                cdp::Cdp::connect(&browser.url, events)?
            }
            (
                Reach::Keeper {
                    destination,
                    profile,
                },
                _,
            ) => {
                if let Some(old) = process.take() {
                    chrome::end(old);
                }
                let hello = harness_edge::Hello {
                    client: format!("{}/{}", self.name, self.set),
                    profile: profile.clone(),
                };
                let connected = cdp::Cdp::keeper(destination.as_deref(), &hello, events);
                let (cdp, _) = connected.map_err(|no| {
                    if no.answered {
                        self.lose(|tab| {
                            format!("The tab `{tab}` is gone, or Max's now. {}", no.why)
                        });
                    }
                    no.why
                })?;
                cdp
            }
        });
        self.unlist();
        lock(&self.sessions).clear();
        lock(&self.seen).clear();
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
        self.listed.store(true, Ordering::SeqCst);
        drop((targets, held));
        *cdp = Some((number, connection.clone()));
        // What the watched tabs did with no connection to see it.
        let watched: Vec<_> = lock(&self.watched).keys().cloned().collect();
        self.tell(watched.iter().filter_map(|key| self.target_of(key)));
        Ok(connection)
    }

    /// Every tab a call holds is gone, which `say` puts in words for each.
    fn lose(&self, say: impl Fn(&str) -> String) {
        for held in lock(&self.held).values_mut() {
            if held.target.is_some() && held.lost.is_none() {
                held.lost = Some(say(&held.name));
            }
        }
    }

    /// Forget the browser's tabs, whose connection is gone.
    fn unlist(&self) {
        let mut targets = lock(&self.targets);
        self.listed.store(false, Ordering::SeqCst);
        targets.clear();
    }

    /// Say what is new of each of `targets` that is watched.
    fn tell<'t>(&self, targets: impl Iterator<Item = &'t str>) {
        let mut changes = Vec::new();
        for target in targets {
            let mut watched = lock(&self.watched);
            if let Some(known) = watched.get_mut(&self.key(target))
                && let Some(version) = self.version_of(target)
                && version != *known
            {
                *known = version;
                changes.push((target.to_owned(), version));
            }
        }
        if !changes.is_empty() {
            self.voice.say(self.changes(changes));
        }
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
                let params = json!({ "targetId": target });
                cdp.call(None, harness_edge::RELEASE, params, COMMAND)?;
                Ok(cdp)
            });
            match released {
                Ok(cdp) => {
                    if let Some(held) = lock(&this.held).get_mut(&call) {
                        held.released = true;
                    }
                    for (_, session) in this.kin(&target) {
                        in_view(&cdp, &session, false)
                            .unwrap_or_else(|e| errln!("a tab given up to Max: {e}"));
                    }
                }
                Err(e) => errln!("cannot give the tab {target} up to Max: {e}"),
            }
        });
    }

    fn target_info(&self, info: &Json) {
        if info["type"] != "page" {
            return;
        }
        // In a browser it shares, the others' tabs are not there for it.
        if (lock(&self.context).as_ref()).is_some_and(|c| info["browserContextId"] != c.id) {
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
                lock(&self.told).remove(id);
                lock(&self.turns).remove(id);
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
            "Page.javascriptDialogOpening" => {
                if let Some(session) = &event.session {
                    self.asked(session, &event.params);
                }
                None
            }
            "Page.javascriptDialogClosed" => {
                if let Some(session) = &event.session
                    && let Some(seen) = lock(&self.seen).get_mut(session)
                {
                    seen.open = None;
                }
                None
            }
            method if method.starts_with("Network.") => {
                let mut all = lock(&self.seen);
                // A page held by a question would not answer that it is no
                // longer watched.
                let held = all.values().any(|seen| seen.open.is_some());
                if let Some(session) = &event.session
                    && let Some(seen) = all.get_mut(session)
                {
                    if seen.idle(WATCHED) && !held {
                        all.remove(session);
                        drop(all);
                        self.unwatch(session);
                    } else {
                        seen.network(method, &event.params);
                    }
                }
                None
            }
            harness_edge::CLOSING => {
                let closing = serde_json::from_value::<harness_edge::Closing>(event.params);
                errln!("the Edge keeper is closing `{}`: {closing:?}", self.set);
                if let Ok(harness_edge::Closing {
                    why: harness_edge::Gone::EdgeClosed,
                }) = closing
                {
                    self.lose(|tab| format!("Max's Edge restarted; tab `{tab}` is gone."));
                }
                None
            }
            cdp::CLOSED => {
                let mut cdp = lock(&self.cdp);
                // A connection already replaced says nothing of the new one.
                if cdp.as_ref().is_some_and(|(n, _)| *n == connection) {
                    errln!(
                        "the browser `{}`: its connection closed: {}",
                        self.set,
                        event.params["why"].as_str().unwrap_or("no reason given")
                    );
                    *cdp = None;
                    self.unlist();
                    lock(&self.sessions).clear();
                }
                None
            }
            _ => None,
        };
        self.tell(changed.as_deref().into_iter());
    }

    /// A page opened a dialog. While a call uses its tab, or one whose page
    /// it holds too, it is answered as the call said to; otherwise it waits.
    fn asked(&self, session: &str, params: &Json) {
        let kind = params["type"].as_str().unwrap_or("dialog");
        let words = params["message"].to_string();
        let target = (lock(&self.sessions).iter())
            .find(|(_, s)| *s == session)
            .map(|(target, _)| target.clone());
        let (kin, page) = match &target {
            Some(target) => (self.kin(target), self.tab_name(target)),
            None => Default::default(),
        };
        let answer = {
            let mut all = lock(&self.seen);
            let using = |s: &&str| all.get(*s).is_some_and(|seen| seen.using);
            let mut held = [session].into_iter().chain(kin.iter().map(|(_, s)| &**s));
            let by = held.find(using);
            match by.and_then(|by| Some((by, all.get_mut(by)?))) {
                Some((by, seen)) => {
                    let page = if by == session {
                        "the page".to_owned()
                    } else {
                        format!("the tab `{page}`")
                    };
                    seen.dialog(&page, kind, &words)
                }
                None => {
                    let seen = all.entry(session.to_owned()).or_default();
                    seen.open = Some((kind.to_owned(), words));
                    return;
                }
            }
        };
        self.answer(session, answer);
    }

    /// Answer the dialog `session`'s page has open: accept it with this
    /// text, or dismiss it.
    fn answer(&self, session: &str, accept: Option<String>) {
        let answer =
            json!({ "accept": accept.is_some(), "promptText": accept.unwrap_or_default() });
        let answered = self.connect().and_then(|cdp| {
            cdp.call(
                Some(session),
                "Page.handleJavaScriptDialog",
                answer,
                COMMAND,
            )
        });
        if let Err(e) = answered {
            errln!("the page's dialog: {e}");
        }
    }

    /// The attached tabs that a dialog in one of them may hold, `target`
    /// among them, each with its session: pages that opened one another may
    /// share a process.
    fn kin(&self, target: &str) -> Vec<(String, String)> {
        let targets = lock(&self.targets);
        let first = |target: &str| {
            let mut at = target.to_owned();
            for _ in 0..targets.len() {
                match targets.get(&at).and_then(|t| t.opener.clone()) {
                    Some(opener) if targets.contains_key(&opener) => at = opener,
                    _ => break,
                }
            }
            at
        };
        let of = first(target);
        (lock(&self.sessions).iter())
            .filter(|(other, _)| first(other) == of)
            .map(|(other, session)| (other.clone(), session.clone()))
            .collect()
    }

    /// Dismiss every question that waits and holds the tab's page, so that a
    /// call can use it: what was asked, in words. From here on the tab, if
    /// it is attached, is in use, so that what it asks next is answered.
    fn free(&self, target: &str) -> Vec<String> {
        let mut said = lock(&self.told).remove(target).unwrap_or_default();
        let kin = self.kin(target);
        let mut waiting = Vec::new();
        {
            let mut all = lock(&self.seen);
            for (other, session) in kin {
                let seen = all.entry(session.clone()).or_default();
                seen.using |= other == target;
                waiting.extend(seen.open.take().map(|asked| (other, session, asked)));
            }
        }
        for (other, session, (kind, words)) in waiting {
            let page = self.page_of(&other, target);
            let how = match &*kind {
                "alert" => "closed",
                _ => {
                    "dismissed, as no call was there to accept it: make it ask again and \
                     `wait_for` what follows, with `accept`"
                }
            };
            said.push(format!("{page} asked ({kind}) {words}, which was {how}"));
            self.answer(&session, None);
        }
        said
    }

    /// Leave every question that holds the tab's page for Max to answer:
    /// what was asked, in words that stay true once he has.
    fn leave(&self, target: &str) -> Vec<String> {
        let mut said = lock(&self.told).remove(target).unwrap_or_default();
        let kin = self.kin(target);
        let waiting: Vec<_> = {
            let all = lock(&self.seen);
            (kin.into_iter())
                .filter_map(|(other, session)| Some((other, all.get(&session)?.open.clone()?)))
                .collect()
        };
        said.extend(waiting.into_iter().map(|(other, (kind, words))| {
            let page = self.page_of(&other, target);
            format!("{page} asked ({kind}) {words}, which was left for Max to answer")
        }));
        said
    }

    /// What a call on `target` calls the page of `other`.
    fn page_of(&self, other: &str, target: &str) -> String {
        if other == target {
            "the page".to_owned()
        } else {
            format!("the tab `{}`", self.tab_name(other))
        }
    }

    /// Begin to use a tab, with nothing it asked holding its page: its
    /// session, and what it had asked.
    fn enter(&self, target: &str) -> Result<(String, Vec<String>), String> {
        let cdp = self.connect()?;
        let asked = self.free(target);
        let session = (self.session(&cdp, target)).map_err(|e| with(e, &asked))?;
        lock(&self.seen).entry(session.clone()).or_default().using = true;
        Ok((session, asked))
    }

    /// What `read` gives of a tab's page, and what the page asked, in words.
    fn reading<T>(
        &self,
        target: &str,
        read: impl FnOnce() -> Result<T, String>,
    ) -> Result<(T, String), String> {
        let (session, mut asked) = self.enter(target)?;
        let got = read();
        asked.extend(lock(&self.seen).entry(session).or_default().leave());
        match got {
            Ok(got) if asked.is_empty() => Ok((got, String::new())),
            Ok(got) => Ok((
                got,
                format!("Since the last call there, {}.", asked.join("; ")),
            )),
            Err(e) => Err(with(e, &asked)),
        }
    }

    /// Stop hearing what a page requests.
    fn unwatch(&self, session: &str) {
        let off = (self.connect())
            .and_then(|cdp| cdp.call(Some(session), "Network.disable", json!({}), COMMAND));
        if let Err(e) = off {
            errln!("a tab no longer watched: {e}");
        }
    }

    fn key(&self, target: &str) -> ResourceKey {
        ResourceKey::Limb {
            limb: self.voice.limb(),
            kind: TAB.into(),
            // Another browser set of the limb has tabs too.
            name: format!("{}/{target}", self.set),
        }
    }

    /// The tab a resource of this set's names.
    fn target_of<'k>(&self, key: &'k ResourceKey) -> Option<&'k str> {
        if key.limb() != Some(self.voice.limb()) || key.kind() != TAB {
            return None;
        }
        key.name().strip_prefix(&*self.set)?.strip_prefix('/')
    }

    /// The name a tab is called by.
    fn tab_name(&self, target: &str) -> String {
        (lock(&self.held).values())
            .find(|h| h.target.as_deref() == Some(target))
            .map_or_else(|| target.chars().take(8).collect(), |h| h.name.clone())
    }

    /// Tabs that moved or closed, in words.
    fn changes(&self, tabs: Vec<(String, Version)>) -> Batch {
        let mut batch = Batch::default();
        for (target, version) in tabs {
            let name = self.tab_name(&target);
            let said = match lock(&self.targets).get(&target) {
                Some(t) => format!("the tab `{name}` is now at {}", t.url),
                None => format!("the tab `{name}` is closed"),
            };
            let said = Bytes::from(said);
            batch.facts.push(Fact::Change(Change {
                resource: self.key(&target),
                version,
                by: None,
                content: Some(said.id()),
                wakes: false,
            }));
            batch.values.push(said);
        }
        batch
    }

    /// A tab's version, or `None` where that can't be known, with no
    /// connection to the browser.
    fn version_of(&self, target: &str) -> Option<Version> {
        let targets = lock(&self.targets);
        match targets.get(target) {
            Some(t) => Some(Version::Is(Digest::of(t.url.as_bytes()))),
            None => self.listed.load(Ordering::SeqCst).then_some(Version::Gone),
        }
    }

    fn observe<'t>(&self, targets: impl IntoIterator<Item = &'t String>) -> Vec<Observation> {
        (targets.into_iter())
            .filter_map(|target| {
                Some(Observation {
                    resource: self.key(target),
                    version: self.version_of(target)?,
                })
            })
            .collect()
    }

    fn watch(&self, known: &[Observation]) {
        let mut changes = Vec::new();
        let mut watched = lock(&self.watched);
        watched.retain(|resource, _| known.iter().any(|o| o.resource == *resource));
        for o in known {
            let Some(target) = self.target_of(&o.resource) else {
                continue;
            };
            if watched.contains_key(&o.resource) {
                continue;
            }
            let version = self.version_of(target).unwrap_or(o.version);
            watched.insert(o.resource.clone(), version);
            if known
                .iter()
                .all(|k| k.resource != o.resource || k.version != version)
            {
                changes.push((target.to_owned(), version));
            }
        }
        drop(watched);
        if !changes.is_empty() {
            self.voice.say(self.changes(changes));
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
            PAGE => self.page(who, &input, &mut touched),
            SCREENSHOT => {
                return Ran::Settled(match self.screenshot(who, &input, &mut touched) {
                    Ok((jpeg, asked)) => {
                        let mut content = vec![json!({ "type": "image", "source": {
                            "type": "base64", "media_type": "image/jpeg", "data": jpeg } })];
                        if !asked.is_empty() {
                            content.push(json!({ "type": "text", "text": asked }));
                        }
                        let content = Json::from(content);
                        Outcome::Completed(Output {
                            model: report.value(content.to_string().into_bytes()),
                            full: None,
                            value: None,
                            observes: self.observe(touched.iter()),
                        })
                    }
                    Err(e) => report.failed(&e),
                });
            }
            tool => {
                let program = matches!(call.caller, Caller::Program { .. });
                let gave = self.act(who, tool, &input, cancel, &mut touched);
                let observes = self.observe(touched.iter());
                return Ran::Settled(match gave {
                    Err(Said(why)) => report.failed(&why),
                    // A program has the value; its agent is told what happened.
                    Ok(Gave {
                        text,
                        value: Some(value),
                    }) if program => Outcome::Completed(Output {
                        model: report.text(&text),
                        full: None,
                        value: Some(report.value(value.to_string().into_bytes())),
                        observes,
                    }),
                    Ok(Gave { text, value }) => {
                        let value = value.filter(|_| tool == EVALUATE);
                        let shown = value.map(|v| shown(&v)).into_iter().chain([text]);
                        let said: Vec<_> = shown.filter(|s| !s.is_empty()).collect();
                        report.completed(&said.join("\n\n"), observes)
                    }
                });
            }
        };
        let observes = self.observe(touched.iter());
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
        // Known before it opens, so a script that names it waits for it.
        let opening = Held {
            name,
            task,
            owner,
            target: None,
            opening: true,
            released: false,
            lost: None,
        };
        lock(&self.held).insert(id, opening);
        let target = match self.open_at(id, url, running.cancel) {
            Ok(target) => target,
            Err(e) => return report.failed(&format!("cannot open a tab: {e}")).into(),
        };
        let seen = Target {
            url: url.into(),
            title: String::new(),
            opener: None,
        };
        if let Some(held) = lock(&self.held).get_mut(&id) {
            held.opening = false;
        }
        self.hold(running, target, seen, report)
    }

    /// A new tab for `call` to hold, once it has loaded `url`; closed again
    /// if it can't.
    fn open_at(&self, call: CallId, url: &str, cancel: &Cancel) -> Result<String, String> {
        let cdp = self.connect()?;
        let mut blank = json!({ "url": "about:blank" });
        if let Some(context) = &*lock(&self.context) {
            blank["browserContextId"] = json!(context.id);
        }
        let created = cdp.call(None, "Target.createTarget", blank, COMMAND)?;
        let target = created["targetId"]
            .as_str()
            .ok_or("the browser named no tab")?
            .to_owned();
        if let Some(held) = lock(&self.held).get_mut(&call) {
            held.target = Some(target.clone());
        }
        lock(&self.targets).entry(target.clone()).or_insert(Target {
            url: url.into(),
            title: String::new(),
            opener: None,
        });
        if url != "about:blank"
            && let Err(e) = self.goto(&target, url, cancel)
        {
            let params = json!({ "targetId": target });
            return match cdp.call(None, "Target.closeTarget", params, COMMAND) {
                Ok(_) => Err(e),
                Err(open) => Err(format!("{e}; and it is still open: {open}")),
            };
        }
        Ok(target)
    }

    /// Hold the tab `target`, last seen as `seen`, for a `tab` call until
    /// the call is stopped or the tab is closed, or until the limb moves.
    fn hold(
        &self,
        running: &Running<'_>,
        target: String,
        mut seen: Target,
        report: &mut Report,
    ) -> Ran {
        let (id, cancel) = (running.id, running.cancel);
        // When the connection closes it is made again, to see whether the tab
        // is still there: at once for a tab that moved, whose connection was
        // closed by the move, then less and less often.
        let mut away: Option<Instant> = None;
        let mut again = Instant::now();
        let outcome = loop {
            let Some(held) = lock(&self.held).get(&id).cloned() else {
                break report.failed("no call holds the tab");
            };
            let name = &held.name;
            // Stopping the call is how a tab is closed or let go: its
            // plain end, not an interruption.
            if cancel.is_requested() {
                if held.released {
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
                // Its owner knows from this that it is closed.
                let gone = vec![Observation {
                    resource: self.key(&target),
                    version: Version::Gone,
                }];
                break match closed {
                    Ok(_) => {
                        let text = format!("Closed the tab `{name}`, at {}.", seen.url);
                        report.completed(&text, gone)
                    }
                    // Closed already, by Max or with its window.
                    Err(_) if self.version_of(&target) == Some(Version::Gone) => {
                        let text = format!("The tab `{name}` was closed, at {}.", seen.url);
                        report.completed(&text, gone)
                    }
                    Err(e) => report.failed(&format!(
                        "Could not close the tab `{name}`, at {}: {e}",
                        seen.url
                    )),
                };
            }
            // Moving onto another build: the browser keeps the tab.
            if running.moving.is_requested() {
                let tab = CarriedTab {
                    target: target.clone(),
                    name: name.clone(),
                    task: held.task,
                    released: held.released,
                    lost: held.lost.clone(),
                    url: seen.url.clone(),
                };
                // What keeps its context open, if it is in one.
                let keeps = (lock(&self.context).as_ref())
                    .and_then(|c| c.held.as_ref())
                    .map(|held| held.try_clone().map(OwnedFd::from))
                    .transpose();
                let moved = keeps.map_err(|e| e.to_string()).and_then(|fd| {
                    Ok((fd, serde_json::to_string(&tab).map_err(|e| e.to_string())?))
                });
                match moved {
                    Ok((fd, state)) => {
                        return Ran::Moved {
                            state,
                            fds: fd.into_iter().collect(),
                        };
                    }
                    Err(e) => errln!("the tab `{name}` cannot move: {e}"),
                }
            }
            if let Some(lost) = &held.lost {
                break report.failed(lost);
            }
            let now = lock(&self.targets).get(&target).cloned();
            match now {
                Some(now) => seen = now,
                None if self.version_of(&target) == Some(Version::Gone) => {
                    let text = format!("The tab `{name}` was closed, at {}.", seen.url);
                    break report.completed(&text, Vec::new());
                }
                None if Instant::now() >= again => match self.connect() {
                    Ok(_) => away = None,
                    Err(e) => {
                        let away = away.get_or_insert_with(Instant::now).elapsed();
                        // The keeper of Max's Edge still has the tab when it can
                        // be reached again, however long his PC slept, or says
                        // otherwise; a browser of the limb's own is gone.
                        let keeper = matches!(*lock(&self.reach), Reach::Keeper { .. });
                        if !keeper && away >= Duration::from_secs(4) {
                            break report.failed(&format!(
                                "The browser went away with the tab `{name}` in it: {e}"
                            ));
                        }
                        again = Instant::now()
                            + (away / 4).clamp(Duration::from_secs(2), Duration::from_secs(300));
                    }
                },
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
        // `None` for a tab `who` may not use. A task may still use a tab it
        // opened and passed on: its own calls after the `pass` in one
        // response run after it.
        let whose = |h: &Held| match (who, h.owner.unwrap_or(Owner::Task(h.task))) {
            (Who::Task(t), Owner::Task(o)) if t == o => Some("yours"),
            (Who::Task(t), _) if t == h.task => Some("yours, passed on"),
            (_, Owner::Max) => Some("Max's"),
            (Who::Max, Owner::Task(_)) => Some(AGENTS),
            (Who::Task(_), Owner::Task(_)) => None,
        };
        let mut tabs = Vec::new();
        for h in held.values().filter(|h| !h.opening) {
            let Some(target) = &h.target else { continue };
            if let (true, Some(whose)) = (targets.contains_key(target), whose(h)) {
                tabs.push((h.name.clone(), target.clone(), whose));
            }
        }
        for target in targets.keys() {
            let by = holder(&held, &targets, target);
            if by.is_some_and(|h| h.target.as_ref() == Some(target)) {
                continue;
            }
            // A tab no held tab opened is Max's.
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
    /// One still opening is waited for: a script may name a tab in the same
    /// response that opens it, even before its `tab` call has started.
    fn find(&self, who: Who, name: &str) -> Result<String, String> {
        let label = canonical(name);
        let is = |of: &str| canonical(of) == label;
        let asked = Instant::now();
        let tabs = loop {
            let tabs = self.tabs(who);
            let opening = (lock(&self.held).values()).any(|h| is(&h.name) && h.opening);
            let within = if opening { COMMAND } else { STARTS };
            if tabs.iter().any(|t| is(&t.0) || t.1.starts_with(name)) || asked.elapsed() > within {
                break tabs;
            }
            thread::sleep(Duration::from_millis(50));
        };
        tabs.iter()
            .find(|t| is(&t.0))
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
        // One behind another in its window would draw nothing and take
        // seconds over each click. Max's own must know when he is looking:
        // a chat marks what he has read by it.
        let agents = holder(&lock(&self.held), &lock(&self.targets), target)
            .is_some_and(|h| h.owner != Some(Owner::Max));
        if agents {
            in_view(cdp, &session, true)?;
        }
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
        self.evaluate_in(target, None, expression)
    }

    /// [`Inner::evaluate`] in the `world` of the tab's page, or its own.
    fn evaluate_in(
        &self,
        target: &str,
        world: Option<i64>,
        expression: &str,
    ) -> Result<Json, String> {
        let mut params = json!({
            "expression": expression,
            "awaitPromise": true,
            "returnByValue": true,
            "userGesture": true,
            "timeout": COMMAND.as_millis() as u64,
        });
        if let Some(world) = world {
            params["contextId"] = json!(world);
        }
        let mut result = self.command(target, "Runtime.evaluate", params)?;
        if let Some(details) = result.get("exceptionDetails") {
            let said = details["exception"]["description"]
                .as_str()
                .or(details["text"].as_str())
                .unwrap_or("the script threw");
            return Err(said.to_string());
        }
        Ok(result["result"]["value"].take())
    }

    /// `call` on what `page.js` made in the tab's page, in a world of its
    /// own, made again when the page is another document.
    fn ask(&self, target: &str, call: &str) -> Result<Json, String> {
        let cdp = self.connect()?;
        let session = self.session(&cdp, target)?;
        let call = format!("harness.{call}");
        let known = lock(&self.worlds).get(&session).copied();
        if let Some(world) = known {
            match self.evaluate_in(target, Some(world), &call) {
                Err(e)
                    if e.contains("Cannot find context")
                        || e.contains("Execution context was destroyed") => {}
                answer => return answer.map_err(unstacked),
            }
        }
        let tree = self.command(target, "Page.getFrameTree", json!({}))?;
        let made = self.command(
            target,
            "Page.createIsolatedWorld",
            json!({ "frameId": tree["frameTree"]["frame"]["id"], "worldName": "harness" }),
        )?;
        let world = (made["executionContextId"].as_i64()).ok_or("the page gave no world")?;
        self.evaluate_in(target, Some(world), tools::PAGE_JS)?;
        lock(&self.worlds).insert(session, world);
        self.evaluate_in(target, Some(world), &call)
            .map_err(unstacked)
    }

    /// The tab `name` that `who` may use, as a call begins to use it: from
    /// here on, what its page does is seen, and dialogs get `answer`.
    fn begin(&self, who: Who, name: &str, answer: Option<Answer>) -> Result<Used, String> {
        let target = self.find(who, name)?;
        let (session, asked) = self.enter(&target)?;
        let heard = (lock(&self.seen).get(&session)).is_some_and(|seen| seen.heard);
        let ready = self.loaded(&target).and_then(|()| {
            if !heard {
                self.command(&target, "Network.enable", json!({}))?;
            }
            Ok(self.ask(&target, "changed()"))
        });
        let mut all = lock(&self.seen);
        let seen = all.entry(session.clone()).or_default();
        let changed = ready.map_err(|e| with(with(e, &asked), &seen.leave()))?;
        let mut before = Happened::default();
        if heard {
            before = step::report(&[], seen, &changed, true);
        } else {
            before.said = seen.leave();
            *seen = Seen::default();
            seen.heard = true;
        }
        before.said.splice(0..0, asked);
        seen.begin(answer);
        Ok(Used {
            name: name.into(),
            target,
            session,
            did: Vec::new(),
            before,
        })
    }

    /// The call is done with `tab`: once its page has been quiet for
    /// `quiet`, what happened there. `quietly` is a call whose own words
    /// say its effect.
    fn end(&self, tab: &Used, quiet: Duration, quietly: bool) -> Happened {
        if !tab.did.is_empty() || self.wrote(&tab.session) {
            self.settle(&tab.session, quiet);
        }
        let changed = match lock(&self.targets).contains_key(&tab.target) {
            true => self
                .loaded(&tab.target)
                .and_then(|()| self.ask(&tab.target, "changed()")),
            false => Err("the tab closed".into()),
        };
        let mut all = lock(&self.seen);
        let seen = all.entry(tab.session.clone()).or_default();
        let mut report = step::report(&tab.did, seen, &changed, quietly);
        if !tab.before.said.is_empty() {
            let before = tab.before.said.join("; ");
            (report.said).push(format!(
                "since the last call there and before this one, {before}"
            ));
            report
                .more
                .extend((tab.before.more.iter()).map(|more| format!("before this call, {more}")));
        }
        report
    }

    fn wrote(&self, session: &str) -> bool {
        lock(&self.seen).get(session).is_some_and(Seen::wrote)
    }

    /// The tabs `who` may use that weren't among `before`, in words.
    fn opened(&self, who: Who, before: &[String]) -> Vec<String> {
        let targets = lock(&self.targets).clone();
        (self.tabs(who).into_iter())
            .filter(|(_, target, _)| !before.contains(target))
            .map(|(name, target, _)| {
                let url = targets.get(&target).map(|t| &*t.url).unwrap_or_default();
                format!("`{name}`, at {url}")
            })
            .collect()
    }

    /// Wait until the page has had nothing in flight for `quiet`, or
    /// [`SETTLE`].
    fn settle(&self, session: &str, quiet: Duration) {
        let start = Instant::now();
        loop {
            if let Some(seen) = lock(&self.seen).get_mut(session) {
                if seen.still(start, quiet) {
                    return;
                }
                if start.elapsed() > SETTLE {
                    return seen.give_up();
                }
            } else {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// Wait for a tab's document to be there to read, while it loads.
    fn loaded(&self, target: &str) -> Result<(), String> {
        let start = Instant::now();
        loop {
            // A page between documents throws; that is not yet.
            match self.evaluate(target, "document.readyState !== 'loading'") {
                Ok(Json::Bool(true)) => return Ok(()),
                Err(e) if start.elapsed() > LOAD => return Err(e),
                _ if start.elapsed() > LOAD => return Ok(()),
                _ => thread::sleep(Duration::from_millis(50)),
            }
        }
    }

    /// Whose turn it is in the tab `name` that `who` may use.
    fn turn(&self, who: Who, name: &str) -> Result<Arc<Mutex<()>>, String> {
        let target = self.find(who, name)?;
        Ok(lock(&self.turns).entry(target).or_default().clone())
    }

    /// The tabs `who` may use, by target.
    fn targets_of(&self, who: Who) -> Vec<String> {
        self.tabs(who).into_iter().map(|t| t.1).collect()
    }

    /// A picture of a tab, as base64, and what its page asked, in words.
    fn screenshot(
        &self,
        who: Who,
        input: &Json,
        touched: &mut Vec<String>,
    ) -> Result<(String, String), String> {
        let name = input["tab"].as_str().unwrap_or_default();
        let turn = self.turn(who, name)?;
        let _turn = lock(&turn);
        let target = self.find(who, name)?;
        touched.push(target.clone());
        self.reading(&target, || self.picture(&target))
    }

    fn picture(&self, target: &str) -> Result<String, String> {
        let metrics = self.command(target, "Page.getLayoutMetrics", json!({}))?;
        let view = &metrics["cssVisualViewport"];
        let width = view["clientWidth"].as_f64().unwrap_or(1280.0);
        let height = view["clientHeight"].as_f64().unwrap_or(900.0);
        let shot = self.command(
            target,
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

    /// What a call of one of the tab's own tools gives: its words, and what
    /// it is in a program where that isn't them.
    fn act(
        &self,
        who: Who,
        tool: &str,
        input: &Json,
        cancel: &Cancel,
        touched: &mut Vec<String>,
    ) -> Result<Gave, Said> {
        let word = |key: &str| input[key].as_str();
        let need = |key: &str| word(key).ok_or(format!("`{key}` is missing"));
        if tool == TABS {
            self.connect()?;
            return Ok(self.listed(who));
        }
        let name = need("tab")?;
        let turn = self.turn(who, name)?;
        let _turn = lock(&turn);
        match tool {
            LOOK => {
                let target = self.find(who, name)?;
                touched.push(target.clone());
                let (looked, asked) = self.reading(&target, || {
                    self.loaded(&target)?;
                    self.ask(&target, &format!("look({}, {LOOKED})", input["element"]))
                })?;
                let looked = looked.as_str().unwrap_or_default().to_owned();
                return Ok(match asked.is_empty() {
                    true => looked,
                    false => format!("{asked}\n\n{looked}"),
                }
                .into());
            }
            FRONT => {
                let params = json!({ "targetId": self.find(who, name)? });
                (self.connect()?).call(None, "Target.activateTarget", params, COMMAND)?;
                return Ok(format!("`{name}` is in front.").into());
            }
            _ => {}
        }
        let answer = match &input["accept"] {
            Json::Bool(false) => Some(Answer::Dismiss),
            Json::Bool(true) => Some(Answer::Accept(String::new())),
            // Models write a boolean as a string where both are allowed.
            Json::String(text) if text == "false" => Some(Answer::Dismiss),
            Json::String(text) if text == "true" => Some(Answer::Accept(String::new())),
            Json::String(text) => Some(Answer::Accept(text.clone())),
            _ => None,
        };
        let mut used = self.begin(who, name, answer)?;
        let target = used.target.clone();
        touched.push(target.clone());
        let tabs = self.targets_of(who);
        let mut value = None;
        let did = (|| {
            Ok::<_, String>(match tool {
                GOTO => {
                    let url = need("url")?;
                    self.goto(&target, url, cancel)?;
                    Some(format!("went to {url}"))
                }
                CLICK => {
                    let at = match (word("element"), input["x"].as_f64(), input["y"].as_f64()) {
                        (Some(element), None, None) => vec![json!(element)],
                        (None, Some(x), Some(y)) => vec![json!(x), json!(y)],
                        _ => return Err("give `element`, or `x` and `y`".into()),
                    };
                    Some(format!("clicked {}", self.click(&target, &at)?))
                }
                FILL => {
                    let filled = self.fill(&target, need("element")?, need("text")?)?;
                    Some(format!("filled {filled}"))
                }
                TYPE => {
                    let (into, text) = (self.focused(&target)?, need("text")?);
                    self.type_text(&target, text)?;
                    let n = text.chars().count();
                    Some(format!("typed {n} characters into {into}"))
                }
                PRESS => {
                    let (into, key) = (self.focused(&target)?, need("key")?);
                    self.press(&target, key)?;
                    Some(format!("pressed {key} in {into}"))
                }
                WAIT_FOR => {
                    let within = input["timeout_ms"].as_u64().unwrap_or(10_000);
                    let start = Instant::now();
                    let what = match (word("element"), word("script")) {
                        (Some(element), None) => Until::There(element),
                        (None, Some(script)) => Until::Says(self.scripted(&target, script)?),
                        _ => return Err("give `element` or `script`".into()),
                    };
                    self.wait(&target, &what, Duration::from_millis(within), cancel)?;
                    Some(format!(
                        "waited {:.1} s for {}",
                        start.elapsed().as_secs_f32(),
                        word("element").unwrap_or("the script")
                    ))
                }
                EVALUATE => {
                    let script = self.scripted(&target, need("script")?)?;
                    value = Some(self.evaluate(&target, &script)?);
                    None
                }
                other => return Err(format!("the browser has no tool `{other}`")),
            })
        })();
        let failed = did.as_ref().err().cloned();
        used.did.extend(did.unwrap_or_default());
        // What a script's own click sets off starts just after it.
        if tool == EVALUATE {
            thread::sleep(QUIET);
        }
        let quietly = matches!(tool, FILL | TYPE | WAIT_FOR | EVALUATE | GOTO);
        let quiet = match tool {
            FILL | TYPE | WAIT_FOR => MOMENT,
            _ => QUIET,
        };
        let mut report = self.end(&used, quiet, quietly);
        (report.said)
            .extend((self.opened(who, &tabs).iter()).map(|t| format!("opened the tab {t}")));
        let unanswered = (lock(&self.seen).get(&used.session)).is_some_and(|seen| seen.unanswered);
        match failed {
            Some(why) => {
                report.said.insert(0, why);
                Err(Said(report.text()))
            }
            None if unanswered => Err(Said(report.text())),
            None => Ok(Gave {
                text: report.text(),
                value,
            }),
        }
    }

    /// The tabs `who` may use, as a list and in words.
    fn listed(&self, who: Who) -> Gave {
        let targets = lock(&self.targets).clone();
        let (mut value, mut lines) = (Vec::new(), Vec::new());
        for (tab, target, whose) in self.tabs(who) {
            let Some(Target { url, title, .. }) = targets.get(&target) else {
                continue;
            };
            lines.push(format!("`{tab}` ({whose}): {title} — {url}"));
            value.push(json!({ "tab": tab, "whose": whose, "url": url, "title": title }));
        }
        if lines.is_empty() {
            lines.push("No tab is open that you can use.".into());
        }
        Gave {
            text: lines.join("\n"),
            value: Some(value.into()),
        }
    }

    /// `script` as an expression to evaluate in a tab's page: itself, called
    /// if it is a function, or, where it is statements, the body of one.
    fn scripted(&self, target: &str, script: &str) -> Result<String, String> {
        let it = format!(
            "(async () => {{ const it = (\n{script}\n); return typeof it === 'function' ? it() : it; }})"
        );
        // A function made and not called is only compiled.
        Ok(match self.evaluate(target, &format!("{it}, 0")) {
            Ok(_) => format!("{it}()"),
            Err(_) => format!("(async () => {{\n{script}\n}})()"),
        })
    }

    fn goto(&self, target: &str, url: &str, cancel: &Cancel) -> Result<(), String> {
        let cdp = self.connect()?;
        let session = self.session(&cdp, target)?;
        let before = lock(&self.loads).get(&session).copied().unwrap_or(0);
        let there = match machine::shared()? {
            Some(shared) if lock(&self.context).is_some() => shared.address(url),
            _ => url.to_owned(),
        };
        let went = cdp.navigate(Some(&session), &there, COMMAND)?;
        if let Some(error) = went["errorText"].as_str() {
            return Err(format!("{url}: {error}"));
        }
        // A navigation within the document loads nothing.
        if went["loaderId"].is_null() {
            return Ok(());
        }
        // Some pages never finish: past the deadline, one there to read will
        // do.
        let deadline = Instant::now() + LOAD;
        while lock(&self.loads).get(&session).copied().unwrap_or(0) == before {
            if cancel.is_requested() {
                return Err("stopped".into());
            }
            // The page asks something as it loads, with no call there yet: the
            // first one answers it, and the page goes on.
            if (lock(&self.seen).get(&session)).is_some_and(|seen| seen.open.is_some()) {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return self.loaded(target);
            }
            thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }

    /// A click as a person's, at the element its first argument selects, or
    /// at the point its two are, in the viewport: what it landed on. The
    /// page sees trusted events, as it would not from a script's `click()`.
    /// It is told what is there once the mouse is, and nothing is clicked if
    /// that isn't what was selected.
    fn click(&self, target: &str, what: &[Json]) -> Result<String, String> {
        let point = |at: &Json| Some((at[0].as_f64()?, at[1].as_f64()?));
        let given = point(&json!(what));
        let (x, y) = match given {
            Some(at) => at,
            None => {
                let selector = what.first().unwrap_or(&Json::Null);
                let at = self.ask(target, &format!("aim({selector})"))?;
                point(&json!([at["x"], at["y"]])).ok_or("the page gave no centre")?
            }
        };
        let mouse = |kind: &str| {
            let button = if kind == "mouseMoved" { "none" } else { "left" };
            self.command(
                target,
                "Input.dispatchMouseEvent",
                json!({ "type": kind, "x": x, "y": y, "button": button, "clickCount": 1 }),
            )
        };
        mouse("mouseMoved")?;
        let hit = self.ask(target, &format!("lands({x}, {y}, {})", given.is_none()))?;
        mouse("mousePressed")?;
        mouse("mouseReleased")?;
        Ok(hit.as_str().unwrap_or("nothing").to_owned())
    }

    /// Replace what a field holds: the field, and what it holds then.
    fn fill(&self, target: &str, selector: &str, text: &str) -> Result<String, String> {
        let ready = format!("field({}, {})", json!(selector), json!(text));
        if self.ask(target, &ready)? == "type" {
            if text.is_empty() {
                self.press(target, "Delete")?;
            } else {
                self.type_text(target, text)?;
            }
        }
        let held = self.ask(target, "held()")?;
        Ok(held.as_str().unwrap_or_default().to_owned())
    }

    /// What typing and keys go to.
    fn focused(&self, target: &str) -> Result<String, String> {
        let focused = self.ask(target, "focused()")?;
        Ok(focused.as_str().unwrap_or("the page").to_owned())
    }

    /// Typing `text` into what has focus, in whichever frame.
    fn type_text(&self, target: &str, text: &str) -> Result<(), String> {
        self.command(target, "Input.insertText", json!({ "text": text }))?;
        Ok(())
    }

    fn press(&self, target: &str, name: &str) -> Result<(), String> {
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
        Ok(())
    }

    fn wait(
        &self,
        target: &str,
        until: &Until<'_>,
        within: Duration,
        cancel: &Cancel,
    ) -> Result<(), String> {
        let deadline = Instant::now() + within;
        loop {
            let said = match until {
                Until::There(element) => self.ask(target, &format!("there({})", json!(element))),
                Until::Says(script) => self.evaluate(target, script),
            };
            let error = match said {
                Ok(Json::Null | Json::Bool(false)) => None,
                Ok(Json::String(s)) if s.is_empty() => None,
                Ok(Json::Number(n)) if n.as_f64() == Some(0.0) => None,
                Ok(_) => return Ok(()),
                // A page between documents throws; that is not yet.
                Err(e) => Some(e),
            };
            if cancel.is_requested() {
                return Err("stopped".into());
            }
            if Instant::now() >= deadline {
                let what = match until {
                    Until::There(element) => format!("{element} was not there"),
                    Until::Says(_) => "the script did not say so".into(),
                };
                let error = error.map(|e| format!(": {e}")).unwrap_or_default();
                return Err(format!("{what} within {} ms{error}", within.as_millis()));
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
}

/// Have `session`'s page behave as one in front in a window that has focus,
/// wherever it is, or stop.
fn in_view(cdp: &cdp::Cdp, session: &str, enabled: bool) -> Result<(), String> {
    let method = "Emulation.setFocusEmulationEnabled";
    let params = json!({ "enabled": enabled });
    cdp.call(Some(session), method, params, COMMAND).map(drop)
}

/// The tab an agent holds that `target` is, or, for a popup, that opened it,
/// through any popups between.
fn holder<'h>(
    held: &'h HashMap<CallId, Held>,
    targets: &HashMap<String, Target>,
    target: &str,
) -> Option<&'h Held> {
    let mut at = target;
    for _ in 0..=targets.len() {
        let by = held.values().find(|h| h.target.as_deref() == Some(at));
        if by.is_some() {
            return by;
        }
        at = targets.get(at)?.opener.as_deref()?;
    }
    None
}

/// `error`, then what was `asked` in the tab.
fn with(error: String, asked: &[String]) -> String {
    [&[error], asked].concat().join("; ")
}

/// An error of `page.js`, whose words say it all, without its stack.
fn unstacked(error: String) -> String {
    let words = error.split("\n    at ").next().unwrap_or_default();
    words.strip_prefix("Error: ").unwrap_or(words).to_owned()
}

/// What a [`WAIT_FOR`] waits for.
enum Until<'a> {
    /// An element to be there to see.
    There(&'a str),
    /// An expression to be truthy.
    Says(String),
}

/// What a call of a tool gives: its words, and what it is in a program where
/// that isn't them.
struct Gave {
    text: String,
    value: Option<Json>,
}

impl From<String> for Gave {
    fn from(text: String) -> Gave {
        Gave { text, value: None }
    }
}

/// Why a call failed, and all that happened.
struct Said(String);

impl From<String> for Said {
    fn from(why: String) -> Said {
        Said(why)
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
