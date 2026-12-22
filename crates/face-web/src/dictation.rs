//! Dictation: the page's microphone, relayed to Anthropic's speech-to-text
//! endpoint on the claude.ai login, and the transcript sent back as edits.
//!
//! **Why a relay.** A browser WebSocket cannot set `Authorization`, and the
//! token must not reach the page anyway. So the page streams raw 16-bit PCM
//! to the face, and the face streams it on with the [`Login`]'s token: the
//! same credential owner as the Messages API, read again for every session.
//!
//! **Snapshots into edits.** The endpoint sends the whole session's text in
//! every frame, and a later frame may rewrite earlier words. The page is sent
//! only what changed: a word-level diff against the text it already has, as
//! [`Edit`]s in UTF-16 offsets, the unit of a JavaScript string. That keeps
//! the traffic linear in the length of a dictation, and lets the page keep
//! Max's own edits to the box while the words keep arriving.
//!
//! **One transcript per press.** The endpoint starts afresh on every socket.
//! So a session's sound is held ([`Sound`]), and when the socket drops, the
//! next session is sent all of it again and its text replaces the dropped
//! session's, which stays on show until then: nothing is lost, and nothing is
//! said twice. A session too long to hold, or dropped again while catching
//! up, isn't sent again: its text is kept, the next session's goes after it,
//! and the transcript isn't whole.
//!
//! **Whole, or not.** The last message says whether every word is there, so
//! a client knows when it may delete the sound. It is whole only where the
//! endpoint, sent all the sound and then `CloseStream`, said its text is
//! complete. Anything else is a loss, with a sentence saying which.
//!
//! The protocol, as the dictation spike found it: binary frames of
//! little-endian 16-bit mono PCM; `{"type":"KeepAlive"}` every few seconds;
//! `{"type":"CloseStream"}` to finish; `TranscriptText` (or
//! `TranscriptInterim`) frames carrying the full text; and after
//! `CloseStream`, once the text is final, `TranscriptEndpoint` if there are
//! any words, then always `{"type":"TranscriptStreamEnd","outcome":"ok" or
//! "empty","complete":true}` and a close. It measured the first words about
//! 0.4 s after connecting and the final text about 0.6 s after
//! `CloseStream`, with no server limit in 12 minutes of audio sent in real
//! time. Audio sent faster than real time is transcribed
//! behind the upload, at about 25 times real time: 5 minutes sent as fast as
//! the relay reads it was final 13 s later. Longer sessions and idle sockets
//! are untested.

use std::io::{self, ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use harness_provider::{Login, Token, TrustError};
use serde_json::{Value, json};
use tungstenite::client::IntoClientRequest;
use tungstenite::{Message, WebSocket};

/// Dictation on a claude.ai login.
pub struct Dictation {
    login: Login,
    tls: Arc<rustls::ClientConfig>,
    sample: Option<Vec<u8>>,
}

/// A stream whose reads can be made to give up quickly, so one thread can
/// serve both ends of a relay.
pub trait Socket: Read + Write {
    fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()>;
}

impl Socket for TcpStream {
    fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        TcpStream::set_read_timeout(self, timeout)
    }
}

impl Socket for rustls::StreamOwned<rustls::ClientConnection, TcpStream> {
    fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.sock.set_read_timeout(timeout)
    }
}

/// A change to the transcript the page holds: replace `cut` UTF-16 units at
/// `at` with `put`. A frame's edits are in ascending order, each in the
/// offsets of the text before the frame, and never overlap.
#[derive(Debug, PartialEq)]
struct Edit {
    pub at: usize,
    pub cut: usize,
    pub put: String,
}

const KEEP_ALIVE: &str = r#"{"type":"KeepAlive"}"#;
const HOST: &str = "api.anthropic.com";
const PATH: &str = "/api/ws/speech_to_text/voice_stream";
/// Claude Code's parameters; only `encoding` is required.
const QUERY: &str = "encoding=linear16&channels=1&endpointing_ms=300&utterance_end_ms=1000\
    &language=en&use_conversation_engine=true";
