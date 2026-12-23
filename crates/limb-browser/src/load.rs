//! A page in a headless browser of its own, or a context of its own in the
//! one the machine keeps for the harness ([`crate::machine`]), opened at one address after
//! another, and what is wrong at each: an exception it throws, or a
//! control with no name assistive technology can read out; and how big it
//! is there: its DOM, its accessibility tree, and the longest its thread
//! was held getting there. How a relaunch's rehearsal shows that the new
//! build's page runs on real state ([`harness_core::build::Pathway::Page`]).
//!
//! What fails is either the page's, which [`Page::open`] says as what is
//! wrong there, or the machine's, which is an error: a browser that does
//! not start ([`Page::launch`]'s), a connection to the page's server that was
//! lost, or a command to the page that failed. One that does not come back within
//! [`WITHIN`] is a machine too loaded to answer or a page holding its
//! thread, which look alike from here.

use std::collections::HashSet;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value as Json, json};

use crate::{cdp, chrome, machine};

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
/// Run in each document the page loads, before its own scripts: keeps the
/// longest task the browser reports (`longtask`, those over 50 ms), which
/// [`MEASURE`] reads and resets.
const HELD: &str = "globalThis.__harnessHeld = 0;
  new PerformanceObserver((list) => {
    for (const task of list.getEntries()) globalThis.__harnessHeld = Math.max(globalThis.__harnessHeld, task.duration);
  }).observe({ type: 'longtask', buffered: true });";
/// The page's DOM nodes, and the longest task since the last reading, in
/// milliseconds.
const MEASURE: &str = "(() => {
  let nodes = 0;
  for (const walk = document.createTreeWalker(document, NodeFilter.SHOW_ALL); walk.nextNode(); ) nodes++;
  const held = globalThis.__harnessHeld ?? 0;
  globalThis.__harnessHeld = 0;
  return { nodes, held };
})()";

/// The roles of what Max can operate, each of which needs a name: the
/// list `dev/drive.mjs` checks every demo's page against too.
const CONTROLS: &str = include_str!("../../../dev/controls.txt");

fn control(role: &str) -> bool {
    CONTROLS
        .lines()
        .map(str::trim)
        .any(|line| line == role && !line.starts_with('#'))
}

/// One page, in Playwright's chrome-headless-shell, launched for it alone
/// on a fresh profile, or in a context made for it alone in the browser the
/// machine keeps. Dropped, it ends either.
pub struct Page {
    cdp: cdp::Cdp,
    session: Option<String>,
    seen: Arc<Mutex<Seen>>,
    loads: Receiver<()>,
    // Dropped after the connection, so the browser closes first.
    browser: Option<Browser>,
    _context: Option<machine::Context>,
}

/// What a page showed at an address.
pub struct Opened {
    /// Each exception it threw since the last address, and each control
    /// with no accessible name.
    pub wrong: Vec<String>,
    /// The nodes in its document, once settled.
    pub nodes: u64,
    /// The size of its accessibility tree as the browser sends it, in bytes.
    pub tree_bytes: usize,
    /// The longest task that held its thread since the last address, zero
    /// when none took over 50 ms. A time, so it depends on how loaded the
    /// machine is.
    pub held: Duration,
}

/// What the page did, as its events said.
#[derive(Default)]
struct Seen {
    thrown: Vec<String>,
    /// The first of its requests whose connection was lost, and how.
    lost: Option<String>,
    /// Its requests that have not finished, by id.
    requests: HashSet<String>,
    /// When it last made or finished a request, or sent or got a message
    /// over a websocket.
    busy: Option<Instant>,
}

