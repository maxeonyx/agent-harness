//! The `transcripts` tool set: every send typed to agents on the limb's
//! machine, in every store of transcripts it knows, imported into the
//! brain as sayings ([`harness_core::words::Said`]).
//!
//! It has no tools. Each store is one [`store::Store`]: Claude Code
//! ([`claude`]) and OpenCode ([`opencode`]), read on a thread of its own, so
//! none waits for another. Its description reads one
//! source per store, `<tool>.<machine>` ([`Sight`]), which makes this limb
//! the one writer of those sources' facts. Every two seconds it looks at
//! each session of each store, and reads the complete lines past how far
//! the brain's record holds it. Each send becomes a `Said`, with whose
//! its store says it is (the record decides which are his),
//! stated in one batch with the [`Tail`] that passes it, so the record
//! never holds a watermark ahead of its words. The session id names the
//! log, not where it is, since a session moves and has copies: the longest
//! copy is read ([`store::Copies`]). A copy that is not a prefix of it
//! (rewritten, or a session continued in two databases) is read as well,
//! as a log of its own, `<tool>.<machine>/copy:<session>@<where>`, its
//! words placed in the session.
//!
//! **No watermark passes words of his the record does not hold.** A log
//! has at most one batch on its way: the next is said only once the brain
//! has taken or refused it, so a later batch can never carry the log past
//! a refused one. Where the record holds each log comes from the brain's
//! rows through [`Voice::outside`], which counts a batch on its way as
//! taken until the brain says otherwise. A batch the brain did not take is
//! read again, at most half as many entries at a time until the log is
//! past it, so a refusal costs only the entry that caused it. A batch of
//! one entry the brain did not take **holds** the log at that entry: the
//! record's watermark stays just before it, the brain's `/view` shows why
//! under `outside.refused` for that log, and nothing after it is read.
//! The hold lasts until the bytes up to the end of that entry change (the
//! file is rewritten), or the limb starts again, which tries it once more.
//!
//! **Where it resumes.** From the record's watermark, only if the 64 KiB
//! before it still digest to the watermark's `last`; otherwise from the
//! start, which adds no saying the record holds, since sayings are a
//! union keyed by when and what.
//!
//! **What a restart reads again.** With each sweep, each store's reader
//! writes down in the set's state (`<tool>.json`) which logs it has read to
//! their end, by the copy's mark, and what the store keeps of its files. A
//! log whose copy and watermark are as they were then isn't opened again.
//! The file is only a cache: without it, or with one that doesn't parse or
//! is by other rules, everything is read as if for the first time.
//!
//! **What it states, and how often.** A batch for each run of up to 200 of
//! Max's entries or 1 MiB of his words. A log that grew with no words of
//! his moves its watermark only with the sweep, every five minutes, so
//! agents' work in a session costs the brain one record per log per sweep;
//! a restart reads at most that much again. Each store's sweep says its
//! source could be read (`Read`, confirming no things: sessions have no
//! readings), or where it could not look (`Unseen`). A `Read` sweep marks
//! each log where it met something that did not parse `Unread::Malformed`,
//! in counts by reason: a line that is not an entry, an entry of his with
//! no readable time, a last line left unfinished since the sweep before,
//! or a copy that could not be read at all. Each pass that drops something
//! of his, an entry with no text of his included, says so on the limb's
//! log.
//!
//! What it counts and prints is numbers and paths only: never a word of
//! Max's, which lives only in values a redaction can purge.

#[macro_use]
extern crate harness_runtime;

mod claude;
mod opencode;
mod store;

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, BufRead};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use harness_core::build::BuildId;
use harness_core::fact::{Batch, Fact};
use harness_core::id::{Digest, ValueId};
use harness_core::limb::{self, Offer};
use harness_core::outside::{
    self, Performer, Prefix, Reads, Sight, Source, Tail, Thing, Unread, Unreadable, Unseen,
};
use harness_core::value::Bytes;
use harness_core::words::{Place, Said};
use harness_limb::{Opening, Outside, Ran, Report, Rows, Running, ToolSet, Voice, lock};
use serde::{Deserialize, Serialize};

