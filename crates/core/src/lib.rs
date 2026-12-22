//! The agent harness's core model: the identities the harness is made of,
//! the facts about them, and the folds that say what is true now, as one
//! schema ([`schema::Harness`]) on the data flow substrate
//! (`harness-substrate`).
//!
//! Everything else (the brain's loop, limbs, faces) is
//! written in terms of these types. Each concept exists once here; a second
//! mechanism for one of them is a sign the model is wrong.
//!
//! The brain, every limb process and every browser tab is a replica
//! ([`id::ReplicaId`]) with records of its own. A limb or a face ships its
//! records to the brain; the brain, the one decider, includes each into its
//! own timeline, folds it into [`state::State`] or records in band why not,
//! and ships each follower a view derived from that state
//! ([`state::State::limb_rows`] for a limb). There is no protocol beside
//! this: no run or stop message, no reply, no refusal on a wire.
//!
//! # Identities
//!
//! | Identity | Type | Its facts | What is true now |
//! |---|---|---|---|
//! | A replica: the brain, a limb's instance, a face | [`id::ReplicaId`] | its own records ([`schema::Record`]); the brain includes the others' | the brain's [`state::State`], a persistent value any reader can hold; a follower's view of it |
//! | A build of the harness | [`build::BuildId`] per executable, made from a [`build::Source`], folding records as its [`build::FoldId`] says; a version of the brain is the span a [`build::Launched`] opens | [`fact::Fact::Launched`], [`fact::Fact::Shutdown`] | [`state::State::launch`], [`state::State::shutdown`], [`state::State::superseded`] |
//! | A value | [`id::ValueId`] | none: immutable [`value::Bytes`], arriving in the [`fact::Batch`] that first names them | itself |
//! | Max's words | a value he said, and each saying of it, `(at, words)` | the delivery, mandate or settlement that carried them; [`words::Said`] for every send in another tool, with whose its store says it is; [`words::Attributed`], his word on whose a session's sends are; [`words::Fix`], [`words::Redacted`] | [`state::State::sayings`] (every `(at, words)` of his with its places, whose judged as [`words`] says), [`state::State::recorded`] (every send, his or held out), [`state::State::said`], [`state::State::heard`] |
//! | A context | [`context::Entry`], named by [`context::EntryId`] | none: carried inside the fact that first sends or receives it, or the [`task::Compaction`] that appends it | [`state::State::context`], [`state::State::checkpoint`], [`state::State::compacted`] |
//! | A task | [`task::Task`] | [`task::TaskEvent`], and the facts below that concern it | [`task::Task`]: its [`task::Life`], folded by the brain's fold ([`schema::Harness`]) |
//! | A request | [`model_call::ModelCall`] | [`model_call::ModelCallEvent`] | [`state::ModelCallRecord`] |
//! | A call | [`call::Call`] | [`call::CallEvent`] | [`state::CallRecord`] |
//! | Max's message | [`id::DeliveryId`]: a [`draft::Draft`], then the [`delivery::Delivery`] it becomes | [`draft::DraftEvent`], from any of his faces | [`state::State::draft`], [`state::State::fate`], the task's pending inputs |
//! | A role | [`role::Role`], unique by name | each new version | [`state::State::role`], [`state::State::sets_of`] |
//! | A limb: the brain, or a process on a machine as one user | [`limb::Limb`], unique by name, one per brain and [`limb::Host`]; one from before limbs were per machine, [`legacy::Limb`] | each new version, never on another host; [`fact::Fact::Described`]; [`limb::Reach`], which names the replica speaking for it and its build | [`state::State::limb`], [`state::State::brain`], [`state::State::resolve`], [`state::State::described`], [`state::State::connected`], [`state::State::limb_rows`] |
//! | A working directory | [`limb::Workdir`]: a limb and a directory, given with a task and moved by a compaction onto a fresh root | [`fact::Fact::Workdir`], what its limb found making it ready | [`state::State::workdir`], [`state::State::prepared`] |
//! | A thing outside the harness | [`outside::Thing`] of an [`outside::Source`] | [`outside::Reading`] on change, [`outside::Sweep`] per pass, [`outside::Blind`] for what nothing reads, [`outside::Tail`] | [`state::State::known`] (its [`outside::Known`], with `as_of` and [`outside::Stale`]), [`state::State::unseen`], [`state::State::blind`], the one limb granted its source ([`state::State::writer`]), what that limb watches (outside things in [`limb::LimbRow::Watch`]), [`state::State::wakes`]; [`outside::Mismatch`] still to fold |
//! | A person other than Max | [`outside::Handle`] per source; [`outside::Person`] across them | [`outside::Person`], stated as knowledge | [`state::State::who`], [`state::State::person`], [`state::State::shared_handles`] |
//! | A resource | [`resource::ResourceKey`] | [`resource::Change`] | [`state::State::resource`], [`state::State::stale`] |
//! | Max's attention | [`attention::Focus`]: what each face shows him, stated on its link and never stored; [`attention::Queued`], a task waiting on him; which finished tasks were on his screen ([`fact::Fact::Shown`], the earliest since each last finished); [`attention::Folds`], the finished work folded away from his faces | a face stating a new `Focus`; for the queue, the facts that make a task owe him a word; a face saying `Shown`; for folds, those and the clock | the queue: [`state::State::queue`]; shown: [`state::State::shown`]; folds: [`attention::Folds::of`] at an instant, which the face derives with its rows and wakes for at [`attention::Folds::next`] |
//! | Max's faces | [`fact::Fact::Face`] | the brain accepting each replica | [`state::State::is_face`]; what each showed him is [`fact::Fact::Seen`] |
//!
//! A scope is not an identity: it is the spawn call that owns it
//! ([`task::Scope`]). Max's queue, the throbber, who reads a call, what each
//! context is stale on, and the brain's to-do list are views, never stored.
//!
//! There is one store of bytes and one vocabulary. Every byte a fact names
//! (a system prompt, a tool result, a response, Max's pasted image) is a
//! value; entries, calls and settlements are small structure that names
//! values. A limb states the same facts as anyone, in records of its own
//! replica, its description included, so nothing translates between a
//! protocol and the model, and the fold checks a limb's facts as it checks
//! anyone's. Who stated a fact is derived from the replica its record came
//! from ([`fact::Author`]), and what it creates is named by the fact
//! itself ([`id::EventId`]), so neither can be forged.
//!
//! # How the vision falls out
//!
//! - **Contexts.** A task's head moves through one immutable Merkle tree of
//!   wire messages, held by the fold. A fork starts on its parent's
//!   response; fresh siblings with the same brief and attachments append the
//!   same entries, so a shared seed is one cache prefix with no bookkeeping;
//!   a compaction moves the head back to the task's latest checkpoint, or to
//!   a new root, and appends what it carries forward, so the agent moves
//!   between phases of its work without losing itself and nothing is
//!   deleted; a resume starts on a finished task's last entry; Max moving it
//!   back puts it at an entry it has been at and restores what the context
//!   embodied there. A request's head is computed from its base
//!   and its messages, so it cannot claim a context its task does not have.
//!   Nothing is re-rendered, so nothing drifts when the harness changes its
//!   own code, and the entry id is the cache key.
//! - **Structured concurrency.** Spawn is a call. A parent waiting on
//!   children is acting on one outstanding call; the scope closes when the
//!   call settles, which it can only do once every member is done;
//!   background work is a call its owner watches and cannot finish while it
//!   runs, and a call of a round, a spawn included, becomes background work
//!   when Max's words or his interrupt reach the waiting agent. Every call has one owner ([`call::Owner`]); an agent hands a
//!   running background call up a level only by saying so, and what reaches
//!   Max is his to stop. Stopping is one protocol at every level, from a task down to a
//!   command's processes and the brain itself ([`cancel`]): a stop carries a
//!   deadline that shrinks on the way down, everything owned confirms its
//!   exit before its owner's tidy-up turn, and the deadline is a hard kill
//!   that needs no cooperation. Max has two controls over a subtree,
//!   inherited down it: pause (nothing new starts, nothing running is cut,
//!   no turn is spent; [`task::Pause`]) and abandon (that protocol: the
//!   work is done, but abandoned). Members are created in
//!   the batch that dispatches their spawn, so membership is atomic with
//!   the scope. Only Max starts tasks in his scope; an agent starts, through
//!   its own meta call, only forks of itself, resumes of its finished
//!   children, and fresh tasks in the roles its own role lists, so a member
//!   adding a sibling is held to its own list.
//! - **A role is abstract, an agent concrete, a limb infrastructure.** An
//!   orchestrator, a designer and an engineer are
//!   each a [`role::Role`]: a role prompt, a model and request parameters,
//!   the tool sets its agents hold, by name, and what it can start. It
//!   names no limb and no directory. A task is in one for life, and has a
//!   [working directory](limb::Workdir) when its role holds the
//!   `workspace` set, which moves only with a compaction onto a fresh
//!   root; its sets are found on limbs when it is rooted
//!   ([`state::State::sets_of`]). A fresh task is created before its
//!   directory exists and is rooted once the limbs hosting its sets have
//!   connected and described themselves and its directory is ready, so the
//!   clone's `AGENTS.md`, directory and branch are in its first root. A
//!   definition is a versioned
//!   fact, read by the brain from a role file that is reviewed like code; an
//!   edit reaches running tasks as a notice and takes effect at their next
//!   root, and `params` (effort) at their next request, since they are not
//!   part of the cached prefix.
//! - **Max acting on a chat's turns.** Edit, going back and choosing
//!   between versions of a reply are one move: the task back at an entry it
//!   has been at ([`task::Move::Back`]), what follows read off the entry (a
//!   turn's end is his move; a request's head is the model's). Every version stays in the tree, so nothing he moves away
//!   from is lost and a face shows the versions as the tree's branches. An
//!   edit is a draft at an entry ([`draft::DraftEvent::Opened`]), staged
//!   like any message and landing as move and words together. Only the
//!   context moves: files stay as the path it left made them, and the
//!   context is told ([`context::Note::Moved`]). The model and effort are a
//!   setting of the task he turns while it works ([`role::Tuning`]),
//!   recorded on each request, so each response says what it ran at.
//! - **Max as a participant.** His words are deliveries, his edits in a
//!   chat are calls to the agent's own tools, his controls over the tree are
//!   task events he authors, and each of his facts records how far his face
//!   had shown him ([`fact::Fact::Seen`]). Waiting on him is derived, so his queue is never out of step
//!   with the tasks. Whatever he says (a message, a mandate) is a
//!   value the fold remembers as his and as heard by the task he said it to,
//!   so a task, the root one included, can hand it on verbatim as a quote
//!   ([`task::Mandate::quotes`]) and nobody can forge one. A message is a
//!   [`draft::Draft`] from his first keystroke, held by the brain beside its
//!   session, so the phone shows what the PC typed and either can send it;
//!   its sent status is read off the draft and his face's
//!   [`harness_substrate::Standing`], never told.
//! - **Restart.** Not a mode: positions in the brain's timeline. A fresh
//!   brain folds the records it holds, following the verdicts it recorded,
//!   and works through [`state::State::todo`]. A request sent before the
//!   current [`build::Launched`] with no end was lost and is sent again;
//!   every limb a live task needs is connected again
//!   ([`state::Todo::Connect`]); every unsettled call is a row of its limb's
//!   view, which the limb gets whole on connecting, and the limb runs each id
//!   at most once; every follower ships what the brain's standing of it does
//!   not include, and the brain skips what it already has. A brain restart,
//!   a limb restart and a dropped connection are one case.
//! - **Limbs live on their own.** A limb is the brain, or a process on a
//!   machine as one user, one per brain, machine and user, whatever
//!   directories its agents work in: on the brain's machine, or on another
//!   one through SSH ([`limb::Host`]). The brain starts it if it is not
//!   running and dials it,
//!   because the brain always knows where its limbs are and a remote one
//!   often cannot reach the brain. After that it lives apart from any
//!   brain: a brain going away, cleanly or not, closes a link and stops
//!   none of its calls, which are its tasks' work; the limb leaves only once
//!   no brain has been connected for 15 minutes. Its state on its host is
//!   its address, its lock and its records at once, so a second start is a
//!   no-op, two builds of one brain reach one instance, and the newest
//!   connection replaces a stale one. A limb serves the brain whose records
//!   define it, so two domains' brains never share a limb process, even on
//!   one machine. Every agent on a machine works through its one limb, each
//!   in its own working directory; each command runs in a scope of its own
//!   in its agent's slice, so what an agent runs is counted as its own and
//!   stops with it. What one task holds inside a limb (a tab, a sandbox's
//!   state) is a [resource](resource::ResourceKey) of that limb. Limbs from
//!   before they were per machine stay in the records: each reads as what
//!   it is now ([`legacy::now`]), the state resolves it to the limb that
//!   hosts it ([`state::State::resolve`]), and its own process is linked
//!   only while a call to it is unsettled.
//! - **Upgrades.** An agent whose role holds the `builds` tool set
//!   relaunches the harness onto a commit with one call: the limb
//!   rehearses the new build beside the running brain over the gate's
//!   [`build::Pathway`]s (on a copy of the database, and scratch brains of
//!   it making round trips through limbs of both builds), then the running
//!   brain drains and the new build starts as a [`build::Start::Candidate`]
//!   on the same database, writing nothing until its gate passes there. If
//!   it dies within its window after opening, the limb, still the old
//!   build, goes back to the old build's installed bytes, so a broken build
//!   bricks nothing. Every session moves at its next step, keeping its data
//!   and the tool definitions its root declared, and limbs follow at their
//!   next idle moment ([`state::State::superseded`]).
//! - **Context updates and the world between turns.** Each task knows
//!   the version of everything its context embodies; a change becomes one
//!   notice at its next request, and wakes a standing task that listens.
//!   A watcher's result, a page event and a change to Max's queue are
//!   changes, so nothing the world says needs an addressee. A limb's
//!   view lists every version the brain holds, so every change it states is
//!   one.
//! - **No permission prompts.** An agent's call names only its tool and is
//!   routed by its task's binding, made with its root's tools from the same
//!   tool sets ([`role::Binding::new`]), and a root may route only tools its
//!   role's sets offer, on the limbs hosting them for it, so what an agent
//!   cannot do is what its role lacks. A tool use the binding does not route
//!   is answered as a failed call ([`state::Todo::Unroutable`]).
//! - **Integrity.** The brain's [`schema::Brain`] is the one decider: it
//!   folds each record into a copy of the state (free because the state is
//!   persistent), checking who stated it and that every value its facts
//!   name is carried with it or by a kept record, stores it, and only then
//!   keeps the copy. Each author may state only its own facts. A refused
//!   record of Max's or a limb's is a race, kept in band: held, included,
//!   and refused in the brain's [`harness_substrate::Included`]. A refused
//!   record of the brain's own is a bug and is never written. A face offers
//!   Max only acts its view says are possible; the brain decides the races.
//! - **What Max looks at sets what a face costs.** Each face states on its
//!   link what it shows him ([`attention::Focus`]), and what it is sent is
//!   cut to that: the rows its map and its open card read, the live
//!   progress of that card's task, nothing while he cannot see it. Every
//!   change is carried once, as the substrate's `Step` of rows, and found
//!   by position (a row's digest, a context's entry, a stream's offset), so
//!   a slow link or a relink sends nothing twice. No view reads the clock:
//!   what changes with time alone (a limit lifting, a reading going stale)
//!   is stated as the instant it changes, and whoever shows or acts on it
//!   wakes then, on the brain's clock. None of this is built yet: every tab
//!   is sent every row and every stream, and the rows read the clock
//!   (`docs/fast-page.md`).
//!
//! # Lifecycle of a task
//!
//! Where a task is in its life ([`task::Life`]) and, while it is live, whose move it is ([`task::Phase`]). Each arrow is a fact that `Task::apply` folds, or the choice a function makes when one arrives; the brain acts on what [`state::State::todo`] reads off the phase.
//!
//! ```mermaid
//! ---
//! title: "Life: how a task begins and ends"
//! ---
//! flowchart LR
//!   created(["TaskEvent::Created"])
//!   created -->|"a new task:<br/>Origin::Fresh"| Starting
//!   created -->|"a fork, a resumed task or an aside:<br/>Origin::Fork, Resume or Aside"| Live
//!   Starting -->|"its limb is reached, so it is rooted:<br/>Move::Root: Task::root, after Todo::Root"| Live
//!   subgraph done["Life::Done, by Outcome"]
//!     Result
//!     Abandoned
//!     Failed
//!   end
//!   Starting -->|"stopped before it began:<br/>Drain::Abandon"| Abandoned
//!   Starting -->|"failed before it began:<br/>Drain::Fail"| Failed
//!   Live -->|"an autonomous or closing task's turn ended, with nothing running:<br/>Task::turn_ended"| Result
//!   Live -->|"the tidy-up turn ended, with a report:<br/>Task::turn_ended"| Abandoned
//!   Live -->|"stopped hard, with no report:<br/>Task::drained"| Abandoned
//!   Live -->|"failed:<br/>Task::drained: Drain::Fail"| Failed
//! ```
//!
//! ```mermaid
//! ---
//! title: "Phase: whose move it is while a task is live"
//! ---
//! flowchart TB
//!   Ready -->|"a request is sent:<br/>ModelCallEvent::Sent, after Todo::Send"| Thinking
//!   Thinking -->|"the response has tool uses:<br/>Ended: Responded"| Acting
//!   Acting -->|"the last call settled:<br/>Task::settled"| Ready
//!   Thinking -->|"the request did not finish a turn:<br/>Ended: Failed, Limited, SignedOut, Cut, Lost or another Stop<br/>Task::drained"| Ready
//!   Thinking -->|"the turn ended, with words or news already waiting:<br/>Task::turn_ended"| Ready
//!   Thinking -->|"the turn ended in a user-facing task:<br/>Task::turn_ended"| AwaitingMax
//!   Thinking -->|"the turn ended in a standing task,<br/>or in an autonomous or closing one with a background call running:<br/>Task::turn_ended"| Listening
//!   Thinking -->|"Max stopped it: the request is cut<br/>Drain::Stop, Task::drained"| Stopped
//!   Acting -->|"Max stopped it, and its round's calls have stopped:<br/>Drain::Stop, Task::drained"| Stopped
//!   Acting -->|"Max interrupted, his words waiting: the round moves to the background<br/>Drain::Interrupt, Task::drained"| Ready
//!   AwaitingMax -->|"Max's words or other news arrive:<br/>Task::woken, woken_by"| Ready
//!   Listening -->|"words, news, or a background call settling:<br/>Task::woken, woken_by"| Ready
//!   Stopped -->|"his new words, an interrupt sending what he queued, or a move back:<br/>Task::deliver, Drain::Interrupt, Task::back"| Ready
//! ```
//!
//! `Task::turn_ended` and `Task::drained` decide what follows a round, so every path out of one goes through them; a compaction with a report ends a turn the same way. A drain ([`task::Drain`]) replaces what `Task::drained` would do: `Drain::Stop` goes to Stopped and `Drain::Interrupt` to Ready (an interrupt's cut request is the Thinking-to-Ready edge), `Drain::ToMax`, before them, to AwaitingMax, `Drain::Abandon` is drawn in the brain's "Stopping a task", and `Drain::Fail` interrupts its calls and ends the task Failed once they have settled. A compaction without a report keeps the phase, a change of mode makes a waiting task choose its wait again (`Task::wait`), and a move back (`Task::back`) puts a waiting task in Ready, or in AwaitingMax when it lands on a turn's end; none of these is drawn.
//!
//! # Lifecycle of a request
//!
//! A request to the provider ([`model_call::ModelCall`]), from the fact that sends it to the fact that ends it. The right-hand side is what each [`model_call::Ending`] does to its task: the same turn's calls are made in the batch that ends it, and only [`model_call::Stop::EndTurn`] ends a turn.
//!
//! ```mermaid
//! ---
//! title: "Request: from Todo::Send to what its ending does to the task"
//! ---
//! flowchart LR
//!   send["a request is due:<br/>Todo::Send, Brain::send"] -->|"ModelCallEvent::Sent"| Sent
//!   Sent -->|"the first byte arrives:<br/>message_start, Brain::first_byte"| Streaming["FirstByte"]
//!   Sent -->|"the stream ends:<br/>Brain::finished"| ended
//!   Streaming -->|"the stream ends:<br/>Brain::finished"| ended
//!   Sent -.->|"an earlier brain's request, no end seen:<br/>Todo::Lost"| ended
//!   ended{{"ModelCallEvent::Ended"}}
//!   ended -->|"Responded, with tool uses"| acting["Task: Acting<br/>CallEvent::Made, in the same batch"]
//!   ended -->|"Responded, Stop::EndTurn, no tool uses"| turn["Task::turn_ended"]
//!   ended -->|"Responded, another Stop"| short["Task: Ready<br/>Brain::send: ContextWindow roots anew, Refused fails<br/>MaxTokens, PauseTurn: Note::Continue"]
//!   ended -->|"Failed"| failed["Task: Ready, failures + 1<br/>resend after backoff_ms, or the retry time if later,<br/>after GIVE_UP, or at once when the request is rejected, Drain::Fail"]
//!   ended -->|"Limited until"| limited["Task: Ready<br/>Hold::Limited: no Todo::Send until then,<br/>or Fact::LimitLifted"]
//!   ended -->|"SignedOut"| signedout["Task: Ready<br/>Hold::SignedOut: no Todo::Send, Todo::SignIn<br/>until Fact::SignedIn"]
//!   ended -->|"Cut: Todo::Cut"| cut["Task::drained<br/>abandon, interrupt, or shutdown"]
//!   ended -->|"Lost"| lost["Task: Ready<br/>sent again"]
//! ```
//!
//! # Lifecycle of a call
//!
//! A call ([`call::Call`]): a tool use of a response, a background call, Max's act, or a member's spawn. Each arrow is a [`call::CallEvent`] or the [`state::Todo`] that states it. A limb settles its own calls; the brain settles the ones it runs. `Todo::Interrupt` is read off a [`call::CallEvent::Abandon`] (Max's Stop, an agent's `stop`) or off the drain of every task reading the call, and a later one with less time tightens `Stopping`. A call that is Stopping settles Unknown the same way when its limb goes.
//!
//! ```mermaid
//! ---
//! title: "Call: from CallEvent::Made to CallEvent::Settled"
//! ---
//! flowchart LR
//!   made(["CallEvent::Made"]) --> Made
//!   Made -->|"its limb is asked to run it:<br/>Todo::Dispatch, Brain::dispatch"| Dispatched
//!   Made -->|"no such tool, so it fails:<br/>Todo::Unroutable"| Settled
//!   Made -->|"stopped before it was sent:<br/>Todo::Interrupt, Interrupted"| Settled
//!   Dispatched -->|"a call on a machine's limb is stopped:<br/>Todo::Interrupt, Brain::interrupt"| Stopping
//!   Dispatched -->|"a call on a machine's limb is stopped, its limb not connected:<br/>Todo::Interrupt, Unknown"| Settled
//!   Dispatched -->|"it ran: a limb, Voice::settle,<br/>or the brain, spawn, read, settle_scope"| Settled
//!   Dispatched -.->|"Max wrote while its round waited:<br/>Todo::Background, CallEvent::Backgrounded;<br/>its tool use is answered, it runs on"| Dispatched
//!   Dispatched -.->|"Max's read of the brain an earlier brain was running:<br/>run again, Todo::Dispatch"| Dispatched
//!   Stopping -->|"the limb settles it:<br/>Voice::settle, Interrupted or the outcome it reached"| Settled
//!   Settled -.->|"a second Settled, only after Unknown"| Late["the real outcome"]
//!   Settled["CallEvent::Settled<br/>Completed, Failed, Refused,<br/>Interrupted or Unknown"]
//! ```
//!
//! # Legs: the map's graph
//!
//! A task's context is one [leg](context::Leg) until one of four moments begins another; ordinary turns, synchronous tool calls and Max's own messages never do. The fold keeps each task's legs ([`state::State::legs`]) as the facts that begin them apply, so nothing new is stated and a restart rebuilds them. Each arrow below points from the newer leg back to what it depends on ([`context::Dep`]). A background call that is not a spawn is a [`context::Work`], hanging from the leg that started it.
//!
//! ```mermaid
//! ---
//! title: "Legs: the four ways one begins, and what it depends on"
//! ---
//! flowchart BT
//!   source["the source's leg, or the spawner's<br/>at the spawn's response"]
//!   start["Began::Start<br/>TaskEvent::Created"] -->|"a fork, resume, aside or member"| source
//!   before["the leg holding the head"]
//!   carry["Began::Carry<br/>Move::Compact, at its carry"] -->|"at Compacted::from"| before
//!   join["Began::Join<br/>the first request rendering their results"] -->|"at the request's base"| before
//!   join -->|"at each one's head"| members["each member's head leg"]
//!   join -->|"Dep::Work"| work["a background call"]
//!   carry -->|"what its carry takes in first, as a join does"| members
//!   work -->|"at the response that started it"| before
//!   new["Began::Version, new<br/>the first diverging entry after Move::Back"] -->|"at the split point"| held["the leg holding where Max moved back to"]
//!   old["Began::Version, old<br/>the stretch it left, split off"] -->|"at the split point"| held
//! ```
//!
//! # Left to the brain
//!
//! Policies, not model: turning role files (read by the brain's `roles`
//! tool set) into role versions; which directory a fresh task's new clone
//! goes in; defining the brain's own limb and its machine's from its
//! options; when to let go of a limb process no task needs; which pending inputs a
//! request renders beyond the results it must; the wording of notes; where
//! breakpoints go; keep-alive and compaction timing, an expected-value
//! decision over [`model_call::ModelCall`] records; when to hold a fan-out's
//! siblings (until the first one's first byte); retry and give-up
//! thresholds, including when an account limit or a bad billing claim stops
//! sending; what to do after a stop short of a turn's end
//! ([`model_call::Stop`]).
//!
//! # Bx
//!
//! Shared with Bx: an immutable value is named by its hash
//! ([`id::ValueId`] is Bx's artifact identity, plausibly the same store),
//! and Max's words handed on as a quote are that value, not a copy, so
//! provenance is by identity; structure is named by the hash of its
//! encoding over those names (an [`context::EntryId`]); a request is a
//! build record whose input is a content identity and whose output is a
//! value; several records for one input expose nondeterminism instead of
//! hiding it, and a model or effort he
//! changed between them is one input under two definitions; a task's head
//! is a mutable name for an immutable node, as a branch names a commit, and
//! its moves are that name's history; provenance lives in the record, not
//! in the value; and a
//! state, like a Bx snapshot, is an immutable value a reader holds while
//! the writer moves on.
//!
//! The substrate shares with Bx that a record is immutable and keeps its
//! identity wherever it is held (a follower's record is the same record at
//! the brain, as a Bx artifact is the same artifact in every store), and
//! that an id says where it came from: an [`id::EventId`] is provenance, as
//! a Bx hash is.
//!
//! Not shared: a model's output cannot be re-derived, so the record is the
//! history, not a cache of it; inputs are not pinned, a changed input
//! becomes a notice instead of a rebuild; the provider's cache is a store
//! the harness can neither address nor list, so warmth is inferred; nothing
//! is signed; a state is not content-addressed, and is stored only as a
//! seed, a cache of the brain's records that only its build reads; tasks
//! and calls are mutable identities with lifecycles, which Bx's artifacts
//! are not; going back to an entry does
//! not go back in the world, since the files a context's calls wrote are
//! not versioned with it (restoring them would be an act of its workspace's
//! limb); a limb on another machine runs a build installed there under its
//! hash, as a Bx artifact is, but who may reach it is the host's own access
//! control, outside any definition, as Bx keeps trust outside the build; a
//! replica is a mutable timeline
//! and a time is not a hash, so the same bytes said twice are two records;
//! and records are collected by the durability their schema declares, not
//! by what is still referenced.
//!
//! # Provisional
//!
//! Each of these is marked where it lives and is Max's to decide:
//!
//! - Acting in a finished chat: Max's calls there are accepted and ride
//!   into a resume of it; his words to it are refused, and the face resumes
//!   with them as the new mandate.
//! - Moving a task back leaves the files the path it left wrote as they
//!   are, and tells the context; restoring them to the entry, or giving
//!   each version a workspace of its own, waits on how often Max goes back
//!   in a chat that writes files ([`task::Move::Back`]).
//! - Moving a task back while a spawn on the path it leaves still runs
//!   abandons that spawn's members, after the face names them and Max
//!   confirms, rather than refusing until he abandons them himself.
//! - What the world says between turns is a resource change, never a
//!   delivery ([`resource::Change`]).
//! - A limb may state only its own description, what it found in its own
//!   directories, how its own dispatched calls ended and how its own
//!   resources changed.
//! - Talking to a parent waiting on its children: Max's words reach it.
//!   A grace after they arrive, what its round still waits on moves to the
//!   background ([`call::CallEvent::Backgrounded`]): its tool uses are
//!   answered with each call's label, the work runs on, and each result
//!   comes later as a message that wakes it. His interrupt moves a spawn
//!   to the background the same way, so it never stops a scope. The agent
//!   waits on its own background work again with a `wait` call
//!   ([`call::Wait`]), which his words end at once rather than move to the
//!   background. Work it does not own it reads; it never waits on it.
//! - An agent needing Max faces him: a user-facing task ends its turn
//!   with what it needs in its message ([`state::Waiting::Max`]); an
//!   autonomous one tells its owner, which faces him or carries it up.
//!   There is no question separate from a message, and no agent
//!   interrupts him mid-turn.
//! - An autonomous turn that ends with background work running: it
//!   lingers, told once
//!   ([`delivery::Prompt::Lingering`]), and decides whether to `wait` for
//!   the work, stop it, or pass it up ([`call::CallEvent::Passed`]).
//! - Where role files live (shared with Claude Code's `.claude/agents/`
//!   during the transition, or the harness's own), and whether the
//!   orchestrator becomes a meta role, holding only the brain's tool sets
//!   ([`role::Role`]).
//! - No tool is given to every agent implicitly; each comes from a tool set
//!   its role holds.
//! - Max's calls to the brain only read (the plan's usage), so one an
//!   earlier brain was running is run again; an agent's call acts on the
//!   harness, so it is run once, with its effects. The fold tells them
//!   apart by caller, since the brain's own sets are described by its code,
//!   not in facts.
//! - Sending one draft from two faces at once: the first Send the brain
//!   includes delivers it; a later Send of other words opens a new draft
//!   holding them ([`draft::DraftEvent::Send`]), rather than delivering a
//!   second message.
//! - A Send to a finished session delivers nothing and the draft keeps the
//!   words and says why ([`draft::Draft::held`]), rather than resuming the
//!   session.
//! - A face holds the brain's derived rows, not its facts: it shows its
//!   own pending acts as pending rather than predicting the brain's verdict.
//! - Whom an agent can message: its owner, the live agents it started,
//!   and, if it faces Max, his other live chats; everyone else through
//!   their owner ([`message::Kin`]).
//! - A message wakes a chat waiting on Max for a turn he did not ask for,
//!   and the chat keeps its place in his queue ([`message::Message`]).

pub mod attention;
pub mod body;
pub mod build;
pub mod call;
pub mod cancel;
pub mod context;
pub mod delivery;
pub mod design;
pub mod draft;
pub mod fact;
pub mod id;
pub mod legacy;
pub mod limb;
pub mod live;
pub mod message;
pub mod model_call;
pub mod outside;
pub mod page;
pub mod resource;
pub mod role;
pub mod schema;
pub mod state;
pub mod task;
pub mod value;
pub mod words;
