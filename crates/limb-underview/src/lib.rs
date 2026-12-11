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
//! - a reading that ends each item the brain holds open and the streams no
//!   longer hold open: kind `done` is done, and an item gone from its
//!   stream is closed, as underview closes it. Its words are the last ones
//!   this set read, kept in its state directory;
//! - one [`Sweep`] confirming everything it read, at the version it found.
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
//! | `item-state.json`'s `since` | since: when its current move began |
//! | `updated` | when it changed |
//!
//! A stream that cannot be read or parsed makes the pass a [`Sweep`] that
//! saw nothing ([`Unseen`]), so no item ends by the reader failing.
//!
//! Offered as `underview={"dir": PATH, "source": "underview.HOST",
//! "every": MS, "zone": "+13:00"}`; `every` defaults to thirty seconds and
//! `zone`, the zone its days are in, to UTC.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use harness_core::build::BuildId;
use harness_core::call::Outcome as CallOutcome;
use harness_core::fact::{Batch, Fact};
use harness_core::id::{Timestamp, ValueId};
use harness_core::limb::{self, LimbKey, LimbRow, Offer};
use harness_core::outside::{
    Ended, Handle, Outcome, Party, Performer, Reading, Reads, Says, Sight, Source, Sweep, Thing,
    Unseen,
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
        kept: opening.state.join("last.json"),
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
    /// The last words read of each open item, so an item gone from its
    /// stream ends with them.
    kept: PathBuf,
}

impl Reader {
    fn run(&self) {
        let mut last: BTreeMap<Thing, Says> = std::fs::read(&self.kept)
            .ok()
            .and_then(|b| serde_json::from_slice::<Vec<(Thing, Says)>>(&b).ok())
            .map_or_else(BTreeMap::new, |pairs| pairs.into_iter().collect());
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
                Ok(read) => self.state(read, &watched, &mut last),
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
    /// that changed, and each held one that ended. What it confirms.
    fn state(
        &self,
        read: BTreeMap<Thing, (Says, Option<Timestamp>)>,
        watched: &BTreeMap<Thing, Option<ValueId>>,
        last: &mut BTreeMap<Thing, Says>,
    ) -> Outcome {
        let mut batch = Batch {
            facts: Vec::new(),
            values: Vec::new(),
        };
        let mut confirmed = BTreeMap::new();
        let gone: Vec<_> = (watched.iter())
            .filter(|(thing, held)| held.is_some() && !read.contains_key(*thing))
            .map(|(thing, _)| (thing.clone(), (closed(thing, last.get(thing)), None)))
            .collect();
        for (thing, (says, changed_at)) in read.into_iter().chain(gone) {
            let held = watched.get(&thing).copied().flatten();
            if says.ended.is_some() && held.is_none() {
                // Ended before the brain ever held it open: nothing to end.
                continue;
            }
            let Ok(bytes) = serde_json::to_vec(&says) else {
                continue;
            };
            let id = ValueId::of(&bytes);
            confirmed.insert(thing.clone(), id);
            match says.ended {
                Some(_) => last.remove(&thing),
                None => last.insert(thing.clone(), says),
            };
            if held == Some(id) {
                continue;
            }
            batch.facts.push(Fact::Reading(Reading {
                thing,
                says: id,
                changed_at,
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
            let pairs: Vec<_> = last.iter().collect();
            if let Err(why) = serde_json::to_vec(&pairs)
                .map_err(|e| e.to_string())
                .and_then(|b| std::fs::write(&self.kept, b).map_err(|e| e.to_string()))
            {
                eprintln!("underview: {}: {why}", self.kept.display());
            }
            self.voice.say(batch);
        }
        Outcome::Read {
            confirmed,
            unread: BTreeMap::new(),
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
    updated: Option<String>,
}

/// `item-state.json`: since when each open item has been as it is.
#[derive(Deserialize)]
struct Kept {
    since: Option<String>,
}

/// Every item of every stream, with when it changed.
fn read(settings: &Settings) -> Result<BTreeMap<Thing, (Says, Option<Timestamp>)>, Unseen> {
    let dir = settings.dir.join("streams");
    let unreachable =
        |p: &Path, e: std::io::Error| Unseen::Unreachable(format!("{}: {e}", p.display()));
    let malformed = |p: &Path, e: String| Unseen::Malformed(format!("{}: {e}", p.display()));
    let state = settings.dir.join("item-state.json");
    let kept: BTreeMap<String, Kept> = match std::fs::read(&state) {
        Ok(bytes) => {
            serde_json::from_slice(&bytes).map_err(|e| malformed(&state, e.to_string()))?
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
        Err(e) => return Err(unreachable(&state, e)),
    };
    let mut found = BTreeMap::new();
    for entry in std::fs::read_dir(&dir).map_err(|e| unreachable(&dir, e))? {
        let path = entry.map_err(|e| unreachable(&dir, e))?.path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let bytes = std::fs::read(&path).map_err(|e| unreachable(&path, e))?;
        let stream: Stream =
            serde_json::from_slice(&bytes).map_err(|e| malformed(&path, e.to_string()))?;
        for item in stream.items {
            let key = format!("{}/{}", stream.id, item.id);
            let since = kept.get(&key).and_then(|k| k.since.as_deref());
            let says = says(settings, &item, since)
                .map_err(|e| malformed(&path, format!("{key}: {e}")))?;
            let changed_at = item.updated.as_deref().map(Timestamp::iso).transpose();
            let changed_at = changed_at.map_err(|e| malformed(&path, format!("{key}: {e}")))?;
            let thing = Thing {
                source: settings.source.clone(),
                kind: "item".into(),
                name: key,
            };
            found.insert(thing, (says, changed_at));
        }
    }
    Ok(found)
}

/// What one item says: the table in this crate's doc.
fn says(settings: &Settings, item: &Item, since: Option<&str>) -> Result<Says, String> {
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
        since: since.map(Timestamp::iso).transpose()?,
    })
}

/// An item the streams no longer hold: closed, with the last words read of
/// it, or with only its name if this set never read it.
fn closed(thing: &Thing, last: Option<&Says>) -> Says {
    let name = thing.name.rsplit('/').next().unwrap_or(&thing.name);
    let says = last.cloned().unwrap_or_else(|| Says {
        name: name.into(),
        title: name.into(),
        url: None,
        state: String::new(),
        whose: Party::Nobody,
        parties: Vec::new(),
        failing: false,
        ended: None,
        due: None,
        not_before: None,
        details: Vec::new(),
        about: None,
        waits: Vec::new(),
        since: None,
    });
    Says {
        state: "closed".into(),
        whose: Party::Nobody,
        ended: Some(Ended::Done(None)),
        ..says
    }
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
