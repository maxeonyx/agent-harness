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
//! Claude Code moves files.
//!
//! **Where it resumes.** From the brain's own watermark for each log
//! ([`LimbRow::Tail`]), or a newer one this limb has said and the brain
//! has not yet included ([`harness_limb::Voice::unincluded`]); then only
//! if the 64 KiB before it still digest to the watermark's `last`, and
//! otherwise from the start, which adds no saying the record holds, since
//! sayings are a union keyed by when and what. A watermark the brain
//! refused, or lost to a restore, puts the log back where the record
//! holds it, and the lines after are read again. A refused batch is tried
//! again once, then not until the file changes.
//!
//! **What it states, and how often.** A batch for each run of up to 200 of
//! Max's entries or 1 MiB of his words. A log that grew with no words of
//! his moves its watermark only with the sweep, every five minutes, so
//! agents' work in a session costs the brain one record per log per sweep;
//! a restart reads at most that much again. The sweep says the source
//! could be read (`Read`, confirming no things: sessions have no
//! readings), or why not (`Unseen`).
//!
//! What it counts and prints on its limb's log is numbers only: never a
//! word of Max's, which lives only in values a redaction can purge.

mod claude;

use std::collections::BTreeMap;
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
use harness_core::limb::{self, LimbKey, LimbRow, Offer};
use harness_core::outside::{self, Performer, Prefix, Reads, Sight, Source, Tail, Thing, Unseen};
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
const RULES: u32 = 1;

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
        held: Mutex::new(None),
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
    /// How many batches the importer has begun to say: a count each
    /// watermark the brain holds is taken against, so the importer never
    /// takes one older than its own.
    said: AtomicU64,
    /// The newest watermarks the record holds or will, as of a count of
    /// batches said: the brain's, and those said that it has not yet
    /// included.
    held: Mutex<Option<Held>>,
}

struct Held {
    said: u64,
    tails: BTreeMap<Thing, Prefix>,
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
                }],
            },
        }
    }

    /// Take how far the record holds each log: the brain's watermark,
    /// overtaken by any this limb said that the brain has not included.
    /// The count is read first, so a batch said while this runs is newer
    /// than what it takes.
    fn apply(&self, rows: &Rows, _connected: bool) {
        let said = self.0.said.load(Ordering::SeqCst);
        let ours = |thing: &Thing| thing.source == self.0.source;
        let mut tails: BTreeMap<Thing, Prefix> = (rows.rows.iter())
            .filter_map(|(key, row)| match (key, row) {
                (LimbKey::Tail(thing), LimbRow::Tail(upto)) if ours(thing) => {
                    Some((thing.clone(), *upto))
                }
                _ => None,
            })
            .collect();
        for batch in self.0.voice.unincluded(rows) {
            for fact in batch.facts {
                if let Fact::Tail(tail) = fact
                    && ours(&tail.thing)
                {
                    tails.insert(tail.thing, tail.upto);
                }
            }
        }
        *lock(&self.0.held) = Some(Held { said, tails });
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
struct Log {
    /// Where the record holds it, or will once what was said is included.
    stated: Option<Prefix>,
    /// How far this instance has read it: past `stated` only over lines
    /// with no words of Max's.
    read: Prefix,
    /// The count of batches as of the newest this log said: 0 for none.
    said: u64,
    /// The file as last read to its end, when nothing has moved since.
    done: Option<Stat>,
    /// The file as it was when the record last went back on this log: a
    /// second time at the same file, the log waits for the file to change.
    retried: Option<Stat>,
    held: Option<Stat>,
}

impl Log {
    fn new(stated: Option<Prefix>) -> Log {
        Log {
            stated,
            read: stated.unwrap_or_else(start),
            said: 0,
            done: None,
            retried: None,
            held: None,
        }
    }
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
}

/// Import for as long as the set is open.
fn import(shared: &Weak<Shared>, projects: &Path, by: &Performer) {
    let mut logs: BTreeMap<Thing, Log> = BTreeMap::new();
    let mut swept: Option<(Instant, bool)> = None;
    let mut heard = false;
    loop {
        std::thread::sleep(PASS);
        let Some(shared) = shared.upgrade() else {
            return;
        };
        if let Some(held) = lock(&shared.held).take() {
            take(&mut logs, held);
            heard = true;
        }
        // Until the brain's rows say where its record holds each log,
        // every log would be read from its start.
        if heard {
            pass(&shared, projects, by, &mut logs, &mut swept);
        }
    }
}

/// Take how far the record holds each log, for each log whose own newest
/// batch the record had begun to hear of then. A log the record holds
/// less of than this instance said goes back to it.
fn take(logs: &mut BTreeMap<Thing, Log>, held: Held) {
    for (thing, log) in logs.iter_mut() {
        if log.said != 0 && log.said >= held.said {
            continue;
        }
        let now = held.tails.get(thing).copied();
        if now == log.stated {
            continue;
        }
        if log.stated.is_some() {
            if log.retried.is_some() && log.retried == log.done {
                log.held = log.done;
            }
            log.retried = log.done;
        }
        log.stated = now;
        log.read = now.unwrap_or_else(start);
        log.done = None;
    }
    for (thing, upto) in held.tails {
        logs.entry(thing).or_insert_with(|| Log::new(Some(upto)));
    }
}

/// One look at every transcript, and a sweep when one is due.
fn pass(
    shared: &Shared,
    projects: &Path,
    by: &Performer,
    logs: &mut BTreeMap<Thing, Log>,
    swept: &mut Option<(Instant, bool)>,
) {
    let began = Instant::now();
    let mut counts = Counts::default();
    let files = sessions(projects, &shared.source);
    if let Ok(files) = &files {
        for (thing, path) in files {
            let log = logs.entry(thing.clone()).or_insert_with(|| Log::new(None));
            if let Err(e) = read(shared, by, thing, path, log, &mut counts) {
                eprintln!("transcripts: {}: {e}", path.display());
            }
        }
    }
    if counts.sayings > 0 || began.elapsed() > Duration::from_secs(1) {
        let not: Vec<String> = (counts.not.iter())
            .map(|(why, n)| format!("{why} {n}"))
            .collect();
        let not = if not.is_empty() {
            "none".to_owned()
        } else {
            not.join(", ")
        };
        eprintln!(
            "transcripts: {} lines read in {:.1} s, {} of Max's words, {} logs read again from the start; not his: {}",
            counts.lines,
            began.elapsed().as_secs_f64(),
            counts.sayings,
            counts.restarted,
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
            for (thing, log) in logs.iter_mut() {
                if log.stated != Some(log.read) {
                    let tail = Fact::Tail(Tail {
                        thing: thing.clone(),
                        upto: log.read,
                        by: by.clone(),
                    });
                    say(shared, log, Vec::new(), vec![tail]);
                }
            }
            outside::Outcome::Read {
                confirmed: Default::default(),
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
        })],
        values: Vec::new(),
    });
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