use store::{Copies, Copy, Not, Store};

/// The tool set's name, as a limb's offer names it.
pub const SET: &str = "transcripts";

/// How often it looks for new lines.
const PASS: Duration = Duration::from_secs(2);
/// How often it sweeps: states each log's watermark and that the source
/// was read.
const SWEEP: Duration = Duration::from_secs(5 * 60);
/// The longest between sweeps its description promises, in milliseconds.
const EVERY: u64 = 10 * 60 * 1000;
/// The most of Max's entries, and of his words' bytes, in one batch.
const BATCH_WORDS: usize = 200;
const BATCH_BYTES: usize = 1 << 20;

/// Its offer's settings: the stores it reads, each where its sessions are,
/// and nothing it is not named. A path may start `~/`, for `$HOME`.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    /// Claude Code's transcripts: `~/.claude/projects`, and any mirrors.
    projects: Option<Paths>,
    /// OpenCode's databases, or directories of them: its data directory,
    /// `~/.local/share/opencode`.
    opencode: Option<Paths>,
    /// OpenCode's command templates: directories of `*.md`, as
    /// `~/.config/opencode/commands`, so what a command expanded into is
    /// recorded as what he typed.
    commands: Option<Paths>,
    /// The machine's name in the sources: its hostname.
    machine: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Paths {
    One(PathBuf),
    Many(Vec<PathBuf>),
}

impl Paths {
    fn list(self) -> Result<Vec<PathBuf>, String> {
        let paths = match self {
            Paths::One(path) => vec![path],
            Paths::Many(paths) => paths,
        };
        let home = || std::env::var_os("HOME").filter(|h| !h.is_empty());
        (paths.into_iter())
            .map(|path| match path.strip_prefix("~") {
                Ok(rest) => (home().map(|h| PathBuf::from(h).join(rest)))
                    .ok_or_else(|| format!("{}: no $HOME", path.display())),
                Err(_) => Ok(path),
            })
            .collect()
    }
}

/// Each store an offer's settings name.
fn stores(config: &str) -> Result<Vec<Box<dyn Store>>, String> {
    let settings: Settings = harness_limb::settings(config)?;
    let mut stores: Vec<Box<dyn Store>> = Vec::new();
    if let Some(roots) = settings.projects {
        stores.push(Box::new(claude::Claude {
            roots: roots.list()?,
        }));
    }
    if let Some(places) = settings.opencode {
        let mut templates = Vec::new();
        for dir in settings.commands.map_or(Ok(Vec::new()), Paths::list)? {
            let files = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            for file in files {
                let path = file.map_err(|e| format!("{}: {e}", dir.display()))?.path();
                if path.extension() == Some("md".as_ref()) {
                    let file = std::fs::read_to_string(&path)
                        .map_err(|e| format!("{}: {e}", path.display()))?;
                    templates.push(opencode::template(&file));
                }
            }
        }
        stores.push(Box::new(opencode::OpenCode::new(places.list()?, templates)));
    }
    if stores.is_empty() {
        return Err("its settings name no store: `projects` for Claude Code's transcripts and their mirrors, `opencode` for OpenCode's databases".into());
    }
    Ok(stores)
}