impl Page {
    /// A blank page in a browser started on the profile `profile`, made
    /// anew, or in the one the machine keeps; or why this machine has none
    /// now.
    pub fn launch(profile: &Path) -> Result<Page, String> {
        let (endpoint, context, browser) = match machine::shared()? {
            Some(shared) => {
                let url = shared.url()?;
                let context = machine::Context::new(&url)?;
                (url, Some(context), None)
            }
            None => {
                let (url, browser) = start(profile)?;
                (url, None, Some(browser))
            }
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
                    "Network.loadingFinished" => {
                        seen.requests.remove(&request());
                    }
                    "Network.loadingFailed" => {
                        seen.requests.remove(&request());
                        let why = event.params["errorText"].as_str().unwrap_or_default();
                        if unreached(why) && seen.lost.is_none() {
                            let kind = event.params["type"].as_str().unwrap_or("request");
                            seen.lost = Some(format!("a {kind}: {why}"));
                        }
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
            match &context {
                None => json!({"url": "about:blank"}),
                Some(own) => json!({"url": "about:blank", "browserContextId": own.id}),
            },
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
        cdp.call(
            session.as_deref(),
            "Page.addScriptToEvaluateOnNewDocument",
            json!({ "source": HELD }),
            WITHIN,
        )?;
        Ok(Page {
            cdp,
            session,
            seen,
            loads,
            _context: context,
            browser,
        })
    }

    /// Go to `url`, as a link does (a new fragment of the same page moves
    /// within it), let the page settle, and say what it showed there
    /// ([`Opened`]). Or which command to the browser failed, or that a
    /// connection to the page's server was lost, when either happened, which
    /// says nothing sure of the page.
    pub fn open(&self, url: &str) -> Result<Opened, String> {
        let navigated = self.load(url)?;
        if let Some(error) = navigated["errorText"].as_str() {
            if unreached(error) {
                return Err(format!("the page's server was not reached: {error}"));
            }
            return Ok(Opened {
                wrong: vec![format!("did not load: {error}")],
                nodes: 0,
                tree_bytes: 0,
                held: Duration::ZERO,
            });
        }
        self.settle();
        if let Some(lost) = &crate::lock(&self.seen).lost {
            return Err(format!(
                "a connection to the page's server was lost, for {lost}"
            ));
        }
        let (nodes, held) = match self.eval(MEASURE)? {
            Ok(measured) => (
                measured["nodes"].as_u64().unwrap_or_default(),
                Duration::from_secs_f64(measured["held"].as_f64().unwrap_or_default() / 1000.0),
            ),
            Err(thrown) => return Err(format!("measuring the page: {thrown}")),
        };
        let tree = self.call("Accessibility.getFullAXTree", json!({}))?;
        let mut wrong: Vec<String> = std::mem::take(&mut crate::lock(&self.seen).thrown)
            .into_iter()
            .map(|thrown| format!("threw: {thrown}"))
            .collect();
        wrong.extend(self.nameless(&tree));
        Ok(Opened {
            wrong,
            nodes,
            tree_bytes: tree.to_string().len(),
            held,
        })
    }

    /// Go to `url`, and wait for a new document there to load: the browser's
    /// answer, or why it didn't load in time.
    fn load(&self, url: &str) -> Result<Json, String> {
        while self.loads.try_recv().is_ok() {}
        let navigated = (self.cdp)
            .navigate(self.session.as_deref(), url, WITHIN)
            .map_err(|why| format!("Page.navigate: {why}"))?;
        // Only a load of a new document has a loader, and one that failed
        // says so instead of loading.
        if navigated.get("loaderId").is_some()
            && navigated.get("errorText").is_none()
            && self.loads.recv_timeout(WITHIN).is_err()
        {
            return Err(format!(
                "the page did not finish loading within {}s",
                WITHIN.as_secs()
            ));
        }
        Ok(navigated)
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

    /// Each control in the accessibility tree `tree` with no name assistive
    /// technology can read out, the first few with their HTML.
    fn nameless(&self, tree: &Json) -> Vec<String> {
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
        wrong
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
                        "functionDeclaration": "function () { return this.outerHTML.slice(0, 300).toWellFormed(); }",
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
        if self.browser.is_some() {
            let _ = self.cdp.call(None, "Browser.close", json!({}), WITHIN);
        }
    }
}

/// Playwright's chrome-headless-shell, started on the profile `profile`,
/// made anew, and its websocket URL.
fn start(profile: &Path) -> Result<(String, Browser), String> {
    let program = chrome::playwright().ok_or(
        "Playwright's chrome-headless-shell was not found in ~/.cache/ms-playwright: \
         `npx playwright install chromium-headless-shell` installs it",
    )?;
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
    loop {
        if let Some(endpoint) = chrome::running(&port_file) {
            return Ok((endpoint, browser));
        }
        if started.elapsed() > WITHIN {
            return Err(format!(
                "{} did not start within {}s",
                program.display(),
                WITHIN.as_secs()
            ));
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// Whether a request that failed with `error` had no answer because its
/// connection was refused or lost, which is the server's or the way's to it.
fn unreached(error: &str) -> bool {
    error.starts_with("net::ERR_CONNECTION_") || error == "net::ERR_EMPTY_RESPONSE"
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
