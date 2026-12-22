//! The harness's web face: Max's work as a map of tasks, each opening into
//! the log of what it did, served to every tab as a replica on the substrate.
//!
//! **Each tab is a replica.** The page runs `harness-face-tab` as wasm: the
//! tab's own log, kept in IndexedDB, and its replica of the rows this face
//! derives for it. One WebSocket per tab, `/link?replica=<id>`, carries the
//! substrate's `Up` and `Down` as JSON ([`link`]). What Max does is a
//! record at his tab: every `Up::Record` goes to the brain ([`Face::open`]),
//! which answers only with what it folds. So a refusal is in band, in the
//! tab's standing, beside the view that shows what he acted on; there is no
//! reply to a request, because there is no request.
//!
//! **Read-only until a brain opens.** A face serves before its brain opens
//! the database: while a build is checked (`harness-brain --check`, or a
//! candidate's gate), it shows what that build folded, and its `/wiring`
//! says `checking` and the build. A record a tab ships then goes nowhere,
//! so it stays in the tab, pending. Once the brain opens, each link opened
//! before ends, and its tab links again and ships what it held; if this
//! build never opens, its process ends, and the tab ships it to whichever
//! build serves next.
//!
//! **Rows.** After every fold the brain hands the face a [`Folded`]: the
//! state, the brain time it is as of, and every replica's standing. While a
//! tab is in Max's view the face derives the rows once ([`view::tasks`]: each task, what its card alone
//! shows, and its trail, one summary standing for each folded root's;
//! [`view::chrome`]: the queue, the harness, Max's drafts), and each link
//! ships its tab what changed of the rows it shows, then steps ([`link`]).
//! Nothing about a tab is kept here while it is away: a tab whose link says `&hold`
//! (`/wiring` says `hold`) first says which rows it holds, by digest, and
//! gets a step of what differs, from this process or a restarted one; a tab
//! that says nothing gets a whole view. Either way it then ships what the
//! standing does not include.
//!
//! **Live progress.** A running request's streamed text and a running
//! command's output are not facts; the brain puts them in a [`Feed`], and
//! each link forwards the pieces its tab shows and does not hold.
//!
//! **A context is read by entry range.** `/context/<entry>` is the context
//! ending at that entry, read off the fold ([`State::context`]) with the
//! bytes each entry names from the [`Source`], and when each response was
//! sent and ended and the context it was sent with, and, read for a task
//! (`?task=`), where each of its entries has versions. A query names which of
//! its entries (`range`): a tab asks for those after the start (`?after=`)
//! when it holds none, then for those after the last it holds, so a new entry costs its own bytes, and a compaction that
//! leaves that entry behind answers with the tail, marked as a reset. An
//! answer is bounded ([`bound`]): an entry's tool results past 32 KiB come
//! as their ends and a hole naming what was left out, whole from
//! `/entry/<entry>`, and an answer stops once its entries pass 96 KiB, so a
//! reader that wants more reads on from the last entry it got. Everything a
//! chat's log draws is searched at `/find/<task>`, and `/place/<task>/<entry>`
//! says where in it an entry is. The
//! root's system prompt and tools, drawn only when opened, come by
//! reference, fetched from `/value/<value>`. A task's context as it is now
//! is `/context/<task>`. Its mandate is `/mandate/<task>/<value>`, as
//! text: its row names the value, which an edit of the first message
//! changes. A call's input is `/input/<call>`: the rows name the call. The
//! calls a program made are `/calls/<run>`, and one of them whole
//! `/call/<call>` ([`ran`]). The
//! rows read no clock: a limit or a cap ships as the instant it lifts, and
//! the page's clock reads it. What the harness knows of outside things,
//! which no tab reads, is `/outside`.
//!
//! **Agent output is never stored.** Contexts, values, mandates, inputs,
//! pictures, images and finds are what agents, tools and Max
//! wrote: each goes out `no-store`, so no disk holds it but the brain's, neither the
//! browser's cache nor a proxy's (Caddy, the tunnel); and sandboxed, as the
//! type it names and nothing a browser sniffs ([`http::Body::Output`]). The
//! page keeps what its log shows, in memory, and draws agent text only as
//! text or through its sanitiser (`markdown` in `page/base.js`).
//!
//! **The map** is each task's legs (its `trail:<task>/<n>` rows), drawn from the
//! rows the tab already has (`page/map.js`): every live task is a big node
//! in the present row, its past rises above it as small dots, and what it
//! waits on hangs below.
//! The layout is composed: each life is a block, its dots on one upright
//! line and the blocks of the lives it started packed beside that line,
//! row by row, so a new dot changes its block and those above it, and the
//! rest at most slide. Rows are a layered graph's, the live work on one
//! band below the past. A start grows out of its maker in a taper, and a result
//! thins into its reader, each at a port on the dot's top or bottom, spread
//! evenly either side of the dot's own line (`page/layout.js`). The
//! nodes are drawn on one WebGL canvas (`page/blobs.js`) under the camera
//! that moves the rest (`page/camera.js`). A tap on a small dot opens
//! that chat at that leg, `#<task>@<entry>`.
//!
//! **Nothing runs while nothing shown changes.** The page reads the clock
//! in one place (`page/clock.js`), which wakes once, at the earliest instant
//! something shown flips: a label's next step, a fold falling due, the
//! link's deadline. Nothing polls. The map's layout is a function of its
//! graph, never of the clock, and the blobs' frame loop runs only while a
//! blob in view moves: a change out of view asks for no frame.
//!
//! A chat is found by what was said in it (`/find?q=<words>`), read off
//! the fold the same way.
//!
//! **Page reports.** An error the page hits (uncaught, or handled by showing
//! something else) is a [`PageReport`]: which tab, what it was trying to do,
//! and the error. The page's first script ships it as `POST /report`, not up
//! the link, since the errors that matter most are those that stop the link
//! or the page's own scripts from starting. A health sample (`health.js`:
//! what the tab holds and what it cost, as JSON) goes the same way, on each
//! hide and show and every 10 minutes while the tab is seen. The face stamps
//! each with its own clock and hands it to [`Wiring::report`]; the brain
//! decides what becomes of it.
//!
//! The box takes dictation too ([`Dictation`]): the page's microphone,
//! relayed to Anthropic's speech-to-text endpoint, the transcript arriving in
//! the box as editable text.
//!
//! **What fills his window goes with his words.** A picture on a chat's page,
//! or a page an agent built, opens over the chat with the same box under it
//! (`page/closeup.js`), and what he says is on what was open as each sentence
//! began (`page/cut.js`, [`looking`]). Text needs none of it: his words
//! there say which part they mean. A built page is one on `pages.` beside the
//! face's own name. It runs in a sandboxed frame, of another origin and, by
//! the document's `Origin-Agent-Cluster`, another process, so it can neither
//! reach the face nor hold it up. All the face takes from it is
//! `parent.postMessage({ showing: "4. Move the cache" }, "*")`: what he is on
//! now, shown and sent as text.
//!
//! Transport is std's TCP, plain HTTP on loopback behind a proxy that
//! terminates TLS ([`serve`]), one static page and the tab's wasm, built
//! from `harness-face-tab` by this crate's build script; the sockets are
//! WebSockets (tungstenite, without its TLS).
//!
//! **One build per page.** The document (`/`) is never stored by a browser
//! or a proxy. The modules it runs, `page/*.js`, are served under its
//! build, `/page/<build>/<name>`, and stored
//! forever: the build is a hash of the page's files and the wasm, so a
//! change to any of them is a new path, and a module's relative imports all
//! come from the build the document named. The tab's wasm and the fonts,
//! most of the bytes and seldom changed, are named for their own bytes
//! instead, `/page/files/<name>`, so a device that has them keeps them from
//! build to build. A build that is not the one
//! served now is not found, so `/wiring` names the build served now, and a
//! tab on another reloads onto it once that loses nothing (`page/tab.js`).
//! Only what the browser itself holds an identity
//! by keeps a fixed path, unstored: the service worker (`/page/sw.js`), the
//! web app manifest (`/page/manifest.webmanifest`) and its icon
//! (`/icon.png`).
//!
//! **A connection that hangs costs seconds, not the page.** One can be taken
//! and never answered, and a browser waits half a minute on it. What the page
//! reads goes through its service worker, which asks again on another
//! (`page/sw.js`), and a socket that isn't open in time is made again (`dial`
//! in `page/tab.js`). A page that couldn't load one of its files opens again
//! (`openAgain` in `page/head.html`). Max's words are safe to ship twice: a
//! record is known by its replica and time.
//!
//! **The page is built** (`build.rs`, by `rollup.config.mjs`): each module
//! of `src/page` stays the file it is, its components are Svelte 5's, and
//! the npm packages it imports (`package.json`, pinned by
//! `package-lock.json`, installed with their scripts off) are bundled into
//! files beside the modules, one a package. The page loads from no other host:
//! mermaid, the largest, is one file of the build, loaded the first time a
//! chat draws a diagram (`diagram` in `page/base.js`). The modules import one
//! another in circles, so one's top-level code may use only `base.js`, the
//! packages it imports and other modules' `function` declarations: anything
//! else is not initialised yet (`Cannot access 'x' before initialization`).
//!
//! # Dictation
//!
//! One press of the microphone. The page streams PCM to the face, which relays it with the login's token, since the page must never hold it. Nothing reaches the brain from the relay: the transcript lands in the box as typed text does, and is saved as the draft like it. Pressing send while dictating stops the dictation and stages the text; a second press sends it once the final text is in (`dictation.then`, `finishDictation`). The send itself is drawn in the brain's "A real turn".
//!
//! ```mermaid
//! ---
//! title: "Dictation: one press of the microphone"
//! ---
//! sequenceDiagram
//!   participant page as Max's page
//!   participant face as Face
//!   participant api as Anthropic voice_stream
//!   participant brain as The brain
//!   page->>page: Max presses the microphone: the page makes 16-bit PCM<br/>compose.js dictate: getUserMedia, an AudioWorklet
//!   page->>face: Open the dictation socket<br/>/dictation?rate=Hz: Face::dictate
//!   Note over page: What the microphone hears while the socket opens is held, and sent first once it is open
//!   face->>api: Open the speech stream with the login's token, and keep it alive<br/>Dictation::relay, session, connect: wss, KeepAlive
//!   face-->>page: Listening
//!   loop Until Max stops
//!     page->>face: A tenth of a second of PCM
//!     face->>api: The same chunk
//!     api-->>face: The whole session's text so far<br/>TranscriptText
//!     face-->>page: What changed, as edits: at, cut, put<br/>Transcript::session, a word-level diff
//!     Note over page: The edits go in where dictation began, at the caret, keeping Max's own edits<br/>applyEdits
//!   end
//!   Note over face,api: A session the endpoint drops is replaced,<br/>up to 3 times, and the new one is sent<br/>the same sound again, trying to reach<br/>the endpoint for half a minute<br/>Press::restart
//!   page->>page: Max stops: the worklet gives the sound it still holds, and the microphone is released<br/>stopDictation, endSound
//!   page->>face: That sound, then the stop
//!   face->>api: No more audio<br/>CloseStream
//!   api-->>face: The final text<br/>TranscriptText, then TranscriptStreamEnd
//!   face-->>page: Final, and whether the text is whole: the page says so if it isn't, and closes the socket<br/>Press::last, finishDictation
//!   page->>brain: The text is saved as a draft, 600 ms after the last change<br/>Draft Text record: compose.js edit, save. A chat not yet started keeps it in the tab instead
//! ```

