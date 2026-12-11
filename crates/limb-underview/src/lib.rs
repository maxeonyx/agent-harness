//! The `underview` tool set: code that reads the items of underview's
//! streams into the brain's record, with no agent and no model.
//!
//! Underview keeps Max's work as streams, one JSON file each under
//! `DIR/streams/`, every stream a list of items whose `move` says whose
//! it is. This set reads them; it never writes under `DIR`. While the
//! brain grants it its source, every `every` milliseconds it reads every
//! stream and states, in one batch:
//!
//! - a [`Reading`] of each open item, as the thing
//!   `<source>/item:<stream>/<id>`, whose [`Says`] differs from the version
//!   in the limb's watch row;
//! - a reading that ends each item the brain holds open whose kind is now
//!   `done`: underview's own word that it is done;
//! - one [`Sweep`] confirming everything it read, at the version it found,
//!   and naming each held item it could not read ([`Unread`]).
//!
//! Gone from its stream is never done (agents edit these files, and an
//! item can vanish in a rewrite): an item missing from a stream that read
//! whole is [`Unread::NotFound`], and an item whose stream file is gone or
//! does not parse is [`Unread::Unreachable`]. Either keeps its line, marked
//! since when, until it is read again or Max lets it go.
//!
//! An item whose url is a pull request on GitHub stands for it
//! ([`Says::about`]): what Max owes is keyed by the pull request, and once
//! GitHub's reader holds it, GitHub's reading decides.
//!
//! What an item says:
//!
//! | underview | [`Says`] |
//! |---|---|
//! | `move`: `max` | whose: [`Party::Max`] |
//! | `move`: `event` | whose: Max, not before `starts` |
//! | `move`: `agent` | whose: [`Party::Outside`] `agent` |
//! | `move`: a person's name | whose: [`Party::Person`] on this source |
//! | `move`: `blocked`, or none | whose: [`Party::Nobody`] |
//! | `due`, `starts` (days) | due at the day's end, not before its start, in `zone` |
//!
//! The files' own times (`updated`, `item-state.json`'s `since`) are not
//! read: agents write these files, and a line's age orders what Max owes,
//! so an item's age is when the brain first read it.
//!
//! A streams directory that cannot be read makes the pass a [`Sweep`] that
//! saw nothing ([`Unseen`]). An item that does not parse (a day that is not
//! a day) is that item's [`Unread::Malformed`], and the rest of its stream
//! stands.
//!
//! It keeps nothing of its own: what it has stated is the brain's watch
//! row, so a kill mid-pass is a pass not finished, and the next one states
//! what the brain does not hold.
//!
//! Offered as `underview={"dir": PATH, "source": "underview.HOST",
//! "every": MS, "zone": "+13:00"}`; `every` defaults to thirty seconds and
//! `zone`, the zone its days are in, to UTC.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use harness_core::build::BuildId;
use harness_core::call::Outcome as CallOutcome;
use harness_core::fact::{Batch, Fact};
use harness_core::id::{Timestamp, ValueId};
use harness_core::limb::{self, LimbKey, LimbRow, Offer};
use harness_core::outside::{
    Ended, Handle, Outcome, Party, Performer, Reading, Reads, Says, Sight, Source, Sweep, Thing,
    Unread, Unseen,
};
use harness_core::resource::{ResourceKey, Version};
use harness_core::value::Bytes;
use harness_limb::{Opening, Report, Rows, Running, ToolSet, Voice, lock};
use serde::Deserialize;

/// The set's name in a limb's offers.
pub const SET: &str = "underview";

/// The version of the rules turning an item into [`Says`].
const RULES: u32 = 1;

const DAY: i64 = 86_400_000;

#[derive(Clone, Deserialize)]
struct Settings {
    dir: PathBuf,
    source: Source,
    #[serde(default = "every")]
    every: u64,
    #[serde(default = "utc")]
    zone: String,
}

fn every() -> u64 {
    30_000
}

fn utc() -> String {
    "Z".into()
}

