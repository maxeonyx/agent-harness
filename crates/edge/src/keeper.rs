//! The keeper itself: one thread that owns every decision, fed by threads
//! that only move bytes (Edge's connection, each client's channel, the
//! platform's watcher). Everything a connection to Edge holds (its tabs,
//! clients, sessions and the tabs each client opened) lives in a [`Link`],
//! so when Edge closes all of it goes at once.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Instant;

use serde_json::{Value as Json, json};

use crate::browser::{Browser, Reader};
use crate::platform::{Channel, Listener, NewTab, Platform, Profile, Sighting};
use crate::{
    BROWSER_METHODS, CLOSING, Closing, FRAME_END, Gone, Hello, PATIENCE, RECLAIM, RELEASE,
    Unavailable, Welcome,
};

/// One client channel, numbered as it is accepted.
type Conn = u64;

enum Msg {
    Seen(Sighting),
    /// A new build has been started to take the keeper's place.
    HandedOver(String),
    Started(Result<(), String>),
    Linked {
        r#gen: u64,
        browser: Arc<Browser>,
    },
    Ready {
        r#gen: u64,
        product: String,
        profiles: Vec<Profile>,
    },
    Failed {
        r#gen: u64,
        why: String,
    },
    Relisted {
        r#gen: u64,
        profiles: Result<Vec<Profile>, String>,
    },
    AwaitingAllow {
        r#gen: u64,
        why: String,
    },
    Up {
        r#gen: u64,
        frame: Json,
    },
    Unlinked {
        r#gen: u64,
    },
    Hello {
        conn: Conn,
        hello: Hello,
        out: Sender<Json>,
    },
    Frame {
        conn: Conn,
        frame: Json,
    },
    Left {
        conn: Conn,
    },
    /// The platform opened a tab for a client, or failed to.
    Opened {
        r#gen: u64,
        conn: Conn,
        name: String,
        identity: String,
        id: Json,
        opened: Result<NewTab, String>,
    },
}

/// Run the keeper: serve every client `listener` accepts, through the Edge
/// `platform` watches. Returns only if watching or listening fails.
pub fn keep(platform: Arc<dyn Platform>, listener: impl Listener) -> String {
    let (tx, rx) = mpsc::channel();
    let watcher = {
        let (platform, tx) = (platform.clone(), tx.clone());
        move || {
            let why = platform.watch(&|seen| {
                let _ = tx.send(Msg::Seen(seen));
            });
            format!("the keeper can no longer watch Edge: {why}")
        }
    };
    let (stop_tx, stop) = mpsc::channel();
    let stopped = stop_tx.clone();
    thread::spawn(move || {
        let _ = stopped.send(watcher());
    });
    let accepting = tx.clone();
    thread::spawn(move || {
        let _ = stop_tx.send(accept(listener, accepting));
    });
    {
        let (platform, tx) = (platform.clone(), tx.clone());
        thread::spawn(move || {
            let _ = tx.send(Msg::HandedOver(platform.hand_over()));
        });
    }
    let keeper = Keeper {
        platform,
        tx,
        next_gen: 0,
        sighting: None,
        edge: Edge::Down,
        waiting: Vec::new(),
        started: None,
        trouble: None,
    };
    keeper.run(rx, stop)
}

fn accept(mut listener: impl Listener, tx: Sender<Msg>) -> String {
    for conn in 1.. {
        let Channel { read, mut write } = match listener.accept() {
            Ok(channel) => channel,
            Err(e) => return format!("the keeper can no longer accept clients: {e}"),
        };
        let (out, frames) = mpsc::channel::<Json>();
        thread::spawn(move || {
            for frame in frames {
                let mut bytes = frame.to_string().into_bytes();
                bytes.push(FRAME_END);
                if write
                    .write_all(&bytes)
                    .and_then(|()| write.flush())
                    .is_err()
                {
                    break;
                }
            }
        });
        let tx = tx.clone();
        thread::spawn(move || {
            let mut read = BufReader::new(read);
            let mut out = Some(out);
            let mut frame = Vec::new();
            loop {
                frame.clear();
                match read.read_until(FRAME_END, &mut frame) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
                if frame.last() == Some(&FRAME_END) {
                    frame.pop();
                }
                let msg = match out.take() {
                    Some(out) => match serde_json::from_slice::<Hello>(&frame) {
                        Ok(hello) => Msg::Hello { conn, hello, out },
                        Err(e) => {
                            eprintln!(
                                "client {conn}: its first frame is not a Hello ({e}): {}",
                                String::from_utf8_lossy(&frame)
                            );
                            return;
                        }
                    },
                    None => match serde_json::from_slice(&frame) {
                        Ok(frame) => Msg::Frame { conn, frame },
                        Err(e) => {
                            eprintln!(
                                "client {conn}: sent a frame that is not JSON ({e}); closing it"
                            );
                            break;
                        }
                    },
                };
                if tx.send(msg).is_err() {
                    return;
                }
            }
            let _ = tx.send(Msg::Left { conn });
        });
    }
    "the keeper ran out of client numbers".into()
}