mod bound;
mod dictation;
mod find;
mod http;
mod link;
mod live;
mod ran;
mod range;
mod sheet;
mod view;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, ErrorKind, Write};
use std::iter;
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, RwLock, RwLockReadGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use harness_core::attention::Folds;
use harness_core::context::{Entry, EntryId, Note, Rendered, Role};
use harness_core::delivery::{Content, Delivery, Prompt};
use harness_core::fact::Refusal;
use harness_core::id::{ReplicaId, TaskId, Time, Timestamp, ValueId};
use harness_core::model_call::ModelCall;
use harness_core::schema::Record;
use harness_core::state::{Delivered, State};
use harness_core::task::Task;
use harness_face_tab::{FaceKey, FaceRow};
use harness_program::history;
use harness_program::looking::{self, By};
use harness_substrate::Standing;
use imbl::OrdMap;
use serde::de::IgnoredAny;
use serde_json::{Value, json};
use tungstenite::WebSocket;

pub use dictation::Dictation;
use dictation::Socket;
use http::Body;
pub use live::{Feed, Running};
use ran::Ran;
use range::Range;
pub use view::{chrome, describe, tasks};

/// Where a face reads the values the facts name. A face never writes.
pub trait Source: Send + Sync + 'static {
    /// A value's bytes, if stored.
    fn value(&self, id: ValueId) -> Option<Vec<u8>>;
}

/// What a face is wired to.
pub struct Wiring {
    pub dictation: Option<Dictation>,
    /// The claude.ai login Max signs in to from the page (`/login`).
    pub login: Option<harness_provider::Login>,
    /// Live progress, from whoever runs things.
    pub feed: Feed,
    /// The text of what was said, which `/find` searches, shared with the
    /// brain's `history` set.
    pub index: Arc<harness_program::history::Index>,
    /// Whether the brain is storing a record, which a full disk or a locked
    /// database can hold up for as long as it lasts.
    pub storing: Storing,
    /// The models on offer, newest first ([`harness_provider::Client::models`]),
    /// which Max chooses a chat's from.
    pub models: harness_provider::Offered,
    /// The commit the brain was built from, `+dirty` if the tree had
    /// changes.
    pub source: String,
    /// Where to read the page's files from on each request, a build of the
    /// page (`rollup.config.mjs`) such as a watch build writes, so a rebuild
    /// shows on reload; `None` serves the ones built in.
    pub page: Option<PathBuf>,
    /// Where each report from the page goes.
    pub report: Box<dyn Fn(PageReport) + Send + Sync>,
}

/// Since when the brain has been storing a record, while it is. Everything
/// else it does waits meanwhile, so only the face can say so.
#[derive(Clone, Default)]
pub struct Storing(Arc<Mutex<Option<Instant>>>);

impl Storing {
    /// Do `store`, which stores a record.
    pub fn during<T>(&self, store: impl FnOnce() -> T) -> T {
        *self.since() = Some(Instant::now());
        let stored = store();
        *self.since() = None;
        stored
    }

    fn seconds(&self) -> Option<u64> {
        self.since().map(|since| since.elapsed().as_secs())
    }

    fn since(&self) -> MutexGuard<'_, Option<Instant>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// What a tab reported, stamped with the face's clock as it arrived: all
/// text, as the page wrote it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageReport {
    /// The tab's replica id, or `unknown` before it had one.
    pub tab: String,
    pub at: Timestamp,
    pub what: Reported,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reported {
    /// An error, and what the page was trying to do.
    Error { doing: String, error: String },
    /// A health sample: a JSON object, at most the request head's 16 KiB.
    Health(serde_json::Map<String, Value>),
}

/// One line, however many lines the page's words run to.
impl fmt::Display for PageReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let line = |s: &str| s.replace(|c: char| c.is_control(), " ");
        let (tab, at) = (line(&self.tab), self.at.0);
        match &self.what {
            Reported::Error { doing, error } => write!(
                f,
                "page error in tab {tab} at {at} while {}: {}",
                line(doing),
                line(error)
            ),
            Reported::Health(sample) => {
                write!(
                    f,
                    "page health in tab {tab} at {at}: {}",
                    Value::Object(sample.clone())
                )
            }
        }
    }
}

/// What the brain hands the face after each fold.
pub struct Folded {
    pub state: State,
    /// The brain's time the state is as of: its head.
    pub as_of: Time,
    /// How far the brain has included each replica it holds records of.
    pub standing: BTreeMap<ReplicaId, Standing<Refusal>>,
}

/// A face over one brain: follows its folds and serves the page.
///
/// Only the follower writes `state` and `shown`; links read them alongside
/// one another. Nothing reads the store while holding either lock.
pub struct Face<S> {
    source: S,
    wiring: Wiring,
    state: RwLock<State>,
    shown: Mutex<Option<Arc<Shown>>>,
    /// Where each tab's records go once the brain opens ([`Face::open`]).
    include: OnceLock<Include>,
    /// Whether another brain serves now ([`Face::close`]).
    closed: AtomicBool,
    /// The dictations being relayed.
    dictating: AtomicUsize,
    /// Rung when the rows move on, and when the face opens or closes.
    bell: live::Bell,
    /// What each open link has cost.
    costs: link::Costs,
    /// What deriving the rows has cost.
    derived: Mutex<Derived>,
    /// What reads found of the big entries they served most recently.
    cut: bound::Recent,
    /// The names [`Face::say_rebindable`] has said.
    rebindable: Mutex<BTreeSet<String>>,
}

/// How many names [`Face::say_rebindable`] says, since whoever sends them can
/// make up any number.
const REBINDABLE: usize = 32;

