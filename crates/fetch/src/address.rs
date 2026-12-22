//! What a page's address names, and which machines may be reached by one.

use std::fmt;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs, UdpSocket};

/// An `http` or `https` address, in the parts a request is made of.
#[derive(Clone)]
pub struct Address {
    pub tls: bool,
    /// A name, or an IP address without brackets.
    pub host: String,
    port: Option<u16>,
    /// What to ask for, from its `/`, with its query.
    pub path: String,
}

impl Address {
    pub fn parse(text: &str) -> Result<Address, String> {
        let (scheme, rest) = text.split_once("://").unwrap_or(("", text));
        let tls = match scheme.to_ascii_lowercase().as_str() {
            "https" => true,
            "http" => false,
            _ => return Err(format!("`{text}` is not an http:// or https:// address")),
        };
        let rest = rest.split('#').next().unwrap_or_default();
        let (authority, path) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
        if authority.contains('@') {
            return Err(format!(
                "`{text}` holds a user name, and `read` signs in nowhere"
            ));
        }
        let bad = || format!("`{text}` names no server");
        let (host, port) = match authority.strip_prefix('[') {
            Some(v6) => {
                let (host, port) = v6.split_once(']').ok_or_else(bad)?;
                host.parse::<Ipv6Addr>().map_err(|_| bad())?;
                (host, port.strip_prefix(':'))
            }
            None => match authority.split_once(':') {
                Some((host, port)) => (host, Some(port)),
                None => (authority, None),
            },
        };
        let named = |b: u8| b.is_ascii_alphanumeric() || b"-._:".contains(&b);
        if !host.is_ascii() {
            return Err(format!("`{host}` must be written in ASCII, as `xn--…`"));
        }
        if host.is_empty() || !host.bytes().all(named) {
            return Err(bad());
        }
        let port = match port.filter(|p| !p.is_empty()) {
            Some(port) => Some(port.parse().map_err(|_| bad())?),
            None => None,
        };
        Ok(Address {
            tls,
            host: host.to_owned(),
            port,
            path: tidy(path),
        })
    }

    /// Where a redirect or a link from here to `location` leads.
    pub fn join(&self, location: &str) -> Result<Address, String> {
        let location = location.trim();
        let scheme = if self.tls { "https" } else { "http" };
        let own = self.path.split('?').next().unwrap_or_default();
        let absolute = location
            .split(['/', '?', '#'])
            .next()
            .is_some_and(|s| s.contains(':'));
        if absolute {
            return Address::parse(location);
        }
        if location.starts_with("//") {
            return Address::parse(&format!("{scheme}:{location}"));
        }
        let location = location.split('#').next().unwrap_or_default();
        let path = match location.as_bytes().first() {
            None => self.path.clone(),
            Some(b'/') => location.to_owned(),
            Some(b'?') => format!("{own}{location}"),
            Some(_) => {
                let directory = own.rfind('/').map_or("", |at| &own[..at]);
                format!("{directory}/{location}")
            }
        };
        Ok(Address {
            path: tidy(&path),
            ..self.clone()
        })
    }

    /// What to open to follow a link from here to `href`, with the place in
    /// that page it names; nothing for what is not a page, as `mailto:` is.
    pub fn follow(&self, href: &str) -> Option<String> {
        let to = self.join(href).ok()?;
        Some(match href.trim().split_once('#') {
            Some((_, place)) => format!("{to}#{}", escaped(place)),
            None => to.to_string(),
        })
    }

    pub fn authority(&self) -> String {
        let host = match self.host.contains(':') {
            true => format!("[{}]", self.host),
            false => self.host.clone(),
        };
        match self.port {
            Some(port) => format!("{host}:{port}"),
            None => host,
        }
    }