/// Opens the set and starts importing once the brain's rows say how far
/// its record holds each log.
pub fn open(offer: &Offer, opening: &Opening) -> Result<Arc<dyn ToolSet>, String> {
    let settings: Settings = harness_limb::settings(&offer.config)?;
    let machine = match settings.machine {
        Some(name) => name,
        None => std::fs::read_to_string("/proc/sys/kernel/hostname")
            .map_err(|e| format!("the machine's name, from /proc/sys/kernel/hostname: {e}"))?,
    };
    let machine = machine.trim().to_ascii_lowercase();
    let exe = std::env::current_exe().map_err(|e| format!("its own executable: {e}"))?;
    let bytes = std::fs::read(&exe).map_err(|e| format!("{}: {e}", exe.display()))?;
    let build = BuildId::of(&bytes);
    let mut readers = Vec::new();
    for store in stores(&offer.config)? {
        let source = Source(format!("{}.{machine}", store.tool()));
        let probe = format!("{}/session:x", source.0);
        if probe.parse::<Thing>().map(|t| t.source) != Ok(source.clone()) {
            return Err(format!("`{}` cannot name a source", source.0));
        }
        let by = Performer::Code {
            name: store.tool().into(),
            rules: store.rules(),
            build,
        };
        let mut reader = Reader {
            source,
            by,
            logs: BTreeMap::new(),
            copies: Copies::default(),
            swept: None,
            kept: opening.state.join(format!("{}.json", store.tool())),
            keeps: None,
            store,
        };
        if let Err(e) = reader.recall() {
            errln!(
                "transcripts: {}: {e}: its store is read as if for the first time",
                reader.kept.display()
            );
        }
        readers.push(reader);
    }
    let shared = Arc::new(Shared {
        voice: opening.voice.clone(),
        sources: (readers.iter()).map(|r| r.source.clone()).collect(),
        said: AtomicU64::new(0),
        standing: Mutex::new(None),
    });
    let weak = Arc::downgrade(&shared);
    for reader in readers {
        let weak = weak.clone();
        std::thread::spawn(move || import(&weak, reader));
    }
    Ok(Arc::new(Transcripts(shared)))
}

struct Transcripts(Arc<Shared>);

impl Standing {
    /// Where the record holds `log`, read by the rules `by` reads it by: a
    /// log read by other rules is read again from its start.
    fn tail(&self, log: &Thing, by: &Performer) -> Option<&Tail> {
        let rules = |by: &Performer| match by {
            Performer::Code { rules, .. } => Some(*rules),
            _ => None,
        };
        (self.outside.tail(log)).filter(|tail| rules(&tail.by) == rules(by))
    }
}

/// What the set and its importer share.
struct Shared {
    voice: Arc<Voice>,
    /// Each source read.
    sources: BTreeSet<Source>,
    /// How many batches the importer has said: counted once each is
    /// stored, so a standing taken at a count knows of every batch up to
    /// it.
    said: AtomicU64,
    /// The newest standing the brain's rows gave.
    standing: Mutex<Option<Arc<Standing>>>,
}

/// Where the record holds each log, or will, as of a count of batches
/// said.
struct Standing {
    said: u64,
    outside: Outside,
}

impl ToolSet for Transcripts {
    fn describe(&self) -> limb::ToolSet {
        limb::ToolSet {
            name: SET.into(),
            instructions: Vec::new(),
            tools: Vec::new(),
            sight: Sight {
                reads: (self.0.sources.iter())
                    .map(|source| Reads {
                        source: source.clone(),
                        every: EVERY,
                        folds_case: false,
                    })
                    .collect(),
            },
        }
    }

    /// Take where the record holds each log. The count is read first, so a
    /// batch said while this runs is newer than what it takes.
    fn apply(&self, rows: &Rows, _connected: bool) {
        let said = self.0.said.load(Ordering::SeqCst);
        let outside = self.0.voice.outside(rows);
        *lock(&self.0.standing) = Some(Arc::new(Standing { said, outside }));
    }

    fn run(&self, _call: &Running<'_>, report: &mut Report) -> Ran {
        report.failed("The transcripts set has no tools.").into()
    }
}

/// One store, and what the importer knows of it.
struct Reader {
    store: Box<dyn Store>,
    source: Source,
    by: Performer,
    logs: BTreeMap<Thing, Log>,
    copies: Copies,
    /// When it last swept, and whether every place could be looked in then.
    swept: Option<(Instant, bool)>,
    /// The file of what it keeps over a restart, and the digest of what it
    /// last wrote there.
    kept: PathBuf,
    keeps: Option<Digest>,
}