/// What deriving the rows has cost: how many times it was done, and the last
/// time's and every time's microseconds.
#[derive(Clone, Copy, Default, serde::Serialize)]
struct Derived {
    times: u64,
    last_us: u64,
    total_us: u64,
}

/// Where a tab's records go: the brain, which states that the tab is Max's
/// if it is new to it, includes the record, and answers with a later
/// [`Folded`].
pub type Include = Box<dyn Fn(Record) + Send + Sync>;

/// What every link publishes from: the state, its folds, and its rows with
/// each folded root's summary in place of the rows it folds. The rows are
/// derived and serialised once, when a link first ships them or a script
/// looks ([`Face::unfolded`]), so while Max can see no tab they cost nothing,
/// and a link's copy of them is a copy of `Arc`s. The rows folded away are
/// derived for whoever shows them.
struct Shown {
    as_of: Time,
    state: State,
    folds: Folds,
    rows: OnceLock<OrdMap<FaceKey, FaceRow>>,
    standing: BTreeMap<ReplicaId, Standing<Refusal>>,
}

/// How long a link stays quiet before it ships a keepalive: an empty text
/// message, which the page reads as proof the link is alive.
pub const KEEPALIVE: Duration = Duration::from_secs(4);
impl<S: Source> Face<S> {
    /// A face that dictates and shows live progress as `wiring` allows,
    /// read-only until [`Face::open`].
    pub fn with(source: S, wiring: Wiring) -> Arc<Face<S>> {
        Arc::new(Face {
            source,
            wiring,
            state: RwLock::new(State::default()),
            shown: Mutex::new(None),
            include: OnceLock::new(),
            closed: AtomicBool::new(false),
            dictating: AtomicUsize::new(0),
            bell: live::Bell::default(),
            costs: link::Costs::default(),
            derived: Mutex::new(Derived::default()),
            cut: bound::Recent::default(),
            rebindable: Mutex::default(),
        })
    }

