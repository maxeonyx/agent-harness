//! Whether `gh` waits on this machine's keyring: it keeps its login there,
//! and the keyring is locked, as it is after each boot until Max types its
//! password. `gh` then hangs, saying nothing. On a machine whose `gh` keeps
//! its login in a file, a keyring nobody unlocks holds nothing up.

use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use harness_limb::lock;

/// How often it is asked: a fault is said within this of its cause.
const ASK: Duration = Duration::from_secs(20);

/// The keyring, as last asked.
#[derive(Default)]
pub struct Keyring {
    asked: Mutex<Option<(Instant, bool)>>,
}

impl Keyring {
    /// What an agent and Max are told while it is locked. Its first
    /// sentence stands alone on Max's page.
    pub fn fault(&self) -> Option<String> {
        let mut asked = lock(&self.asked);
        let locked = match *asked {
            Some((at, locked)) if at.elapsed() < ASK => locked,
            _ => {
                let locked = in_keyring() && locked();
                *asked = Some((Instant::now(), locked));
                locked
            }
        };
        locked.then(|| {
            "Keyring locked: type its password. Max does this once after this machine starts, in the \
             keyring's own window on his desktop, and nobody else can. Until then `gh`, and any other \
             program that keeps a password there, hangs: do what needs none of them, without \
             trying them again and again."
                .to_owned()
        })
    }
}

/// Whether `gh` keeps its login in the keyring: its file names an account
/// and holds no token.
fn in_keyring() -> bool {
    let Some(home) = std::env::var_os("HOME") else {
        return false;
    };
    std::fs::read_to_string(Path::new(&home).join(".config/gh/hosts.yml"))
        .is_ok_and(|hosts| hosts.contains("user:") && !hosts.contains("oauth_token:"))
}

/// Whether the default keyring says it is locked. Asking never starts a
/// keyring nor opens its window: one that isn't running, or a machine with
/// none, is not locked, as nothing waits on it.
///
/// It asks for all the keyring's properties, never one: gnome-keyring
/// aborts, and so locks itself, on a question about one property whose
/// asker is killed before it is free to answer, and limbs are killed.
fn locked() -> bool {
    Command::new("busctl")
        .args(["--user", "--auto-start=no", "--timeout=5", "call"])
        .args([
            "org.freedesktop.secrets",
            "/org/freedesktop/secrets/aliases/default",
            "org.freedesktop.DBus.Properties",
            "GetAll",
            "s",
            "org.freedesktop.Secret.Collection",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .is_ok_and(|said| String::from_utf8_lossy(&said.stdout).contains(r#""Locked" b true"#))
}
