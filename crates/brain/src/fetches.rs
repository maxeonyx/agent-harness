//! The open calls that read the web: a `read` of an address, a process each,
//! and a `web_search`, a request each. They are made from the record and
//! dropped without loss: one an earlier brain was running is started again,
//! since it only reads.

use std::thread;

use harness_confined::Confined;
use harness_core::call::CallEvent;
use harness_core::fact::{Batch, Fact};
use harness_core::id::CallId;
use harness_core::state::Todo;
use harness_fetch::{Content, Page};
use harness_program::open::{self, Opened};
use harness_program::web;
use harness_provider::{Found, resolve};
use harness_runtime::Cancel;
use serde_json::json;

use crate::attempt::Acted;
use crate::brain::{Brain, Event, local, now, settled};

/// How many run at once, however many a program asks for: the rest wait.
const AT_ONCE: usize = 8;

/// The flag that makes this executable the process of one fetch
/// ([`harness_fetch::answer`]).
pub const FETCH: &str = "--fetch";

/// The family of the model that searches. Haiku costs less, but it gave old
/// versions as the latest (twelve real questions each, December 2026).
const SEARCHER: &str = "sonnet";

/// A fetch or a search under way. Dropping it ends it.
pub(crate) enum Running {
    Fetch { _process: Confined },
    Search(Cancel),
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Running::Search(cancel) = self {
            cancel.now();
        }
    }
}

impl Brain {
    /// Bring the fetches and searches running here up to the record: start what is
    /// asked for, and end what was stopped. A brain shutting down starts
    /// none, and ends those still running as it goes.
    pub(crate) fn run_fetches(&mut self) {
        let state = self.state().clone();
        if state.shutdown().is_some() {
            return;
        }
        let open: Vec<CallId> = (state.open_calls())
            .filter(|(_, r)| {
                [web::FETCH, web::SEARCH].contains(&r.call.tool.as_str()) && r.dispatched.is_some()
            })
            .filter(|(_, r)| r.limb.and_then(|l| state.resolve(l)) == Some(self.brain))
            .map(|(id, _)| id)
            .collect();
        self.fetches.retain(|id, _| open.contains(id));
        for id in open {
            if state.stopped(id) {
                self.fetches.remove(&id);
                self.attempt(Todo::Settle(id), |brain| brain.interrupted(id));
            } else if !self.fetches.contains_key(&id) && self.fetches.len() < AT_ONCE {
                let tool = &state.call(id).expect("an open call").call.tool;
                let started = match tool == web::SEARCH {
                    true => self.start_search(id),
                    false => (self.start_fetch(id))
                        .map(|process| Running::Fetch { _process: process })
                        .map_err(|e| format!("The fetch could not start: {e}.")),
                };
                match started {
                    Ok(running) => {
                        self.fetches.insert(id, running);
                    }
                    Err(why) => self.attempt(Todo::Settle(id), |brain| brain.fail_call(id, &why)),
                }
            }
        }
    }

    fn start_fetch(&self, id: CallId) -> std::io::Result<Confined> {
        let record = self.state().call(id).expect("an open fetch");
        let input = self.value(record.call.input);
        let part = harness_pdf::Part {
            program: open::programs(&record.call),
            ..serde_json::from_slice(&input).unwrap_or_default()
        };
        let program = harness_confined::command(FETCH)?;
        let events = self.events.clone();
        harness_fetch::start(program, &web::asked(&input), part, move |page| {
            let _ = events.send(Event::Fetched(id, page));
        })
    }

    fn start_search(&self, id: CallId) -> Result<Running, String> {
        let record = self.state().call(id).expect("an open search");
        let query = web::query(&self.value(record.call.input))?;
        let offered = self.models.offered.now();
        let model = resolve(SEARCHER, offered.iter().map(|m| m.id.as_str()))
            .ok_or("Not searched: the provider has not said which models it offers yet.")?
            .to_owned();
        let (client, events, cancel) = (self.client.clone(), self.events.clone(), Cancel::new());
        let running = Running::Search(cancel.clone());
        thread::spawn(move || {
            let found = client.search(&model, &query, &local(now()), &cancel);
            let _ = events.send(Event::Searched(id, found.map(|found| (found, model))));
        });
        Ok(running)
    }

    /// A search ended: its call settles, unless it was stopped meanwhile.
    pub(crate) fn searched(&mut self, id: CallId, found: Result<(Found, String), String>) -> Acted {
        if self.fetches.remove(&id).is_none() {
            return Ok(());
        }
        let (found, model) = match found {
            Ok(found) => found,
            Err(why) => return self.fail_call(id, &format!("The web search gave nothing: {why}.")),
        };
        let call = &self.state().call(id).expect("a search that ran").call;
        let value = open::programs(call).then(|| json!(found));
        let used = json!({ "model": model, "usage": found.usage });
        let (values, outcome) = web::searched(&found.to_string(), &used, value);
        self.append(Batch {
            values,
            facts: vec![Fact::Call(id, CallEvent::Settled(outcome))],
        })
    }

    /// A fetch ended: its call settles, unless it was stopped meanwhile.
    pub(crate) fn fetched(&mut self, id: CallId, page: Result<Page, String>) -> Acted {
        if self.fetches.remove(&id).is_none() {
            return Ok(());
        }
        let call = &self.state().call(id).expect("a fetch that ran").call;
        let input = self.arguments(call.input);
        let mut value = None;
        let said = page.map(|page| {
            let head = web::head(&page.from, &page.notes, &input);
            let opened = match page.content {
                Content::Text(words) => Opened::of(vec![head], &words, &input),
                Content::Pdf(pages) => Opened::blocks(vec![head], &pages.model, &pages.words),
            };
            value = open::programs(call).then_some(opened.value);
            opened.model
        });
        let mut batch = Batch::default();
        settled(id, said, value, &mut batch);
        self.append(batch)
    }
}
