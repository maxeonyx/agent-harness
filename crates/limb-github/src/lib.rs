//! The `github` tool set: code that reads Max's pull requests from GitHub
//! into the brain's record, with no agent and no model.
//!
//! It has no tools. Its description offers to read `github.com`
//! ([`Sight`]), and while the brain grants it that source it keeps the
//! record current:
//!
//! - **Change detection.** Every minute (GitHub's `X-Poll-Interval`) it
//!   polls the account's notifications with `If-Modified-Since`; a 304
//!   costs no rate limit and says nothing about any one pull request.
//! - **The projection.** One GraphQL query reads every watched pull
//!   request, and those its searches find (by default Max's open ones and
//!   the open ones asking his review). A watched one GitHub answers null
//!   for (deleted, or hidden from this account) is read as ended `Gone`;
//!   any other part of an answer that could not be read fails the pass. It runs when change detection
//!   fires, when the brain names a pull request it has not read, at once
//!   after a pass that could not read GitHub, and every ten minutes
//!   regardless, since a notification announces no approval.
//! - **What it states.** In one batch, a [`Reading`] of each pull request
//!   whose [`harness_core::outside::Says`] differs from the version in the
//!   limb's watch row, with GitHub's `updatedAt` as when it changed (the
//!   brain refuses one older than it holds), and one [`Sweep`] confirming
//!   every pull request the projection returned, at the version it found,
//!   with the account it read as. A pass that cannot read GitHub states an
//!   `Unseen` sweep instead and nothing else, and tries again in ten
//!   minutes (or at a rate limit's reset, or as soon as its settings
//!   change).
//!
//! Until the limb runtime lays the set's own unincluded facts over its
//! rows, a reading restated in the moment before the brain's rows show the
//! last one is refused as `Unchanged`, which changes nothing.
//!
//! ```mermaid
//! flowchart LR
//!   rows[watch row: things at the versions held] --> set
//!   n[GET /notifications, If-Modified-Since] -->|200| p
//!   t[every 10 min, a new thing, after Unseen] --> p
//!   p[one GraphQL projection] --> set[rules.rs: Says per PR]
//!   set -->|Reading where Says differs| rec[(brain)]
//!   set -->|Sweep: confirmed, account| rec
//!   n -->|401, 403, rate limit, network| u[Sweep: Unseen] --> rec
//! ```
//!
//! The token is the output of a command (`gh auth token` by default),
//! run before each pass, so signing in again with `gh` is picked up
//! without a restart. It goes only into the `Authorization` header.
//!
//! Offered as `github={"searches": [...], "token": [...], "every": MS}`,
//! every field optional.

mod api;
mod rules;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use harness_core::build::BuildId;
use harness_core::call::Outcome as CallOutcome;
use harness_core::fact::{Batch, Fact};
use harness_core::id::{Timestamp, ValueId};
use harness_core::limb::{self, LimbKey, LimbRow, Offer};
use harness_core::outside::{
    Detail, Handle, Outcome, Performer, Reading, Reads, Says, Sight, Source, Sweep, Thing, Unseen,
};
use harness_core::resource::{ResourceKey, Version};
use harness_core::value::Bytes;
use harness_limb::{Opening, Report, Rows, Running, ToolSet, Voice, lock, now};
use harness_runtime::Cancel;
use rustls::ClientConfig;
use serde::Deserialize;
use serde_json::{Value, json};

use api::Api;
use rules::{FRAGMENT, Pr, RULES, SOURCE, gone};

/// The set's name in a limb's offers.
pub const SET: &str = "github";

/// How long after a pass that could not read GitHub it tries again.
const RETRY: Duration = Duration::from_secs(600);
/// How long between notification polls until GitHub says.
const POLL: Duration = Duration::from_secs(60);
/// Watched pull requests per GraphQL query, so one query stays well
/// inside GitHub's node limit.
const PER_QUERY: usize = 50;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Settings {
    /// GitHub searches whose pull requests are read besides those the
    /// brain watches.
    searches: Vec<String>,
    /// The command that prints the token on stdout.
    token: Vec<String>,
    /// How often every watched pull request is read again, whatever the
    /// notifications say, in milliseconds.
    every: u64,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            searches: vec![
                "is:pr is:open archived:false author:@me".into(),
                "is:pr is:open archived:false review-requested:@me".into(),
            ],
            token: vec!["gh".into(), "auth".into(), "token".into()],
            every: 600_000,
        }
    }
}