/// Read the complete lines of `path` past `log.read`, stating Max's words
/// in batches, each with its watermark.
fn read(
    shared: &Shared,
    by: &Performer,
    thing: &Thing,
    path: &Path,
    log: &mut Log,
    counts: &mut Counts,
) -> io::Result<()> {
    let file = File::open(path)?;
    let meta = file.metadata()?;
    let stat = Stat {
        len: meta.len(),
        modified: meta.modified()?,
    };
    if log.done == Some(stat) || log.held == Some(stat) {
        return Ok(());
    }
    log.held = None;
    let mut from = log.read;
    if from.len > stat.len || window(&file, from.len)? != from.last {
        from = start();
        counts.restarted += 1;
    }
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
        // A line still being written ends no read.
        if n == 0 || line.last() != Some(&b'\n') {
            break;
        }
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
            Err(not) => *counts.not.entry(not).or_default() += 1,
        }
        if facts.len() >= BATCH_WORDS || size >= BATCH_BYTES {
            let upto = Prefix {
                len: at,
                last: window(&file, at)?,
            };
            state(shared, by, thing, log, upto, &mut facts, &mut values);
            size = 0;
        }
    }
    let upto = Prefix {
        len: at,
        last: window(&file, at)?,
    };
    if facts.is_empty() {
        log.read = upto;
    } else {
        state(shared, by, thing, log, upto, &mut facts, &mut values);
    }
    if at == stat.len {
        log.done = Some(stat);
    }
    Ok(())
}

/// State the sayings in `facts` with the watermark `upto` that passes
/// them, in one batch.
fn state(
    shared: &Shared,
    by: &Performer,
    thing: &Thing,
    log: &mut Log,
    upto: Prefix,
    facts: &mut Vec<Fact>,
    values: &mut Vec<Bytes>,
) {
    let mut facts = std::mem::take(facts);
    facts.push(Fact::Tail(Tail {
        thing: thing.clone(),
        upto,
        by: by.clone(),
    }));
    let mut values = std::mem::take(values);
    values.sort_by_key(Bytes::id);
    values.dedup_by_key(|v| v.id());
    say(shared, log, values, facts);
}

/// Say one batch for `log`, whose last fact is its watermark, and take
/// that watermark as where the record holds it.
fn say(shared: &Shared, log: &mut Log, values: Vec<Bytes>, facts: Vec<Fact>) {
    let Some(Fact::Tail(tail)) = facts.last() else {
        return;
    };
    let upto = tail.upto;
    log.said = shared.said.fetch_add(1, Ordering::SeqCst) + 1;
    shared.voice.say(Batch { facts, values });
    log.stated = Some(upto);
    log.read = upto;
}

/// The digest of the (up to) 64 KiB of `file` before `len`.
fn window(file: &File, len: u64) -> io::Result<Digest> {
    let from = len.saturating_sub(WINDOW);
    let mut bytes = vec![0; (len - from) as usize];
    file.read_exact_at(&mut bytes, from)?;
    Ok(Digest::of(&bytes))
}