fn settings(config: &str) -> Result<Settings, String> {
    let settings: Settings =
        serde_json::from_str(config).map_err(|e| format!("its settings: {e}"))?;
    day("2000-01-01", &settings.zone, false).map_err(|e| format!("its zone: {e}"))?;
    Ok(settings)
}

pub fn open(offer: &Offer, opening: &Opening) -> Result<Arc<dyn ToolSet>, String> {
    let settings = settings(&offer.config)?;
    let exe = std::env::current_exe().map_err(|e| format!("its own executable: {e}"))?;
    let bytes = std::fs::read(&exe).map_err(|e| format!("{}: {e}", exe.display()))?;
    let shared = Arc::new(Shared {
        inner: Mutex::new(Inner {
            settings,
            watched: None,
            woken: false,
            stopped: false,
        }),
        wake: Condvar::new(),
    });
    let reader = Reader {
        shared: Arc::clone(&shared),
        voice: Arc::clone(&opening.voice),
        by: Performer::Code {
            name: SET.into(),
            rules: RULES,
            build: BuildId::of(&bytes),
        },
    };
    std::thread::spawn(move || reader.run());
    Ok(Arc::new(Underview {
        shared,
        voice: Arc::clone(&opening.voice),
    }))
}

struct Shared {
    inner: Mutex<Inner>,
    wake: Condvar,
}

struct Inner {
    settings: Settings,
    /// The items the brain holds open, each with the version of the reading
    /// it holds; `None` until the brain's rows first arrive.
    watched: Option<BTreeMap<Thing, Option<ValueId>>>,
    /// Read now, not at the next pass: the settings or what the brain
    /// holds changed.
    woken: bool,
    stopped: bool,
}

impl Shared {
    fn wake(&self, then: impl FnOnce(&mut Inner)) {
        then(&mut lock(&self.inner));
        self.wake.notify_all();
    }
}

struct Underview {
    shared: Arc<Shared>,
    voice: Arc<Voice>,
}

impl ToolSet for Underview {
    fn describe(&self) -> limb::ToolSet {
        let settings = &lock(&self.shared.inner).settings;
        limb::ToolSet {
            name: SET.into(),
            instructions: Vec::new(),
            tools: Vec::new(),
            sight: Sight {
                reads: vec![Reads {
                    source: settings.source.clone(),
                    // A pass every `every`, and a minute to run it in.
                    every: settings.every + 60_000,
                    folds_case: false,
                }],
            },
        }
    }

    fn define(&self, config: &str) -> Result<(), String> {
        let settings = settings(config)?;
        self.shared.wake(|inner| {
            inner.settings = settings;
            inner.woken = true;
        });
        self.voice.redescribe(self.describe(), Vec::new());
        Ok(())
    }

    fn apply(&self, rows: &Rows, _connected: bool) {
        let source = lock(&self.shared.inner).settings.source.clone();
        let mut watched = BTreeMap::new();
        if let Some(LimbRow::Watch { known }) = rows.rows.get(&LimbKey::Watch) {
            for observation in known {
                if let ResourceKey::Outside(thing) = &observation.resource
                    && thing.source == source
                {
                    let held = match observation.version {
                        Version::Is(digest) => Some(ValueId(digest)),
                        Version::Gone => None,
                    };
                    watched.insert(thing.clone(), held);
                }
            }
        }
        self.shared.wake(|inner| {
            inner.woken |= inner.watched.as_ref() != Some(&watched);
            inner.watched = Some(watched);
        });
    }

    fn run(&self, _call: &Running<'_>, report: &mut Report) -> CallOutcome {
        report.failed("The underview set has no tools.")
    }

    fn close(&self) {
        self.shared.wake(|inner| inner.stopped = true);
    }
}

impl Drop for Underview {
    fn drop(&mut self) {
        self.close();
    }
}

/// The reading thread.
struct Reader {
    shared: Arc<Shared>,
    voice: Arc<Voice>,
    by: Performer,
}

