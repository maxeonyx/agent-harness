//! `harness-edge keep`: run the keeper. `harness-edge connect`: relay the
//! keeper's channel over stdin and stdout, which is how a browser tool set
//! on another machine reaches it, over `ssh`.
//!
//! On Windows, beside Max's Edge, both use the named pipe
//! [`harness_edge::pipe`] of the Windows user, and the keeper logs to
//! `%LOCALAPPDATA%\harness-edge\keeper.log`. Three more commands look at
//! Edge the way the keeper does, for finding out why it can't:
//!
//! - `harness-edge profiles`: Edge's profiles, by the identity a client
//!   names.
//! - `harness-edge sighting`: what the keeper would see of Edge, then each
//!   change.
//! - `harness-edge allow [SECONDS]`: wait for Edge's remote debugging
//!   dialog and click Allow, or print why not and Edge's UI tree.
//!
//! On Linux both use a Unix socket, `--socket PATH`, by default
//! `$XDG_RUNTIME_DIR/harness-edge.sock`, and the keeper runs only as the
//! stand-in for Windows: `keep --stand-in CHROME_HEADLESS_SHELL DIR`.

use std::io::{self, Read, Write};
use std::process::ExitCode;
use std::thread;

#[cfg(unix)]
const USAGE: &str = "usage: harness-edge keep --stand-in CHROME_HEADLESS_SHELL DIR [--socket PATH]\n       harness-edge connect [--socket PATH]";
#[cfg(windows)]
const USAGE: &str = "usage: harness-edge keep | connect | profiles | sighting | allow [SECONDS]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("harness-edge: {why}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(unix)]
fn run(args: &[String]) -> Result<(), String> {
    use std::os::unix::net::UnixStream;
    use std::path::PathBuf;
    use std::sync::Arc;

    use harness_edge::stand_in::{Socket, StandIn};

    let (command, mut rest) = args.split_first().ok_or(USAGE)?;
    let mut socket = None;
    let mut stand_in = None;
    while let Some((flag, after)) = rest.split_first() {
        match (flag.as_str(), after) {
            ("--socket", [path, after @ ..]) => {
                socket = Some(PathBuf::from(path));
                rest = after;
            }
            ("--stand-in", [program, dir, after @ ..]) => {
                stand_in = Some((PathBuf::from(program), PathBuf::from(dir)));
                rest = after;
            }
            _ => return Err(format!("{flag:?} is not understood here\n{USAGE}")),
        }
    }
    let socket = match socket {
        Some(socket) => socket,
        None => PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").ok_or(
            "XDG_RUNTIME_DIR is not set, so there is no default socket: give --socket PATH",
        )?)
        .join("harness-edge.sock"),
    };
    match command.as_str() {
        "keep" => {
            let (program, dir) = stand_in.ok_or(
                "on Linux the keeper runs only as the stand-in: give --stand-in CHROME_HEADLESS_SHELL DIR",
            )?;
            std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let listener =
                Socket::bind(&socket).map_err(|e| format!("{}: {e}", socket.display()))?;
            eprintln!("keeping, at {}", socket.display());
            Err(harness_edge::keeper::keep(
                Arc::new(StandIn::new(program, dir)),
                listener,
            ))
        }
        "connect" => {
            let stream = UnixStream::connect(&socket)
                .map_err(|e| format!("no keeper answers at {}: {e}", socket.display()))?;
            let reading = stream.try_clone().map_err(|e| e.to_string())?;
            let closing = stream.try_clone().map_err(|e| e.to_string())?;
            relay(reading, stream, move || {
                let _ = closing.shutdown(std::net::Shutdown::Write);
            })
        }
        _ => Err(USAGE.into()),
    }
}

#[cfg(windows)]
fn run(args: &[String]) -> Result<(), String> {
    use std::sync::Arc;
    use std::time::Duration;

    use harness_edge::platform::{Platform, Sighting};
    use harness_edge::windows::{Windows, allow, edge, log, pipe};

    let user = std::env::var("USERNAME").map_err(|_| "USERNAME is not set")?;
    let pipe_name = harness_edge::pipe(&user);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["keep"] => {
            let _log = log::to_file()?;
            eprintln!(
                "harness-edge, built from {}",
                option_env!("HARNESS_EDGE_SOURCE").unwrap_or("an unknown commit")
            );
            let windows = Windows::new()?;
            let listener = pipe::Listener::take(&pipe_name)?;
            eprintln!("keeping, at {pipe_name}");
            let why = harness_edge::keeper::keep(Arc::new(windows), listener);
            eprintln!("{why}");
            Ok(())
        }
        ["connect"] => {
            let (from, to) = pipe::open(&pipe_name).map_err(|e| {
                format!(
                    "can't reach the Edge keeper at {pipe_name}: {e}. Is it running in Max's desktop session?"
                )
            })?;
            // A pipe has no half-close: once the client has gone, nothing
            // more will reach the keeper, so stop relaying its answers too.
            relay(from, to, || std::process::exit(0))
        }
        ["profiles"] => {
            for profile in edge::profiles(&edge::user_data()?)? {
                println!("{}  (named {:?})", profile.describe(), profile.name);
            }
            Ok(())
        }
        ["sighting"] => Err(Windows::new()?.watch(&|seen: Sighting| println!("{seen:?}"))),
        ["allow", rest @ ..] => {
            let seconds = match rest {
                [] => harness_edge::PATIENCE.as_secs(),
                [s] => s
                    .parse()
                    .map_err(|_| format!("not a number of seconds: {s}"))?,
                _ => return Err(USAGE.into()),
            };
            println!("foreground before: {}", allow::foreground());
            match allow::click_allow(Duration::from_secs(seconds)) {
                Ok(dialog) => {
                    println!("clicked Allow on {dialog:?}");
                    println!("foreground just after: {}", allow::foreground());
                    std::thread::sleep(Duration::from_secs(1));
                    println!("foreground a second later: {}", allow::foreground());
                    Ok(())
                }
                Err(not) => Err(format!("{}\n{}", not.why, not.tree)),
            }
        }
        _ => Err(USAGE.into()),
    }
}

/// Copy stdin to `to` on a thread of its own, calling `ended` when stdin
/// ends, and `from` to stdout until the keeper closes it.
fn relay(
    mut from: impl Read,
    mut to: impl Write + Send + 'static,
    ended: impl FnOnce() + Send + 'static,
) -> Result<(), String> {
    thread::spawn(move || {
        let _ = io::copy(&mut io::stdin().lock(), &mut to);
        ended();
    });
    let mut stdout = io::stdout().lock();
    let mut buffer = [0; 64 * 1024];
    loop {
        let n = from
            .read(&mut buffer)
            .map_err(|e| format!("reading from the keeper: {e}"))?;
        if n == 0 {
            return Ok(());
        }
        // Each frame reaches the client as soon as it arrives.
        stdout
            .write_all(&buffer[..n])
            .and_then(|()| stdout.flush())
            .map_err(|e| format!("writing to stdout: {e}"))?;
    }
}
