//! The keeper's [`Platform`] on Windows: Max's own Edge.
//!
//! - **Watching.** Edge rewrites `DevToolsActivePort` each time it starts
//!   with remote debugging on, and leaves it behind when it closes or the
//!   switch is unticked, so the file alone can't say which. The keeper
//!   looks again on each change to `User Data` and every [`LOOK_EVERY`]:
//!   no `msedge.exe` in this session is [`Sighting::NotRunning`], a port
//!   that takes a TCP connection (no request, so no Allow prompt) is
//!   [`Sighting::Listening`], anything else [`Sighting::SwitchOff`].
//! - **Profiles.** Edge's CDP names browser contexts by id alone, and
//!   `Target.createTarget` opens tabs only in its default one, which is
//!   the last-used profile: it changes as Max moves between windows. The
//!   keeper learns which profile each context is, once per context: the
//!   default one's from a hidden `edge://version` tab ("Profile path"), any
//!   other's from its host tab. A profile has one context while it is
//!   open, and a new one each time Edge reopens it, so the one learnt last
//!   replaces any other of the same profile. For a profile that isn't the default when
//!   a client names it or opens a tab in it, the keeper keeps a host tab:
//!   it opens a window in the profile through Edge's command line, which
//!   takes focus, minimises it at once, which gives focus back, and checks
//!   the profile by taking the tab to `edge://version` and back. It opens
//!   that profile's tabs with `window.open` in the host tab, one at a time,
//!   so each knows its own.
//!   Each profile is named by its identity from `Local State`
//!   ([`crate::local_state`]); two with the same identity are both left
//!   out, so a client naming it is refused rather than given either.
//! - **Its own tabs.** Each tab the keeper opens for itself is at a URL
//!   ending in [`OWN`] from the moment Edge first says where it is, so no
//!   client ever sees it; a host tab is also known by its id once found,
//!   in case a page it opened takes it elsewhere.

use std::collections::{BTreeMap, BTreeSet};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value as Json, json};

use super::{allow, build, edge, raise};
use crate::browser::Browser;
use crate::platform::{NewTab, Platform, Profile, Sighting};

/// How often the keeper looks at Edge when nothing in `User Data` changed.
const LOOK_EVERY: Duration = Duration::from_secs(2);

/// How long Max must have left his keyboard and mouse alone before a new
/// build takes over, since its connection raises Edge's Allow dialog.
const IDLE_BEFORE_HAND_OVER: Duration = Duration::from_secs(5 * 60);

/// How long Edge has to show a tab the keeper asked for.
const TAB_SHOWS: Duration = Duration::from_secs(15);

/// Ends the URL of every tab the keeper opens for itself.
const OWN: &str = "#harness-edge-own";

/// Where a host tab waits.
const HOST_URL: &str = "about:blank#harness-edge-own";

/// Where Edge's command line opens a host window. It opens `about:blank`
/// as it is, but any other `about:` URL, [`HOST_URL`] among them, as a new
/// tab page, so the host tab is taken to [`HOST_URL`] once found.
const LAUNCH_URL: &str = "about:blank";

/// Where a tab of the keeper's own shows its profile.
const VERSION_URL: &str = "edge://version/#harness-edge-own";

pub struct Windows {
    user_data: PathBuf,
    /// The profile directory of each browser context, once learnt: one
    /// context per directory, the last learnt.
    contexts: Mutex<BTreeMap<String, String>>,
    /// The host tab of each other profile it has, by directory. Held while
    /// a host tab is opened or used, so one is opened per profile and each
    /// tab it opens is told apart.
    hosts: Mutex<BTreeMap<String, Host>>,
    /// The ids of the host tabs, opened or being opened, for
    /// [`Platform::is_own`], which must not wait on `hosts`.
    own: Mutex<BTreeSet<String>>,
}

#[derive(Clone)]
struct Host {
    target: String,
    context: String,
}

impl Windows {
    pub fn new() -> Result<Windows, String> {
        Ok(Windows {
            user_data: edge::user_data()?,
            contexts: Mutex::default(),
            hosts: Mutex::default(),
            own: Mutex::default(),
        })
    }

