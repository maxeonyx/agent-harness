//! The brain: what makes the harness's crates a harness.
//!
//! It is the decider of the substrate ([`harness_core::schema::Brain`]):
//! every replica's records reach it, and it folds each into its state or
//! records why not. It works through
//! [`State::todo`](harness_core::state::State::todo): it sends requests
//! through the provider, dispatches calls to limbs, runs the calls of its
//! own tool sets itself, and settles scopes. It reads nothing from disk but
//! its database, the text of it that is searched ([`texts`]), its own executable and the limb's beside it, whose digests
//! are the builds it records launching ([`harness_core::build::Launched`]),
//! the role files on a thread of their own ([`roles`]) (and, given
//! `--page`, the page's files, for an edit to show on reload), and keeps
//! nothing a
//! restart would need anywhere else. A relaunch is no special case: the to-do list of the folded database says
//! each unfinished request was lost, and each limb that reconnects is
//! shipped the calls it holds rows for.
//!
//! The brain is a limb: at launch it defines its own limb, which offers its
//! own tool sets (`meta`, `max`, `web`, `history`, `roles`), and the limb
//! on its machine, which offers `workspace`, `config` and `browser`, and states a new version of either whose offers changed. The limb on the machine is
//! one process however many directories its agents work in, which the
//! brain reaches by running `harness-limb attach <limb>` from beside its
//! own executable: that starts the limb if it is not running, and its stdin
//! and stdout are the link ([`link`], [`process`]). A limb outlives the
//! brain that started it, and serves the next one. A limb from before limbs
//! were per machine is attached to only while a call to it is unsettled,
//! and only if it is running (`harness-limb attach --existing <limb>`).
//!
//! Ctrl-C, `SIGTERM` or `SIGHUP` shuts the brain down: nothing new starts,
//! the requests in flight have [`harness_program::policy::DRAIN`] to finish, and the process
//! exits once none of them is left. Its limbs run on, with their calls, for
//! the next brain, unless systemd is stopping its unit for good: then it has
//! each limb end, with its calls, and nothing it started is left running. A
//! second signal cuts everything now. Tasks are
//! not stopped: the next launch carries them on ([`harness_core::cancel`]).
//! `SIGUSR2` drains too, with Max's chats going on until the other agents'
//! requests are over, then hands the face over to the next build without a
//! gap ([`handover`]). One that hangs is ended by systemd,
//! and started again ([`laps::HUNG`]).
//!
//! The face is served from the same process. After each change the brain
//! hands it the state, a persistent value it holds while the brain moves
//! on, with how far the brain has included each replica; the bytes facts
//! name it reads over a connection of its own, since a stored value never
//! changes. Each of Max's tabs is a replica: its records reach the brain,
//! which states that the tab is his the first time, and includes them.
//! Each request's streamed events and each command's output as it prints
//! go to the face's live feed, never to the database.
//!
//! **The session's program** is not here. What a request renders, the
//! wording of everything the harness says to a model, the `meta` and `web`
//! sets' tools, and the policy the core leaves open live in
//! `harness-program`, which does no I/O and builds for wasm32; the brain
//! only calls it. What is left here is I/O: the database, the provider,
//! limb links, the face, signals, and where a new clone
//! goes on disk.
//!
//! Its flags are in [`USAGE`], which `harness-brain --help` prints.
//!
//! At launch the brain reads the models on offer from the provider, trying
//! again while there is no network ([`Offered`]). A role's alias (`opus`)
//! means the newest of its family: until the provider answers, the model it
//! last meant. A new model reaches the roles at the next launch.
//!
//! # Processes and seams
//!
//! What runs where, and what crosses each seam. The brain's own limb is the
//! brain itself, so its own tool sets run in its process, but for a page of
//! the web, which a process of its own reads.
//!
//! ```mermaid
//! ---
//! title: "What runs where, and what is kept there"
//! ---
//! flowchart TB
//!   subgraph tab["Max's tabs, PC or phone"]
//!     page["The page, running harness-face-tab as wasm<br/>Its own records in IndexedDB"]
//!   end
//!   subgraph brain["harness-brain, one process"]
//!     face["Face<br/>HTTP and WebSockets,<br/>behind a proxy with TLS"]
//!     fold["Decider<br/>Folds every replica's records"]
//!     todo["To-do list<br/>Requests, calls, scopes"]
//!     roles["Role files reader, on a thread"]
//!   end
//!   db[("The brain's SQLite file<br/>Records and values")]
//!   subgraph limbs["The limb: harness-limb serve"]
//!     ws["Workspace: shells and files<br/>in each agent's working directory"]
//!     other["Config, browser,<br/>transcripts, GitHub"]
//!     ldb[("Its state directory<br/>Lock, socket, SQLite records")]
//!   end
//!   api["Anthropic<br/>Messages API, speech-to-text"]
//!   web["The public web"]
//!   page <-->|"/link WebSocket:<br/>records up, rows and live progress down"| face
//!   page -->|"What a chat says, read<br/>through its service worker"| face
//!   face <-->|"Records in, folded state out"| fold
//!   face -.->|"Value bytes"| db
//!   fold <--> db
//!   roles -->|"Each new reading"| fold
//!   fold --> todo
//!   todo <-->|"harness-limb attach:<br/>calls down, records up"| limbs
//!   todo -->|"Requests, a socket each"| api
//!   todo -->|"A page an agent reads,<br/>a process each"| web
//!   face -->|"Dictation"| api
//! ```
//!
//! # A real turn
//!
//! A task's turn from Max's words to its end, with one tool call. No step is a script: each is what [`State::todo`](harness_core::state::State::todo) reads off the state after the one before. `Brain::send` may first compact the task (`Brain::compact`) or hold the request (`policy::hold`); neither is drawn.
//!
//! ```mermaid
//! ---
//! title: "A real turn: Max's words, a tool call, the end of the turn"
//! ---
//! sequenceDiagram
//!   participant page as Max's page
//!   participant face as Face
//!   participant brain as The brain
//!   participant req as Request thread
//!   participant api as Anthropic
//!   participant limb as A limb
//!   page->>face: Max presses Send: a Draft Send record goes up the link<br/>/link, from compose.js submit
//!   face->>brain: The record becomes a brain event<br/>Event::Tab: Brain::include
//!   Note over brain: The words are folded in as a delivery, and the waiting task is Ready<br/>State::send_words, Task::deliver<br/>Brain::work: State::todo says Todo::Send
//!   brain->>brain: Record that a request is sent<br/>Brain::send: ModelCallEvent::Sent
//!   brain->>req: Start a thread to make the request<br/>thread::spawn: Client::send
//!   req->>api: POST /v1/messages, streaming
//!   api-->>req: message_start
//!   req->>brain: The first byte has arrived<br/>Event::FirstByte: Brain::first_byte
//!   api-->>req: The response, as it is written
//!   req-->>face: The words as they come, never a fact<br/>Live::Model chunks
//!   req->>brain: The response is complete<br/>Event::Finished: Brain::finished
//!   Note over brain: One batch: a call is made for each tool use, then the request ends and the task is Acting<br/>CallEvent::Made (Brain::tool_uses), ModelCallEvent::Ended
//!   brain->>limb: Send the call to its limb<br/>Todo::Dispatch: Brain::dispatch, CallEvent::Dispatched<br/>the call's row goes down the link in Brain::publish
//!   limb->>limb: Run the call<br/>Calls::call
//!   limb->>brain: The call's result<br/>Voice::settle: CallEvent::Settled, in at Brain::heard
//!   Note over brain: The round is over, and the task is Ready<br/>Task::settled
//!   brain->>req: Send the next request, with the result<br/>Todo::Send: Brain::send
//!   req->>brain: The model ends its turn<br/>Brain::finished: Stop::EndTurn
//!   Note over brain: The task waits for Max<br/>Task::turn_ended
//!   brain-->>face: Publish the folded state<br/>Brain::publish
//!   face-->>page: The rows that changed<br/>/link
//! ```
//!
//! # Stopping a task
//!
//! What happens when Max abandons a task: the stop that reaches furthest, from the task's request through its calls to the processes of a shell, and down to the members of the scopes it owns. Work that is durable is stopped by facts (the drain, `CallEvent::Stopping`), so a restart carries a stop on; work that is only a process is stopped by [`harness_runtime::Cancel`], whose deadline only moves forward. The three branches are the three things a task can have running, and it may have all of them. A pause cuts nothing, so it is not drawn.
//!
//! ```mermaid
//! ---
//! title: "Max abandons a task"
//! ---
//! sequenceDiagram
//!   participant page as Max's page
//!   participant brain as The brain
//!   participant req as Request thread
//!   participant limb as A limb
//!   participant tree as The call's processes
//!   page->>brain: Max stops the task, giving it two minutes<br/>TaskEvent::Drain, Drain::Abandon by Max
//!   Note over brain: The task is draining, with a deadline<br/>Task::event: Draining::Abandoning, and State::todo reads the stop off it
//!   par Its request in flight, Phase::Thinking
//!     brain->>req: Cut the request now<br/>Todo::Cut: Cancel::now
//!     req->>brain: The request ends, cut<br/>Brain::finished: Ending::Cut
//!   and Each call it waits on, in its round or in the background
//!     brain->>limb: Ask the limb to stop the call, by the deadline<br/>Todo::Interrupt: Brain::interrupt, CallEvent::Stopping
//!     limb->>tree: End the call's processes: SIGTERM now, SIGKILL at the deadline<br/>Calls::call: Cancel::request, shell::run: Group::end
//!     limb->>brain: The call settles as interrupted<br/>Voice::settle: Outcome::Interrupted
//!   and Each member of a scope it owns
//!     brain->>brain: Stop the member, giving it three quarters of the time left<br/>Todo::Abandon: Brain::stop_member, Drain::Abandon by Owner
//!     Note over brain: Each member then goes through this same diagram
//!     brain->>brain: Settle the calls its scope still holds<br/>Todo::Settle: Brain::settle_scope
//!   end
//!   Note over brain: Nothing of its round is left<br/>Task::drained
//!   brain->>brain: Ask for a tidy-up turn<br/>Todo::Tidy: Prompt::Tidy
//!   brain->>req: Send that turn, its one last request<br/>Todo::Send
//!   req->>brain: The model ends the turn<br/>Brain::finished: Stop::EndTurn
//!   Note over brain: The task ends as abandoned, with its report<br/>Task::turn_ended: Outcome::Abandoned<br/>At the deadline instead, Todo::Expire: TaskEvent::Expired ends it with no report<br/>"End now" is the same stop with no time left, Drain::Abandon within 0: no tidy-up turn, no report
//! ```
//!
//! # What stops when the brain does
//!
//! A task is never stopped by the brain stopping: it is where the record left it, and the next brain carries it on ([`State::todo`](harness_core::state::State::todo)). What can be lost is what was under way: a reply an agent was being sent, which is asked for again (`Todo::Lost`, or a cut request's `Task::drained`), and a command, whose agent is told it was ended, or, where the limb was cut off with it, that it may have run (`harness_limb::Calls::call`). Commands outlive the brain because a limb is no part of its service. `Brain::signal` begins a stop, telling one for good apart by systemd's job (`stopped_for_good`), and `Brain::down` says when it is over. The times are [`harness_program::policy::DRAIN`], [`harness_program::policy::MACHINE_DRAIN`] and [`laps::HUNG`].
//!
//! ```mermaid
//! ---
//! title: "What stops when the brain does (red: work is lost)"
//! ---
//! flowchart LR
//!   deploy(["A deploy"]) --> c1["Commands run on"] --> r1["Replies finish,<br/>for up to 5 min"] --> n1["The new build takes over,<br/>and the page stays up"]
//!   restart(["Its service is restarted"]) --> c2["Commands run on"] --> r2["Replies finish,<br/>for up to 5 min"] --> n2["It starts again,<br/>and the page is away for seconds"]
//!   crash(["It crashes,<br/>or hangs for 10 min"]) --> c3["Commands run on"] --> r3["Replies are lost"] --> n3["It starts again,<br/>and the page is away for seconds"]
//!   stop(["Its service is stopped"]) --> c4["Commands are ended"] --> r4["Replies finish,<br/>for up to 5 min"] --> n4["It waits to be started"]
//!   off(["The computer<br/>shuts down"]) --> c5["Commands are ended"] --> r5["Replies get 10 s"] --> n5["It starts with the computer"]
//!   power(["The power goes"]) --> c6["Commands are cut off"] --> r6["Replies are lost"] --> n6["It starts with the computer"]
//!   n1 & n2 & n3 & n4 & n5 & n6 --> on(["Every agent carries on"])
//!   classDef lost stroke:#c0392b,stroke-width:3px
//!   class r3,c4,c5,r5,c6,r6 lost
//! ```

