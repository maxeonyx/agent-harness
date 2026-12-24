//! What the brain does when an act of its own fails.
//!
//! Each act is attempted for one [`Todo`]. If the state refuses what it
//! says, or it panics, the smallest thing it concerned is given up, in the
//! record, so that neither this brain nor the next meets it again: the
//! call, or the request, or else the task's turn. A chat then waits for Max;
//! any other task fails whole, which its owner hears. Where even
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
use harness_core::task::{Stuck, TaskEvent};

use crate::brain::{Brain, now};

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
            Ok(Err(refused)) => (refused.to_string(), None),
            Err(panicked) => ("it crashed".to_owned(), Some(panicked)),
        };
        // Refused too, it is logged.
        let _ = self.give_up(&due, &why);
        // Still due, only the hold keeps it from going round.
        if self.state().todo(now()).contains(&due) {
            self.held.hold(due);
        }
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
                    "The harness hit a bug of its own here ({why}), so whether this call ran is not known. Don't make the same call again."
                );
                self.fail_call(call, &said)
            }
            Todo::Lost(request) => {
                let ending = Ending::Failed {
                    status: None,
                    message: format!("the harness hit a bug of its own ({why})"),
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

    /// End the turn `id` is in, for a bug in the harness.
    fn give_up_turn(&mut self, id: TaskId, why: &str) -> Acted {
        let stuck = Stuck {
            why: "the harness hit a bug of its own and could not carry on".into(),
            said: Some(why.to_owned()),
            way: "Write anything to try again.".into(),
        };
        self.give_up_task(id, stuck)
    }

    pub(crate) fn say_task(&mut self, id: TaskId, event: TaskEvent) -> Acted {
        self.fact(Fact::Task(id, event))
    }
}
