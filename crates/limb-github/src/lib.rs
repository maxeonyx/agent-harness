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
//!   the open ones asking his review). It runs when change detection
//!   fires, when the brain names a pull request it has not read, at once
//!   after a pass that could not read GitHub, and every ten minutes
//!   regardless, since a notification announces no approval.
//! - **What it states.** A [`Reading`] of each pull request whose
//!   [`harness_core::outside::Says`] differs from the version in the
//!   limb's watch row, then one [`Sweep`] confirming every pull request
//!   the projection returned, at the version it found, with the account
//!   it read as. A pass that cannot read GitHub states an `Unseen` sweep
//!   instead and nothing else, and tries again in ten minutes (or at a
//!   rate limit's reset, or as soon as its settings change).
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
use rules::{FRAGMENT, Pr, RULES, SOURCE};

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
    /// The pull requests the brain watches, each at the version it holds;
    /// `None` until the brain's rows first arrive.
    watched: Option<BTreeMap<Thing, Option<ValueId>>>,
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
                        Version::Is(digest) => Some(ValueId(digest)),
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
    /// When GitHub said each pull request this reader last read changed,
    /// so an answer older than one already stated is never stated over it.
    stated: BTreeMap<Thing, Timestamp>,
}

impl Reader {
    fn run(&self) {
        let mut pace = Pace {
            last_modified: None,
            poll: POLL,
            project_at: Instant::now(),
            unseen: false,
            stated: BTreeMap::new(),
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
                            let left = (until.0 - now().0).max(0) as u64;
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
        watched: &BTreeMap<Thing, Option<ValueId>>,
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
        let mut stated = 0;
        let mut confirmed = BTreeMap::new();
        for (thing, (says, changed_at)) in found.things {
            if let Some(newer) = pace.stated.get(&thing).filter(|n| changed_at < Some(**n)) {
                // GitHub served an answer from before one already read:
                // neither stated nor confirmed.
                eprintln!("github: {thing}: an answer older than the one read at {newer:?}");
                continue;
            }
            let bytes = serde_json::to_vec(&says)
                .map_err(|e| Unseen::Malformed(format!("{thing}: {e}")))?;
            let id = ValueId::of(&bytes);
            confirmed.insert(thing.clone(), id);
            if let Some(at) = changed_at {
                pace.stated.insert(thing.clone(), at);
            }
            if watched.get(&thing).copied().flatten() == Some(id) {
                continue;
            }
            stated += 1;
            self.voice.say(Batch {
                facts: vec![Fact::Reading(Reading {
                    thing,
                    says: id,
                    changed_at,
                    by: self.by.clone(),
                })],
                values: vec![Bytes(bytes)],
            });
        }
        eprintln!(
            "github: read {} pull requests as {} in {} GraphQL calls costing {} points \
             ({} left this hour); {stated} changed",
            confirmed.len(),
            found.account,
            found.calls,
            found.cost,
            found.remaining,
        );
        let account = Handle {
            source: Source(SOURCE.into()),
            name: found.account,
        };
        self.state(Outcome::Read { confirmed }, Some(account));
        Ok(())
    }

    fn state(&self, outcome: Outcome, account: Option<Handle>) {
        self.voice.say(Batch {
            facts: vec![Fact::Sweep(Sweep {
                source: Source(SOURCE.into()),
                outcome,
                by: self.by.clone(),
                account,
            })],
            values: Vec::new(),
        });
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
}

/// Read every watched pull request and every one the searches find, all
/// or nothing: any query that fails fails the projection, so a sweep never
/// confirms what a failed or unfinished query did not return. A pull
/// request that comes back under another name (its repository was
/// renamed) is also stated under the name watched, with a `moved to`
/// detail.
fn project(
    api: &Api,
    settings: &Settings,
    watched: &BTreeMap<Thing, Option<ValueId>>,
) -> Result<Found, Unseen> {
    let mut found = Found {
        things: BTreeMap::new(),
        account: String::new(),
        calls: 0,
        cost: 0,
        remaining: 0,
    };
    let mut nodes: Vec<(Option<&Thing>, Value)> = Vec::new();
    let ask = |query: String, variables: Value, found: &mut Found| {
        let answer = api.graphql(&format!("{query}\n{FRAGMENT}"), variables)?;
        found.calls += 1;
        found.cost += answer.cost;
        found.remaining = answer.remaining;
        for error in &answer.errors {
            eprintln!("github: part of a query could not be read: {error}");
        }
        if let Some(login) = answer.data["viewer"]["login"].as_str() {
            found.account = login.to_owned();
        }
        Ok::<Value, Unseen>(answer.data)
    };

    // The searches, page by page.
    let mut after: Vec<Option<String>> = vec![None; settings.searches.len()];
    let mut open: Vec<usize> = (0..settings.searches.len()).collect();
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
            // Gone, or not visible to this account: not confirmed.
            if !node.is_null() {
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
