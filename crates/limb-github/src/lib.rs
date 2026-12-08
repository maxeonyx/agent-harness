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
//!   request, and those its searches find (by default Max's open ones,
//!   the open ones asking his review and the open ones he has reviewed).
//!   It runs when change detection fires, when the brain names a pull
//!   request it has not read, on the first rows after connecting, and
//!   every ten minutes regardless, since a notification announces no
//!   approval.
//! - **What it states.** In one batch, a [`Reading`] of each pull request
//!   whose [`harness_core::outside::Says`] differs from the version in the
//!   limb's watch row, with GitHub's `updatedAt` as when it changed, and
//!   one [`Sweep`] confirming every pull request the projection returned,
//!   at the version it found, with the account it read as. A reading the
//!   brain already holds, or older than the one it holds, is skipped by
//!   the brain and the rest of the batch lands.
//! - **What it cannot read.** A fault is kept to what it concerns. A
//!   watched pull request GitHub answers null, `NOT_FOUND` or `FORBIDDEN`
//!   for (deleted, hidden, or in an organisation the token is not
//!   authorised for) goes in the sweep's `unread` with its cause, and stays
//!   watched; a search result GitHub withholds as `FORBIDDEN` names no pull
//!   request, so it is only counted in the log. A pass that reads nothing
//!   (the token, the network, a rate limit, a query that fails) states an
//!   `Unseen` sweep instead and nothing else, and tries again at the
//!   notification poll's interval, or at a rate limit's reset.
//!
//! ```mermaid
//! flowchart LR
//!   rows[watch row: things at the versions held] --> set
//!   n[GET /notifications, If-Modified-Since] -->|200| p
//!   t[every 10 min, a new thing, after Unseen] --> p
//!   p[one GraphQL projection] --> set[rules.rs: Says per PR]
//!   set -->|Reading where Says differs| rec[(brain)]
//!   set -->|Sweep: confirmed, unread, account| rec
//!   n -->|401, 403, rate limit, network| u[Sweep: Unseen] --> rec
//! ```
//!
//! The token is the output of a command (`gh auth token` by default),
//! run before each pass, so signing in again with `gh` is picked up
//! within a poll, without a restart. It goes only into the
//! `Authorization` header.
//!
//! Offered as `github={"searches": [...], "token": [...], "every": MS,
//! "endpoint": "HOST[:PORT]"}`, every field optional.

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
    Detail, Handle, Outcome, Performer, Reading, Reads, Says, Sight, Source, Sweep, Thing, Unread,
    Unseen,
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

/// How long between notification polls until GitHub says, and between
/// tries while GitHub cannot be read.
const POLL: Duration = Duration::from_secs(60);
/// How long the token command may take.
const TOKEN_TIMEOUT: Duration = Duration::from_secs(20);
/// Watched pull requests per GraphQL query, so one query stays well
/// inside GitHub's node limit.
const PER_QUERY: usize = 50;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Settings {
    /// GitHub searches whose pull requests are read besides those the
    /// brain watches.
    searches: Vec<String>,
    /// The command that prints the token on stdout, run with no shell.
    /// It names where the token is, never the token itself: settings are
    /// kept in the brain's record.
    token: Vec<String>,
    /// How often every watched pull request is read again, whatever the
    /// notifications say, in milliseconds.
    every: u64,
    /// The API's host, with a port if not 443, spoken to over HTTPS.
    endpoint: String,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            searches: vec![
                "is:pr is:open archived:false author:@me".into(),
                "is:pr is:open archived:false review-requested:@me".into(),
                "is:pr is:open archived:false reviewed-by:@me".into(),
            ],
            token: vec!["gh".into(), "auth".into(), "token".into()],
            every: 600_000,
            endpoint: "api.github.com".into(),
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
    /// The pull requests the brain watches, each with the version of the
    /// reading it holds; `None` until the brain's rows first arrive.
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
                        // A limit's `until` is at least a floor away, so
                        // this is never a busy loop; a reset already past
                        // (negative) is no further wait.
                        Unseen::Limited { until } => {
                            Duration::from_millis(u64::try_from(until.0 - now().0).unwrap_or(0))
                        }
                        _ => pace.poll,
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
        let token = token(&settings.token, &self.shared.cancel)?;
        let api = Api {
            tls: &self.tls,
            host: &settings.endpoint,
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
            if watched.get(&thing).copied().flatten() == Some(id) {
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
             ({} left this hour); {} changed, {} unread, {} search results withheld",
            confirmed.len(),
            found.account,
            found.calls,
            found.cost,
            found.remaining,
            batch.facts.len(),
            found.unread.len(),
            found.withheld,
        );
        let account = Handle {
            source: Source(SOURCE.into()),
            name: found.account,
        };
        batch.facts.push(self.sweep(
            Outcome::Read {
                confirmed,
                unread: found.unread,
            },
            Some(account),
        ));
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

/// The token, from the settings' command: run with no shell and no input,
/// stopped after [`TOKEN_TIMEOUT`] or when the set closes. Why it gave none
/// is a fixed text: never the command, its arguments, what it printed or
/// the environment, since a sweep is kept for ever.
fn token(command: &[String], cancel: &Cancel) -> Result<String, Unseen> {
    use std::process::{Command, Stdio};
    let failed = |why: &str| Unseen::SignedOut(format!("token command {why}"));
    let (program, args) = (command.split_first()).ok_or_else(|| failed("is not set"))?;
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| failed(&format!("could not start ({})", e.kind())))?;
    let deadline = Instant::now() + TOKEN_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline && !cancel.is_due() => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Ok(None) => {
                // Killing one that has just exited is harmless.
                let _ = child.kill();
                let _ = child.wait();
                return Err(failed("timed out or was stopped"));
            }
            Err(e) => return Err(failed(&format!("could not be waited for ({})", e.kind()))),
        }
    };
    if !status.success() {
        let code = status.code().map_or("a signal".into(), |c| c.to_string());
        return Err(failed(&format!("failed (exit {code})")));
    }
    let mut out = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        std::io::Read::read_to_string(&mut stdout, &mut out)
            .map_err(|e| failed(&format!("output unreadable ({})", e.kind())))?;
    }
    let token = out.trim();
    match token.is_empty() {
        true => Err(failed("printed no token")),
        false => Ok(token.to_owned()),
    }
}