/// What a reader keeps over a restart.
#[derive(Serialize, Deserialize)]
struct Kept {
    /// The rules it was read by.
    rules: u32,
    /// Each log read to its end: the copy's mark then, and its watermark.
    done: Vec<(Thing, Digest, Prefix)>,
    store: serde_json::Value,
}

impl Reader {
    /// Go on from what the instance before kept, if by these rules.
    fn recall(&mut self) -> io::Result<()> {
        let bytes = match std::fs::read(&self.kept) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            read => read?,
        };
        let kept: Kept = serde_json::from_slice(&bytes)?;
        if kept.rules != self.store.rules() {
            return Ok(());
        }
        self.store.recall(kept.store)?;
        for (thing, mark, upto) in kept.done {
            self.logs.entry(thing).or_default().done = Some((mark, upto));
        }
        Ok(())
    }

    /// Keep where each log stands, if that changed since it last did.
    fn keep(&mut self) -> io::Result<()> {
        let kept = Kept {
            rules: self.store.rules(),
            done: (self.logs.iter())
                .filter_map(|(thing, log)| log.done.map(|(mark, upto)| (thing.clone(), mark, upto)))
                .collect(),
            store: self.store.keep()?,
        };
        let bytes = serde_json::to_vec(&kept)?;
        let digest = Digest::of(&bytes);
        if self.keeps != Some(digest) {
            let writing = self.kept.with_extension("writing");
            std::fs::write(&writing, &bytes)?;
            std::fs::rename(&writing, &self.kept)?;
            self.keeps = Some(digest);
        }
        Ok(())
    }
}

/// What the importer knows of one log.
#[derive(Default)]
struct Log {
    /// Its batch on its way, until the brain has taken or refused it.
    sent: Option<Sent>,
    /// How far it has read past where the record held it (the first),
    /// over lines with no words of Max's: stated with the sweep.
    ahead: Option<(Option<Prefix>, Prefix)>,
    /// At most this many entries a batch until the read passes this
    /// offset: set by a batch the brain did not take.
    cap: Option<(usize, u64)>,
    /// Held at a lone entry the brain did not take: the watermark just
    /// past it, which the record does not hold.
    held: Option<Prefix>,
    /// The copy as last read to its end, and where that left the log.
    done: Option<(Digest, Prefix)>,
    /// A last line not yet finished: where it starts, and the copy's
    /// length then; and the same as of the sweep before.
    unfinished: Option<(u64, u64)>,
    unfinished_swept: Option<(u64, u64)>,
    /// What it could not take, by where in the copy.
    lost: BTreeMap<u64, Unreadable>,
    /// Why it could not be read at all, as of the last pass.
    failed: Option<String>,
}

/// A batch said for a log.
struct Sent {
    /// Its count among the batches said.
    said: u64,
    upto: Prefix,
    entries: usize,
}

/// The watermark of nothing read.
fn start() -> Prefix {
    Prefix {
        len: 0,
        last: Digest::of(&[]),
    }
}

/// What one pass found, by kind: numbers only.
#[derive(Default)]
struct Counts {
    lines: u64,
    sayings: u64,
    not: BTreeMap<Not, u64>,
    restarted: u64,
    untaken: u64,
    held: u64,
}

/// Import a store for as long as the set is open, at the lowest priority.
fn import(shared: &Weak<Shared>, mut reader: Reader) {
    yield_to_everything();
    loop {
        std::thread::sleep(PASS);
        let Some(shared) = shared.upgrade() else {
            return;
        };
        // Until the brain's rows say where its record holds each log,
        // every log would be read from its start.
        let standing = lock(&shared.standing).clone();
        if let Some(standing) = standing {
            pass(&shared, &standing, &mut reader);
        }
    }
}