/// Open the set, and start reading on a thread of its own. The limb's
/// runtime holds what it says until the limb has described itself.
pub fn open(offer: &Offer, opening: &Opening) -> Result<Arc<dyn ToolSet>, String> {
    let settings: Settings = harness_limb::settings(&offer.config)?;
    let exe = std::env::current_exe().map_err(|e| format!("its own executable: {e}"))?;
    let bytes = std::fs::read(&exe).map_err(|e| format!("{}: {e}", exe.display()))?;
    let by = Performer::Code {
        name: SET.into(),
        rules: RULES,
        build: BuildId::of(&bytes),
    };
    let tls = harness_provider::tls().map_err(|e| e.to_string())?;
    let shared = Arc::new(Shared {
        inner: Mutex::new(Inner {
            settings,
            watched: None,
            woken: false,
            read: BTreeSet::new(),
            stopped: false,
        }),
        wake: Condvar::new(),
        cancel: Cancel::new(),
    });
    let reader = Reader {
        shared: Arc::clone(&shared),
        voice: Arc::clone(&opening.voice),
        tls,
        by,
    };
    std::thread::spawn(move || reader.run());
    Ok(Arc::new(Github {
        shared,
        voice: Arc::clone(&opening.voice),
    }))
}

/// What the set and its reading thread share.
struct Shared {
    inner: Mutex<Inner>,
    wake: Condvar,
    /// Cuts a request in flight when the set closes.
    cancel: Cancel,
}

struct Inner {
    settings: Settings,
    /// The pull requests the brain watches, each with the reading it
    /// holds; `None` until the brain's rows first arrive.
    watched: Option<BTreeMap<Thing, Option<Held>>>,
    /// Read now: the settings changed, or the brain named a pull request
    /// it has not read.
    woken: bool,
    /// What the last projection returned.
    read: BTreeSet<Thing>,
    stopped: bool,
}

impl Shared {
    fn wake(&self, then: impl FnOnce(&mut Inner)) {
        then(&mut lock(&self.inner));
        self.wake.notify_all();
    }

    fn stop(&self) {
        self.wake(|inner| inner.stopped = true);
        self.cancel.now();
    }
}

/// The reading the brain holds of a watched pull request.
#[derive(Clone)]
struct Held {
    id: ValueId,
    /// What it says, where the brain shipped its bytes.
    says: Option<Says>,
}

struct Github {
    shared: Arc<Shared>,
    voice: Arc<Voice>,
}

fn sight(settings: &Settings) -> Sight {
    Sight {
        reads: vec![Reads {
            source: Source(SOURCE.into()),
            // A projection every `every`, and a minute to run it in.
            every: settings.every + 60_000,
            folds_case: true,
        }],
    }
}

impl ToolSet for Github {
    fn describe(&self) -> limb::ToolSet {
        limb::ToolSet {
            name: SET.into(),
            instructions: Vec::new(),
            tools: Vec::new(),
            sight: sight(&lock(&self.shared.inner).settings),
        }
    }

    fn define(&self, config: &str) -> Result<(), String> {
        let settings: Settings = harness_limb::settings(config)?;
        self.shared.wake(|inner| {
            inner.settings = settings;
            inner.woken = true;
        });
        self.voice.redescribe(self.describe(), Vec::new());
        Ok(())
    }

