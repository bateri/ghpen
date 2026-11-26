//! The lists the page shows (`view`), and the topic `lists` that says when what is held has changed.

use std::collections::HashMap;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use pencere::{Options, ViewError};
use serde::Serialize;

use crate::model::groups::{self, Group, Searchable};
use crate::model::issue::Issue;
use crate::model::names::short_names;
use crate::model::note::{Note, Subject};
use crate::model::pull::{Checks, Pull, State as PullState};
use crate::model::time::short_date;
use crate::session::{Found, Link, List, Session, State};

#[derive(Serialize)]
pub struct LabelMessage {
    name: String,
    color: String,
}

/// A row of any of the lists: the members that do not apply to its kind are left out.
#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RowMessage {
    /// What the row is called in the page's lists, `acme/api#231`; a notification's is its thread.
    id: String,
    /// `pr`, `issue`, `discussion`, `release` or `other`.
    kind: &'static str,
    repo: String,
    /// The repository by the shortest name that is unique in the list.
    short: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    number: Option<u64>,
    title: String,
    url: String,
    /// `open`, `draft`, `merged` or `closed`.
    state: &'static str,
    /// `pass`, `fail`, `run` or `none`, and how many failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    checks: Option<&'static str>,
    #[serde(skip_serializing_if = "is_zero")]
    failed: usize,
    #[serde(skip_serializing_if = "str::is_empty")]
    word: &'static str,
    #[serde(skip_serializing_if = "String::is_empty")]
    author: String,
    date: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    labels: Vec<LabelMessage>,
    #[serde(skip_serializing_if = "String::is_empty")]
    reason: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    unread: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    thread: Option<String>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

fn pull_row(pull: &Pull, short: &HashMap<String, String>) -> RowMessage {
    RowMessage {
        id: pull.reference(),
        kind: "pr",
        repo: pull.repo.clone(),
        short: short
            .get(&pull.repo)
            .cloned()
            .unwrap_or_else(|| pull.repo.clone()),
        number: Some(pull.number),
        title: pull.title.clone(),
        url: pull.url.clone(),
        state: match pull.state {
            PullState::Merged => "merged",
            PullState::Closed => "closed",
            PullState::Open if pull.draft => "draft",
            PullState::Open => "open",
        },
        checks: Some(match pull.checks.state {
            Checks::Pass => "pass",
            Checks::Fail => "fail",
            Checks::Running => "run",
            Checks::None => "none",
        }),
        failed: pull.checks.failed,
        word: pull.word().text(),
        author: pull.author.clone(),
        date: short_date(&pull.updated_at),
        ..RowMessage::default()
    }
}

fn issue_row(issue: &Issue, short: &HashMap<String, String>) -> RowMessage {
    RowMessage {
        id: issue.reference(),
        kind: "issue",
        repo: issue.repo.clone(),
        short: short
            .get(&issue.repo)
            .cloned()
            .unwrap_or_else(|| issue.repo.clone()),
        number: Some(issue.number),
        title: issue.title.clone(),
        url: issue.url.clone(),
        state: if issue.closed { "closed" } else { "open" },
        date: short_date(&issue.updated_at),
        labels: issue
            .labels
            .iter()
            .map(|label| LabelMessage {
                name: label.name.clone(),
                color: label.color.clone(),
            })
            .collect(),
        ..RowMessage::default()
    }
}

/// Where a notification is on GitHub's site: the pull request, issue or discussion; a release's page
/// is the repository's releases, and what is not one of those the repository.
fn note_url(note: &Note) -> String {
    let repo = &note.repo;
    match (&note.subject, note.number) {
        (Subject::Pull, Some(number)) => format!("https://github.com/{repo}/pull/{number}"),
        (Subject::Issue, Some(number)) => format!("https://github.com/{repo}/issues/{number}"),
        (Subject::Discussion, Some(number)) => {
            format!("https://github.com/{repo}/discussions/{number}")
        }
        (Subject::Release, _) => format!("https://github.com/{repo}/releases"),
        _ => format!("https://github.com/{repo}"),
    }
}