/// Give the calling thread the lowest CPU priority and idle IO, so a first
/// read of a large store takes only what nothing else wants: Linux keeps
/// both per thread. Stopped, the import resumes from where the record
/// holds each log.
fn yield_to_everything() {
    // SAFETY: plain syscalls on the calling thread's own id.
    let set = unsafe {
        let thread = libc::gettid();
        const IDLE: libc::c_int = 3 << 13; // IOPRIO_CLASS_IDLE
        const WHO_PROCESS: libc::c_int = 1; // IOPRIO_WHO_PROCESS, a thread's id
        [
            libc::setpriority(libc::PRIO_PROCESS, thread as libc::id_t, 19) as libc::c_long,
            libc::syscall(libc::SYS_ioprio_set, WHO_PROCESS, thread, IDLE),
        ]
    };
    if set.contains(&-1) {
        errln!(
            "transcripts: its priority not lowered: {}",
            io::Error::last_os_error()
        );
    }
}

/// One look at every session of a store, and a sweep when one is due.
fn pass(shared: &Shared, standing: &Standing, reader: &mut Reader) {
    let began = Instant::now();
    let mut counts = Counts::default();
    let (sessions, unreachable) = reader.store.sessions();
    // What it knows of a log no longer found goes: the record holds where
    // it got to, should the log come back.
    let mut found = BTreeSet::new();
    for (session, copies) in sessions {
        let thing = Thing {
            source: reader.source.clone(),
            kind: "session".into(),
            name: session.clone(),
        };
        let (copy, diverged) = match reader.copies.pick(reader.store.as_mut(), &session, copies) {
            Ok(picked) => picked,
            Err(e) => {
                errln!("transcripts: {thing}: {e}");
                reader.logs.entry(thing.clone()).or_default().failed = Some(e.to_string());
                found.insert(thing);
                continue;
            }
        };
        let logs = std::iter::once((thing.clone(), copy))
            .chain(diverged.into_iter().map(|copy| (of(&thing, &copy), copy)));
        for (tail, copy) in logs {
            found.insert(tail.clone());
            let log = reader.logs.entry(tail.clone()).or_default();
            let store = reader.store.as_mut();
            let read = read(
                shared,
                standing,
                store,
                &reader.by,
                &thing,
                &tail,
                &copy,
                log,
                &mut counts,
            );
            log.failed = read.err().map(|e| e.to_string());
            if let Some(e) = &log.failed {
                errln!("transcripts: {tail}: {e}");
            }
        }
    }
    reader.logs.retain(|thing, _| found.contains(thing));
    let lost = counts.not.keys().any(Not::lost);
    if counts.sayings > 0 || lost || counts.untaken > 0 || began.elapsed() > Duration::from_secs(1)
    {
        let not: Vec<String> = (counts.not.iter())
            .map(|(why, n)| format!("{why} {n}"))
            .collect();
        let not = if not.is_empty() {
            "none".to_owned()
        } else {
            not.join(", ")
        };
        errln!(
            "transcripts: {}: {} lines read in {:.1} s, {} sends, {} logs read again from the start, {} batches not taken, {} logs held; not his: {}",
            reader.source.0,
            counts.lines,
            began.elapsed().as_secs_f64(),
            counts.sayings,
            counts.restarted,
            counts.untaken,
            counts.held,
            not
        );
    }
    let ok = unreachable.is_empty();
    let due = (reader.swept).is_none_or(|(at, was)| at.elapsed() >= SWEEP || was != ok);
    if !due {
        return;
    }
    reader.swept = Some((Instant::now(), ok));
    let outcome = if ok {
        let mut unread = BTreeMap::new();
        for (thing, log) in reader.logs.iter_mut() {
            let record = standing.tail(thing, &reader.by).map(|t| t.upto);
            if let (None, None, Some((base, upto))) = (&log.sent, log.held, log.ahead)
                && base == record
            {
                let tail = Fact::Tail(tail(thing, upto, &reader.by, log));
                say(
                    shared,
                    log,
                    upto,
                    0,
                    Batch {
                        facts: vec![tail],
                        values: Vec::new(),
                    },
                );
            }
            if let Some(why) = malformed(log) {
                unread.insert(thing.clone(), Unread::Malformed(why));
            }
        }
        outside::Outcome::Read {
            confirmed: Default::default(),
            unread,
            withheld: Vec::new(),
        }
    } else {
        outside::Outcome::Unseen(Unseen::Unreachable(unreachable.join("; ")))
    };
    shared.voice.say(Batch {
        facts: vec![Fact::Sweep(outside::Sweep {
            source: reader.source.clone(),
            outcome,
            by: reader.by.clone(),
            account: None,
        })],
        values: Vec::new(),
    });
    if let Err(e) = reader.keep() {
        errln!("transcripts: {}: {e}", reader.kept.display());
    }
}

