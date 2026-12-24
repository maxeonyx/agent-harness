//! The Chrome DevTools Protocol over one connection: commands, each
//! answered by id, and events, handed to whoever opened the connection.
//! Sessions are flattened, so a tab's commands go over the same connection
//! with its `sessionId`. The connection is a websocket to a browser the
//! limb launched ([`Cdp::connect`]), or the Edge keeper's channel to Max's
//! Edge ([`Cdp::keeper`]).

use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use harness_edge::{FRAME_END, Hello, PATIENCE, Unavailable, Welcome};
use serde_json::{Value as Json, json};
use tungstenite::protocol::{Role, WebSocketConfig};
use tungstenite::{Message, WebSocket};

/// One event: its method, its params, and the session it came from.
pub struct Event {
    pub method: String,
    pub params: Json,
    pub session: Option<String>,
}

/// The commands sent and not yet answered, by id, and once the connection
/// has closed, why.
#[derive(Default)]
struct Waiting {
    answers: HashMap<u64, Sender<Result<Json, String>>>,
    closed: Option<String>,
}

type Shared = Arc<Mutex<Waiting>>;

/// Where commands are written. Dropping it ends the connection, and with
/// it the reader.
trait Link: Send {
    fn send(&mut self, text: &str) -> io::Result<()>;
}

pub struct Cdp {
    link: Mutex<Box<dyn Link>>,
    next: AtomicU64,
    pending: Shared,
}

impl Cdp {
    /// Connect to the browser's websocket `url` (`ws://host:port/path`).
    /// Each event goes to `events`, on the reader's thread, until the
    /// connection closes; then `events` is called once with [`CLOSED`],
    /// whose `why` says why.
    pub fn connect(url: &str, events: impl Fn(Event) + Send + 'static) -> Result<Cdp, String> {
        let rest = url
            .strip_prefix("ws://")
            .ok_or_else(|| format!("{url} is not a ws:// URL"))?;
        let host = rest.split('/').next().unwrap_or(rest);
        let stream = TcpStream::connect(host).map_err(|e| format!("{host}: {e}"))?;
        let (socket, _) = tungstenite::client(url, stream.try_clone().map_err(|e| e.to_string())?)
            .map_err(|e| format!("{url}: {e}"))?;
        let reader_stream = stream.try_clone().map_err(|e| e.to_string())?;
        // The browser answers a command in one frame however big it is, and
        // a long page's accessibility tree is tens of MB, past tungstenite's
        // default limits (16 MiB a frame), which would end the connection.
        let unlimited = WebSocketConfig::default()
            .max_message_size(None)
            .max_frame_size(None);
        let mut reader = WebSocket::from_raw_socket(reader_stream, Role::Client, Some(unlimited));
        let pending: Shared = Arc::default();
        let waiting = pending.clone();
        let frames = move || loop {
            match reader.read() {
                Ok(Message::Text(text)) => return Ok(text.to_string()),
                Ok(Message::Close(_)) => return Err("the browser closed it".to_string()),
                Err(e) => return Err(e.to_string()),
                Ok(_) => continue,
            }
        };
        thread::spawn(move || read(frames, waiting, events));
        Ok(Cdp {
            link: Mutex::new(Box::new(Websocket { socket, stream })),
            next: AtomicU64::new(1),
            pending,
        })
    }

