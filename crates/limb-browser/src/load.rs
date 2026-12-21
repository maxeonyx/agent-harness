//! A page in a headless browser of its own, opened at one address after
//! another, and what is wrong at each: an exception it throws, or a
//! control with no name assistive technology can read out. How a
//! relaunch's rehearsal shows that the new build's page runs on real state
//! ([`harness_core::build::Pathway::Page`]).
//!
//! What fails is either the page's, which [`Page::open`] says as what is
//! wrong there, or a browser that does not start or answer, which is an
//! error: [`Page::launch`]'s (no headless shell, no browser started), or
//! a command to the page that failed. One that does not come back within
//! [`WITHIN`] is a machine too loaded to answer or a page holding its
//! thread, which look alike from here.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value as Json, json};

use crate::{cdp, chrome};

/// How long the browser gets to start, the page to load, and one command.
const WITHIN: Duration = Duration::from_secs(30);
/// How long the page must make no request and get no message before it
/// counts as settled at an address: what it fetched has come, been drawn,
/// and any error reported to the brain.
const QUIET: Duration = Duration::from_millis(500);
/// The longest an address gets to settle; past it, the page is checked as
/// it is.
const SETTLE: Duration = Duration::from_secs(10);
/// The most controls with no name described at one address.
const DESCRIBED: usize = 10;

/// The roles of what Max can operate, each of which needs a name: the
/// list `dev/drive.mjs` checks every demo's page against too.
const CONTROLS: &str = include_str!("../../../dev/controls.txt");

fn control(role: &str) -> bool {
    CONTROLS
        .lines()
        .map(str::trim)
        .any(|line| line == role && !line.starts_with('#'))
}

/// One page in Playwright's chrome-headless-shell, launched for it alone
/// on a fresh profile. Dropped, it ends the browser.
pub struct Page {
    cdp: cdp::Cdp,
    session: Option<String>,
    seen: Arc<Mutex<Seen>>,
    loads: Receiver<()>,
    // Dropped after the connection, so the browser closes first.
    _browser: Browser,
}

/// What the page did, as its events said.
#[derive(Default)]
struct Seen {
    thrown: Vec<String>,
    /// Its requests that have not finished, by id.
    requests: HashSet<String>,
    /// When it last made or finished a request, or sent or got a message
    /// over a websocket.
    busy: Option<Instant>,
}

impl Page {
    /// The headless shell a page runs in, or why there is none, with the
    /// command that installs it.
    pub fn shell() -> Result<PathBuf, String> {
        chrome::playwright().ok_or_else(|| {
            "Playwright's chrome-headless-shell was not found in ~/.cache/ms-playwright: \
             `npx playwright install chromium-headless-shell` installs it"
                .into()
        })
    }

    /// A blank page in a browser started on the profile `profile`, made
    /// anew; or why this machine can't run one now.
    pub fn launch(profile: &Path) -> Result<Page, String> {
        let program = Page::shell()?;
        let _ = std::fs::remove_dir_all(profile);
        std::fs::create_dir_all(profile).map_err(|e| format!("{}: {e}", profile.display()))?;
        let browser = Browser(
            Command::new(&program)
                .arg("--remote-debugging-port=0")
                .arg(format!("--user-data-dir={}", profile.display()))
                .arg("--no-first-run")
                // Without it the browser waits on the system keyring, and the
                // page never loads.
                .arg("--password-store=basic")
                // With a session bus, it moves itself into a scope of its own
                // in app.slice, out of any cap on the limb.
                .env("DBUS_SESSION_BUS_ADDRESS", "disabled")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("{}: {e}", program.display()))?,
        );
        let port_file = profile.join("DevToolsActivePort");
        let started = Instant::now();
        let endpoint = loop {
            if let Some(endpoint) = chrome::running(&port_file) {
                break endpoint;
            }
            if started.elapsed() > WITHIN {
                return Err(format!(
                    "{} did not start within {}s",
                    program.display(),
                    WITHIN.as_secs()
                ));
            }
            thread::sleep(Duration::from_millis(100));
        };
        let seen = Arc::new(Mutex::new(Seen::default()));
        let (loaded, loads) = mpsc::channel();
        let cdp = cdp::Cdp::connect(&endpoint, {
            let seen = Arc::clone(&seen);
            move |event| {
                let mut seen = crate::lock(&seen);
                let request = || {
                    event.params["requestId"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned()
                };
                match event.method.as_str() {
                    "Runtime.exceptionThrown" => seen
                        .thrown
                        .push(describe(&event.params["exceptionDetails"])),
                    "Page.loadEventFired" => {
                        let _ = loaded.send(());
                    }
                    // A worker's requests show here as they start, with no
                    // loader, but finish only on the worker's own target.
                    "Network.requestWillBeSent" => {
                        if event.params["loaderId"]
                            .as_str()
                            .is_some_and(|l| !l.is_empty())
                        {
                            seen.requests.insert(request());
                        }
                    }
                    "Network.loadingFinished" | "Network.loadingFailed" => {
                        seen.requests.remove(&request());
                    }
                    "Network.webSocketFrameSent" | "Network.webSocketFrameReceived" => {}
                    _ => return,
                }
                seen.busy = Some(Instant::now());
            }
        })?;
        let target = cdp.call(
            None,
            "Target.createTarget",
            json!({"url": "about:blank"}),
            WITHIN,
        )?;
        let attached = cdp.call(
            None,
            "Target.attachToTarget",
            json!({"targetId": target["targetId"], "flatten": true}),
            WITHIN,
        )?;
        let session = attached["sessionId"].as_str().map(str::to_owned);
        for domain in ["Runtime", "Page", "Network"] {
            cdp.call(
                session.as_deref(),
                &format!("{domain}.enable"),
                json!({}),
                WITHIN,
            )?;
        }
        Ok(Page {
            cdp,
            session,
            seen,
            loads,
            _browser: browser,
        })
    }

