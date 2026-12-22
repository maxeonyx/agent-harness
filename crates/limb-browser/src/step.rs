//! What a call did to a tab: what its click or key landed on, the requests
//! it made the page send that weren't just reads, the dialogs, and how the
//! page then differed. The call's result says it, so a miss shows at once.
//!
//! A tab a call has used stays watched for a while after it ([`Seen`]), so
//! what comes later (a request's answer, a page that says it could not
//! save) is told with the next call there rather than lost: everything the
//! page does is in exactly one report.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use serde_json::Value as Json;

/// The most requests a report lists for a tab.
const REQUESTS: usize = 10;

/// How a report says a request went to the page's own site, which is what
/// is kept of it first ([`harness_core::limb::Tool::shown`]).
pub const SENT: &str = "the page sent ";

/// How often one request starts while a call settles before it is taken
/// for the page's own polling.
const POLLS: usize = 3;

/// How to answer the page's next question.
#[derive(Clone)]
pub enum Answer {
    /// With this text, for a prompt.
    Accept(String),
    Dismiss,
}

/// A tab a call uses.
pub struct Used {
    /// As the call names it.
    pub name: String,
    pub target: String,
    pub session: String,
    /// What the call did there, in order.
    pub did: Vec<String>,
    /// What the page had done since the last call there.
    pub before: Report,
}

/// What happened in a tab.
#[derive(Default)]
pub struct Report {
    /// What was done and what it set off.
    pub said: Vec<String>,
    /// How the page then differed.
    pub more: Vec<String>,
}

impl Report {
    /// The first line says what matters, the rest how the page changed.
    pub fn text(&self) -> String {
        let mut lines = vec![self.said.join("; ")];
        lines.extend(self.more.iter().cloned());
        lines.retain(|l| !l.is_empty());
        lines.join("\n")
    }
}

/// What a tab's page does while calls use it, from the browser's events.
pub struct Seen {
    /// A call is using the tab now.
    pub using: bool,
    /// The browser tells of its requests.
    pub heard: bool,
    /// When one last did.
    used: Instant,
    /// What a call that is settling waits for: the requests in flight that
    /// began since it did, by id, each as its method and place.
    flying: HashMap<String, String>,
    /// How often each began since the call did.
    began: HashMap<String, usize>,
    /// Those that never leave the page quiet: its polling and its streams.
    endless: HashSet<String>,
    /// When one last began or ended.
    stirred: Instant,
    /// Those that may change something on the page's own site.
    sent: Vec<Sent>,
    /// Each dialog the page opened, and how it was answered.
    dialogs: Vec<String>,
    /// A dialog that opened with no call to answer it: its kind and words.
    /// It holds the page until one does.
    pub open: Option<(String, String)>,
    pub answer: Option<Answer>,
    /// A question was dismissed that no one had said how to answer.
    pub unanswered: bool,
}

struct Sent {
    id: String,
    what: String,
    outcome: Option<String>,
    /// A report said it had no answer yet.
    told: bool,
}

impl Default for Seen {
    fn default() -> Seen {
        let now = Instant::now();
        Seen {
            using: false,
            heard: false,
            used: now,
            flying: HashMap::new(),
            began: HashMap::new(),
            endless: HashSet::new(),
            stirred: now,
            sent: Vec::new(),
            dialogs: Vec::new(),
            open: None,
            answer: None,
            unanswered: false,
        }
    }
}

impl Seen {
    /// A call begins to use the tab: it waits for nothing begun before it.
    pub fn begin(&mut self, answer: Option<Answer>) {
        self.using = true;
        self.unanswered = false;
        self.answer = answer;
        self.flying.clear();
        self.began.clear();
    }

    /// Whether no call has used the tab for this long.
    pub fn idle(&self, long: Duration) -> bool {
        !self.using && self.used.elapsed() > long
    }

    /// One event of the `Network` domain.
    pub fn network(&mut self, method: &str, params: &Json) {
        let id = params["requestId"].as_str().unwrap_or_default();
        match method {
            "Network.requestWillBeSent" => {
                let request = &params["request"];
                let url = request["url"].as_str().unwrap_or_default();
                let place = place(url).map_or(url.to_owned(), |(host, path)| {
                    format!(
                        "{} {host}{path}",
                        request["method"].as_str().unwrap_or("GET")
                    )
                });
                if let Some(what) = write(params) {
                    self.sent.push(Sent {
                        id: id.to_owned(),
                        what,
                        outcome: None,
                        told: false,
                    });
                }
                if !self.endless.contains(&place) {
                    *self.began.entry(place.clone()).or_default() += 1;
                    self.flying.insert(id.to_owned(), place);
                    self.stirred = Instant::now();
                }
            }
            "Network.responseReceived" => {
                self.outcome(id, || params["response"]["status"].to_string());
                // A stream stays open for as long as the page listens.
                if params["type"] == "EventSource" {
                    self.flying.remove(id);
                }
            }
            "Network.loadingFailed" => {
                self.outcome(id, || {
                    params["errorText"].as_str().unwrap_or("failed").to_owned()
                });
                self.landed(id);
            }
            "Network.loadingFinished" => self.landed(id),
            _ => {}
        }
    }