    fn sighting(&self) -> Sighting {
        if !edge::running() {
            return Sighting::NotRunning;
        }
        match edge::endpoint(&self.user_data) {
            Some(url) if listening(&url) => Sighting::Listening(url),
            _ => Sighting::SwitchOff,
        }
    }

    /// Edge's default browser context, learning its profile directory if
    /// it is new.
    fn default(&self, browser: &Browser) -> Result<String, String> {
        let listed = browser.call("Target.getBrowserContexts", json!({}))?;
        let context = listed["defaultBrowserContextId"]
            .as_str()
            .ok_or("Target.getBrowserContexts named no default context")?
            .to_string();
        if !lock(&self.contexts).contains_key(&context) {
            let dir = default_dir(browser, &context)?;
            eprintln!("browser context {context} is profile {dir}");
            self.learn(&context, &dir);
        }
        Ok(context)
    }

    /// Profile `dir` is in browser `context` now.
    fn learn(&self, context: &str, dir: &str) {
        let mut contexts = lock(&self.contexts);
        contexts.retain(|_, d| d != dir);
        contexts.insert(context.to_string(), dir.to_string());
    }

    /// The host tab of profile `dir`, opening one if it has none.
    fn host(
        &self,
        hosts: &mut BTreeMap<String, Host>,
        browser: &Browser,
        dir: &str,
    ) -> Result<Host, String> {
        let open = page_ids(browser)?;
        hosts.retain(|_, host| open.contains(&host.target));
        lock(&self.own).retain(|target| open.contains(target));
        if let Some(host) = hosts.get(dir) {
            return Ok(host.clone());
        }
        let host = self.open_host(browser, dir)?;
        self.learn(&host.context, dir);
        hosts.insert(dir.to_string(), host.clone());
        Ok(host)
    }

    /// Opens a minimised window in profile `dir` and makes its tab the
    /// profile's host, once `edge://version` in it shows it is `dir`'s.
    fn open_host(&self, browser: &Browser, dir: &str) -> Result<Host, String> {
        let before = page_ids(browser)?;
        eprintln!("opening a host window in profile {dir}");
        edge::launch(&format!("--profile-directory=\"{dir}\" {LAUNCH_URL}"))?;
        let target = wait_for_tab(browser, &before, |t| {
            t.get("openerId").is_none() && t["url"] == LAUNCH_URL
        })?;
        lock(&self.own).insert(target.clone());
        let host = check_host(browser, dir, &target);
        if host.is_err() {
            if let Err(e) = browser.call("Target.closeTarget", json!({ "targetId": target })) {
                eprintln!("could not close the window opened for profile {dir}: {e}");
            }
            lock(&self.own).remove(&target);
        }
        host
    }
}

impl Platform for Windows {
    fn watch(&self, seen: &dyn Fn(Sighting)) -> String {
        edge::watch(&self.user_data, LOOK_EVERY, || seen(self.sighting()))
    }

    fn start(&self) -> Result<(), String> {
        edge::launch("")
    }

    fn allow(&self) -> Result<(), String> {
        let before = allow::foreground();
        match allow::click_allow(crate::PATIENCE) {
            Ok(dialog) => {
                eprintln!(
                    "clicked Allow on {dialog:?}; foreground was {before}, now {}",
                    allow::foreground()
                );
                Ok(())
            }
            Err(not) => {
                eprintln!(
                    "did not click Allow: {}; Edge's windows:\n{}",
                    not.why, not.tree
                );
                Err(not.why)
            }
        }
    }

    fn profiles(&self, browser: &Browser, wanted: &[String]) -> Result<Vec<Profile>, String> {
        let mut local = edge::profiles(&self.user_data)?;
        let mut seen = BTreeMap::<String, usize>::new();
        for profile in &local {
            *seen.entry(profile.identity().to_string()).or_default() += 1;
        }
        local.retain(|profile| {
            let once = seen[profile.identity()] == 1;
            if !once {
                eprintln!(
                    "profile {} shares its identity with another, so no client gets it",
                    profile.describe()
                );
            }
            once
        });
        self.default(browser)?;
        let mut hosts = lock(&self.hosts);
        for profile in &local {
            let known = lock(&self.contexts).values().any(|dir| *dir == profile.dir);
            if !known
                && wanted.iter().any(|w| w == profile.identity())
                && let Err(e) = self.host(&mut hosts, browser, &profile.dir)
            {
                eprintln!("no host tab for profile {}: {e}", profile.describe());
            }
        }
        drop(hosts);
        let contexts = lock(&self.contexts).clone();
        Ok(local
            .iter()
            .filter_map(|profile| {
                let (context, _) = contexts.iter().find(|(_, dir)| **dir == profile.dir)?;
                Some(Profile {
                    identity: profile.identity().to_string(),
                    dir: profile.dir.clone(),
                    name: profile.name.clone(),
                    context: context.clone(),
                })
            })
            .collect())
    }

