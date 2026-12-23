//! What the brain does when an act of its own fails.
//!
//! Each act is attempted for one [`Todo`]. If the state refuses what it
//! says, or it panics, the smallest thing it concerned is given up, in the
//! record, so that neither this brain nor the next meets it again: the
//! call, or the request, or else the task's turn. Only a task that no turn
//! of Max's stands behind fails whole, which its owner hears. Where even
//! that is refused, or nothing can be given up, the act waits a while.
//!
//! A panic then ends the brain, so nothing it left half changed in memory
//! is read again: giving up reads only the state, which is replaced whole
//! once a record is stored.

use std::panic::{self, AssertUnwindSafe};
use std::time::{Duration, Instant};

use harness_core::fact::{Fact, Refusal};
use harness_core::id::TaskId;
use harness_core::model_call::{Ending, ModelCallEvent};
use harness_core::state::Todo;
use harness_core::task::{Drain, Input, Mode, Pause, TaskEvent};

use crate::brain::Brain;

/// What came of saying something: a refusal is a bug in the brain, logged
/// where it was said ([`Brain::append`]).
pub(crate) type Acted = Result<(), Refusal>;

/// How long an act that was refused is not tried again.
const HELD: Duration = Duration::from_secs(60);

/// The acts refused lately, and when.
#[derive(Default)]
pub(crate) struct Held(Vec<(Todo, Instant)>);

impl Held {
    pub(crate) fn has(&self, due: &Todo) -> bool {
        (self.0.iter()).any(|(held, at)| held == due && at.elapsed() < HELD)
    }

    fn hold(&mut self, due: Todo) {
        self.0.retain(|(_, at)| at.elapsed() < HELD);
        self.0.push((due, Instant::now()));
    }
}

impl Brain {
    /// Do `act`, which `due` calls for, unless it was refused lately.
    pub(crate) fn attempt(&mut self, due: Todo, act: impl FnOnce(&mut Brain) -> Acted) {
        if self.held.has(&due) {
            return;
        }
        let (why, panicked) = match panic::catch_unwind(AssertUnwindSafe(|| act(self))) {
            Ok(Ok(())) => return,
            Ok(Err(refused)) => (
                format!("could not record what came of it ({refused})"),
                None,
            ),
            Err(panicked) => ("broke on it".to_owned(), Some(panicked)),
        };
        // Refused too, it is logged, and the hold is what keeps it from
        // going round.
        let _ = self.give_up(&due, &why);
        self.held.hold(due);
        if let Some(panicked) = panicked {
            panic::resume_unwind(panicked);
        }
    }

    fn give_up(&mut self, due: &Todo, why: &str) -> Acted {
        match *due {
            Todo::Dispatch(call)
            | Todo::Unroutable(call)
            | Todo::Settle(call)
            | Todo::Interrupt(call) => {
                let said = format!(
                    "The harness {why}, a bug in it, so whether this call ran is not known. Don't make the same call again."
                );
                self.fail_call(call, &said)
            }
            Todo::Lost(request) => {
                let ending = Ending::Failed {
                    status: None,
                    message: format!("the harness {why}, a bug in it"),
                    retry: None,
                    unreadable: false,
                };
                self.fact(Fact::ModelCall(
                    request,
                    ModelCallEvent::Ended {
                        ending,
                        usage: None,
                        quota: None,
                    },
                ))?;
                let of = self.state().model_call(request).map(|m| m.call.task);
                of.map_or(Ok(()), |task| self.give_up_turn(task, why))
            }
            Todo::Root(task)
            | Todo::Unmade(task, _)
            | Todo::Send(task)
            | Todo::Tidy(task)
            | Todo::Linger(task) => self.give_up_turn(task, why),
            Todo::Connect(_)
            | Todo::Cut(_)
            | Todo::Abandon(_)
            | Todo::Expire(_)
            | Todo::SignIn
            | Todo::Background(..)
            | Todo::Look(_) => Ok(()),
        }
    }

    /// End the turn `id` is in. A chat goes on being one, with everything
    /// under it: it waits for Max, or, where something else unread would
    /// move it on at once, is paused until he resumes it.
    fn give_up_turn(&mut self, id: TaskId, why: &str) -> Acted {
        let state = self.state();
        let chat = (state.task(id))
            .filter(|t| t.mode == Mode::UserFacing && t.live().is_some() && !t.ends());
        let Some(task) = chat else {
            return self.fail_task(id, format!("the harness {why}, a bug in it"));
        };
        let turn = (state.model_calls())
            .filter(|(_, m)| m.call.task == id)
            .max_by_key(|(_, m)| m.sent.seq)
            .map(|(turn, _)| turn);
        let moved_on = task.pending.iter().any(Input::wakes);
        if let Some(turn) = turn.filter(|_| !moved_on)
            && (self.say_task(id, TaskEvent::Drain(Drain::ToMax { turn }))).is_ok()
        {
            return Ok(());
        }
        self.say_task(id, TaskEvent::Pause(Pause::Now))
    }

    pub(crate) fn say_task(&mut self, id: TaskId, event: TaskEvent) -> Acted {
        self.fact(Fact::Task(id, event))
    }
}
