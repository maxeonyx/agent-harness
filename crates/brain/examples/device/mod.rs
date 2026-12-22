//! One of Max's devices, played by the same `Tab` the page runs as wasm:
//! a replica on the face's link, over plain HTTP on this machine.

// Shared by the examples; each uses part of it.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::net::TcpStream;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{env, fs, thread};

use harness_core::call::CallEvent;
use harness_core::context::EntryId;
use harness_core::draft::DraftEvent;
use harness_core::fact::{Batch, Fact};
use harness_core::id::{CallId, DeliveryId, LimbId, ReplicaId, RoleId, TaskId, Timestamp};
use harness_core::limb::{Workdir, normal};
use harness_core::live::Live;
use harness_core::outside::{Performer, Source, Thing};
use harness_core::task::{
    Abandoner, Created, Drain, Mandate, Mode, Move, Origin, Scope, TaskEvent,
};
use harness_core::value::Bytes;
use harness_core::words::{Attributed, Who, Whose};
use harness_face_tab::{Down, FaceKey, FaceRow, Progress, RowValue, Tab, Up};
use harness_substrate::Status;
use serde_json::json;
use tungstenite::{Message, WebSocket};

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
/// crates/face-web/src/page/newchat.js): a clause of it, as plain text, at
/// most six words: the first not `taken` by another chat, or, when each is,
/// the first and a number.
pub fn name_from(text: &str, taken: &BTreeSet<String>) -> String {
    let names: Vec<String> = (text.lines().map(plain))
        .flat_map(|line| clauses(&line))
        .filter(|name| !name.is_empty())
        .collect();
    let Some(first) = names.first() else {
        return String::new();
    };
    (names.iter().find(|n| !taken.contains(*n)).cloned())
        .or_else(|| {
            (2..)
                .map(|k| format!("{first} {k}"))
                .find(|n| !taken.contains(n))
        })
        .unwrap_or_default()
}