    fn open_tab(&self, browser: &Browser, profile: &Profile, url: &str) -> Result<NewTab, String> {
        let default = self.default(browser)?;
        if lock(&self.contexts).get(&default) == Some(&profile.dir) {
            let made = browser.call(
                "Target.createTarget",
                json!({ "url": url, "browserContextId": default, "background": true }),
            )?;
            let target = made["targetId"]
                .as_str()
                .ok_or("Target.createTarget named no targetId")?;
            return Ok(NewTab {
                target: target.to_string(),
                context: default,
            });
        }
        let mut hosts = lock(&self.hosts);
        let host = self.host(&mut hosts, browser, &profile.dir)?;
        let before = page_ids(browser)?;
        let foreground = allow::foreground();
        in_tab(browser, &host.target, |session| {
            browser.call_in(
                Some(session),
                "Runtime.evaluate",
                json!({
                    "expression": format!("window.open({}, '_blank') !== null", json!(url)),
                    "userGesture": true,
                    "returnByValue": true,
                }),
            )
        })?;
        let tab = wait_for_tab(browser, &before, |t| t["openerId"] == host.target.as_str())?;
        eprintln!(
            "opened {tab} in profile {} from its host tab; foreground was {foreground}, now {}",
            profile.dir,
            allow::foreground()
        );
        Ok(NewTab {
            target: tab,
            context: host.context,
        })
    }

    fn is_own(&self, info: &Json) -> bool {
        info["url"].as_str().is_some_and(|url| url.ends_with(OWN))
            || info["targetId"]
                .as_str()
                .is_some_and(|target| lock(&self.own).contains(target))
    }

    fn raise(&self, title: &str) -> String {
        raise::raise(title)
    }