    fn landed(&mut self, id: &str) {
        if self.flying.remove(id).is_some() {
            self.stirred = Instant::now();
        }
    }

    fn outcome(&mut self, id: &str, said: impl FnOnce() -> String) {
        if let Some(sent) = self.sent.iter_mut().rev().find(|s| s.id == id) {
            sent.outcome.get_or_insert_with(said);
        }
    }

    /// Whether the page has had nothing in flight for `quiet`, `since` at
    /// the earliest.
    pub fn still(&self, since: Instant, quiet: Duration) -> bool {
        self.flying.is_empty() && self.stirred.max(since).elapsed() >= quiet
    }

    /// The page did not settle in the time it had: what kept it busy will
    /// again, and no later call waits for it. One slow write is not that.
    pub fn give_up(&mut self) {
        let polls = self.began.iter().filter(|(_, n)| **n >= POLLS);
        self.endless.extend(polls.map(|(place, _)| place.clone()));
        let reads = self.flying.values().filter(|p| p.starts_with("GET "));
        self.endless.extend(reads.cloned());
    }

    /// A dialog `page` opened while a call uses the tab, of this kind and with
    /// these words, and how it is answered: with this text, or dismissed.
    pub fn dialog(&mut self, page: &str, kind: &str, words: &str) -> Option<String> {
        let (answer, how) = match &self.answer {
            Some(Answer::Accept(_)) => match self.answer.take() {
                Some(Answer::Accept(text)) => (Some(text), "accepted"),
                _ => (None, "dismissed"),
            },
            _ if kind == "alert" => (Some(String::new()), "closed"),
            Some(Answer::Dismiss) => (None, "dismissed"),
            None => {
                self.unanswered = true;
                (
                    None,
                    "dismissed, as nothing said to accept it: `accept` on the call that opens it does",
                )
            }
        };
        self.dialogs
            .push(format!("{page} asked ({kind}) {words}, which was {how}"));
        answer
    }

    /// The call is done with the tab: the dialogs no report has told yet.
    pub fn leave(&mut self) -> Vec<String> {
        self.using = false;
        self.answer = None;
        self.used = Instant::now();
        std::mem::take(&mut self.dialogs)
    }

    /// Whether it sent anything that may have changed something.
    pub fn wrote(&self) -> bool {
        self.sent.iter().any(|s| !s.told)
    }

    /// What no report has told yet: the dialogs and the requests, with an
    /// answer that has come since one said there was none.
    fn tell(&mut self) -> Vec<String> {
        let mut lines = self.leave();
        let mut sent: Vec<(String, usize)> = Vec::new();
        for s in &mut self.sent {
            if s.told && s.outcome.is_none() {
                continue;
            }
            let outcome = s.outcome.as_deref().unwrap_or("no answer yet");
            let said = format!("{SENT}{} → {outcome}", s.what);
            s.told = true;
            match sent.iter_mut().find(|(other, _)| *other == said) {
                Some((_, times)) => *times += 1,
                None => sent.push((said, 1)),
            }
        }
        self.sent.retain(|s| s.outcome.is_none());
        let more = sent.len().saturating_sub(REQUESTS);
        lines.extend(sent.into_iter().take(REQUESTS).map(|(said, times)| {
            if times > 1 {
                format!("{said} ({times} times)")
            } else {
                said
            }
        }));
        if more > 0 {
            lines.push(format!("{SENT}{more} other kinds of request"));
        }
        lines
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

/// What happened in a tab a call `did` something in, from what its page was
/// `seen` to do and how it `changed` (`changed` in `page.js`). Nothing, if nothing did: text also changes by itself, so it is
/// told only of a call that did something, and `quietly` is one whose
/// effect its own words say.
pub fn report(
    did: &[String],
    seen: &mut Seen,
    changed: &Result<Json, String>,
    quietly: bool,
) -> Report {
    let mut said = did.to_vec();
    if let Ok(page) = changed
        && let (Some(last), Some(state)) = (said.last_mut(), page["state"].as_str())
    {
        last.push_str(&format!(", {state}"));
    }
    said.extend(seen.tell());
    let acted = !said.is_empty();
    let mut more = Vec::new();
    match changed {
        Ok(page) => {
            let (url, title) = (&page["url"], &page["title"]);
            if page["loaded"] == true {
                said.push(format!("a page loaded: {title} at {url}"));
                return Report { said, more };
            }
            if page["moved"] == true {
                said.push(format!("the URL is now {url}, titled {title}"));
            }
            for (key, words) in [("gone", "gone from the page"), ("came", "new on the page")] {
                let texts: Vec<&str> = (page[key].as_array().into_iter().flatten())
                    .filter_map(Json::as_str)
                    .collect();
                if acted && !texts.is_empty() {
                    more.push(format!("{words}:\n  {}", texts.join("\n  ")));
                }
            }
            if acted && !quietly && more.is_empty() && page["moved"] != true {
                said.push("the page's text did not change".into());
            }
        }
        Err(e) if acted => said.push(format!("could not read the page after it: {e}")),
        Err(_) => {}
    }
    Report { said, more }
}
