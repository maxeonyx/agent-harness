//! One of Max's devices, played by the same `Tab` the page runs as wasm:
//! a replica on the face's link, over TLS checked against the dev CA.

// Shared by the examples; each uses part of it.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::net::TcpStream;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{env, fs, thread};

use harness_core::call::CallEvent;
use harness_core::context::EntryId;
use harness_core::draft::DraftEvent;
use harness_core::fact::{Batch, Fact};
use harness_core::id::{
    CallId, DeliveryId, LimbId, ModelCallId, ReplicaId, RoleId, TaskId, Timestamp,
};
use harness_core::limb::{Workdir, normal};
use harness_core::live::Live;
use harness_core::task::{
    Abandoner, Created, Drain, Mandate, Mode, Move, Origin, Scope, TaskEvent,
};
use harness_core::value::Bytes;
use harness_face_tab::{Down, FaceKey, FaceRow, Tab, Up};
use harness_substrate::Status;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName};
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use serde_json::json;
use tungstenite::{Message, WebSocket};

/// The face's name in its certificate: `$DRIVE_HOST`, on a machine whose
/// certificate names it otherwise (`localhost`).
const HOST: &str = "mx-hv-mj.local";

pub fn now() -> Timestamp {
    Timestamp(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64),
    )
}

/// The model a demo runs every role on: `MODEL` if set (`sonnet/low`,
/// `haiku`, `scripted`), else `default`.
pub fn model(default: &str) -> String {
    env::var("MODEL").unwrap_or_else(|_| default.into())
}

/// The brain's `--roles` and `--model` for a demo on `model`.
pub fn role_args(model: &str) -> Vec<String> {
    vec![
        "--roles".into(),
        "roles".into(),
        "--model".into(),
        model.into(),
    ]
}

/// A user message's content blocks: one text block.
pub fn blocks(text: &str) -> Bytes {
    Bytes::from(json!([{ "type": "text", "text": text }]).to_string())
}

/// A chat's name from its mandate, by the page's rule (`nameFrom` in
/// crates/face-web/src/page/newchat.js): its first line with words, as
/// plain text, to its first clause's end, at most six words.
pub fn name_from(text: &str) -> String {
    let line = text.lines().map(plain).find(|l| !l.is_empty());
    let line = line.unwrap_or_default();
    let chars: Vec<char> = line.chars().collect();
    let end = (0..chars.len())
        .find(|&i| {
            ".,;:!?".contains(chars[i]) && chars.get(i + 1).is_none_or(|c| c.is_whitespace())
        })
        .unwrap_or(chars.len());
    let clause: String = chars[..end].iter().collect();
    let words = clause
        .split_whitespace()
        .take(6)
        .collect::<Vec<_>>()
        .join(" ");
    match words.chars().count() > 40 {
        true => format!("{}…", words.chars().take(39).collect::<String>()),
        false => words,
    }
}

/// A markdown line as plain text: no heading, quote or list mark, code
/// ticks, emphasis or link target.
fn plain(line: &str) -> String {
    let line = line.trim_start();
    let line = match line.split_once(char::is_whitespace) {
        Some((mark, rest))
            if mark.chars().all(|c| c == '#')
                || [">", "-", "*", "+"].contains(&mark)
                || mark
                    .strip_suffix(['.', ')'])
                    .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())) =>
        {
            rest
        }
        _ => line,
    };
    // [text](target) as text.
    let mut out = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        let linked = rest[open + 1..].split_once("](").and_then(|(text, after)| {
            let close = after.find(')')?;
            (!text.contains(']')).then_some((text, &after[close + 1..]))
        });
        match linked {
            Some((text, after)) => {
                out.push_str(&rest[..open]);
                out.push_str(text);
                rest = after;
            }
            None => {
                out.push_str(&rest[..=open]);
                rest = &rest[open + 1..];
            }
        }
    }
    out.push_str(rest);
    let out = out.replace(['`'], "").replace("**", "").replace("__", "");
    // Emphasis marks at a word's edge.
    out.split(' ')
        .map(|w| w.trim_matches(['*', '_']))
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string()
}

