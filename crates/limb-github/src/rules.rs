//! From one pull request as GitHub's GraphQL API returns it to what the
//! harness holds of it: its [`Thing`] and its [`Says`]. Pure: the same
//! answer from GitHub is the same bytes, so a reading's id is its version.

use std::collections::BTreeMap;

use harness_core::design::Tone;
use harness_core::id::Timestamp;
use harness_core::outside::{Detail, Ended, Handle, Involved, Party, Says, Shown, Source, Thing};
use serde::Deserialize;

/// Bumped whenever the same answer from GitHub makes a different [`Says`].
pub const RULES: u32 = 3;

pub const SOURCE: &str = "github.com";

/// The fields a pull request is projected with, as a GraphQL fragment.
///
/// Whether a check is required (`isRequired`) takes the pull request's own
/// number as an argument, which one fragment shared by a search's nodes
/// cannot give, so it is not read: GitHub's `mergeStateStatus` judges the
/// required checks instead, and the checks themselves are read only to
/// name what blocks a merge.
pub const FRAGMENT: &str = "fragment pr on PullRequest {
  number url title state isDraft mergeable mergeStateStatus reviewDecision updatedAt
  repository { nameWithOwner }
  author { login }
  mergeCommit { url }
  reviewRequests(first: 20) { nodes { requestedReviewer { __typename ... on User { login } ... on Team { combinedSlug } } } }
  timelineItems(itemTypes: [REVIEW_REQUESTED_EVENT], last: 20) { nodes { ... on ReviewRequestedEvent { createdAt requestedReviewer { ... on User { login } } } } }
  reviews(last: 50) { nodes { author { login } state submittedAt } }
  commits(last: 1) { nodes { commit { statusCheckRollup { state contexts(first: 50) { nodes { __typename ... on CheckRun { status conclusion checkSuite { app { slug } } } ... on StatusContext { state } } } } } } }
}";

/// One pull request, as [`FRAGMENT`] asks for it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pr {
    number: u64,
    url: String,
    title: String,
    /// `OPEN`, `CLOSED` or `MERGED`.
    state: String,
    is_draft: bool,
    /// `MERGEABLE`, `CONFLICTING` or `UNKNOWN`.
    mergeable: String,
    /// GitHub's own judgement of whether it can be merged now: `CLEAN`,
    /// `UNSTABLE` (optional checks failing), `HAS_HOOKS`, `BLOCKED` (a
    /// required review or check, or a ruleset), `BEHIND`, `DIRTY`
    /// (conflicts), `DRAFT` or `UNKNOWN` (not yet computed).
    merge_state_status: String,
    /// `APPROVED`, `CHANGES_REQUESTED` or `REVIEW_REQUIRED`; `None` where
    /// the base branch requires no review.
    review_decision: Option<String>,
    updated_at: String,
    repository: Repo,
    /// `None` for a deleted account.
    author: Option<Login>,
    merge_commit: Option<Url>,
    review_requests: Nodes<Request>,
    timeline_items: Nodes<Asked>,
    reviews: Nodes<Review>,
    commits: Nodes<Head>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repo {
    name_with_owner: String,
}

#[derive(Deserialize)]
struct Login {
    login: String,
}

#[derive(Deserialize)]
struct Url {
    url: String,
}

#[derive(Deserialize)]
struct Nodes<T> {
    nodes: Vec<Option<T>>,
}