    /// Connect to Max's Edge through the Edge keeper on this machine, or at
    /// `ssh destination`, saying `hello`: the connection and the profile's name as Edge shows
    /// it, or why the keeper has none to offer, in words for the agent.
    /// Events go to `events` as [`Cdp::connect`] says.
    pub fn keeper(
        destination: Option<&str>,
        hello: &Hello,
        events: impl Fn(Event) + Send + 'static,
    ) -> Result<(Cdp, String), NoKeeper> {
        let (command, mut connect) = match destination {
            Some(destination) => {
                let mut ssh = Command::new("ssh");
                ssh.args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=10", "--"])
                    .args([destination, "harness-edge", "connect"]);
                (format!("ssh {destination} harness-edge connect"), ssh)
            }
            // Built beside this executable.
            None => {
                let exe = std::env::current_exe()
                    .map_err(|e| format!("this executable: {e}"))?
                    .with_file_name("harness-edge");
                let mut own = Command::new(exe);
                own.arg("connect");
                ("harness-edge connect".to_owned(), own)
            }
        };
        let mut child = connect
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot run `{command}`: {e}"))?;
        let (Some(stdin), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("`{command}` started with no stdio").into());
        };
        // What ssh says on its stderr, kept to say why it ended.
        let said = thread::spawn(move || {
            let mut text = String::new();
            let _ = stderr.take(16 * 1024).read_to_string(&mut text);
            text.trim().to_string()
        });
        let mut link = Keeper { stdin, child };
        let frame = serde_json::to_string(hello).map_err(|e| format!("the hello: {e}"))?;
        // A keeper that cannot be reached shows in its answer, not here.
        let _ = link.send(&frame);
        let pending: Shared = Arc::default();
        let waiting = pending.clone();
        let (welcomed, welcome) = mpsc::channel();
        let mut stdout = BufReader::new(stdout);
        let mut frames = move || {
            let mut frame = Vec::new();
            match stdout.read_until(FRAME_END, &mut frame) {
                Ok(_) if frame.pop() == Some(FRAME_END) => {
                    Ok(String::from_utf8_lossy(&frame).into_owned())
                }
                Ok(_) => Err("the Edge keeper's channel ended".to_string()),
                Err(e) => Err(format!("the Edge keeper's channel: {e}")),
            }
        };
        thread::spawn(move || {
            let first = frames().ok();
            let ready = first
                .as_deref()
                .map(serde_json::from_str::<Welcome>)
                .map(|w| w.map_err(|e| format!("the keeper's first frame: {e}")));
            let go = matches!(ready, Some(Ok(Welcome::Ready { .. })));
            let _ = welcomed.send(ready);
            if go {
                read(frames, waiting, events);
            }
        });
        let within = PATIENCE + Duration::from_secs(20);
        let answer = welcome.recv_timeout(within);
        let ended = |link: Keeper| {
            drop(link);
            said.join().unwrap_or_default()
        };
        match answer {
            Ok(Some(Ok(Welcome::Ready { product, profile }))) => {
                errln!("{command}: {product}, the profile {profile}");
                let cdp = Cdp {
                    link: Mutex::new(Box::new(link)),
                    next: AtomicU64::new(1),
                    pending,
                };
                Ok((cdp, profile))
            }
            Ok(Some(Ok(Welcome::Unavailable(why)))) => {
                ended(link);
                Err(NoKeeper {
                    why: unavailable(&why, &hello.profile),
                    answered: true,
                })
            }
            Ok(Some(Err(e))) => {
                ended(link);
                Err(format!("Max's Edge is not available: {e}").into())
            }
            Ok(None) | Err(RecvTimeoutError::Disconnected) => {
                let stderr = ended(link);
                Err(format!(
                    "Max's Edge is not available: `{command}` ended before the Edge keeper \
                     answered{}",
                    if stderr.is_empty() {
                        String::new()
                    } else {
                        format!(": {stderr}")
                    }
                )
                .into())
            }
            Err(RecvTimeoutError::Timeout) => {
                ended(link);
                Err(format!(
                    "Max's Edge is not available: the Edge keeper did not answer `{command}` \
                     within {}s",
                    within.as_secs()
                )
                .into())
            }
        }
    }

    /// Send `method` to the browser, or to a tab's `session`, and wait for
    /// its answer: its result, or the browser's error message.
    pub fn call(
        &self,
        session: Option<&str>,
        method: &str,
        params: Json,
        within: Duration,
    ) -> Result<Json, String> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (answer, answered) = mpsc::channel();
        {
            let mut waiting = lock(&self.pending);
            if let Some(why) = &waiting.closed {
                return Err(format!("the browser's connection closed: {why}"));
            }
            waiting.answers.insert(id, answer);
        }
        let mut message = json!({ "id": id, "method": method, "params": params });
        if let Some(session) = session {
            message["sessionId"] = json!(session);
        }
        let sent = lock(&self.link).send(&message.to_string());
        if let Err(e) = sent {
            lock(&self.pending).answers.remove(&id);
            return Err(format!("the browser's connection: {e}"));
        }
        let deadline = Instant::now() + within;
        let got = answered.recv_timeout(deadline.saturating_duration_since(Instant::now()));
        lock(&self.pending).answers.remove(&id);
        match got {
            Ok(answer) => answer,
            Err(RecvTimeoutError::Timeout) => Err(match session {
                Some(_) => format!(
                    "the page did not answer {method} within {}s: a script of its own keeps it \
                     busy, a dialog that opened before anything was attached to it holds it, or the \
                     server of the address it is going to has not answered",
                    within.as_secs()
                ),
                None => format!(
                    "the browser did not answer {method} within {}s",
                    within.as_secs()
                ),
            }),
            Err(RecvTimeoutError::Disconnected) => Err("the browser's connection closed".into()),
        }
    }

    /// `Page.navigate` in a tab's `session`: its answer, once a port just
    /// opened on this machine has had time to reach the browser
    /// ([`REACHES`]).
    pub fn navigate(
        &self,
        session: Option<&str>,
        url: &str,
        within: Duration,
    ) -> Result<Json, String> {
        let asked = Instant::now();
        let here = ["http://127.0.0.1:", "http://localhost:"];
        loop {
            let went = self.call(session, "Page.navigate", json!({ "url": url }), within)?;
            if went["errorText"] != "net::ERR_CONNECTION_REFUSED"
                || !here.iter().any(|here| url.starts_with(here))
                || asked.elapsed() > REACHES
            {
                return Ok(went);
            }
            thread::sleep(Duration::from_millis(200));
        }
    }
}