/// A line's clauses, each at most six words and 40 characters: one ends at
/// punctuation before a space.
fn clauses(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let ends = |i: usize| {
        ".,;:!?".contains(chars[i]) && chars.get(i + 1).is_none_or(|c| c.is_whitespace())
    };
    let mut out = vec![String::new()];
    for (i, c) in chars.iter().enumerate() {
        match (ends(i), out.last_mut()) {
            (false, Some(clause)) => clause.push(*c),
            _ => out.push(String::new()),
        }
    }
    let short = |clause: String| {
        let words = clause.split_whitespace().take(6).collect::<Vec<_>>();
        let words = words.join(" ");
        match words.chars().count() > 40 {
            true => format!("{}…", words.chars().take(39).collect::<String>()),
            false => words,
        }
    };
    out.into_iter().map(short).collect()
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

/// One of Max's devices: a tab, as a replica, on its own link.
pub struct Device {
    pub name: &'static str,
    pub tab: Tab,
    socket: WebSocket<TcpStream>,
}

fn link_within(name: &str, replica: ReplicaId, port: u16) -> WebSocket<TcpStream> {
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
        let tab = Tab::open(replica, Vec::new(), None);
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
        let text = serde_json::to_string(&up).expect("what a tab ships is plain JSON");
        let name = self.name;
        self.socket
            .send(Message::text(text))
            .unwrap_or_else(|e| panic!("{name} could not ship to the brain's face: {e}"));
    }

    /// Say a batch as Max at this tab, and ship it; its time.
    pub fn say(&mut self, batch: Batch) -> u64 {
        let record = self
            .tab
            .say(
                now(),
                &serde_json::to_string(&batch).expect("a batch is plain JSON"),
            )
            .expect("the tab reads back the batch it was just given as JSON");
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
                Fact::Draft(draft, DraftEvent::Send { text: words.id() }),
            ],
        })
    }

    /// The program `from` sends `text` to `session`: through Max's tab, as
    /// his words come, and attributed to itself in the same batch, so
    /// neither the agent nor the page takes them for his.
    pub fn notice(&mut self, session: TaskId, from: &str, text: &str) -> u64 {
        let at = self.tab.next();
        let draft = DeliveryId(at.event(0));
        let words = blocks(text);
        self.say(Batch {
            values: vec![words.clone()],
            facts: vec![
                Fact::Draft(draft, DraftEvent::Opened { session, at: None }),
                Fact::Draft(draft, DraftEvent::Send { text: words.id() }),
                Fact::Attributed(Attributed {
                    session: Thing {
                        source: Source::here(),
                        kind: "chat".into(),
                        name: session.to_string(),
                    },
                    entry: Some(at.event(1).to_string()),
                    whose: Whose {
                        who: Who::Program(from.into()),
                        evidence: "it said so as it sent them".into(),
                    },
                    by: Performer::Max,
                }),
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
        let Some(RowValue::Harness(row)) = self.row(FaceKey::Harness) else {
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

    /// Whether the brain has said its roles. It reads the role files once
    /// it is serving, and says them all at once, so its first view may
    /// hold none.
    pub fn has_roles(&self) -> bool {
        self.tab.view().is_some()
            && matches!(self.row(FaceKey::Harness), Some(RowValue::Harness(row))
                if row["roles"].as_array().is_some_and(|roles| !roles.is_empty()))
    }

    /// The role a role file named `name` defines.
    pub fn role(&self, name: &str) -> Option<RoleId> {
        self.harness_id("roles", "name", name)
    }

    /// The limb on the brain's machine, once the brain has defined it.
    fn local(&self) -> Option<LimbId> {
        self.tab.view()?;
        let Some(RowValue::Harness(row)) = self.row(FaceKey::Harness) else {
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
                    name: name_from(text, &self.names()),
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
                    name: name_from(text, &self.names()),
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
                    self.tab.down(down).unwrap_or_else(|missed| {
                        panic!(
                            "{}: one socket carries every step in order, yet {missed}",
                            self.name
                        )
                    });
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
                    let progress = self.tab.down(down).unwrap_or_else(|missed| {
                        panic!(
                            "{}: one socket carries every step in order, yet {missed}",
                            self.name
                        )
                    });
                    live.extend(progress.map(|progress| match progress {
                        Progress::Chunk(chunk) => chunk,
                        Progress::Piece(_) => {
                            panic!(
                                "{}: a link that states nothing it shows was sent a piece",
                                self.name
                            )
                        }
                    }));
                }
                Ok(_) => {}
                Err(tungstenite::Error::Io(e))
                    if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                Err(e) => panic!("{}: the link: {e}", self.name),
            }
        }
        live
    }

    /// What every task it knows is called.
    fn names(&self) -> BTreeSet<String> {
        (self.rows().into_values())
            .filter_map(|row| match row {
                RowValue::Task(t) => t["name"].as_str().map(str::to_string),
                _ => None,
            })
            .collect()
    }

    /// The rows held, each read.
    pub fn rows(&self) -> BTreeMap<FaceKey, RowValue> {
        let rows = &self.tab.view().expect("a view").rows;
        rows.iter().map(|(k, r)| (*k, read(r))).collect()
    }

    /// The row at `key`, read, if one is held.
    pub fn row(&self, key: FaceKey) -> Option<RowValue> {
        self.tab.view()?.rows.get(&key).map(read)
    }

    /// The chat: the only task in Max's scope.
    pub fn session(&self) -> Option<TaskId> {
        self.tab.view()?.rows.keys().find_map(|k| match k {
            FaceKey::Task(id) => Some(*id),
            _ => None,
        })
    }

    /// The task Max started: the one no task owns.
    pub fn root(&self) -> Option<TaskId> {
        self.tab.view()?;
        self.rows().into_iter().find_map(|(k, r)| match (k, r) {
            (FaceKey::Task(id), RowValue::Task(row)) if row["owner"].is_null() => Some(id),
            _ => None,
        })
    }

    /// Whether the task's first request has gone: it waits on the model,
    /// or a request of its has ended.
    pub fn under_way(&self, task: TaskId) -> bool {
        match self.row(FaceKey::Task(task)) {
            Some(RowValue::Task(row)) => {
                row["waiting"]["kind"] == "model" || !row["ended"].is_null()
            }
            _ => false,
        }
    }

    pub fn draft(&self, id: DeliveryId) -> Option<String> {
        match self.row(FaceKey::Draft(id))? {
            RowValue::Draft(row) => Some(row.text.unwrap_or_default()),
            _ => None,
        }
    }
}

fn random() -> [u8; 8] {
    let mut bytes = [0; 8];
    use std::io::Read as _;
    fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .unwrap_or_else(|e| panic!("a device's replica id needs /dev/urandom: {e}"));
    bytes
}

/// A tab's link to the face at `port`.
fn link(replica: ReplicaId, port: u16) -> Result<WebSocket<TcpStream>, String> {
    let tcp = TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    tcp.set_read_timeout(Some(Duration::from_millis(50)))
        .map_err(|e| e.to_string())?;
    let url = format!("ws://127.0.0.1:{port}/link?replica={replica}");
    let mut attempt = tungstenite::client::client(url.as_str(), tcp);
    loop {
        match attempt {
            Ok((socket, _)) => return Ok(socket),
            Err(tungstenite::HandshakeError::Interrupted(mid)) => attempt = mid.handshake(),
            Err(e) => return Err(format!("the link's handshake: {e}")),
        }
    }
}

/// A row the brain wrote, read: the brain writes only rows that read.
fn read(row: &FaceRow) -> RowValue {
    row.read()
        .unwrap_or_else(|e| panic!("the brain's row {} does not read: {e}", row.json()))
}
