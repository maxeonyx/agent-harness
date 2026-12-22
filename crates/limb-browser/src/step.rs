//! What one call did to the tabs it used: what each click and key landed
//! on, the requests it made its page send that weren't just reads, the
//! dialogs, and how the page then differed. A call's result ends with it,
//! so a miss shows at once, however the script acted.

use std::collections::HashMap;

use serde_json::Value as Json;

/// The most requests a report lists for a tab.
const REQUESTS: usize = 10;

/// A tab a call uses.
pub struct Used {
    /// As the call names it.
    pub name: String,
    pub target: String,
    pub session: String,
    /// What the script did there with the tab's own functions, in order.
    pub did: Vec<String>,
}

/// What a tab's page did while a call used it, from the browser's events.
#[derive(Default)]
pub struct Seen {
    /// The requests in flight, by id: which of `sent` each is, if any.
    flying: HashMap<String, Option<usize>>,
    /// Those that may change something on the page's own site.
    sent: Vec<Sent>,
    /// Each dialog the page opened, and how it was answered.
    pub dialogs: Vec<String>,
    /// Accept the next dialog, with this text for a prompt.
    pub accept: Option<String>,
}

struct Sent {
    what: String,
    outcome: Option<String>,
}

impl Seen {
    /// One event of the `Network` domain.
    pub fn network(&mut self, method: &str, params: &Json) {
        let id = params["requestId"].as_str().unwrap_or_default().to_owned();
        match method {
            "Network.requestWillBeSent" => {
                let sent = write(params).map(|what| {
                    self.sent.push(Sent {
                        what,
                        outcome: None,
                    });
                    self.sent.len() - 1
                });
                self.flying.insert(id, sent);
            }
            "Network.responseReceived" => {
                self.outcome(&id, || params["response"]["status"].to_string());
                // A stream stays open for as long as the page listens.
                if params["type"] == "EventSource" {
                    self.flying.remove(&id);
                }
            }
            "Network.loadingFailed" => {
                self.outcome(&id, || {
                    params["errorText"].as_str().unwrap_or("failed").to_owned()
                });
                self.flying.remove(&id);
            }
            "Network.loadingFinished" => {
                self.flying.remove(&id);
            }
            _ => {}
        }
    }

    fn outcome(&mut self, id: &str, said: impl FnOnce() -> String) {
        if let Some(Some(n)) = self.flying.get(id)
            && let Some(sent) = self.sent.get_mut(*n)
        {
            sent.outcome.get_or_insert_with(said);
        }
    }

    pub fn busy(&self) -> bool {
        !self.flying.is_empty()
    }

    /// Whether it sent anything that may have changed something.
    pub fn wrote(&self) -> bool {
        !self.sent.is_empty()
    }
}

/// The request `Network.requestWillBeSent` tells of, if it isn't just a
/// read and goes to the site of the page that sent it: `DELETE
/// chatgpt.com/backend-api/conversation/68f…`, with a GraphQL operation's
/// name.
fn write(params: &Json) -> Option<String> {
    let request = &params["request"];
    let method = request["method"].as_str()?;
    if matches!(method, "GET" | "HEAD" | "OPTIONS") || params["type"] == "Ping" {
        return None;
    }
    let (host, path) = place(request["url"].as_str()?)?;
    let (page, _) = place(params["documentURL"].as_str()?)?;
    if site(host) != site(page) {
        return None;
    }
    let operation = (request["postData"].as_str())
        .and_then(|body| serde_json::from_str::<Json>(body).ok())
        .and_then(|body| Some(format!(" ({})", body["operationName"].as_str()?)))
        .unwrap_or_default();
    Some(format!("{method} {host}{}{operation}", cut(path, 120)))
}

/// A URL's host and its path without the query.
fn place(url: &str) -> Option<(&str, &str)> {
    let rest = url.split_once("://")?.1;
    let end = rest.find(['?', '#']).unwrap_or(rest.len());
    let rest = &rest[..end];
    Some(rest.split_at(rest.find('/').unwrap_or(rest.len())))
}

/// The site a host is of, near enough to leave out who else a page calls:
/// its last two names, or three where the second is short (`co.nz`).
fn site(host: &str) -> &str {
    let mut dots = host.rmatch_indices('.').map(|(at, _)| at);
    let (Some(last), second) = (dots.next(), dots.next()) else {
        return host;
    };
    let from = match second {
        Some(second) if last - second <= 4 => dots.next(),
        second => second,
    };
    &host[from.map_or(0, |at| at + 1)..]
}

fn cut(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// The report on one tab, or `None` if nothing happened there. `changed` is
/// how its page differs (`changed` in `page.js`); `opened` the tabs that
/// came while the call ran.
pub fn report(
    used: &Used,
    seen: &Seen,
    changed: &Result<Json, String>,
    opened: &[String],
) -> Option<String> {
    let mut lines = used.did.clone();
    lines.extend(seen.dialogs.iter().cloned());
    let mut sent: Vec<(String, usize)> = Vec::new();
    for s in &seen.sent {
        let outcome = s.outcome.as_deref().unwrap_or("no answer yet");
        let said = format!("the page sent {} → {outcome}", s.what);
        match sent.iter_mut().find(|(other, _)| *other == said) {
            Some((_, times)) => *times += 1,
            None => sent.push((said, 1)),
        }
    }
    let more = sent.len().saturating_sub(REQUESTS);
    lines.extend(sent.into_iter().take(REQUESTS).map(|(said, times)| {
        if times > 1 {
            format!("{said} ({times} times)")
        } else {
            said
        }
    }));
    if more > 0 {
        lines.push(format!("the page sent {more} other kinds of request"));
    }
    lines.extend(opened.iter().map(|tab| format!("opened the tab {tab}")));
    let acted = !lines.is_empty();
    match changed {
        Ok(page) => {
            let (url, title) = (&page["url"], &page["title"]);
            if page["loaded"] == true {
                lines.push(format!("a page loaded: {title} at {url}"));
            } else {
                if page["moved"] == true {
                    lines.push(format!("the URL is now {url}, titled {title}"));
                }
                let texts = |key: &str| -> Vec<&str> {
                    (page[key].as_array().into_iter().flatten())
                        .filter_map(Json::as_str)
                        .collect()
                };
                // Text also changes by itself: it is only told of a step
                // that did something.
                if acted {
                    let (gone, came) = (texts("gone"), texts("came"));
                    if gone.is_empty() && came.is_empty() && page["moved"] != true {
                        lines.push("the page's text did not change".into());
                    }
                    for (said, texts) in [("gone from the page", gone), ("new on the page", came)] {
                        if !texts.is_empty() {
                            lines.push(format!("{said}:\n    {}", texts.join("\n    ")));
                        }
                    }
                }
            }
        }
        Err(e) if acted => lines.push(format!("could not read the page after it: {e}")),
        Err(_) => {}
    }
    (!lines.is_empty()).then(|| {
        format!(
            "What happened in `{}`:\n- {}",
            used.name,
            lines.join("\n- ")
        )
    })
}