    /// Go to `url`, as a link does (a new fragment of the same page moves
    /// within it), let the page settle, and say what is wrong there: each
    /// exception it threw since the last address, and each control with no
    /// accessible name. Or which command to the browser failed, when one
    /// did, which says nothing sure of the page.
    pub fn open(&self, url: &str) -> Result<Vec<String>, String> {
        while self.loads.try_recv().is_ok() {}
        let navigated = self.call("Page.navigate", json!({"url": url}))?;
        if let Some(error) = navigated["errorText"].as_str() {
            return Ok(vec![format!("did not load: {error}")]);
        }
        // Only a load of a new document has a loader.
        if navigated.get("loaderId").is_some() && self.loads.recv_timeout(WITHIN).is_err() {
            return Err(format!(
                "the page did not finish loading within {}s",
                WITHIN.as_secs()
            ));
        }
        self.settle();
        let mut wrong: Vec<String> = std::mem::take(&mut crate::lock(&self.seen).thrown)
            .into_iter()
            .map(|thrown| format!("threw: {thrown}"))
            .collect();
        wrong.extend(self.nameless()?);
        Ok(wrong)
    }

    /// The value of the JS `expression` in the page, a promise's once it
    /// settles, or what it threw; or which command to the browser failed.
    pub fn eval(&self, expression: &str) -> Result<Result<Json, String>, String> {
        let evaluated = self.call(
            "Runtime.evaluate",
            json!({"expression": expression, "awaitPromise": true, "returnByValue": true}),
        )?;
        Ok(match evaluated.get("exceptionDetails") {
            Some(details) => Err(describe(details)),
            None => Ok(evaluated["result"]["value"].clone()),
        })
    }

    /// Until the page has been quiet for [`QUIET`], or [`SETTLE`] has
    /// passed.
    fn settle(&self) {
        let started = Instant::now();
        while started.elapsed() < SETTLE {
            thread::sleep(Duration::from_millis(100));
            let seen = crate::lock(&self.seen);
            let since = seen.busy.map_or(started, |busy| busy.max(started));
            if seen.requests.is_empty() && since.elapsed() >= QUIET {
                return;
            }
        }
    }

    /// Each control on the page with no name assistive technology can read
    /// out, the first few with their HTML; or which command to the browser
    /// failed.
    fn nameless(&self) -> Result<Vec<String>, String> {
        let tree = self.call("Accessibility.getFullAXTree", json!({}))?;
        let nameless: Vec<&Json> = tree["nodes"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter(|n| {
                n["ignored"].as_bool() != Some(true)
                    && n["role"]["value"].as_str().is_some_and(control)
                    && n["name"]["value"]
                        .as_str()
                        .is_none_or(|v| v.trim().is_empty())
            })
            .collect();
        let mut wrong: Vec<String> = nameless
            .iter()
            .take(DESCRIBED)
            .map(|n| {
                let role = n["role"]["value"].as_str().unwrap_or_default();
                format!("a {role} with no accessible name: {}", self.html(n))
            })
            .collect();
        if let Some(more) = nameless.len().checked_sub(DESCRIBED).filter(|m| *m > 0) {
            wrong.push(format!("{more} more controls with no accessible name"));
        }
        Ok(wrong)
    }

    /// The start of an accessibility node's element's HTML, or why not:
    /// the control is nameless either way.
    fn html(&self, node: &Json) -> String {
        let html = self
            .call(
                "DOM.resolveNode",
                json!({"backendNodeId": node["backendDOMNodeId"]}),
            )
            .and_then(|resolved| {
                self.call(
                    "Runtime.callFunctionOn",
                    json!({
                        "objectId": resolved["object"]["objectId"],
                        "returnByValue": true,
                        "functionDeclaration": "function () { return this.outerHTML.slice(0, 300); }",
                    }),
                )
            });
        match html {
            Ok(html) => html["result"]["value"]
                .as_str()
                .unwrap_or("(no HTML)")
                .to_owned(),
            Err(why) => format!("(its HTML: {why})"),
        }
    }

    /// A command to the page, in words if it fails.
    fn call(&self, method: &str, params: Json) -> Result<Json, String> {
        self.cdp
            .call(self.session.as_deref(), method, params, WITHIN)
            .map_err(|why| format!("{method}: {why}"))
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        // Closed, it ends its own helper processes; the kill is the fallback.
        let _ = self.cdp.call(None, "Browser.close", json!({}), WITHIN);
    }
}

/// An exception as the browser describes it: its message and stack, or its
/// text, and where it was thrown.
fn describe(details: &Json) -> String {
    let what = (details["exception"]["description"].as_str())
        .or(details["text"].as_str())
        .unwrap_or("an exception");
    let what = what.lines().next().unwrap_or(what);
    match details["url"].as_str() {
        Some(at) if !at.is_empty() => {
            let line = details["lineNumber"].as_u64().unwrap_or(0) + 1;
            format!("{what} at {at}:{line}")
        }
        _ => what.to_owned(),
    }
}

/// The browser's process, ended when dropped.
struct Browser(Child);

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