pub fn status(device: &Device, n: u64) -> String {
    match device.tab.status(n) {
        Status::Pending => "is pending".into(),
        Status::Included => "is included".into(),
        Status::Refused(why) => format!("is refused, in its own standing: {why}"),
    }
}

type Tls = StreamOwned<ClientConnection, TcpStream>;

/// One of Max's devices: a tab, as a replica, on its own link.
pub struct Device {
    pub name: &'static str,
    pub tab: Tab,
    socket: WebSocket<Tls>,
}

fn link_within(name: &str, replica: ReplicaId, port: u16) -> WebSocket<Tls> {
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        match link(replica, port) {
            Ok(socket) => return socket,
            Err(_) if Instant::now() < until => thread::sleep(Duration::from_millis(300)),
            Err(e) => panic!("{name}: cannot link to the face on {port}: {e}"),
        }
    }
}

impl Device {
    /// A new tab, linked once the face at `port` serves: a brain that has
    /// just launched has 30 s to.
    pub fn connect(name: &'static str, port: u16) -> Device {
        let replica = ReplicaId(u64::from_le_bytes(random()));
        let tab = Tab::open(replica, Vec::new());
        let socket = link_within(name, replica, port);
        println!("  {name}: tab {replica} linked");
        Device { name, tab, socket }
    }

    /// A new link after the brain restarted: ship what it has not included.
    pub fn reconnect(&mut self, port: u16) {
        self.socket = link_within(self.name, self.tab.here(), port);
        self.pump_until(|d| d.tab.view().is_some());
        for record in self.tab.unsent().expect("the tab's log is whole") {
            self.ship(Up::Record(record));
        }
        println!("  {}: linked again", self.name);
    }

    pub fn ship(&mut self, up: Up) {
        let text = serde_json::to_string(&up).unwrap();
        self.socket.send(Message::text(text)).unwrap();
    }

    /// Say a batch as Max at this tab, and ship it; its time.
    pub fn say(&mut self, batch: Batch) -> u64 {
        let record = self
            .tab
            .say(now(), &serde_json::to_string(&batch).unwrap())
            .unwrap();
        let n = record.at.n;
        self.ship(Up::Record(record));
        n
    }

    /// A new message to `session`, sent at once.
    pub fn message(&mut self, session: TaskId, text: &str) -> u64 {
        let draft = DeliveryId(self.tab.next().event(0));
        let words = blocks(text);
        println!("  {}: Max sends {text:?}", self.name);
        self.say(Batch {
            values: vec![words.clone()],
            facts: vec![
                Fact::Draft(draft, DraftEvent::Opened { session, at: None }),
                Fact::Draft(
                    draft,
                    DraftEvent::Send {
                        text: words.id(),
                        presses: Vec::new(),
                    },
                ),
            ],
        })
    }

    /// Max says the work in `session` is done, and its agent marks it so
    /// with its `done` tool: the record of the second message.
    pub fn done(&mut self, session: TaskId) -> u64 {
        let said = "This work is done.";
        self.message(session, said);
        // His words' label, as the chat's requests show it. The scripted
        // model reads the second message as its script; a real one, as
        // what to do.
        let label = format!("max-{}", &blocks(said).id().to_string()[..8]);
        self.message(
            session,
            &format!("tool done {{\"said\": \"{label}\"}}\nsay Done."),
        )
    }

    /// The harness row's `list`, such as its roles:
    /// the `id` of the one whose `key` is `value`.
    fn harness_id<T: std::str::FromStr>(&self, list: &str, key: &str, value: &str) -> Option<T> {
        self.tab.view()?;
        let Some(FaceRow::Harness(row)) = self.rows().get(&FaceKey::Harness) else {
            return None;
        };
        row[list]
            .as_array()?
            .iter()
            .find_map(|e| match e[key] == value {
                true => e["id"].as_str()?.parse().ok(),
                false => None,
            })
    }

    /// The role a role file named `name` defines.
    pub fn role(&self, name: &str) -> Option<RoleId> {
        self.harness_id("roles", "name", name)
    }

    /// The limb on the brain's machine, once the brain has defined it.
    fn local(&self) -> Option<LimbId> {
        self.tab.view()?;
        let Some(FaceRow::Harness(row)) = self.rows().get(&FaceKey::Harness) else {
            return None;
        };
        row["local"].as_str()?.parse().ok()
    }

