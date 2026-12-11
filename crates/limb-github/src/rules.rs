//! From one pull request as GitHub's GraphQL API returns it to what the
//! harness holds of it: its [`Thing`] and its [`Says`]. Pure: the same
//! answer from GitHub is the same bytes, so a reading's id is its version.

use std::collections::BTreeMap;

use harness_core::design::Tone;
use harness_core::id::Timestamp;
use harness_core::outside::{Detail, Ended, Handle, Involved, Party, Says, Shown, Source, Thing};
use serde::Deserialize;

/// Bumped whenever the same answer from GitHub makes a different [`Says`].
pub const RULES: u32 = 6;

pub const SOURCE: &str = "github.com";

/// The fields a pull request is read with, as a GraphQL fragment: only
/// what the rules use. Each reviewer's standing review is GitHub's own
/// judgement of it: `latestOpinionatedReviews`,
/// which a later comment does not hide but which leaves out reviewers
/// without write access, and `latestReviews` for those. The last 50
/// reviews are read for Max's own: when he reviewed, as well as when he
/// was asked, is his history of reviewing, kept with every reading. The head
/// commit's checks are not here: whether a check is required takes the
/// pull request's own number, so [`checks`] asks for them per pull request.
pub const FRAGMENT: &str = "fragment pr on PullRequest {
  number url title state isDraft mergeable mergeStateStatus reviewDecision updatedAt
  repository { nameWithOwner }
  author { login }
  mergeCommit { url }
  mergedBy { login } mergedAt
  closings: timelineItems(itemTypes: [CLOSED_EVENT], last: 1) { nodes { ... on ClosedEvent { createdAt actor { login } } } }
  reviewRequests(first: 20) { nodes { requestedReviewer { __typename ... on User { login } ... on Team { combinedSlug } } } }
  timelineItems(itemTypes: [REVIEW_REQUESTED_EVENT], last: 10) { nodes { ... on ReviewRequestedEvent { createdAt requestedReviewer { ... on User { login } } } } }
  latestOpinionatedReviews(first: 20) { nodes { author { login } state submittedAt } }
  latestReviews(first: 20) { nodes { author { login } state submittedAt } }
  reviews(last: 50) { nodes { author { login } state submittedAt } }
}";

/// How many of the head commit's checks are read. Past that, GitHub's
/// overall state of them stands in for the ones read.
const CHECKS: usize = 50;

/// The head commit's checks of the pull request whose number is the
/// variable `$number`, each with whether it is required to merge, to sit
/// beside `...pr` in its selection.
pub fn checks(number: &str) -> String {
    format!(
        "commits(last: 1) {{ nodes {{ commit {{ statusCheckRollup {{ state \
         contexts(first: {CHECKS}) {{ totalCount nodes {{ __typename \
         ... on CheckRun {{ status conclusion isRequired(pullRequestNumber: ${number}) checkSuite {{ app {{ slug }} }} }} \
         ... on StatusContext {{ state isRequired(pullRequestNumber: ${number}) }} }} }} }} }} }} }}"
    )
}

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
    /// Who merged it, and when.
    #[serde(default)]
    merged_by: Option<Login>,
    #[serde(default)]
    merged_at: Option<String>,
    /// Who closed it last, and when.
    #[serde(default)]
    closings: Option<Nodes<Closing>>,
    review_requests: Nodes<Request>,
    timeline_items: Nodes<Asked>,
    latest_opinionated_reviews: Nodes<Review>,
    latest_reviews: Nodes<Review>,
    /// The last 50 reviews, for Max's own history of them.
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
#[serde(rename_all = "camelCase")]
struct Closing {
    created_at: Option<String>,
    /// `None` for a deleted account.
    actor: Option<Login>,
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
#[serde(rename_all = "camelCase")]
struct Rollup {
    /// `SUCCESS`, `FAILURE`, `ERROR`, `PENDING` or `EXPECTED`, over every
    /// check, required or not.
    state: String,
    contexts: Contexts,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Contexts {
    total_count: usize,
    nodes: Vec<Option<Probe>>,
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
        #[serde(rename = "isRequired")]
        is_required: bool,
    },
    StatusContext {
        /// `SUCCESS`, `FAILURE`, `ERROR`, `PENDING` or `EXPECTED`.
        state: String,
        #[serde(rename = "isRequired")]
        is_required: bool,
    },
    #[serde(other)]
    Other,
}

impl Probe {
    fn running(&self) -> bool {
        match self {
            Probe::CheckRun { status, .. } => status != "COMPLETED",
            Probe::StatusContext { state, .. } => matches!(state.as_str(), "PENDING" | "EXPECTED"),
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
            Probe::StatusContext { state, .. } => matches!(state.as_str(), "FAILURE" | "ERROR"),
            Probe::Other => false,
        }
    }