/// What one projection read.
struct Found {
    /// Each pull request returned, with what it says and when it changed.
    things: BTreeMap<Thing, (Says, Option<Timestamp>)>,
    /// Each watched pull request asked for and not returned, and why.
    unread: BTreeMap<Thing, Unread>,
    /// Search results GitHub withheld as `FORBIDDEN`, which name nothing.
    withheld: usize,
    account: String,
    calls: u32,
    cost: u64,
    remaining: u64,
}

/// Read every watched pull request and every one the searches find. A
/// watched one GitHub will not show goes in `unread` with why; a search
/// result it withholds is counted. Anything else that fails (a query, a
/// search, a part of an answer that cannot be parsed) fails the projection
/// with its first cause, so a sweep never confirms what a failed or
/// unfinished query did not return. A pull request that comes back under
/// another name (its repository was renamed) is also stated under the name
/// watched, with a `moved to` detail.
fn project(
    api: &Api,
    settings: &Settings,
    watched: &BTreeMap<Thing, Option<ValueId>>,
) -> Result<Found, Unseen> {
    let mut found = Found {
        things: BTreeMap::new(),
        unread: BTreeMap::new(),
        withheld: 0,
        account: String::new(),
        calls: 0,
        cost: 0,
        remaining: 0,
    };
    let mut nodes: Vec<(Option<&Thing>, Value)> = Vec::new();

    // The searches, page by page, beside the watched pull requests in
    // chunks.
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
                "s{i}: search(query: $q{i}, type: ISSUE, first: 50, after: $a{i}) \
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
        let answer = api.graphql(&format!("{query}\n{FRAGMENT}"), Value::Object(variables))?;
        found.calls += 1;
        found.cost += answer.cost;
        found.remaining = answer.remaining;
        let data = answer.data;
        if let Some(login) = data["viewer"]["login"].as_str() {
            found.account = login.to_owned();
        }
        // Each watched pull request's own error, by alias; one under a
        // search's node is withheld; any other fails the pass.
        let mut faults: BTreeMap<&str, &api::Error> = BTreeMap::new();
        for error in &answer.errors {
            let watched = error.alias.starts_with('t');
            let searched = error.alias.starts_with('s') && error.in_node;
            match error.kind.as_str() {
                "NOT_FOUND" | "FORBIDDEN" if watched => {
                    faults.entry(&error.alias).or_insert(error);
                }
                "FORBIDDEN" if searched => found.withheld += 1,
                _ => return Err(error.unseen()),
            }
        }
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
                // come back empty, and withheld results come back null.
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
            let alias = format!("t{j}");
            let node = &data[&alias]["pullRequest"];
            if !node.is_null() {
                nodes.push((Some(thing), node.clone()));
                continue;
            }
            // Null with no error is GitHub's answer for no such pull
            // request in a repository it shows.
            let why = match faults.get(alias.as_str()) {
                Some(e) if e.kind == "FORBIDDEN" => Unread::Forbidden(e.message.clone()),
                _ => Unread::NotFound,
            };
            found.unread.insert((*thing).clone(), why);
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
    // One a search found is read, whatever its own alias said.
    found
        .unread
        .retain(|thing, _| !found.things.contains_key(thing));
    Ok(found)
}

/// `owner`, `repo` and the number of a watched pull request.
fn parts_of(thing: &Thing) -> Result<(&str, &str, u64), Unseen> {
    let bad = || Unseen::Malformed(format!("{thing} does not name a pull request"));
    let (repo, number) = thing.name.split_once('#').ok_or_else(bad)?;
    let (owner, repo) = repo.split_once('/').ok_or_else(bad)?;
    Ok((owner, repo, number.parse().map_err(|_| bad())?))
}