const KEEPALIVE: Duration = Duration::from_secs(8);
/// How long the endpoint may go without a new word once it has all of a
/// stopped press's sound, or without taking a byte.
const DRAIN: Duration = Duration::from_secs(10);
/// How long each read waits before the relay turns to the other socket.
const POLL: Duration = Duration::from_millis(10);
/// The sample is sent at real time, in chunks this long, like a microphone.
const CHUNK: Duration = Duration::from_millis(100);
const SAMPLE_RATE: u32 = 16_000;
const RECONNECTS: u32 = 3;
/// The longest session held to be sent again: heard again in half a minute,
/// and 58 MB at 48 kHz.
const HELD: Duration = Duration::from_secs(10 * 60);

const DROPPED: &str = "The connection to the speech service dropped, so some words may be missing.";
const QUIET: &str = "The speech service stopped answering, so the last words may be missing.";
const INCOMPLETE: &str =
    "The speech service said its text is not complete, so some words may be missing.";
const UNREADABLE: &str = "The speech service sent something that could not be read, so some words \
    may be missing.";
const LATE: &str =
    "Some sound arrived after the stop and was left out, so the last words may be missing.";

type Endpoint = WebSocket<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>;

impl Dictation {
    pub fn new(login: Login) -> Result<Dictation, TrustError> {
        Ok(Dictation {
            login,
            tls: harness_provider::tls()?,
            sample: None,
        })
    }

    /// Offer the page a recording to dictate instead of its microphone: a
    /// 16 kHz mono 16-bit WAV file, sent at real time through the same
    /// relay. For a machine with no microphone.
    pub fn with_sample(mut self, wav: &Path) -> Result<Dictation, String> {
        self.sample = Some(read_wav(wav)?);
        Ok(self)
    }

    pub fn has_sample(&self) -> bool {
        self.sample.is_some()
    }

    /// Relay one press of the microphone: audio from `page` (or the sample,
    /// if `sample`) to the endpoint at `rate` Hz, edits back to `page`, until
    /// the page sends a text frame (stop) and the final text has arrived, or
    /// either side goes away.
    ///
    /// The page is sent `{"listening": true}` once the endpoint is connected,
    /// `{"edits": [{"at", "cut", "put"}]}` as the text changes, then
    /// `{"final": true, "whole": true}`, or `{"final": true, "whole": false,
    /// "why": sentence}` where words may be missing; or `{"error": why}`.
    /// `whole` is on every final message, and `true` only where the text is
    /// known to hold all the sound sent before the stop: keep the sound
    /// after anything else, an error or a close with no final included.
    pub fn relay<S: Socket>(&self, page: &mut WebSocket<S>, rate: u32, sample: bool) {
        let sample = if sample { self.sample.as_deref() } else { None };
        let rate = if sample.is_some() { SAMPLE_RATE } else { rate };
        page.get_ref().set_read_timeout(Some(POLL)).ok();
        if let Err(e) = self.session(page, rate, sample) {
            let _ = writeln!(io::stderr(), "dictation: {e}");
            let _ = send_page(page, json!({"error": e}));
        }
        let _ = page.close(None);
        let _ = page.flush();
    }