impl Reader {
    fn run(&self) {
        loop {
            let (settings, watched) = {
                let mut inner = lock(&self.shared.inner);
                while inner.watched.is_none() && !inner.stopped {
                    inner = (self.shared.wake.wait(inner)).unwrap_or_else(|e| e.into_inner());
                }
                if inner.stopped {
                    return;
                }
                (
                    inner.settings.clone(),
                    inner.watched.clone().unwrap_or_default(),
                )
            };
            let outcome = match read(&settings) {
                Ok(read) => self.state(read, &watched),
                Err(why) => Outcome::Unseen(why),
            };
            if let Outcome::Unseen(why) = &outcome {
                eprintln!("underview: {why:?}");
            }
            self.voice.say(Batch {
                facts: vec![self.sweep(&settings.source, outcome)],
                values: Vec::new(),
            });
            let next = Instant::now() + Duration::from_millis(settings.every);
            let mut inner = lock(&self.shared.inner);
            inner.woken = false;
            while !inner.woken && !inner.stopped {
                let left = next.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                inner = (self.shared.wake.wait_timeout(inner, left))
                    .map_or_else(|e| e.into_inner().0, |(g, _)| g);
            }
        }
    }

    /// States the readings of one pass, before its sweep: each open item
    /// that changed, and each held one that is done. What it confirms, and
    /// each held item it could not read.
    fn state(&self, read: Read, watched: &BTreeMap<Thing, Option<ValueId>>) -> Outcome {
        let mut batch = Batch {
            facts: Vec::new(),
            values: Vec::new(),
        };
        let mut confirmed = BTreeMap::new();
        let mut unread = BTreeMap::new();
        for (thing, held) in watched {
            if held.is_some() && !read.items.contains_key(thing) {
                unread.insert(thing.clone(), read.why_missing(thing));
            }
        }
        for (thing, says) in read.items {
            let held = watched.get(&thing).copied().flatten();
            let says = match says {
                Ok(says) => says,
                Err(why) => {
                    if held.is_some() {
                        unread.insert(thing, Unread::Malformed(why));
                    }
                    continue;
                }
            };
            if says.ended.is_some() && held.is_none() {
                // Ended before the brain ever held it open: nothing to end.
                continue;
            }
            let Ok(bytes) = serde_json::to_vec(&says) else {
                continue;
            };
            let id = ValueId::of(&bytes);
            confirmed.insert(thing.clone(), id);
            if held == Some(id) {
                continue;
            }
            batch.facts.push(Fact::Reading(Reading {
                thing,
                says: id,
                changed_at: None,
                by: self.by.clone(),
            }));
            batch.values.push(Bytes(bytes));
        }
        if !batch.facts.is_empty() {
            eprintln!(
                "underview: {} items changed of {}",
                batch.facts.len(),
                confirmed.len()
            );
            self.voice.say(batch);
        }
        Outcome::Read {
            complete_since: None,
            confirmed,
            unread,
            withheld: Vec::new(),
        }
    }

    fn sweep(&self, source: &Source, outcome: Outcome) -> Fact {
        Fact::Sweep(Sweep {
            source: source.clone(),
            outcome,
            by: self.by.clone(),
            account: None,
        })
    }
}

/// One stream file, as far as this set reads it.
#[derive(Deserialize)]
struct Stream {
    id: String,
    #[serde(default)]
    items: Vec<Item>,
}

#[derive(Deserialize)]
struct Item {
    id: String,
    kind: String,
    title: String,
    url: Option<String>,
    #[serde(rename = "move")]
    mover: Option<String>,
    due: Option<String>,
    starts: Option<String>,
}

/// What one pass read: every item of every stream that parsed, each with
/// what it says or why it does not parse, the streams read whole, and the
/// files that could not be read.
struct Read {
    items: BTreeMap<Thing, Result<Says, String>>,
    streams: BTreeSet<String>,
    failed: Vec<String>,
}