struct Keeper {
    platform: Arc<dyn Platform>,
    tx: Sender<Msg>,
    next_gen: u64,
    sighting: Option<Sighting>,
    edge: Edge,
    /// Clients that said Hello and wait for a connection to Edge.
    waiting: Vec<Waiting>,
    /// When the keeper last asked the platform to start Edge, until Edge
    /// listens: a fresh Edge runs before it writes its port file.
    started: Option<Instant>,
    /// Why Edge last failed to start or to take the keeper's connection.
    trouble: Option<String>,
}

enum Edge {
    Down,
    Connecting {
        r#gen: u64,
        awaiting: Option<String>,
    },
    Linked(Box<Link>),
}

struct Waiting {
    conn: Conn,
    hello: Hello,
    out: Sender<Json>,
    until: Instant,
    /// Whether Edge's profiles were listed again since it said Hello, so a
    /// profile it names that is still unknown does not exist.
    relisted: bool,
}

/// One connection to one run of Edge, and everything that lasts as long.
struct Link {
    r#gen: u64,
    browser: Arc<Browser>,
    /// For the tabs the platform opens ([`Platform::open_tab`]).
    platform: Arc<dyn Platform>,
    tx: Sender<Msg>,
    ready: Option<Ready>,
    /// Whether Edge's profiles are being listed again.
    relisting: bool,
    /// Every target Edge has, by id: its `TargetInfo`.
    targets: HashMap<String, Json>,
    clients: HashMap<Conn, Client>,
    /// Commands passed on to Edge and not yet answered, by Edge's id.
    routes: HashMap<u64, Route>,
    /// Which client each session belongs to.
    sessions: HashMap<String, Conn>,
    /// Every tab opened for a client, released or not.
    opened: HashSet<String>,
    /// The tabs clients opened and have not released, with the name of
    /// the client that opened each.
    owned: HashMap<String, String>,
    /// When the tabs of each client name whose channel closed are closed.
    reclaim: HashMap<String, Instant>,
}

struct Ready {
    product: String,
    /// Each with its context as last learnt, which every client of the
    /// profile works in.
    profiles: Vec<Profile>,
}

#[derive(Clone)]
struct Client {
    name: String,
    /// Its profile's [`Profile::identity`], in [`Ready::profiles`].
    identity: String,
    out: Sender<Json>,
    discover: bool,
}

struct Route {
    conn: Conn,
    id: Json,
    then: Then,
}

/// What a command's answer changes besides reaching its client.
#[derive(PartialEq)]
enum Then {
    Nothing,
    Attached(String),
    /// The tab is its window's active tab: the platform raises the window.
    Activated(String),
}