#[macro_use]
extern crate harness_runtime;

mod attempt;
mod brain;
mod fetches;
mod gate;
mod handover;
mod laps;
mod link;
mod looks;
mod process;
mod programs;
mod redacting;
mod roles;
mod seeding;
mod texts;
mod warming;

use std::io::{ErrorKind, Read};
use std::net::TcpListener;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::thread;
use std::time::Duration;

use harness_core::build::{FoldId, Pathway, Start};
use harness_core::schema;

use harness_core::id::{Digest, ValueId};
use harness_core::model_call::Cap;
use harness_core::role::UnknownEffort;
use harness_face_web::{Dictation, Face, Feed, Folded, Source, Storing, Wiring};
use harness_program::history::Index;
use harness_provider::{Client, Login, Offered, SCRIPTED};
use harness_runtime::watchdog;
use harness_store::Store;
use harness_substrate::{Diverged, Open};

use crate::brain::{Brain, Inbox, Opening};
use crate::seeding::Seeding;
use crate::texts::Texts;

/// The values the face shows, read over its own connection to the store.
struct Values(Mutex<Store>);

impl Source for Values {
    fn value(&self, id: ValueId) -> Option<Vec<u8>> {
        let store = self.0.lock().unwrap_or_else(|e| e.into_inner());
        store.value(id).ok().flatten()
    }
}

