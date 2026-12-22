//! The fetches of open `read`s of web addresses, a process each, made from
//! the record and dropped without loss: one an earlier brain was running is
//! started again, since it only reads.

use harness_confined::Confined;
use harness_core::call::{CallEvent, Outcome};
use harness_core::fact::{Batch, Fact};
use harness_core::id::CallId;
use harness_fetch::{Content, Page};
use harness_program::open::{self, Opened};
use harness_program::web;

use crate::brain::{Brain, Event, settled};

/// How many run at once, however many a program asks for: the rest wait.
const AT_ONCE: usize = 8;

/// The flag that makes this executable the process of one fetch
/// ([`harness_fetch::answer`]).
pub const FETCH: &str = "--fetch";

impl Brain {
    /// Bring the fetches running here up to the record: start what is
    /// asked for, and end what was stopped. A brain shutting down starts
    /// none, and ends those still running as it goes.
    pub(crate) fn run_fetches(&mut self) {
        let state = self.state().clone();
        if state.shutdown().is_some() {
            return;
        }
        let open: Vec<CallId> = (state.open_calls())
            .filter(|(_, r)| r.call.tool == web::FETCH && r.dispatched.is_some())
            .filter(|(_, r)| r.limb.and_then(|l| state.resolve(l)) == Some(self.brain))
            .map(|(id, _)| id)
            .collect();
        self.fetches.retain(|id, _| open.contains(id));
        for id in open {
            if state.stopped(id) {
                self.fetches.remove(&id);
                let outcome = Outcome::Interrupted { partial: None };
                self.fact(Fact::Call(id, CallEvent::Settled(outcome)));
            } else if !self.fetches.contains_key(&id) && self.fetches.len() < AT_ONCE {
                match self.start_fetch(id) {
                    Ok(fetch) => {
                        self.fetches.insert(id, fetch);
                    }
                    Err(e) => self.fail_call(id, &format!("The fetch could not start: {e}.")),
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

    /// A fetch ended: its call settles, unless it was stopped meanwhile.
    pub(crate) fn fetched(&mut self, id: CallId, page: Result<Page, String>) {
        if self.fetches.remove(&id).is_none() {
            return;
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
        self.append(batch);
    }
}