    /// Another brain serves now: each link ends, so its tab reconnects to
    /// it, and [`serve`] takes no connection after the next. Each dictation
    /// being relayed runs on to its end.
    pub fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        self.bell.ring(|| live::Wake::Shown);
    }

    /// How many dictations are being relayed.
    pub fn dictating(&self) -> usize {
        self.dictating.load(Ordering::SeqCst)
    }

    /// The brain has opened: each tab's records go to `include` from now
    /// on, and each link opened before ends, so its tab ships what it held.
    pub fn open(&self, include: Include) {
        let _ = self.include.set(include);
        self.bell.ring(|| live::Wake::Shown);
    }

    /// Follow the brain's folds until it stops sending them, showing the last
    /// of those that queue. Between them it wakes when the next finished work
    /// falls due to fold ([`Folds::next`]), at the minute after, and shows
    /// the state it holds again.
    pub fn follow(&self, folds: Receiver<Folded>) {
        let mut wake: Option<Instant> = None;
        loop {
            let next = match wake {
                None => folds.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(at) => folds.recv_timeout(at.saturating_duration_since(Instant::now())),
            };
            let (as_of, standing) = match next {
                Ok(mut folded) => {
                    if let Some(last) = folds.try_iter().last() {
                        folded = last;
                    }
                    *self.state.write().unwrap_or_else(|e| e.into_inner()) = folded.state;
                    (folded.as_of, folded.standing)
                }
                Err(RecvTimeoutError::Timeout) => match self.show().clone() {
                    Some(shown) => (shown.as_of, shown.standing.clone()),
                    None => continue,
                },
                Err(RecvTimeoutError::Disconnected) => return,
            };
            let due = self.fold(as_of, standing);
            wake = due.map(|due| {
                const MINUTE: i64 = 60_000;
                let at = (due.0 + MINUTE - 1).div_euclid(MINUTE) * MINUTE;
                let ms = u64::try_from(at - now().0).unwrap_or(0);
                Instant::now() + Duration::from_millis(ms)
            });
        }
    }

    /// Show the state held, with its folds at this instant: when the next
    /// fold falls due, if any does.
    fn fold(
        &self,
        as_of: Time,
        standing: BTreeMap<ReplicaId, Standing<Refusal>>,
    ) -> Option<Timestamp> {
        let state = self.read().clone();
        let folds = Folds::of(&state, now());
        let next = folds.next;
        *self.show() = Some(Arc::new(Shown {
            as_of,
            state,
            folds,
            rows: OnceLock::new(),
            standing,
        }));
        self.bell.ring(|| live::Wake::Shown);
        next
    }

    /// The rows of `shown` with each folded root's summary in place of the
    /// rows it folds.
    fn derive(&self, shown: &Shown) -> OrdMap<FaceKey, FaceRow> {
        let deriving = Instant::now();
        let (state, value) = (&shown.state, |id| self.source.value(id));
        let mut rows = view::tasks(state, &value, |t| !shown.folds.of.contains_key(&t));
        rows.extend(view::summaries(state, &value, &shown.folds));
        rows.extend(view::chrome(
            state,
            &value,
            &self.wiring.models.now(),
            &self.wiring.source,
        ));
        let rows = (rows.iter())
            .map(|(key, row)| (*key, FaceRow::new(row)))
            .collect();
        let took = u64::try_from(deriving.elapsed().as_micros()).unwrap_or(u64::MAX);
        let mut derived = self.derived.lock().unwrap_or_else(|e| e.into_inner());
        derived.times += 1;
        derived.last_us = took;
        derived.total_us = derived.total_us.saturating_add(took);
        rows
    }

    /// The rows of `shown` with the folded roots in `open` unfolded, or with
    /// every one if it is `None`.
    fn unfolded(&self, shown: &Shown, open: Option<&BTreeSet<TaskId>>) -> OrdMap<FaceKey, FaceRow> {
        let opens = |root: &TaskId| open.is_none_or(|open| open.contains(root));
        let mut rows = shown.rows.get_or_init(|| self.derive(shown)).clone();
        if shown.folds.roots.keys().any(opens) {
            let value = |id| self.source.value(id);
            let of = |t| shown.folds.of.get(&t).is_some_and(opens);
            let away = view::tasks(&shown.state, &value, of);
            rows.extend((away.iter()).map(|(key, row)| (*key, FaceRow::new(row))));
        }
        rows
    }

    /// The build the page's files make now: a hash of every one of them,
    /// read now from [`Wiring::page`] if it says where, otherwise of the ones
    /// built in, hashed once.
    fn build(&self) -> io::Result<String> {
        static BUILT_IN: OnceLock<String> = OnceLock::new();
        let Some(dir) = &self.wiring.page else {
            return Ok(BUILT_IN.get_or_init(|| hashed(PAGE)).clone());
        };
        let mut names = std::fs::read_dir(dir)?
            .map(|e| Ok(e?.file_name().to_string_lossy().into_owned()))
            .filter(|n| !n.as_ref().is_ok_and(|n: &String| n.starts_with('.')))
            .collect::<io::Result<Vec<String>>>()?;
        names.sort();
        let files = names
            .iter()
            .map(|n| Ok((n.as_str(), self.page_file(n)?)))
            .collect::<io::Result<Vec<_>>>()?;
        Ok(hashed(files))
    }

    /// The tab's name under `/page/files/`, which changes with its bytes.
    fn tab_name(&self) -> io::Result<String> {
        static BUILT_IN: OnceLock<String> = OnceLock::new();
        let name = |tab: &[u8]| format!("tab.{}.wasm", hashed(tab));
        let tab = self.page_file(TAB)?;
        Ok(match tab {
            Cow::Borrowed(tab) => BUILT_IN.get_or_init(|| name(tab)).clone(),
            Cow::Owned(tab) => name(&tab),
        })
    }

    /// One of the page's files, by its name in `page/`: from disk, read now,
    /// if [`Wiring::page`] says where; otherwise as built in.
    fn page_file(&self, name: &str) -> io::Result<Cow<'static, [u8]>> {
        let missing = || io::Error::new(ErrorKind::NotFound, format!("no page file {name}"));
        match &self.wiring.page {
            // Only a name in the directory, never a path out of it.
            Some(dir) if !name.contains('/') && !name.starts_with('.') => {
                std::fs::read(dir.join(name))
                    .map(Cow::Owned)
                    .map_err(|e| io::Error::new(e.kind(), format!("page file {name}: {e}")))
            }
            Some(_) => Err(missing()),
            None => PAGE
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, bytes)| Cow::Borrowed(*bytes))
                .ok_or_else(missing),
        }
    }

    /// One of the page's files that the document is joined from, as text.
    fn page_text(&self, name: &str) -> io::Result<String> {
        String::from_utf8(self.page_file(name)?.into_owned()).map_err(|_| {
            io::Error::new(
                ErrorKind::InvalidData,
                format!("page file {name} is not UTF-8"),
            )
        })
    }

    /// Serve one connection: read its request, answer it.
    fn handle(&self, stream: TcpStream) -> io::Result<()> {
        let (request, mut stream) = http::read_request(stream)?;
        if request.sent_by_another_site() {
            return http::refuse(
                &mut stream,
                "403 Forbidden",
                "only the face's own page is answered",
            );
        }
        if let Some(host) = request.rebindable() {
            self.say_rebindable(host, &request.path);
            return http::refuse(
                &mut stream,
                "403 Forbidden",
                "over plain HTTP the harness answers localhost and addresses, not this name: open it there, or over HTTPS",
            );
        }
        if request.post {
            return self.act(&mut stream, &request);
        }
        match request.path.as_str() {
            "/" => match self.build().and_then(|build| {
                let document = DOCUMENT
                    .iter()
                    .map(|name| self.page_text(name))
                    .collect::<io::Result<String>>()?;
                Ok(document
                    .replace("{build}", &build)
                    .replace("{wasm}", &self.tab_name()?))
            }) {
                Ok(document) => {
                    // A process of its own: a page an agent built, open in a
                    // frame of it (closeup.js), can be stuck and hold up
                    // nothing here.
                    let extra = "Origin-Agent-Cluster: ?1\r\n";
                    let html = "text/html; charset=utf-8";
                    http::respond_with(&mut stream, html, document.as_bytes(), Body::Now, extra)
                }
                Err(e) => http::refuse(&mut stream, "500 Internal Server Error", &e.to_string()),
            },
            "/page/sw.js" => match self.page_file("sw.js") {
                Ok(bytes) => {
                    // It serves the page at `/`, above its own path.
                    let extra = "Service-Worker-Allowed: /\r\n";
                    http::respond_with(&mut stream, JS, &bytes, Body::Now, extra)
                }
                Err(e) => http::refuse(&mut stream, "500 Internal Server Error", &e.to_string()),
            },
            "/page/manifest.webmanifest" => match self.page_file("manifest.webmanifest") {
                Ok(bytes) => {
                    http::respond(&mut stream, "application/manifest+json", &bytes, Body::Now)
                }
                Err(e) => http::refuse(&mut stream, "500 Internal Server Error", &e.to_string()),
            },
            "/icon.png" => http::respond(&mut stream, "image/png", ICON, Body::Now),
            "/wiring" => {
                let checking = self.include.get().is_none().then_some(&self.wiring.source);
                let can = json!({
                    "build": self.build().ok(),
                    "hold": true,
                    "focus": true,
                    "folds": true,
                    "trail": true,
                    "deflate": true,
                    "checking": checking,
                    "storing_for": self.wiring.storing.seconds(),
                    "dictation": self.wiring.dictation.is_some(),
                });
                http::respond(
                    &mut stream,
                    "application/json",
                    can.to_string().as_bytes(),
                    Body::Now,
                )
            }
            "/view" => self.view(&mut stream),
            "/outside" => {
                let outside = view::outside(&self.read(), now());
                http::respond(
                    &mut stream,
                    "application/json",
                    outside.to_string().as_bytes(),
                    Body::Now,
                )
            }
            "/used" => {
                let used = view::used(&self.read().clone());
                http::respond(
                    &mut stream,
                    "application/json",
                    used.to_string().as_bytes(),
                    Body::Now,
                )
            }
            "/words" => {
                let held = view::held(&self.read(), &|id| self.source.value(id));
                http::respond(
                    &mut stream,
                    "application/json",
                    held.to_string().as_bytes(),
                    Body::Now,
                )
            }
            "/link" => self.link(stream, &request),
            "/dictation" => self.dictate(stream, &request),
            "/find" => {
                let query = find::decode(request.query("q").unwrap_or(""));
                let shown = self.show().clone();
                let folded = shown.map(|s| s.folds.of.clone()).unwrap_or_default();
                let state = self.read().clone();
                let found = find::find(&self.wiring.index, &state, &folded, &query, &|id| {
                    self.source.value(id)
                });
                http::respond(
                    &mut stream,
                    "application/json",
                    found.to_string().as_bytes(),
                    Body::Output,
                )
            }
            path => {
                if let Some((build, name)) =
                    path.strip_prefix("/page/").and_then(|p| p.split_once('/'))
                {
                    let kind = match name.rsplit_once('.') {
                        Some((_, "js")) => JS,
                        Some((_, "wasm")) => "application/wasm",
                        Some((_, "woff2")) => "font/woff2",
                        _ => return http::not_found(&mut stream),
                    };
                    let now = match self.build() {
                        Ok(now) => now,
                        Err(e) => {
                            let why = e.to_string();
                            return http::refuse(&mut stream, "500 Internal Server Error", &why);
                        }
                    };
                    let file = match build {
                        "files" if self.tab_name().is_ok_and(|tab| name == tab) => {
                            self.page_file(TAB)
                        }
                        "files" if kind != JS => self.page_file(name),
                        _ if build == now => self.page_file(name),
                        _ => return http::not_found(&mut stream),
                    };
                    return match file {
                        Ok(bytes) => http::respond(&mut stream, kind, &bytes, Body::Page),
                        Err(_) => http::not_found(&mut stream),
                    };
                }
                if let Some(task) = path.strip_prefix("/find/") {
                    let query = find::decode(request.query("q").unwrap_or(""));
                    return self.find_in(&mut stream, task, &query, request.query("head"));
                }
                if let Some(at) = path.strip_prefix("/place/") {
                    return self.place(&mut stream, at, request.query("head"));
                }
                if let Some(at) = path.strip_prefix("/image/") {
                    return self.image(&mut stream, at);
                }
                if let Some(at) = path.strip_prefix("/picture/") {
                    return self.picture(&mut stream, at);
                }
                if let Some(at) = path.strip_prefix("/context/") {
                    let mut task = None;
                    let params = request.params().filter(|(name, value)| match *name {
                        "task" => {
                            task = Some(
                                value
                                    .parse::<TaskId>()
                                    .map_err(|e| format!("task={value}: {e}")),
                            );
                            false
                        }
                        _ => true,
                    });
                    let range = Range::parse(params);
                    let (range, task) = match (range, task.transpose()) {
                        (Ok(range), Ok(task)) => (range, task),
                        (Err(why), _) | (_, Err(why)) => {
                            return http::refuse(&mut stream, "400 Bad Request", &why);
                        }
                    };
                    let head = at.parse().ok().or_else(|| {
                        let task = at.parse().ok()?;
                        self.read().task(task)?.head()
                    });
                    return match head {
                        Some(head) => self.context(&mut stream, head, &range, task),
                        None => http::not_found(&mut stream),
                    };
                }
                if let Some(at) = path.strip_prefix("/entry/") {
                    return self.entry(&mut stream, at);
                }
                if let Some(at) = path.strip_prefix("/value/") {
                    return match at.parse().ok().and_then(|id| self.source.value(id)) {
                        Some(bytes) => http::respond(
                            &mut stream,
                            "text/plain; charset=utf-8",
                            &bytes,
                            Body::Output,
                        ),
                        None => http::not_found(&mut stream),
                    };
                }
                if let Some(at) = path.strip_prefix("/mandate/") {
                    let read = |id| self.source.value(id);
                    let at = at.split_once('/');
                    let at = at.and_then(|(t, v)| Some((t.parse().ok()?, v.parse().ok()?)));
                    let text = at.and_then(|(t, v)| view::mandate(&self.read(), &read, t, v));
                    return match text {
                        Some(m) => http::respond(
                            &mut stream,
                            "text/plain; charset=utf-8",
                            m.as_bytes(),
                            Body::Output,
                        ),
                        None => http::not_found(&mut stream),
                    };
                }
                // A call's input, which an agent wrote: the rows name the
                // call, and whoever shows it reads it.
                if let Some(at) = path.strip_prefix("/input/") {
                    let read = |id| self.source.value(id);
                    let text = (at.parse().ok()).and_then(|c| view::input(&self.read(), &read, c));
                    return match text {
                        Some(i) => http::respond(
                            &mut stream,
                            "application/json; charset=utf-8",
                            i.as_bytes(),
                            Body::Output,
                        ),
                        None => http::not_found(&mut stream),
                    };
                }
                if let Some(at) = path.strip_prefix("/calls/") {
                    return self.calls(&mut stream, at, &request);
                }
                if let Some(at) = path.strip_prefix("/call/") {
                    return self.call(&mut stream, at);
                }
                // A tab on a build before versions came inline reads them
                // here on each head move: it is told none, rather than
                // failing, until it reloads onto this build. Deleted once
                // this build has been live through one relaunch.
                if path.starts_with("/versions/") {
                    return http::respond(&mut stream, "application/json", b"{}", Body::Output);
                }
                http::not_found(&mut stream)
            }
        }
    }

    /// Say, once for each `host`, that a request to it was refused, as one a
    /// page Max visits could have sent ([`http::Request::rebindable`]).
    fn say_rebindable(&self, host: &str, path: &str) {
        let mut said = self.rebindable.lock().unwrap_or_else(|e| e.into_inner());
        if said.len() < REBINDABLE && said.insert(host.to_owned()) {
            let _ = writeln!(
                io::stderr(),
                "harness-brain: the face refused {host:?}, asked for {path:?}: DNS decides what the name \
                 means, and no browser says its page came over HTTPS"
            );
        }
    }

    /// A POST: what the page's script does, other than over its link, that
    /// changes something. Only the page's own script and form can POST, so
    /// nothing it embeds, like an agent's `<img>`, can.
    fn act(&self, stream: &mut impl Write, request: &http::Request) -> io::Result<()> {
        match request.path.as_str() {
            // An error in a tab, into the brain's log: sent here rather
            // than up the link, as the link may be what failed.
            "/report" => {
                let field = |name| request.query(name).map(find::decode);
                let what = match (field("doing"), field("error"), field("health")) {
                    (Some(doing), Some(error), None) => Some(Reported::Error { doing, error }),
                    (None, None, Some(sample)) => {
                        serde_json::from_str(&sample).ok().map(Reported::Health)
                    }
                    _ => None,
                };
                let (Some(tab), Some(what)) = (field("tab"), what) else {
                    return http::refuse(
                        stream,
                        "400 Bad Request",
                        "expected ?tab=<replica>&doing=<what>&error=<why> or ?tab=<replica>&health=<JSON object>",
                    );
                };
                (self.wiring.report)(PageReport {
                    tab,
                    at: now(),
                    what,
                });
                http::respond(stream, "text/plain", b"", Body::Now)
            }
            // A sign-in: posted from a tab of its own, `/login` begins one
            // and sends the tab on to claude.ai; then `?code=CODE` finishes
            // it with what claude.ai showed. Only Max reaches the face.
            "/login" => {
                let Some(login) = &self.wiring.login else {
                    return http::not_found(stream);
                };
                let done = match request.query("code").map(find::decode) {
                    None => login.begin().map(|url| http::redirect(stream, &url)),
                    Some(code) => login
                        .finish(&code)
                        .map(|()| http::respond(stream, "text/plain", b"Signed in.", Body::Now)),
                };
                match done {
                    Ok(sent) => sent,
                    Err(e) => http::refuse(stream, "400 Bad Request", &e.to_string()),
                }
            }
            _ => http::not_found(stream),
        }
    }

    /// Every row as of the last fold, by key, for a script that only looks,
    /// with what deriving them costs and what each link costs.
    fn view(&self, stream: &mut impl Write) -> io::Result<()> {
        #[derive(serde::Serialize)]
        struct Rows {
            as_of: Time,
            rows: OrdMap<FaceKey, FaceRow>,
            /// Each folded root: how many tasks it folds, and whether it
            /// folded unshown.
            folds: BTreeMap<String, Value>,
            derived: Derived,
            links: Vec<Value>,
        }
        let shown = self.show().clone();
        let rows = shown.as_deref().map(|s| (s, self.unfolded(s, None)));
        let derived = *self.derived.lock().unwrap_or_else(|e| e.into_inner());
        let view = rows.map(|(s, rows)| Rows {
            as_of: s.as_of,
            rows,
            folds: (s.folds.roots.iter())
                .map(|(root, f)| (root.to_string(), json!({"tasks": f.tasks, "new": f.new})))
                .collect(),
            derived,
            links: self.costs.json(),
        });
        let body = serde_json::to_vec(&view).expect("rows and times serialise");
        http::respond(stream, "application/json", &body, Body::Now)
    }

    /// The dictation socket: `?rate=<Hz>` of the page's PCM.
    fn dictate(&self, mut stream: impl Socket, request: &http::Request) -> io::Result<()> {
        let (Some(dictation), Some(key)) = (&self.wiring.dictation, &request.websocket_key) else {
            return http::not_found(&mut stream);
        };
        let rate = request.query("rate").and_then(|r| r.parse().ok());
        let Some(rate) = rate.filter(|r| (8_000..=96_000).contains(r)) else {
            return http::refuse(&mut stream, "400 Bad Request", "expected ?rate=<Hz>");
        };
        http::accept_websocket(&mut stream, key)?;
        let mut page =
            WebSocket::from_raw_socket(stream, tungstenite::protocol::Role::Server, None);
        self.dictating.fetch_add(1, Ordering::SeqCst);
        dictation.relay(&mut page, rate);
        self.dictating.fetch_sub(1, Ordering::SeqCst);
        Ok(())
    }

    fn read(&self) -> RwLockReadGuard<'_, State> {
        self.state.read().unwrap_or_else(|e| e.into_inner())
    }

    fn show(&self) -> MutexGuard<'_, Option<Arc<Shown>>> {
        self.shown.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The entries of the context ending at `head` that `range` names,
    /// root first, with the bytes they name as text, each bounded and as
    /// many as one answer's budget allows ([`bound`]), but for the root's
    /// system prompt and tools, which the log draws only when opened, and
    /// which come by reference ([`reference`]). Read for `task`, each says
    /// where it has versions ([`versions`]), and each it was sent that it can
    /// go back to before ([`State::been_at`]) says so (`edit`).
    fn context(
        &self,
        stream: &mut impl Write,
        head: EntryId,
        range: &Range,
        task: Option<TaskId>,
    ) -> io::Result<()> {
        let mut visited = Visited::default();
        let (span, held, start) = {
            let state = self.read();
            let whole = state.context(head);
            visited.chain += whole.len();
            let ids: Vec<EntryId> = whole.iter().map(|(id, _)| *id).collect();
            // Only what grew from the task's context's start has versions, or
            // can be edited: going back past a checkpoint is not a choice Max
            // makes here.
            let start = task.and_then(|t| {
                let start = state.task(t)?.context()?.start;
                Some((t, ids.iter().position(|id| *id == start)?))
            });
            let theirs = |other| state.context(other).iter().map(|(id, _)| *id).collect();
            let span = range.span(&ids, theirs);
            let held: Vec<(EntryId, Entry)> = whole[span.entries.clone()]
                .iter()
                .map(|(id, entry)| (*id, (*entry).clone()))
                .collect();
            (span, held, start)
        };
        if span.length == 0 {
            return http::not_found(stream);
        }
        // Each message's content as served, read from the store with no
        // lock held, as the budget takes the entries nearest where the
        // range counts from.
        let first = span.entries.start;
        let served = |id: EntryId, role: Role, content: ValueId| {
            (self.cut).served(id, role, || {
                Some(by_reference(&image_of(id), self.source.value(content)?))
            })
        };
        let mut contents: Vec<Option<Option<bound::Served>>> = vec![None; held.len()];
        let span = span.within(bound::PAGE, |i| {
            let content = match &held[i - first] {
                (id, Entry::Message { message, .. }) => served(*id, message.role, message.content),
                (_, Entry::Root(_)) => None,
            };
            // The rest of an entry (its response, its authors) is small.
            let size = content.as_ref().map_or(0, |s| json_size(&s.content)) + 512;
            contents[i - first] = Some(content);
            size
        });
        let kept = span.entries.start - first..span.entries.end - first;
        // What each response cost and when it came, and who wrote each
        // block of what the harness sent.
        let (chain, before, sent, mut versions, edits) = {
            let state = self.read();
            let chain: Vec<(EntryId, Entry, (Value, Option<ModelCall>))> = held[kept.clone()]
                .iter()
                .map(|(id, entry)| (*id, entry.clone(), response(&state, *id)))
                .collect();
            let sent = sent(&state, &chain, &mut visited);
            let at = span.entries.start;
            let versions: BTreeMap<EntryId, Value> = (start.into_iter())
                .flat_map(|(task, start)| {
                    let grown = chain
                        .iter()
                        .enumerate()
                        .filter(move |(i, _)| at + i > start);
                    grown.map(move |(_, (id, entry, _))| (task, *id, entry))
                })
                .filter_map(|(task, id, entry)| {
                    Some((id, versions(&state, task, id, entry, &mut visited)?))
                })
                .collect();
            // Not after a compaction's report, which is no request or
            // response of the task's ([`State::been_at`]).
            let edits: BTreeSet<EntryId> = (start.into_iter())
                .flat_map(|(task, start)| {
                    let state = &state;
                    let after = move |i: usize, before: EntryId| {
                        i == start + 1
                            || i > start
                                && (state.response(before).is_some()
                                    || state.rendered(task, before).is_some())
                    };
                    (chain.iter().enumerate())
                        .filter(move |(i, (_, entry, _))| {
                            entry.parent().is_some_and(|before| after(at + i, before))
                        })
                        .map(|(_, (id, ..))| *id)
                })
                .collect();
            // What the first follows, which says how it is drawn: a
            // compaction shows between its carry and that.
            let before = (chain.first())
                .and_then(|(_, entry, _)| entry.parent())
                .map(|id| match state.entry(id) {
                    Some(Entry::Message { message, .. }) => (id, message.role.as_str()),
                    Some(Entry::Root(_)) | None => (id, "root"),
                })
                .map(|(id, role)| json!({"id": id.to_string(), "role": role}));
            (chain, before, sent, versions, edits)
        };
        let mut by = authors(sent, &|id| self.source.value(id));
        let entries: Vec<Value> = chain
            .into_iter()
            .zip(contents.drain(kept))
            .map(|((id, entry, (mut response, call)), content)| match entry {
                Entry::Root(root) => {
                    let tools = self.source.value(root.tools);
                    let count = (tools.as_deref())
                        .and_then(|b| serde_json::from_slice::<Vec<IgnoredAny>>(b).ok())
                        .map(|t| t.len());
                    let mut tools = reference(root.tools, tools.as_deref());
                    tools["count"] = count.into();
                    json!({
                        "id": id.to_string(),
                        "role": "root",
                        "model": root.model,
                        "system": reference(root.system, self.source.value(root.system).as_deref()),
                        "tools": tools,
                    })
                }
                Entry::Message { message, .. } => {
                    if let Some(call) = call
                        && let Some(params) = self.source.value(call.params)
                    {
                        response["effort"] = json!(harness_provider::ran_at(&call, &params));
                    }
                    // Each was asked its size, and so served, as the budget
                    // took it.
                    let served = content.flatten();
                    let mut entry = json!({
                        "id": id.to_string(),
                        "role": message.role.as_str(),
                        "content": served.as_ref().map(|s| &s.content),
                        "response": response,
                        "by": by.remove(&id),
                    });
                    if let Some(mark) = served.and_then(|s| s.mark) {
                        entry["cut"] = mark.to_string().into();
                    }
                    if edits.contains(&id) {
                        entry["edit"] = true.into();
                    }
                    if let Some(v) = versions.remove(&id) {
                        entry["versions"] = v;
                    }
                    entry
                }
            })
            .collect();
        let mut body = json!({
            "at": span.entries.start,
            "length": span.length,
            "reset": span.reset,
            "before": before,
            "entries": entries,
        });
        if let Some(at) = span.around() {
            body["around"] = at.into();
        }
        let body = serde_json::to_vec(&body).expect("a JSON value serialises");
        http::respond_with(
            stream,
            "application/json",
            &body,
            Body::Output,
            &visited.header(),
        )
    }

    /// `/find/TASK?q=WORDS&head=HEAD`: every place in the log of TASK's chat,
    /// as [`log_at`] HEAD, that holds WORDS ([`find::places`]). The fold is
    /// held only to list what the log draws; what each entry says is read after.
    fn find_in(
        &self,
        stream: &mut impl Write,
        task: &str,
        query: &str,
        head: Option<&str>,
    ) -> io::Result<()> {
        let value = |id| self.source.value(id);
        let state = self.read().clone();
        let Some(task) = task.parse().ok().and_then(|t| state.task(t)) else {
            return http::not_found(stream);
        };
        let log = log_at(&state, task, head);
        let chain: Vec<(EntryId, Entry, ())> = (log.entries.iter())
            .map(|(_, id, entry)| (*id, (*entry).clone(), ()))
            .collect();
        let by = authors(sent(&state, &chain, &mut Visited::default()), &value);
        let cuts = view::cuts(&state, &value, |t| t == task.id);
        let cut = |id| cuts.get(&task.id)?.get(&id).cloned();
        let found = find::places(&log, query, &value, &|id| by.get(&id).cloned(), &cut);
        let body = found.to_string();
        http::respond(stream, "application/json", body.as_bytes(), Body::Output)
    }

    /// `/place/TASK/AT?head=HEAD`: where in the log of TASK's chat, as
    /// [`log_at`] HEAD, entry AT is drawn, or the entry that started
    /// background work AT: the carries to go through to the context that holds
    /// it, outermost first (`through`), and the entry.
    /// `through` is null if the log draws it nowhere: an entry of a version of
    /// the chat Max moved away from, or, if `entry` is null, none at all.
    fn place(&self, stream: &mut impl Write, at: &str, head: Option<&str>) -> io::Result<()> {
        let state = self.read().clone();
        let at = at.split_once('/');
        let Some((task, at)) = at.and_then(|(t, at)| Some((state.task(t.parse().ok()?)?, at)))
        else {
            return http::not_found(stream);
        };
        let entry = (at.parse().ok())
            .filter(|id| state.entry(*id).is_some())
            .or_else(|| {
                let call = at.parse().ok()?;
                let mut work = state.legs(task.id)?.work.iter();
                Some(work.find(|w| w.call == call)?.at)
            });
        let log = log_at(&state, task, head);
        let held = log.entries.iter().find(|(_, id, _)| Some(*id) == entry);
        let through = held.map(|(context, ..)| {
            let up = iter::successors(log.contexts[*context], |(c, _)| log.contexts[*c]);
            let mut carries: Vec<String> = up.map(|(_, carry)| carry.to_string()).collect();
            carries.reverse();
            carries
        });
        let body = json!({ "entry": entry.map(|e| e.to_string()), "through": through });
        http::respond(
            stream,
            "application/json",
            body.to_string().as_bytes(),
            Body::Now,
        )
    }

    /// `/entry/ENTRY`: a message's whole content, as the page reads it
    /// ([`by_reference`]) but uncut: what a context read cut, shown whole
    /// when Max asks ([`bound`]).
    fn entry(&self, stream: &mut impl Write, at: &str) -> io::Result<()> {
        let Ok(id) = at.parse::<EntryId>() else {
            return http::not_found(stream);
        };
        let content = match self.read().entry(id) {
            Some(Entry::Message { message, .. }) => message.content,
            _ => return http::not_found(stream),
        };
        match self.source.value(content) {
            Some(bytes) => http::respond(
                stream,
                "text/plain; charset=utf-8",
                by_reference(&image_of(id), bytes).as_bytes(),
                Body::Output,
            ),
            None => http::not_found(stream),
        }
    }

    /// `/picture/VALUE`: a page's picture ([`harness_core::body::Image`]),
    /// the one image in the value of the call result that showed it; and
    /// `/picture/VALUE/N`, the `N`th of a call's result, as
    /// [`by_reference`] numbers them.
    fn picture(&self, stream: &mut impl Write, at: &str) -> io::Result<()> {
        let (value, n) = at.split_once('/').unwrap_or((at, "0"));
        let Ok(n) = n.parse::<usize>() else {
            return http::not_found(stream);
        };
        let blocks = (value.parse::<ValueId>().ok())
            .and_then(|v| self.source.value(v))
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        match blocks {
            Some(blocks) => nth_image(stream, blocks, n),
            None => http::not_found(stream),
        }
    }

    /// `/image/ENTRY/N`: the `N`th image of entry ENTRY's content, as
    /// [`by_reference`] numbers them.
    fn image(&self, stream: &mut impl Write, at: &str) -> io::Result<()> {
        let at = at.split_once('/');
        let entry =
            at.and_then(|(e, n)| Some((e.parse::<EntryId>().ok()?, n.parse::<usize>().ok()?)));
        let Some((entry, n)) = entry else {
            return http::not_found(stream);
        };
        let content = match self.read().entry(entry) {
            Some(Entry::Message { message, .. }) => message.content,
            _ => return http::not_found(stream),
        };
        let blocks = self.source.value(content);
        match blocks.and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
            Some(blocks) => nth_image(stream, blocks, n),
            None => http::not_found(stream),
        }
    }
}