/// The commit this brain was built from, `+dirty` if the tree had
/// changes: what `--version`, the launch and the face say.
const SOURCE: &str = env!("HARNESS_SOURCE");

/// What `harness-brain --help` prints. `--model scripted` is
/// [`harness_provider::SCRIPTED`].
const USAGE: &str = "\
usage: harness-brain --db DB --port PORT [--candidate] [--refold] [--login DB] [--roles DIR] [--browser SET=REACH]... [--offer SET=CONFIG]... [--model MODEL[/EFFORT]] [--cap FIVE_HOUR/WEEK] [--page DIR] [--limbs DIR]
       harness-brain --check DB [--pathways LIST] [--serve] [--login DB] [--roles DIR] [--port PORT] [--cap FIVE_HOUR/WEEK]
       harness-brain --fetch ADDRESS
       harness-brain --version

  --db DB          the database; a new one is made if none is there
  --port PORT      where the face is served, over plain HTTP on 127.0.0.1
  --login DB       the database whose claude.ai login to use: the machine's
                   ($XDG_DATA_HOME/agent-harness/login.sqlite) unless named,
                   so one sign-in serves every brain on it. Named a brain's
                   own, it is login.sqlite beside that. None there is
                   signed out: work on a real model waits for a sign-in,
                   on the page or with harness-api (crates/provider)
  --roles DIR      the role files the brain reads; a new database needs it,
                   and on an existing one it moves the `roles` set to DIR
  --browser SET=REACH
                   a browser tool set of the machine's limb, repeatable:
                   SET is `browser` or an instance (`browser:max`); REACH
                   is `launch` (Playwright's headless shell, or the browser
                   named by ~/.config/agent-harness/browser.json, where a
                   machine launches none), `launch:PATH`
                   or `headless:PATH` (a browser to launch, with a window
                   or not), or `keeper:[DEST]/PROFILE` (the profile of
                   Max's Edge whose account or name is PROFILE, through
                   the Edge keeper on this machine, or at `ssh DEST`).
                   `browser` is `launch` unless
                   named
  --offer SET=CONFIG
                   one more tool set of the machine's limb, with its
                   settings as JSON, repeatable: a set only a limb named by
                   --limbs has, such as the scripted `reader` a demo uses
  --model MODEL[/EFFORT]
                   run every role on MODEL (and at EFFORT) over its file's:
                   `sonnet/low`; `scripted` costs nothing (it answers from a
                   script in the chat)
  --cap FIVE_HOUR/WEEK
                   how much of the plan's 5-hour and weekly windows the
                   harness may reach, in percent: `60/50`, or `/50` for the
                   week alone. Once a response reports a window at or over
                   its cap, every task waits until that window resets. The
                   plan is shared, so this counts everything on the account
  --page DIR       serve the page's files from DIR, a build of the page
                   (crates/face-web/rollup.config.mjs), as they are on disk,
                   so a rebuild shows on reload, instead of the ones built in
  --limbs DIR      start the harness-limb in DIR for a machine's limb, not
                   the one beside this executable: a rehearsal's scratch
                   brain meeting the running build's limb
  --refold         fold every record of DB, and check that opening from the
                   newest seed of its fold gives the same; otherwise it opens
                   from that seed and folds only the records after it
  --seed-every N   keep a seed of the state every N of its records (5000),
                   for a demo to see one sooner
  --candidate      open DB only once the gate has passed on it, writing
                   nothing before: then point the installed link (`build`
                   beside DB) at this build, and launch; otherwise exit 1
  --check DB       run the gate on a brain's database, only reading it, so
                   a brain may run on it: open it as a start would, or as
                   --refold says, decide without acting (loading the role files and the skills
                   they offer, each refusal naming its file and line), have
                   the provider count each
                   live session's next request, stream one short response
                   using a tool, bind the port (any, unless named) and serve
                   the face read-only; print `signed in: yes` or `no` as it
                   reads the login, each pathway that passed, and fail with a
                   line for each that did not (a few real tokens); exit 0
                   once it passes
  --pathways LIST  with --check, run only these of the gate's pathways,
                   comma-separated: fold and decide, and any of serve,
                   requests and response. Without requests and response it
                   asks the provider nothing, so it needs no network
  --serve          with --check, once it passes, keep serving read-only
                   until SIGTERM, saying `gate: passed; serving`
  --keep-seed      with --check, when DB has no seed of this build's fold:
                   --refold, and once it passes write what it folded beside
                   DB as a seed's file, printing `seed: RECORD DIGEST FOLD`.
                   It is a seed once DB names it, which a rehearsal has the
                   running build do
  --audit DB       whether the state of the brain serving DB has drifted from
                   its records: fold them all, and from its newest seed,
                   and compare. It only reads, at the lowest priority, while
                   the brain goes on; it prints one of these:
                   `equal: ` and what it compared (exit 0);
                   `not equal: ` and why: drift (exit 1). To throw the
                   state away, stop the brain, move DB-seeds away and start
                   it: it folds every record;
                   `skipped: ` and the record this build can't fold (exit 2).
                   The state is what the others give, so folding them again
                   changes nothing: only a build that folds it does;
                   `compared nothing: ` and why (exit 1): no seed of this
                   build's fold, or `build` beside DB links a build of
                   another. A seed of this one's is then an old one: run
                   the audit with the build linked
  --fetch ADDRESS PART
                   read one page of the public web and print it as JSON, or
                   why it can't be: what a brain runs for a `read` of one.
                   PART is which pages of a PDF, as JSON: `offset` and `limit`
  --fold           print its fold ID, which its seeds are keyed by
  --version        print the commit it was built from
  --help           print this

