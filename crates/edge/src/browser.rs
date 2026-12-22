//! The keeper's one CDP connection to Edge: a websocket with flattened
//! sessions. Commands the keeper makes for itself ([`Browser::call`]) are
//! answered here; every other message goes to the keeper, which routes it.

use std::collections::HashMap;
use std::io;
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::{Value as Json, json};
use tungstenite::protocol::{Role, WebSocketConfig};
use tungstenite::{Message, WebSocket};

/// How long the keeper waits for Edge to answer one of its own commands.
const ANSWER: Duration = Duration::from_secs(10);

/// The keeper's own commands not yet answered, by id.
type Pending = Arc<Mutex<HashMap<u64, Sender<Result<Json, String>>>>>;

pub struct Browser {
    writer: Mutex<WebSocket<TcpStream>>,
    next: AtomicU64,
    pending: Pending,
    /// The socket, to close it when this is dropped.
    stream: TcpStream,
}

/// The connection's incoming side, run on a thread of its own.
pub struct Reader {
    socket: WebSocket<TcpStream>,
    pending: Pending,
}

impl Browser {
    /// Connect to Edge's browser websocket `url` (`ws://host:port/path`),
    /// reaching its host with `dial`. Blocks while Edge asks Max whether to
    /// allow it.
    pub fn connect(
        url: &str,
        dial: impl Fn(&str) -> io::Result<TcpStream>,
    ) -> Result<(Browser, Reader), String> {
        let host = url
            .strip_prefix("ws://")
            .and_then(|rest| rest.split('/').next())
            .ok_or_else(|| format!("{url} is not a ws:// URL"))?;
        let fail = |e: &dyn std::fmt::Display| format!("connecting to Edge at {url}: {e}");
        let stream = dial(host).map_err(|e| fail(&e))?;
        let (writer, _) = tungstenite::client(url, stream.try_clone().map_err(|e| fail(&e))?)
            .map_err(|e| fail(&e))?;
        // Edge answers a command in one frame however big it is, and a long
        // page's accessibility tree is tens of MB, past tungstenite's default
        // limits (16 MiB a frame), which would end the connection.
        let unlimited = WebSocketConfig::default()
            .max_message_size(None)
            .max_frame_size(None);
        let reader = WebSocket::from_raw_socket(
            stream.try_clone().map_err(|e| fail(&e))?,
            Role::Client,
            Some(unlimited),
        );
        let pending = Pending::default();
        Ok((
            Browser {
                writer: Mutex::new(writer),
                next: AtomicU64::new(1),
                pending: pending.clone(),
                stream,
            },
            Reader {
                socket: reader,
                pending,
            },
        ))
    }

    /// Send `frame`, a CDP command without its id, under a fresh id, and
    /// return that id: its answer reaches the keeper with it.
    pub fn send(&self, mut frame: Json) -> Result<u64, String> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        frame["id"] = json!(id);
        lock(&self.writer)
            .send(Message::text(frame.to_string()))
            .map_err(|e| format!("Edge's connection: {e}"))?;
        Ok(id)
    }

    /// Send the keeper's own command `method` and wait for its result, or
    /// Edge's error message.
    pub fn call(&self, method: &str, params: Json) -> Result<Json, String> {
        self.call_in(None, method, params)
    }

    /// [`Browser::call`] in the keeper's own flattened `session`, if any.
    pub fn call_in(
        &self,
        session: Option<&str>,
        method: &str,
        params: Json,
    ) -> Result<Json, String> {
        let (answer, answered) = mpsc::channel();
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        lock(&self.pending).insert(id, answer);
        let mut frame = json!({ "id": id, "method": method, "params": params });
        if let Some(session) = session {
            frame["sessionId"] = json!(session);
        }
        let sent = lock(&self.writer).send(Message::text(frame.to_string()));
        let got = match sent {
            Ok(()) => answered
                .recv_timeout(ANSWER)
                .map_err(|e| match e {
                    RecvTimeoutError::Timeout => format!("Edge did not answer within {ANSWER:?}"),
                    RecvTimeoutError::Disconnected => "Edge's connection closed".into(),
                })
                .and_then(|answer| answer),
            Err(e) => Err(format!("Edge's connection: {e}")),
        };
        lock(&self.pending).remove(&id);
        got.map_err(|e| format!("{method}: {e}"))
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

impl Reader {
    /// Hand each message that is not an answer to [`Browser::call`] to
    /// `each`, until the connection closes.
    pub fn run(mut self, each: impl Fn(Json)) {
        loop {
            let text = match self.socket.read() {
                Ok(Message::Text(text)) => text,
                Ok(Message::Close(_)) => break,
                Err(e) => {
                    eprintln!("Edge's connection ended: {e}");
                    break;
                }
                Ok(_) => continue,
            };
            let mut frame = match crate::frame::read(&text) {
                Ok(Some(frame)) => frame,
                Ok(None) => continue,
                Err(e) => {
                    eprintln!("Edge's connection ended: {e}");
                    break;
                }
            };
            let waiting = frame["id"]
                .as_u64()
                .and_then(|id| lock(&self.pending).remove(&id));
            match waiting {
                Some(waiting) => {
                    let answer = match frame["error"]["message"].as_str() {
                        Some(error) => Err(error.to_string()),
                        None => Ok(frame["result"].take()),
                    };
                    let _ = waiting.send(answer);
                }
                None => each(frame),
            }
        }
        lock(&self.pending).clear();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}
