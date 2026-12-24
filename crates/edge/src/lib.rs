//! The Edge keeper: the one process that holds the harness's connection to
//! Max's own Edge on his Windows desktop, and shares it with the browser
//! tool sets of every brain, one profile each.
//!
//! **Concept.** Max (1 Dec): "for many tasks, my browser is the source of
//! authentication, the source of truth, the source of productivity. So
//! agents need to control my browser". And: "It should ask for a tab. It
//! should get a tab. It should be logged in. It should just do it." Edge
//! lets a process drive his everyday browser once he ticks remote debugging
//! in `edge://inspect/#remote-debugging`, a switch that survives restarts,
//! but asks "Allow remote debugging?" for every new connection. So the
//! keeper makes one connection each time Edge starts, as soon as Edge
//! writes its `DevToolsActivePort`, and keeps it: "maintain a long-lived
//! connection to remote debugging to each browser instance. And multiplex
//! that so that many different agents can use the same remote debugging
//! connection." It clicks Allow itself, through UI Automation ("Harness
//! should support clicking that prompt via some kind of Windows side C# UI
//! use thing, if possible"), and only while its own connection waits for
//! the answer: it never approves anyone else's. When a client asks and Edge
//! is not running, it starts Edge ("I don't mind if it's restarted"); it
//! never starts Edge on its own.
//!
//! **Why it is not a limb.** A limb is one per brain, machine and user, and
//! is replaced at every deploy. The approved connection costs Max a prompt
//! each time it is made, so it must outlive harness builds and serve every
//! brain, the home brain and a test brain alike. The keeper is one per
//! user, changes rarely, and knows nothing of tasks, calls or
//! records. A browser tool set on any limb is its client: it runs
//! `harness-edge connect` on the PC, over `ssh` if that is another machine,
//! which relays the keeper's channel over its stdin and stdout, so agents
//! never see a port, a forward or a prompt.
//! A full limb on Windows, with a shell and files there, is a separate thing
//! the browser does not need.
//!
//! **A view of one profile.** Each client works in one Edge profile, named
//! in its [`Hello`] by whose it is: Max's or Kibra's ([`local_state`]). It sees
//! only that profile's tabs, Max's own open tabs among them, so an agent
//! working as Kibra never sees Max's Gmail; the tabs it opens are in that
//! profile, logged in as its owner, in the background of that profile's
//! window, never taking focus from what Max is doing.
//!
//! **Host tabs.** Edge's `Target.createTarget` opens tabs only in its
//! last-used profile, the one whose window Max was in last. For a profile
//! that isn't, the keeper keeps a host tab of its own in a minimised window
//! of that profile, which no client sees, and opens the client's tabs from
//! it ([`platform::Platform::open_tab`]).
//!
//! **What it never does.** Close or crash Edge, close a tab its client did
//! not open, or let one client see another profile. The browser-level
//! methods a client may send are [`BROWSER_METHODS`], each limited to the
//! client's view; any other is answered with a CDP error saying why.
//! Commands on a session the client attached to one of its view's tabs go
//! through as they are, except those that reach beyond the tab: `Target`
//! and `Browser` methods but `Target.setAutoAttach` and
//! `Target.detachFromTarget`, which Edge lets a tab's session use on every
//! profile and the whole browser, and `Page.close` and `Page.crash`.
//!
//! **What it costs.** Any process running as Max on the PC can use the
//! keeper's pipe without being asked: for his user, the keeper undoes what
//! the prompt is for. Agents with a shell on the VM can already reach the
//! PC as an administrator over SSH, so it gives them nothing new. If Edge
//! closes this path, the fallback is an extension in each profile speaking
//! the same protocol to its clients, so no client changes.
//!
//! **Protocol.** Frames are JSON, each ended by [`FRAME_END`], as on
//! Chromium's `--remote-debugging-pipe`, both on the pipe ([`pipe`]) and on
//! `connect`'s stdio. The client's first frame is a [`Hello`] and the
//! keeper's is a [`Welcome`]. After a [`Welcome::Ready`] both sides speak
//! CDP with flattened sessions: command ids are the client's own, and the
//! keeper sends each client only the events of its view and its own
//! sessions. Before it closes a client's channel, the keeper sends the
//! event [`CLOSING`] with a [`Closing`] saying why.
//!
//! **In code.** [`keeper::keep`] is the keeper, over the seams in
//! [`platform`]: Edge on the machine and the channel clients reach it by.
//! [`browser`] is its one connection to Edge. [`everyday`] is Max's Edge,
//! reached from a [`everyday::Desktop`]: Windows itself (`windows`, with a
//! named pipe), or the Linux VM on it (`wsl`, with a Unix socket), where
//! nothing of ours may run on Windows and Max clicks Allow himself. To try
//! the keeper, `stand_in` is any headless browser with a browser context
//! per profile (`demos/edge-keeper`).
//!
//! ```mermaid
//! ---
//! title: "How agents reach Max's own Edge"
//! ---
//! flowchart LR
//!   C1["An agent's browser:max<br/>on any brain's limb"] -->|"harness-edge connect"| K
//!   C2["An agent's browser:kibra<br/>on any brain's limb"] -->|"harness-edge connect"| K
//!   K["The Edge keeper, on Max's PC<br/>Shows each only its own profile's tabs"] -->|"One connection,<br/>allowed once each time Edge starts"| E["Max's Edge"]
//! ```

