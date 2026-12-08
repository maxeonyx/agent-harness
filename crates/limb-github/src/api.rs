//! GitHub's API over HTTPS: the notifications poll and GraphQL, each
//! answer or why there was none, as an [`Unseen`].

use std::io::Read;
use std::sync::Arc;

use harness_core::id::Timestamp;
use harness_core::outside::Unseen;
use harness_provider::exchange;
use harness_runtime::Cancel;
use rustls::ClientConfig;
use serde_json::{Value, json};

/// The shortest wait for a rate limit: a reset already past, or one
/// GitHub did not give, is waited for this long, never not at all.
pub const FLOOR: i64 = 60_000;

/// GitHub, as one account sees it.
pub struct Api<'a> {
    pub tls: &'a Arc<ClientConfig>,
    /// `host` or `host:port`, spoken to over HTTPS: `api.github.com`.
    pub host: &'a str,
    pub token: &'a str,
    pub cancel: &'a Cancel,
}

/// What the notifications poll found.
pub struct Polled {
    /// Something changed since the last poll (or this is the first).
    pub changed: bool,
    /// To send as `If-Modified-Since` next time.
    pub last_modified: Option<String>,
    /// How long GitHub asks to wait before the next poll, in seconds.
    pub every: Option<u64>,
}

/// One GraphQL answer: its data, and the errors beside it (one per part
/// that could not be read, such as a pull request that no longer exists).
pub struct Answer {
    pub data: Value,
    pub errors: Vec<Error>,
    /// Rate-limit points this query cost, and those left this hour.
    pub cost: u64,
    pub remaining: u64,
}

/// A part of a GraphQL answer that could not be read.
pub struct Error {
    /// `NOT_FOUND`, `FORBIDDEN` (a SAML organisation the token is not
    /// authorised for), and so on; empty where GitHub gives none.
    pub kind: String,
    pub message: String,
    /// The alias the error is under: `t0` for a watched pull request,
    /// `s0` for a search; empty for the whole query.
    pub alias: String,
    /// Under one of a search's nodes, not the search itself.
    pub in_node: bool,
}

impl Error {
    /// Why the source could not be read, from this error. `FORBIDDEN` is
    /// signed out only for the whole query: under a part (one pull request,
    /// one search) it says nothing about the token, so it is malformed.
    pub fn unseen(&self) -> Unseen {
        let said = format!("GitHub: {} ({})", self.message, self.kind);
        match self.kind.as_str() {
            "FORBIDDEN" if self.alias.is_empty() => Unseen::SignedOut(said),
            _ => Unseen::Malformed(said),
        }
    }
}

