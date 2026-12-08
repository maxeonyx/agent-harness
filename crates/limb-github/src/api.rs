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

const HOST: &str = "api.github.com";

/// GitHub, as one account sees it.
pub struct Api<'a> {
    pub tls: &'a Arc<ClientConfig>,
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
}

impl Error {
    /// Why the source could not be read, from this error.
    pub fn unseen(&self) -> Unseen {
        let said = format!("GitHub: {} ({})", self.message, self.kind);
        match self.kind.as_str() {
            "FORBIDDEN" => Unseen::SignedOut(said),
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
        let (_, _, body) = self.send("POST", "/graphql", &headers, body.as_bytes())?;
        let mut answer: Value = serde_json::from_slice(&body)
            .map_err(|e| Unseen::Malformed(format!("GitHub's GraphQL answer: {e}")))?;
        // An error with no type or message is still an error: it fails
        // what it is under with what GitHub did say.
        let errors: Vec<Error> = (answer["errors"].as_array().into_iter().flatten())
            .map(|e| Error {
                kind: e["type"].as_str().unwrap_or_default().to_owned(),
                message: e["message"].as_str().unwrap_or_default().to_owned(),
                alias: e["path"][0].as_str().unwrap_or_default().to_owned(),
            })
            .collect();
        if let Some(Error { message, .. }) = errors.iter().find(|e| e.kind == "RATE_LIMITED") {
            let until = (answer["data"]["rateLimit"]["resetAt"].as_str())
                .and_then(|at| crate::rules::iso(at).ok());
            return Err(match until {
                Some(until) => Unseen::Limited { until },
                None => Unseen::Malformed(format!("rate limited with no reset time: {message}")),
            });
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
        let unreachable = |e: std::io::Error| Unseen::Unreachable(format!("{HOST}: {e}"));
        let mut response =
            exchange(self.tls, method, HOST, path, &all, body, self.cancel).map_err(unreachable)?;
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
        match status {
            200..=299 | 304 => Ok((status, response.headers, bytes)),
            401 => Err(Unseen::SignedOut(message())),
            403 | 429 if exhausted || header("retry-after").is_some() => {
                let reset = header("x-ratelimit-reset").and_then(|s| s.parse::<i64>().ok());
                let after = header("retry-after").and_then(|s| s.parse::<i64>().ok());
                let until = match (reset, after) {
                    (Some(reset), _) if exhausted => Timestamp(reset * 1000),
                    (_, Some(after)) => Timestamp(harness_limb::now().0 + after * 1000),
                    _ => Timestamp(harness_limb::now().0 + 60_000),
                };
                Err(Unseen::Limited { until })
            }
            403 => Err(Unseen::SignedOut(message())),
            500..=599 => Err(Unseen::Unreachable(message())),
            _ => Err(Unseen::Malformed(message())),
        }
    }
}
