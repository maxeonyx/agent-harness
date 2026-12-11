//! The `transcripts` tool set: Max's words typed in Claude Code on the
//! limb's machine, imported into the brain as sayings
//! ([`harness_core::words::Said`]).
//!
//! It has no tools. Its description reads one source,
//! `claude-code.<machine>` ([`Sight`]), which makes this limb the one
//! writer of that source's facts. Every two seconds it looks at each
//! session's transcript, `<projects>/<project>/<session id>.jsonl`, and
//! reads the complete lines past how far the brain's record holds it. Each
//! of Max's entries becomes a `Said`, stated in one batch with the
//! [`Tail`] that passes it, so the record never holds a watermark ahead of
//! its words. The session id names the log, not the file's path, since
//! Claude Code moves files. Which entries are his: [`claude`].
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
//! **What it states, and how often.** A batch for each run of up to 200 of
//! Max's entries or 1 MiB of his words. A log that grew with no words of
//! his moves its watermark only with the sweep, every five minutes, so
//! agents' work in a session costs the brain one record per log per sweep;
//! a restart reads at most that much again. The sweep says the source
//! could be read (`Read`, confirming no things: sessions have no
//! readings), or why not (`Unseen`). A `Read` sweep marks each log where
//! it met something that did not parse `Unread::Malformed`, in counts by
//! reason: a line that is not an entry, an entry of his with no readable
//! time, a last line left unfinished since the sweep before. Each pass
//! that drops something of his, an entry with no text of his included,
//! says so on the limb's log.
//!
//! What it counts and prints is numbers only: never a word of Max's, which
//! lives only in values a redaction can purge.

mod claude;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Seek, SeekFrom};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant, SystemTime};

use harness_core::build::BuildId;
use harness_core::call::Outcome;
use harness_core::fact::{Batch, Fact};
use harness_core::id::{Digest, ValueId};
use harness_core::limb::{self, Offer};
use harness_core::outside::{
    self, Performer, Prefix, Reads, Sight, Source, Tail, Thing, Unread, Unseen,
};
use harness_core::value::Bytes;
use harness_core::words::{Place, Said};
use harness_limb::{Opening, Report, Rows, Running, ToolSet, Voice, lock};
use serde::Deserialize;

pub use claude::Not;

/// The tool set's name, as a limb's offer names it.
pub const SET: &str = "transcripts";

/// How often it looks for new lines.
const PASS: Duration = Duration::from_secs(2);
/// How often it sweeps: states each log's watermark and that the source
/// was read.
const SWEEP: Duration = Duration::from_secs(5 * 60);
/// The longest between sweeps its description promises, in milliseconds.
const EVERY: u64 = 10 * 60 * 1000;
/// How much before a watermark its digest covers.
const WINDOW: u64 = 64 * 1024;
/// The most of Max's entries, and of his words' bytes, in one batch.
const BATCH_WORDS: usize = 200;
const BATCH_BYTES: usize = 1 << 20;
/// Which rules the importer reads transcripts by: bumped whenever what it
/// makes of the same lines changes.
const RULES: u32 = 2;

/// Its offer's settings, each with a default from the machine.
#[derive(Default, Deserialize)]
struct Settings {
    /// Claude Code's transcripts: `~/.claude/projects`.
    projects: Option<PathBuf>,
    /// The machine's name in the source: its hostname.
    machine: Option<String>,
}