impl Read {
    /// Why a held item is not among those read: gone from a stream that
    /// read whole, or its stream not read.
    fn why_missing(&self, thing: &Thing) -> Unread {
        let stream = thing.name.split_once('/').map_or("", |(s, _)| s);
        if self.streams.contains(stream) {
            Unread::NotFound
        } else if self.failed.is_empty() {
            Unread::Unreachable(format!("no stream file holds the stream {stream:?}"))
        } else {
            Unread::Unreachable(self.failed.join("; "))
        }
    }
}

/// Every item of every stream. Only the directory itself failing is the
/// whole pass's failure; a file that fails is its own items' only.
fn read(settings: &Settings) -> Result<Read, Unseen> {
    let dir = settings.dir.join("streams");
    let mut read = Read {
        items: BTreeMap::new(),
        streams: BTreeSet::new(),
        failed: Vec::new(),
    };
    let entries = std::fs::read_dir(&dir)
        .map_err(|e| Unseen::Unreachable(format!("{}: {e}", dir.display())))?;
    for entry in entries {
        let path = match entry {
            Ok(entry) => entry.path(),
            Err(e) => return Err(Unseen::Unreachable(format!("{}: {e}", dir.display()))),
        };
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let stream = std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| serde_json::from_slice::<Stream>(&bytes).map_err(|e| e.to_string()));
        let stream = match stream {
            Ok(stream) => stream,
            Err(why) => {
                read.failed.push(format!("{}: {why}", path.display()));
                continue;
            }
        };
        for item in stream.items {
            let key = format!("{}/{}", stream.id, item.id);
            let thing = Thing {
                source: settings.source.clone(),
                kind: "item".into(),
                name: key,
            };
            read.items.insert(thing, says(settings, &item));
        }
        read.streams.insert(stream.id);
    }
    Ok(read)
}

/// What one item says: the table in this crate's doc.
fn says(settings: &Settings, item: &Item) -> Result<Says, String> {
    let handle = |name: &str| Handle {
        source: settings.source.clone(),
        name: name.into(),
    };
    let whose = match item.mover.as_deref() {
        Some("max" | "event") => Party::Max,
        Some("agent") => Party::Outside(handle("agent")),
        Some("blocked") | None => Party::Nobody,
        Some(name) => Party::Person(handle(name)),
    };
    let state = match &item.mover {
        Some(mover) => format!("{}, move: {mover}", item.kind),
        None => item.kind.clone(),
    };
    let on = |date: &Option<String>, end| {
        (date.as_deref())
            .map(|d| day(d, &settings.zone, end))
            .transpose()
    };
    Ok(Says {
        name: item.id.clone(),
        title: item.title.clone(),
        url: item.url.clone(),
        state,
        whose,
        parties: Vec::new(),
        failing: false,
        ended: (item.kind == "done").then_some(Ended::Done(None)),
        due: on(&item.due, true)?,
        not_before: on(&item.starts, false)?,
        details: Vec::new(),
        about: item.url.as_deref().and_then(pull_request),
        waits: Vec::new(),
        since: None,
    })
}

/// A time (`2026-12-03T10:00:00+13:00`), or a day (`2026-12-01`) in
/// `zone` (`Z`, `+13:00`): its start, or with `end` its end.
fn day(date: &str, zone: &str, end: bool) -> Result<Timestamp, String> {
    if date.contains('T') {
        return Timestamp::iso(date);
    }
    let start = Timestamp::iso(&format!("{date}T00:00:00{zone}"))?;
    Ok(Timestamp(start.0 + if end { DAY } else { 0 }))
}

/// The pull request a GitHub url names, as GitHub's reader names it.
fn pull_request(url: &str) -> Option<Thing> {
    let path = url.strip_prefix("https://github.com/")?;
    let mut parts = path.split('/');
    let (owner, repo, pull, number) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    let number = number.split(['#', '?']).next()?;
    (pull == "pull" && number.bytes().all(|b| b.is_ascii_digit()) && !number.is_empty()).then(
        || Thing {
            source: Source("github.com".into()),
            kind: "pr".into(),
            name: format!("{owner}/{repo}#{number}").to_ascii_lowercase(),
        },
    )
}
