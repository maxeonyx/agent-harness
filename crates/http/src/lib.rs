//! One HTTP/1.1 exchange: all the HTTP the harness sends, without a client
//! library that hides its socket. The provider's requests run over TLS on a
//! socket a stop cuts ([`exchange`]), so one is cancellable wherever it is
//! blocked: connecting, in the handshake, waiting for the first byte,
//! mid-stream. Whoever decides for itself what it connects to brings its
//! own connection ([`over`]).
//!
//! It adds nothing its caller did not ask for: it keeps no cookies, follows
//! no redirect and reads no proxy from the environment.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::sync::Arc;
use std::time::Duration;

use harness_runtime::{Cancel, Socket};
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, StreamOwned};

/// How long a connect may take, and then each wait in the TLS handshake.
const CONNECT: Duration = Duration::from_secs(30);
/// How long a response may go with nothing arriving. A long thinking block
/// still sends pings well inside this.
const IDLE: Duration = Duration::from_secs(300);

/// The most bytes of one line, and lines of one head, a server may send.
const LINE: u64 = 64 << 10;
const LINES: usize = 1000;

/// What an exchange runs over.
pub trait Connection: Read + Write + Send {}
impl<T: Read + Write + Send> Connection for T {}

type Stream = BufReader<Box<dyn Connection>>;

/// A response whose head has arrived; its body is read as it streams.
pub struct Response {
    pub status: u16,
    /// Each header, its name lowercase, in the order they arrived.
    pub headers: Vec<(String, String)>,
    pub body: Body,
}

impl Response {
    /// A header's value, by its lowercase name.
    pub fn header(&self, name: &str) -> Option<&str> {
        find(&self.headers, name)
    }
}

fn find<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.as_str())
}

/// Why no server can be verified: the operating system's certificate store
/// is missing, empty or unreadable.
#[derive(Debug)]
pub struct TrustError(pub String);

impl std::fmt::Display for TrustError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for TrustError {}

/// TLS for every connection the harness makes: it trusts what the operating
/// system's certificate store trusts when this is called.
pub fn tls() -> Result<Arc<ClientConfig>, TrustError> {
    let found = rustls_native_certs::load_native_certs();
    // rustls_native_certs finds the store with openssl-probe: if either
    // changes where it looks, update this. On Manjaro `ca-certificates` is a
    // meta package with no files, so reinstalling it restores nothing: the
    // store is built by `update-ca-trust` (ca-certificates-utils) from the
    // roots ca-certificates-mozilla installs.
    let fix = "The harness reads the store where OpenSSL does: SSL_CERT_FILE and \
        SSL_CERT_DIR if either is set, else the system's, which on Manjaro is \
        /etc/ssl/certs/ca-certificates.crt and /etc/ssl/certs/, built by \
        `update-ca-trust` from the roots the ca-certificates-mozilla package \
        installs. `sudo update-ca-trust` rebuilds it, and `sudo pacman -S \
        ca-certificates-mozilla` reinstalls those roots and rebuilds it.";
    if !found.errors.is_empty() {
        let errors: Vec<String> = found.errors.iter().map(|e| format!("  {e}")).collect();
        return Err(TrustError(format!(
            "Cannot reach any server over TLS: the operating system's certificate store could not \
             be read, so the harness cannot tell which servers to trust. {} certificates \
             were read, and these failed:\n{}\n{fix}",
            found.certs.len(),
            errors.join("\n"),
        )));
    }
    let mut roots = rustls::RootCertStore::empty();
    roots.add_parsable_certificates(found.certs);
    if roots.is_empty() {
        return Err(TrustError(format!(
            "Cannot reach any server over TLS: the operating system's certificate store is missing \
             or holds no certificate, so the harness trusts no server. {fix}"
        )));
    }
    let tls =
        ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .expect("ring supports the default protocol versions")
            .with_root_certificates(roots)
            .with_no_client_auth();
    Ok(Arc::new(tls))
}

