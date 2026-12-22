//! A browser the limb launches, with its profile in the set's state: never
//! one of Max's own profiles, which are reached through the Edge keeper
//! ([`crate::cdp::Cdp::keeper`]).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use harness_core::id::LimbId;
use harness_limb::scope::{self, Scope, Scoped};
use harness_runtime::{Cancel, Group};

/// The browser the limb drives: its websocket URL, and the process when
/// the limb launched it.
pub struct Browser {
    pub url: String,
    pub process: Option<Group>,
}

/// The browser `chrome` (Playwright's chrome-headless-shell if `None`),
/// with `--headless=new` if `headless`, on the profile in `state`. One an
/// earlier instance of this set launched there, still running, is reused.
/// One it launches runs in a systemd scope of its own, `unit`, so it
/// counts as the browser's and not the limb's, as a tree of processes
/// marked with `unit` ([`Group`]).
pub fn open(
    chrome: Option<&Path>,
    headless: bool,
    state: &Path,
    unit: String,
    limb: LimbId,
) -> Result<Browser, String> {
    let profile = state.join("profile");
    let port_file = profile.join("DevToolsActivePort");
    if let Some(url) = running(&port_file) {
        return Ok(Browser { url, process: None });
    }
    let program = match chrome {
        Some(path) => path.to_path_buf(),
        None => playwright().ok_or(
            "no browser: name one to launch in the set's settings \
             (Playwright's chrome-headless-shell was not found in ~/.cache/ms-playwright)",
        )?,
    };
    let _ = std::fs::remove_file(&port_file);
    let mut args: Vec<OsString> = vec![
        "--remote-debugging-port=0".into(),
        format!("--user-data-dir={}", profile.display()).into(),
        "--no-first-run".into(),
        "--no-default-browser-check".into(),
        // Never the machine's keyring, which is Max's.
        "--password-store=basic".into(),
        "--window-size=1280,900".into(),
    ];
    if headless {
        args.push("--headless=new".into());
    }
    let mark = unit.clone();
    let launch = |scope: Option<&Scope>| -> Result<(Group, Scoped), String> {
        let mut spawn = scope::command(program.as_os_str(), &args, scope, None)
            .map_err(|e| format!("{}: {e}", program.display()))?;
        // With a session bus, Chromium moves itself into a scope of its own
        // in app.slice: out of its scope, past whatever caps or ends it.
        spawn.command.env("DBUS_SESSION_BUS_ADDRESS", "disabled");
        let group = Group::spawn(&mut spawn.command, &mark)
            .map_err(|e| format!("{}: {e}", program.display()))?;
        Ok((group, spawn.scoped()))
    };
    let scope = Scope {
        unit,
        slice: None,
        description: format!("the browser of the harness's limb {limb}"),
    };
    let mut process = match launch(Some(&scope))? {
        (child, Scoped::In) => child,
        (child, Scoped::Without(why)) => {
            eprintln!("the browser runs without a scope of its own: {why}");
            child
        }
        (failed, Scoped::Failed(why)) => {
            eprintln!("the browser runs without a scope of its own: {why}");
            end(failed);
            launch(None)?.0
        }
    };
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(url) = running(&port_file) {
            return Ok(Browser {
                url,
                process: Some(process),
            });
        }
        if let Some(status) = process.exited() {
            return Err(format!("{} exited at start: {status}", program.display()));
        }
        if Instant::now() >= deadline {
            end(process);
            return Err(format!(
                "{} did not open its debugging port within 20s",
                program.display()
            ));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// End a browser the limb launched, and what it started: at once, since it
/// holds nothing of its own to save.
pub fn end(mut browser: Group) {
    let ended = Cancel::new()
        .waiter()
        .and_then(|mut waiter| browser.end(&mut waiter, Instant::now(), None, || None));
    if let Err(e) = ended {
        eprintln!("ending the browser: {e}");
    }
}

/// The websocket URL a browser wrote to its profile, if one is listening
/// there.
pub(crate) fn running(port_file: &Path) -> Option<String> {
    let text = std::fs::read_to_string(port_file).ok()?;
    let mut lines = text.lines();
    let port = lines.next()?.trim();
    let path = lines.next()?.trim();
    std::net::TcpStream::connect(("127.0.0.1", port.parse().ok()?)).ok()?;
    Some(format!("ws://127.0.0.1:{port}{path}"))
}

/// The newest chrome-headless-shell Playwright installed.
pub(crate) fn playwright() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let mut found: Vec<PathBuf> = std::fs::read_dir(home.join(".cache/ms-playwright"))
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("chromium_headless_shell-")
        })
        .map(|e| {
            e.path()
                .join("chrome-headless-shell-linux64/chrome-headless-shell")
        })
        .filter(|p| p.exists())
        .collect();
    found.sort();
    found.pop()
}