    fn hand_over(&self) -> String {
        build::tidy();
        loop {
            thread::sleep(Duration::from_secs(30));
            let idle = build::idle();
            if build::successor().is_none() || idle < IDLE_BEFORE_HAND_OVER {
                continue;
            }
            match build::hand_over(&["keep"]) {
                Ok(()) => {
                    return format!(
                        "handed over to a new build, Max idle for {}s",
                        idle.as_secs()
                    );
                }
                Err(e) => {
                    eprintln!("could not hand over to the new build: {e}");
                    thread::sleep(IDLE_BEFORE_HAND_OVER);
                }
            }
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether something takes TCP connections at the port of `url`.
fn listening(url: &str) -> bool {
    let port = url
        .strip_prefix("ws://127.0.0.1:")
        .and_then(|rest| rest.split('/').next())
        .and_then(|port| port.parse::<u16>().ok());
    port.is_some_and(|port| {
        TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), LOOK_EVERY).is_ok()
    })
}

fn targets(browser: &Browser) -> Result<Vec<Json>, String> {
    let listed = browser.call("Target.getTargets", json!({}))?;
    Ok(listed["targetInfos"]
        .as_array()
        .cloned()
        .unwrap_or_default())
}

fn page_ids(browser: &Browser) -> Result<BTreeSet<String>, String> {
    Ok(targets(browser)?
        .iter()
        .filter(|t| t["type"] == "page")
        .filter_map(|t| t["targetId"].as_str().map(str::to_string))
        .collect())
}

/// Waits for a new tab, one not in `before`, that `is` picks out.
fn wait_for_tab(
    browser: &Browser,
    before: &BTreeSet<String>,
    is: impl Fn(&Json) -> bool,
) -> Result<String, String> {
    let until = Instant::now() + TAB_SHOWS;
    loop {
        let new = targets(browser)?.into_iter().find(|t| {
            t["type"] == "page"
                && t["targetId"]
                    .as_str()
                    .is_some_and(|id| !before.contains(id))
                && is(t)
        });
        if let Some(id) = new.as_ref().and_then(|t| t["targetId"].as_str()) {
            return Ok(id.to_string());
        }
        if Instant::now() > until {
            return Err(format!("Edge showed no new tab within {TAB_SHOWS:?}"));
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// Runs `then` in a session of the keeper's own attached to `target`.
fn in_tab<T>(
    browser: &Browser,
    target: &str,
    then: impl FnOnce(&str) -> Result<T, String>,
) -> Result<T, String> {
    let attached = browser.call(
        "Target.attachToTarget",
        json!({ "targetId": target, "flatten": true }),
    )?;
    let session = attached["sessionId"]
        .as_str()
        .ok_or("Target.attachToTarget named no sessionId")?;
    let got = then(session);
    let _ = browser.call("Target.detachFromTarget", json!({ "sessionId": session }));
    got
}

/// The directory of the profile whose "Profile path" the tab in `session`
/// shows, once it has loaded `edge://version`.
fn shown_profile_dir(browser: &Browser, session: &str) -> Result<String, String> {
    let until = Instant::now() + TAB_SHOWS;
    loop {
        // Before the page has loaded, there is no line, or no page.
        let got = browser.call_in(
            Some(session),
            "Runtime.evaluate",
            json!({
                "expression": r"location.href.startsWith('edge://version/') && ((document.body?.innerText ?? '').match(/Profile path\s*([A-Za-z]:\\[^\n]+)/) ?? [])[1]",
                "returnByValue": true,
            }),
        );
        if let Some(path) = got
            .ok()
            .and_then(|g| g["result"]["value"].as_str().map(str::to_string))
        {
            return path
                .trim()
                .rsplit('\\')
                .next()
                .filter(|dir| !dir.is_empty())
                .map(str::to_string)
                .ok_or_else(|| format!("{path:?} is not a profile path"));
        }
        if Instant::now() > until {
            return Err(format!(
                "edge://version showed no profile path within {TAB_SHOWS:?}"
            ));
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// The profile directory of Edge's default browser context, from a hidden
/// `edge://version` tab in it, which shows in no tab strip.
fn default_dir(browser: &Browser, context: &str) -> Result<String, String> {
    let made = browser.call(
        "Target.createTarget",
        json!({ "url": VERSION_URL, "browserContextId": context, "hidden": true, "background": true }),
    )?;
    let target = made["targetId"]
        .as_str()
        .ok_or("Target.createTarget named no targetId")?
        .to_string();
    let dir = in_tab(browser, &target, |session| {
        shown_profile_dir(browser, session)
    });
    if let Err(e) = browser.call("Target.closeTarget", json!({ "targetId": target })) {
        eprintln!("could not close the hidden edge://version tab {target}: {e}");
    }
    dir
}

/// Checks the tab `target`, just opened in a window for profile `dir`:
/// minimises its window and makes it `dir`'s host if `edge://version` in it
/// shows it is `dir`'s.
fn check_host(browser: &Browser, dir: &str, target: &str) -> Result<Host, String> {
    let window = browser.call("Browser.getWindowForTarget", json!({ "targetId": target }))?;
    browser.call(
        "Browser.setWindowBounds",
        json!({ "windowId": window["windowId"], "bounds": { "windowState": "minimized" } }),
    )?;
    let shown = in_tab(browser, target, |session| {
        browser.call_in(
            Some(session),
            "Page.navigate",
            json!({ "url": VERSION_URL }),
        )?;
        let shown = shown_profile_dir(browser, session);
        browser.call_in(Some(session), "Page.navigate", json!({ "url": HOST_URL }))?;
        shown
    })?;
    if shown != dir {
        return Err(format!(
            "the window Edge opened for profile {dir} is in profile {shown}"
        ));
    }
    let context = targets(browser)?
        .iter()
        .find(|t| t["targetId"] == target)
        .and_then(|t| t["browserContextId"].as_str().map(str::to_string))
        .ok_or_else(|| format!("the host tab {target} went away"))?;
    eprintln!("host tab {target} in profile {dir}, browser context {context}");
    Ok(Host {
        target: target.to_string(),
        context,
    })
}