fn note_row(note: &Note, short: &HashMap<String, String>) -> RowMessage {
    RowMessage {
        id: format!("thread:{}", note.id),
        kind: note.subject.word(),
        repo: note.repo.clone(),
        short: short
            .get(&note.repo)
            .cloned()
            .unwrap_or_else(|| note.repo.clone()),
        number: note.number,
        title: note.title.clone(),
        state: "open",
        date: short_date(&note.updated_at),
        url: note_url(note),
        reason: note.reason_words(),
        unread: note.unread,
        thread: Some(note.id.clone()),
        ..RowMessage::default()
    }
}

#[derive(Serialize)]
pub struct GroupMessage {
    key: String,
    name: String,
    count: usize,
    folded: bool,
    rows: Vec<RowMessage>,
}

/// The groups of one list, as the page draws them: the person's folding over each group's own, the
/// rows of a folded group left out (its count is what is shown of it).
fn messages<T: Searchable + Clone>(
    all: &[Group<T>],
    filter: &str,
    folds: &HashMap<String, bool>,
    make: impl Fn(&T) -> RowMessage,
) -> (Vec<GroupMessage>, usize, usize) {
    let total: usize = all.iter().map(|group| group.rows.len()).sum();
    let found = groups::filtered(all, filter);
    let matched: usize = found.iter().map(|group| group.rows.len()).sum();
    let filtering = !filter.trim().is_empty();
    let out = found
        .iter()
        .map(|group| {
            let folded = if filtering {
                false
            } else {
                folds.get(&group.key).copied().unwrap_or(group.folded)
            };
            GroupMessage {
                key: group.key.clone(),
                name: group.name.clone(),
                count: group.rows.len(),
                folded,
                rows: if folded {
                    Vec::new()
                } else {
                    group.rows.iter().map(&make).collect()
                },
            }
        })
        .collect();
    (out, total, matched)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    list: &'static str,
    seq: Option<u64>,
    /// `loading`, `ready`, `error` or `paused`.
    phase: &'static str,
    error: Option<String>,
    /// Where GitHub asked to wait: until when, seconds since the epoch, where it said.
    until: Option<u64>,
    groups: Vec<GroupMessage>,
    /// The rows of the list, and how many the filter keeps.
    total: usize,
    matched: usize,
    /// The number the list's button says: the rows that are open and are the person's to look at.
    count: usize,
    /// When the list last came, seconds since the epoch.
    updated: Option<u64>,
    generation: u64,
}

/// What the page is shown of `list`, over what is held.
pub fn snapshot(
    session: &Session,
    list: List,
    filter: &str,
    folds: &HashMap<String, bool>,
    _today: Option<&str>,
    seq: Option<u64>,
) -> Snapshot {
    let state = session.state();
    let (phase, error, loading, updated) = match list {
        List::Mine => slot_view(
            &state,
            &state.mine.data.is_some(),
            &state.mine.error,
            state.mine.loading,
            state.mine.at_epoch,
        ),
        List::Reviews => slot_view(
            &state,
            &state.reviews.data.is_some(),
            &state.reviews.error,
            state.reviews.loading,
            state.reviews.at_epoch,
        ),
        List::Inbox => slot_view(
            &state,
            &state.inbox.data.is_some(),
            &state.inbox.error,
            state.inbox.loading,
            state.inbox.at_epoch,
        ),
        List::Issues => slot_view(
            &state,
            &state.issues.data.is_some(),
            &state.issues.error,
            state.issues.loading,
            state.issues.at_epoch,
        ),
    };
    let _ = loading;
    let until = match (phase, state.paused) {
        ("paused", Some(until)) => until,
        _ => None,
    };
    let (groups, total, matched, count) = match list {
        List::Mine => state.mine.data.as_ref().map_or((vec![], 0, 0, 0), |mine| {
            let all: Vec<Pull> = mine
                .open
                .iter()
                .chain(&mine.merged)
                .chain(&mine.closed)
                .cloned()
                .collect();
            let short = short_names(all.iter().map(|pull| pull.repo.as_str()));
            let (groups, total, matched) = messages(&groups::mine(&all), filter, folds, |pull| {
                pull_row(pull, &short)
            });
            (groups, total, matched, mine.open.len())
        }),
        List::Reviews => state
            .reviews
            .data
            .as_ref()
            .map_or((vec![], 0, 0, 0), |reviews| {
                let all: Vec<Pull> = reviews
                    .direct
                    .iter()
                    .chain(&reviews.teams)
                    .chain(&reviews.reviewed)
                    .cloned()
                    .collect();
                let short = short_names(all.iter().map(|pull| pull.repo.as_str()));
                let by_groups = groups::reviews(&reviews.direct, &reviews.teams, &reviews.reviewed);
                let waiting: usize = by_groups.iter().take(2).map(|group| group.rows.len()).sum();
                let (groups, total, matched) =
                    messages(&by_groups, filter, folds, |pull| pull_row(pull, &short));
                (groups, total, matched, waiting)
            }),
        List::Inbox => state
            .inbox
            .data
            .as_ref()
            .map_or((vec![], 0, 0, 0), |notes| {
                let short = short_names(notes.iter().map(|note| note.repo.as_str()));
                let unread = notes.iter().filter(|note| note.unread).count();
                let (groups, total, matched) =
                    messages(&groups::inbox(notes), filter, folds, |note| {
                        note_row(note, &short)
                    });
                (groups, total, matched, unread)
            }),
        List::Issues => state
            .issues
            .data
            .as_ref()
            .map_or((vec![], 0, 0, 0), |issues| {
                let short = short_names(issues.iter().map(|issue| issue.repo.as_str()));
                let (groups, total, matched) =
                    messages(&groups::issues(issues), filter, folds, |issue| {
                        issue_row(issue, &short)
                    });
                let open = issues.iter().filter(|issue| !issue.closed).count();
                (groups, total, matched, open)
            }),
    };
    Snapshot {
        list: list.id(),
        seq,
        phase,
        error,
        until,
        groups,
        total,
        matched,
        count,
        updated,
        generation: state.generation,
    }
}