/// Opens the set and starts importing once the brain's rows say how far
/// its record holds each log.
pub fn open(offer: &Offer, opening: &Opening) -> Result<Arc<dyn ToolSet>, String> {
    let settings: Settings = harness_limb::settings(&offer.config)?;
    let projects = match settings.projects {
        Some(dir) => dir,
        None => PathBuf::from(std::env::var_os("HOME").ok_or("no $HOME")?).join(".claude/projects"),
    };
    let machine = match settings.machine {
        Some(name) => name,
        None => std::fs::read_to_string("/proc/sys/kernel/hostname")
            .map_err(|e| format!("the machine's name, from /proc/sys/kernel/hostname: {e}"))?,
    };
    let source = Source(format!(
        "claude-code.{}",
        machine.trim().to_ascii_lowercase()
    ));
    let probe = format!("{}/session:x", source.0);
    if probe.parse::<Thing>().map(|t| t.source) != Ok(source.clone()) {
        return Err(format!("`{}` cannot name a source", source.0));
    }
    let exe = std::env::current_exe().map_err(|e| format!("its own executable: {e}"))?;
    let bytes = std::fs::read(&exe).map_err(|e| format!("{}: {e}", exe.display()))?;
    let by = Performer::Code {
        name: "claude-code".into(),
        rules: RULES,
        build: BuildId::of(&bytes),
    };
    let shared = Arc::new(Shared {
        voice: opening.voice.clone(),
        source,
        said: AtomicU64::new(0),
        standing: Mutex::new(None),
    });
    let weak = Arc::downgrade(&shared);
    std::thread::spawn(move || import(&weak, &projects, &by));
    Ok(Arc::new(Transcripts(shared)))
}

struct Transcripts(Arc<Shared>);

/// What the set and its importer share.
struct Shared {
    voice: Arc<Voice>,
    source: Source,
    /// How many batches the importer has said: counted once each is
    /// stored, so a standing taken at a count knows of every batch up to
    /// it.
    said: AtomicU64,
    /// The newest standing the brain's rows gave, not yet taken.
    standing: Mutex<Option<Standing>>,
}

/// Where the record holds each log, or will, as of a count of batches
/// said.
struct Standing {
    said: u64,
    tails: BTreeMap<Thing, Prefix>,
    /// The logs with a batch on its way.
    pending: BTreeSet<Thing>,
}

impl ToolSet for Transcripts {
    fn describe(&self) -> limb::ToolSet {
        limb::ToolSet {
            name: SET.into(),
            instructions: Vec::new(),
            tools: Vec::new(),
            sight: Sight {
                reads: vec![Reads {
                    source: self.0.source.clone(),
                    every: EVERY,
                    folds_case: false,
                }],
            },
        }
    }

    /// Take where the record holds each log. The count is read first, so a
    /// batch said while this runs is newer than what it takes.
    fn apply(&self, rows: &Rows, _connected: bool) {
        let said = self.0.said.load(Ordering::SeqCst);
        let outside = self.0.voice.outside(rows);
        let ours = |thing: &Thing| thing.source == self.0.source;
        let standing = Standing {
            said,
            tails: (outside.tails.into_iter())
                .filter(|(thing, _)| ours(thing))
                .collect(),
            pending: outside.pending.into_iter().filter(ours).collect(),
        };
        *lock(&self.0.standing) = Some(standing);
    }

    fn run(&self, _call: &Running<'_>, report: &mut Report) -> Outcome {
        report.failed("The transcripts set has no tools.")
    }
}

/// A file's size and when it last changed: whether it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stat {
    len: u64,
    modified: SystemTime,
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
    /// The file as last read to its end, and where that left the log.
    done: Option<(Stat, Prefix)>,
    /// A last line not yet finished: where it starts, and the file's
    /// length then; and the same as of the sweep before.
    unfinished: Option<(u64, u64)>,
    unfinished_swept: Option<(u64, u64)>,
    /// What it could not take, by where in the file.
    lost: BTreeMap<u64, Not>,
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

/// Import for as long as the set is open.
fn import(shared: &Weak<Shared>, projects: &Path, by: &Performer) {
    let mut logs: BTreeMap<Thing, Log> = BTreeMap::new();
    let mut swept: Option<(Instant, bool)> = None;
    let mut standing: Option<Standing> = None;
    loop {
        std::thread::sleep(PASS);
        let Some(shared) = shared.upgrade() else {
            return;
        };
        if let Some(newer) = lock(&shared.standing).take() {
            standing = Some(newer);
        }
        // Until the brain's rows say where its record holds each log,
        // every log would be read from its start.
        if let Some(standing) = &standing {
            pass(&shared, projects, by, standing, &mut logs, &mut swept);
        }
    }
}

