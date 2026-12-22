//! One page of the public web, as text a model reads.
//!
//! **What it can reach.** Only what anyone on the internet could. An agent
//! can hold this and no shell, and it runs on Max's machine, where the
//! brain itself answers on 127.0.0.1 and private networks are in reach. So
//! each address, the first and every one a redirect names, is looked up
//! once, checked ([`address`]), and connected to by the IP address that was
//! checked: a name is never looked up again. It sends no cookie and no
//! credential, and follows no proxy setting, so nothing stands between the
//! check and the connection.
//!
//! **What a page can do.** It is parsed in a process of its own with no
//! environment and little memory ([`answer`]), which ends at the time
//! limit whether or not the brain is there to end it. So a page that
//! crashes, floods or stalls its reader costs one failed call, and a stop
//! is a kill, wherever the fetch is.

mod address;
mod text;

use std::io::{self, Read};
use std::net::{SocketAddr, TcpStream};
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use flate2::read::MultiGzDecoder;
use harness_http::{Body, Connection, Response};
use rustls::pki_types::ServerName;
use rustls::{ClientConnection, StreamOwned};
use serde::{Deserialize, Serialize};

use address::Address;

/// How long a fetch may take, from its start to its text.
const SECONDS: u32 = 60;
/// How long each address of a server gets to answer.
const CONNECT: Duration = Duration::from_secs(5);
/// The most of a page that is read, unpacked.
const BYTES: usize = 5 << 20;
const REDIRECTS: usize = 10;
/// How much of what an error page says is told.
const WHY: usize = 1000;
const MEMORY: libc::rlim_t = 1 << 30;

/// A page read.
#[derive(Serialize, Deserialize)]
pub struct Page {
    /// Where it came from, after any redirects.
    pub from: String,
    /// What its reader should know of how its text was made.
    pub notes: Vec<String>,
    pub text: String,
}

/// A fetch running in its own process. Dropped, it is killed.
pub struct Fetch(Arc<Mutex<Child>>);

impl Fetch {
    /// Read `address` in `program`, which must do nothing but
    /// [`answer`] it, and hand `done` the page or why there is none.
    pub fn start(
        mut program: Command,
        address: &str,
        done: impl FnOnce(Result<Page, String>) + Send + 'static,
    ) -> io::Result<Fetch> {
        program.arg(address).env_clear();
        // Where the certificate store is, on a machine that says.
        for name in ["SSL_CERT_FILE", "SSL_CERT_DIR"] {
            if let Some(value) = std::env::var_os(name) {
                program.env(name, value);
            }
        }
        let mut child = program
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut said = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let child = Arc::new(Mutex::new(child));
        let fetch = Fetch(Arc::clone(&child));
        thread::spawn(move || {
            let mut answer = Vec::new();
            let read = said.read_to_end(&mut answer);
            let ended = lock(&child).wait();
            let page = match (read, ended) {
                (Ok(_), Ok(ended)) => {
                    serde_json::from_slice(&answer).unwrap_or_else(|_| Err(unsaid(ended)))
                }
                (Err(e), _) | (_, Err(e)) => Err(e.to_string()),
            };
            done(page);
        });
        Ok(fetch)
    }
}

