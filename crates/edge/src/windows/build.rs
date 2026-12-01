//! Handing the keeper over to a new build.
//!
//! The keeper is installed as `harness-edge.exe`, which its logon task
//! runs. A new build is copied beside it as `harness-edge.next.exe`
//! ([`NEXT`]); a running executable can be renamed but not replaced. A new
//! keeper's connection costs an Allow dialog, which the keeper clicks but
//! which may still take Max's focus, so the running keeper hands over only
//! once he has been away a while ([`idle`]): it calls [`hand_over`], which
//! starts the new build in its place, then closes its clients with
//! [`Gone::Replaced`](crate::Gone::Replaced) and exits, letting go of its
//! pipe, which the new build waits for.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use ::windows::Win32::System::SystemInformation::GetTickCount;
use ::windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

/// The name a new build is copied to beside the running one.
pub const NEXT: &str = "harness-edge.next.exe";

/// The name the running build is moved to when a new one takes its place,
/// deleted by the next keeper to start.
const OLD: &str = "harness-edge.old.exe";

/// How long since Max last used his keyboard or mouse, in this session.
pub fn idle() -> Duration {
    let mut last = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: `last` is a valid LASTINPUTINFO with its size set.
    if !unsafe { GetLastInputInfo(&mut last) }.as_bool() {
        return Duration::ZERO;
    }
    // SAFETY: no arguments. Both clocks wrap at the same 49 days.
    let now = unsafe { GetTickCount() };
    Duration::from_millis(u64::from(now.wrapping_sub(last.dwTime)))
}

/// The new build waiting beside the running one, if there is one.
pub fn successor() -> Option<PathBuf> {
    let next = beside(NEXT).ok()?;
    next.exists().then_some(next)
}

/// Puts the waiting build in the running one's place and starts it with
/// `args`. The caller exits once it returns.
pub fn hand_over(args: &[&str]) -> Result<(), String> {
    let current =
        std::env::current_exe().map_err(|e| format!("can't find my own executable: {e}"))?;
    let next = beside(NEXT)?;
    let old = beside(OLD)?;
    let _ = std::fs::remove_file(&old);
    rename(&current, &old)?;
    if let Err(why) = rename(&next, &current) {
        let _ = rename(&old, &current);
        return Err(why);
    }
    Command::new(&current)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|e| format!("starting the new keeper {}: {e}", current.display()))
}

/// Deletes the build the last hand-over replaced, if it has exited.
pub fn tidy() {
    if let Ok(old) = beside(OLD) {
        let _ = std::fs::remove_file(old);
    }
}

fn beside(name: &str) -> Result<PathBuf, String> {
    let current =
        std::env::current_exe().map_err(|e| format!("can't find my own executable: {e}"))?;
    Ok(current.with_file_name(name))
}

fn rename(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::rename(from, to)
        .map_err(|e| format!("moving {} to {}: {e}", from.display(), to.display()))
}