/// Send `method` with `body` to `https://{host}{path}` with `headers`
/// (`host` may name a port), and
/// read the response's head. Every wait ends in [`harness_runtime::Cancelled`]
/// once `cancel` is requested, and so does every read of the body.
pub fn exchange(
    tls: &Arc<ClientConfig>,
    method: &str,
    host: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
    cancel: &Cancel,
) -> io::Result<Response> {
    // `host` or `host:port`; the `host` header keeps the port, as HTTP asks.
    let (name, port) = match host.rsplit_once(':') {
        Some((name, port)) => (name, port.parse().map_err(io::Error::other)?),
        None => (host, 443),
    };
    let mut socket = Socket::connect(name, port, cancel, CONNECT, CONNECT)?;
    let name = ServerName::try_from(name.to_owned()).map_err(io::Error::other)?;
    let mut connection = ClientConnection::new(Arc::clone(tls), name).map_err(io::Error::other)?;
    // A connection can be taken and never answered, as by a hotel's network.
    // A server that thinks before it answers has shaken hands first.
    connection.complete_io(&mut socket)?;
    socket.idle(IDLE);
    let stream = Box::new(StreamOwned::new(connection, socket));
    over(stream, method, host, path, headers, body)
}

/// [`exchange`], on a connection already made: `host` is what its `host`
/// header says.
pub fn over(
    mut stream: Box<dyn Connection>,
    method: &str,
    host: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> io::Result<Response> {
    let mut head = format!("{method} {path} HTTP/1.1\r\nhost: {host}\r\nconnection: close\r\n");
    if method != "GET" {
        head.push_str(&format!("content-length: {}\r\n", body.len()));
    }
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()?;

    let mut stream = BufReader::new(stream);
    let (status, headers) = loop {
        let (status, headers) = head_of(&mut stream)?;
        // An interim head (100, 103) comes before the response's own.
        if status >= 200 {
            break (status, headers);
        }
    };
    let header = |name: &str| find(&headers, name).map(str::to_owned);
    let chunked = header("transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked"));
    let length = header("content-length").and_then(|v| v.parse::<u64>().ok());
    let body = match (chunked, length) {
        (true, _) => Body::Chunked { stream, left: 0 },
        (false, Some(left)) => Body::Length { stream, left },
        (false, None) => Body::Close(stream),
    };
    Ok(Response {
        status,
        headers,
        body,
    })
}

/// A status and the headers under it.
fn head_of(stream: &mut Stream) -> io::Result<(u16, Vec<(String, String)>)> {
    let status_line = line(stream)?;
    let status = (status_line.split(' ').nth(1))
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| invalid(format!("not a status line: {status_line:?}")))?;
    let mut headers = Vec::new();
    for _ in 0..LINES {
        let header = line(stream)?;
        if header.is_empty() {
            return Ok((status, headers));
        }
        if let Some((name, value)) = header.split_once(':') {
            headers.push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
        }
    }
    Err(invalid(format!("more than {LINES} headers")))
}

/// A response body, framed as its head said.
pub enum Body {
    Chunked {
        stream: Stream,
        left: usize,
    },
    Length {
        stream: Stream,
        left: u64,
    },
    /// Until the server closes the connection.
    Close(Stream),
    /// Made in this process, not read from a socket: the scripted model's.
    Local(Box<dyn Read + Send>),
    Done,
}

impl Read for Body {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Body::Done => Ok(0),
            Body::Close(stream) => stream.read(buf),
            Body::Local(body) => body.read(buf),
            Body::Length { stream, left } => {
                if *left == 0 {
                    return Ok(0);
                }
                let max = (*left).min(buf.len() as u64) as usize;
                let n = stream.read(&mut buf[..max])?;
                if n == 0 {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                *left -= n as u64;
                Ok(n)
            }
            Body::Chunked { stream, left } => {
                if *left == 0 {
                    let size = line(stream)?;
                    let size = size.split(';').next().unwrap_or_default().trim();
                    let size = usize::from_str_radix(size, 16)
                        .map_err(|_| invalid(format!("not a chunk size: {size:?}")))?;
                    if size == 0 {
                        // Trailers, then the end.
                        while !line(stream)?.is_empty() {}
                        *self = Body::Done;
                        return Ok(0);
                    }
                    *left = size;
                }
                let max = (*left).min(buf.len());
                let n = stream.read(&mut buf[..max])?;
                if n == 0 {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                *left -= n;
                if *left == 0 && !line(stream)?.is_empty() {
                    return Err(invalid("a chunk runs past its size".into()));
                }
                Ok(n)
            }
        }
    }
}

/// One CRLF-terminated line, without its ending.
fn line(stream: &mut impl BufRead) -> io::Result<String> {
    let mut line = Vec::new();
    stream.take(LINE).read_until(b'\n', &mut line)?;
    if line.is_empty() {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    if line.len() as u64 == LINE {
        return Err(invalid(format!("a line over {LINE} bytes")));
    }
    let line = String::from_utf8_lossy(&line);
    Ok(line.trim_end_matches(['\r', '\n']).to_owned())
}

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