impl<T> Nodes<T> {
    fn iter(&self) -> impl Iterator<Item = &T> {
        self.nodes.iter().flatten()
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Request {
    requested_reviewer: Option<Reviewer>,
}

#[derive(Deserialize)]
#[serde(tag = "__typename")]
enum Reviewer {
    User {
        login: String,
    },
    Team {
        #[serde(rename = "combinedSlug")]
        combined_slug: String,
    },
    /// A bot or a mannequin: never Max.
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Asked {
    created_at: Option<String>,
    /// Empty for a team.
    requested_reviewer: Option<MaybeLogin>,
}

#[derive(Deserialize)]
struct MaybeLogin {
    login: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Review {
    author: Option<Login>,
    /// `APPROVED`, `CHANGES_REQUESTED`, `COMMENTED`, `DISMISSED` or
    /// `PENDING` (a draft review, not yet submitted).
    state: String,
    submitted_at: Option<String>,
}

#[derive(Deserialize)]
struct Head {
    commit: HeadCommit,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HeadCommit {
    status_check_rollup: Option<Rollup>,
}

#[derive(Deserialize)]
struct Rollup {
    /// `SUCCESS`, `FAILURE`, `ERROR`, `PENDING` or `EXPECTED`.
    state: String,
    contexts: Nodes<Probe>,
}

/// One check of the head commit: a check run (an app's) or a commit
/// status (which names no app).
#[derive(Deserialize)]
#[serde(tag = "__typename")]
enum Probe {
    CheckRun {
        /// `COMPLETED` once it has a conclusion.
        status: String,
        /// `SUCCESS`, `FAILURE`, `CANCELLED`, `SKIPPED`, `NEUTRAL`,
        /// `TIMED_OUT`, `ACTION_REQUIRED`, `STALE` or `STARTUP_FAILURE`.
        conclusion: Option<String>,
        #[serde(rename = "checkSuite")]
        check_suite: Option<Suite>,
    },
    StatusContext {
        /// `SUCCESS`, `FAILURE`, `ERROR`, `PENDING` or `EXPECTED`.
        state: String,
    },
    #[serde(other)]
    Other,
}

impl Probe {
    fn running(&self) -> bool {
        match self {
            Probe::CheckRun { status, .. } => status != "COMPLETED",
            Probe::StatusContext { state } => matches!(state.as_str(), "PENDING" | "EXPECTED"),
            Probe::Other => false,
        }
    }

    /// Failed, as opposed to cancelled, skipped or neutral: a cancelled run
    /// is usually one superseded by a rerun.
    fn failed(&self) -> bool {
        match self {
            Probe::CheckRun { conclusion, .. } => matches!(
                conclusion.as_deref(),
                Some("FAILURE" | "TIMED_OUT" | "STARTUP_FAILURE" | "ACTION_REQUIRED")
            ),
            Probe::StatusContext { state } => matches!(state.as_str(), "FAILURE" | "ERROR"),
            Probe::Other => false,
        }
    }
}

#[derive(Deserialize)]
struct Suite {
    app: Option<App>,
}

#[derive(Deserialize)]
struct App {
    slug: String,
}

impl Pr {
    /// Its name in the harness: `github.com/pr:<owner>/<repo>#<n>`, lower
    /// case, since GitHub ignores case in both.
    pub fn thing(&self) -> Thing {
        Thing {
            source: Source(SOURCE.into()),
            kind: "pr".into(),
            name: format!(
                "{}#{}",
                self.repository.name_with_owner.to_lowercase(),
                self.number
            ),
        }
    }

    /// When GitHub last changed anything about it.
    pub fn changed_at(&self) -> Result<Timestamp, String> {
        iso(&self.updated_at)
    }

    /// What it says, for the account `me` (Max's login). Each rule rests on
    /// GitHub's own judgement where it gives one (`reviewDecision`,
    /// `mergeStateStatus`) before deriving it from the reviews and checks.
    ///
    /// Whose move it is: nobody's once it has ended; Max's while his own
    /// login is among the requested reviewers (a team's request alone is
    /// not his). On his own pull request: his while it is a draft, or has
    /// changes requested that the reviewer has not been asked to look at
    /// again; then by `mergeStateStatus`: his when it conflicts or is
    /// behind its base; when GitHub would merge it (`CLEAN`, `UNSTABLE`,
    /// `HAS_HOOKS`, whatever optional checks say), the requested
    /// reviewer's until it is approved, then his to merge, even with
    /// another reviewer still asked; when `BLOCKED`, CI's (the app running
    /// a check, where GitHub names one) while checks run, his while they
    /// fail, the requested reviewer's until approved, his to ask for a
    /// review GitHub requires, and otherwise his, shown as blocked with the
    /// cause unread. Where GitHub has not yet judged it, the same order
    /// from the checks and reviews alone. On someone else's: the author's
    /// once he has asked for changes; any other requested reviewer's while
    /// one is asked; the author's once he has approved.
    ///
    /// A reviewer's standing review is the newest that carries a decision
    /// (approved, changes requested, dismissed), so a comment after it does
    /// not hide it. Only the last 50 reviews are read: past that, an older
    /// decision is seen only through GitHub's `reviewDecision`.
    pub fn says(&self, me: &str) -> Result<Says, String> {
        let me = me.to_lowercase();
        let is_me = |login: &str| login.to_lowercase() == me;
        let author = self.author.as_ref().map_or("ghost", |a| &a.login);
        let mut users = Vec::new();
        let mut teams = Vec::new();
        for request in self.review_requests.iter() {
            match &request.requested_reviewer {
                Some(Reviewer::User { login }) => users.push(login.clone()),
                Some(Reviewer::Team { combined_slug }) => teams.push(combined_slug.clone()),
                Some(Reviewer::Other) | None => {}
            }
        }
        users.sort();
        teams.sort();
        // When each user was last asked for a review.
        let mut asked: BTreeMap<&str, Timestamp> = BTreeMap::new();
        for event in self.timeline_items.iter() {
            if let (Some(at), Some(login)) = (
                &event.created_at,
                (event.requested_reviewer.as_ref()).and_then(|r| r.login.as_deref()),
            ) {
                asked.insert(login, iso(at)?);
            }
        }
        // Each reviewer's newest submitted review, and newest that carries a
        // decision, oldest first as GitHub lists them, so the last wins.
        let mut latest: BTreeMap<&str, (&str, Timestamp)> = BTreeMap::new();
        let mut decided: BTreeMap<&str, (&str, Timestamp)> = BTreeMap::new();
        for review in self.reviews.iter() {
            if let (Some(by), Some(at)) = (&review.author, &review.submitted_at)
                && review.state != "PENDING"
            {
                let entry = (review.state.as_str(), iso(at)?);
                latest.insert(&by.login, entry);
                if matches!(
                    review.state.as_str(),
                    "APPROVED" | "CHANGES_REQUESTED" | "DISMISSED"
                ) {
                    decided.insert(&by.login, entry);
                }
            }
        }
        decided.retain(|_, (state, _)| *state != "DISMISSED");
        let other = |by: &str| !is_me(by) && by != author;
        // Asked to look again since their decision.
        let asked_again =
            |by: &str, at: Timestamp| users.iter().any(|u| u == by) && asked.get(by) > Some(&at);
        let mut changes_seen = false;
        let mut changes = false;
        for (by, (state, at)) in &decided {
            if *state == "CHANGES_REQUESTED" && other(by) {
                changes_seen = true;
                changes |= !asked_again(by, *at);
            }
        }
        // A decision older than the reviews read is GitHub's alone to know.
        let decision = self.review_decision.as_deref();
        changes |= decision == Some("CHANGES_REQUESTED") && !changes_seen;
        let approved = decision == Some("APPROVED")
            || (decided.iter()).any(|(by, (s, _))| *s == "APPROVED" && other(by));

        let rollup =
            (self.commits.iter().last()).and_then(|h| h.commit.status_check_rollup.as_ref());
        let contexts = || rollup.into_iter().flat_map(|r| r.contexts.iter());
        let running = contexts().any(Probe::running);
        let failed = contexts().any(Probe::failed);
        let ci = contexts()
            .find_map(|c| match c {
                Probe::CheckRun {
                    check_suite: Some(Suite { app: Some(app) }),
                    ..
                } if c.running() => Some(app.slug.as_str()),
                _ => None,
            })
            .unwrap_or("checks");
        let handle = |name: &str| Handle {
            source: Source(SOURCE.into()),
            name: name.into(),
        };
        let person = |name: &str| {
            if is_me(name) {
                Party::Max
            } else {
                Party::Person(handle(name))
            }
        };
        let waiting = || match (users.iter().find(|u| !is_me(u)), teams.first()) {
            (Some(user), _) => Some(person(user)),
            (None, Some(team)) => Some(Party::Outside(handle(team))),
            (None, None) => None,
        };
        let ci_party = Party::Outside(handle(ci));

        let ended = match self.state.as_str() {
            "MERGED" => Some(Ended::Done(
                (self.merge_commit.as_ref()).map(|c| Shown::Url(c.url.clone())),
            )),
            "CLOSED" => Some(Ended::Dropped),
            "OPEN" => None,
            other => return Err(format!("{}: unknown state {other:?}", self.url)),
        };
        let mut blocked_unread = false;
        let (state, whose) = if let Some(ended) = &ended {
            let word = match ended {
                Ended::Done(_) => "merged",
                Ended::Dropped => "closed",
            };
            (word, Party::Nobody)
        } else if users.iter().any(|u| is_me(u)) {
            ("review requested", Party::Max)
        } else if is_me(author) {
            let reviewer = || waiting().filter(|_| !approved);
            if self.is_draft {
                ("draft", Party::Max)
            } else if changes {
                ("changes requested", Party::Max)
            } else {
                match self.merge_state_status.as_str() {
                    "DIRTY" => ("conflicting", Party::Max),
                    "BEHIND" => ("behind its base", Party::Max),
                    "CLEAN" | "UNSTABLE" | "HAS_HOOKS" => match reviewer() {
                        Some(reviewer) => ("review requested", reviewer),
                        None if approved => ("approved", Party::Max),
                        None => ("ready to merge", Party::Max),
                    },
                    "BLOCKED" => {
                        if running {
                            ("checks running", ci_party)
                        } else if failed {
                            ("checks failing", Party::Max)
                        } else if let Some(reviewer) = reviewer() {
                            ("review requested", reviewer)
                        } else if decision == Some("REVIEW_REQUIRED") {
                            ("review required", Party::Max)
                        } else {
                            blocked_unread = true;
                            ("blocked", Party::Max)
                        }
                    }
                    // Not yet judged by GitHub: from the checks and reviews.
                    _ => {
                        if running {
                            ("checks running", ci_party)
                        } else if failed {
                            ("checks failing", Party::Max)
                        } else if self.mergeable == "CONFLICTING" {
                            ("conflicting", Party::Max)
                        } else if let Some(reviewer) = reviewer() {
                            ("review requested", reviewer)
                        } else if approved {
                            ("approved", Party::Max)
                        } else {
                            ("no review asked", Party::Max)
                        }
                    }
                }
            }
        } else if self.is_draft {
            ("draft", person(author))
        } else if running {
            ("checks running", ci_party)
        } else {
            let mine = (decided.iter())
                .find(|(by, _)| is_me(by))
                .map(|(_, (s, _))| *s);
            match (mine, waiting()) {
                (Some("CHANGES_REQUESTED"), _) => ("changes requested", person(author)),
                (_, Some(reviewer)) => ("review requested", reviewer),
                (Some("APPROVED"), None) => ("approved", person(author)),
                _ => ("open", person(author)),
            }
        };
        let failing = matches!(state, "checks failing" | "conflicting");

        let mut parties = vec![Involved {
            who: handle(author),
            relation: "author".into(),
            since: None,
        }];
        for user in &users {
            parties.push(Involved {
                who: handle(user),
                relation: "review requested".into(),
                since: asked.get(user.as_str()).copied(),
            });
        }
        for team in &teams {
            parties.push(Involved {
                who: handle(team),
                relation: "review requested".into(),
                since: None,
            });
        }
        for (by, newest) in &latest {
            let (state, at) = decided.get(by).unwrap_or(newest);
            parties.push(Involved {
                who: handle(by),
                relation: state.to_lowercase().replace('_', " "),
                since: Some(*at),
            });
        }

        let mut details = Vec::new();
        if let Some(rollup) = rollup {
            details.push(Detail {
                label: "checks".into(),
                value: rollup.state.to_lowercase(),
                tone: (failing && failed).then_some(Tone::Failed),
            });
        }
        if ended.is_none() && state == "conflicting" {
            details.push(Detail {
                label: "conflicts".into(),
                value: "with its base".into(),
                tone: Some(Tone::Failed),
            });
        }
        if blocked_unread {
            details.push(Detail {
                label: "blocked by".into(),
                value: "a rule GitHub's answer does not name".into(),
                tone: None,
            });
        }

        Ok(Says {
            name: format!("#{}", self.number),
            title: self.title.clone(),
            url: Some(self.url.clone()),
            state: state.into(),
            whose,
            parties,
            failing,
            ended,
            due: None,
            not_before: None,
            details,
        })
    }
}

/// `2026-12-08T03:13:17Z`, as milliseconds since the epoch.
pub fn iso(s: &str) -> Result<Timestamp, String> {
    let bad = || format!("not a UTC time: {s:?}");
    let s = s.strip_suffix('Z').ok_or_else(bad)?;
    let (date, time) = s.split_once('T').ok_or_else(bad)?;
    let num = |p: &str| p.parse::<i64>().map_err(|_| bad());
    let d: Vec<&str> = date.split('-').collect();
    let t: Vec<&str> = time.split(':').collect();
    let ([y, m, d], [hh, mm, ss]) = (d.as_slice(), t.as_slice()) else {
        return Err(bad());
    };
    let (y, m, d) = (num(y)?, num(m)?, num(d)?);
    // Whole seconds, then up to milliseconds of any fraction.
    let (secs, fraction) = ss.split_once('.').unwrap_or((ss, ""));
    let digits = |p: &str| p.bytes().all(|b| b.is_ascii_digit());
    if !digits(fraction) {
        return Err(bad());
    }
    let millis = format!("{:0<3}", &fraction[..fraction.len().min(3)]);
    let (secs, millis) = (num(secs)?, num(&millis)?);
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let ms = (((days * 24 + num(hh)?) * 60 + num(mm)?) * 60 + secs) * 1000 + millis;
    Ok(Timestamp(ms))
}