/// One look at every transcript, and a sweep when one is due.
fn pass(
    shared: &Shared,
    projects: &Path,
    by: &Performer,
    standing: &Standing,
    logs: &mut BTreeMap<Thing, Log>,
    swept: &mut Option<(Instant, bool)>,
) {
    let began = Instant::now();
    let mut counts = Counts::default();
    let files = sessions(projects, &shared.source);
    if let Ok(files) = &files {
        for (thing, path) in files {
            let log = logs.entry(thing.clone()).or_default();
            if let Err(e) = read(shared, by, standing, thing, path, log, &mut counts) {
                eprintln!("transcripts: {}: {e}", path.display());
            }
        }
    }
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
        eprintln!(
            "transcripts: {} lines read in {:.1} s, {} of Max's words, {} logs read again from the start, {} batches not taken, {} logs held; not his: {}",
            counts.lines,
            began.elapsed().as_secs_f64(),
            counts.sayings,
            counts.restarted,
            counts.untaken,
            counts.held,
            not
        );
    }
    let ok = files.is_ok();
    let due = swept.is_none_or(|(at, was)| at.elapsed() >= SWEEP || was != ok);
    if !due {
        return;
    }
    *swept = Some((Instant::now(), ok));
    let outcome = match files {
        Ok(_) => {
            let mut unread = BTreeMap::new();
            for (thing, log) in logs.iter_mut() {
                let record = standing.tails.get(thing).copied();
                if let (None, None, Some((base, upto))) = (&log.sent, log.held, log.ahead)
                    && base == record
                {
                    let tail = Fact::Tail(Tail {
                        thing: thing.clone(),
                        upto,
                        by: by.clone(),
                    });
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
                complete_since: None,
                confirmed: Default::default(),
                unread,
                withheld: Vec::new(),
            }
        }
        Err(e) => {
            outside::Outcome::Unseen(Unseen::Unreachable(format!("{}: {e}", projects.display())))
        }
    };
    shared.voice.say(Batch {
        facts: vec![Fact::Sweep(outside::Sweep {
            source: shared.source.clone(),
            outcome,
            by: by.clone(),
            account: None,
        })],
        values: Vec::new(),
    });
}

/// What of a log did not parse, as of this sweep, in counts by reason:
/// `None` for nothing. What the importer leaves out by its rules (an
/// injected block, a peer's message) is not here: the limb's log counts it.
fn malformed(log: &mut Log) -> Option<String> {
    let mut why: BTreeMap<String, u64> = BTreeMap::new();
    for not in log.lost.values() {
        if matches!(not, Not::Unparsed | Not::Time) {
            *why.entry(not.to_string()).or_default() += 1;
        }
    }
    if log.unfinished.is_some() && log.unfinished == log.unfinished_swept {
        why.insert("a last line left unfinished".into(), 1);
    }
    log.unfinished_swept = log.unfinished;
    let why: Vec<String> = why.iter().map(|(why, n)| format!("{why}: {n}")).collect();
    (!why.is_empty()).then(|| why.join("; "))
}

/// Each session's transcript: `<projects>/*/<session id>.jsonl`. A session
/// found in two projects is read from its longer file.
fn sessions(projects: &Path, source: &Source) -> io::Result<BTreeMap<Thing, PathBuf>> {
    let mut found: BTreeMap<Thing, (u64, PathBuf)> = BTreeMap::new();
    for project in std::fs::read_dir(projects)? {
        let project = project?.path();
        if !project.is_dir() {
            continue;
        }
        let entries = match std::fs::read_dir(&project) {
            Ok(entries) => entries,
            Err(e) => {
                eprintln!("transcripts: {}: {e}", project.display());
                continue;
            }
        };
        for entry in entries {
            let path = entry?.path();
            let Some(id) = (path.extension() == Some("jsonl".as_ref()))
                .then(|| path.file_stem()?.to_str())
                .flatten()
            else {
                continue;
            };
            let thing = Thing {
                source: source.clone(),
                kind: "session".into(),
                name: id.to_owned(),
            };
            let len = std::fs::metadata(&path).map_or(0, |m| m.len());
            if found.get(&thing).is_none_or(|(other, _)| *other < len) {
                found.insert(thing, (len, path));
            }
        }
    }
    Ok(found.into_iter().map(|(t, (_, p))| (t, p)).collect())
}

