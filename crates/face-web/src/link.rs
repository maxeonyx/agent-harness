//! A tab's link: its records in, its rows and the live progress it shows
//! out, cut to what its tab says it shows.
//!
//! **What a tab shows.** A tab on a build that offers it (`/wiring` says
//! `focus`) links with `&focus` and states its [`Focus`] as a numbered
//! [`Want`], first and on every change, with how far it holds each stream
//! it shows. Until its first, nothing is shipped. Each is answered with a
//! step naming it ([`Publisher::answer`]), so a tab that hears no answer
//! links again. Its rows are cut to it ([`Face::ship`]): a task's detail goes only
//! to the tab with that task's card open. While Max can't see the tab it is
//! sent only its standing and his queue, so it still learns what became of its
//! records and can notify him of what newly waits on him, and on showing a step of what changed while it was hidden. Live progress
//! goes only to a visible tab, for the streams of its open card, each piece
//! from the byte offset its tab holds. A link that states nothing (a tab on
//! a build before) is sent every row and every stream, as chunks.
//!
//! **What crosses.** JSON texts, one a message; to a tab whose link says
//! `&deflate`, deflated, all of a link's in one stream, a long one in
//! pieces if its tab can take them (`&deflate=pieces`), which show it that
//! the link brings something ([`harness_face_tab::deflate`]).
//!
//! **Waking.** A link sleeps until its tab speaks, the rows move on or a
//! stream grows ([`Wake`]); a thread per link reads its socket. A link
//! that ships nothing for [`KEEPALIVE`] ships an empty text message, which
//! the page reads as proof the link is alive; to a hidden tab, a ping
//! instead, which the browser answers without waking the page, and a link
//! that leaves two unanswered ends.
//!
//! **Cost.** Each link's [`Cost`] is in `/view`: bytes and steps shipped,
//! live bytes, rows held, and wants heard.

