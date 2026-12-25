//! What each task waits on, and so what the brain owes it now.
//!
//! [`State::waiting_on`] says what a task waits on, and [`State::todo`]
//! everything the brain should do: for a task, by reading the first, so what
//! Max is shown and what the brain does cannot disagree. Both are derived
//! afresh from the folded state, and nothing here changes it.

use std::collections::{BTreeMap, BTreeSet};

use super::*;

/// Whether the directory a task's next root is for is there.
enum Directory<'a> {
    Ready,
    /// Not made yet, with why it could not be on an earlier connection.
    Awaited(Option<&'a str>),
    /// It cannot be made, for this reason.
    Unmade(&'a str),
}

impl State {
    /// Whether Max has paused the task: the newest of what he said about
    /// pausing it or any of its ancestors, with the task he said it on.
    /// `None` when nothing pauses it.
    pub fn pause(&self, task: TaskId) -> Option<(Pause, TaskId)> {
        let mut newest: Option<(Paused, TaskId)> = None;
        let mut next = Some(task);
        while let Some(id) = next {
            if let Some(said) = self.tasks.get(&id).and_then(|t| t.pause)
                && newest.is_none_or(|(n, _)| said.at > n.at)
            {
                newest = Some((said, id));
            }
            next = self.owner(id);
        }
        newest
            .filter(|(said, _)| said.pause != Pause::Off)
            .map(|(said, id)| (said.pause, id))
    }

    /// Whether nothing new of the task's own may start now, because Max
    /// paused it: no request, and no dispatch of its calls. An abandoned
    /// task's tidy-up turn runs paused or not.
    fn gated(&self, task: &Task) -> bool {
        self.pause(task.id).is_some() && !matches!(task.drain(), Some(Draining::Abandoning(_)))
    }

    /// Where a live task is in its loop, to whoever acts on it or shows it:
    /// the phase its records left it in, except that one ready with nothing
    /// to say is waiting. Max taking his words back leaves it so, its last
    /// turn over and nothing new since.
    fn phase<'a>(&self, task: &'a Task) -> Option<&'a Phase> {
        let phase = task.phase()?;
        if *phase != Phase::Ready || task.drain().is_some() || task.wakes() || task.news(self) {
            return Some(phase);
        }
        // A request is owed for a mandate not sent yet, and after a move.
        let context = task.context()?;
        if context.head == context.start || context.moved.is_some() {
            return Some(phase);
        }
        Some(match self.interrupted(context.head) {
            Some(Draining::Stopping) => &Phase::Stopped,
            _ if !self.finished_turn(context.head) => phase,
            _ if task.mode == Mode::UserFacing && !task.closes() => &Phase::AwaitingMax,
            // Its next turn is what finishes it, once nothing it started runs.
            _ if task.closes() && task.background.is_empty() => phase,
            _ => &Phase::Listening,
        })
    }

    /// The limbs a task needs now: those hosting its tool sets, and its
    /// working directory's. A new root is made from these.
    fn hosts(&self, task: &Task) -> BTreeSet<LimbId> {
        let mut limbs: BTreeSet<LimbId> = self.sets_of(task).into_iter().map(|(_, l)| l).collect();
        limbs.extend(self.workdir(task).map(|w| w.limb));
        limbs
    }

    /// The directory the task's next new root is for: the one it moves to,
    /// or else its own.
    pub(super) fn destination(&self, task: &Task) -> Option<Workdir> {
        task.moving.clone().or_else(|| self.workdir(task))
    }

    /// Whether calls written with what starts or moves the task still run,
    /// so its directory may not be there yet, or not as it will be. A fresh
    /// agent, and a resumed one, takes its turn among its parent's calls as
    /// another call to the machine would: it starts once those written before
    /// its spawn on its limb have ended, but for any that only runs in the
    /// background. A fork starts beside them. A task moves once its round is
    /// over.
    pub fn preceded(&self, task: &Task) -> bool {
        match (&task.life, task.scope) {
            (life, Scope::Spawn(spawn)) if *life == Life::Starting || self.resuming(task) => {
                let limb = self.workdir(task).map(|w| w.limb);
                limb.is_some()
                    && (self.earlier(self.agent_call(spawn)))
                        .any(|(id, c)| c.settled.is_none() && c.limb == limb && !self.held(id))
            }
            (Life::Live(_), _) => {
                task.moving.is_some() && matches!(task.phase(), Some(Phase::Acting(_)))
            }
            _ => false,
        }
    }

    /// Whether the task resumes another and has done nothing yet: it is
    /// ready, still where that one ended.
    fn resuming(&self, task: &Task) -> bool {
        let Origin::Resume { from } = task.origin else {
            return false;
        };
        let ended = (self.tasks.get(&from))
            .and_then(|t| t.context())
            .map(|c| c.head);
        matches!(task.phase(), Some(Phase::Ready))
            && ended.is_some()
            && task.context().map(|c| c.head) == ended
    }

    /// Whether the directory the task's next new root is for is there, as
    /// its limb's current connection found it; `None` for one that works in
    /// none.
    fn directory(&self, task: &Task) -> Option<Directory<'_>> {
        let workdir = self.destination(task)?;
        let Some((_, since)) = self
            .connected(workdir.limb)
            .filter(|_| !self.preceded(task))
        else {
            return Some(Directory::Awaited(None));
        };
        let found = self.prepared(workdir.limb, &workdir.dir);
        Some(match found.map(|f| (&f.prepared, f.at.seq >= since.seq)) {
            Some((Prepared::Ready { .. }, true)) => Directory::Ready,
            Some((Prepared::Failed { why }, true)) => Directory::Unmade(why),
            Some((Prepared::Failed { why }, false)) => Directory::Awaited(Some(why)),
            Some((Prepared::Ready { .. }, false)) | None => Directory::Awaited(None),
        })
    }

    /// The limbs a task waits on before a new root, each with why its last
    /// process failed or its directory could not be made: each hosting its
    /// tool sets that is not [reached](State::reached), and that of the
    /// directory the root is for until it is ready ([`State::directory`]).
    fn unready(&self, task: &Task) -> Vec<(LimbId, Option<String>)> {
        let workdir = self.destination(task).map(|w| w.limb);
        let mut waits = Vec::new();
        for limb in self.hosts(task) {
            let why = if !self.reached(limb) {
                self.failed(limb)
            } else if workdir != Some(limb) {
                continue;
            } else {
                match self.directory(task) {
                    None | Some(Directory::Ready) => continue,
                    Some(Directory::Unmade(why)) => Some(why),
                    Some(Directory::Awaited(why)) => why,
                }
            };
            waits.push((limb, why.map(str::to_owned)));
        }
        waits
    }

    /// Whether a ready task waits for its directory: one that is moving, for
    /// the one it moves to, and one resumed, for the calls written before it
    /// ([`State::preceded`]). One that cannot be made does not hold it: it
    /// stays where it is, and is told why. Nor does any hold a task that is
    /// ending, which moves no more.
    fn arriving(&self, task: &Task) -> bool {
        (task.moving.is_some() || self.preceded(task))
            && !task.ends()
            && !matches!(self.directory(task), Some(Directory::Unmade(_)))
            && !self.unready(task).is_empty()
    }

    /// Whether the brain can use a limb now: the brain itself, or a limb on
    /// a machine connected to it that has described itself on that
    /// connection.
    fn reached(&self, limb: LimbId) -> bool {
        match self.runs(limb) {
            Some(Runs::Brain) => true,
            Some(Runs::Process) => match (self.connected(limb), self.described.get(&limb)) {
                (Some((_, since)), Some(described)) => described.at.seq >= since.seq,
                _ => false,
            },
            Some(Runs::Nothing) | None => false,
        }
    }

    /// Whether words wait for the task's next request: Max's, a turn one of
    /// his acts asks for, or an agent's message. Each waits its grace for
    /// the round to end by itself, Max's [`HEARD_AFTER`] and a message
    /// [`TOLD_AFTER`]: given `now`, the shortest grace of those that have
    /// waited it, and otherwise of any.
    pub(super) fn spoken_to(&self, task: &Task, now: Option<Timestamp>) -> Option<u64> {
        (task.pending.iter())
            .filter_map(|p| match p {
                Input::Delivery(d) => self.deliveries.get(d),
                _ => None,
            })
            .filter_map(|d| match (&d.by, &d.delivery.content) {
                (Author::Max, _) => Some((d, HEARD_AFTER)),
                (_, Content::Message(_)) => Some((d, TOLD_AFTER)),
                _ => None,
            })
            .filter(|(d, grace)| {
                now.is_none_or(|now| now >= crate::cancel::deadline(d.at.at, *grace))
            })
            .map(|(_, grace)| grace)
            .min()
    }

    /// The members of the spawn `call` that wait to hear from its task: each
    /// in a `wait` naming nothing, not even a time. A wait on them, or a round
    /// on the spawn, would close a circle, so it ends at once instead.
    pub fn listening(&self, call: CallId) -> Vec<&Task> {
        let waits_for_words = |t: &&Task| match t.phase() {
            Some(Phase::Acting(step)) => step.outstanding.iter().any(|c| {
                (self.calls.get(c))
                    .and_then(|r| r.waits.as_ref())
                    .is_some_and(|w| w.on.is_empty() && !w.timed)
            }),
            _ => false,
        };
        self.members(Scope::Spawn(call))
            .filter(waits_for_words)
            .collect()
    }

    /// The agents started by the spawns of `call`'s response that wait to hear
    /// from its task ([`State::listening`]). A round on any of those spawns
    /// would keep them waiting until the last of its agents is done.
    pub fn unheard(&self, call: CallId) -> Vec<&Task> {
        (self.open.made_in.get(&call))
            .and_then(|m| self.model_calls.get(m))
            .into_iter()
            .flat_map(|response| &response.calls)
            .flat_map(|c| self.listening(*c))
            .collect()
    }

    /// The calls of the task's round the brain moves to the background now
    /// ([`Todo::Background`]): its held calls ([`State::held`]), and all its
    /// spawns once one of their agents waits to hear from it
    /// ([`State::unheard`]), at once; each that has had the words' grace since
    /// it was made, once words have waited as long for the round to end by
    /// itself ([`State::spoken_to`]), so a quick call made after they came (a
    /// last response's report among them) ends in its own time; while Max
    /// interrupts it, its spawns, whose scopes his interrupt never stops.
    /// Never a fresh context's attachments, and never a wait, which words
    /// settle instead ([`Todo::Settle`]).
    fn backgrounds(&self, task: &Task, now: Timestamp) -> Vec<CallId> {
        let Some(Phase::Acting(step)) = task.phase() else {
            return Vec::new();
        };
        if step.response.is_none() {
            return Vec::new();
        }
        let spawned = |c: CallId| self.open.scopes.contains_key(&Scope::Spawn(c));
        let unheard = (step.outstanding.first()).is_some_and(|c| !self.unheard(*c).is_empty());
        let now_due = |c: CallId| self.held(c) || unheard && spawned(c);
        match task.drain() {
            None => {
                let grace = self.spoken_to(task, Some(now));
                (step.outstanding.iter())
                    .filter(|c| {
                        now_due(**c)
                            || grace.is_some_and(|grace| {
                                self.calls.get(*c).is_none_or(|r| {
                                    r.waits.is_none()
                                        && now >= crate::cancel::deadline(r.made.at, grace)
                                })
                            })
                    })
                    .copied()
                    .collect()
            }
            Some(Draining::ToMax | Draining::Stopping) => (step.outstanding.iter())
                .filter(|c| spawned(**c) || self.held(**c))
                .copied()
                .collect(),
            // Every call of the round at once, but a wait, which his words
            // settle instead.
            Some(Draining::Interrupting) => (step.outstanding.iter())
                .filter(|c| self.calls.get(*c).is_none_or(|r| r.waits.is_none()))
                .copied()
                .collect(),
            Some(_) => Vec::new(),
        }
    }

    /// Whether a call waits undispatched because Max paused the task whose
    /// work it is. His own calls are never withheld.
    fn withheld(&self, call: CallId) -> bool {
        (self.call_owner(call))
            .and_then(|t| self.tasks.get(&t))
            .is_some_and(|t| self.gated(t))
    }

    /// A tool use is acted on only once its response is complete and its
    /// task is acting on it.
    pub(super) fn acting_on(&self, id: CallId, call: &Call) -> bool {
        match call.caller {
            // Its round's, or moved out of it to the background.
            Caller::Agent { task, .. } => self.tasks.get(&task).is_some_and(|t| {
                t.background.contains(&id)
                    || matches!(t.phase(), Some(Phase::Acting(step)) if step.outstanding.contains(&id))
            }),
            _ => true,
        }
    }

    /// Whether the brain owes `id` its dispatch now: its limb can take it
    /// and its task is acting on it. Between a response's end and its calls
    /// reaching their limbs, the task waits on the brain.
    fn owes_dispatch(&self, id: CallId, record: &CallRecord) -> bool {
        let Some(limb) = record.limb else {
            return false;
        };
        let due = match self.runs(limb) {
            None | Some(Runs::Nothing) => false,
            // It only reads, so one an earlier brain was running is run again.
            Some(Runs::Brain) if self.reruns(record) => record
                .dispatched
                .is_none_or(|d| (self.launch.as_ref()).is_some_and(|(l, _)| d.last.seq < l.seq)),
            Some(Runs::Brain) => record.dispatched.is_none(),
            Some(Runs::Process) => self.connected(limb).is_some() && record.dispatched.is_none(),
        };
        due && self.acting_on(id, &record.call) && !self.withheld(id) && !self.behind(id, record)
    }

    /// Whether a call waits for an earlier one of its response: a [`RUN`] or
    /// a [`PRESENT`] for every one before it, any call for a [`RUN`] before
    /// it, since a program may do anything the calls around it do, and any
    /// for a wait before it ([`CallRecord::waits`]), since what is written
    /// after a wait is for once it is over. A wait for words alone, once
    /// sent, holds nothing up: what follows it may be all that would ever
    /// end it. A [`WAIT`] itself waits for each before it to have been sent,
    /// since it may name work they start. One moved to the background holds
    /// up only those moved there with it, so their order stands when Max's
    /// words move a round out.
    fn behind(&self, id: CallId, record: &CallRecord) -> bool {
        let whole = [RUN, PRESENT].contains(&record.call.tool.as_str());
        (self.earlier(id))
            .filter(|(_, c)| {
                let waits = (c.waits.as_ref()).is_some_and(|w| w.timed || !w.on.is_empty());
                let waiting = record.call.tool == WAIT || c.call.tool == WAIT;
                let unsent = waiting && c.dispatched.is_none();
                whole || waits || unsent || c.call.tool == RUN
            })
            .any(|(_, c)| {
                c.settled.is_none()
                    && (c.backgrounded.is_none() || c.moved_at() == record.moved_at())
            })
    }

    /// The calls written before `id` in its response, in order.
    pub fn earlier(&self, id: CallId) -> impl Iterator<Item = (CallId, &CallRecord)> {
        (self.open.made_in.get(&id))
            .and_then(|m| self.model_calls.get(m))
            .into_iter()
            .flat_map(|response| &response.calls)
            .take_while(move |c| **c != id)
            .filter_map(|c| Some((*c, self.calls.get(c)?)))
    }

    /// Whether a run's program has calls that have not settled.
    pub(super) fn calling(&self, record: &CallRecord) -> bool {
        record.calls.iter().any(|c| self.open.calls.contains(c))
    }

    /// The run whose program made `call`, if one did.
    pub(super) fn run_of(&self, call: CallId) -> Option<CallId> {
        match self.calls.get(&call)?.call.caller {
            Caller::Program { run, .. } => Some(run),
            _ => None,
        }
    }

    /// Whether the brain owes any of a round's calls its dispatch.
    fn dispatching(&self, step: &Step) -> bool {
        step.outstanding
            .iter()
            .any(|id| (self.call(*id)).is_some_and(|record| self.owes_dispatch(*id, record)))
    }

    /// Whether none of a round's outstanding calls has started: none is
    /// dispatched or has a scope of tasks. A paused task's round rests in the
    /// brain like this until he resumes it.
    fn unsent(&self, step: &Step) -> bool {
        step.outstanding.iter().all(|id| {
            self.call(*id).is_none_or(|r| r.dispatched.is_none())
                && !self.open.scopes.contains_key(&Scope::Spawn(*id))
        })
    }

    /// What a task is waiting on.
    pub fn waiting_on(&self, task: TaskId) -> Option<Waiting> {
        self.waiting(self.tasks.get(&task)?)
    }

    /// What a task is waiting on: what Max is shown, and what the brain
    /// owes it is read off the same ([`State::todo`]).
    fn waiting(&self, t: &Task) -> Option<Waiting> {
        let since = t.since;
        let phase = match &t.life {
            Life::Starting => {
                return Some(Waiting::Starting {
                    limbs: self.unready(t),
                    since,
                });
            }
            Life::Done { .. } => return Some(Waiting::Done { since }),
            Life::Live(_) => self.phase(t)?,
        };
        Some(match phase {
            Phase::Ready if self.gated(t) => Waiting::Paused { since },
            Phase::Ready if self.arriving(t) => Waiting::Starting {
                limbs: self.unready(t),
                since,
            },
            Phase::Ready => Waiting::Ready { since },
            Phase::Thinking(call) => {
                let sent = self.model_calls.get(call)?;
                Waiting::Model {
                    call: *call,
                    since: sent.sent.at,
                    streaming: sent.first_byte.is_some(),
                }
            }
            Phase::Acting(step) if self.gated(t) && self.unsent(step) => Waiting::Paused { since },
            Phase::Acting(step) if self.dispatching(step) => Waiting::Brain { since },
            Phase::Acting(step) => Waiting::Calls {
                calls: step.outstanding.clone(),
                since,
            },
            Phase::AwaitingMax => Waiting::Max {
                background: t.background.clone(),
                since: t.owed_since().unwrap_or(since),
            },
            Phase::Listening => Waiting::Listening {
                background: t.background.clone(),
                since,
            },
            Phase::Stopped => Waiting::Stopped { since },
        })
    }

    /// Max's queue, oldest first: every live task facing him, whose move is
    /// his.
    pub fn queue(&self) -> Vec<Queued> {
        let mut queued: Vec<Queued> = self
            .live()
            .filter_map(|t| {
                let facing = matches!(self.phase(t), Some(Phase::AwaitingMax | Phase::Stopped));
                Some(Queued {
                    task: t.id,
                    since: t.owed_since().or(facing.then_some(t.since))?,
                })
            })
            .collect();
        queued.sort_by_key(|q| q.since);
        queued
    }

    /// Everything the brain should do now.
    ///
    /// Restart is not a mode: it is read off the brain's positions. A request
    /// sent before the current [`Launched`] with no end was lost. A call to
    /// a limb on a machine is due once its limb is connected and it has not been
    /// dispatched, so a restart of the brain, of the limb, or of the network
    /// between them resends none: the limb is shipped its whole view again,
    /// and answers each row from its own record.
    pub fn todo(&self, now: Timestamp) -> Vec<Todo> {
        let launch = self.launch.as_ref().map(|(mark, _)| mark.seq);
        let lost = |sent: &ModelCallRecord| {
            sent.ended.is_none() && launch.is_some_and(|l| sent.sent.seq < l)
        };
        let mut todo: Vec<Todo> = self
            .open
            .model_calls
            .iter()
            .filter(|id| self.model_calls.get(*id).is_some_and(lost))
            .map(|id| Todo::Lost(*id))
            .collect();
        if self.signed_out.is_some() {
            todo.push(Todo::SignIn);
        }
        let mut readers: BTreeMap<CallId, Vec<&Task>> = BTreeMap::new();
        let mut needed: BTreeSet<LimbId> = BTreeSet::new();
        let mut starting = Vec::new();
        for task in self.live() {
            for call in task.awaited() {
                readers.entry(call).or_default().push(task);
            }
            needed.extend(self.hosts(task));
            let lingering = task.closes()
                && !task.background.is_empty()
                && !self.open.lingered.contains(&task.id);
            match (self.waiting(task), task.drain()) {
                (Some(Waiting::Starting { limbs, .. }), _) if limbs.is_empty() => {
                    starting.push(Todo::Root(task.id));
                }
                (Some(Waiting::Starting { .. }), _) if task.scope != Scope::Max => {
                    if let Some(Directory::Unmade(why)) = self.directory(task) {
                        starting.push(Todo::Unmade(task.id, why.to_owned()));
                    }
                }
                (Some(Waiting::Listening { .. }), None) if lingering => {
                    todo.push(Todo::Linger(task.id));
                }
                (Some(Waiting::Ready { .. }), None) if self.hold(now).is_none() => {
                    todo.push(Todo::Send(task.id));
                }
                // The tidy-up turn: asked for once, then sent, paused or not.
                (Some(Waiting::Ready { .. }), Some(Draining::Abandoning(s))) if !s.hard => {
                    if !s.told {
                        todo.push(Todo::Tidy(task.id));
                    } else if self.hold(now).is_none() {
                        todo.push(Todo::Send(task.id));
                    }
                }
                // Every request but a tidy-up turn's.
                (Some(Waiting::Model { call, .. }), Some(drain))
                    if !self.model_calls.get(&call).is_some_and(lost)
                        && !matches!(drain, Draining::Abandoning(s) if s.tidying && !s.hard) =>
                {
                    todo.push(Todo::Cut(call));
                }
                _ => {}
            }
            let backgrounds = self.backgrounds(task, now);
            if !backgrounds.is_empty() {
                todo.push(Todo::Background(task.id, backgrounds));
            }
            if let Some(Draining::Abandoning(s)) = task.drain()
                && !s.hard
                && now >= s.deadline
            {
                todo.push(Todo::Expire(task.id));
            }
        }
        // In the order they were made, so a limb is sent one response's
        // calls in the order the model wrote them.
        let mut open: Vec<(&CallId, &CallRecord)> = (self.open.calls.iter())
            .filter_map(|id| self.calls.get(id).map(|record| (id, record)))
            .collect();
        open.sort_by_key(|(_, record)| record.made.seq);
        for (id, record) in open {
            if let Some(wait) = &record.waits {
                if self.wait_due(*id, wait) {
                    todo.push(Todo::Settle(*id));
                }
                continue;
            }
            let readers =
                (readers.get(&self.run_of(*id).unwrap_or(*id))).map_or(&[][..], Vec::as_slice);
            if self.open.scopes.contains_key(&Scope::Spawn(*id)) {
                let owner = self
                    .call_owner(*id)
                    .and_then(|o| self.tasks.get(&o))
                    .and_then(Task::drain);
                let live: Vec<&Task> = self
                    .members(Scope::Spawn(*id))
                    .filter(|m| !m.is_done())
                    .collect();
                if live.is_empty() {
                    todo.push(Todo::Settle(*id));
                } else if self.stopped_for(*id, readers) {
                    let due = |m: &&&Task| match (m.drain(), owner) {
                        (Some(Draining::Abandoning(m)), Some(Draining::Abandoning(o))) => {
                            !m.hard && m.deadline > o.deadline
                        }
                        (drain, _) => !ends(drain),
                    };
                    todo.extend(live.iter().filter(due).map(|m| Todo::Abandon(m.id)));
                }
                continue;
            }
            let Some((limb, runs)) = record.limb.and_then(|l| Some((l, self.runs(l)?))) else {
                todo.push(Todo::Unroutable(*id));
                continue;
            };
            needed.insert(limb);
            let connection = self.connected(limb).map(|(_, mark)| mark.seq);
            if self.stopped_for(*id, readers) {
                let due = match (&record.dispatched, runs) {
                    (None, _) => true,
                    // A program is gone once its calls are.
                    (Some(_), Runs::Brain) if record.routes.is_some() => !self.calling(record),
                    (Some(_), Runs::Process) => record.stopping.is_none_or(|s| {
                        needed_by(readers).is_some_and(|by| s.deadline > by.max(s.asked.at))
                            || connection.is_none() && now >= s.deadline
                    }),
                    (Some(_), _) => false,
                };
                if due {
                    todo.push(Todo::Interrupt(*id));
                }
                continue;
            }
            if self.owes_dispatch(*id, record) {
                todo.push(Todo::Dispatch(*id));
            }
        }
        needed.extend(self.reading_limbs());
        let connect = needed
            .into_iter()
            .filter(|l| self.runs(*l) == Some(Runs::Process) && self.connected(*l).is_none());
        todo.extend(connect.map(Todo::Connect));
        todo.extend(starting);
        todo.extend(self.looks_due().into_iter().map(Todo::Look));
        // A brain shutting down starts nothing, and cuts what it has not
        // been able to finish by its deadline.
        if let Some(deadline) = self.shutdown {
            todo.retain(|t| {
                !matches!(
                    t,
                    Todo::Send(_) | Todo::Dispatch(_) | Todo::Root(_) | Todo::Connect(_)
                )
            });
            if now >= deadline {
                for task in self.live() {
                    if let Some(Phase::Thinking(call)) = task.phase()
                        && !self.model_calls.get(call).is_some_and(lost)
                        && !todo.contains(&Todo::Cut(*call))
                    {
                        todo.push(Todo::Cut(*call));
                    }
                }
            }
        }
        todo
    }

    /// By when every task reading the call needs it gone: the latest of
    /// their stops' deadlines, or `None` where one has none (an interrupt, a
    /// failure), when the brain's grace applies.
    pub fn stop_by(&self, call: CallId) -> Option<Timestamp> {
        needed_by(&self.readers(call))
    }

    /// The live tasks reading a call ([`Task::awaited`]), or, for a
    /// program's, its run.
    fn readers(&self, call: CallId) -> Vec<&Task> {
        let call = self.run_of(call).unwrap_or(call);
        self.live().filter(|t| t.awaits(call)).collect()
    }

    /// Whether a call is stopped: nothing of it starts any more, and what
    /// runs of it, a spawn's members included, is to end. Its owner said so
    /// ([`CallEvent::Abandon`]), or every live task reading it is stopping
    /// in a way that stops it. The one answer to this question.
    pub fn stopped(&self, call: CallId) -> bool {
        self.stopped_for(call, &self.readers(call))
    }

    /// [`State::stopped`], of a call whose readers are at hand.
    ///
    /// Max's stop and his interrupt end the round, not background work, and
    /// his stop moves a round's spawn to the background
    /// ([`Todo::Background`]) rather than end it. Abandoning a task ends
    /// both, but for the calls of its tidy-up turn, until its deadline.
    /// Max's own calls are never stopped for an agent.
    fn stopped_for(&self, id: CallId, readers: &[&Task]) -> bool {
        let Some(record) = self.calls.get(&id) else {
            return false;
        };
        if record.abandoned {
            return true;
        }
        if let Caller::Program { run, .. } = record.call.caller {
            return self.stopped_for(run, readers);
        }
        if record.call.caller.owner() == Owner::Max || readers.is_empty() {
            return false;
        }
        readers.iter().all(|t| match t.drain() {
            None | Some(Draining::Interrupting) => false,
            Some(Draining::ToMax | Draining::Stopping) => {
                matches!(t.phase(), Some(Phase::Acting(step)) if step.outstanding.contains(&id))
                    && !self.open.scopes.contains_key(&Scope::Spawn(id))
            }
            Some(Draining::Abandoning(s)) => !s.tidying || s.hard,
            Some(Draining::Failing(_)) => true,
        })
    }
}

fn needed_by(readers: &[&Task]) -> Option<Timestamp> {
    let deadlines = readers.iter().map(|t| match t.drain() {
        Some(Draining::Abandoning(s)) => Some(s.deadline),
        _ => None,
    });
    deadlines.collect::<Option<Vec<_>>>()?.into_iter().max()
}