    fn session<S: Socket>(
        &self,
        page: &mut WebSocket<S>,
        rate: u32,
        sample: Option<&[u8]>,
    ) -> Result<(), String> {
        let mut token = self.token()?;
        let mut refreshed = false;
        let mut up = self.connect(rate, &token)?;
        send_page(page, json!({"listening": true}))?;
        let mut press = Press::new(rate);
        let mut keepalive = Instant::now();
        let started = Instant::now();
        let chunk = (SAMPLE_RATE as usize * 2 * CHUNK.as_millis() as usize) / 1000;
        let mut chunks = sample.map(|pcm| pcm.chunks(chunk));
        let mut played = 0u32;

        loop {
            // From the page: its audio, or the word to stop.
            match page.read() {
                Ok(Message::Binary(pcm)) if sample.is_none() => press.hear(&pcm),
                Ok(Message::Text(_)) => press.stopped = true,
                Ok(Message::Close(_)) => return Ok(()),
                Ok(_) => {}
                Err(e) if would_block(&e) => {}
                Err(_) => return Ok(()),
            }

            // The sample, paced like a microphone.
            if let Some(chunks) = chunks.as_mut().filter(|_| !press.stopped)
                && started.elapsed() >= CHUNK * played
            {
                match chunks.next() {
                    Some(c) => press.hear(c),
                    None => press.stopped = true,
                }
                played += 1;
            }

            // To the endpoint: the sound it hasn't had, then the end of it.
            let mut sent = Ok(());
            if let Some(pcm) = press.sound.next() {
                sent = up.send(Message::binary(pcm));
            } else if press.stopped && press.quiet.is_none() {
                press.quiet = Some(Instant::now());
                sent = up.send(Message::text(r#"{"type":"CloseStream"}"#));
            }
            if keepalive.elapsed() >= KEEPALIVE {
                sent = sent.and_then(|()| up.send(Message::text(KEEP_ALIVE)));
                keepalive = Instant::now();
            }

            // From the endpoint: the text so far, as edits.
            // A send that failed, or stuck, is a dropped session.
            let heard = match sent {
                Ok(()) => up.read(),
                Err(_) => Err(tungstenite::Error::ConnectionClosed),
            };
            match heard {
                Ok(Message::Text(frame)) => {
                    let frame: Value = serde_json::from_str(&frame).unwrap_or_default();
                    match (frame["type"].as_str(), frame["data"].as_str()) {
                        (Some("TranscriptText" | "TranscriptInterim"), Some(text)) => {
                            send_edits(page, &press.said(text))?;
                        }
                        (Some("TranscriptStreamEnd"), _) if press.quiet.is_some() => {
                            send_edits(page, &press.ended(frame["complete"] == true))?;
                            return send_page(page, press.last());
                        }
                        // A token the endpoint no longer takes, though it
                        // has not expired: refresh it once, as a 401 would.
                        (Some("error"), _)
                            if frame["error"]["type"] == "permission_error" && !refreshed =>
                        {
                            refreshed = true;
                            self.login.refused(&token).map_err(|e| e.to_string())?;
                            (up, token) = self.again(&mut press)?;
                        }
                        // The endpoint's own connection dropped, not ours.
                        (Some("TranscriptError"), _) if frame["error_code"] == "connection" => {
                            (up, token) = self
                                .again(&mut press)
                                .map_err(|_| format!("dictation endpoint: {frame}"))?;
                        }
                        (Some("TranscriptError" | "error"), _) => {
                            return Err(format!("dictation endpoint: {frame}"));
                        }
                        (None | Some("TranscriptText" | "TranscriptInterim"), _) => {
                            press.lost.get_or_insert(UNREADABLE);
                        }
                        _ => {}
                    }
                }
                Err(e) if would_block(&e) => {}
                Ok(Message::Close(_)) | Err(_) => match self.again(&mut press) {
                    Ok(fresh) => (up, token) = fresh,
                    // Max has stopped: he gets the words there are.
                    Err(e) if press.stopped => {
                        let _ = writeln!(io::stderr(), "dictation: {e}");
                        press.lost.get_or_insert(DROPPED);
                        return send_page(page, press.last());
                    }
                    Err(e) => return Err(e),
                },
                Ok(_) => {}
            }

            if press.quiet.is_some_and(|t| t.elapsed() > DRAIN) {
                press.lost.get_or_insert(QUIET);
                return send_page(page, press.last());
            }
        }
    }

    /// The session after one that dropped, and the token it is signed in with.
    fn again(&self, press: &mut Press) -> Result<(Endpoint, Token), String> {
        press.drops += 1;
        if press.drops > RECONNECTS {
            return Err("the dictation endpoint keeps dropping the session".into());
        }
        let token = self.token()?;
        let up = self.connect(press.rate, &token)?;
        press.restart();
        Ok((up, token))
    }

    fn token(&self) -> Result<Token, String> {
        self.login.token().map_err(|e| e.to_string())
    }

    /// A new session on the endpoint, signed in with `token`.
    fn connect(&self, rate: u32, token: &Token) -> Result<Endpoint, String> {
        let url = format!("wss://{HOST}{PATH}?{QUERY}&sample_rate={rate}");
        let mut request = url.into_client_request().map_err(|e| e.to_string())?;
        let bearer = token
            .bearer()
            .parse()
            .map_err(|_| "the token is not a header")?;
        request.headers_mut().insert("authorization", bearer);

        let tcp = dial().map_err(|e| format!("connect: {e}"))?;
        let name = HOST.try_into().expect("a valid host name");
        let tls = rustls::ClientConnection::new(Arc::clone(&self.tls), name)
            .map_err(|e| e.to_string())?;
        let stream = rustls::StreamOwned::new(tls, tcp);
        let (mut up, _) = tungstenite::client(request, stream).map_err(|e| match e {
            tungstenite::HandshakeError::Failure(tungstenite::Error::Http(r)) => {
                let body = r.body().as_deref().unwrap_or_default();
                let body = String::from_utf8_lossy(body);
                format!("dictation endpoint refused: HTTP {} {body}", r.status())
            }
            e => format!("dictation endpoint: {e}"),
        })?;
        up.get_ref().set_read_timeout(Some(POLL)).ok();
        up.send(Message::text(KEEP_ALIVE)).map_err(upstream)?;
        Ok(up)
    }
}

/// A connection to the endpoint that gives up on a host, a handshake or a
/// write that stays stuck.
fn dial() -> io::Result<TcpStream> {
    let mut tried = Err(io::Error::new(ErrorKind::NotFound, "no address"));
    for address in (HOST, 443).to_socket_addrs()? {
        tried = TcpStream::connect_timeout(&address, DRAIN);
        if tried.is_ok() {
            break;
        }
    }
    let tcp = tried?;
    tcp.set_read_timeout(Some(DRAIN))?;
    tcp.set_write_timeout(Some(DRAIN))?;
    Ok(tcp)
}

fn send_page<S: Socket>(page: &mut WebSocket<S>, v: Value) -> Result<(), String> {
    page.send(Message::text(v.to_string()))
        .map_err(|e| format!("page: {e}"))
}

fn send_edits<S: Socket>(page: &mut WebSocket<S>, edits: &[Edit]) -> Result<(), String> {
    if edits.is_empty() {
        return Ok(());
    }
    let edits: Value = edits
        .iter()
        .map(|e| json!({"at": e.at, "cut": e.cut, "put": e.put}))
        .collect();
    send_page(page, json!({"edits": edits}))
}

fn upstream(e: tungstenite::Error) -> String {
    format!("dictation endpoint: {e}")
}

pub(crate) fn would_block(e: &tungstenite::Error) -> bool {
    matches!(e, tungstenite::Error::Io(e)
        if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut))
}

/// One press of the microphone, whatever sessions it takes.
struct Press {
    rate: u32,
    text: Transcript,
    sound: Sound,
    stopped: bool,
    /// Since when the endpoint, told that was all the sound, has said
    /// nothing new.
    quiet: Option<Instant>,
    drops: u32,
    /// Why words may be missing: the first reason there was.
    lost: Option<&'static str>,
}

impl Press {
    fn new(rate: u32) -> Press {
        Press {
            rate,
            text: Transcript::default(),
            sound: Sound {
                pcm: Vec::new(),
                sent: 0,
                before: 0,
                all: true,
                second: rate as usize * 2,
            },
            stopped: false,
            quiet: None,
            drops: 0,
            lost: None,
        }
    }

