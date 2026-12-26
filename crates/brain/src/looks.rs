//! The look-ups running now: an agent's `find`, its `read` of a chat, of
//! Max's words or of a call's output, and the look before a `redact`, a
//! thread each. They only read, and may
//! read all that was ever said, so none runs on the loop, which everyone
//! waits for.
//!
//! One answers for the record as it was when it began: a chat that goes on,
//! compacts or ends meanwhile is shown as it stood. Its call is recorded as
//! dispatched only with its answer, in one batch, so the record never holds
//! one under way: a restart begins it again, and one stopped meanwhile is
//! settled as never sent, its answer dropped.

use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::thread;

use harness_core::call::Call;
use harness_core::id::{CallId, ValueId};
use harness_core::state::State;
use harness_core::task::Task;
use harness_core::value::Bytes;
use harness_face_web::{Feed, Running};
use harness_program::history::Index;
use harness_program::{history, meta, open, redact, render};
use harness_store::{Store, masked};

use crate::attempt::Acted;
use crate::brain::{Brain, Event, local, settled, words};
use crate::redacting::Seen;

/// How many run at once: the rest wait, undispatched, for one to end.
const AT_ONCE: usize = 8;

/// What a look-up found: what its agent reads, and what the program that
/// asked is given.
pub type Looked = Result<(Bytes, Option<Bytes>), String>;

impl Brain {
    /// Begin a look-up, if it is not under way and there is room for it.
    pub(crate) fn look_up(&mut self, id: CallId, call: &Call, task: &Task) -> Acted {
        if self.looks.len() >= AT_ONCE || !self.looks.insert(id) {
            return Ok(());
        }
        // Cheap: its maps are shared.
        let (state, call, task) = (self.state().clone(), call.clone(), task.clone());
        let db = self.decider.storage().path().to_owned();
        let (events, index) = (self.events.clone(), self.face.index.clone());
        let (feed, seen) = (self.feed.clone(), self.redacting.seen.clone());
        thread::spawn(move || {
            crate::yield_this_thread();
            let looked = panic::catch_unwind(AssertUnwindSafe(|| {
                look(&state, &db, &index, &feed, &seen, &call, &task)
            }))
            .unwrap_or_else(|_| Err("The harness broke on this call, a bug in it.".into()));
            let _ = events.send(Event::Looked(id, looked));
        });
        Ok(())
    }

    /// Settle the call a look-up answers, unless it was stopped meanwhile.
    pub(crate) fn looked(&mut self, id: CallId, looked: Looked) -> Acted {
        self.looks.remove(&id);
        if self.state().call(id).is_none_or(|c| c.settled.is_some()) {
            return Ok(());
        }
        let (said, value) = match looked {
            Ok((said, value)) => (Ok(said), value),
            Err(why) => (Err(why), None),
        };
        let mut batch = crate::brain::dispatched(id);
        settled(id, said, value, &mut batch);
        self.answer(id, batch)
    }
}

fn look(
    state: &State,
    db: &Path,
    index: &Index,
    feed: &Feed,
    seen: &Seen,
    call: &Call,
    task: &Task,
) -> Looked {
    let store =
        Store::read(db).map_err(|e| format!("The harness's record cannot be read: {e}."))?;
    let read = |id: ValueId| store.value(id).ok().flatten();
    let value = |id| read(id).unwrap_or_else(|| panic!("the value {id} is stored"));
    let input = render::arguments(&value(call.input));
    match call.tool.as_str() {
        history::FIND => Ok((history::find(state, index, &read, &local, &input)?, None)),
        meta::OUTPUT => {
            let so_far = |id| feed.so_far(Running::Call(id));
            let opened = open::output(state, &read, &value, &so_far, task, &input)?;
            Ok((opened.model, open::programs(call).then_some(opened.value)))
        }
        redact::REDACT => {
            let look = redact::asked(state, &input)
                .and_then(|asked| redact::Look::of(state, &read, asked))
                .map_err(|why| format!("Nothing is changed. {why}"))?;
            let look = std::cell::RefCell::new(look);
            let failed =
                |e| format!("Nothing is changed. The harness's record cannot be read: {e}.");
            store
                .each(
                    |id, bytes| look.borrow_mut().value(id, bytes),
                    |json| (look.borrow_mut()).record(json, |json, m| masked(json, m).is_ok()),
                )
                .map_err(failed)?;
            let (said, may) = look.into_inner().said(state)?;
            seen.lock().unwrap_or_else(|e| e.into_inner()).extend(may);
            Ok((words(&said), None))
        }
        _ => Ok((history::context(state, &read, &local, &input)?, None)),
    }
}