    /// Max starts a chat in `role`, as the page's new-chat card does: in
    /// the directory `dir` on the brain's machine for a role that works in
    /// one, and in none for a role that does not.
    pub fn chat(&mut self, role: RoleId, dir: Option<&str>, text: &str) -> (u64, TaskId) {
        self.start(role, dir, text, Mode::UserFacing)
    }

    /// Max starts a task in `role` in `mode`, as [`Device::chat`] does: a
    /// standing one waits for what its
    /// context embodies to change rather than for him.
    pub fn start(
        &mut self,
        role: RoleId,
        dir: Option<&str>,
        text: &str,
        mode: Mode,
    ) -> (u64, TaskId) {
        // Each fact's id is the event of its own index in the batch.
        let task = TaskId(self.tab.next().event(0));
        let workdir = dir.map(|dir| Workdir {
            limb: self
                .local()
                .expect("the brain has defined its machine's limb"),
            dir: normal(dir.as_ref()),
            branch: None,
        });
        let mandate = Bytes::from(text.to_string());
        println!(
            "  {}: Max starts a chat in {}: {text:?}",
            self.name,
            dir.unwrap_or("no place")
        );
        let n = self.say(Batch {
            values: vec![mandate.clone()],
            facts: vec![Fact::Task(
                task,
                TaskEvent::Created(Box::new(Created {
                    name: name_from(text),
                    by: None,
                    scope: Scope::Max,
                    origin: Origin::Fresh {
                        role,
                        workdir,
                        places: Default::default(),
                    },
                    mode,
                    mandate: Mandate {
                        text: mandate.id(),
                        brief: None,
                        quotes: Vec::new(),
                    },
                    tuning: Default::default(),
                })),
            )],
        });
        (n, task)
    }

    /// Max continues the finished task `from` with `text`, as the page does
    /// a finished chat: a resume of it in his scope.
    pub fn resume(&mut self, from: TaskId, text: &str) -> (u64, TaskId) {
        let task = TaskId(self.tab.next().event(0));
        let mandate = Bytes::from(text.to_string());
        println!("  {}: Max continues {from}: {text:?}", self.name);
        let n = self.say(Batch {
            values: vec![mandate.clone()],
            facts: vec![Fact::Task(
                task,
                TaskEvent::Created(Box::new(Created {
                    name: name_from(text),
                    by: None,
                    scope: Scope::Max,
                    origin: Origin::Resume { from },
                    mode: Mode::UserFacing,
                    mandate: Mandate {
                        text: mandate.id(),
                        brief: None,
                        quotes: Vec::new(),
                    },
                    tuning: Default::default(),
                })),
            )],
        });
        (n, task)
    }

    /// Max abandons `task`, giving it `within` to finish.
    pub fn abandon(&mut self, task: TaskId, within: Duration) -> u64 {
        println!(
            "  {}: Max presses Abandon, with {within:?} to finish",
            self.name
        );
        self.say(Batch {
            values: Vec::new(),
            facts: vec![Fact::Task(
                task,
                TaskEvent::Drain(Drain::Abandon {
                    by: Abandoner::Max,
                    within: within.as_millis() as u64,
                    said: None,
                }),
            )],
        })
    }

    /// Max moves `task` back to an entry it has been at.
    pub fn back(&mut self, task: TaskId, to: EntryId) -> u64 {
        println!("  {}: Max moves it back to {to}", self.name);
        self.say(Batch {
            values: Vec::new(),
            facts: vec![Fact::Task(task, TaskEvent::Moved(Move::Back { to }))],
        })
    }

    /// Max stops a call: his own, one passed to him, or an agent's.
    pub fn stop(&mut self, call: CallId) -> u64 {
        println!("  {}: Max presses Stop on {call}", self.name);
        self.say(Batch {
            values: Vec::new(),
            facts: vec![Fact::Call(call, CallEvent::Abandon)],
        })
    }