/// How long an address on this machine that refuses a page may be one the
/// browser can't reach yet: a browser on the Windows host reaches a port
/// opened in its Linux VM only some hundreds of milliseconds later.
const REACHES: Duration = Duration::from_secs(3);

/// Why there is no connection to Max's Edge.
pub struct NoKeeper {
    pub why: String,
    /// The keeper itself said so. It has none either then, and so none of the
    /// tabs it kept.
    pub answered: bool,
}

impl From<String> for NoKeeper {
    fn from(why: String) -> NoKeeper {
        NoKeeper {
            why,
            answered: false,
        }
    }
}

/// Why the keeper has no connection, in words for the agent, naming what
/// would fix it. `profile` is the one the client asked for.
fn unavailable(why: &Unavailable, profile: &str) -> String {
    let why = match why {
        Unavailable::SwitchOff => "remote debugging is off. Only Max can turn it on, in \
             edge://inspect/#remote-debugging, and it stays on across restarts"
            .to_string(),
        Unavailable::AwaitingAllow { why } => format!(
            "Edge is asking whether to allow the harness's connection, and the keeper could \
             not click Allow ({why}). Max can click Allow on his desktop"
        ),
        Unavailable::NoEdge { why } => format!("Edge is not running and did not start: {why}"),
        Unavailable::NoProfile { known } => format!(
            "it has no profile `{profile}`; it has {}",
            if known.is_empty() {
                "none".to_string()
            } else {
                known.join(", ")
            }
        ),
    };
    format!("Max's Edge is not available: {why}")
}

struct Websocket {
    socket: WebSocket<TcpStream>,
    /// The socket, to close it when this is dropped.
    stream: TcpStream,
}

impl Link for Websocket {
    fn send(&mut self, text: &str) -> io::Result<()> {
        self.socket
            .send(Message::text(text))
            .map_err(io::Error::other)
    }
}

impl Drop for Websocket {
    fn drop(&mut self) {
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
    }
}

/// The keeper's channel: `ssh … harness-edge connect`, frames ended by
/// [`FRAME_END`] on its stdin and stdout.
struct Keeper {
    stdin: ChildStdin,
    child: Child,
}

impl Link for Keeper {
    fn send(&mut self, text: &str) -> io::Result<()> {
        self.stdin.write_all(text.as_bytes())?;
        self.stdin.write_all(&[FRAME_END])?;
        self.stdin.flush()
    }
}

impl Drop for Keeper {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Hand each frame `frames` reads to whoever waits on its id, or to
/// `events`, until it fails to read one, saying why.
fn read(
    mut frames: impl FnMut() -> Result<String, String>,
    pending: Shared,
    events: impl Fn(Event),
) {
    let why = loop {
        let text = match frames() {
            Ok(text) => text,
            Err(why) => break why,
        };
        let mut message = match harness_edge::frame::read(&text) {
            Ok(Some(message)) => message,
            Ok(None) => continue,
            Err(why) => break why,
        };
        if let Some(id) = message["id"].as_u64() {
            let answer = match message["error"]["message"].as_str() {
                Some(error) => Err(error.to_string()),
                None => Ok(message["result"].take()),
            };
            if let Some(waiting) = lock(&pending).answers.remove(&id) {
                let _ = waiting.send(answer);
            }
        } else if let Some(method) = message["method"].as_str() {
            events(Event {
                method: method.to_string(),
                params: message["params"].take(),
                session: message["sessionId"].as_str().map(str::to_string),
            });
        }
    };
    // Every command still waiting, and every one sent from now on, hears
    // why the connection closed.
    {
        let mut waiting = lock(&pending);
        for (_, answer) in waiting.answers.drain() {
            let _ = answer.send(Err(format!("the browser's connection closed: {why}")));
        }
        waiting.closed = Some(why.clone());
    }
    events(Event {
        method: CLOSED.into(),
        params: json!({ "why": why }),
        session: None,
    });
}

/// The event that says the connection closed, and in `why`, why.
pub const CLOSED: &str = "harness.closed";

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}
