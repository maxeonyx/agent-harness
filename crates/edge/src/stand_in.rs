//! The keeper's platform on Linux, standing in for Windows so the keeper
//! can be built and run there: chrome-headless-shell for Edge, two browser
//! contexts for Max's and Kibra's profiles, and a Unix socket for the
//! named pipe. There is no Allow prompt to click.

use std::io;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use serde_json::{Value as Json, json};

use crate::browser::Browser;
use crate::platform::{Channel, Listener, NewTab, Platform, Profile, Sighting};

/// The stand-in profiles: identity, directory and name of each, given a
/// browser context in that order.
const PROFILES: [(&str, &str, &str); 2] = [
    ("maxeonyx@gmail.com", "Default", "Max"),
    ("Kibra", "Profile 1", "Kibra"),
];

/// chrome-headless-shell at `program`, with its user data in `dir`,
/// started only when a client asks.
pub struct StandIn {
    program: PathBuf,
    dir: PathBuf,
    child: Mutex<Option<Child>>,
}

impl StandIn {
    pub fn new(program: PathBuf, dir: PathBuf) -> StandIn {
        StandIn {
            program,
            dir,
            child: Mutex::new(None),
        }
    }

    fn sighting(&self) -> Sighting {
        let mut child = self.child.lock().unwrap_or_else(|e| e.into_inner());
        let running = match child.as_mut().map(Child::try_wait) {
            Some(Ok(None)) => true,
            Some(Ok(Some(_)) | Err(_)) => {
                *child = None;
                false
            }
            None => false,
        };
        if !running {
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
        let mut child = self.child.lock().unwrap_or_else(|e| e.into_inner());
        let _ = std::fs::remove_file(self.dir.join("DevToolsActivePort"));
        let started = Command::new(&self.program)
            .arg("--remote-debugging-port=0")
            .arg(format!("--user-data-dir={}", self.dir.display()))
            .arg("--no-first-run")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("starting {}: {e}", self.program.display()))?;
        *child = Some(started);
        Ok(())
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

/// The keeper's Unix socket at `path`, readable and writable by its user
/// alone.
pub struct Socket(UnixListener);

impl Socket {
    pub fn bind(path: &Path) -> io::Result<Socket> {
        if UnixStream::connect(path).is_ok() {
            return Err(io::Error::new(
                io::ErrorKind::AddrInUse,
                format!("a keeper already listens at {}", path.display()),
            ));
        }
        let _ = std::fs::remove_file(path);
        let listener = UnixListener::bind(path)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        Ok(Socket(listener))
    }
}

impl Listener for Socket {
    fn accept(&mut self) -> io::Result<Channel> {
        let (stream, _) = self.0.accept()?;
        Ok(Channel {
            read: Box::new(stream.try_clone()?),
            write: Box::new(Closer(stream)),
        })
    }
}

/// The writing half of a client's socket, which closes the whole socket
/// when dropped.
struct Closer(UnixStream);

impl io::Write for Closer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        io::Write::write(&mut self.0, bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        io::Write::flush(&mut self.0)
    }
}

impl Drop for Closer {
    fn drop(&mut self) {
        let _ = self.0.shutdown(std::net::Shutdown::Both);
    }
}