    /// Take in what the brain ships until `done` holds.
    pub fn pump_until(&mut self, done: impl Fn(&Device) -> bool) {
        let until = Instant::now() + Duration::from_secs(120);
        while !done(self) {
            assert!(Instant::now() < until, "{}: waited too long", self.name);
            match self.socket.read() {
                // An empty message is the link's keepalive.
                Ok(Message::Text(text)) if !text.is_empty() => {
                    let down: Down = serde_json::from_str(&text).expect("the brain's rows");
                    self.tab.down(down);
                }
                Ok(_) => {}
                Err(tungstenite::Error::Io(e))
                    if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                Err(e) => panic!("{}: the link: {e}", self.name),
            }
        }
    }

    /// Take in what the brain ships for up to `time`, or until `done` holds:
    /// the live progress that came meanwhile, which the tab only hands on.
    pub fn listen(&mut self, time: Duration, done: impl Fn(&Device) -> bool) -> Vec<Live> {
        let until = Instant::now() + time;
        let mut live = Vec::new();
        while Instant::now() < until && !done(self) {
            match self.socket.read() {
                Ok(Message::Text(text)) if !text.is_empty() => {
                    let down: Down = serde_json::from_str(&text).expect("the brain's rows");
                    live.extend(self.tab.down(down).map(|l| l.live));
                }
                Ok(_) => {}
                Err(tungstenite::Error::Io(e))
                    if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                Err(e) => panic!("{}: the link: {e}", self.name),
            }
        }
        live
    }

    pub fn rows(&self) -> &BTreeMap<FaceKey, FaceRow> {
        &self.tab.view().expect("a view").rows
    }

    /// The chat: the only task in Max's scope.
    pub fn session(&self) -> Option<TaskId> {
        self.tab.view()?;
        self.rows().keys().find_map(|k| match k {
            FaceKey::Task(id) => Some(*id),
            _ => None,
        })
    }

    /// The task Max started: the one no task owns.
    pub fn root(&self) -> Option<TaskId> {
        self.tab.view()?;
        self.rows().iter().find_map(|(k, r)| match (k, r) {
            (FaceKey::Task(id), FaceRow::Task(row)) if row["owner"].is_null() => Some(*id),
            _ => None,
        })
    }

    pub fn turn(&self, task: TaskId) -> Option<ModelCallId> {
        match self.rows().get(&FaceKey::Task(task))? {
            FaceRow::Task(row) => row["turn"].as_str()?.parse().ok(),
            _ => None,
        }
    }

    pub fn draft(&self, id: DeliveryId) -> Option<String> {
        match self.rows().get(&FaceKey::Draft(id))? {
            FaceRow::Draft(row) => Some(row.text.clone().unwrap_or_default()),
            _ => None,
        }
    }
}

fn random() -> [u8; 8] {
    let mut bytes = [0; 8];
    use std::io::Read as _;
    fs::File::open("/dev/urandom")
        .unwrap()
        .read_exact(&mut bytes)
        .unwrap();
    bytes
}

/// A tab's link to the face at `port`, over TLS checked against the dev CA.
fn link(replica: ReplicaId, port: u16) -> Result<WebSocket<Tls>, String> {
    let home = env::var("HOME").unwrap();
    let ca = Path::new(&home).join(".config/dev-certs/shared-local/ca/dev-ca.crt");
    let mut roots = RootCertStore::empty();
    roots
        .add(CertificateDer::from_pem_file(&ca).expect("the dev CA"))
        .unwrap();
    let config =
        ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
    let tcp = TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    tcp.set_read_timeout(Some(Duration::from_millis(50)))
        .unwrap();
    let host = env::var("DRIVE_HOST").unwrap_or_else(|_| HOST.to_owned());
    let name = ServerName::try_from(host.clone()).unwrap();
    let tls = StreamOwned::new(ClientConnection::new(Arc::new(config), name).unwrap(), tcp);
    let url = format!("wss://{host}:{port}/link?replica={replica}");
    let mut attempt = tungstenite::client::client(url.as_str(), tls);
    loop {
        match attempt {
            Ok((socket, _)) => return Ok(socket),
            Err(tungstenite::HandshakeError::Interrupted(mid)) => attempt = mid.handshake(),
            Err(e) => return Err(format!("the link's handshake: {e}")),
        }
    }
}
