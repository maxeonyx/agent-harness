//! The desktop from the Linux VM (WSL) on Max's Windows PC, where nothing
//! of ours may run on Windows itself.
//!
//! - **Files.** Edge's `User Data` is under `/mnt/c`. Edge holds `lockfile`
//!   there while it runs and deletes it as it exits, and says in
//!   `Local State` whether its remote debugging switch is on, so looking at
//!   it asks Windows and Edge nothing.
//! - **Reaching it.** The VM is on a network of its own, so Windows'
//!   127.0.0.1, where Edge listens, is not the VM's. `ssh.exe` with the
//!   entry [`TUNNEL`] of Max's Windows ssh config connects to the VM and
//!   gives it a SOCKS proxy at [`PROXY`] whose connections leave from
//!   Windows. It is started by the first client's connection, stays up, and
//!   is started at most once each [`TUNNEL_AGAIN`], since many starts look
//!   like an attack to the PC's security software.
//! - **Not here.** Nothing in the VM can click Edge's Allow prompt or bring
//!   a window past the one Max is in, so he does both.

use std::io::{self, Read, Write};
use std::net::{SocketAddrV4, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value as Json;

use crate::everyday::{Desktop, LAUNCH_URL};

/// How often the keeper looks at Edge's files.
const LOOK_EVERY: Duration = Duration::from_secs(2);

/// The `Host` of Max's Windows ssh config that makes [`PROXY`].
const TUNNEL: &str = "wsl-edge";

/// Where the VM's end of [`TUNNEL`] listens, its `RemoteForward`.
const PROXY: &str = "127.0.0.1:9228";

/// How long [`TUNNEL`] has to come up.
const TUNNEL_UP: Duration = Duration::from_secs(10);

/// The least time between two starts of [`TUNNEL`].
const TUNNEL_AGAIN: Duration = Duration::from_secs(60);

const SSH: &str = "/mnt/c/Windows/System32/OpenSSH/ssh.exe";
const EDGE: &str = "/mnt/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe";
const USERS: &str = "/mnt/c/Users";
const USER_DATA: &str = "AppData/Local/Microsoft/Edge/User Data";

pub struct Wsl {
    user_data: PathBuf,
    /// Whether `user_data` is Max's, not one named to try the keeper on.
    everyday: bool,
    /// When the tunnel was last started, and its process.
    tunnel: Mutex<Option<(Instant, Child)>>,
}

impl Wsl {
    /// Whether this Linux is such a VM.
    pub fn here() -> bool {
        Path::new(SSH).exists() && Path::new(EDGE).exists()
    }

    /// The Edge whose data is `user_data`, or Max's. Only his is ever
    /// started.
    pub fn new(user_data: Option<PathBuf>) -> Result<Wsl, String> {
        Ok(Wsl {
            everyday: user_data.is_none(),
            user_data: match user_data {
                Some(dir) => dir,
                None => everyday_data()?,
            },
            tunnel: Mutex::default(),
        })
    }

    /// Connect to [`PROXY`], starting [`TUNNEL`] if it is not up.
    fn proxy(&self) -> Result<TcpStream, String> {
        if let Ok(stream) = TcpStream::connect(PROXY) {
            return Ok(stream);
        }
        let mut tunnel = self.tunnel.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((started, child)) = tunnel.as_mut() {
            let since = started.elapsed();
            if since < TUNNEL_AGAIN {
                return Err(format!(
                    "`ssh.exe {TUNNEL}` is not up, and was started {}s ago: it is started \
                     again at most every {}s",
                    since.as_secs(),
                    TUNNEL_AGAIN.as_secs()
                ));
            }
            let _ = child.kill();
            let _ = child.wait();
        }
        eprintln!("starting `ssh.exe {TUNNEL}`");
        // What it says goes to the keeper's own log.
        let child = Command::new(SSH)
            .arg(TUNNEL)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .spawn()
            .map_err(|e| format!("{SSH}: {e}"))?;
        let started = Instant::now();
        let (_, child) = tunnel.insert((started, child));
        loop {
            if let Ok(stream) = TcpStream::connect(PROXY) {
                return Ok(stream);
            }
            if let Ok(Some(status)) = child.try_wait() {
                return Err(format!(
                    "`ssh.exe {TUNNEL}` ended ({status}): is the `Host {TUNNEL}` entry in the \
                     Windows ssh config, and does this VM's sshd run?"
                ));
            }
            if started.elapsed() > TUNNEL_UP {
                return Err(format!(
                    "`ssh.exe {TUNNEL}` gave no proxy at {PROXY} within {}s",
                    TUNNEL_UP.as_secs()
                ));
            }
            thread::sleep(Duration::from_millis(100));
        }
    }

    /// When Edge last wrote `name` in its data.
    fn written(&self, name: &str) -> Option<std::time::SystemTime> {
        std::fs::metadata(self.user_data.join(name))
            .and_then(|m| m.modified())
            .ok()
    }

    /// Whether Edge's `Local State` says its remote debugging switch is
    /// off.
    fn switched_off(&self) -> bool {
        std::fs::read(self.user_data.join("Local State"))
            .ok()
            .and_then(|text| serde_json::from_slice::<Json>(&text).ok())
            .is_some_and(|state| state["devtools"]["remote_debugging"]["user-enabled"] == false)
    }
}

/// The `User Data` of the one Windows user with an Edge this VM can read.
fn everyday_data() -> Result<PathBuf, String> {
    let users = std::fs::read_dir(USERS).map_err(|e| format!("{USERS}: {e}"))?;
    let mut found: Vec<PathBuf> = users
        .flatten()
        .map(|user| user.path().join(USER_DATA))
        .filter(|data| std::fs::File::open(data.join("Local State")).is_ok())
        .collect();
    match (found.pop(), found.is_empty()) {
        (Some(one), true) => Ok(one),
        (None, _) => Err(format!(
            "no user in {USERS} has an Edge ({USER_DATA}) I can read"
        )),
        (Some(_), false) => Err(format!(
            "several users in {USERS} have an Edge I can read: name one with --user-data"
        )),
    }
}

impl Desktop for Wsl {
    fn user_data(&self) -> &Path {
        &self.user_data
    }

    fn running(&self) -> bool {
        self.written("lockfile").is_some()
    }

    /// Edge wrote the port since it started, and has not said since that
    /// the switch is off.
    fn listening(&self, _: &str) -> bool {
        let port = self.written("DevToolsActivePort");
        port >= self.written("lockfile")
            && (port > self.written("Local State") || !self.switched_off())
    }

    fn watch(&self, look: &dyn Fn()) -> String {
        loop {
            look();
            thread::sleep(LOOK_EVERY);
        }
    }

    fn launch(&self, window_in: Option<&str>) -> Result<(), String> {
        if !self.everyday {
            return Err("only Max's own Edge is started, not one named by --user-data".into());
        }
        let mut edge = Command::new(EDGE);
        if let Some(dir) = window_in {
            edge.args([&format!("--profile-directory={dir}"), LAUNCH_URL]);
        }
        let mut child = edge
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("starting {EDGE}: {e}"))?;
        thread::spawn(move || child.wait());
        Ok(())
    }

    /// Through [`PROXY`], by SOCKS 4: a request naming the address, and an
    /// answer whose second byte is 90 once it is connected.
    fn dial(&self, host: &str) -> io::Result<TcpStream> {
        let at: SocketAddrV4 = host.parse().map_err(io::Error::other)?;
        let mut stream = self.proxy().map_err(io::Error::other)?;
        let mut request = vec![4, 1];
        request.extend(at.port().to_be_bytes());
        request.extend(at.ip().octets());
        request.push(0);
        stream.write_all(&request)?;
        let mut answer = [0; 8];
        stream.read_exact(&mut answer)?;
        if answer[1] != 90 {
            return Err(io::Error::new(
                io::ErrorKind::ConnectionRefused,
                format!("nothing on Windows answers at {host}"),
            ));
        }
        Ok(stream)
    }

    fn allow(&self) -> Result<(), String> {
        Err(
            "Max has to click Allow in Edge himself, once each time Edge has started: the \
             keeper runs in the Linux VM and can't"
                .into(),
        )
    }

    fn raise(&self, title: &str) -> String {
        format!("{title:?} is its window's active tab; the VM can't bring the window forward")
    }

    fn hand_over(&self) -> String {
        // A new build runs once nothing runs this one: the PC restarted.
        loop {
            thread::park();
        }
    }
}
