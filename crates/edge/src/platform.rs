//! What the keeper needs from the machine it runs on: Edge itself (whether
//! it runs, starting it, its Allow prompt, its profiles) and the channel
//! its clients reach it by. [`crate::everyday`] fills them with Max's Edge,
//! reached on Windows itself or from the Linux VM on it, and the stand-in
//! ([`crate::stand_in`]) with chrome-headless-shell.
//! Every call blocks; the keeper gives each its own thread.

use std::io::{self, Read, Write};
use std::net::TcpStream;

use serde_json::Value as Json;

use crate::browser::Browser;

/// What the platform sees of Edge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sighting {
    /// Edge is not running.
    NotRunning,
    /// Edge runs, but wrote no `DevToolsActivePort`: remote debugging is
    /// off.
    SwitchOff,
    /// Edge listens at this browser websocket URL, from its
    /// `DevToolsActivePort`.
    Listening(String),
}

/// One profile of the running Edge, as a client names it in its
/// [`crate::Hello`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    /// What [`crate::Hello::profile`] matches, exactly.
    pub identity: String,
    /// Its directory under `User Data`, such as `Default`.
    pub dir: String,
    /// Its name as Edge shows it, for [`crate::Welcome::Ready`].
    pub name: String,
    /// The `browserContextId` of its tabs, the client's view, as last
    /// learnt. Edge gives a profile a new one each time it reopens it, as
    /// after Max closes the profile's last window and opens it again.
    pub context: String,
}

/// A tab the platform opened for a client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewTab {
    pub target: String,
    /// The `browserContextId` it opened in: its profile's now.
    pub context: String,
}

/// Edge on this machine.
pub trait Platform: Send + Sync + 'static {
    /// Call `seen` with what Edge is now, and again each time that changes.
    /// Returns only if it can no longer watch, saying why; the keeper then
    /// stops, since it could never connect again.
    fn watch(&self, seen: &dyn Fn(Sighting)) -> String;

    /// Start Edge, because a client asked and it is not running. Returns
    /// once it is started or has failed to; [`Platform::watch`] says when
    /// it listens.
    fn start(&self) -> Result<(), String>;

    /// Connect to `host` (`127.0.0.1:64758`) as the machine Edge runs on
    /// knows it.
    fn dial(&self, host: &str) -> io::Result<TcpStream> {
        TcpStream::connect(host)
    }

    /// Answer Edge's "Allow remote debugging?" for the keeper's own
    /// connection, which has just started its handshake and waits on it.
    /// Returns once Allow is clicked or no prompt came; an error says what
    /// it saw instead, for [`crate::Unavailable::AwaitingAllow`].
    fn allow(&self) -> Result<(), String>;

    /// The profiles of the Edge behind `browser`, each with its
    /// `browserContextId`. Called when the keeper connects, and again with
    /// the identities clients named that it did not know, which the
    /// platform makes ready if they are Edge's profiles.
    fn profiles(&self, browser: &Browser, wanted: &[String]) -> Result<Vec<Profile>, String>;

    /// Open a tab at `url` in `profile`, in the background. Edge's
    /// `Target.createTarget` opens tabs only in its last-used profile,
    /// whatever `browserContextId` says, so the platform may need a tab of
    /// its own in the profile to open them from. `profile.context` may be
    /// one Edge has since replaced; the tab opens in the profile's current
    /// one, which the keeper learns from the answer.
    fn open_tab(&self, browser: &Browser, profile: &Profile, url: &str) -> Result<NewTab, String>;

    /// Whether the target Edge describes with `info` (its `TargetInfo`) is
    /// a tab the platform keeps for itself, which no client sees. Called
    /// on the keeper's deciding thread, so it must not wait on Edge.
    fn is_own(&self, info: &Json) -> bool;

    /// Bring forward the window showing the tab titled `title`, which Edge
    /// has just made its window's active tab, so Max sees it. Returns what
    /// it did, for the log. Called off the deciding thread.
    fn raise(&self, title: &str) -> String;

    /// Wait until a new build of the keeper should take this one's place,
    /// start it, and return what it did. The keeper then closes the tabs
    /// the platform kept for itself, closes its clients with
    /// [`crate::Gone::Replaced`], and returns.
    fn hand_over(&self) -> String;
}

/// Where clients reach the keeper.
pub trait Listener: Send + 'static {
    /// Wait for the next client.
    fn accept(&mut self) -> io::Result<Channel>;
}

/// One client's channel. Dropping `write` closes it, so the keeper's
/// reader of `read` sees it end.
pub struct Channel {
    pub read: Box<dyn Read + Send>,
    pub write: Box<dyn Write + Send>,
}
