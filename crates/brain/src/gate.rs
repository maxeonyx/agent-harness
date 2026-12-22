//! The gate: whether this build works on a database, shown without writing
//! to it or acting on anything ([`Pathway::GATE`], in order).
//!
//! - **Fold**: every record folds, and none is skipped; with no seed of
//!   this build's fold, a rehearsal also checks that opening from one gives
//!   what folding every record gives ([`Open::Refold`]).
//! - **Decide**: what its launch would say first ([`Opening`]) is computed
//!   and accepted by the state, and on the state it would leave, the to-do
//!   list and the face's view are derived, none of them panicking.
//! - **Serve**: its port is bound, and the face serves what it folded,
//!   read-only, while the rest is checked.
//! - **Requests**: each live session's next request is rendered as [`next`]
//!   would for the live brain, and the provider counts its tokens, which
//!   generates nothing ([`Client::count`]). A session still waiting on a
//!   call has the call answered as done elsewhere, so what is checked is the
//!   shape of everything the build renders around it.
//! - **Response**: one short response is streamed ([`Client::ping`]), made
//!   to use one tool, and that tool use is parsed as a session's would be.
//!
//! A refusal the build is to blame for ([`blames_build`]), or a response it
//! cannot read ([`Ending::recurs`]), fails at once; provider trouble that is
//! not the build's is tried again for a minute.
//! Signed out of claude.ai, it asks the provider nothing: each session is
//! only rendered, and the response waits. The
//! [scripted](harness_provider::SCRIPTED) model is counted as the newest
//! Sonnet, which takes the same request parameters, so a test brain's
//! sessions are checked as a real model would read them.
//!
//! The rehearsal runs all of it beside the running brain
//! (`harness-brain --check`). A [`Start::Candidate`], minutes later, runs
//! what opening takes ([`Pathway::OPENING`]), since every agent waits for
//! it, and launches on what it folded and bound once it passes.
//!
//! [`Start::Candidate`]: harness_core::build::Start::Candidate

use std::cell::RefCell;
use std::fmt;
use std::net::{Ipv4Addr, TcpListener};
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use harness_core::build::{Pathway, blames_build};
use harness_core::fact::Refusal;
use harness_core::id::ValueId;
use harness_core::limb::{Host, Offer};
use harness_core::model_call::{Cap, Ending, Stop};
use harness_core::schema;
use harness_core::state::State;
use harness_core::task::Task;
use harness_limb_workspace::config;
use harness_provider::{Client, Counted, Error, PING, SCRIPTED, tool_uses};
use harness_runtime::Cancel;
use harness_store::Store;
use harness_substrate::{Diverged, Open, Opened};

use crate::brain::{Next, Opening, next, now, own_fold};
use crate::roles;

/// How long provider trouble that is not the build's is tried again for.
const RETRY: Duration = Duration::from_secs(60);
/// How long it waits between tries.
const PAUSE: Duration = Duration::from_secs(5);

/// What a passed gate leaves to launch on: the fold and what it says first.
pub struct Passed {
    pub decider: schema::Brain<Store>,
    pub opening: Opening,
}

/// A pathway that failed, and why.
pub struct Failure {
    pub pathway: Pathway,
    pub why: String,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "gate: {}: {}", self.pathway, self.why)
    }
}

/// Run the gate on the database at `db`, opening it as `how` says, reading
/// the role files in `roles`, launching `signed_out` under `cap`
/// ([`Opening::of`]) and listening as `listen` says, with `client`. Once
/// it has decided, the fold and the port go to `face`, which serves the
/// fold read-only. Of `pathways`, which always hold Fold and Decide, each
/// that passes is handed to `passed` with how long it took; every one that
/// fails is returned. A pathway that cannot run without one before it is
/// not run.
#[expect(clippy::too_many_arguments)]
pub fn gate(
    db: &Path,
    pathways: &[Pathway],
    how: Open,
    client: &Client,
    roles: Option<&Path>,
    offered: &[Offer],
    signed_out: bool,
    cap: Cap,
    listen: Listen,
    mut passed: impl FnMut(Pathway, Duration),
    face: impl FnOnce(&schema::Brain<Store>, TcpListener),
) -> Result<Passed, Vec<Failure>> {
    let mut failures = Vec::new();
    let mut check = |pathway: Pathway, run: Result<(), Vec<String>>, started: Instant| match run {
        Ok(()) => passed(pathway, started.elapsed()),
        Err(whys) => failures.extend(whys.into_iter().map(|why| Failure { pathway, why })),
    };

    let started = Instant::now();
    let (decider, skipped) = match fold(db, how) {
        Ok(folded) => folded,
        Err(whys) => {
            check(Pathway::Fold, Err(whys), started);
            return Err(failures);
        }
    };
    check(Pathway::Fold, skipped, started);

    let started = Instant::now();
    let opening = decide(&decider, roles, offered, signed_out, cap);
    let decided = opening.as_ref().map(|_| ()).map_err(Clone::clone);
    check(Pathway::Decide, decided, started);

    // The face's view is derived as Decide derived it: if that panicked,
    // so would the face.
    if opening.is_ok() && pathways.contains(&Pathway::Serve) {
        let started = Instant::now();
        let served = serve(listen).map(|listener| face(&decider, listener));
        check(Pathway::Serve, served.map_err(|why| vec![why]), started);
    }

    if pathways.contains(&Pathway::Requests) {
        let started = Instant::now();
        check(Pathway::Requests, requests(&decider, client), started);
    }

    if pathways.contains(&Pathway::Response) {
        let started = Instant::now();
        let responded = response(client).map_err(|why| vec![why]);
        check(Pathway::Response, responded, started);
    }

    match opening {
        Ok(opening) if failures.is_empty() => Ok(Passed { decider, opening }),
        _ => Err(failures),
    }
}