/// Read the complete lines of `path` past where the record holds the log,
/// and state the first batch of Max's words in them, with its watermark:
/// once the log's batch on its way, if any, has been taken or refused.
fn read(
    shared: &Shared,
    by: &Performer,
    standing: &Standing,
    thing: &Thing,
    path: &Path,
    log: &mut Log,
    counts: &mut Counts,
) -> io::Result<()> {
    let record = standing.tails.get(thing).copied();
    if let Some(sent) = &log.sent {
        if sent.said > standing.said || standing.pending.contains(thing) {
            return Ok(());
        }
        if record != Some(sent.upto) {
            counts.untaken += 1;
            if sent.entries > 1 {
                let until = log.cap.map_or(0, |(_, until)| until).max(sent.upto.len);
                log.cap = Some((sent.entries / 2, until));
            } else {
                eprintln!(
                    "transcripts: {thing}: held at its entry ending at byte {}, which the brain did not take",
                    sent.upto.len
                );
                log.held = Some(sent.upto);
            }
        }
        log.sent = None;
    }
    let file = File::open(path)?;
    let meta = file.metadata()?;
    let stat = Stat {
        len: meta.len(),
        modified: meta.modified()?,
    };
    if let Some(held) = log.held {
        if held.len <= stat.len && window(&file, held.len)? == held.last {
            counts.held += 1;
            return Ok(());
        }
        log.held = None;
    }
    let mut from = match log.ahead {
        Some((base, upto)) if base == record => upto,
        _ => record.unwrap_or_else(start),
    };
    if log.done == Some((stat, from)) {
        return Ok(());
    }
    if from.len > stat.len || window(&file, from.len)? != from.last {
        from = start();
        log.lost.clear();
        counts.restarted += 1;
    }
    let most = log.cap.map_or(BATCH_WORDS, |(n, _)| n);
    let mut lines = BufReader::new(&file);
    lines.seek(SeekFrom::Start(from.len))?;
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
            log.unfinished = Some((at, stat.len));
            break;
        }
        let begun = at;
        at += n as u64;
        counts.lines += 1;
        match claude::line(&line) {
            Ok(his) => {
                counts.sayings += 1;
                let bytes = Bytes(his.text.into_bytes());
                size += bytes.len();
                facts.push(Fact::Said(Said {
                    words: ValueId::of(&bytes),
                    at: his.at,
                    place: Place {
                        thing: thing.clone(),
                        entry: his.entry,
                        cwd: his.cwd,
                    },
                    by: by.clone(),
                }));
                values.push(bytes);
            }
            Err(not) => {
                if not.lost() {
                    log.lost.insert(begun, not.clone());
                }
                *counts.not.entry(not).or_default() += 1;
            }
        }
        if facts.len() >= most || size >= BATCH_BYTES {
            break;
        }
    }
    let upto = Prefix {
        len: at,
        last: window(&file, at)?,
    };
    if log.cap.is_some_and(|(_, until)| at >= until) {
        log.cap = None;
    }
    let entries = facts.len();
    if entries == 0 {
        log.ahead = (upto != record.unwrap_or_else(start)).then_some((record, upto));
    } else {
        facts.push(Fact::Tail(Tail {
            thing: thing.clone(),
            upto,
            by: by.clone(),
        }));
        values.sort_by_key(Bytes::id);
        values.dedup_by_key(|v| v.id());
        say(shared, log, upto, entries, Batch { facts, values });
    }
    if at == stat.len {
        log.done = Some((stat, upto));
    }
    Ok(())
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

/// The digest of the (up to) 64 KiB of `file` before `len`.
fn window(file: &File, len: u64) -> io::Result<Digest> {
    let from = len.saturating_sub(WINDOW);
    let mut bytes = vec![0; (len - from) as usize];
    file.read_exact_at(&mut bytes, from)?;
    Ok(Digest::of(&bytes))
}