SIGTERM            drain, then exit (again: exit now)
SIGUSR2            drain, then hand over: start the candidate the `handover`
                   file beside DB names, on this brain's listener, and serve
                   read-only until it has opened


Max starts a chat as he does at a tab: at the page, or from a script with
`target/release/examples/act PORT chat ROLE DIR|- TEXT`.
";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    if let (Some(fetches::FETCH), Some(address), Some(part)) =
        (args.next().as_deref(), args.next(), args.next())
    {
        outln!("{}", harness_fetch::answer(&address, &part));
        return ExitCode::SUCCESS;
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failed(lines)) => {
            for line in lines {
                errln!("harness-brain: {line}");
            }
            ExitCode::FAILURE
        }
    }
}

/// Why the brain did not run, one line each.
struct Failed(Vec<String>);

impl From<String> for Failed {
    fn from(why: String) -> Failed {
        Failed(vec![why])
    }
}

impl From<&str> for Failed {
    fn from(why: &str) -> Failed {
        Failed(vec![why.to_owned()])
    }
}

impl From<Vec<gate::Failure>> for Failed {
    fn from(failures: Vec<gate::Failure>) -> Failed {
        Failed(failures.iter().map(ToString::to_string).collect())
    }
}

/// The gate's pathways `names` lists, comma-separated: fold and decide
/// among them, which every check runs.
fn gate_pathways(names: &str) -> Result<Vec<Pathway>, String> {
    let named = |name: &str| {
        (Pathway::GATE.into_iter())
            .find(|p| p.to_string() == name)
            .ok_or(format!(
                "--pathways: no pathway `{name}` of the gate's {}",
                gate_names()
            ))
    };
    let pathways: Vec<Pathway> = names
        .split(',')
        .map(|n| named(n.trim()))
        .collect::<Result<_, _>>()?;
    match [Pathway::Fold, Pathway::Decide]
        .iter()
        .all(|p| pathways.contains(p))
    {
        true => Ok(pathways),
        false => {
            Err("--pathways: every check folds and decides, so it lists fold and decide".into())
        }
    }
}

