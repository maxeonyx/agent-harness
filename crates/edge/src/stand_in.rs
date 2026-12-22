//! The keeper's platform on Linux, standing in for Windows so the keeper
//! can be tried there: chrome-headless-shell for Edge, two browser
//! contexts for Max's and Kibra's profiles. There is no Allow prompt to click.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use serde_json::{Value as Json, json};

use crate::browser::Browser;
use crate::platform::{NewTab, Platform, Profile, Sighting};

/// The stand-in profiles: identity, directory and name of each, given a
/// browser context in that order.
const PROFILES: [(&str, &str, &str); 2] = [
    ("maxeonyx@gmail.com", "Default", "Max"),
    ("Kibra", "Profile 1", "Kibra"),
];

/// chrome-headless-shell at `program`, with its user data in `dir`,
/// started only when a client asks. It ends with the keeper, however the
/// keeper ends: the kernel kills it (`setpriv --pdeathsig`).
pub struct StandIn {
    program: PathBuf,
    dir: PathBuf,
    running: Arc<AtomicBool>,
}

impl StandIn {
    pub fn new(program: PathBuf, dir: PathBuf) -> StandIn {
        StandIn {
            program,
            dir,
            running: Arc::default(),
        }
    }

    fn sighting(&self) -> Sighting {
        if !self.running.load(Ordering::SeqCst) {
            return Sighting::NotRunning;
        }
        match port_file(&self.dir.join("DevToolsActivePort")) {
            Some(url) => Sighting::Listening(url),
            None => Sighting::SwitchOff,
        }
    }
}

/// The browser websocket URL a `DevToolsActivePort` names: its port on
/// the first line, its path on the second.
fn port_file(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut lines = text.lines();
    let port = lines.next()?.trim();
    let path = lines.next()?.trim();
    Some(format!("ws://127.0.0.1:{port}{path}"))
}

impl Platform for StandIn {
    fn watch(&self, seen: &dyn Fn(Sighting)) -> String {
        // Edge on Windows is watched by its port file's directory; the
        // stand-in looks five times a second, which is plenty for a demo.
        loop {
            seen(self.sighting());
            thread::sleep(Duration::from_millis(200));
        }
    }

    fn start(&self) -> Result<(), String> {
        let _ = std::fs::remove_file(self.dir.join("DevToolsActivePort"));
        let mut browser = Command::new("setpriv");
        browser
            .args(["--pdeathsig", "KILL", "--"])
            .arg(&self.program)
            .arg("--remote-debugging-port=0")
            .arg(format!("--user-data-dir={}", self.dir.display()))
            .arg("--no-first-run")
            // Neither the machine's keyring, which is Max's, nor its session
            // bus, by which it would leave the scope that ends it.
            .arg("--password-store=basic")
            .env("DBUS_SESSION_BUS_ADDRESS", "disabled")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // The kernel takes the thread that starts it for its parent, so that
        // thread lasts as long as it does.
        let (started, starts) = mpsc::channel();
        let running = self.running.clone();
        thread::spawn(move || {
            let mut child = match browser.spawn() {
                Ok(child) => child,
                Err(e) => return started.send(Err(e)),
            };
            running.store(true, Ordering::SeqCst);
            let told = started.send(Ok(()));
            if let Err(e) = child.wait() {
                eprintln!("waiting on the stand-in's browser: {e}");
            }
            running.store(false, Ordering::SeqCst);
            told
        });
        match starts.recv() {
            Ok(started) => started.map_err(|e| format!("setpriv: {e}")),
            Err(e) => Err(format!("the thread that starts the browser ended: {e}")),
        }
    }

    fn allow(&self) -> Result<(), String> {
        Ok(())
    }

    fn open_tab(&self, browser: &Browser, profile: &Profile, url: &str) -> Result<NewTab, String> {
        let made = browser.call(
            "Target.createTarget",
            json!({ "url": url, "browserContextId": profile.context, "background": true }),
        )?;
        let target = made["targetId"]
            .as_str()
            .ok_or("Target.createTarget named no targetId")?;
        Ok(NewTab {
            target: target.to_string(),
            context: profile.context.clone(),
        })
    }

    fn is_own(&self, _: &Json) -> bool {
        false
    }

    fn raise(&self, title: &str) -> String {
        format!("the stand-in has no windows to raise for {title:?}")
    }

    fn hand_over(&self) -> String {
        // The stand-in is never replaced while it runs.
        loop {
            thread::park();
        }
    }

    fn profiles(&self, browser: &Browser, _: &[String]) -> Result<Vec<Profile>, String> {
        let mut contexts = Vec::new();
        let listed = browser.call("Target.getBrowserContexts", json!({}))?;
        for id in listed["browserContextIds"].as_array().into_iter().flatten() {
            if let Some(id) = id.as_str() {
                contexts.push(id.to_string());
            }
        }
        while contexts.len() < PROFILES.len() {
            let made = browser.call("Target.createBrowserContext", json!({}))?;
            let id = made["browserContextId"]
                .as_str()
                .ok_or("Target.createBrowserContext named no browserContextId")?;
            contexts.push(id.to_string());
        }
        Ok(PROFILES
            .iter()
            .zip(contexts)
            .map(|((identity, dir, name), context)| Profile {
                identity: identity.to_string(),
                dir: dir.to_string(),
                name: name.to_string(),
                context,
            })
            .collect())
    }
}
