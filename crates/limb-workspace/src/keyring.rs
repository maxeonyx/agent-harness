//! Whether this machine's keyring is locked, as it is after each boot until
//! Max types its password. `gh`, and any program that keeps a password
//! there, waits for that, saying nothing.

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
                let locked = locked();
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

/// Whether the default keyring says it is locked. Asking never starts a
/// keyring nor opens its window: one that isn't running, or a machine with
/// none, is not locked, as nothing waits on it.
fn locked() -> bool {
    Command::new("busctl")
        .args(["--user", "--auto-start=no", "--timeout=5", "get-property"])
        .args([
            "org.freedesktop.secrets",
            "/org/freedesktop/secrets/aliases/default",
            "org.freedesktop.Secret.Collection",
            "Locked",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .is_ok_and(|said| said.stdout.starts_with(b"b true"))
}
