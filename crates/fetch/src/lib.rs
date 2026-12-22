//! One page of the public web, as text a model reads, or a PDF there.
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
//! **What a page can do.** It is fetched and parsed in a confined process
//! ([`harness_confined`]), so a stop is a kill, wherever the fetch is.

mod address;
mod text;

use std::io::{self, Read};
use std::net::{SocketAddr, TcpStream};
use std::process::Command;
use std::time::Duration;

use flate2::read::MultiGzDecoder;
use harness_confined::Confined;
use harness_http::{Body, Connection, Response};
use harness_pdf::{Pages, Part};
use rustls::pki_types::ServerName;
use rustls::{ClientConnection, StreamOwned};
use serde::{Deserialize, Serialize};

use address::Address;

/// How long each address of a server gets to answer.
const CONNECT: Duration = Duration::from_secs(5);
/// The most of a page that is read, unpacked, unless it is a PDF.
const BYTES: usize = 5 << 20;
const REDIRECTS: usize = 10;
/// How much of what an error page says is told.
const WHY: usize = 1000;

/// A page read.
#[derive(Serialize, Deserialize)]
pub struct Page {
    /// Where it came from, after any redirects.
    pub from: String,
    /// What its reader should know of how it was read.
    pub notes: Vec<String>,
    pub content: Content,
}

#[derive(Serialize, Deserialize)]
pub enum Content {
    /// The whole of it.
    Text(String),
    /// The part asked for.
    Pdf(Pages),
}

/// Read `address` in `program`, a [`harness_confined::command`] which must
/// do nothing but [`answer`] it, and hand `done` the page or why there is
/// none.
pub fn start(
    mut program: Command,
    address: &str,
    part: Part,
    done: impl FnOnce(Result<Page, String>) + Send + 'static,
) -> io::Result<Confined> {
    program.arg(address).arg(serde_json::to_string(&part)?);
    // Where the certificate store is, on a machine that says.
    for name in ["SSL_CERT_FILE", "SSL_CERT_DIR"] {
        if let Some(value) = std::env::var_os(name) {
            program.env(name, value);
        }
    }
    Confined::start(program, done)
}

/// What the process [`start`] runs does: read the page at `address`, and of
/// a PDF the `part`, and return what to print.
pub fn answer(address: &str, part: &str) -> String {
    harness_confined::answer(|| {
        let part = serde_json::from_str(part).map_err(|e| format!("the part asked for: {e}"))?;
        page(address, part)
    })
}

fn page(asked: &str, part: Part) -> Result<Page, String> {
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
        let failed = |why: String| format!("{address}: {why}");
        if (200..300).contains(&response.status) && harness_pdf::is(&bytes) {
            return Ok(Page {
                from: address.to_string(),
                notes,
                content: Content::Pdf(harness_pdf::read(bytes, part).map_err(failed)?),
            });
        }
        let read = text::text(&address, &kind, &bytes);
        if !(200..300).contains(&response.status) {
            let said = read.map(|(text, _)| text).unwrap_or_default();
            let said: String = said.chars().take(WHY).collect();
            return Err(format!("{address} answered {}: {said}", response.status));
        }
        let (text, more) = read.map_err(failed)?;
        notes.extend(more);
        return Ok(Page {
            from: address.to_string(),
            notes,
            content: Content::Text(text),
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

/// A response's body, unpacked, and what is missing of it: up to [`BYTES`],
/// or for a PDF, which is no use in part, just past what is read of one.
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
    let mut read = body.by_ref().take(BYTES as u64 + 1).read_to_end(&mut bytes);
    let most = match harness_pdf::is(&bytes) {
        true => harness_pdf::BYTES + 1,
        false => BYTES,
    };
    if read.is_ok() && bytes.len() > BYTES && most > BYTES {
        let rest = (most - bytes.len()) as u64;
        read = body.take(rest).read_to_end(&mut bytes);
    }
    let mut notes = Vec::new();
    match read {
        Err(e) if bytes.is_empty() => return Err(e),
        Err(_) => notes.push("The connection ended before the whole of it came.".to_owned()),
        Ok(_) if bytes.len() > most => {
            bytes.truncate(most);
            notes.push(format!("Only its first {} MiB were read.", BYTES >> 20));
        }
        Ok(_) => {}
    }
    Ok((bytes, notes))
}