    fn hear(&mut self, pcm: &[u8]) {
        if !self.stopped {
            self.sound.pcm.extend_from_slice(pcm);
        } else if !pcm.is_empty() {
            self.lost.get_or_insert(LATE);
        }
    }

    /// The session's text is now `text`: the edits that show it.
    fn said(&mut self, text: &str) -> Vec<Edit> {
        if self.quiet.is_some() && self.text.session != text {
            self.quiet = Some(Instant::now());
        }
        self.text.session(text)
    }

    /// The session has had all the sound, and says whether its text is
    /// `complete`: the edits still to show.
    fn ended(&mut self, complete: bool) -> Vec<Edit> {
        if !complete {
            self.lost.get_or_insert(INCOMPLETE);
        } else if self.text.behind && self.text.session.is_empty() {
            self.lost.get_or_insert(DROPPED);
        } else {
            return self.text.show();
        }
        Vec::new()
    }

    /// The session dropped, and a new one has begun.
    fn restart(&mut self) {
        if self.sound.all && !self.text.behind {
            self.sound.again();
            self.text.rehear();
        } else {
            self.lost.get_or_insert(DROPPED);
            self.sound.skip();
            self.text.keep();
        }
        self.quiet = None;
    }

    /// The last message to the page.
    fn last(&self) -> Value {
        match self.lost {
            None => json!({"final": true, "whole": true}),
            Some(why) => json!({"final": true, "whole": false, "why": why}),
        }
    }
}

/// One session's sound: what it has been sent, held to send again, then
/// what it hasn't.
struct Sound {
    pcm: Vec<u8>,
    sent: usize,
    /// How far a dropped session got: the text shown may already hold it.
    before: usize,
    /// Whether everything sent is still held.
    all: bool,
    /// The bytes of a second.
    second: usize,
}

impl Sound {
    /// The next sound to send, at most a second of it.
    fn next(&mut self) -> Option<Vec<u8>> {
        if self.sent > self.second * HELD.as_secs() as usize {
            self.all = false;
        }
        if !self.all {
            self.forget();
        }
        let end = self.pcm.len().min(self.sent + self.second);
        let next = self.pcm[self.sent..end].to_vec();
        self.sent = end;
        (!next.is_empty()).then_some(next)
    }

