//! `nice`, meaning what an agent expects of it: this gives way to
//! everyone's work, not only to its own agent's.
//!
//! Each agent's commands have a slice, all of equal weight, so that one
//! running twenty gets no more of the CPU than one running one, and the
//! kernel weighs niceness only within a cgroup. So a wrapper (`nice.sh`),
//! first on the `PATH` of every command, moves to a cgroup named for its
//! call in `harness-nice.slice`, which has a tenth of one agent's weight,
//! and becomes the real `nice`. It makes that cgroup itself: a systemd
//! scope takes hundreds of milliseconds on a busy machine, and commands use
//! `nice` in loops. Whatever can't be done, the real `nice` runs all the
//! same.

use std::ffi::OsString;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;
use std::{env, fs, thread};

const SLICE: &str = "harness-nice.slice";
const WRAPPER: &str = include_str!("nice.sh");

static NICE: OnceLock<Nice> = OnceLock::new();

struct Nice {
    /// The slice's directory in the cgroup filesystem.
    slice: PathBuf,
    /// The `PATH` with the wrapper on it.
    path: OsString,
}

/// Make the slice, and the wrapper in `dir`. It stays the user manager's
/// after this limb has gone.
pub fn open(dir: &Path) {
    if NICE.get().is_some() || !harness_limb::scope::user_manager() {
        return;
    }
    match make(dir) {
        Ok(nice) => drop(NICE.set(nice)),
        Err(e) => errln!("agents' `nice` gives way only to their own work: {e}"),
    }
}

fn make(dir: &Path) -> io::Result<Nice> {
    systemctl(&["set-property", "--runtime", SLICE, "CPUWeight=10"])?;
    systemctl(&["start", SLICE])?;
    let cgroup = systemctl(&["show", SLICE, "--property=ControlGroup", "--value"])?;
    let slice = Path::new("/sys/fs/cgroup").join(cgroup.trim().trim_start_matches('/'));

    let path = env::var_os("PATH").unwrap_or_default();
    // Not the wrapper of a limb that this one runs under.
    let real = env::split_paths(&path)
        .map(|dir| dir.join("nice"))
        .find(|nice| fs::read(nice).is_ok_and(|is| !is.starts_with(b"#!")))
        .and_then(|nice| nice.into_os_string().into_string().ok())
        .filter(|nice| !nice.contains('\''))
        .ok_or_else(|| io::Error::other("no `nice` on the PATH"))?;
    fs::create_dir_all(dir)?;
    let wrapper = dir.join("nice");
    let written = dir.join("nice.new");
    fs::write(&written, WRAPPER.replace("@nice@", &real))?;
    fs::set_permissions(&written, fs::Permissions::from_mode(0o755))?;
    fs::rename(&written, &wrapper)?;
    let path = env::join_paths(
        [dir.to_path_buf()]
            .into_iter()
            .chain(env::split_paths(&path)),
    )
    .map_err(io::Error::other)?;
    Ok(Nice { slice, path })
}

fn systemctl(ask: &[&str]) -> io::Result<String> {
    let out = Command::new("systemctl").arg("--user").args(ask).output()?;
    match out.status.success() {
        true => Ok(String::from_utf8_lossy(&out.stdout).into_owned()),
        false => Err(io::Error::other(format!(
            "systemctl {}: {}",
            ask.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ))),
    }
}

/// The `PATH` a command finds the wrapper on, if there is one.
pub fn path() -> Option<&'static OsString> {
    NICE.get().map(|nice| &nice.path)
}

/// Kill what the call of the scope `unit` left running niced, as
/// [`harness_limb::scope::kill`] does what it left in the scope.
pub fn kill(unit: &str) {
    let Some(nice) = NICE.get() else { return };
    let cgroup = nice.slice.join(unit);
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