/// The gate's pathways, as `--pathways` names them.
fn gate_names() -> String {
    let names: Vec<String> = Pathway::GATE.iter().map(ToString::to_string).collect();
    names.join(", ")
}

/// Say that a pathway of the gate passed, and how long it took.
fn passed(pathway: Pathway, took: Duration) {
    outln!("gate: {pathway}: passed in {:.1}s", took.as_secs_f64());
}

/// [`disk_priority`] on every thread of this process; threads started
/// later inherit it.
fn yield_the_disk(low: bool) {
    let Ok(threads) = std::fs::read_dir("/proc/self/task") else {
        return;
    };
    for thread in threads.flatten() {
        if let Some(tid) = thread
            .file_name()
            .to_str()
            .and_then(|t| t.parse::<libc::c_int>().ok())
        {
            disk_priority(tid, if low { LOW } else { DEFAULT });
        }
    }
}

/// A priority on the disk, as `ioprio_set` takes it: a class, and a level in it.
const DEFAULT: libc::c_int = 0;
/// The lowest best-effort one.
const LOW: libc::c_int = (2 << 13) | 7;
/// Only while nobody else wants the disk.
const IDLE: libc::c_int = 3 << 13;

/// Have `thread` (0: this one) read and write at `priority`. A disk scheduler
/// that has no priorities, such as `none`, ignores it.
fn disk_priority(thread: libc::c_int, priority: libc::c_int) {
    const ONE_THREAD: libc::c_int = 1; // IOPRIO_WHO_PROCESS
    // SAFETY: ioprio_set takes three integers and touches no memory.
    unsafe { libc::syscall(libc::SYS_ioprio_set, ONE_THREAD, thread, priority) };
}

/// Give this thread's turns at the CPU and the disk to the machine's others.
/// The disk's idle class would go further, but the filesystem makes a
/// record's sync wait for a seed's bytes, which other work could then
/// starve.
fn yield_this_thread() {
    // SAFETY: setpriority takes three integers and touches no memory. 0 is
    // the calling thread.
    unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 19) };
    disk_priority(0, LOW);
}

/// Return to the OS the memory this process frees, from now on. Opening
/// frees hundreds of megabytes, and so do the contexts of the requests the
/// agents make at once, all of it between what the state keeps. glibc left to
/// itself returns little of either, so the brain would hold its busiest
/// minute's memory for as long as it runs.
fn give_memory_back() {
    // glibc's own threshold to start with, which it raises for good, up to 32
    // MiB, with each bigger block freed. Setting it holds it there, so big
    // blocks go back as they are freed, and so does the end of each heap.
    const MAPPED_FROM: libc::c_int = 128 << 10;
    // SAFETY: mallopt takes two integers and sets how malloc behaves.
    unsafe { libc::mallopt(libc::M_MMAP_THRESHOLD, MAPPED_FROM) };
    // What is freed between smaller blocks goes back each minute: 16 ms for
    // 100 MB on Max's state, 1 ms for none.
    thread::spawn(|| {
        loop {
            thread::sleep(Duration::from_secs(60));
            // SAFETY: malloc_trim takes an integer and touches only free memory.
            unsafe { libc::malloc_trim(0) };
        }
    });
}

