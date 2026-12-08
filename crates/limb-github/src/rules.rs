//! From one pull request as GitHub's GraphQL API returns it to what the
//! harness holds of it: its [`Thing`] and its [`Says`]. Pure: the same
//! answer from GitHub is the same bytes, so a reading's id is its version.

use std::collections::BTreeMap;

use harness_core::design::Tone;
use harness_core::id::Timestamp;
use harness_core::outside::{Detail, Ended, Handle, Involved, Party, Says, Shown, Source, Thing};
use serde::Deserialize;

/// Bumped whenever the same answer from GitHub makes a different [`Says`].
pub const RULES: u32 = 2;

pub const SOURCE: &str = "github.com";

/// The fields a pull request is projected with, as a GraphQL fragment.
pub const FRAGMENT: &str = "fragment pr on PullRequest {
  number url title state isDraft mergeable reviewDecision updatedAt
  repository { nameWithOwner }
  author { login }
  mergeCommit { url }
  reviewRequests(first: 20) { nodes { requestedReviewer { __typename ... on User { login } ... on Team { combinedSlug } } } }
  timelineItems(itemTypes: [REVIEW_REQUESTED_EVENT], last: 20) { nodes { ... on ReviewRequestedEvent { createdAt requestedReviewer { ... on User { login } } } } }
  reviews(last: 50) { nodes { author { login } state submittedAt } }
  commits(last: 1) { nodes { commit { statusCheckRollup { state contexts(first: 50) { nodes { __typename ... on CheckRun { status checkSuite { app { slug } } } } } } } } }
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
    contexts: Nodes<Check>,
}

/// One check of the head commit. A commit status names no app.
#[derive(Deserialize)]
#[serde(tag = "__typename")]
enum Check {
    #[serde(rename_all = "camelCase")]
    CheckRun {
        /// `COMPLETED` once it has a conclusion.
        status: String,
        check_suite: Option<Suite>,
    },
    #[serde(other)]
    Other,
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

    /// What it says, for the account `me` (Max's login).
    ///
    /// Whose move it is: nobody's once it has ended; Max's while his own
    /// login is among the requested reviewers (a team's request alone is
    /// not his); then CI's (the app running a check, where GitHub names
    /// one) while its checks run; then, on his own pull request, his while
    /// it is a draft, failing, conflicting or has changes requested; his
    /// to merge once GitHub's review decision is approved, even with
    /// another reviewer still asked, since an approved pull request left
    /// unmerged is his; the reviewer's while one is asked; his once
    /// approved where the branch requires no review (an approval stands
    /// through new commits), or when no reviewer is asked. On someone
    /// else's, the author's once he has reviewed it.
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
        let mut asked: BTreeMap<&str, &str> = BTreeMap::new();
        for event in self.timeline_items.iter() {
            if let (Some(at), Some(login)) = (
                &event.created_at,
                (event.requested_reviewer.as_ref()).and_then(|r| r.login.as_deref()),
            ) {
                asked.insert(login, at);
            }
        }
        // Each person's newest submitted review, oldest first as GitHub
        // lists them, so the last one per person wins.
        let mut reviewed: BTreeMap<&str, (&str, &str)> = BTreeMap::new();
        for review in self.reviews.iter() {
            if let (Some(by), Some(at)) = (&review.author, &review.submitted_at)
                && review.state != "PENDING"
            {
                reviewed.insert(&by.login, (&review.state, at));
            }
        }
        let checks = (self.commits.iter().last())
            .and_then(|h| h.commit.status_check_rollup.as_ref())
            .map(|r| r.state.as_str());
        let running = matches!(checks, Some("PENDING" | "EXPECTED"));
        let ci = (self.commits.iter().last())
            .and_then(|h| h.commit.status_check_rollup.as_ref())
            .and_then(|r| {
                r.contexts.iter().find_map(|c| match c {
                    Check::CheckRun {
                        status,
                        check_suite: Some(Suite { app: Some(app) }),
                    } if status != "COMPLETED" => Some(app.slug.as_str()),
                    _ => None,
                })
            })
            .unwrap_or("checks");
        let failing_checks = matches!(checks, Some("FAILURE" | "ERROR"));
        let conflicting = self.mergeable == "CONFLICTING";
        let by_others = |state: &str| {
            (reviewed.iter()).any(|(by, (s, _))| *s == state && !is_me(by) && *by != author)
        };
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
        let waiting = || match (users.first(), teams.first()) {
            (Some(user), _) => Some(person(user)),
            (None, Some(team)) => Some(Party::Outside(handle(team))),
            (None, None) => None,
        };