impl Keeper {
    fn run(mut self, rx: Receiver<Msg>, stop: Receiver<String>) -> String {
        loop {
            if let Ok(why) = stop.try_recv() {
                return why;
            }
            let next = self.next_deadline();
            let msg = match next {
                Some(at) => rx.recv_timeout(at.saturating_duration_since(Instant::now())),
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match msg {
                Ok(Msg::HandedOver(why)) => {
                    // The next build can't know them as the platform's.
                    if let Edge::Linked(link) = &self.edge {
                        link.close_own();
                    }
                    self.close_all(Gone::Replaced);
                    return why;
                }
                Ok(msg) => self.handle(msg),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return "the keeper's inbox closed".into(),
            }
            self.expire(Instant::now());
        }
    }

    fn next_deadline(&self) -> Option<Instant> {
        let waiting = self.waiting.iter().map(|w| w.until);
        let reclaim = match &self.edge {
            Edge::Linked(link) => link.reclaim.values().copied().min(),
            _ => None,
        };
        waiting.chain(reclaim).min()
    }

    fn handle(&mut self, msg: Msg) {
        match msg {
            // `run` ends the keeper on it.
            Msg::HandedOver(_) => {}
            Msg::Seen(seen) => self.seen(seen),
            Msg::Started(Ok(())) => eprintln!("Edge started"),
            Msg::Started(Err(why)) => {
                eprintln!("Edge did not start: {why}");
                self.started = None;
                self.trouble = Some(why);
                self.answer_all_unavailable();
            }
            Msg::Linked { r#gen, browser } => {
                if self.current(r#gen) {
                    eprintln!("connected to Edge");
                    self.edge = Edge::Linked(Box::new(Link::new(
                        r#gen,
                        browser,
                        self.platform.clone(),
                        self.tx.clone(),
                    )));
                }
            }
            Msg::Ready {
                r#gen,
                product,
                profiles,
            } => {
                if let Edge::Linked(link) = &mut self.edge
                    && link.r#gen == r#gen
                {
                    let known: Vec<_> = profiles.iter().map(known).collect();
                    eprintln!("{product} ready, with profiles {}", known.join(", "));
                    self.trouble = None;
                    link.ready = Some(Ready { product, profiles });
                    self.serve_waiting();
                }
            }
            Msg::Failed { r#gen, why } => {
                if self.current(r#gen) {
                    eprintln!("{why}");
                    self.unlink(Some(why));
                    self.answer_all_unavailable();
                }
            }
            Msg::Relisted { r#gen, profiles } => {
                if let Edge::Linked(link) = &mut self.edge
                    && link.r#gen == r#gen
                {
                    link.relisting = false;
                    match (profiles, &mut link.ready) {
                        (Ok(profiles), Some(ready)) => ready.profiles = profiles,
                        (Ok(_), None) => {}
                        (Err(e), _) => eprintln!("could not list Edge's profiles again: {e}"),
                    }
                    for waiting in &mut self.waiting {
                        waiting.relisted = true;
                    }
                    self.serve_waiting();
                }
            }
            Msg::AwaitingAllow { r#gen, why } => {
                if let Edge::Connecting { r#gen: g, awaiting } = &mut self.edge
                    && *g == r#gen
                {
                    eprintln!("Edge's Allow prompt: {why}");
                    *awaiting = Some(why);
                }
            }
            Msg::Up { r#gen, frame } => {
                if let Edge::Linked(link) = &mut self.edge
                    && link.r#gen == r#gen
                {
                    link.on_edge(frame);
                }
            }
            Msg::Unlinked { r#gen } => {
                if self.current(r#gen) {
                    eprintln!("Edge's connection closed");
                    self.unlink(None);
                    self.serve_waiting();
                }
            }
            Msg::Hello { conn, hello, out } => {
                eprintln!("{}: hello, for profile {}", hello.client, hello.profile);
                self.waiting.push(Waiting {
                    conn,
                    hello,
                    out,
                    until: Instant::now() + PATIENCE,
                    relisted: false,
                });
                self.serve_waiting();
            }
            Msg::Frame { conn, frame } => {
                if let Edge::Linked(link) = &mut self.edge {
                    link.on_client(conn, frame);
                }
            }
            Msg::Opened {
                r#gen,
                conn,
                name,
                identity,
                id,
                opened,
            } => {
                if let Edge::Linked(link) = &mut self.edge
                    && link.r#gen == r#gen
                {
                    link.opened(conn, name, &identity, id, opened);
                }
            }
            Msg::Left { conn } => {
                self.waiting.retain(|w| w.conn != conn);
                if let Edge::Linked(link) = &mut self.edge {
                    link.drop_client(conn);
                }
            }
        }
    }

    /// Whether `gen` is the connection the keeper is making or has.
    fn current(&self, r#gen: u64) -> bool {
        match &self.edge {
            Edge::Down => false,
            Edge::Connecting { r#gen: g, .. } => *g == r#gen,
            Edge::Linked(link) => link.r#gen == r#gen,
        }
    }

    fn seen(&mut self, seen: Sighting) {
        if self.sighting.as_ref() == Some(&seen) {
            return;
        }
        eprintln!("Edge: {seen:?}");
        if matches!(seen, Sighting::Listening(_)) {
            self.started = None;
        }
        self.sighting = Some(seen);
        self.serve_waiting();
    }

    /// Admit every waiting client if Edge is ready; otherwise do what gets
    /// it ready, or answer them if nothing can.
    fn serve_waiting(&mut self) {
        if self.waiting.is_empty() {
            return;
        }
        match (&self.edge, &self.sighting) {
            (Edge::Linked(link), _) if link.ready.is_some() => {
                for waiting in std::mem::take(&mut self.waiting) {
                    if let Edge::Linked(link) = &mut self.edge
                        && let Some(unknown) = link.admit(waiting)
                    {
                        self.waiting.push(unknown);
                    }
                }
                if !self.waiting.is_empty() {
                    self.relist();
                }
            }
            (Edge::Linked(_) | Edge::Connecting { .. }, _) | (Edge::Down, None) => {}
            (Edge::Down, Some(Sighting::Listening(url))) => {
                let url = url.clone();
                self.connect(url);
            }
            (Edge::Down, Some(Sighting::NotRunning)) => self.start(),
            (Edge::Down, Some(Sighting::SwitchOff)) if self.starting() => {}
            (Edge::Down, Some(Sighting::SwitchOff)) => self.answer_all_unavailable(),
        }
    }

    fn starting(&self) -> bool {
        self.started.is_some_and(|at| at.elapsed() < PATIENCE)
    }

    fn start(&mut self) {
        if self.starting() {
            return;
        }
        eprintln!("starting Edge, for a client");
        self.started = Some(Instant::now());
        let (platform, tx) = (self.platform.clone(), self.tx.clone());
        thread::spawn(move || {
            let _ = tx.send(Msg::Started(platform.start()));
        });
    }

    /// List Edge's profiles again, off this thread, for clients that name
    /// one it does not know.
    fn relist(&mut self) {
        let Edge::Linked(link) = &mut self.edge else {
            return;
        };
        if link.relisting {
            return;
        }
        link.relisting = true;
        let (r#gen, browser) = (link.r#gen, link.browser.clone());
        let (platform, tx) = (self.platform.clone(), self.tx.clone());
        let wanted: Vec<String> = self
            .waiting
            .iter()
            .map(|w| w.hello.profile.clone())
            .collect();
        thread::spawn(move || {
            let profiles = platform.profiles(&browser, &wanted);
            let _ = tx.send(Msg::Relisted { r#gen, profiles });
        });
    }

    fn connect(&mut self, url: String) {
        self.next_gen += 1;
        let r#gen = self.next_gen;
        eprintln!("connecting to Edge at {url}");
        self.edge = Edge::Connecting {
            r#gen,
            awaiting: None,
        };
        let (platform, tx) = (self.platform.clone(), self.tx.clone());
        thread::spawn(move || {
            {
                let (platform, tx) = (platform.clone(), tx.clone());
                thread::spawn(move || {
                    if let Err(why) = platform.allow() {
                        let _ = tx.send(Msg::AwaitingAllow { r#gen, why });
                    }
                });
            }
            let (browser, reader) = match Browser::connect(&url, |host| platform.dial(host)) {
                Ok(connected) => connected,
                Err(why) => {
                    let _ = tx.send(Msg::Failed { r#gen, why });
                    return;
                }
            };
            let browser = Arc::new(browser);
            let _ = tx.send(Msg::Linked {
                r#gen,
                browser: browser.clone(),
            });
            read_edge(reader, r#gen, tx.clone());
            let msg = match set_up(&*platform, &browser) {
                Ok((product, profiles)) => Msg::Ready {
                    r#gen,
                    product,
                    profiles,
                },
                Err(why) => Msg::Failed {
                    r#gen,
                    why: format!("Edge took the keeper's connection, but {why}"),
                },
            };
            let _ = tx.send(msg);
        });
    }

    /// Drop the connection to Edge and everything that lasted as long,
    /// telling each client why.
    fn unlink(&mut self, trouble: Option<String>) {
        self.close_all(Gone::EdgeClosed);
        self.trouble = trouble;
    }

    /// Drop the connection to Edge, closing every client's channel with
    /// `why`.
    fn close_all(&mut self, why: Gone) {
        if let Edge::Linked(link) = std::mem::replace(&mut self.edge, Edge::Down) {
            for client in link.clients.values() {
                let closing = Closing { why: why.clone() };
                let _ = client
                    .out
                    .send(json!({ "method": CLOSING, "params": closing }));
                eprintln!("{}: closed: {why:?}", client.name);
            }
        }
    }

    fn answer_all_unavailable(&mut self) {
        let why = self.unavailable();
        for waiting in std::mem::take(&mut self.waiting) {
            refuse(waiting, why.clone());
        }
    }

    fn expire(&mut self, now: Instant) {
        if self.waiting.iter().any(|w| w.until <= now) {
            let why = self.unavailable();
            let (late, waiting) = std::mem::take(&mut self.waiting)
                .into_iter()
                .partition(|w| w.until <= now);
            self.waiting = waiting;
            for waiting in late {
                refuse(waiting, why.clone());
            }
        }
        if let Edge::Linked(link) = &mut self.edge {
            link.expire(now);
        }
    }

    /// Why a client can't have Edge now.
    fn unavailable(&self) -> Unavailable {
        let trouble = |otherwise: String| Unavailable::NoEdge {
            why: self.trouble.clone().unwrap_or(otherwise),
        };
        match (&self.edge, &self.sighting) {
            (
                Edge::Connecting {
                    awaiting: Some(why),
                    ..
                },
                _,
            ) => Unavailable::AwaitingAllow { why: why.clone() },
            (Edge::Connecting { awaiting: None, .. }, _) => Unavailable::AwaitingAllow {
                why: format!("Edge has not accepted the keeper's connection within {PATIENCE:?}"),
            },
            (Edge::Linked(_), _) => trouble(format!(
                "Edge took the keeper's connection but did not answer within {PATIENCE:?}"
            )),
            (Edge::Down, Some(Sighting::SwitchOff)) => Unavailable::SwitchOff,
            (Edge::Down, Some(Sighting::NotRunning)) => {
                trouble(format!("Edge did not start within {PATIENCE:?}"))
            }
            (Edge::Down, Some(Sighting::Listening(url))) => {
                trouble(format!("the keeper could not connect to Edge at {url}"))
            }
            (Edge::Down, None) => trouble("the keeper has not yet seen whether Edge runs".into()),
        }
    }
}

/// Pass every message from Edge to the keeper, on a thread of its own.
fn read_edge(reader: Reader, r#gen: u64, tx: Sender<Msg>) {
    thread::spawn(move || {
        reader.run(|frame| {
            let _ = tx.send(Msg::Up { r#gen, frame });
        });
        let _ = tx.send(Msg::Unlinked { r#gen });
    });
}

/// What the keeper learns once connected: Edge's product and profiles. It
/// also discovers targets, so it knows each tab's profile.
fn set_up(platform: &dyn Platform, browser: &Browser) -> Result<(String, Vec<Profile>), String> {
    let version = browser.call("Browser.getVersion", json!({}))?;
    let product = version["product"].as_str().unwrap_or("Edge").to_string();
    browser.call("Target.setDiscoverTargets", json!({ "discover": true }))?;
    let profiles = platform.profiles(browser, &[])?;
    Ok((product, profiles))
}

fn refuse(waiting: Waiting, why: Unavailable) {
    eprintln!("{}: unavailable: {why:?}", waiting.hello.client);
    welcome(&waiting.out, Welcome::Unavailable(why));
}

fn welcome(out: &Sender<Json>, welcome: Welcome) {
    match serde_json::to_value(&welcome) {
        Ok(frame) => {
            let _ = out.send(frame);
        }
        Err(e) => eprintln!("could not write {welcome:?}: {e}"),
    }
}

fn known(profile: &Profile) -> String {
    format!("{} ({})", profile.identity, profile.dir)
}

/// A CDP error answer.
fn error<T>(code: i64, message: String) -> Result<T, (i64, String)> {
    Err((code, message))
}

const INVALID: i64 = -32602;
const UNKNOWN_METHOD: i64 = -32601;
const SERVER: i64 = -32000;

/// Why the keeper refuses `method` on a session, if it does: Edge lets a
/// tab's session reach every profile's tabs through `Target`, and the whole
/// browser through `Browser`, and close or crash its own tab through
/// `Page`.
fn beyond_the_tab(method: &str) -> Option<String> {
    match method {
        "Target.setAutoAttach" | "Target.detachFromTarget" => None,
        "Page.close" => Some(
            "The Edge keeper does not pass on Page.close: send Target.closeTarget with no \
             session, which closes only the tabs this client opened and has not released."
                .into(),
        ),
        "Page.crash" => Some("The Edge keeper never crashes a tab of Max's Edge.".into()),
        _ if method.starts_with("Target.") || method.starts_with("Browser.") => Some(format!(
            "The Edge keeper does not pass on {method} on a session, since there it reaches \
             beyond the tab: send it with no session, where the keeper limits it to the \
             client's profile (harness_edge::BROWSER_METHODS)."
        )),
        _ => None,
    }
}

impl Link {
    fn new(
        r#gen: u64,
        browser: Arc<Browser>,
        platform: Arc<dyn Platform>,
        tx: Sender<Msg>,
    ) -> Link {
        Link {
            r#gen,
            browser,
            platform,
            tx,
            ready: None,
            relisting: false,
            targets: HashMap::new(),
            clients: HashMap::new(),
            routes: HashMap::new(),
            sessions: HashMap::new(),
            opened: HashSet::new(),
            owned: HashMap::new(),
            reclaim: HashMap::new(),
        }
    }

    /// Admit `waiting` to its profile, or refuse it; or give it back if it
    /// names a profile unknown until Edge's profiles are listed again.
    fn admit(&mut self, waiting: Waiting) -> Option<Waiting> {
        let ready = self.ready.as_ref()?;
        let found = ready
            .profiles
            .iter()
            .find(|p| p.identity == waiting.hello.profile)
            .cloned();
        let Some(profile) = found else {
            if !waiting.relisted {
                return Some(waiting);
            }
            let known = ready.profiles.iter().map(known).collect();
            refuse(waiting, Unavailable::NoProfile { known });
            return None;
        };
        let name = waiting.hello.client;
        let product = ready.product.clone();
        // A client that comes back before its old channel is seen to close
        // takes over from it.
        let old: Vec<Conn> = self
            .clients
            .iter()
            .filter(|(_, c)| c.name == name)
            .map(|(conn, _)| *conn)
            .collect();
        for conn in old {
            eprintln!("{name}: came back; closing its old channel");
            self.drop_client(conn);
        }
        if self.reclaim.remove(&name).is_some() {
            let tabs = self.owned.values().filter(|n| **n == name).count();
            eprintln!("{name}: came back, and has its {tabs} tabs again");
        }
        eprintln!("{name}: ready, in {}", known(&profile));
        welcome(
            &waiting.out,
            Welcome::Ready {
                product,
                profile: profile.name.clone(),
            },
        );
        self.clients.insert(
            waiting.conn,
            Client {
                name,
                identity: profile.identity,
                out: waiting.out,
                discover: false,
            },
        );
        None
    }

    fn drop_client(&mut self, conn: Conn) {
        let Some(client) = self.clients.remove(&conn) else {
            return;
        };
        let sessions: Vec<String> = self
            .sessions
            .iter()
            .filter(|(_, c)| **c == conn)
            .map(|(s, _)| s.clone())
            .collect();
        for session in sessions {
            self.sessions.remove(&session);
            self.fire("Target.detachFromTarget", json!({ "sessionId": session }));
        }
        self.left_behind(&client.name);
        eprintln!("{}: left", client.name);
    }

    /// Start the reclaim clock for `name`'s tabs if it has any and no
    /// channel of its own is open.
    fn left_behind(&mut self, name: &str) {
        let connected = self.clients.values().any(|c| c.name == name);
        let tabs = self.owned.values().any(|n| n == name);
        if !connected && tabs && !self.reclaim.contains_key(name) {
            self.reclaim
                .insert(name.to_string(), Instant::now() + RECLAIM);
        }
    }

    fn expire(&mut self, now: Instant) {
        let due: Vec<String> = self
            .reclaim
            .iter()
            .filter(|(_, at)| **at <= now)
            .map(|(name, _)| name.clone())
            .collect();
        for name in due {
            self.reclaim.remove(&name);
            let tabs: Vec<String> = self
                .owned
                .iter()
                .filter(|(_, n)| **n == name)
                .map(|(t, _)| t.clone())
                .collect();
            eprintln!(
                "{name}: did not come back within {RECLAIM:?}; closing its {} tabs",
                tabs.len()
            );
            for tab in tabs {
                self.owned.remove(&tab);
                self.fire("Target.closeTarget", json!({ "targetId": tab }));
            }
        }
    }

    /// Send a command of the keeper's own whose answer nobody waits for.
    fn fire(&self, method: &str, params: Json) {
        let frame = json!({ "method": method, "params": params });
        if let Err(e) = self.browser.send(frame) {
            eprintln!("{method}: {e}");
        }
    }

    fn send(&self, conn: Conn, frame: Json) {
        if let Some(client) = self.clients.get(&conn) {
            let _ = client.out.send(frame);
        }
    }

    /// The profile `client` works in, unless Edge no longer has it.
    fn profile(&self, client: &Client) -> Option<&Profile> {
        let ready = self.ready.as_ref()?;
        ready
            .profiles
            .iter()
            .find(|p| p.identity == client.identity)
    }

    fn in_view(&self, profile: &Profile, target: &str) -> bool {
        self.targets.get(target).is_some_and(|info| {
            info["browserContextId"] == profile.context.as_str() && self.visible(info)
        })
    }

    fn view(&self, context: &str) -> Vec<Json> {
        self.targets
            .values()
            .filter(|info| info["browserContextId"] == context && self.visible(info))
            .cloned()
            .collect()
    }

    /// Whether clients may see the target `info` describes: it is not one
    /// the platform keeps for itself, which is known once Edge has said
    /// where it is, or at once of a tab opened for a client. Edge creates a
    /// tab, and answers for it, before it gives it a URL.
    fn visible(&self, info: &Json) -> bool {
        let told = info["url"].as_str().is_some_and(|url| !url.is_empty());
        let opened = (info["targetId"].as_str()).is_some_and(|t| self.opened.contains(t));
        (told || opened) && !self.platform.is_own(info)
    }

    /// Close every tab the platform keeps for itself.
    fn close_own(&self) {
        for info in self.targets.values() {
            if self.platform.is_own(info) {
                self.fire(
                    "Target.closeTarget",
                    json!({ "targetId": info["targetId"] }),
                );
            }
        }
    }

    /// Answer a client's `Target.createTarget` that the platform carried
    /// out, owning the tab as one the client opened.
    fn opened(
        &mut self,
        conn: Conn,
        name: String,
        identity: &str,
        id: Json,
        opened: Result<NewTab, String>,
    ) {
        let answer = match opened {
            Ok(NewTab { target, context }) => {
                eprintln!("{name}: opened {target}");
                self.moved(identity, &context);
                self.show(&target);
                self.owned.insert(target.clone(), name.clone());
                self.left_behind(&name);
                json!({ "id": id, "result": { "targetId": target } })
            }
            Err(e) => {
                eprintln!("{name}: could not open a tab: {e}");
                json!({ "id": id, "error": { "code": SERVER, "message": e } })
            }
        };
        self.send(conn, answer);
    }

    /// The tab `target` was opened for a client: its profile's clients see it
    /// from now on, if they didn't yet.
    fn show(&mut self, target: &str) {
        let info = self.targets.get(target).cloned();
        let hidden = info.filter(|info| !self.visible(info));
        self.opened.insert(target.to_string());
        if let Some(info) = hidden.filter(|info| self.visible(info)) {
            let context = info["browserContextId"].as_str().unwrap_or_default();
            let created =
                json!({ "method": "Target.targetCreated", "params": { "targetInfo": info } });
            self.to_view(context, created);
        }
    }

    /// The profile `identity` is in browser `context` now, a new one if
    /// Edge reopened it: its clients' views follow, and each discovering
    /// client learns the tabs of its new view.
    fn moved(&mut self, identity: &str, context: &str) {
        let Some(profile) = (self.ready.as_mut())
            .and_then(|ready| ready.profiles.iter_mut().find(|p| p.identity == identity))
        else {
            return;
        };
        if profile.context == context {
            return;
        }
        eprintln!(
            "profile {} is in browser context {context} now, not {}: Edge reopened it",
            profile.dir, profile.context
        );
        profile.context = context.to_string();
        let to: Vec<Conn> = (self.clients.iter())
            .filter(|(_, c)| c.discover && c.identity == identity)
            .map(|(conn, _)| *conn)
            .collect();
        for info in self.view(context) {
            let created =
                json!({ "method": "Target.targetCreated", "params": { "targetInfo": info } });
            for conn in &to {
                self.send(*conn, created.clone());
            }
        }
    }

    fn on_client(&mut self, conn: Conn, mut frame: Json) {
        let Some(client) = self.clients.get(&conn).cloned() else {
            return;
        };
        let Some(id) = frame.get("id").cloned() else {
            eprintln!("{}: sent a frame with no id: {frame}", client.name);
            return;
        };
        let mut answer = match self.command(conn, &client, &mut frame) {
            Ok(Some(result)) => json!({ "id": id, "result": result }),
            Ok(None) => return,
            Err((code, message)) => {
                json!({ "id": id, "error": { "code": code, "message": message } })
            }
        };
        if let Some(session) = frame.get("sessionId") {
            answer["sessionId"] = session.clone();
        }
        self.send(conn, answer);
    }

    /// Carry out one client command: its answer now, or `None` once it is
    /// passed on to Edge.
    fn command(
        &mut self,
        conn: Conn,
        client: &Client,
        frame: &mut Json,
    ) -> Result<Option<Json>, (i64, String)> {
        if let Some(session) = frame.get("sessionId").and_then(Json::as_str) {
            if self.sessions.get(session) != Some(&conn) {
                return error(
                    INVALID,
                    format!("No session {session} of this client (it may have detached)"),
                );
            }
            let method = frame["method"].as_str().unwrap_or_default();
            if let Some(why) = beyond_the_tab(method) {
                return error(UNKNOWN_METHOD, why);
            }
            return self.forward(conn, frame, Then::Nothing);
        }
        let method = frame["method"].as_str().unwrap_or_default().to_string();
        let params = &mut frame["params"];
        let target = params["targetId"].as_str().unwrap_or_default().to_string();
        let Some(profile) = self.profile(client).cloned() else {
            return error(
                SERVER,
                format!("Edge no longer has the profile {}", client.identity),
            );
        };
        let not_in_view = || {
            error(
                INVALID,
                format!("No tab {target:?} in the profile {}", known(&profile)),
            )
        };
        match method.as_str() {
            "Browser.getVersion" => self.forward(conn, frame, Then::Nothing),
            "Target.setDiscoverTargets" => {
                let discover = params["discover"].as_bool().unwrap_or(false);
                let was = client.discover;
                if let Some(client) = self.clients.get_mut(&conn) {
                    client.discover = discover;
                }
                if discover && !was {
                    // Edge announces the existing targets when discovery
                    // starts; so does the keeper, after its answer.
                    let id = frame["id"].clone();
                    self.send(conn, json!({ "id": id, "result": {} }));
                    for info in self.view(&profile.context) {
                        let created = json!({
                            "method": "Target.targetCreated",
                            "params": { "targetInfo": info },
                        });
                        self.send(conn, created);
                    }
                    return Ok(None);
                }
                Ok(Some(json!({})))
            }
            "Target.getTargets" => Ok(Some(json!({ "targetInfos": self.view(&profile.context) }))),
            "Target.createTarget" => {
                // Edge opens tabs by CDP only in its last-used profile, so
                // the platform opens them, off this thread.
                let url = params["url"].as_str().unwrap_or("about:blank").to_string();
                let (platform, tx, browser) =
                    (self.platform.clone(), self.tx.clone(), self.browser.clone());
                let (r#gen, name, id) = (self.r#gen, client.name.clone(), frame["id"].clone());
                thread::spawn(move || {
                    let opened = platform.open_tab(&browser, &profile, &url);
                    let _ = tx.send(Msg::Opened {
                        r#gen,
                        conn,
                        name,
                        identity: profile.identity,
                        id,
                        opened,
                    });
                });
                Ok(None)
            }
            "Target.attachToTarget" => {
                if !self.in_view(&profile, &target) {
                    return not_in_view();
                }
                params["flatten"] = json!(true);
                self.forward(conn, frame, Then::Attached(target))
            }
            "Target.detachFromTarget" => {
                let session = params["sessionId"].as_str().unwrap_or_default();
                if self.sessions.get(session) != Some(&conn) {
                    return error(INVALID, format!("No session {session:?} of this client"));
                }
                self.forward(conn, frame, Then::Nothing)
            }
            "Target.activateTarget" => {
                if !self.in_view(&profile, &target) {
                    return not_in_view();
                }
                self.forward(conn, frame, Then::Activated(target))
            }
            "Target.closeTarget" => {
                if self.owned.get(&target) != Some(&client.name) {
                    return error(
                        INVALID,
                        format!(
                            "The keeper closes only the tabs a client opened and has not \
                             released, and {target:?} is not one of {}'s",
                            client.name
                        ),
                    );
                }
                self.forward(conn, frame, Then::Nothing)
            }
            RELEASE => {
                if self.owned.get(&target) != Some(&client.name) {
                    return error(
                        INVALID,
                        format!(
                            "{target:?} is not a tab {} opened and still holds",
                            client.name
                        ),
                    );
                }
                self.owned.remove(&target);
                eprintln!("{}: released {target}", client.name);
                Ok(Some(json!({})))
            }
            _ => error(
                UNKNOWN_METHOD,
                format!(
                    "The Edge keeper does not pass on {method} with no session: a client may \
                     send only {} there, each limited to its profile, so that no bug can \
                     close or crash Max's Edge. A browser tool that needs another gets it \
                     added to harness_edge::BROWSER_METHODS.",
                    BROWSER_METHODS.join(", ")
                ),
            ),
        }
    }

    fn forward(
        &mut self,
        conn: Conn,
        frame: &mut Json,
        then: Then,
    ) -> Result<Option<Json>, (i64, String)> {
        let id = frame["id"].take();
        match self.browser.send(frame.clone()) {
            Ok(edge_id) => {
                self.routes.insert(edge_id, Route { conn, id, then });
                Ok(None)
            }
            Err(e) => {
                frame["id"] = id;
                error(SERVER, e)
            }
        }
    }

    fn on_edge(&mut self, frame: Json) {
        if let Some(edge_id) = frame["id"].as_u64() {
            self.answer(edge_id, frame);
            return;
        }
        let method = frame["method"].as_str().unwrap_or_default().to_string();
        let params = &frame["params"];
        if let Some(session) = frame["sessionId"].as_str() {
            let Some(&conn) = self.sessions.get(session) else {
                return;
            };
            if let Some(child) = params["sessionId"].as_str() {
                match method.as_str() {
                    "Target.attachedToTarget" => {
                        self.sessions.insert(child.to_string(), conn);
                    }
                    "Target.detachedFromTarget" => {
                        self.sessions.remove(child);
                    }
                    _ => {}
                }
            }
            self.send(conn, frame);
            return;
        }
        match method.as_str() {
            "Target.targetCreated" | "Target.targetInfoChanged" => {
                let info = &params["targetInfo"];
                let Some(target) = info["targetId"].as_str() else {
                    return;
                };
                let was = self
                    .targets
                    .get(target)
                    .is_some_and(|old| self.visible(old));
                let is = self.visible(info);
                let context = info["browserContextId"].as_str().unwrap_or_default();
                // Clients see a target come and go as it shows and hides.
                let event = match (was, is) {
                    (false, false) => None,
                    (false, true) => Some(json!({
                        "method": "Target.targetCreated",
                        "params": { "targetInfo": info },
                    })),
                    (true, true) => Some(frame.clone()),
                    (true, false) => Some(json!({
                        "method": "Target.targetDestroyed",
                        "params": { "targetId": target },
                    })),
                };
                if let Some(event) = event {
                    self.to_view(context, event);
                }
                self.targets.insert(target.to_string(), info.clone());
            }
            "Target.targetDestroyed" | "Target.targetCrashed" => {
                let Some(target) = params["targetId"].as_str().map(str::to_string) else {
                    return;
                };
                let shown = self
                    .targets
                    .get(&target)
                    .filter(|info| self.visible(info))
                    .map(|info| info["browserContextId"].as_str().unwrap_or_default());
                if let Some(context) = shown {
                    self.to_view(context, frame.clone());
                }
                if method == "Target.targetDestroyed" {
                    self.targets.remove(&target);
                    self.opened.remove(&target);
                    self.owned.remove(&target);
                }
            }
            "Target.attachedToTarget" => {
                // The session goes to the client whose attach Edge is
                // answering: the earliest still waiting on this target.
                let target = params["targetInfo"]["targetId"]
                    .as_str()
                    .unwrap_or_default();
                let attach = Then::Attached(target.to_string());
                let conn = self
                    .routes
                    .iter()
                    .filter(|(_, route)| route.then == attach)
                    .min_by_key(|(edge_id, _)| **edge_id)
                    .map(|(_, route)| route.conn);
                let session = params["sessionId"].as_str().map(str::to_string);
                if let (Some(conn), Some(session)) = (conn, session) {
                    self.sessions.insert(session, conn);
                    self.send(conn, frame);
                }
            }
            "Target.detachedFromTarget" => {
                let session = params["sessionId"].as_str().unwrap_or_default();
                if let Some(conn) = self.sessions.remove(session) {
                    self.send(conn, frame);
                }
            }
            _ => {}
        }
    }

    /// Edge's answer to a command passed on: to its client, under the
    /// client's own id.
    fn answer(&mut self, edge_id: u64, mut frame: Json) {
        let Some(route) = self.routes.remove(&edge_id) else {
            return;
        };
        let result = &frame["result"];
        let connected = self.clients.contains_key(&route.conn);
        match &route.then {
            Then::Attached(_) => {
                if let Some(session) = result["sessionId"].as_str() {
                    if connected {
                        self.sessions.insert(session.to_string(), route.conn);
                    } else {
                        self.sessions.remove(session);
                        self.fire("Target.detachFromTarget", json!({ "sessionId": session }));
                    }
                }
            }
            Then::Activated(target) => {
                let title = self
                    .targets
                    .get(target)
                    .and_then(|info| info["title"].as_str());
                if let (Some(title), None) = (title, frame.get("error")) {
                    let (platform, title) = (self.platform.clone(), title.to_string());
                    thread::spawn(move || eprintln!("{}", platform.raise(&title)));
                }
            }
            Then::Nothing => {}
        }
        frame["id"] = route.id;
        self.send(route.conn, frame);
    }

    /// Send a target event to every discovering client of `context`.
    fn to_view(&self, context: &str, frame: Json) {
        let to: HashSet<Conn> = self
            .clients
            .iter()
            .filter(|(_, c)| c.discover && self.profile(c).is_some_and(|p| p.context == context))
            .map(|(conn, _)| *conn)
            .collect();
        for conn in to {
            self.send(conn, frame.clone());
        }
    }
}
