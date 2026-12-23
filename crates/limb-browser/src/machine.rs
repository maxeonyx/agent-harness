//! Which browser a machine keeps for the harness, for one where none may
//! run beside the brain: `browser.json` in `$XDG_CONFIG_HOME/agent-harness`
//! (`~/.config/agent-harness`), which `dev/chromium.mjs` reads too.
//!
//! ```json
//! {
//!   "attach": "127.0.0.1:9226",
//!   "start": ["/usr/local/bin/edge-up"],
//!   "files": "file://wsl.localhost/Fedora"
//! }
//! ```
//!
//! `attach` is where a headless browser answers the DevTools protocol, and
//! `start`, if there is one, the command that starts it, run when nothing
//! answers there, and done once something does. `files`, for a browser on
//! another system, is what goes before an absolute path on this machine to
//! make its URL there. With this file, the
//! harness launches no browser on the machine: one that can't be reached
//! fails what needed it. Without it, the harness launches Playwright's.
//!
//! That browser is shared: other programs have tabs in it, and its own
//! profile may be signed in as its owner. So the harness only ever works in
//! a [`Context`] of its own there.

use std::fmt::Display;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value as Json, json};
use tungstenite::Message;

/// How long the browser gets to answer while a connection to it is made.
const ANSWERS: Duration = Duration::from_secs(10);

/// The browser a machine keeps for the harness.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shared {
    attach: String,
    #[serde(default)]
    start: Vec<String>,
    #[serde(default)]
    files: String,
}

fn file() -> Result<PathBuf, String> {
    let config = match std::env::var_os("XDG_CONFIG_HOME").filter(|dir| !dir.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(std::env::var_os("HOME").ok_or("HOME is not set")?).join(".config"),
    };
    Ok(config.join("agent-harness/browser.json"))
}

/// The browser this machine keeps for the harness, or `None` where the
/// harness launches its own.
pub fn shared() -> Result<Option<Shared>, String> {
    let file = file()?;
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", file.display())),
    };
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|e| format!("{}: {e}", file.display()))
}

impl Shared {
    /// `url` as this browser opens it: a file on this machine may be
    /// elsewhere to it.
    pub fn address(&self, url: &str) -> String {
        match url.strip_prefix("file://") {
            Some(path) if path.starts_with('/') && !self.files.is_empty() => {
                format!("{}{path}", self.files)
            }
            _ => url.to_owned(),
        }
    }

    /// Its websocket URL, once it answers, started if it didn't.
    pub fn url(&self) -> Result<String, String> {
        let silent = match self.discover() {
            Ok(url) => return Ok(url),
            Err(why) => why,
        };
        let at = format!(
            "the browser this machine keeps for the harness, at {} ({}), is not available: {silent}",
            self.attach,
            file()?.display()
        );
        let Some((program, args)) = self.start.split_first() else {
            return Err(format!("{at}. Start it, and try again"));
        };
        let started = Command::new(program)
            .args(args)
            .output()
            .map_err(|e| format!("{at}; and {program}, which starts it: {e}"))?;
        if !started.status.success() {
            return Err(format!(
                "{at}; and {program}, which starts it: {}, {}",
                started.status,
                String::from_utf8_lossy(&started.stderr).trim()
            ));
        }
        self.discover()
            .map_err(|e| format!("{at}; and after {program}, which starts it: {e}"))
    }

    /// The websocket URL its `/json/version` names. One with windows is
    /// refused: a tab of the harness's would open on someone's screen.
    fn discover(&self) -> Result<String, String> {
        let words = |e: &dyn Display| e.to_string();
        let mut stream = TcpStream::connect(&self.attach).map_err(|e| words(&e))?;
        stream
            .set_read_timeout(Some(ANSWERS))
            .map_err(|e| words(&e))?;
        write!(
            stream,
            "GET /json/version HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
            self.attach
        )
        .map_err(|e| words(&e))?;
        // It may keep the connection open, so the body is read to its length.
        let mut reader = BufReader::new(stream);
        let mut length = 0;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).map_err(|e| words(&e))? == 0 {
                return Err("it closed the connection before answering".into());
            }
            if line.trim_end().is_empty() {
                break;
            }
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("content-length")
            {
                length = value.trim().parse().map_err(|e| words(&e))?;
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).map_err(|e| words(&e))?;
        let version: Json = serde_json::from_slice(&body).map_err(|e| words(&e))?;
        if !(version["User-Agent"].as_str()).is_some_and(|agent| agent.contains("Headless")) {
            return Err(
                "it is open with windows, where a tab would open on its owner's screen. Once it \
                 is closed, it can be started headless again"
                    .into(),
            );
        }
        let path = (version["webSocketDebuggerUrl"].as_str())
            .and_then(|url| Some(&url[url.find("/devtools/")?..]))
            .ok_or("its /json/version names no webSocketDebuggerUrl")?;
        Ok(format!("ws://{}{path}", self.attach))
    }
}

/// A browser context of the harness's own in a [`Shared`] browser: it is
/// signed in to nothing, and what its pages keep is in no other's reach.
/// The browser closes it, with every tab in it, when the last copy of the
/// connection that made it closes, so when the process holding it ends,
/// however that ends.
pub struct Context {
    pub id: String,
    /// The connection that made it, silent since: nothing is lost with it
    /// when another image of this process takes it on.
    pub held: Option<TcpStream>,
}

impl Context {
    /// A new one in the browser at the websocket `url`.
    pub fn new(url: &str) -> Result<Context, String> {
        let host = url.trim_start_matches("ws://").split('/').next();
        let words = |e: &dyn Display| format!("a browser context at {url}: {e}");
        let held = TcpStream::connect(host.unwrap_or_default()).map_err(|e| words(&e))?;
        held.set_read_timeout(Some(ANSWERS))
            .map_err(|e| words(&e))?;
        let stream = held.try_clone().map_err(|e| words(&e))?;
        let (mut socket, _) = tungstenite::client(url, stream).map_err(|e| words(&e))?;
        let make = json!({ "id": 1, "method": "Target.createBrowserContext",
            "params": { "disposeOnDetach": true } });
        socket
            .send(Message::text(make.to_string()))
            .map_err(|e| words(&e))?;
        let answer = socket.read().map_err(|e| words(&e))?;
        let answer: Json = serde_json::from_slice(&answer.into_data()).map_err(|e| words(&e))?;
        let id = answer["result"]["browserContextId"]
            .as_str()
            .ok_or_else(|| words(&answer))?
            .to_owned();
        Ok(Context {
            id,
            held: Some(held),
        })
    }
}