/// What the page is shown of the search held: its results as one group (the filter and the folds
/// apply as they do to a list), or how it stands where they have not come.
pub fn search_snapshot(
    session: &Session,
    filter: &str,
    folds: &HashMap<String, bool>,
    seq: Option<u64>,
) -> Snapshot {
    let state = session.state();
    let held = state
        .search
        .as_ref()
        .is_some_and(|search| search.data.is_some());
    let (error, at) = state.search.as_ref().map_or((None, None), |search| {
        (search.error.clone(), search.at_epoch)
    });
    let (phase, error, _, updated) = slot_view(&state, &held, &error, false, at);
    let until = match (phase, state.paused) {
        ("paused", Some(until)) => until,
        _ => None,
    };
    let (groups, total, matched) = match state
        .search
        .as_ref()
        .and_then(|search| search.data.as_ref())
    {
        Some(Found::Pulls(pulls)) => {
            let short = short_names(pulls.iter().map(|pull| pull.repo.as_str()));
            messages(&groups::found(pulls.clone()), filter, folds, |pull| {
                pull_row(pull, &short)
            })
        }
        Some(Found::Issues(issues)) => {
            let short = short_names(issues.iter().map(|issue| issue.repo.as_str()));
            messages(&groups::found(issues.clone()), filter, folds, |issue| {
                issue_row(issue, &short)
            })
        }
        None => (Vec::new(), 0, 0),
    };
    Snapshot {
        list: "search",
        seq,
        phase,
        error,
        until,
        groups,
        total,
        matched,
        count: total,
        updated,
        generation: state.generation,
    }
}