/// The log of `task`'s chat, up to the entry `head` names, which a page has
/// drawn: the chat may have moved on since, or compacted, and what the page is
/// told must be of what it shows. Up to the chat's end if it names none.
fn log_at<'a>(state: &'a State, task: &Task, head: Option<&str>) -> history::Log<'a> {
    let drawn = head.and_then(|h| h.parse().ok());
    (drawn.filter(|h| state.entry(*h).is_some()))
        .or(task.head())
        .map(|h| history::log(state, h))
        .unwrap_or_default()
}

/// A value the page fetches from `/value/VALUE` when it shows it, and its
/// size, which the page counts without fetching it: none if the store has
/// lost the value.
fn reference(id: ValueId, bytes: Option<&[u8]>) -> Value {
    json!({ "value": id.to_string(), "bytes": bytes.map(<[u8]>::len) })
}

/// The `n`th image at any depth of `blocks`, content blocks.
fn nth_image(stream: &mut impl Write, mut blocks: Value, n: usize) -> io::Result<()> {
    let (mut i, mut found) = (0, None);
    harness_picture::each_image(&mut blocks, &mut |source| {
        if i == n {
            let kind = source["media_type"]
                .as_str()
                .filter(|k| k.starts_with("image/"));
            found = harness_picture::decoded(source)
                .map(|bytes| (kind.unwrap_or("application/octet-stream").to_owned(), bytes));
        }
        i += 1;
    });
    match found {
        Some((kind, bytes)) => http::respond(stream, &kind, &bytes, Body::Output),
        None => http::not_found(stream),
    }
}

