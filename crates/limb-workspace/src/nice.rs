//! `nice`, meaning what an agent expects of it: this gives way to
//! everyone's work, not only to its own agent's.
//!
//! Each agent's commands have a slice, all of equal weight, so that one
//! running twenty gets no more of the CPU than one running one, and the
//! kernel weighs niceness only within a cgroup. So a wrapper (`nice.sh`),
//! first on the `PATH` of every command, moves to a cgroup for its call in
//! `harness.slice/harness-nice`, which has a tenth of one agent's weight,
//! and becomes the real `nice`. It makes those cgroups itself: a systemd
//! scope takes hundreds of milliseconds on a busy machine, and commands use
//! `nice` in loops. Whatever can't be done, the real `nice` runs all the
//! same.

use std::ffi::OsString;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;
use std::{env, fs, thread};

use harness_limb::scope;

const WRAPPER: &str = include_str!("nice.sh");

/// The `PATH` with the wrapper on it.
static PATH: OnceLock<OsString> = OnceLock::new();

/// Put the wrapper in `dir`, for the commands started from here on.
pub fn open(dir: &Path) {
    if PATH.get().is_some() {
        return;
    }
    match write(dir) {
        Ok(path) => drop(PATH.set(path)),
        Err(e) => errln!("agents' `nice` gives way only to their own work: {e}"),
    }
}

fn write(dir: &Path) -> io::Result<OsString> {
    let path = env::var_os("PATH").unwrap_or_default();
    // Not the wrapper of a limb that this one runs under.
    let real = env::split_paths(&path)
        .map(|dir| dir.join("nice"))
        .find(|nice| fs::read(nice).is_ok_and(|is| !is.starts_with(b"#!")))
        .and_then(|nice| nice.into_os_string().into_string().ok())
        .filter(|nice| !nice.contains('\''))
        .ok_or_else(|| io::Error::other("no `nice` on the PATH"))?;
    fs::create_dir_all(dir)?;
    let written = dir.join("nice.new");
    fs::write(&written, WRAPPER.replace("@nice@", &real))?;
    fs::set_permissions(&written, fs::Permissions::from_mode(0o755))?;
    fs::rename(&written, dir.join("nice"))?;
    env::join_paths(
        [dir.to_path_buf()]
            .into_iter()
            .chain(env::split_paths(&path)),
    )
    .map_err(io::Error::other)
}

/// The `PATH` a command finds the wrapper on, if there is one.
pub fn path() -> Option<&'static OsString> {
    PATH.get()
}

/// Kill what the call of the scope `unit` left running niced, as
/// [`scope::kill`] does what it left in the scope.
pub fn kill(unit: &str) {
    let Some(units) = scope::units() else { return };
    let cgroup = units.join("harness.slice/harness-nice").join(unit);
    // It can be removed once nothing runs in it, which the killed take a
    // moment to reach.
    for _ in 0..50 {
        match fs::remove_dir(&cgroup) {
            Err(e) if e.kind() == io::ErrorKind::ResourceBusy => {}
            _ => return,
        }
        let _ = fs::write(cgroup.join("cgroup.kill"), "1");
        thread::sleep(Duration::from_millis(5));
    }
}