    fn required(&self) -> bool {
        match self {
            Probe::CheckRun { is_required, .. } | Probe::StatusContext { is_required, .. } => {
                *is_required
            }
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

/// A pull request a search found, as only its name.
#[derive(Deserialize)]
pub struct Ident {
    number: u64,
    repository: Repo,
}

impl Ident {
    pub fn thing(&self) -> Thing {
        thing(&self.repository, self.number)
    }
}

/// A pull request's name in the harness: `github.com/pr:<owner>/<repo>#<n>`,
/// lower case, since GitHub ignores case in both.
fn thing(repository: &Repo, number: u64) -> Thing {
    Thing {
        source: Source(SOURCE.into()),
        kind: "pr".into(),
        name: format!("{}#{number}", repository.name_with_owner.to_lowercase()),
    }
}

impl Pr {
    pub fn thing(&self) -> Thing {
        thing(&self.repository, self.number)
    }

    /// Open, and GitHub has not yet judged whether it can be merged.
    pub fn unjudged(&self) -> bool {
        self.state == "OPEN" && self.merge_state_status == "UNKNOWN"
    }

    /// When GitHub last changed anything about it.
    pub fn changed_at(&self) -> Result<Timestamp, String> {
        Timestamp::iso(&self.updated_at)
    }

    /// What it says, for the account `me` (Max's login). Each rule rests on
    /// GitHub's own judgement where it gives one (`reviewDecision`,
    /// `mergeStateStatus`, `isRequired`) before deriving it.
    ///
    /// Only required checks name a party; when more checks exist than were
    /// read, GitHub's overall state of them stands in for the ones read.
    ///
    /// Whose move it is: nobody's once it has ended; Max's while his own
    /// login is among the requested reviewers (a team's request alone is
    /// not his). On his own pull request: his while it is a draft, has
    /// changes requested that the reviewer has not been asked to look at
    /// again, a required check failing, or conflicts with its base (only he
    /// can clear them; the reviewer stays among the parties); the requested
    /// reviewer's while one is asked and GitHub's decision is not
    /// `APPROVED`, whatever the merge state; then by `mergeStateStatus`:
    /// his when it is behind its base, or GitHub would merge it (`CLEAN`, `UNSTABLE`,
    /// `HAS_HOOKS`); otherwise (`BLOCKED`, or `UNKNOWN`, not yet judged)
    /// CI's (the app running a required check, where GitHub names one)
    /// while required checks run, his to ask for a review GitHub requires,
    /// and otherwise his, shown as blocked with the cause unread. On
    /// someone else's: the author's while it is a draft, once he has asked
    /// for changes, or while a required check fails; any other requested
    /// reviewer's while one is asked; CI's while required checks run; the
    /// author's otherwise.
    ///
    /// A reviewer's standing review is their entry in GitHub's
    /// `latestOpinionatedReviews` (their newest that approves or asks for
    /// changes, which a later comment does not hide), else in
    /// `latestReviews` where that approves or asks for changes; the first
    /// 20 reviewers of each are read.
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
                asked.insert(login, Timestamp::iso(at)?);
            }
        }
        // Each reviewer's standing review: the opinionated one wins.
        let mut decided: BTreeMap<&str, (&str, Timestamp)> = BTreeMap::new();
        let reviews = (self.latest_reviews.iter()).chain(self.latest_opinionated_reviews.iter());
        for review in reviews {
            if let (Some(by), Some(at)) = (&review.author, &review.submitted_at)
                && matches!(review.state.as_str(), "APPROVED" | "CHANGES_REQUESTED")
            {
                decided.insert(&by.login, (review.state.as_str(), Timestamp::iso(at)?));
            }
        }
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
        let decision = self.review_decision.as_deref();
        changes |= decision == Some("CHANGES_REQUESTED") && !changes_seen;
        let approved = decision == Some("APPROVED")
            || (decided.iter()).any(|(by, (s, _))| *s == "APPROVED" && other(by));

        let rollup =
            (self.commits.iter().last()).and_then(|h| h.commit.status_check_rollup.as_ref());
        let contexts = || {
            rollup
                .into_iter()
                .flat_map(|r| r.contexts.nodes.iter().flatten())
        };
        let cut = rollup.is_some_and(|r| r.contexts.total_count > r.contexts.nodes.len());
        let overall = rollup.map_or("", |r| r.state.as_str());
        let (required_running, required_failed) = match cut {
            true => (
                matches!(overall, "PENDING" | "EXPECTED"),
                matches!(overall, "FAILURE" | "ERROR"),
            ),
            false => (
                contexts().any(|c| c.required() && c.running()),
                contexts().any(|c| c.required() && c.failed()),
            ),
        };
        let ci = contexts()
            .find_map(|c| match c {
                Probe::CheckRun {
                    check_suite: Some(Suite { app: Some(app) }),
                    ..
                } if c.running() && (cut || c.required()) => Some(app.slug.as_str()),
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
        let conflicting = self.mergeable == "CONFLICTING" || self.merge_state_status == "DIRTY";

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
            if self.is_draft {
                ("draft", Party::Max)
            } else if changes {
                ("changes requested", Party::Max)
            } else if required_failed {
                ("checks failing", Party::Max)
            } else if conflicting {
                // Only he can clear conflicts with the base, so they come
                // before a pending reviewer, who stays among the parties.
                ("conflicting", Party::Max)
            } else if let Some(reviewer) = waiting().filter(|_| decision != Some("APPROVED")) {
                ("review requested", reviewer)
            } else {
                match self.merge_state_status.as_str() {
                    "BEHIND" => ("behind its base", Party::Max),
                    "CLEAN" | "UNSTABLE" | "HAS_HOOKS" if approved => ("approved", Party::Max),
                    "CLEAN" | "UNSTABLE" | "HAS_HOOKS" => ("ready to merge", Party::Max),
                    _ if required_running => ("checks running", ci_party),
                    _ if decision == Some("REVIEW_REQUIRED") => ("review required", Party::Max),
                    // Not yet judged by GitHub: from the reviews alone.
                    "UNKNOWN" if approved => ("approved", Party::Max),
                    "UNKNOWN" => ("no review asked", Party::Max),
                    _ => {
                        blocked_unread = true;
                        ("blocked", Party::Max)
                    }
                }
            }
        } else {
            let mine = (decided.iter())
                .find(|(by, _)| is_me(by))
                .map(|(_, (s, _))| *s);
            if self.is_draft {
                ("draft", person(author))
            } else if mine == Some("CHANGES_REQUESTED") {
                ("changes requested", person(author))
            } else if required_failed {
                ("checks failing", person(author))
            } else if let Some(reviewer) = waiting() {
                ("review requested", reviewer)
            } else if required_running {
                ("checks running", ci_party)
            } else if mine == Some("APPROVED") {
                ("approved", person(author))
            } else {
                ("open", person(author))
            }
        };
        let failing = matches!(state, "checks failing" | "conflicting");
        // Who is blocked on him, and since when it has been his move: the
        // author, from when his review was asked; on his own, from the
        // approval or the request for changes that made it his.
        let (waits, since) = match (state, &whose) {
            ("review requested", Party::Max) if author != "ghost" => {
                let at = (asked.iter())
                    .find(|(login, _)| is_me(login))
                    .map(|(_, at)| *at);
                (vec![handle(author)], at)
            }
            ("approved" | "changes requested", Party::Max) => {
                let wanted = if state == "approved" {
                    "APPROVED"
                } else {
                    "CHANGES_REQUESTED"
                };
                let at = (decided.iter())
                    .filter(|(by, (s, _))| other(by) && *s == wanted)
                    .map(|(_, (_, at))| *at)
                    .max();
                (Vec::new(), at)
            }
            _ => (Vec::new(), None),
        };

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
        // His history on it: each time he was asked, and each review he
        // gave, so how long his reviews take can be read from the record.
        for event in self.timeline_items.iter() {
            let login = (event.requested_reviewer.as_ref()).and_then(|r| r.login.as_deref());
            if let (Some(at), Some(login)) = (&event.created_at, login)
                && is_me(login)
            {
                parties.push(Involved {
                    who: handle(login),
                    relation: "asked".into(),
                    since: Some(Timestamp::iso(at)?),
                });
            }
        }
        for review in self.reviews.iter() {
            if let (Some(by), Some(at)) = (&review.author, &review.submitted_at)
                && is_me(&by.login)
            {
                parties.push(Involved {
                    who: handle(&by.login),
                    relation: format!(
                        "reviewed: {}",
                        review.state.to_lowercase().replace('_', " ")
                    ),
                    since: Some(Timestamp::iso(at)?),
                });
            }
        }
        for (by, (state, at)) in &decided {
            parties.push(Involved {
                who: handle(by),
                relation: state.to_lowercase().replace('_', " "),
                since: Some(*at),
            });
        }
        // Who ended it, as `Says::ended_by` reads it: merged by whom, or
        // closed by whom, and when.
        let ender = match self.state.as_str() {
            "MERGED" => (self.merged_by.as_ref())
                .map(|by| (by.login.as_str(), self.merged_at.as_deref(), "merged")),
            "CLOSED" => (self.closings.iter().flat_map(Nodes::iter).last()).and_then(|c| {
                Some((
                    c.actor.as_ref()?.login.as_str(),
                    c.created_at.as_deref(),
                    "closed",
                ))
            }),
            _ => None,
        };
        if let Some((by, at, relation)) = ender {
            parties.push(Involved {
                who: handle(by),
                relation: relation.into(),
                since: at.map(Timestamp::iso).transpose()?,
            });
        }

        let mut details = Vec::new();
        if let Some(rollup) = rollup {
            // In its own words: a cancelled run (usually one superseded by
            // a rerun) is not a failure, as GitHub's overall state says.
            let value = if cut {
                format!(
                    "{} (of {})",
                    overall.to_lowercase(),
                    rollup.contexts.total_count
                )
            } else if contexts().any(Probe::failed) {
                "failing".into()
            } else if contexts().any(Probe::running) {
                "running".into()
            } else {
                "passing".into()
            };
            details.push(Detail {
                label: "checks".into(),
                value,
                tone: required_failed.then_some(Tone::Failed),
            });
        }
        if ended.is_none() && conflicting {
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
            about: None,
            waits,
            since,
        })
    }
}
