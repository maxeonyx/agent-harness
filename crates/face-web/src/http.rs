//! Just enough HTTP/1.1 for one page, its wasm, its contexts and its two
//! sockets (the tab's link and dictation): each request answered on its
//! own connection. A GET only reads; a request that changes anything is a
//! POST (an error report, a sign-in) or one of the sockets, which only the
//! page's script can open. What a page embeds, an agent's `<img>` or a link
//! Max follows, can only GET, so it can change nothing. A POST's body is
//! never read: what it says is in its query.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::Ipv4Addr;

pub struct Request {
    /// Whether it is a POST; otherwise it is a GET.
    pub post: bool,
    pub path: String,
    query: String,
    /// `Sec-WebSocket-Key`, when the request asks to become a WebSocket.
    pub websocket_key: Option<String>,
    host: Option<String>,
    forwarded_host: Option<String>,
    origin: Option<String>,
    fetch_site: Option<String>,
    fetch_dest: Option<String>,
}

impl Request {
    /// Whether a page of another site sent this request, as Max's browser
    /// says. Whoever reaches the face can act as Max, and a page he has open
    /// elsewhere can reach it through his browser: a WebSocket is not held to
    /// CORS, and a GET runs whether or not the page may read the answer. So
    /// the face answers only its own page, and a tab opened on it from
    /// elsewhere. A request is another site's when its `Origin` is not the
    /// host it was sent to, or when the browser marks it as from another site
    /// (`Sec-Fetch-Site`) and it is not a tab opening the page
    /// (`Sec-Fetch-Dest: document`): a frame of the page inside another
    /// site's would work for clicks that site steers. The host it was sent to
    /// is a proxy's `X-Forwarded-Host` when it names one, as Caddy does when
    /// it sends its upstream's as `Host`; a page cannot set that header on
    /// another site's request without a preflight, which the face refuses.
    /// A client that is not a browser sends none of these, and is answered.
    pub fn sent_by_another_site(&self) -> bool {
        let origin_elsewhere = self.origin.as_deref().is_some_and(|origin| {
            let authority = origin.split_once("://").map_or(origin, |(_, a)| a);
            Some(authority) != self.forwarded_host.as_deref().or(self.host.as_deref())
        });
        let fetched_from_elsewhere =
            matches!(self.fetch_site.as_deref(), Some("cross-site" | "same-site"))
                && !(self.fetch_dest.as_deref() == Some("document") && self.path == "/");
        origin_elsewhere || fetched_from_elsewhere
    }

    /// The name this was sent to, when only DNS says it means this machine
    /// and nothing vouches for it. Whoever owns such a name can point it here
    /// once Max has opened their page (DNS rebinding), and that page's
    /// requests are then this host's own, as [`Request::sent_by_another_site`]
    /// sees them.
    ///
    /// No name has to be listed, since the browser vouches for the rest: on a
    /// page that came over HTTPS, whose certificate no rebound name has here,
    /// it sends an `https` `Origin` or a `Sec-Fetch-Site`, and a script can
    /// set neither. An address, and `localhost` and the names under it, DNS
    /// does not decide.
    pub fn rebindable(&self) -> Option<&str> {
        let host = self.host.as_deref()?;
        let vouched = self.fetch_site.is_some()
            || (self.origin.as_deref()).is_some_and(|o| o.starts_with("https://"));
        let name = host.split(':').next().unwrap_or(host).to_ascii_lowercase();
        let fixed = host.starts_with('[')
            || name.parse::<Ipv4Addr>().is_ok()
            || name == "localhost"
            || name.ends_with(".localhost");
        (!vouched && !fixed).then_some(host)
    }

    /// A query parameter's value, undecoded.
    pub fn query(&self, name: &str) -> Option<&str> {
        self.params().find_map(|(k, v)| (k == name).then_some(v))
    }