/// The bytes `text` takes serialised as a JSON string, counted without
/// writing it.
fn json_size(text: &str) -> usize {
    struct Count(usize);
    impl Write for Count {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0 += bytes.len();
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut count = Count(0);
    serde_json::to_writer(&mut count, text).expect("a count of bytes takes every write");
    count.0
}

/// A message's content as the page reads it: its JSON blocks as text, with
/// each base64 image's data left out for where the page fetches it
/// (`url`, `AT/N`, `at` being where its images are served), and its `width`
/// and `height`, so the log keeps an image's room before it comes. An image
/// is most of the bytes of the context it is in, and every context it is
/// carried into.
fn by_reference(at: &str, content: Vec<u8>) -> String {
    let blocks = content
        .windows(7)
        .any(|w| w == b"\"image\"")
        .then(|| serde_json::from_slice::<Value>(&content).ok())
        .flatten();
    let Some(mut blocks) = blocks else {
        return String::from_utf8_lossy(&content).into_owned();
    };
    let mut n = 0;
    harness_picture::each_image(&mut blocks, &mut |source| {
        if let Some(bytes) = harness_picture::decoded(source) {
            if let Some((width, height)) = harness_picture::dimensions(&bytes) {
                source["width"] = width.into();
                source["height"] = height.into();
            }
            source["url"] = format!("{at}/{n}").into();
            source.as_object_mut().map(|s| s.remove("data"));
        }
        n += 1;
    });
    blocks.to_string()
}

/// Where the images of an entry's content are served.
fn image_of(entry: EntryId) -> String {
    format!("/image/{entry}")
}

/// Who wrote a run of blocks the harness sent.
#[derive(Clone)]
enum Author {
    /// The harness's own words.
    Harness,
    /// A tool's result, or a background call's settlement; `stopped` when
    /// the call was stopped on request, which is not a failure; `whole`, all
    /// it returned, where the result is a cut of it; `run`, for a program's.
    Call {
        stopped: bool,
        whole: Option<ValueId>,
        run: Option<Ran>,
    },
    /// The mandate an agent gave the task. A mandate Max gave is his words.
    Mandate,
    /// The brief a spawn's members share.
    Brief,
    /// Max's words, after the harness's label for them: the last of the
    /// run's blocks, as many as his words are.
    Max { words: ValueId, at: Timestamp },
    /// A standard prompt: Max's Done, or the stop an owner or Max made.
    Prompt(Prompt),
    /// A compaction's framing and summary; it replaced the branch ending at
    /// `from`.
    Compacted { from: EntryId },
}

/// What a read visited in the fold, past what it answers with: the chain
/// from its head back to the root, the model calls it read, and the
/// entries it walked to find versions. Sent with the answer (`X-Visited`),
/// so a soak holds a read to costing what it serves.
#[derive(Default)]
struct Visited {
    chain: usize,
    calls: usize,
    versions: usize,
}

impl Visited {
    fn header(&self) -> String {
        let Visited {
            chain,
            calls,
            versions,
        } = self;
        format!("X-Visited: chain={chain}, calls={calls}, versions={versions}\r\n")
    }
}

/// A request that appended some of a context: its messages and the runs of
/// their blocks, with who wrote each run.
struct Sent {
    messages: Vec<(EntryId, ValueId)>,
    runs: Vec<(Author, usize)>,
}

/// The requests and compactions that appended the messages of `chain`:
/// each message's first request ([`State::appended`]), once for all of
/// its messages, or the compaction that carried it.
fn sent<T>(state: &State, chain: &[(EntryId, Entry, T)], visited: &mut Visited) -> Vec<Sent> {
    let mut requests = BTreeSet::new();
    let mut out = Vec::new();
    for (id, entry, _) in chain {
        let Entry::Message { message, .. } = entry else {
            continue;
        };
        if let Some(compacted) = state.compacted(*id) {
            let made = compacted
                .by
                .and_then(|call| Some(state.call(call)?.made.at));
            let runs = compacted.renders.iter().map(|span| {
                let author = match span.from {
                    // The time he said them that the agent was carrying.
                    Rendered::Note(Note::Kept { words })
                        if let Some(at) = made.and_then(|made| state.said_by(words, made)) =>
                    {
                        Author::Max { words, at }
                    }
                    Rendered::Note(Note::Compacted) => Author::Compacted {
                        from: compacted.from,
                    },
                    _ => author(state, compacted.task, &span.from),
                };
                (author, span.blocks)
            });
            out.push(Sent {
                messages: vec![(*id, message.content)],
                runs: runs.collect(),
            });
            continue;
        }
        let Some(record) = state.appended(*id) else {
            continue;
        };
        if !requests.insert(record.sent.seq) {
            continue;
        }
        visited.calls += 1;
        let call = &record.call;
        let messages = (call.entries().into_iter()).filter_map(|(id, entry)| match entry {
            Entry::Message { message, .. } => Some((id, message.content)),
            Entry::Root(_) => None,
        });
        out.push(Sent {
            messages: messages.collect(),
            runs: (call.renders.iter())
                .map(|span| (author(state, call.task, &span.from), span.blocks))
                .collect(),
        });
    }
    out
}

fn author(state: &State, task: TaskId, from: &Rendered) -> Author {
    match from {
        Rendered::Delivery(id) => match state.delivery(*id) {
            Some(Delivered {
                delivery:
                    Delivery {
                        content: Content::Words(words),
                        ..
                    },
                at,
                ..
            }) => match state.script(*words, at.at) {
                Some(_) => Author::Harness,
                None => Author::Max {
                    words: *words,
                    at: at.at,
                },
            },
            Some(Delivered {
                delivery:
                    Delivery {
                        content: Content::Prompt(prompt),
                        ..
                    },
                ..
            }) => Author::Prompt(*prompt),
            // An agent's message is the harness's text until the map draws
            // where it was read.
            Some(_) | None => Author::Harness,
        },
        Rendered::Call(call) => Author::Call {
            stopped: (state.call(*call).and_then(|r| r.outcome()))
                .is_some_and(|o| matches!(o, harness_core::call::Outcome::Interrupted { .. })),
            whole: ran::whole(state, *call),
            run: ran::ran(state, *call),
        },
        // A task Max started, an aside or a resume, opens with his words.
        Rendered::Note(Note::Mandate) => match state.task(task) {
            Some(t) if t.by.is_none() => Author::Max {
                words: t.mandate.text,
                at: t.created.at,
            },
            _ => Author::Mandate,
        },
        Rendered::Note(Note::Brief) => Author::Brief,
        Rendered::Note(Note::Kept { words }) => match state.said(*words) {
            Some(at) => Author::Max { words: *words, at },
            None => Author::Harness,
        },
        Rendered::Note(_) => Author::Harness,
    }
}

/// Who wrote each block of each message the harness sent, as the page
/// reads it: one entry per block.
fn authors(
    sent: Vec<Sent>,
    value: &dyn Fn(ValueId) -> Option<Vec<u8>>,
) -> BTreeMap<EntryId, Value> {
    let blocks = |id: ValueId| -> Vec<Value> {
        value(id)
            .and_then(|bytes| serde_json::from_slice::<Vec<Value>>(&bytes).ok())
            .unwrap_or_default()
    };
    let mut out = BTreeMap::new();
    for Sent { messages, runs } in sent {
        // Each run's author, once per block, in block order across the
        // request's messages; and for Max's run, which of his words' parts,
        // which end it, each block is.
        let mut each = runs.into_iter().flat_map(|(author, n)| {
            let parts = match &author {
                Author::Max { words, .. } => looking::parts(&value(*words).unwrap_or_default()),
                _ => Vec::new(),
            };
            let labels = iter::repeat_with(|| By::Line).take(n.saturating_sub(parts.len()));
            (labels.chain(parts.into_iter().map(|p| p.by)))
                .take(n)
                .map(move |by| (author.clone(), by))
                .collect::<Vec<_>>()
        });
        for (id, content) in messages {
            let by: Vec<Value> = (0..blocks(content).len())
                .map(|_| match each.next() {
                    None => Value::Null,
                    Some((author, part)) => match author {
                        Author::Max { at, .. } => match part {
                            By::Line => json!({"by": "label"}),
                            By::Max { on: None } => json!({"by": "max", "at": at.0}),
                            By::Max { on } => json!({"by": "max", "at": at.0, "on": on}),
                        },
                        Author::Harness => json!({"by": "harness"}),
                        Author::Call {
                            stopped,
                            whole,
                            run,
                        } => {
                            let mut by = json!({"by": "call", "stopped": stopped});
                            if let Some(whole) = whole {
                                by["whole"] = whole.to_string().into();
                            }
                            if let Some(run) = run {
                                by["run"] = json!(run);
                            }
                            by
                        }
                        Author::Mandate => json!({"by": "mandate"}),
                        Author::Brief => json!({"by": "brief"}),
                        Author::Prompt(p) => json!({"by": "prompt", "prompt": format!("{p:?}")}),
                        Author::Compacted { from } => {
                            json!({"by": "compacted", "from": from.to_string()})
                        }
                    },
                })
                .collect();
            out.insert(id, Value::Array(by));
        }
    }
    out
}

/// Where entry `id` of `task`'s context has other versions: which of the
/// siblings the task made it is (`n` of `of`, in the order they were made),
/// and where Max lands moving to the one before or after ([`landing`]).
/// And, for a response the model gave more than once, how many times
/// (`tries`): an entry is its bytes, so a retry that says the same words is
/// the same version, asked again. A compaction's carry is no task's, so no
/// version of what it replaced. Its siblings are off the context, so where
/// each lands stays put while the page holds `id`: the task's requests and
/// responses come only at its head.
fn versions(
    state: &State,
    task: TaskId,
    id: EntryId,
    entry: &Entry,
    visited: &mut Visited,
) -> Option<Value> {
    let mut out = serde_json::Map::new();
    let tries = state.tries(id);
    if tries > 1 {
        out.insert("tries".into(), tries.into());
    }
    let siblings: Vec<EntryId> = (entry
        .parent()
        .map(|p| state.children(p))
        .unwrap_or_default())
    .iter()
    .copied()
    .filter(|s| state.made_by(*s) == Some(task))
    .collect();
    if let Some(i) = siblings.iter().position(|s| *s == id)
        && siblings.len() > 1
    {
        let mut to = |i: Option<usize>| {
            let sibling = *siblings.get(i?)?;
            Some(landing(state, task, sibling, visited)?.to_string())
        };
        out.insert("n".into(), (i + 1).into());
        out.insert("of".into(), siblings.len().into());
        out.insert("prev".into(), to(i.checked_sub(1)).into());
        out.insert("next".into(), to(Some(i + 1)).into());
    }
    (!out.is_empty()).then_some(Value::Object(out))
}

/// Where Max lands moving to the version of `task`'s context that begins
/// at `from`: the last response the task had on it, or failing one, the
/// last request, by when each was sent. Walks the version, what grew from
/// `from` by the task's own requests and responses, and nothing else.
fn landing(state: &State, task: TaskId, from: EntryId, visited: &mut Visited) -> Option<EntryId> {
    let mut best = None;
    let mut todo = vec![from];
    while let Some(at) = todo.pop() {
        visited.versions += 1;
        for (responded, made) in [(true, state.response(at)), (false, state.request(at))] {
            if let Some(m) = made.filter(|m| m.call.task == task) {
                // A response outranks a request; a later one an earlier.
                let rank = (responded, m.sent.seq);
                if best.is_none_or(|(b, _)| rank > b) {
                    best = Some((rank, at));
                }
            }
        }
        let grew = state
            .children(at)
            .iter()
            .filter(|c| state.made_by(**c) == Some(task));
        todo.extend(grew);
    }
    best.map(|(_, at)| at)
}

/// When an entry that is a response was sent and ended, the context it was
/// sent with (what it cost), and the model it ran at; with its request, whose
/// effort the caller works out from the store
/// ([`harness_provider::ran_at`]).
fn response(state: &State, entry: EntryId) -> (Value, Option<ModelCall>) {
    let Some(record) = state.response(entry) else {
        return (Value::Null, None);
    };
    let ended = record.ended.as_ref();
    let usage = ended.and_then(|e| e.usage);
    let model =
        record
            .call
            .model
            .clone()
            .or_else(|| match state.context(record.call.base).first() {
                Some((_, Entry::Root(root))) => Some(root.model.clone()),
                _ => None,
            });
    let said = json!({
        "sent": record.sent.at.0,
        "model": model,
        "ended": ended.map(|e| e.at.at.0),
        "context": usage.map(|u| u.input + u.cache_read + u.cache_write_short + u.cache_write_long),
        "output": usage.map(|u| u.output),
    });
    (said, Some(record.call.clone()))
}

fn now() -> Timestamp {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    Timestamp(ms as i64)
}

/// The page's files, built in: every file in `page/` and the tab ([`TAB`]),
/// by name, as `build.rs` lists them. A debug build has none. [`Wiring::page`] reads them from disk instead.
const PAGE: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/page.rs"));
/// The page's document and its style sheet, joined from these files in this
/// order, with `{build}` in them the build they make and `{wasm}` the tab's
/// name ([`Face::tab_name`]). Its script is the
/// modules `page/*.js`, served at `/page/<build>/<name>`: `main.js` starts
/// the page, and each module imports what it uses from the others, so a name
/// lives in one module and says where.
const DOCUMENT: &[&str] = &[
    "head.html",
    "base.css",
    "chrome.css",
    "map.css",
    "overlays.css",
    "card.css",
    "sheet.css",
    "compose.css",
    "closeup.css",
    "phone.css",
    "body.html",
    "tail.html",
];
/// What a module is served as.
const JS: &str = "text/javascript; charset=utf-8";

/// 16 hex digits that change with `it`.
fn hashed(it: impl Hash) -> String {
    let mut hasher = DefaultHasher::new();
    it.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// The tab (`harness-face-tab`), as the page runs it, among its files.
const TAB: &str = "tab.wasm";
/// The face's icon, for its web app manifest (`page/manifest.webmanifest`).
const ICON: &[u8] = include_bytes!("icon.png");

/// Serve the face over plain HTTP, a thread per connection, until the face
/// is closed ([`Face::close`]); then return once every open connection has
/// ended.
///
/// Only this machine may connect: anyone else reaches the face through a
/// proxy on it. The listener a handover passes on may be bound to every
/// interface, so this is checked for each connection.
pub fn serve<S: Source>(face: &Face<S>, listener: TcpListener) {
    thread::scope(|s| {
        // The listener may be another brain's too: it takes the rest.
        while !face.closed.load(Ordering::SeqCst) {
            let handle = |tcp: TcpStream| {
                tcp.set_read_timeout(Some(Duration::from_secs(10))).ok();
                tcp.set_write_timeout(Some(Duration::from_secs(30))).ok();
                // A closed tab ends only this connection.
                let _ = face.handle(tcp);
            };
            let taken = listener.accept().and_then(|(tcp, peer)| {
                if peer.ip().is_loopback() {
                    thread::Builder::new().spawn_scoped(s, move || handle(tcp))?;
                }
                Ok(())
            });
            // Out of descriptors or threads, which passes.
            if let Err(e) = taken {
                let _ = writeln!(
                    io::stderr(),
                    "harness-brain: the face cannot take a connection: {e}"
                );
                thread::sleep(Duration::from_secs(1));
            }
        }
    })
}