/// The fold of the database at `db`, opened without writing as `how`
/// says, and whether it skipped any record: of those, the first, in fold
/// order, since the rest may follow from it. A seed that disagrees with the
/// records fails it too; one that does not load only costs the time.
#[allow(clippy::type_complexity)]
fn fold(
    db: &Path,
    how: Open,
) -> Result<(schema::Brain<Store>, Result<(), Vec<String>>), Vec<String>> {
    let store = Store::read(db).map_err(|e| vec![format!("the database opens: {e}")])?;
    let (decider, opened) = open(db, store, how).map_err(|why| vec![why])?;
    let mut whys = differing(&opened);
    whys.extend(skipped(&opened));
    let skipped = if whys.is_empty() { Ok(()) } else { Err(whys) };
    Ok((decider, skipped))
}

/// What an audit found, and what the process that ran it exits with.
pub struct Audited {
    pub said: String,
    pub exit: i32,
}

/// Whether the state the live brain at `db` holds has drifted from its
/// records: what its newest seed, which it wrote from that state, and the
/// records since give, against folding every record. Reads the database as
/// it is at one moment, and writes nothing. The brain's `--help` says what
/// each finding means.
pub fn audit(db: &Path) -> Result<Audited, String> {
    let own = own_fold().to_string();
    let nothing = |why| Audited {
        said: format!("compared nothing: {why}"),
        exit: 1,
    };
    // The brain that writes this database's seeds now runs the build linked.
    if let Some(linked) = crate::linked_fold(db, "build")?
        && linked != own
    {
        let build = db.with_file_name("build");
        return Ok(nothing(format!(
            "{} keys its seeds by {linked}, and this build by {own}: run its --audit",
            build.display()
        )));
    }
    let store = Store::read(db).map_err(|e| format!("the database opens: {e}"))?;
    let (_, opened) = open(db, store, Open::Refold)?;
    let mut said: Vec<String> = (differing(&opened).iter())
        .map(|why| format!("not equal: {why}"))
        .collect();
    let drifted = !said.is_empty();
    if let Some(why) = skipped(&opened) {
        said.push(format!("skipped: {why}"));
    }
    Ok(match opened.seed {
        _ if drifted => Audited {
            said: said.join("\n"),
            exit: 1,
        },
        None => nothing(format!(
            "{} has no seed of this build's fold that loads, {own}",
            db.display()
        )),
        Some(n) if said.is_empty() => Audited {
            said: format!(
                "equal: the seed at {n} and the records after it give the state all {} records give",
                opened.folded
            ),
            exit: 0,
        },
        Some(n) => Audited {
            said: format!(
                "{}. The seed at {n} and the records after it give the state the others give",
                said.join("\n")
            ),
            exit: 2,
        },
    })
}

/// How opening from a seed gives another state than folding every record, a
/// line for each seed that does.
fn differing(opened: &Opened<Refusal>) -> Vec<String> {
    (opened.divergences.iter())
        .filter(|d| matches!(d.why, Diverged::Seed(_)))
        .map(|d| format!("the seed at {}: {}", d.at, d.why))
        .collect()
}

/// The first record this build skips, if it skips any, in fold order.
fn skipped(opened: &Opened<Refusal>) -> Option<String> {
    let mut skipped = (opened.divergences.iter())
        .filter(|d| matches!(d.why, Diverged::Refused(_) | Diverged::Unread(_)));
    let first = skipped.next()?;
    let why = format!("it skips the record at {}: {}", first.at, first.why);
    Some(match skipped.count() {
        0 => why,
        more => format!("{why}, and {more} after it"),
    })
}