        let ended = match self.state.as_str() {
            "MERGED" => Some(Ended::Done(
                (self.merge_commit.as_ref()).map(|c| Shown::Url(c.url.clone())),
            )),
            "CLOSED" => Some(Ended::Dropped),
            "OPEN" => None,
            other => return Err(format!("{}: unknown state {other:?}", self.url)),
        };
        let (state, whose) = if let Some(ended) = &ended {
            let word = match ended {
                Ended::Done(_) => "merged",
                Ended::Dropped => "closed",
                Ended::Gone => "gone",
            };
            (word, Party::Nobody)
        } else if users.iter().any(|u| is_me(u)) {
            ("review requested", Party::Max)
        } else if is_me(author) {
            if self.is_draft {
                ("draft", Party::Max)
            } else if running {
                ("checks running", Party::Outside(handle(ci)))
            } else if failing_checks {
                ("checks failing", Party::Max)
            } else if conflicting {
                ("conflicting", Party::Max)
            } else if by_others("CHANGES_REQUESTED") {
                ("changes requested", Party::Max)
            } else if self.review_decision.as_deref() == Some("APPROVED") {
                ("approved", Party::Max)
            } else if let Some(reviewer) = waiting() {
                ("review requested", reviewer)
            } else if by_others("APPROVED") {
                ("approved", Party::Max)
            } else {
                ("no review asked", Party::Max)
            }
        } else if self.is_draft {
            ("draft", person(author))
        } else if running {
            ("checks running", Party::Outside(handle(ci)))
        } else {
            match reviewed.iter().find(|(by, _)| is_me(by)).map(|(_, r)| r.0) {
                Some("APPROVED") => ("approved", person(author)),
                Some("CHANGES_REQUESTED") => ("changes requested", person(author)),
                _ => match waiting() {
                    Some(reviewer) => ("review requested", reviewer),
                    None => ("open", person(author)),
                },
            }
        };

        let mut parties = vec![Involved {
            who: handle(author),
            relation: "author".into(),
            since: None,
        }];
        for user in &users {
            let since = asked.get(user.as_str()).map(|at| iso(at)).transpose()?;
            parties.push(Involved {
                who: handle(user),
                relation: "review requested".into(),
                since,
            });
        }
        for team in &teams {
            parties.push(Involved {
                who: handle(team),
                relation: "review requested".into(),
                since: None,
            });
        }
        for (by, (state, at)) in &reviewed {
            parties.push(Involved {
                who: handle(by),
                relation: state.to_lowercase().replace('_', " "),
                since: Some(iso(at)?),
            });
        }

        let mut details = Vec::new();
        if let Some(checks) = checks {
            details.push(Detail {
                label: "checks".into(),
                value: checks.to_lowercase(),
                tone: failing_checks.then_some(Tone::Failed),
            });
        }
        if conflicting && ended.is_none() {
            details.push(Detail {
                label: "conflicts".into(),
                value: "with its base".into(),
                tone: Some(Tone::Failed),
            });
        }

        Ok(Says {
            name: format!("#{}", self.number),
            title: self.title.clone(),
            url: Some(self.url.clone()),
            state: state.into(),
            whose,
            parties,
            failing: ended.is_none() && (failing_checks || conflicting),
            ended,
            due: None,
            not_before: None,
            details,
        })
    }
}

/// What a watched pull request says once GitHub answers null for it
/// (deleted, or hidden from this account): ended `Gone`, keeping the name,
/// title and URL of `last`, the reading held, where there is one.
pub fn gone(thing: &Thing, last: Option<&Says>) -> Says {
    let (repo, number) = thing.name.split_once('#').unwrap_or((&thing.name, ""));
    Says {
        name: last.map_or_else(|| format!("#{number}"), |l| l.name.clone()),
        title: last.map(|l| l.title.clone()).unwrap_or_default(),
        url: last.map_or_else(
            || Some(format!("https://github.com/{repo}/pull/{number}")),
            |l| l.url.clone(),
        ),
        state: "gone".into(),
        whose: Party::Nobody,
        parties: Vec::new(),
        failing: false,
        ended: Some(Ended::Gone),
        due: None,
        not_before: None,
        details: Vec::new(),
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