    fn apply(&self, rows: &Rows, _connected: bool) {
        let mut watched = BTreeMap::new();
        if let Some(LimbRow::Watch { known }) = rows.rows.get(&LimbKey::Watch) {
            for observation in known {
                if let ResourceKey::Outside(thing) = &observation.resource
                    && thing.source.0 == SOURCE
                    && thing.kind == "pr"
                {
                    let held = match observation.version {
                        Version::Is(digest) => Some(Held {
                            id: ValueId(digest),
                            says: match rows.rows.get(&LimbKey::Value(ValueId(digest))) {
                                Some(LimbRow::Value(bytes)) => {
                                    serde_json::from_slice(&bytes.0).ok()
                                }
                                _ => None,
                            },
                        }),
                        Version::Gone => None,
                    };
                    watched.insert(thing.clone(), held);
                }
            }
        }
        self.shared.wake(|inner| {
            let unread = (watched.keys()).any(|t| !inner.read.contains(t));
            inner.woken |= unread && inner.watched.is_some();
            inner.watched = Some(watched);
        });
    }

    fn run(&self, _call: &Running<'_>, report: &mut Report) -> CallOutcome {
        report.failed("The github set has no tools.")
    }

    fn close(&self) {
        self.shared.stop();
    }
}

impl Drop for Github {
    fn drop(&mut self) {
        self.shared.stop();
    }
}

/// The reading thread.
struct Reader {
    shared: Arc<Shared>,
    voice: Arc<Voice>,
    tls: Arc<ClientConfig>,
    by: Performer,
}

/// Where the reader is between passes.
struct Pace {
    /// From the last notifications answer, for `If-Modified-Since`.
    last_modified: Option<String>,
    poll: Duration,
    /// When every watched pull request is next read regardless.
    project_at: Instant,
    /// The last pass could not read GitHub.
    unseen: bool,
}

impl Reader {
    fn run(&self) {
        let mut pace = Pace {
            last_modified: None,
            poll: POLL,
            project_at: Instant::now(),
            unseen: false,
        };
        loop {
            let (settings, watched, woken) = {
                let mut inner = lock(&self.shared.inner);
                while inner.watched.is_none() && !inner.stopped {
                    inner = (self.shared.wake.wait(inner)).unwrap_or_else(|e| e.into_inner());
                }
                if inner.stopped {
                    return;
                }
                let woken = std::mem::take(&mut inner.woken);
                (inner.settings.clone(), inner.watched.clone(), woken)
            };
            let watched = watched.unwrap_or_default();
            let next = match self.pass(&settings, &watched, woken, &mut pace) {
                Ok(()) => {
                    pace.unseen = false;
                    let projection = pace.project_at.saturating_duration_since(Instant::now());
                    pace.poll.min(projection)
                }
                Err(why) => {
                    pace.unseen = true;
                    let wait = match &why {
                        Unseen::Limited { until } => {
                            // A reset already past is no wait.
                            let left = u64::try_from(until.0 - now().0).unwrap_or(0);
                            RETRY.min(Duration::from_millis(left))
                        }
                        _ => RETRY,
                    };
                    eprintln!("github: cannot read: {why:?}");
                    self.state(Outcome::Unseen(why), None);
                    wait
                }
            };
            let until = Instant::now() + next;
            let mut inner = lock(&self.shared.inner);
            while !inner.woken && !inner.stopped {
                let left = until.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                inner = (self.shared.wake.wait_timeout(inner, left))
                    .map_or_else(|e| e.into_inner().0, |(g, _)| g);
            }
        }
    }