/// The database at a path being read straight through, into the system's
/// cache, until this is dropped. Values lie in the file by their hash, so a
/// fold of every record finds each somewhere else, and on a busy disk waits
/// for one after another; the whole file in order takes seconds.
///
/// A process of its own reads it, given the path and no open file: closing
/// any copy of a file SQLite has open lets go of every lock its process
/// holds on it, and nothing would say so.
struct ReadAhead(Child);

impl ReadAhead {
    /// None if it can't start: it saves time, and nothing depends on it.
    fn of(db: &Path) -> Option<ReadAhead> {
        let mut cat = Command::new("cat");
        cat.arg("--").arg(db).stdin(Stdio::null());
        cat.stdout(Stdio::null()).stderr(Stdio::null());
        match cat.spawn() {
            Ok(child) => Some(ReadAhead(child)),
            Err(e) => {
                eprintln!("the fold reads the database alone, more slowly: cat: {e}");
                None
            }
        }
    }
}

impl Drop for ReadAhead {
    fn drop(&mut self) {
        // It has ended already if it read the whole file.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The brain of this build on `store`, the database at `db`, opened as `how` says from the seeds
/// of its fold, saying how it opened and how long that took.
pub fn open(
    db: &Path,
    store: Store,
    how: Open,
) -> Result<(schema::Brain<Store>, Opened<Refusal>), String> {
    let fold = own_fold().to_string();
    let started = Instant::now();
    let reads = |e| format!("the database reads: {e}");
    // A refold reads the records more than once, and a check on a live
    // database has a brain committing beside it.
    store.hold().map_err(reads)?;
    // Before SQLite reads a page, so it is not left behind.
    let every = how == Open::Refold || !store.seeded(&fold).map_err(reads)?;
    let ahead = every.then(|| ReadAhead::of(db)).flatten();
    let (decider, opened) =
        schema::Brain::open(store.replica(), store, &fold, how).map_err(reads)?;
    drop(ahead);
    decider.storage().release().map_err(reads)?;
    let took = started.elapsed().as_secs_f64();
    let folded = opened.folded;
    let did = match (how, opened.seed) {
        (Open::Seeded, Some(n)) => {
            format!("opened from the seed at {n}, folding {folded} records after it,")
        }
        (Open::Seeded, None) => format!("folded all {folded} records, with no seed,"),
        (Open::Refold, Some(n)) => {
            format!("folded all {folded} records, and from the seed at {n},")
        }
        (Open::Refold, None) => format!(
            "folded all {folded} records, and from a seed taken halfway, there being no other,"
        ),
    };
    outln!("fold: {did} in {took:.1}s, as fold {fold}");
    for d in &opened.divergences {
        if let Diverged::Unloaded(why) = &d.why {
            errln!(
                "harness-brain: a seed of its state does not load, so it folded every record: {why}"
            );
        }
    }
    let unknown = decider.state().unknown();
    if unknown > 0 {
        outln!(
            "fold: kept {unknown} facts a later build said in words this one lacks, folded as nothing"
        );
    }
    Ok((decider, opened))
}

/// What a launch would say first, said only to a copy of the state, and on
/// that state the to-do list, the face's view, and what it would load
/// ([`loaded`]).
fn decide(
    decider: &schema::Brain<Store>,
    roles: Option<&Path>,
    offered: &[Offer],
    signed_out: bool,
    cap: Cap,
) -> Result<Opening, Vec<String>> {
    caught(|| {
        let at = decider.next();
        let opening = Opening::of(decider.state(), at, roles, offered, signed_out, cap)
            .map_err(|why| vec![why])?;
        let state = (opening.said(decider.state(), at))
            .map_err(|why| vec![format!("the state refuses its launch: {why:?}")])?;
        state.todo(now());
        let value = |id| decider.storage().value(id).ok().flatten();
        harness_face_web::tasks(&state, &value, |_| true);
        harness_face_web::chrome(&state, &value, &[], crate::SOURCE);
        let whys = loaded(&state, opening.roles());
        match whys.is_empty() {
            true => Ok(opening),
            false => Err(whys),
        }
    })
    .map_err(|why| vec![why])
    .and_then(|decided| decided)
}

/// Why what the launch would load cannot be loaded, a line each naming the
/// file and line: the role files in `roles` ([`roles::refused`]), and the
/// skills the `config` set of the limb on this machine offers, each of
/// which this machine must have unless the skills file marks it as only on
/// some machines (`name?`); one so marked and missing here is only said.
/// A machine with no skills directory at all (a CI runner, a demo's
/// scratch home) has none of Max's skills, so it checks only the skills
/// file's form, and says so.
fn loaded(state: &State, roles: Option<&Path>) -> Vec<String> {
    let mut whys = Vec::new();
    if let Some(dir) = roles {
        match roles::read(dir) {
            Ok(files) => whys.extend(roles::refused(
                &files,
                state.limbs().flat_map(|l| &l.offers),
            )),
            Err(why) => whys.push(why),
        }
    }
    let local = state.limbs().find(|l| l.host == Host::Local);
    let Some(offer) = local.and_then(|l| l.offer(config::SET)) else {
        return whys;
    };
    let settings = match config::Settings::parse(&offer.config) {
        Ok(settings) => settings,
        Err(why) => {
            whys.push(format!("the `{}` set's settings: {why}", config::SET));
            return whys;
        }
    };
    let skills = config::skills(&settings);
    whys.extend(skills.unreadable);
    let here = settings.dir.join("skills");
    if !here.is_dir() {
        if !skills.missing.is_empty() {
            outln!(
                "decide: no skills directory at {}, so the {} skills the skills file names are not checked here",
                here.display(),
                skills.missing.len()
            );
        }
        return whys;
    }
    for listed in skills.missing {
        let (at, name) = (&listed.at, &listed.name);
        match listed.somewhere {
            false => whys.push(format!("{at}: no skill `{name}` in {}", here.display())),
            true => outln!(
                "decide: {at}: `{name}` is not in {}, and is marked as only on some machines",
                here.display()
            ),
        }
    }
    whys
}

/// Each live session's next request, rendered and, signed in, counted.
fn requests(decider: &schema::Brain<Store>, client: &Client) -> Result<(), Vec<String>> {
    let signed_in = (client.login().signed_in()).map_err(|e| vec![format!("the login: {e}")])?;
    let cancel = Cancel::new();
    let stand_in = match signed_in {
        true => Some(
            retried(|| match client.models(&cancel) {
                Ok(offered) => Tried::Done(newest("sonnet", &offered)),
                Err(e) => Tried::Trouble(format!("the provider's models: {e}")),
            })
            .and_then(|newest| newest)
            .map_err(|why| vec![why])?,
        ),
        false => None,
    };
    let state = decider.state();
    let stored = |id: ValueId| {
        (decider.storage().value(id))
            .unwrap_or_else(|e| panic!("the store reads: {e}"))
            .unwrap_or_else(|| panic!("the value {id} is stored"))
    };
    let provider = stand_in.as_deref().map(|s| (client, s, &cancel));
    let failed: Vec<String> = state
        .tasks()
        .filter(|t| t.live().is_some() && t.head().is_some())
        .filter_map(|task| {
            let why = session(state, &stored, task, provider).err()?;
            Some(format!("the session {}: {why}", task.id))
        })
        .collect();
    match failed.is_empty() {
        true => Ok(()),
        false => Err(failed),
    }
}

/// One session's next request, rendered and, given a provider and the
/// model that stands in for the scripted one, accepted by its token count.
fn session(
    state: &State,
    stored: &dyn Fn(ValueId) -> Vec<u8>,
    task: &Task,
    provider: Option<(&Client, &str, &Cancel)>,
) -> Result<(), String> {
    let Next {
        mut call,
        values,
        model,
    } = caught(|| next(state, stored, task, true)).map_err(|why| format!("rendering {why}"))?;
    let Some((client, stand_in, cancel)) = provider else {
        return Ok(());
    };
    if model == SCRIPTED {
        call.model = Some(stand_in.to_owned());
    }
    let value = |id: ValueId| {
        (values.iter().find(|v| v.id() == id))
            .map(|v| v.0.clone())
            .or_else(|| caught(|| stored(id)).ok())
    };
    retried(
        || match client.count(&call, &state.context(call.base), value, cancel) {
            Ok(Counted::Tokens(_)) => Tried::Done(()),
            Ok(Counted::Refused { status, message }) => {
                let why = format!("the provider refuses it, {status}: {message}");
                match blames_build(status) {
                    true => Tried::Failed(why),
                    false => Tried::Trouble(why),
                }
            }
            Err(e) => trouble(e),
        },
    )
}

/// One short response, made to use [`PING`], and its tool use parsed. Signed
/// out, it waits: the build's first real request after the sign-in is its
/// first test of them.
fn response(client: &Client) -> Result<(), String> {
    let signed_in = (client.login().signed_in()).map_err(|e| format!("the login: {e}"))?;
    if !signed_in {
        return Ok(());
    }
    let cancel = Cancel::new();
    let haiku = retried(|| match client.models(&cancel) {
        Ok(offered) => Tried::Done(newest("haiku", &offered)),
        Err(e) => Tried::Trouble(format!("the provider's models: {e}")),
    })??;
    retried(|| match client.ping(&haiku, &cancel) {
        Ok(finished) => match finished.ending {
            Ending::Responded {
                stop: Stop::ToolUse,
                ..
            } => {
                let content = finished.value.unwrap_or_default();
                let used = tool_uses(&content);
                match used.as_slice() {
                    [used]
                        if used.name == PING
                            && serde_json::from_str::<serde_json::Value>(&used.input)
                                .is_ok_and(|input| input["word"].is_string()) =>
                    {
                        Tried::Done(())
                    }
                    _ => Tried::Failed(format!(
                        "it reads no use of `{PING}` in the response: {}",
                        String::from_utf8_lossy(&content)
                    )),
                }
            }
            Ending::Responded { stop, .. } => Tried::Failed(format!(
                "the response stopped {stop:?}, not to use `{PING}`"
            )),
            ref ending @ Ending::Failed {
                status: Some(status),
                ref message,
                unreadable,
                ..
            } if ending.recurs() => Tried::Failed(match unreadable {
                true => format!("it cannot read the provider's response: {message}"),
                false => format!("the provider refuses it, {status}: {message}"),
            }),
            ending => Tried::Trouble(format!("the response ended {ending:?}")),
        },
        Err(e) => trouble(e),
    })
}

/// Where the face listens.
pub enum Listen {
    /// Bind this port, 0 for any.
    Port(u16),
    /// The listener of the brain this one takes over from
    /// ([`crate::handover`]).
    Inherited(TcpListener),
}

/// The face's listener. A port is bound on loopback only: whatever reaches
/// the face from another machine comes through a proxy on this one, which
/// terminates TLS.
pub fn serve(listen: Listen) -> Result<TcpListener, String> {
    match listen {
        Listen::Inherited(listener) => Ok(listener),
        Listen::Port(port) => (TcpListener::bind((Ipv4Addr::LOCALHOST, port)))
            .map_err(|e| format!("port {port}: {e}")),
    }
}

/// The newest model of `family` among those `offered`.
fn newest(family: &str, offered: &[harness_provider::Model]) -> Result<String, String> {
    harness_provider::resolve(family, offered.iter().map(|m| m.id.as_str()))
        .map(str::to_owned)
        .ok_or(format!("the provider offers no {family} model"))
}

/// How one try went.
enum Tried<T> {
    Done(T),
    /// The build is to blame: no other try would go otherwise.
    Failed(String),
    /// Trouble that is not the build's, which another try may not meet.
    Trouble(String),
}

/// A provider error as a try: a request this build cannot render is its
/// failure; the login and the exchange are trouble.
fn trouble<T>(e: Error) -> Tried<T> {
    match e {
        Error::Request(_) => Tried::Failed(e.to_string()),
        _ => Tried::Trouble(e.to_string()),
    }
}

/// `attempt`, tried again on trouble until [`RETRY`] has passed.
fn retried<T>(mut attempt: impl FnMut() -> Tried<T>) -> Result<T, String> {
    let until = Instant::now() + RETRY;
    loop {
        match attempt() {
            Tried::Done(done) => return Ok(done),
            Tried::Failed(why) => return Err(why),
            Tried::Trouble(why) if Instant::now() >= until => {
                return Err(format!("{why} (tried for {}s)", RETRY.as_secs()));
            }
            Tried::Trouble(_) => thread::sleep(PAUSE),
        }
    }
}

thread_local! {
    /// Where the last panic on this thread happened, while [`caught`] runs.
    static PANICKED: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// `run`, or what it panicked with and where: a panic in what every launch
/// computes is a pathway's failure, not the gate's end.
fn caught<T>(run: impl FnOnce() -> T) -> Result<T, String> {
    let hook = panic::take_hook();
    panic::set_hook(Box::new(|info| {
        let at = info.location().map(ToString::to_string).unwrap_or_default();
        PANICKED.with(|p| *p.borrow_mut() = Some(at));
    }));
    let ran = panic::catch_unwind(AssertUnwindSafe(run));
    panic::set_hook(hook);
    ran.map_err(|panicked| {
        let why = (panicked.downcast_ref::<String>().cloned())
            .or_else(|| panicked.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_default();
        let at = PANICKED.with(|p| p.borrow_mut().take()).unwrap_or_default();
        format!("panicked at {at}: {why}")
    })
}