    /// Hold only what is still to be sent.
    fn forget(&mut self) {
        self.pcm.drain(..self.sent);
        self.before = self.before.saturating_sub(self.sent);
        self.sent = 0;
    }

    /// A new session is sent all of it again.
    fn again(&mut self) {
        self.before = self.before.max(self.sent);
        self.sent = 0;
    }

    /// A new session is sent only what no session has been.
    fn skip(&mut self) {
        self.sent = self.before.max(self.sent);
        self.forget();
        self.all = true;
    }
}

/// One press's text: what the page shows, and what it is made of: the text
/// kept from sessions that can't be heard again, then the current one's.
#[derive(Default)]
struct Transcript {
    shown: String,
    kept: String,
    session: String,
    /// The session is hearing a dropped one's sound again, and its text is
    /// still shorter than that one's, which stays shown.
    behind: bool,
}

impl Transcript {
    /// The current session's text is now `text`: the edits that show it.
    fn session(&mut self, text: &str) -> Vec<Edit> {
        text.clone_into(&mut self.session);
        if self.behind && self.joined().len() < self.shown.len() {
            return Vec::new();
        }
        self.show()
    }

    /// Show the current session's text, however short.
    fn show(&mut self) -> Vec<Edit> {
        self.behind = false;
        let now = self.joined();
        let before = std::mem::replace(&mut self.shown, now);
        edits(&before, &self.shown)
    }