fn run() -> Result<(), Failed> {
    let taking = handover::take()?;
    give_memory_back();
    let mut args = std::env::args().skip(1);
    let (mut db, mut port, mut roles, mut model) = (None, None, None, None);
    let (mut page, mut login, mut check, mut start) = (None, None, None, Start::Installed);
    let mut audit = None;
    let mut keep_serving = false;
    let mut pathways = None;
    let mut how = Open::Seeded;
    let mut keep_seed = false;
    let mut seed_every = seeding::EVERY;
    let mut sets = Vec::new();
    let mut cap = Cap::default();
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "--db" => db = Some(PathBuf::from(value()?)),
            "--port" => port = Some(value()?.parse().map_err(|e| format!("--port: {e}"))?),
            "--roles" => roles = Some(PathBuf::from(value()?)),
            "--browser" => {
                sets.push(brain::browser(&value()?).map_err(|e| format!("--browser: {e}"))?)
            }
            "--offer" => match value()?.split_once('=') {
                Some((set, config)) if !set.is_empty() => sets.push(harness_core::limb::Offer {
                    set: set.into(),
                    config: config.into(),
                }),
                _ => return Err("--offer needs SET=CONFIG".into()),
            },
            "--model" => model = Some(value()?),
            "--cap" => cap = Cap::parse(&value()?).map_err(|e| format!("--cap: {e}"))?,
            "--fold" => {
                outln!("{}", brain::own_fold());
                return Ok(());
            }
            "--version" => {
                outln!("harness-brain {SOURCE}");
                return Ok(());
            }
            "--page" => page = Some(PathBuf::from(value()?)),
            "--login" => login = Some(Login::at(PathBuf::from(value()?))),
            "--check" => check = Some(PathBuf::from(value()?)),
            "--audit" => audit = Some(PathBuf::from(value()?)),
            "--serve" => keep_serving = true,
            "--pathways" => pathways = Some(gate_pathways(&value()?)?),
            "--refold" => how = Open::Refold,
            "--keep-seed" => keep_seed = true,
            "--seed-every" => {
                seed_every = value()?.parse().map_err(|e| format!("--seed-every: {e}"))?
            }
            "--limbs" => {
                let _ = process::LIMBS.set(PathBuf::from(value()?));
            }
            Start::FLAG => start = Start::Candidate,
            "--help" | "-h" => {
                outln!("{}", USAGE.trim_end());
                return Ok(());
            }
            _ => return Err(format!("unknown argument {flag}\n{USAGE}").into()),
        }
    }
    if let Some(db) = audit {
        yield_this_thread();
        let audited = gate::audit(&db)?;
        outln!("{}", audited.said);
        std::process::exit(audited.exit);
    }
    let login = match login {
        Some(login) => login,
        None => Login::shared(std::env::var_os("XDG_DATA_HOME"), std::env::var_os("HOME"))
            .map_err(|e| e.to_string())?,
    };
    let client = Arc::new(Client::new(login.clone()).map_err(|e| e.0)?);
    // `--model sonnet/low`: the model, and the effort after a slash.
    let (every, effort) = match model
        .as_deref()
        .map(|m| m.split_once('/').unwrap_or((m, "")))
    {
        None => (None, None),
        Some((model, effort)) => (
            Some(model.to_owned()).filter(|m| !m.is_empty()),
            match effort {
                "" => None,
                e => Some(
                    e.parse()
                        .map_err(|e: UnknownEffort| format!("--model: {e}"))?,
                ),
            },
        ),
    };
    if pathways.is_some() && check.is_none() {
        return Err("--pathways goes with --check".into());
    }
    let pathways = pathways.unwrap_or(Pathway::GATE.to_vec());
    // A check that sends nothing asks the provider nothing, so it runs
    // with no network.
    let asks = check.is_none()
        || pathways
            .iter()
            .any(|p| matches!(p, Pathway::Requests | Pathway::Response));
    let db = match (&check, db) {
        (Some(copy), _) => copy.clone(),
        (None, db) => db.ok_or("--db is required")?,
    };
    let port = match check {
        Some(_) => port.unwrap_or(0),
        None => port.ok_or("--port is required")?,
    };
    if check.is_some() {
        let signed_in = (login.signed_in()).map_err(|e| format!("the login: {e}"))?;
        outln!("signed in: {}", if signed_in { "yes" } else { "no" });
    } else {
        outln!("harness-brain {SOURCE}");
    }
    let offered = match asks {
        // A brain on the scripted model asks the provider nothing else, so
        // a signed-out login is no news there.
        true => Offered::read(&client, |e| {
            if every.as_deref() != Some(SCRIPTED) {
                errln!(
                    "harness-brain: the provider's models: {e}; aliases keep what they resolved to until it answers"
                );
            }
        }),
        false => Offered::default(),
    };
    // Whether the launch waits for a sign-in: not when every role runs on
    // the scripted model, which sends nothing on the login, so a test
    // brain or a rehearsal's scratch brain on no login runs as before.
    let signed_out = every.as_deref() != Some(SCRIPTED) && !login.signed_in().unwrap_or(true);
    // A rehearsal and a candidate fold the whole database beside the live
    // brain, which needs the disk to keep serving Max.
    let gating = check.is_some() || start == Start::Candidate;
    if gating {
        yield_the_disk(true);
    }
    // An installed start makes a new database if none is there.
    let installed = match (&check, start) {
        (None, Start::Installed) => {
            Some(Store::open(&db).map_err(|e| format!("the database opens: {e}"))?)
        }
        _ => None,
    };
    // The face serves from the gate's Serve on, read-only until the brain
    // opens: what it found, while the rest is checked.
    let values = Store::read(&db).map_err(|e| format!("the database opens: {e}"))?;
    let feed = Feed::default();
    let storing = Storing::default();
    // A check writes nothing beside the database either.
    let index = Arc::new(match &check {
        Some(_) => Index::default(),
        None => Index::new(Texts::beside(&db)),
    });
    let dictation = Dictation::new(login.clone()).map_err(|e| e.0)?;
    let face = Face::with(
        Values(Mutex::new(values)),
        Wiring {
            dictation: Some(dictation),
            login: Some(login.clone()),
            feed: feed.clone(),
            index: Arc::clone(&index),
            storing: storing.clone(),
            models: offered.clone(),
            source: SOURCE.into(),
            page,
            report: Box::new(|report| errln!("harness-brain: {report}")),
        },
    );
    let (folds, followed) = mpsc::channel();
    thread::spawn({
        let face = Arc::clone(&face);
        move || face.follow(followed)
    });
    // A copy of the listener, for the brain this one hands over to.
    let listening = OnceLock::new();
    let serve = |decider: &schema::Brain<Store>, listener: TcpListener| {
        if let Ok(copy) = listener.try_clone() {
            let _ = listening.set(copy);
        }
        let _ = folds.send(Folded {
            state: decider.state().clone(),
            as_of: decider.head(),
            standing: decider.standings().clone(),
        });
        let port = listener.local_addr().map_or(port, |a| a.port());
        outln!("face: http://127.0.0.1:{port}");
        let face = Arc::clone(&face);
        thread::spawn(move || harness_face_web::serve(&face, listener));
    };
    let listen = match &taking {
        Some(t) => gate::Listen::Inherited(t.listener.try_clone().map_err(|e| e.to_string())?),
        None => gate::Listen::Port(port),
    };
    if check.is_some() {
        let fold = brain::own_fold().to_string();
        let seeded = (Store::read(&db).and_then(|store| store.seeded(&fold)))
            .map_err(|e| format!("the database opens: {e}"))?;
        if keep_seed && !seeded {
            how = Open::Refold;
        }
        let gate::Passed { decider, .. } = gate::gate(
            &db,
            &pathways,
            how,
            &client,
            roles.as_deref(),
            &sets,
            signed_out,
            cap,
            gate::Listen::Port(port),
            passed,
            serve,
        )?;
        if keep_seed && decider.seeded().is_none() {
            let state = decider.snapshot();
            let kept =
                (decider.storage().shelf())
                    .write(state.n(), &AtomicBool::new(false), |to| state.write(to));
            match kept {
                Ok(kept) => outln!("seed: {} {} {fold}", kept.n, kept.id.0),
                Err(why) => errln!("harness-brain: kept no seed of what it folded: {why}"),
            }
        }
        if !keep_serving {
            return Ok(());
        }
        outln!("gate: passed; serving read-only until stopped");
        loop {
            thread::park();
        }
    }
    let (decider, opening) = match installed {
        Some(store) => {
            let (decider, opened) = gate::open(&db, store, how)?;
            for d in &opened.divergences {
                match d.why {
                    // Said as it opened.
                    Diverged::Unloaded(_) => {}
                    Diverged::Seed(_) => errln!("harness-brain: the seed at {}: {}", d.at, d.why),
                    _ => errln!("harness-brain: skipping the record at {}: {}", d.at, d.why),
                }
            }
            let opening = Opening::of(
                decider.state(),
                decider.next(),
                roles.as_deref(),
                &sets,
                signed_out,
                cap,
            )?;
            serve(&decider, gate::serve(gate::Listen::Port(port))?);
            (decider, opening)
        }
        None => {
            let gate::Passed { decider, opening } = gate::gate(
                &db,
                &Pathway::OPENING,
                how,
                &client,
                roles.as_deref(),
                &sets,
                signed_out,
                cap,
                listen,
                passed,
                serve,
            )?;
            (decider.storage().write()).map_err(|e| format!("the database writes: {e}"))?;
            install(&db)?;
            if let Some(taking) = taking {
                taking.took_over()?;
            }
            (decider, opening)
        }
    };
    if gating {
        yield_the_disk(false);
    }
    (decider.storage().write_back()).map_err(|e| format!("the database's log: {e}"))?;
    let real = (db.canonicalize()).map_err(|e| format!("{}: {e}", db.display()))?;
    let _ = process::DB.set(real);
    let inbox = Inbox::new();
    inbox.signals()?;
    face.open(inbox.include());
    login.keep_fresh();
    texts::read_ahead(&index, &db, decider.state().clone());
    let seeding = {
        let db = db.clone();
        Seeding::new(&decider, move || way_back(&db), seed_every)
    };
    let mut brain = Brain::launch(
        gate::Passed { decider, opening },
        seeding,
        brain::Face {
            folds,
            index,
            storing,
        },
        client,
        roles::Models {
            offered,
            every,
            effort,
        },
        inbox,
        feed,
    );
    // A brain no unit runs has nothing to start it again.
    if std::env::var_os("NOTIFY_SOCKET").is_some()
        && let Err(why) = watchdog::watch(laps::HUNG)
    {
        errln!("harness-brain: nothing ends this brain if it hangs: {why}");
    }
    let ran = panic::catch_unwind(AssertUnwindSafe(|| brain.run()));
    if ran.is_ok() {
        brain.finish_seeding();
    }
    let handed = ran.is_ok()
        && brain.handing_over()
        && listening.get().is_some_and(|listener| {
            brain.detach();
            handover::hand_over(&db, listener, &face)
        });
    errln!("harness-brain: shut down");
    let _ = std::io::Write::flush(&mut std::io::stdout());
    std::process::exit(match ran {
        Err(_) => 101,
        // The unit starts the installed link again.
        Ok(()) if brain.handing_over() && !handed => 1,
        Ok(()) => 0,
    })
}