    /// One pass: poll the notifications, and project if anything calls
    /// for it.
    fn pass(
        &self,
        settings: &Settings,
        watched: &BTreeMap<Thing, Option<Held>>,
        woken: bool,
        pace: &mut Pace,
    ) -> Result<(), Unseen> {
        let token = token(&settings.token)?;
        let api = Api {
            tls: &self.tls,
            token: &token,
            cancel: &self.shared.cancel,
        };
        let polled = api.notifications(pace.last_modified.as_deref())?;
        pace.last_modified = polled.last_modified;
        pace.poll = polled.every.map_or(POLL, Duration::from_secs);
        let due = Instant::now() >= pace.project_at;
        if !(polled.changed || woken || pace.unseen || due) {
            return Ok(());
        }
        let found = project(&api, settings, watched)?;
        pace.project_at = Instant::now() + Duration::from_millis(settings.every);
        lock(&self.shared.inner).read = found.things.keys().cloned().collect();
        let mut batch = Batch {
            facts: Vec::new(),
            values: Vec::new(),
        };
        let mut confirmed = BTreeMap::new();
        for (thing, (says, changed_at)) in found.things {
            let bytes = serde_json::to_vec(&says)
                .map_err(|e| Unseen::Malformed(format!("{thing}: {e}")))?;
            let id = ValueId::of(&bytes);
            confirmed.insert(thing.clone(), id);
            if watched.get(&thing).and_then(|h| h.as_ref()).map(|h| h.id) == Some(id) {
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
        eprintln!(
            "github: read {} pull requests as {} in {} GraphQL calls costing {} points \
             ({} left this hour); {} changed, {} gone",
            confirmed.len(),
            found.account,
            found.calls,
            found.cost,
            found.remaining,
            batch.facts.len(),
            found.gone,
        );
        let account = Handle {
            source: Source(SOURCE.into()),
            name: found.account,
        };
        batch
            .facts
            .push(self.sweep(Outcome::Read { confirmed }, Some(account)));
        self.voice.say(batch);
        Ok(())
    }

    fn state(&self, outcome: Outcome, account: Option<Handle>) {
        self.voice.say(Batch {
            facts: vec![self.sweep(outcome, account)],
            values: Vec::new(),
        });
    }

    fn sweep(&self, outcome: Outcome, account: Option<Handle>) -> Fact {
        Fact::Sweep(Sweep {
            source: Source(SOURCE.into()),
            outcome,
            by: self.by.clone(),
            account,
        })
    }
}

/// The token, from the settings' command.
fn token(command: &[String]) -> Result<String, Unseen> {
    let (program, args) = command
        .split_first()
        .ok_or_else(|| Unseen::SignedOut("no token command is set".into()))?;
    let shown = command.join(" ");
    let out = std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| Unseen::SignedOut(format!("`{shown}`: {e}")))?;
    let token = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if !out.status.success() || token.is_empty() {
        let said = String::from_utf8_lossy(&out.stderr);
        return Err(Unseen::SignedOut(format!(
            "`{shown}` gave no token: {}",
            said.trim()
        )));
    }
    Ok(token)
}

/// What one projection read.
struct Found {
    /// Each pull request returned, with what it says and when it changed.
    things: BTreeMap<Thing, (Says, Option<Timestamp>)>,
    account: String,
    calls: u32,
    cost: u64,
    remaining: u64,
    /// Watched pull requests GitHub answered null for.
    gone: usize,
}

/// Read every watched pull request and every one the searches find, all
/// or nothing: any query that fails, or any part of an answer that could
/// not be read but a watched pull request GitHub does not find, fails the
/// projection with its first cause, so a sweep never confirms what a
/// failed or unfinished query did not return. A pull
/// request that comes back under another name (its repository was
/// renamed) is also stated under the name watched, with a `moved to`
/// detail.
fn project(
    api: &Api,
    settings: &Settings,
    watched: &BTreeMap<Thing, Option<Held>>,
) -> Result<Found, Unseen> {
    let mut found = Found {
        things: BTreeMap::new(),
        account: String::new(),
        calls: 0,
        cost: 0,
        remaining: 0,
        gone: 0,
    };
    let mut nodes: Vec<(Option<&Thing>, Value)> = Vec::new();
    let ask = |query: String, variables: Value, found: &mut Found| {
        let answer = api.graphql(&format!("{query}\n{FRAGMENT}"), variables)?;
        found.calls += 1;
        found.cost += answer.cost;
        found.remaining = answer.remaining;
        let watched_missing = |e: &&api::Error| e.kind == "NOT_FOUND" && e.alias.starts_with('t');
        if let Some(error) = answer.errors.iter().find(|e| !watched_missing(e)) {
            return Err(error.unseen());
        }
        if let Some(login) = answer.data["viewer"]["login"].as_str() {
            found.account = login.to_owned();
        }
        Ok::<Value, Unseen>(answer.data)
    };

    // The searches, page by page.
    let mut after: Vec<Option<String>> = vec![None; settings.searches.len()];
    let mut open: Vec<usize> = (0..settings.searches.len()).collect();
    let held = watched;
    let watched: Vec<&Thing> = watched.keys().collect();
    let mut chunks = watched.chunks(PER_QUERY);
    let mut first = true;
    loop {
        let chunk = chunks.next().unwrap_or_default();
        if !first && open.is_empty() && chunk.is_empty() {
            break;
        }
        let mut parts = vec!["rateLimit { cost remaining resetAt } viewer { login }".to_owned()];
        let mut params = Vec::new();
        let mut variables = serde_json::Map::new();
        for &i in &open {
            parts.push(format!(
                "s{i}: search(query: $q{i}, type: ISSUE, first: 100, after: $a{i}) \
                 {{ pageInfo {{ hasNextPage endCursor }} nodes {{ ...pr }} }}"
            ));
            params.push(format!("$q{i}: String!, $a{i}: String"));
            variables.insert(format!("q{i}"), json!(settings.searches[i]));
            variables.insert(format!("a{i}"), json!(after[i]));
        }
        for (j, thing) in chunk.iter().enumerate() {
            let (owner, repo, number) = parts_of(thing)?;
            parts.push(format!(
                "t{j}: repository(owner: $o{j}, name: $r{j}) {{ pullRequest(number: $n{j}) {{ ...pr }} }}"
            ));
            params.push(format!("$o{j}: String!, $r{j}: String!, $n{j}: Int!"));
            variables.insert(format!("o{j}"), json!(owner));
            variables.insert(format!("r{j}"), json!(repo));
            variables.insert(format!("n{j}"), json!(number));
        }
        let query = match params.is_empty() {
            true => format!("query {{ {} }}", parts.join("\n")),
            false => format!("query({}) {{ {} }}", params.join(", "), parts.join("\n")),
        };
        let data = ask(query, Value::Object(variables), &mut found)?;
        first = false;
        let mut still = Vec::new();
        for &i in &open {
            let search = &data[format!("s{i}")];
            if search.is_null() {
                return Err(Unseen::Malformed(format!(
                    "the search {:?} returned nothing",
                    settings.searches[i]
                )));
            }
            for node in search["nodes"].as_array().into_iter().flatten() {
                // A search for pull requests can still find issues, which
                // come back empty.
                if node.get("number").is_some() {
                    nodes.push((None, node.clone()));
                }
            }
            if search["pageInfo"]["hasNextPage"].as_bool() == Some(true) {
                after[i] = search["pageInfo"]["endCursor"].as_str().map(str::to_owned);
                still.push(i);
            }
        }
        open = still;
        for (j, thing) in chunk.iter().enumerate() {
            let node = &data[format!("t{j}")]["pullRequest"];
            if node.is_null() {
                let last = (held.get(*thing)).and_then(|h| h.as_ref()?.says.as_ref());
                found
                    .things
                    .insert((*thing).clone(), (gone(thing, last), None));
                found.gone += 1;
            } else {
                nodes.push((Some(thing), node.clone()));
            }
        }
    }

    for (asked, node) in nodes {
        let pr: Pr = serde_json::from_value(node)
            .map_err(|e| Unseen::Malformed(format!("a pull request: {e}")))?;
        let thing = pr.thing();
        let says = pr.says(&found.account).map_err(Unseen::Malformed)?;
        let changed_at = Some(pr.changed_at().map_err(Unseen::Malformed)?);
        if let Some(asked) = asked
            && *asked != thing
        {
            let mut moved = says.clone();
            moved.details.push(Detail {
                label: "moved to".into(),
                value: thing.to_string(),
                tone: None,
            });
            found.things.insert(asked.clone(), (moved, changed_at));
        }
        found.things.insert(thing, (says, changed_at));
    }
    Ok(found)
}

/// `owner`, `repo` and the number of a watched pull request.
fn parts_of(thing: &Thing) -> Result<(&str, &str, u64), Unseen> {
    let bad = || Unseen::Malformed(format!("{thing} does not name a pull request"));
    let (repo, number) = thing.name.split_once('#').ok_or_else(bad)?;
    let (owner, repo) = repo.split_once('/').ok_or_else(bad)?;
    Ok((owner, repo, number.parse().map_err(|_| bad())?))
}