impl Drop for Fetch {
    fn drop(&mut self) {
        let mut child = lock(&self.0);
        // Refused only once it has ended.
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn lock(child: &Mutex<Child>) -> MutexGuard<'_, Child> {
    child.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Why a fetch's process that `ended` said nothing.
fn unsaid(ended: ExitStatus) -> String {
    match ended.signal() {
        Some(libc::SIGALRM) => format!("it took more than {SECONDS} seconds"),
        _ => format!("reading it failed ({ended})"),
    }
}

/// What the process a [`Fetch`] starts does: confine itself, read the page
/// at `address`, and return what to print.
pub fn answer(address: &str) -> String {
    let page = confine()
        .map_err(|e| format!("its reader could not be confined: {e}"))
        .and_then(|()| page(address));
    serde_json::to_string(&page).expect("a page is strings")
}

/// End this process at the time limit, and hold it to [`MEMORY`], below
/// the machine's other work. What asks the brain's whole tree to stop is
/// the brain's to answer: it kills this, and a later brain fetches again.
fn confine() -> io::Result<()> {
    let limit = |what, most| {
        let limit = libc::rlimit {
            rlim_cur: most,
            rlim_max: most,
        };
        // SAFETY: setrlimit reads one rlimit.
        match unsafe { libc::setrlimit(what, &raw const limit) } {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    };
    limit(libc::RLIMIT_AS, MEMORY)?;
    limit(libc::RLIMIT_CORE, 0)?;
    // SAFETY: each takes integers and touches no memory.
    unsafe {
        for asked in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            libc::signal(asked, libc::SIG_IGN);
        }
        libc::setpriority(libc::PRIO_PROCESS, 0, 10);
        libc::alarm(SECONDS);
    }
    Ok(())
}

fn page(asked: &str) -> Result<Page, String> {
    let mut address = Address::parse(asked)?;
    for _ in 0..=REDIRECTS {
        let mut response = ask(&address)?;
        let to = response.header("location").map(str::to_owned);
        if let (301 | 302 | 303 | 307 | 308, Some(to)) = (response.status, to) {
            address = address.join(&to)?;
            continue;
        }
        let kind = response
            .header("content-type")
            .unwrap_or_default()
            .to_owned();
        let (bytes, mut notes) = body(&mut response).map_err(|e| format!("{address}: {e}"))?;
        let read = text::text(&address, &kind, &bytes);
        if !(200..300).contains(&response.status) {
            let said = read.map(|(text, _)| text).unwrap_or_default();
            let said: String = said.chars().take(WHY).collect();
            return Err(format!("{address} answered {}: {said}", response.status));
        }
        let (text, more) = read.map_err(|why| format!("{address}: {why}"))?;
        notes.extend(more);
        return Ok(Page {
            from: address.to_string(),
            notes,
            text,
        });
    }
    Err(format!("{asked} redirects more than {REDIRECTS} times"))
}

/// Ask for `address`, from one of its server's public addresses.
fn ask(address: &Address) -> Result<Response, String> {
    let failed = |e: io::Error| format!("{address} could not be reached: {e}");
    let stream = connect(&address.public()?).map_err(failed)?;
    let stream: Box<dyn Connection> = match address.tls {
        false => Box::new(stream),
        true => {
            let tls = harness_http::tls().map_err(|e| e.0)?;
            let name = ServerName::try_from(address.host.clone())
                .map_err(|e| failed(io::Error::other(e)))?;
            let connection =
                ClientConnection::new(tls, name).map_err(|e| failed(io::Error::other(e)))?;
            Box::new(StreamOwned::new(connection, stream))
        }
    };
    let headers = [
        ("user-agent", "Mozilla/5.0 (compatible; agent-harness)"),
        (
            "accept",
            "text/markdown, text/html;q=0.9, text/plain;q=0.9, */*;q=0.5",
        ),
        ("accept-language", "en"),
        ("accept-encoding", "gzip"),
    ];
    harness_http::over(
        stream,
        "GET",
        &address.authority(),
        &address.path,
        &headers,
        &[],
    )
    .map_err(failed)
}

fn connect(addresses: &[SocketAddr]) -> io::Result<TcpStream> {
    let mut last = io::Error::from(io::ErrorKind::NotFound);
    for address in addresses {
        match TcpStream::connect_timeout(address, CONNECT) {
            Ok(stream) => return Ok(stream),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// A response's body, unpacked, up to [`BYTES`], and what is missing of it.
fn body(response: &mut Response) -> io::Result<(Vec<u8>, Vec<String>)> {
    let packed = response
        .header("content-encoding")
        .unwrap_or("identity")
        .to_ascii_lowercase();
    let body: &mut Body = &mut response.body;
    let mut body: Box<dyn Read + '_> = match packed.as_str() {
        "identity" => Box::new(body),
        "gzip" | "x-gzip" => Box::new(MultiGzDecoder::new(body)),
        other => {
            return Err(io::Error::other(format!(
                "it came packed as {other}, unasked"
            )));
        }
    };
    let mut bytes = Vec::new();
    let read = body.by_ref().take(BYTES as u64 + 1).read_to_end(&mut bytes);
    let mut notes = Vec::new();
    match read {
        Err(e) if bytes.is_empty() => return Err(e),
        Err(_) => notes.push("The connection ended before the whole of it came.".to_owned()),
        Ok(_) if bytes.len() > BYTES => {
            bytes.truncate(BYTES);
            notes.push(format!("Only its first {} MiB were read.", BYTES >> 20));
        }
        Ok(_) => {}
    }
    Ok((bytes, notes))
}
