//! `stop <limb>`: end the limb on this machine for good, as a brain that is
//! itself stopped for good has it done.
//!
//! The process to end is the one listening on the limb's socket, as the
//! kernel names it, so no other is ever signalled. It is asked with
//! `SIGTERM`, on which it stops its calls, each settled as interrupted, and
//! exits once nothing it started is left ([`crate::serve`]). A limb that is
//! not running is stopped already.

use std::os::unix::net::UnixStream;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use harness_core::id::LimbId;
use harness_runtime::{Cancel, process};

use crate::{SHUTDOWN, State, serve};

/// How long past [`SHUTDOWN`], which its calls have to end, the limb has to
/// exit before it is killed.
const EXIT: Duration = Duration::from_secs(10);

pub fn run(limb: LimbId) -> Result<ExitCode, String> {
    let state = State::reach(limb).map_err(|e| e.to_string())?;
    if !state.running() {
        return Ok(ExitCode::SUCCESS);
    }
    let stream = UnixStream::connect(state.socket())
        .map_err(|e| format!("the limb {limb} runs but is not reached: {e}"))?;
    let pid = serve::peer_pid(&stream)?;
    drop(stream);
    let Some(it) = process(pid) else {
        return Ok(ExitCode::SUCCESS);
    };
    let mut waiter = Cancel::new().waiter().map_err(|e| e.to_string())?;
    let ended = harness_runtime::end(
        &mut waiter,
        Instant::now() + SHUTDOWN + EXIT,
        Some(libc::SIGTERM),
        || {
            process(pid)
                .filter(|p| p.start == it.start)
                .into_iter()
                .collect()
        },
        || None,
    )
    .map_err(|e| format!("ending the limb {limb}: {e}"))?;
    match ended.killed {
        false => Ok(ExitCode::SUCCESS),
        true => Err(format!(
            "the limb {limb} did not stop when asked, and was killed"
        )),
    }
}