impl Api<'_> {
    /// Whether anything in the account's notifications changed since the
    /// poll that returned `since`. A 304 costs no rate limit.
    pub fn notifications(&self, since: Option<&str>) -> Result<Polled, Unseen> {
        let mut headers = vec![("accept", "application/vnd.github+json")];
        if let Some(since) = since {
            headers.push(("if-modified-since", since));
        }
        let (status, response, _) = self.send("GET", "/notifications", &headers, b"")?;
        let header = |n: &str| {
            response
                .iter()
                .find(|(k, _)| k == n)
                .map(|(_, v)| v.clone())
        };
        Ok(Polled {
            changed: status != 304,
            last_modified: header("last-modified").or_else(|| since.map(str::to_owned)),
            every: header("x-poll-interval").and_then(|v| v.parse().ok()),
        })
    }

    /// Run `query` with `variables`. Only an answer with no data at all is
    /// a failure: parts that could not be read come back as `errors`.
    pub fn graphql(&self, query: &str, variables: Value) -> Result<Answer, Unseen> {
        let body = json!({"query": query, "variables": variables}).to_string();
        let headers = [("content-type", "application/json")];
        let (_, headers, body) = self.send("POST", "/graphql", &headers, body.as_bytes())?;
        let mut answer: Value = serde_json::from_slice(&body)
            .map_err(|e| Unseen::Malformed(format!("GitHub's GraphQL answer: {e}")))?;
        // An error with no type or message is still an error: it fails
        // what it is under with what GitHub did say.
        let errors: Vec<Error> = (answer["errors"].as_array().into_iter().flatten())
            .map(|e| Error {
                kind: e["type"].as_str().unwrap_or_default().to_owned(),
                message: e["message"].as_str().unwrap_or_default().to_owned(),
                alias: e["path"][0].as_str().unwrap_or_default().to_owned(),
                in_node: e["path"][1].as_str() == Some("nodes"),
            })
            .collect();
        // GraphQL's own limit comes as a 200 with no data; its reset is in
        // the headers.
        if errors.iter().any(|e| e.kind == "RATE_LIMITED") {
            return Err(limited(reset(&headers)));
        }
        let data = answer["data"].take();
        if data.is_null() {
            let said: Vec<&str> = errors.iter().map(|e| e.message.as_str()).collect();
            return Err(Unseen::Malformed(format!(
                "GitHub's GraphQL answer has no data: {}",
                said.join("; ")
            )));
        }
        // The points feed only the log line, so a missing figure shows 0.
        let limit = &data["rateLimit"];
        Ok(Answer {
            cost: limit["cost"].as_u64().unwrap_or_default(),
            remaining: limit["remaining"].as_u64().unwrap_or_default(),
            errors,
            data,
        })
    }

    /// One request, with the token; a status that is not an answer
    /// becomes why the source could not be read.
    #[allow(clippy::type_complexity)]
    fn send(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> Result<(u16, Vec<(String, String)>, Vec<u8>), Unseen> {
        let authorization = format!("Bearer {}", self.token);
        let mut all = vec![
            ("authorization", authorization.as_str()),
            ("user-agent", "agent-harness"),
            ("x-github-api-version", "2022-11-28"),
        ];
        all.extend_from_slice(headers);
        let host = self.host;
        let unreachable = |e: std::io::Error| Unseen::Unreachable(format!("{host}: {e}"));
        let mut response =
            exchange(self.tls, method, host, path, &all, body, self.cancel).map_err(unreachable)?;
        let mut bytes = Vec::new();
        (response.body.read_to_end(&mut bytes)).map_err(unreachable)?;
        let status = response.status;
        let header = |n: &str| response.header(n).map(str::to_owned);
        let message = || {
            let said = serde_json::from_slice::<Value>(&bytes).ok();
            let said = said.as_ref().and_then(|v| v["message"].as_str());
            format!("GitHub: {} (HTTP {status})", said.unwrap_or("no message"))
        };
        let exhausted = header("x-ratelimit-remaining").as_deref() == Some("0");
        let after = header("retry-after").and_then(|s| s.parse::<i64>().ok());
        // A secondary limit is a 403 that says so in its message, and may
        // come with neither header.
        let says_limit = message().to_lowercase().contains("rate limit");
        match status {
            200..=299 | 304 => Ok((status, response.headers, bytes)),
            401 => Err(Unseen::SignedOut(message())),
            403 | 429 if exhausted || after.is_some() || says_limit || status == 429 => {
                let until = match after {
                    Some(after) if !exhausted => {
                        Some(Timestamp(harness_limb::now().0 + after * 1000))
                    }
                    _ => reset(&response.headers),
                };
                Err(limited(until))
            }
            403 => Err(Unseen::SignedOut(message())),
            500..=599 => Err(Unseen::Unreachable(message())),
            _ => Err(Unseen::Malformed(message())),
        }
    }
}

/// When the rate limit resets, from GitHub's `x-ratelimit-reset` (seconds
/// since the epoch), if it gave one.
fn reset(headers: &[(String, String)]) -> Option<Timestamp> {
    let (_, at) = headers.iter().find(|(k, _)| k == "x-ratelimit-reset")?;
    Some(Timestamp(at.parse::<i64>().ok()? * 1000))
}

/// Limited until `until`, but never less than [`FLOOR`] from now.
fn limited(until: Option<Timestamp>) -> Unseen {
    let floor = harness_limb::now().0 + FLOOR;
    let until = Timestamp(until.map_or(floor, |t| t.0.max(floor)));
    Unseen::Limited { until }
}