/// How a list stands: `paused` where GitHub asked to wait (and nothing of it is held), `error`, `loading`
/// where nothing is held yet, else `ready`.
fn slot_view(
    state: &State,
    held: &bool,
    error: &Option<String>,
    loading: bool,
    at: Option<u64>,
) -> (&'static str, Option<String>, bool, Option<u64>) {
    let phase = if state.paused.is_some() && !*held {
        "paused"
    } else if error.is_some() && !*held {
        "error"
    } else if !*held || state.link == Some(Link::Unknown) || state.link.is_none() {
        "loading"
    } else {
        "ready"
    };
    (phase, error.clone(), loading, at)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Dots {
    reviews: bool,
    inbox: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Topic {
    generation: u64,
    /// `unknown`, `missing`, `signed-out` or `ready`.
    link: &'static str,
    /// What `gh` said where the person is not signed in.
    signed_out: Option<String>,
    login: Option<String>,
    signing_in: bool,
    /// Where GitHub asked to wait (the lists are not asked until then): `until`, where it said when.
    paused: Option<PausedMessage>,
    dots: Dots,
    /// The agents at work, by the reference of what they work on (`acme/api#231`).
    working: std::collections::BTreeMap<String, WorkingMessage>,
    /// The checks of the person's pull requests that ended while they were seen to run.
    finished: FinishedMessage,
    /// GitHub is being asked for the lists again, the ones the person has (the notifications, which are
    /// asked every minute for their dot, are not of them).
    refreshing: bool,
}

#[derive(Serialize)]
struct FinishedMessage {
    /// How many ended since the program began: the page says each once by where it was before.
    seq: u64,
    /// The last few, oldest first.
    items: Vec<FinishedItem>,
}

#[derive(Serialize)]
struct FinishedItem {
    repo: String,
    number: u64,
    title: String,
    /// `pass` or `fail`.
    result: &'static str,
    /// How many checks failed.
    failed: usize,
}

#[derive(Serialize)]
struct WorkingMessage {
    /// Its name (`Claude`).
    agent: &'static str,
    /// It has stopped writing: it is done, or it waits for the person.
    idle: bool,
}

#[derive(Serialize)]
struct PausedMessage {
    until: Option<u64>,
}

fn topic_message(state: &State) -> Topic {
    let (link, signed_out) = match &state.link {
        None | Some(Link::Unknown) => ("unknown", None),
        Some(Link::Missing) => ("missing", None),
        Some(Link::SignedOut(why)) => ("signed-out", Some(why.clone())),
        Some(Link::Ready) => ("ready", None),
    };
    Topic {
        generation: state.generation,
        link,
        signed_out,
        login: state.login.clone(),
        signing_in: state.signing_in,
        paused: state.paused.map(|until| PausedMessage { until }),
        refreshing: state.mine.loading || state.reviews.loading || state.issues.loading,
        finished: FinishedMessage {
            seq: state.ended.seq,
            items: state
                .ended
                .items
                .iter()
                .map(|item| FinishedItem {
                    repo: item.repo.clone(),
                    number: item.number,
                    title: item.title.clone(),
                    result: if item.passed { "pass" } else { "fail" },
                    failed: item.failed,
                })
                .collect(),
        },
        working: state
            .working
            .iter()
            .map(|(reference, working)| {
                (
                    reference.clone(),
                    WorkingMessage {
                        agent: working.agent,
                        idle: working.idle,
                    },
                )
            })
            .collect(),
        dots: Dots {
            reviews: state
                .reviews
                .data
                .as_ref()
                .is_some_and(|reviews| !reviews.direct.is_empty()),
            inbox: state
                .inbox
                .data
                .as_ref()
                .is_some_and(|notes| notes.iter().any(|note| note.unread)),
        },
    }
}

/// How long a thread of the topic waits before it looks whether it is cancelled.
const LOOK: Duration = Duration::from_millis(500);

pub fn topic(options: Options, session: &Arc<Session>) -> Options {
    let session = Arc::clone(session);
    options.topic("lists", move |_, subscription| {
        let session = Arc::clone(&session);
        let feed = subscription.clone();
        let waker = Arc::clone(&session);
        // Whoever listens wants the lists: they are asked for if they are not yet.
        session.begin();
        // The thread waits on the session, not on the feed: the end of the subscription wakes it.
        subscription.on_end(move || waker.wake());
        thread::Builder::new()
            .name("ghpen-lists".to_owned())
            .spawn(move || {
                let mut seen = None;
                while !feed.is_cancelled() {
                    let generation = session.generation();
                    if seen != Some(generation) {
                        seen = Some(generation);
                        let message = topic_message(&session.state());
                        if let Ok(value) = serde_json::to_value(message) {
                            feed.push(value);
                        }
                    }
                    session.wait_change(generation, LOOK);
                }
            })
            .map(drop)
            .map_err(|why| {
                ViewError::with_message("internal", format!("the lists cannot be watched: {why}"))
            })
    })
}