/// Point the domain's installed link, `build` beside the database `db`, at
/// this build's directory, in one step: a restart of the domain runs this
/// build from now on. The build it named before, if another, is linked as
/// `previous`, so that pruning keeps it for a way back.
fn install(db: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("the brain's own executable: {e}"))?;
    let build = (exe.parent().and_then(Path::parent))
        .ok_or(format!("{} is in no build's bin/", exe.display()))?;
    let at = db.with_file_name("build");
    if let Ok(before) = std::fs::read_link(&at)
        && before != build
    {
        link(&db.with_file_name("previous"), &before)?;
    }
    link(&at, build)
}

/// What the build that going back would start keys its seeds by; none if
/// there is no such build, or it doesn't say, which this does.
fn way_back(db: &Path) -> Option<String> {
    linked_fold(db, "previous").unwrap_or_else(|why| {
        errln!("harness-brain: other builds' seeds stay, since any may be the way back's: {why}");
        None
    })
}

/// What the build that `name` beside the database `db` links keys its seeds
/// by; none if there is no such link, as beside a test brain's. It is the
/// build's fold ID, which only the build itself knows, or for one from
/// before those its build ID.
fn linked_fold(db: &Path, name: &str) -> Result<Option<String>, String> {
    let at = db.with_file_name(name);
    if at
        .symlink_metadata()
        .is_err_and(|e| e.kind() == ErrorKind::NotFound)
    {
        return Ok(None);
    }
    let exe = at.join("bin/harness-brain");
    let failed = |e| format!("{}: {e}", exe.display());
    let mut asked = Command::new(&exe)
        .arg("--fold")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(failed)?;
    let (out, err) = (asked.stdout.take(), asked.stderr.take());
    let (tell, told) = mpsc::channel();
    thread::spawn(move || {
        let _ = tell.send((start_of(out), start_of(err)));
    });
    let told = told.recv_timeout(ASKING);
    // It has said all it will, or is too late.
    let _ = asked.kill();
    let _ = asked.wait();
    let (out, err) = told.map_err(|_| {
        let limit = ASKING.as_secs();
        format!("{} --fold: no answer in {limit}s", exe.display())
    })?;
    match out.trim().parse::<Digest>() {
        Ok(fold) => Ok(Some(FoldId(fold).to_string())),
        Err(_) if err.contains("unknown argument --fold") => {
            let build = brain::build_of(&exe).map_err(failed)?;
            Ok(Some(build.to_string()))
        }
        Err(_) => Err(format!("{} --fold printed no fold ID", exe.display())),
    }
}

/// How long another build has to say its fold. It only prints it, but a busy
/// disk can take many seconds to read the build.
const ASKING: Duration = Duration::from_secs(60);

/// The start of what a process writes to `pipe`, far more than a fold ID or
/// a refusal of the flag.
fn start_of(pipe: Option<impl Read>) -> String {
    let mut said = Vec::new();
    if let Some(pipe) = pipe {
        // What was read before an error is judged as it is.
        let _ = pipe.take(64 << 10).read_to_end(&mut said);
    }
    String::from_utf8_lossy(&said).into_owned()
}

/// Point `at` to `to`, in one step.
fn link(at: &Path, to: &Path) -> Result<(), String> {
    let staging = at.with_extension("new");
    let _ = std::fs::remove_file(&staging);
    std::os::unix::fs::symlink(to, &staging)
        .and_then(|()| std::fs::rename(&staging, at))
        .map_err(|e| format!("the installed link {}: {e}", at.display()))
}