    fn joined(&self) -> String {
        match (self.kept.is_empty(), self.session.is_empty()) {
            (false, false) => format!("{} {}", self.kept, self.session),
            (false, true) => self.kept.clone(),
            _ => self.session.clone(),
        }
    }

    /// The session dropped, and a new one hears the same sound.
    fn rehear(&mut self) {
        self.behind = !self.session.is_empty();
        self.session.clear();
    }

    /// The session dropped, and a new one hears what comes after it.
    fn keep(&mut self) {
        self.kept.clone_from(&self.shown);
        self.session.clear();
        self.behind = false;
    }
}

/// The edits that turn `old` into `new`, word by word.
///
/// A word carries the whitespace before it, so a word added at the end is
/// one insertion and a rewritten word is one replacement. The common start
/// and end are trimmed first, so the quadratic part is only the region that
/// changed; past a bound, that region is one replacement.
fn edits(old: &str, new: &str) -> Vec<Edit> {
    let a = words(old);
    let b = words(new);
    let start = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let end = a[start..]
        .iter()
        .rev()
        .zip(b[start..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (a_mid, b_mid) = (&a[start..a.len() - end], &b[start..b.len() - end]);
    let mut at: usize = a[..start].iter().map(|w| utf16(w)).sum();

    let (n, m) = (a_mid.len(), b_mid.len());
    let mut out = Vec::new();
    if n * m > 1 << 20 {
        out.push(Edit {
            at,
            cut: a_mid.iter().map(|w| utf16(w)).sum(),
            put: b_mid.concat(),
        });
        return out;
    }
    // lcs[i][j]: the longest common subsequence of a_mid[i..] and b_mid[j..].
    let mut lcs = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i][j] = if a_mid[i] == b_mid[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut open: Option<Edit> = None;
    while i < n || j < m {
        if i < n && j < m && a_mid[i] == b_mid[j] {
            out.extend(open.take());
            at += utf16(a_mid[i]);
            i += 1;
            j += 1;
            continue;
        }
        let edit = open.get_or_insert_with(|| Edit {
            at,
            cut: 0,
            put: String::new(),
        });
        if j < m && (i == n || lcs[i][j + 1] >= lcs[i + 1][j]) {
            edit.put.push_str(b_mid[j]);
            j += 1;
        } else {
            edit.cut += utf16(a_mid[i]);
            at += utf16(a_mid[i]);
            i += 1;
        }
    }
    out.extend(open);
    out
}

/// `text` cut before each run of whitespace that follows a word.
fn words(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut from = 0;
    let mut prev_word = false;
    for (i, c) in text.char_indices() {
        if c.is_whitespace() && prev_word {
            out.push(&text[from..i]);
            from = i;
        }
        prev_word = !c.is_whitespace();
    }
    if from < text.len() {
        out.push(&text[from..]);
    }
    out
}

fn utf16(s: &str) -> usize {
    s.encode_utf16().count()
}

/// The PCM of a 16 kHz mono 16-bit WAV file.
fn read_wav(path: &Path) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("not a WAV file".into());
    }
    let mut at = 12;
    let mut format_ok = false;
    let u32_at = |b: &[u8], i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let len = u32_at(&bytes, at + 4) as usize;
        let body = &bytes[at + 8..(at + 8 + len).min(bytes.len())];
        match id {
            b"fmt " if body.len() >= 16 => {
                let field = |i: usize| u16::from_le_bytes([body[i], body[i + 1]]);
                let rate = u32_at(body, 4);
                format_ok = field(0) == 1 && field(2) == 1 && rate == 16_000 && field(14) == 16;
            }
            b"data" if format_ok => return Ok(body.to_vec()),
            b"data" => return Err("the WAV must be 16 kHz mono 16-bit PCM".into()),
            _ => {}
        }
        at += 8 + len + (len & 1);
    }
    Err("the WAV has no data chunk".into())
}