    /// Each query parameter, its name and value undecoded.
    pub fn params(&self) -> impl Iterator<Item = (&str, &str)> {
        (self.query.split('&').filter(|p| !p.is_empty()))
            .map(|p| p.split_once('=').unwrap_or((p, "")))
    }
}

/// The longest request head accepted.
const HEAD_LIMIT: u64 = 16 * 1024;

pub fn read_request<S: Read + Write>(stream: S) -> io::Result<(Request, S)> {
    let invalid = |what: &str| io::Error::new(io::ErrorKind::InvalidData, what.to_string());
    let mut reader = BufReader::new(stream.take(HEAD_LIMIT));
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let (Some(method @ ("GET" | "POST")), Some(target)) = (parts.next(), parts.next()) else {
        return Err(invalid("not a GET or a POST"));
    };
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut request = Request {
        post: method == "POST",
        path: path.to_string(),
        query: query.to_string(),
        websocket_key: None,
        host: None,
        forwarded_host: None,
        origin: None,
        fetch_site: None,
        fetch_dest: None,
    };
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let value = Some(value.trim().to_string());
        match name.to_ascii_lowercase().as_str() {
            "sec-websocket-key" => request.websocket_key = value,
            "host" => request.host = value,
            "x-forwarded-host" => request.forwarded_host = value,
            "origin" => request.origin = value,
            "sec-fetch-site" => request.fetch_site = value,
            "sec-fetch-dest" => request.fetch_dest = value,
            _ => {}
        }
    }
    Ok((request, reader.into_inner().into_inner()))
}

/// What a response carries, which says who may keep it and what it may do.
/// Every response is read as the type it names (`nosniff`), never as one a
/// browser guesses from its bytes.
#[derive(Clone, Copy)]
pub enum Body {
    /// One of the page's own files, named by its build: stored forever.
    Page,
    /// The face's own answer, as of now: never stored, by the browser or
    /// anything between (`no-store`, the strictest directive, so no cache's
    /// own lifetime stands in for it).
    Now,
    /// What an agent or a tool wrote, or Max: never stored, as `Now`, so
    /// no disk holds it but the brain's; and sandboxed, so a picture an
    /// agent made that Max opens on its own (an SVG with a script) runs
    /// nothing as the page's origin.
    Output,
}

/// A whole response.
pub fn respond(
    stream: &mut impl Write,
    content_type: &str,
    body: &[u8],
    kind: Body,
) -> io::Result<()> {
    respond_with(stream, content_type, body, kind, "")
}

/// A whole response, with `extra` headers, each ending `\r\n`.
pub fn respond_with(
    stream: &mut impl Write,
    content_type: &str,
    body: &[u8],
    kind: Body,
    extra: &str,
) -> io::Result<()> {
    let headers = match kind {
        Body::Page => "Cache-Control: public, max-age=31536000, immutable\r\n",
        Body::Now => "Cache-Control: no-store\r\n",
        Body::Output => "Cache-Control: no-store\r\nContent-Security-Policy: sandbox\r\n",
    };
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
         X-Content-Type-Options: nosniff\r\n{headers}{extra}Connection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)?;
    stream.flush()
}

/// A failure, with why as plain text.
pub fn refuse(stream: &mut impl Write, status: &str, why: &str) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{why}",
        why.len()
    )?;
    stream.flush()
}

/// Send the browser on to `to`.
pub fn redirect(stream: &mut impl Write, to: &str) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 303 See Other\r\nLocation: {to}\r\nContent-Length: 0\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n"
    )?;
    stream.flush()
}

pub fn not_found(stream: &mut impl Write) -> io::Result<()> {
    refuse(stream, "404 Not Found", "")
}

/// Accept a WebSocket upgrade. The stream speaks WebSocket after this.
pub fn accept_websocket(stream: &mut impl Write, key: &str) -> io::Result<()> {
    let accept = tungstenite::handshake::derive_accept_key(key.as_bytes());
    write!(
        stream,
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Accept: {accept}\r\n\r\n"
    )?;
    stream.flush()
}