    /// The addresses of its server that anyone on the internet could reach,
    /// or why there are none. A connection is made to one of these, never to
    /// the name, which could have come to mean another machine.
    pub fn public(&self) -> Result<Vec<SocketAddr>, String> {
        let port = self.port.unwrap_or(if self.tls { 443 } else { 80 });
        let found: Vec<SocketAddr> = (self.host.as_str(), port)
            .to_socket_addrs()
            .map_err(|e| format!("`{}` could not be looked up: {e}", self.host))?
            .collect();
        let public: Vec<SocketAddr> = (found.into_iter())
            .filter(|a| public(a.ip()) && !near(a.ip()))
            .collect();
        match public.is_empty() {
            true => Err(format!(
                "`{}` is not on the public internet, and `read` opens only addresses that are",
                self.authority()
            )),
            false => Ok(public),
        }
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let scheme = if self.tls { "https" } else { "http" };
        write!(f, "{scheme}://{}{}", self.authority(), self.path)
    }
}

/// `path` with its `.` and `..` steps taken, and [`escaped`].
fn tidy(path: &str) -> String {
    let (path, query) = path.split_at(path.find('?').unwrap_or(path.len()));
    let mut steps: Vec<&str> = Vec::new();
    for step in path.split('/').skip(1) {
        match step {
            "." => {}
            ".." => {
                steps.pop();
            }
            step => steps.push(step),
        }
    }
    if path.ends_with("/.") || path.ends_with("/..") {
        steps.push("");
    }
    escaped(&format!("/{}{query}", steps.join("/")))
}

/// `text` with every byte a request line can't hold escaped.
fn escaped(text: &str) -> String {
    let mut escaped = String::new();
    for b in text.bytes() {
        match b {
            b'!'..=b'~' if !b"\"<>\\^`{|}".contains(&b) => escaped.push(char::from(b)),
            _ => escaped.push_str(&format!("%{b:02X}")),
        }
    }
    escaped
}

/// Whether `ip` is one the internet routes to a single machine: every block
/// IANA's special-purpose registries set aside is not.
fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, c, _] = ip.octets();
            !matches!(
                (a, b, c),
                (0 | 10 | 127 | 224.., _, _)
                    | (100, 64..=127, _)
                    | (169, 254, _)
                    | (172, 16..=31, _)
                    | (192, 0, 0 | 2)
                    | (192, 88, 99)
                    | (192, 168, _)
                    | (198, 18 | 19, _)
                    | (198, 51, 100)
                    | (203, 0, 113)
            )
        }
        // The one block given out so far is 2000::/3. Less, inside it:
        // 2001::/23 (Teredo among it), 2001:db8::/32, 2002::/16 (6to4) and
        // 3fff::/20. An IPv4 address written as an IPv6 one is outside it.
        IpAddr::V6(ip) => {
            let [a, b, ..] = ip.segments();
            (0x2000..0x4000).contains(&a)
                && !(a == 0x2001 && (b < 0x200 || b == 0xdb8))
                && a != 0x2002
                && !(a == 0x3fff && b < 0x1000)
        }
    }
}

/// Whether `ip` is this machine's own, or, for IPv6, on its own network:
/// a public address there can still be one the internet does not reach.
/// Asks the routing table, and sends nothing.
fn near(ip: IpAddr) -> bool {
    let from = || -> io::Result<IpAddr> {
        let any: IpAddr = match ip {
            IpAddr::V4(_) => Ipv4Addr::UNSPECIFIED.into(),
            IpAddr::V6(_) => Ipv6Addr::UNSPECIFIED.into(),
        };
        let socket = UdpSocket::bind((any, 0))?;
        socket.connect((ip, 9))?;
        Ok(socket.local_addr()?.ip())
    };
    match (ip, from()) {
        (IpAddr::V6(ip), Ok(IpAddr::V6(own))) => ip.segments()[..4] == own.segments()[..4],
        (ip, Ok(own)) => ip == own,
        // No way there at all, which connecting will say.
        (_, Err(_)) => false,
    }
}