use std::time::Duration;

pub mod browser;
pub mod everyday;
pub mod frame;
pub mod keeper;
pub mod local_state;
pub mod platform;
#[cfg(unix)]
pub mod socket;
#[cfg(unix)]
pub mod stand_in;
#[cfg(windows)]
pub mod windows;
#[cfg(unix)]
pub mod wsl;

use serde::{Deserialize, Serialize};

/// Ends each frame, as on Chromium's `--remote-debugging-pipe`.
pub const FRAME_END: u8 = 0;

/// The named pipe the keeper of Windows user `user` listens on, readable
/// and writable by that user alone.
pub fn pipe(user: &str) -> String {
    format!(r"\\.\pipe\harness-edge-{user}")
}

/// How long a [`Hello`] may wait for the keeper's connection (Edge
/// starting, Allow being clicked) before the keeper answers it with
/// [`Welcome::Unavailable`].
pub const PATIENCE: Duration = Duration::from_secs(20);

/// How long the keeper keeps the tabs a client opened after its channel
/// closes. A client that says [`Hello`] again under the same name within it
/// gets them back, so a limb restart loses no tabs; after it they are
/// closed, unless released ([`RELEASE`]).
pub const RECLAIM: Duration = Duration::from_secs(10 * 60);

/// A client's first frame: who it is and which profile it works in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    /// Who is asking, the same across its restarts: the brain, the limb
    /// and the tool set, such as `home/HOST/browser:max`. What the
    /// keeper's log names, and what [`RECLAIM`] matches.
    pub client: String,
    /// Whose Edge profile: its signed-in account, or its name if none is
    /// signed in ([`local_state::Profile::identity`]), such as
    /// `maxeonyx@gmail.com` (Max's) or `Kibra`. Never its directory, which
    /// says nothing about whose it is.
    pub profile: String,
}

/// The keeper's first frame: whether the client can start.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Welcome {
    /// Connected: CDP from here on. `product` is Edge's, as
    /// `Browser.getVersion` says it; `profile` is the profile's name as
    /// Edge shows it.
    Ready { product: String, profile: String },
    /// Not connected, for a reason the client's tool says to the agent in
    /// band, in these words, and then closes.
    Unavailable(Unavailable),
}

/// Why the keeper has no connection to offer. Each names what would fix it,
/// so the agent can tell Max exactly what is needed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unavailable {
    /// Remote debugging is off in `edge://inspect/#remote-debugging`: Edge
    /// wrote no `DevToolsActivePort`. Only Max turns it on; the keeper never
    /// does.
    SwitchOff,
    /// Edge is asking whether to allow the keeper's connection, and the
    /// keeper could not click Allow: `why` says what it saw (the session is
    /// locked, no dialog found, the dialog looks different). The connection
    /// keeps waiting, so Max's own click on Allow is not wasted.
    AwaitingAllow { why: String },
    /// Edge is not running and did not start: `why` says what happened.
    NoEdge { why: String },
    /// No one profile of Edge's has that identity; `known` lists those it
    /// has ([`local_state::Profile::describe`]), so a wrong config is loud
    /// rather than acting as someone else.
    NoProfile { known: Vec<String> },
}

/// The event method the keeper sends, with a [`Closing`] as its params,
/// just before it closes a client's channel.
pub const CLOSING: &str = "Harness.closing";

/// Why the keeper is closing a client's channel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Closing {
    pub why: Gone,
}

/// What ended a client's channel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Gone {
    /// Edge closed or restarted: every tab of the old Edge is gone, and the
    /// client's tools say so to the agents that held them. The keeper
    /// connects again when Edge next starts.
    EdgeClosed,
    /// A new keeper build took over. Saying [`Hello`] again reaches it. The
    /// tabs the client opened stay open, but the new build does not know
    /// they were the client's, so they are Max's from then on, as if
    /// released ([`RELEASE`]).
    Replaced,
}

/// The keeper's own method: the client gives up a tab it opened, which
/// becomes one of Max's. Sent when an agent passes a tab to Max, so the
/// keeper never closes it.
pub const RELEASE: &str = "Harness.release";

/// The methods a client may send with no session, each limited to its view:
/// the tabs of its profile, Max's included, and only those. Any other
/// method with no session is refused with a CDP error naming it, so no bug
/// in a client can close or crash Max's Edge. It guards Max's Edge from the
/// harness's own code, not agents from their tools: no agent sends CDP, and
/// a browser tool that needs another method gets it added here.
///
/// - `Browser.getVersion`: as it is.
/// - `Target.setDiscoverTargets`, `Target.getTargets`: its view only, and
///   only its view's events.
/// - `Target.createTarget`: a tab at the client's `url`, in its profile,
///   in the background; any other parameter is ignored.
/// - `Target.attachToTarget`, `Target.detachFromTarget`: its view's tabs,
///   flattened.
/// - `Target.activateTarget`: its view's tabs. Brings a tab to the front,
///   so the browser tool sets send it only when Max asks to see one.
/// - `Target.closeTarget`: the tabs this client opened and has not
///   released. Never one of Max's.
pub const BROWSER_METHODS: &[&str] = &[
    "Browser.getVersion",
    "Target.setDiscoverTargets",
    "Target.getTargets",
    "Target.createTarget",
    "Target.attachToTarget",
    "Target.detachFromTarget",
    "Target.activateTarget",
    "Target.closeTarget",
    RELEASE,
];