use std::collections::{BTreeMap, HashMap};
use std::io::{self, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use harness_core::attention::Focus;
use harness_core::call::{Caller, Owner};
use harness_core::id::{ReplicaId, TaskId};
use harness_core::live::Live as Chunk;
use harness_core::state::State;
use harness_face_tab::deflate::{Deflate, inflated};
use harness_face_tab::{Down, FaceKey, FaceRow, Piece, Progress, Running, Stream, Up, View};
use harness_substrate::{Hold, Live, Publisher};
use imbl::OrdMap;
use serde_json::{Value, json};
use tungstenite::protocol::Role;
use tungstenite::{Message, WebSocket};

use crate::live::Wake;
use crate::{Face, KEEPALIVE, Shown, Source, http};

/// How long a link waits for its tab's first frame, the rows it holds
/// (`&hold`) or what it shows (`&focus`), before it ends: a tab that
/// dropped after the handshake sends nothing more, and nothing else would
/// end the link. Twice [`KEEPALIVE`], room for a big Hold on a weak network
/// (132 kB took about 2 s measured).
const FIRST_WAIT: Duration = Duration::from_secs(8);

/// The most a tab's [`Hold`] inflates to: two hundred thousand rows'.
const HOLD_LIMIT: u64 = 16 << 20;

/// The most of a message in one frame to a tab that takes pieces: under a
/// second of a weak network (250 kbit/s).
const PIECE: usize = 16 << 10;

/// What one link has cost the face so far, for `/view`.
pub(crate) struct Cost {
    replica: ReplicaId,
    focus: Mutex<Option<Focus>>,
    folds: bool,
    bytes: AtomicU64,
    steps: AtomicU64,
    live: AtomicU64,
    rows: AtomicU64,
    wants: AtomicU64,
}

impl Cost {
    pub(crate) fn json(&self) -> Value {
        let n = |a: &AtomicU64| a.load(Ordering::Relaxed);
        json!({
            "replica": self.replica,
            "focus": *self.focus.lock().unwrap_or_else(|e| e.into_inner()),
            "folds": self.folds,
            "bytes": n(&self.bytes),
            "steps": n(&self.steps),
            "live_bytes": n(&self.live),
            "rows": n(&self.rows),
            "wants": n(&self.wants),
        })
    }
}

/// What a link knows of its tab.
struct Link {
    replica: ReplicaId,
    /// Whether it states what it shows: until it has, `focus` is `None` and
    /// nothing is shipped.
    states: bool,
    /// Whether its rows are folded: a tab that states what it shows and
    /// draws a folded root's summary (`&folds`).
    folds: bool,
    /// Whether it reads a task's trail in runs (`&trail`): a tab of a build
    /// before is sent each whole.
    trails: bool,
    /// Its messages' stream, if it reads one (`&deflate`).
    deflate: Option<Deflate>,
    /// The most of a message it takes in one frame.
    piece: usize,
    focus: Option<Focus>,
    /// The want the next step answers.
    wanted: Option<u64>,
    /// `None` until a resuming tab has said what it holds.
    publisher: Option<Publisher<FaceKey, FaceRow, harness_core::fact::Refusal>>,
    /// Whether the brain had not opened as it linked. Then every record of
    /// its goes nowhere, even once the brain has: one taken after others
    /// that were not would count them as in. The link ends once the brain
    /// opens, and the next ships them all.
    read_only: bool,
    published: Option<Arc<Shown>>,
    /// Bytes of each stream its tab holds.
    cursors: HashMap<Stream, usize>,
    shipped: Instant,
    pings: u32,
    cost: Arc<Cost>,
}

impl<S: Source> Face<S> {
    /// A tab's link: `?replica=<id>`; `&hold` from a tab that resumes, whose
    /// first frame is then the [`Hold`] of the rows it holds, so the view
    /// comes back as a step of what differs from them; and `&focus` from a
    /// tab that states what it shows.
    pub(crate) fn link(&self, mut stream: TcpStream, request: &http::Request) -> io::Result<()> {
        let replica = request
            .query("replica")
            .and_then(|p| p.parse::<ReplicaId>().ok());
        let (Some(replica), Some(key)) = (replica, &request.websocket_key) else {
            return http::refuse(&mut stream, "400 Bad Request", "expected ?replica=<id>");
        };
        http::accept_websocket(&mut stream, key)?;
        stream.set_read_timeout(None)?;
        let writer = stream.try_clone()?;
        let reader = WebSocket::from_raw_socket(stream, Role::Server, None);
        let mut tab = WebSocket::from_raw_socket(writer, Role::Server, None);
        let states = request.query("focus").is_some();
        let folds = states && request.query("folds").is_some();
        let cost = Arc::new(Cost {
            replica,
            focus: Mutex::new(None),
            folds,
            bytes: AtomicU64::new(0),
            steps: AtomicU64::new(0),
            live: AtomicU64::new(0),
            rows: AtomicU64::new(0),
            wants: AtomicU64::new(0),
        });
        let mut link = Link {
            replica,
            states,
            folds,
            trails: request.query("trail").is_some(),
            deflate: request.query("deflate").map(|_| Deflate::default()),
            piece: match request.query("deflate") {
                Some("pieces") => PIECE,
                _ => usize::MAX,
            },
            focus: None,
            wanted: None,
            publisher: match (request.query("hold"), states) {
                (Some(_), _) => None,
                // A tab that states what it shows is answered with steps.
                (None, true) => Some(Publisher::resume(Hold(BTreeMap::new()))),
                (None, false) => Some(Publisher::default()),
            },
            read_only: self.include.get().is_none(),
            published: None,
            cursors: HashMap::new(),
            shipped: Instant::now(),
            pings: 0,
            cost: Arc::clone(&cost),
        };
        let (wake, woken) = mpsc::channel();
        self.bell.listen(wake.clone());
        self.wiring.feed.listen(wake.clone());
        let id = self.costs.add(cost);
        let ended = thread::scope(|s| {
            s.spawn(move || hear(reader, wake));
            let ended = self.serve_link(&mut tab, &woken, &mut link);
            // Ends the reader's blocking read, so the scope can end.
            let _ = tab.get_ref().shutdown(Shutdown::Both);
            ended
        });
        self.costs.remove(id);
        ended
    }

    fn serve_link(
        &self,
        tab: &mut WebSocket<TcpStream>,
        woken: &Receiver<Wake>,
        link: &mut Link,
    ) -> io::Result<()> {
        let linked = Instant::now();
        loop {
            if link.read_only && self.include.get().is_some() || self.closed.load(Ordering::SeqCst)
            {
                return Ok(());
            }
            self.ship(tab, link)?;
            if link.shipped.elapsed() >= KEEPALIVE {
                link.shipped = Instant::now();
                if link.focus.as_ref().is_some_and(|f| !f.visible) {
                    if link.pings >= 2 {
                        return Ok(());
                    }
                    link.pings += 1;
                    tab.send(Message::Ping(Default::default()))
                        .map_err(io::Error::other)?;
                } else {
                    tab.send(Message::text("")).map_err(io::Error::other)?;
                }
            }
            let first = link.publisher.is_none() || link.states && link.focus.is_none();
            let until = if first {
                linked + FIRST_WAIT
            } else {
                link.shipped + KEEPALIVE
            };
            match woken.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(wake) => {
                    for wake in std::iter::once(wake).chain(woken.try_iter()) {
                        if !self.heard(link, wake)? {
                            return Ok(());
                        }
                    }
                }
                Err(RecvTimeoutError::Timeout) if first => {
                    let _ = writeln!(
                        io::stderr(),
                        "a link sent neither the rows its tab holds nor what it shows in {FIRST_WAIT:?}: the link ends"
                    );
                    return Ok(());
                }
                Err(RecvTimeoutError::Timeout) => {}
                // The bells and the reader hold senders while the link lives.
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
        }
    }

    /// Take in one wake: `false` if the link ends.
    fn heard(&self, link: &mut Link, wake: Wake) -> io::Result<bool> {
        let text = match wake {
            Wake::Shown | Wake::Live => return Ok(true),
            Wake::Gone | Wake::Tab(Message::Close(_)) => return Ok(false),
            Wake::Tab(Message::Pong(_)) => {
                link.pings = 0;
                return Ok(true);
            }
            Wake::Tab(Message::Text(text)) => text.to_string(),
            Wake::Tab(Message::Binary(bytes)) if link.publisher.is_none() => {
                inflated(&bytes, HOLD_LIMIT)?
            }
            Wake::Tab(_) => return Ok(true),
        };
        if link.publisher.is_none() {
            return Ok(match serde_json::from_str(&text) {
                Ok(hold) => {
                    link.publisher = Some(Publisher::resume(hold));
                    true
                }
                Err(e) => {
                    let start: String = text.chars().take(80).collect();
                    let _ = writeln!(
                        io::stderr(),
                        "a resuming link's first frame is not the rows its tab holds ({e}): {start:?}: the link ends"
                    );
                    false
                }
            });
        }
        Ok(match serde_json::from_str::<Up>(&text) {
            // Read-only, it goes nowhere, and stays pending in the tab.
            Ok(Up::Record(record)) if record.at.replica == link.replica => {
                if let Some(include) = self.include.get().filter(|_| !link.read_only) {
                    include(record);
                }
                true
            }
            Ok(Up::Want(want)) if link.states => {
                // A tab that moved its focus keeps text only of the streams
                // it says it holds: a card closed and opened again before
                // this link ships starts from what the tab holds, not from
                // where this link left it.
                if link.focus.as_ref() != Some(&want.want.focus) {
                    let held = &want.want.held;
                    link.cursors
                        .retain(|stream, _| held.iter().any(|(s, _)| s == stream));
                }
                for (stream, at) in want.want.held {
                    let at = usize::try_from(at).unwrap_or(usize::MAX);
                    link.cursors.entry(stream).or_insert(at);
                }
                if link.focus.as_ref() != Some(&want.want.focus) {
                    link.cost.wants.fetch_add(1, Ordering::Relaxed);
                    *link.cost.focus.lock().unwrap_or_else(|e| e.into_inner()) =
                        Some(want.want.focus.clone());
                }
                link.focus = Some(want.want.focus);
                link.wanted = Some(want.n);
                true
            }
            // A link speaks for its own replica, in the schema's words.
            _ => false,
        })
    }

    /// Ship what the tab lacks of what it shows: the rows if they moved on
    /// or it stated a new want, and the live progress it shows.
    fn ship(&self, tab: &mut WebSocket<TcpStream>, link: &mut Link) -> io::Result<()> {
        if link.states && link.focus.is_none() {
            return Ok(());
        }
        let Some(publisher) = &mut link.publisher else {
            return Ok(());
        };
        let shown = self.show().clone();
        let Some(shown) = shown else {
            return Ok(());
        };
        let moved = !link
            .published
            .as_ref()
            .is_some_and(|p| Arc::ptr_eq(p, &shown));
        if moved || link.wanted.is_some() {
            // A tab Max can't see is sent his queue alone, so only that is
            // derived for it.
            let hidden = link.focus.as_ref().is_some_and(|f| !f.visible);
            let mut rows;
            if hidden {
                let queue = FaceRow::new(&crate::view::queue(&shown.state));
                rows = OrdMap::unit(FaceKey::Queue, queue);
            } else {
                let open = (link.focus.as_ref().filter(|_| link.folds))
                    .map(|focus| shown.folds.reopened(&shown.state, focus));
                rows = self.unfolded(&shown, open.as_ref());
                // A task's detail goes only to the tab with its card open.
                if let Some(focus) = &link.focus {
                    let others: Vec<FaceKey> = (rows.keys())
                        .filter(
                            |key| matches!(key, FaceKey::Detail(task) if focus.task != Some(*task)),
                        )
                        .copied()
                        .collect();
                    for key in others {
                        rows.remove(&key);
                    }
                }
                if !link.trails {
                    rows = crate::view::whole_trails(&rows);
                }
                link.cost.rows.store(rows.len() as u64, Ordering::Relaxed);
            }
            let view = View {
                // A hidden tab may hold older rows than these: they are not
                // as of now to it until it is sent them all.
                as_of: match hidden {
                    true => shown.as_of.replica.origin(),
                    false => shown.as_of,
                },
                standing: shown
                    .standing
                    .get(&link.replica)
                    .cloned()
                    .unwrap_or_default(),
                rows,
            };
            if let Some(n) = link.wanted.take() {
                publisher.answer(n);
            }
            let down = match hidden {
                true => publisher.stand(view),
                false => publisher.publish(view),
            };
            if let Some(down) = down {
                link.cost.steps.fetch_add(1, Ordering::Relaxed);
                send(tab, link, &down)?;
            }
            link.published = Some(shown);
        }
        let Some(shown) = &link.published else {
            return Ok(());
        };
        let after = shown.as_of;
        for progress in self.progress(link) {
            let down = Down::Live(Live {
                after,
                live: progress,
            });
            send(tab, link, &down)?;
        }
        Ok(())
    }

    /// The live progress the tab lacks: for a tab that states what it
    /// shows, a piece of each stream of its open card while visible; for one
    /// that states nothing, every stream as chunks.
    fn progress(&self, link: &mut Link) -> Vec<Progress> {
        let feed = self.wiring.feed.lock();
        link.cursors.retain(|stream, _| {
            feed.running
                .get(&stream.running)
                .is_some_and(|(s, _)| s == stream)
        });
        let shows = link
            .focus
            .as_ref()
            .map(|focus| focus.task.filter(|_| focus.visible));
        let state = shows.flatten().map(|_| self.read());
        let mut out = Vec::new();
        for (stream, text) in feed.running.values() {
            if let Some(task) = shows {
                let watched = task.is_some_and(|task| {
                    state
                        .as_ref()
                        .is_some_and(|s| task_of(s, stream.running) == Some(task))
                });
                if !watched {
                    link.cursors.remove(stream);
                    continue;
                }
            }
            let at = link.cursors.entry(*stream).or_insert(0);
            // An offset past the text, or inside a character, is no place
            // in this stream: the tab is sent it from the start.
            if *at > text.len() || !text.is_char_boundary(*at) {
                *at = 0;
            }
            if *at == text.len() {
                continue;
            }
            let chunk = text[*at..].to_string();
            link.cost
                .live
                .fetch_add(chunk.len() as u64, Ordering::Relaxed);
            out.push(match shows {
                Some(_) => Progress::Piece(Piece {
                    stream: *stream,
                    at: *at as u64,
                    chunk,
                }),
                None => Progress::Chunk(match stream.running {
                    Running::Model(call) => Chunk::Model { call, chunk },
                    Running::Call(call) => Chunk::Call { call, chunk },
                }),
            });
            *at = text.len();
        }
        out
    }
}

/// The task whose card shows a stream: a request's task; the task a call was
/// made in, or its owner once passed up. No card shows the stream of a
/// call a program made, of which there can be a thousand.
fn task_of(state: &State, running: Running) -> Option<TaskId> {
    match running {
        Running::Model(call) => state.model_call(call).map(|r| r.call.task),
        Running::Call(call) => {
            let record = state.call(call)?;
            match (&record.owner, &record.call.caller) {
                (_, Caller::Program { .. }) => None,
                (Owner::Task(task), _) if !record.passed.is_empty() => Some(*task),
                (_, caller) => caller.task(),
            }
        }
    }
}

fn send(tab: &mut WebSocket<TcpStream>, link: &mut Link, down: &Down) -> io::Result<()> {
    let text = serde_json::to_string(down).expect("a view serialises");
    let messages = match &mut link.deflate {
        Some(deflate) => (deflate.frame(&text)?.chunks(link.piece))
            .map(|piece| Message::binary(piece.to_vec()))
            .collect(),
        None => vec![Message::text(text)],
    };
    for message in messages {
        link.cost
            .bytes
            .fetch_add(message.len() as u64, Ordering::Relaxed);
        link.shipped = Instant::now();
        tab.send(message).map_err(io::Error::other)?;
    }
    Ok(())
}

/// Read the tab's socket until it ends, handing each message to the link.
/// Only this thread reads; the link writes through its own handle.
fn hear(mut tab: WebSocket<TcpStream>, link: Sender<Wake>) {
    loop {
        match tab.read() {
            Ok(message) => {
                if link.send(Wake::Tab(message)).is_err() {
                    return;
                }
            }
            Err(_) => {
                let _ = link.send(Wake::Gone);
                return;
            }
        }
    }
}

/// Every open link's cost, by a number of its own.
#[derive(Default)]
pub(crate) struct Costs(Mutex<(u64, BTreeMap<u64, Arc<Cost>>)>);

impl Costs {
    fn add(&self, cost: Arc<Cost>) -> u64 {
        let mut costs = self.0.lock().unwrap_or_else(|e| e.into_inner());
        costs.0 += 1;
        let id = costs.0;
        costs.1.insert(id, cost);
        id
    }

    fn remove(&self, id: u64) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .1
            .remove(&id);
    }

    pub(crate) fn json(&self) -> Vec<Value> {
        let costs = self.0.lock().unwrap_or_else(|e| e.into_inner());
        costs.1.values().map(|c| c.json()).collect()
    }
}