/// What of a log did not parse, as of this sweep, in counts by reason:
/// `None` for nothing. What the importer leaves out by its rules (an
/// injected block, a peer's message) is not here: the limb's log counts it.
fn malformed(log: &mut Log) -> Option<String> {
    let mut why: BTreeMap<String, u64> = BTreeMap::new();
    for lost in log.lost.values() {
        *why.entry(lost.why.clone()).or_default() += 1;
    }
    if log.unfinished.is_some() && log.unfinished == log.unfinished_swept {
        why.insert("a last line left unfinished".into(), 1);
    }
    log.unfinished_swept = log.unfinished;
    let mut why: Vec<String> = why.iter().map(|(why, n)| format!("{why}: {n}")).collect();
    why.extend(log.failed.iter().map(|e| format!("could not be read: {e}")));
    (!why.is_empty()).then(|| why.join("; "))
}

/// The log of a copy of `session` read beside the copy read.
fn of(session: &Thing, copy: &Copy) -> Thing {
    let at = Digest::of(copy.path.as_os_str().as_encoded_bytes());
    let at: String = at.0[..6].iter().map(|b| format!("{b:02x}")).collect();
    Thing {
        source: session.source.clone(),
        kind: "copy".into(),
        name: format!("{}@{at}", session.name),
    }
}

