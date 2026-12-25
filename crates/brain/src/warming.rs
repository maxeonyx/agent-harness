//! Sending a waiting agent's last request again, for no answer, so the
//! provider keeps its context cached ([`harness_program::warm`]). It is no
//! turn of the agent's: it moves no task, and one that fails is only logged:
//! its next request then writes the context to the cache again.

use std::thread;

use harness_core::context::{Entry, EntryId};
use harness_core::fact::Fact;
use harness_core::id::ModelCallId;
use harness_core::model_call::{ModelCallEvent, Usage};
use harness_program::warm;
use harness_runtime::Cancel;
use harness_store::Store;

use crate::brain::{Brain, Event, now};

impl Brain {
    /// Send again each request that is due it, once.
    pub(crate) fn keep_warm(&mut self) {
        let due = warm::due(self.state(), &|v| self.value(v), now());
        self.warming.retain(|id| due.contains(id));
        for id in due {
            if self.warming.insert(id) {
                self.refresh(id);
            }
        }
    }

    fn refresh(&self, id: ModelCallId) {
        let state = self.state();
        let call = state
            .model_call(id)
            .expect("a request due again")
            .call
            .clone();
        let base: Vec<(EntryId, Entry)> = (state.context(call.base).into_iter())
            .map(|(id, entry)| (id, entry.clone()))
            .collect();
        let db = self.decider.storage().path().to_owned();
        let (client, events) = (self.client.clone(), self.events.clone());
        thread::spawn(move || {
            let base: Vec<(EntryId, &Entry)> = base.iter().map(|(id, e)| (*id, e)).collect();
            let used = Store::read(&db)
                .map_err(|e| e.to_string())
                .and_then(|store| {
                    let value = |id| store.value(id).ok().flatten();
                    client.refresh(&call, &base, value, &Cancel::new())
                });
            let _ = events.send(Event::Refreshed(id, used));
        });
    }

    pub(crate) fn refreshed(&mut self, id: ModelCallId, used: Result<Usage, String>) {
        let task = (self.state().model_call(id)).and_then(|m| self.state().task(m.call.task));
        let name = task.map_or("?", |t| t.name.as_str());
        match used {
            // Refused, it is logged, and nothing rests on it.
            Ok(usage) => {
                let _ = self.fact(Fact::ModelCall(id, ModelCallEvent::Refreshed { usage }));
            }
            Err(why) => outln!(
                "{:>7.1}s {name}  did not keep its context cached: {why}",
                self.elapsed()
            ),
        }
    }
}