/// Read the complete lines of `copy` past where the record holds its log,
/// `thing`, and state the first batch of Max's words in them, placed in
/// `session`, with its watermark: once the log's batch on its way, if any,
/// has been taken or refused.
#[allow(clippy::too_many_arguments)]
fn read(
    shared: &Shared,
    standing: &Standing,
    store: &mut dyn Store,
    by: &Performer,
    session: &Thing,
    thing: &Thing,
    copy: &Copy,
    log: &mut Log,
    counts: &mut Counts,
) -> io::Result<()> {
    let recorded = standing.tail(thing, by);
    let record = recorded.map(|t| t.upto);
    if let Some(sent) = &log.sent {
        if sent.said > standing.said || standing.outside.pending(thing) {
            return Ok(());
        }
        if record != Some(sent.upto) {
            counts.untaken += 1;
            if sent.entries > 1 {
                let until = log.cap.map_or(0, |(_, until)| until).max(sent.upto.len);
                log.cap = Some((sent.entries / 2, until));
            } else {
                errln!(
                    "transcripts: {thing}: held at its entry ending at byte {}, which the brain did not take",
                    sent.upto.len
                );
                log.held = Some(sent.upto);
            }
        }
        log.sent = None;
    }
    let mut from = match log.ahead {
        Some((base, upto)) if base == record => upto,
        _ => record.unwrap_or_else(start),
    };
    // What the record says it could not take before `from`, which a
    // restarted importer has not read itself.
    let recall = |log: &mut Log| {
        for lost in recorded.iter().flat_map(|t| &t.unreadable) {
            if lost.at < from.len {
                log.lost.entry(lost.at).or_insert_with(|| lost.clone());
            }
        }
    };
    if log.held.is_none() && log.done == Some((copy.mark, from)) {
        recall(log);
        return Ok(());
    }
    let body = store.open(&session.name, copy)?;
    let len = body.size()?;
    if let Some(held) = log.held {
        if held.len <= len && body.window(held.len)? == held.last {
            counts.held += 1;
            return Ok(());
        }
        log.held = None;
    }
    if from.len > len || body.window(from.len)? != from.last {
        from = start();
        log.lost.clear();
        counts.restarted += 1;
    } else {
        recall(log);
    }
    let most = log.cap.map_or(BATCH_WORDS, |(n, _)| n);
    let began = store.begun(&mut *body.from(0)?);
    let mut lines = body.from(from.len)?;
    let mut at = from.len;
    let mut line = Vec::new();
    let mut facts = Vec::new();
    let mut values: Vec<Bytes> = Vec::new();
    let mut size = 0;
    loop {
        line.clear();
        let n = lines.read_until(b'\n', &mut line)?;
        if n == 0 {
            log.unfinished = None;
            break;
        }
        // A line still being written ends the read.
        if line.last() != Some(&b'\n') {
            log.unfinished = Some((at, len));
            break;
        }
        let begun = at;
        at += n as u64;
        counts.lines += 1;
        match store.line(&line, began) {
            Ok(his) => {
                counts.sayings += 1;
                let named = said_in(session, his.session);
                let bytes = Bytes(his.text.into_bytes());
                size += bytes.len();
                facts.push(Fact::Said(Said {
                    words: ValueId::of(&bytes),
                    at: his.at,
                    place: Place {
                        copy: his.copy && named == *session,
                        thing: named,
                        entry: his.entry,
                        cwd: his.cwd,
                    },
                    by: by.clone(),
                    whose: his.whose,
                }));
                values.push(bytes);
            }
            Err(not) => {
                if not.lost() {
                    let lost = Unreadable {
                        at: begun,
                        entry: store.entry(&line),
                        why: not.to_string(),
                    };
                    log.lost.insert(begun, lost);
                }
                *counts.not.entry(not).or_default() += 1;
            }
        }
        if facts.len() >= most || size >= BATCH_BYTES {
            break;
        }
    }
    drop(lines);
    let upto = body.prefix(at)?;
    if log.cap.is_some_and(|(_, until)| at >= until) {
        log.cap = None;
    }
    let entries = facts.len();
    if entries == 0 {
        log.ahead = (upto != record.unwrap_or_else(start)).then_some((record, upto));
    } else {
        facts.push(Fact::Tail(tail(thing, upto, by, log)));
        values.sort_by_key(Bytes::id);
        values.dedup_by_key(|v| v.id());
        say(shared, log, upto, entries, Batch { facts, values });
    }
    if at == len {
        log.done = Some((copy.mark, upto));
    }
    Ok(())
}

/// The session an entry read from `session` was said in: the one it names,
/// if it names one that can be a thing of the same source.
fn said_in(session: &Thing, named: Option<String>) -> Thing {
    let named = named.filter(|name| *name != session.name).and_then(|name| {
        let thing = Thing {
            name,
            ..session.clone()
        };
        (thing.to_string().parse::<Thing>().as_ref() == Ok(&thing)).then_some(thing)
    });
    named.unwrap_or_else(|| session.clone())
}

/// Where the record holds `log` once it holds it to `upto`: with every
/// entry before there that could not be taken.
fn tail(thing: &Thing, upto: Prefix, by: &Performer, log: &Log) -> Tail {
    Tail {
        thing: thing.clone(),
        upto,
        by: by.clone(),
        unreadable: log.lost.range(..upto.len).map(|(_, u)| u.clone()).collect(),
    }
}

/// Say `batch` for `log`, carrying it to `upto` with `entries` of Max's
/// entries: its batch on its way.
fn say(shared: &Shared, log: &mut Log, upto: Prefix, entries: usize, batch: Batch) {
    shared.voice.say(batch);
    let said = shared.said.fetch_add(1, Ordering::SeqCst) + 1;
    log.sent = Some(Sent {
        said,
        upto,
        entries,
    });
    log.ahead = None;
}
