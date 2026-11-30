//! A pull request and an issue in full, for the panel beside the list: their questions and how GitHub's
//! answers are read. What a list carries is in `read.rs`; this is what the lists leave out (the
//! checks by name, the people and their reviews, the files, the words and the conversation).

use serde_json::{Value, json};

use super::{Client, Problem, validate};
use crate::model::detail::{
    ActionFacts, BODY_MOST, CHECKS_MOST, COMMENT_MOST, CheckRow, ChecksDetail, CodeThread,
    DiscussionDetail, ENTRIES_MOST, Entry, FILES_MOST, FileRow, IssueDetail, LabelRow, MergeFacts,
    Pending, Person, PullDetail, Related, ReviewDetail, TALK_BYTES_MOST, TALK_COMMENT_MOST,
    TALK_COMMENTS_MOST, THREADS_BYTES_MOST, TalkComment, ThreadRow, cut, merge_line, pull_action,
    told,
};
use crate::work::handoff::Thread;

const PULL: &str = "query PullDetail($owner: String!, $name: String!, $number: Int!) { \
repository(owner: $owner, name: $name) { viewerPermission mergeCommitAllowed squashMergeAllowed \
rebaseMergeAllowed viewerDefaultMergeMethod pullRequest(number: $number) { id number title url body isDraft state \
mergeable mergeStateStatus reviewDecision headRefName headRefOid baseRefName additions deletions viewerDidAuthor \
viewerCanClose viewerCanReopen \
authorAssociation author { login } \
reviewRequests(first: 20) { nodes { requestedReviewer { __typename ... on User { login } ... on Team { name } } } } \
latestReviews(first: 20) { nodes { state author { login } } } \
reviewThreads(first: 100) { nodes { id isResolved isOutdated path line startLine diffSide startDiffSide \
subjectType viewerCanReply viewerCanResolve viewerCanUnresolve \
comments(first: 20) { totalCount nodes { id author { login } createdAt body state viewerDidAuthor } } } } \
statusCheckRollup { state contexts(first: 100) { nodes { __typename \
... on CheckRun { name status conclusion databaseId detailsUrl } \
... on StatusContext { context state description targetUrl } } } } \
files(first: 100) { totalCount nodes { path additions deletions changeType viewerViewedState } } \
comments(last: 30) { nodes { author { login } createdAt body } } \
reviews(last: 30) { nodes { author { login } createdAt state body } } \
pending: reviews(states: PENDING, first: 1) { nodes { id comments { totalCount } } } } } }";

const ISSUE: &str = "query IssueDetail($owner: String!, $name: String!, $number: Int!) { \
repository(owner: $owner, name: $name) { issue(number: $number) { id number title url body closed createdAt \
stateReason viewerCanClose viewerCanReopen \
authorAssociation author { login } labels(first: 10) { nodes { name color } } assignees(first: 10) { nodes { login id } } \
milestone { title } status { name } \
comments(last: 30) { nodes { author { login } createdAt body } } } } }";

/// What an agent is handed of a pull request that the panel does not show: the conversations on the code
/// that are not resolved, each with its first comments.
const THREADS: &str = "query PullThreads($owner: String!, $name: String!, $number: Int!) { \
repository(owner: $owner, name: $name) { pullRequest(number: $number) { \
reviewThreads(first: 50) { nodes { isResolved isOutdated path line \
comments(first: 6) { nodes { author { login } body } } } } } } }";

const DISCUSSION: &str = "query DiscussionDetail($owner: String!, $name: String!, $number: Int!) { \
repository(owner: $owner, name: $name) { discussion(number: $number) { id number title url body createdAt \
category { name } author { login } answer { id } \
comments(last: 30) { nodes { author { login } createdAt body } } } } }";

/// Whether the repository merges through a queue: asked on its own, for an open pull request, and a
/// failure of it leaves the pull request as it is (no queue is said).
const QUEUE: &str = "query PullQueue($owner: String!, $name: String!, $number: Int!) { \
repository(owner: $owner, name: $name) { pullRequest(number: $number) { isMergeQueueEnabled } } }";

const LINKS: &str = "query IssueLinks($owner: String!, $name: String!, $number: Int!) { \
repository(owner: $owner, name: $name) { issue(number: $number) { \
subIssues(first: 10) { nodes { number title closed repository { nameWithOwner } } } \
closedByPullRequestsReferences(first: 5, includeClosedPrs: true) { nodes { number title state isDraft \
repository { nameWithOwner } } } } } }";

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn nodes<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value
        .get(key)
        .and_then(|inner| inner.get("nodes"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|node| !node.is_null())
}

fn login(value: &Value) -> String {
    value
        .get("author")
        .and_then(|author| author.get("login"))
        .and_then(Value::as_str)
        .unwrap_or("ghost")
        .to_owned()
}

/// Whether the person who wrote it has not written to the project before: GitHub says so of a first-time
/// contributor, and of one with no tie to it.
fn outside(item: &Value) -> bool {
    matches!(
        text(item, "authorAssociation"),
        "FIRST_TIME_CONTRIBUTOR" | "FIRST_TIMER" | "NONE"
    )
}

/// The conversations on the code that are not resolved, from the `data` of `PullThreads`: where each is
/// and what was said, with a body cut to what the panel's comments are.
#[must_use]
pub fn read_threads(data: &Value) -> Vec<Thread> {
    let Some(pull) = data
        .get("repository")
        .and_then(|repository| repository.get("pullRequest"))
    else {
        return Vec::new();
    };
    nodes(pull, "reviewThreads")
        .filter(|thread| thread.get("isResolved").and_then(Value::as_bool) == Some(false))
        .map(|thread| Thread {
            path: text(thread, "path").to_owned(),
            line: thread.get("line").and_then(Value::as_u64),
            outdated: thread.get("isOutdated").and_then(Value::as_bool) == Some(true),
            comments: nodes(thread, "comments")
                .map(|comment| (login(comment), cut(text(comment, "body"), COMMENT_MOST).0))
                .collect(),
        })
        .collect()
}

fn verdict(state: &str) -> Option<&'static str> {
    match state {
        "APPROVED" => Some("approved"),
        "CHANGES_REQUESTED" => Some("changes"),
        "COMMENTED" => Some("commented"),
        "DISMISSED" => Some("dismissed"),
        _ => None,
    }
}

fn checks_of(pull: &Value) -> ChecksDetail {
    let mut checks = ChecksDetail::default();
    let mut failed = Vec::new();
    let mut running = Vec::new();
    let Some(rollup) = pull
        .get("statusCheckRollup")
        .filter(|rollup| !rollup.is_null())
    else {
        return checks;
    };
    for context in nodes(rollup, "contexts").take(CHECKS_MOST) {
        match text(context, "__typename") {
            "CheckRun" => {
                let name = text(context, "name").to_owned();
                let job = context.get("databaseId").and_then(Value::as_u64);
                let url = text(context, "detailsUrl").to_owned();
                if text(context, "status") != "COMPLETED" {
                    checks.running += 1;
                    running.push(CheckRow {
                        name,
                        state: "run",
                        job,
                        url,
                        says: String::new(),
                    });
                    continue;
                }
                match text(context, "conclusion") {
                    "SUCCESS" => checks.passed += 1,
                    "SKIPPED" | "NEUTRAL" => checks.skipped += 1,
                    _ => {
                        checks.failed += 1;
                        failed.push(CheckRow {
                            name,
                            state: "fail",
                            job,
                            url,
                            says: String::new(),
                        });
                    }
                }
            }
            "StatusContext" => {
                let name = text(context, "context").to_owned();
                let url = text(context, "targetUrl").to_owned();
                let says = cut(text(context, "description"), 200).0;
                match text(context, "state") {
                    "SUCCESS" => checks.passed += 1,
                    "PENDING" | "EXPECTED" => {
                        checks.running += 1;
                        running.push(CheckRow {
                            name,
                            state: "run",
                            job: None,
                            url,
                            says,
                        });
                    }
                    _ => {
                        checks.failed += 1;
                        failed.push(CheckRow {
                            name,
                            state: "fail",
                            job: None,
                            url,
                            says,
                        });
                    }
                }
            }
            _ => {}
        }
    }
    failed.extend(running);
    checks.rows = failed;
    checks
}

fn review_of(pull: &Value) -> ReviewDetail {
    let people: Vec<Person> = nodes(pull, "latestReviews")
        .filter_map(|review| {
            Some(Person {
                login: login(review),
                state: verdict(text(review, "state"))?,
            })
        })
        .collect();
    let waiting: Vec<String> = nodes(pull, "reviewRequests")
        .filter_map(|request| {
            let who = request.get("requestedReviewer")?;
            let name = who.get("login").or_else(|| who.get("name"))?.as_str()?;
            Some(name.to_owned())
        })
        .collect();
    // (A conversation that is only the person's own comments, waiting in their review, is not one that
    // anyone has left unresolved.)
    let unresolved = nodes(pull, "reviewThreads")
        .filter(|thread| thread.get("isResolved").and_then(Value::as_bool) == Some(false))
        .filter(|thread| !waits_only(thread))
        .count();
    let decision = match text(pull, "reviewDecision") {
        "APPROVED" => Some("approved"),
        "CHANGES_REQUESTED" => Some("changes"),
        "REVIEW_REQUIRED" => Some("required"),
        _ => None,
    };
    ReviewDetail {
        decision,
        people,
        waiting,
        unresolved,
    }
}

fn entries(comments: Vec<Entry>, mut reviews: Vec<Entry>) -> Vec<Entry> {
    let mut all = comments;
    all.append(&mut reviews);
    all.sort_by(|a, b| a.at.cmp(&b.at));
    // (The last ones are kept: what the person wrote just now is among them, and is the one to see.)
    let older = all.len().saturating_sub(ENTRIES_MOST);
    all.drain(..older);
    all
}

fn entry(kind: &'static str, node: &Value) -> Entry {
    let (body, cut) = cut(text(node, "body"), COMMENT_MOST);
    Entry {
        kind,
        author: login(node),
        at: text(node, "createdAt").to_owned(),
        state: (kind == "review").then(|| verdict(text(node, "state")).unwrap_or("commented")),
        body,
        cut,
    }
}

fn files_of(pull: &Value) -> (Vec<FileRow>, u64) {
    let files = pull.get("files");
    let total = files
        .and_then(|files| files.get("totalCount"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let rows = files
        .map(|files| {
            nodes(&json!({ "files": files }), "files")
                .take(FILES_MOST)
                .map(|file| FileRow {
                    path: text(file, "path").to_owned(),
                    status: text(file, "changeType").to_ascii_lowercase(),
                    additions: file.get("additions").and_then(Value::as_u64).unwrap_or(0),
                    deletions: file.get("deletions").and_then(Value::as_u64).unwrap_or(0),
                    viewed: text(file, "viewerViewedState") == "VIEWED",
                })
                .collect()
        })
        .unwrap_or_default();
    (rows, total)
}

/// Why a pull request, an issue or a discussion is not in `repository` (what the answer holds under that
/// name): it is `Gone` where GitHub showed the repository and not the item; where it did not show the
/// repository it may be one the person cannot see now, and that is only a failure.
fn missing(repository: &Value, what: &str) -> Problem {
    let words = format!("GitHub has no such {what}");
    if repository.is_object() {
        Problem::Gone(words)
    } else {
        Problem::Failed(words)
    }
}

/// The pull request, read from `data` (the answer of `PullDetail`) as the page is told it.
///
/// # Errors
///
/// GitHub has no such pull request, or told it in a form this pen does not read.
pub fn read_pull(data: &Value, repo: &str) -> Result<PullDetail, Problem> {
    let repository = data.get("repository").unwrap_or(&Value::Null);
    let Some(pull) = repository.get("pullRequest").filter(|pull| !pull.is_null()) else {
        return Err(missing(repository, "pull request"));
    };
    let number = pull
        .get("number")
        .and_then(Value::as_u64)
        .ok_or_else(|| Problem::Failed("GitHub told a pull request with no number".to_owned()))?;
    let draft = pull
        .get("isDraft")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let state = text(pull, "state");
    let checks = checks_of(pull);
    let review = review_of(pull);
    let (threads, resolved) = threads_of(pull);
    let (code_threads, own_pending) = code_threads_of(pull);
    let base = text(pull, "baseRefName").to_owned();
    let decision = Some(text(pull, "reviewDecision")).filter(|word| !word.is_empty());
    let (merge, tone) = merge_line(&MergeFacts {
        state,
        draft,
        conflicting: text(pull, "mergeable") == "CONFLICTING",
        unknown: text(pull, "mergeable") == "UNKNOWN",
        behind: text(pull, "mergeStateStatus") == "BEHIND",
        checks: &checks,
        decision,
        base: &base,
    });
    let (body, body_cut) = cut(text(pull, "body"), BODY_MOST);
    let (files, files_total) = files_of(pull);
    let comments: Vec<Entry> = nodes(pull, "comments")
        .map(|node| entry("comment", node))
        .collect();
    let reviews: Vec<Entry> = nodes(pull, "reviews")
        // (A review not sent yet is the person's own and is not part of what was said.)
        .filter(|node| text(node, "state") != "PENDING")
        .map(|node| entry("review", node))
        // (A review with no words and no verdict to tell is only its comments, which are told.)
        .filter(|each| !each.body.trim().is_empty() || each.state != Some("commented"))
        .collect();
    Ok(PullDetail {
        node_id: text(pull, "id").to_owned(),
        id: format!("{repo}#{number}"),
        repo: repo.to_owned(),
        number,
        title: text(pull, "title").to_owned(),
        url: text(pull, "url").to_owned(),
        state: match (state, draft) {
            ("MERGED", _) => "merged",
            ("CLOSED", _) => "closed",
            (_, true) => "draft",
            _ => "open",
        },
        author: login(pull),
        head: text(pull, "headRefName").to_owned(),
        base,
        mine: pull
            .get("viewerDidAuthor")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        outside: outside(pull),
        conflicting: text(pull, "mergeable") == "CONFLICTING",
        merge,
        tone,
        checks,
        review,
        files,
        files_total,
        additions: pull.get("additions").and_then(Value::as_u64).unwrap_or(0),
        deletions: pull.get("deletions").and_then(Value::as_u64).unwrap_or(0),
        body,
        body_cut,
        conversation: entries(comments, reviews),
        threads,
        resolved,
        code_threads,
        pending: pending_of(pull),
        own_pending,
        can_close: flag(pull, "viewerCanClose"),
        can_reopen: flag(pull, "viewerCanReopen"),
        head_oid: text(pull, "headRefOid").to_owned(),
        action: pull_action(&ActionFacts {
            state,
            draft,
            merge_state: text(pull, "mergeStateStatus"),
            permission: text(repository, "viewerPermission"),
            did_author: flag(pull, "viewerDidAuthor"),
            queue: false,
            merge_commit: flag(repository, "mergeCommitAllowed"),
            squash: flag(repository, "squashMergeAllowed"),
            rebase: flag(repository, "rebaseMergeAllowed"),
            default_method: text(repository, "viewerDefaultMergeMethod"),
        }),
    })
}

fn flag(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// What `PullQueue` told, put on `pull`: where the repository merges through a queue the action is not
/// a merge the person makes from here.
pub fn read_queue(pull: &mut PullDetail, data: &Value) {
    let queued = data
        .get("repository")
        .and_then(|home| home.get("pullRequest"))
        .is_some_and(|found| flag(found, "isMergeQueueEnabled"));
    if queued
        && let Some(action) = pull.action.as_mut()
        && action.kind == "merge"
    {
        action.enabled = false;
        action.why = Some("This repository merges through a queue: open it on GitHub".to_owned());
    }
}

/// Whether every comment of the conversation is one that waits in a review not sent yet (GitHub shows a
/// person their own): it is not told with the others, and not counted among those left unresolved.
fn waits_only(thread: &Value) -> bool {
    let mut comments = nodes(thread, "comments").peekable();
    comments.peek().is_some() && comments.all(|comment| text(comment, "state") == "PENDING")
}

/// Every conversation on the lines of the files, for the diff: where it is, what is said in it, and what the
/// person may do to it. Not the ones on a whole file. The comments are told within a budget of bytes, so
/// that what is told is far below the most a message may be; a conversation none of whose comments fit
/// is left out. And the ids of the person's own comments that wait in their review.
fn code_threads_of(pull: &Value) -> (Vec<CodeThread>, Vec<String>) {
    // What a conversation and a comment tell besides their words (the flags, the numbers, the keys), counted
    // with what is longer: the ids, the path, the author and the time.
    const THREAD_FIXED: usize = 256;
    const COMMENT_FIXED: usize = 128;
    let side = |word: &str| if word == "LEFT" { "left" } else { "right" };
    let mut budget = TALK_BYTES_MOST;
    let mut out = Vec::new();
    let mut own = Vec::new();
    for thread in nodes(pull, "reviewThreads") {
        if text(thread, "subjectType") == "FILE" {
            continue;
        }
        let head = THREAD_FIXED + text(thread, "id").len() + text(thread, "path").len();
        // (The room the comments of this conversation have, once the conversation itself is told.)
        let mut left = budget.saturating_sub(head);
        let mut full = false;
        let mut comments = Vec::new();
        for comment in nodes(thread, "comments").take(TALK_COMMENTS_MOST) {
            let pending = text(comment, "state") == "PENDING";
            let mine = flag(comment, "viewerDidAuthor");
            // (The person's own that wait are all told of, whatever is told of their words: they are what a
            // comment may be taken out by.)
            if pending && mine {
                own.push(text(comment, "id").to_owned());
            }
            if full {
                continue;
            }
            let (body, cut) = cut(text(comment, "body"), TALK_COMMENT_MOST);
            let author = login(comment);
            let size = told(&body)
                + COMMENT_FIXED
                + text(comment, "id").len()
                + text(comment, "createdAt").len()
                + author.len();
            if size > left {
                full = true;
                continue;
            }
            left -= size;
            comments.push(TalkComment {
                id: text(comment, "id").to_owned(),
                author,
                at: text(comment, "createdAt").to_owned(),
                body,
                cut,
                pending,
                mine,
            });
        }
        if comments.is_empty() {
            continue;
        }
        budget = left;
        let start_line = thread.get("startLine").and_then(Value::as_u64);
        out.push(CodeThread {
            id: text(thread, "id").to_owned(),
            path: text(thread, "path").to_owned(),
            side: side(text(thread, "diffSide")),
            line: thread.get("line").and_then(Value::as_u64),
            start_line,
            start_side: start_line.map(|_| side(text(thread, "startDiffSide"))),
            outdated: flag(thread, "isOutdated"),
            resolved: flag(thread, "isResolved"),
            can_reply: flag(thread, "viewerCanReply"),
            can_resolve: flag(thread, "viewerCanResolve"),
            can_unresolve: flag(thread, "viewerCanUnresolve"),
            total: thread
                .get("comments")
                .and_then(|comments| comments.get("totalCount"))
                .and_then(Value::as_u64)
                .unwrap_or(comments.len() as u64),
            comments,
        });
    }
    (out, own)
}

/// The person's review that is not sent yet (a review of the person's own is the only one GitHub tells
/// of in `PENDING`): its id and how many comments are in it.
fn pending_of(pull: &Value) -> Option<Pending> {
    let review = nodes(pull, "pending").next()?;
    let id = text(review, "id");
    if id.is_empty() {
        return None;
    }
    Some(Pending {
        id: id.to_owned(),
        count: review
            .get("comments")
            .and_then(|comments| comments.get("totalCount"))
            .and_then(Value::as_u64)
            .unwrap_or(0),
    })
}

/// The conversations on the code of the pull request: the ones not resolved, each by its first comment,
/// and how many are resolved.
fn threads_of(pull: &Value) -> (Vec<ThreadRow>, u64) {
    let mut open = Vec::new();
    let mut resolved = 0;
    let mut budget = THREADS_BYTES_MOST;
    for thread in nodes(pull, "reviewThreads") {
        if waits_only(thread) {
            continue;
        }
        match thread.get("isResolved").and_then(Value::as_bool) {
            Some(true) => resolved += 1,
            Some(false) => {
                let first = nodes(thread, "comments").next();
                let (mut body, mut cut) = cut(
                    first.map_or("", |comment| text(comment, "body")),
                    COMMENT_MOST,
                );
                // (What the words of all of them come to is held, so that the message is: past it a
                // conversation is told by where it is alone.)
                let size = told(&body);
                if size > budget {
                    body.clear();
                    cut = true;
                } else {
                    budget -= size;
                }
                let total = thread
                    .get("comments")
                    .and_then(|comments| comments.get("totalCount"))
                    .and_then(Value::as_u64)
                    .unwrap_or(1);
                open.push(ThreadRow {
                    id: text(thread, "id").to_owned(),
                    path: text(thread, "path").to_owned(),
                    line: thread.get("line").and_then(Value::as_u64),
                    outdated: thread.get("isOutdated").and_then(Value::as_bool) == Some(true),
                    author: first.map(login).unwrap_or_default(),
                    at: first
                        .map_or("", |comment| text(comment, "createdAt"))
                        .to_owned(),
                    body,
                    cut,
                    replies: total.saturating_sub(1),
                });
            }
            None => {}
        }
    }
    (open, resolved)
}

/// The issue, read from `data` (the answer of `IssueDetail`).
///
/// # Errors
///
/// GitHub has no such issue, or told it in a form this pen does not read.
pub fn read_issue(data: &Value, repo: &str) -> Result<IssueDetail, Problem> {
    let repository = data.get("repository").unwrap_or(&Value::Null);
    let Some(issue) = repository.get("issue").filter(|issue| !issue.is_null()) else {
        return Err(missing(repository, "issue"));
    };
    let number = issue
        .get("number")
        .and_then(Value::as_u64)
        .ok_or_else(|| Problem::Failed("GitHub told an issue with no number".to_owned()))?;
    let (body, body_cut) = cut(text(issue, "body"), BODY_MOST);
    Ok(IssueDetail {
        node_id: text(issue, "id").to_owned(),
        id: format!("{repo}#{number}"),
        repo: repo.to_owned(),
        number,
        title: text(issue, "title").to_owned(),
        url: text(issue, "url").to_owned(),
        state: if issue.get("closed").and_then(Value::as_bool) == Some(true) {
            "closed"
        } else {
            "open"
        },
        author: login(issue),
        outside: outside(issue),
        created: text(issue, "createdAt").to_owned(),
        labels: nodes(issue, "labels")
            .map(|label| LabelRow {
                name: text(label, "name").to_owned(),
                color: text(label, "color").to_owned(),
            })
            .collect(),
        assignees: nodes(issue, "assignees")
            .map(|who| text(who, "login").to_owned())
            .collect(),
        status: issue
            .get("status")
            .and_then(|status| status.get("name"))
            .and_then(Value::as_str)
            .map(str::to_owned),
        milestone: issue
            .get("milestone")
            .and_then(|milestone| milestone.get("title"))
            .and_then(Value::as_str)
            .map(str::to_owned),
        body,
        body_cut,
        conversation: entries(
            nodes(issue, "comments")
                .map(|node| entry("comment", node))
                .collect(),
            Vec::new(),
        ),
        can_close: flag(issue, "viewerCanClose"),
        can_reopen: flag(issue, "viewerCanReopen"),
        reason: match text(issue, "stateReason") {
            "COMPLETED" => Some("completed"),
            "NOT_PLANNED" => Some("not-planned"),
            "DUPLICATE" => Some("duplicate"),
            _ => None,
        }
        .filter(|_| flag(issue, "closed")),
        assigned: false,
        assignee_ids: nodes(issue, "assignees")
            .map(|who| text(who, "id").to_owned())
            .filter(|id| !id.is_empty())
            .collect(),
        sub_issues: Vec::new(),
        pulls: Vec::new(),
    })
}

/// A discussion, read from the `data` of `DiscussionDetail`.
///
/// # Errors
///
/// GitHub has no such discussion, or told it in a form this pen does not read.
pub fn read_discussion(data: &Value, repo: &str) -> Result<DiscussionDetail, Problem> {
    let repository = data.get("repository").unwrap_or(&Value::Null);
    let Some(discussion) = repository
        .get("discussion")
        .filter(|discussion| !discussion.is_null())
    else {
        return Err(missing(repository, "discussion"));
    };
    let number = discussion
        .get("number")
        .and_then(Value::as_u64)
        .ok_or_else(|| Problem::Failed("GitHub told a discussion with no number".to_owned()))?;
    let (body, body_cut) = cut(text(discussion, "body"), BODY_MOST);
    Ok(DiscussionDetail {
        node_id: text(discussion, "id").to_owned(),
        id: format!("{repo}#{number}"),
        repo: repo.to_owned(),
        number,
        title: text(discussion, "title").to_owned(),
        url: text(discussion, "url").to_owned(),
        author: login(discussion),
        created: text(discussion, "createdAt").to_owned(),
        category: discussion
            .get("category")
            .and_then(|category| category.get("name"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        answered: discussion
            .get("answer")
            .is_some_and(|answer| !answer.is_null()),
        body,
        body_cut,
        conversation: entries(
            nodes(discussion, "comments")
                .map(|node| entry("comment", node))
                .collect(),
            Vec::new(),
        ),
    })
}

fn related(node: &Value, repo: &str) -> Option<Related> {
    let number = node.get("number")?.as_u64()?;
    let home = node
        .get("repository")
        .and_then(|home| home.get("nameWithOwner"))
        .and_then(Value::as_str)
        .unwrap_or(repo);
    let state = match text(node, "state") {
        "MERGED" => "merged",
        "CLOSED" => "closed",
        _ if node.get("closed").and_then(Value::as_bool) == Some(true) => "closed",
        _ if node.get("isDraft").and_then(Value::as_bool) == Some(true) => "draft",
        _ => "open",
    };
    Some(Related {
        repo: home.to_owned(),
        number,
        title: text(node, "title").to_owned(),
        state,
    })
}

/// What `IssueLinks` told, put on `issue`: the issues under it and the pull requests that close it.
pub fn read_links(issue: &mut IssueDetail, data: &Value) {
    let Some(found) = data.get("repository").and_then(|home| home.get("issue")) else {
        return;
    };
    let repo = issue.repo.clone();
    issue.sub_issues = nodes(found, "subIssues")
        .filter_map(|node| related(node, &repo))
        .collect();
    issue.pulls = nodes(found, "closedByPullRequestsReferences")
        .filter_map(|node| related(node, &repo))
        .collect();
}

impl Client {
    /// The pull request `number` of `repo` (`owner/name`) in full.
    ///
    /// # Errors
    ///
    /// The arguments are not what GitHub's names are, or why GitHub did not say.
    pub fn pull(
        &self,
        repo: &str,
        number: u64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<PullDetail, Problem> {
        let Some((owner, name)) = validate::repo(repo) else {
            return Err(Problem::Failed("that is not a repository".to_owned()));
        };
        let data = self.graphql(
            "PullDetail",
            PULL,
            &json!({ "owner": owner, "name": name, "number": number }),
            stopped,
        )?;
        let mut read = read_pull(&data, repo)?;
        // (Whether a queue is in the way is a part of the page that GitHub may not tell: asked on its
        // own, for a pull request that can be merged, and a failure of it leaves the rest as it is.)
        if read
            .action
            .as_ref()
            .is_some_and(|action| action.kind == "merge")
            && let Ok(queue) = self.graphql(
                "PullQueue",
                QUEUE,
                &json!({ "owner": owner, "name": name, "number": number }),
                stopped,
            )
        {
            read_queue(&mut read, &queue);
        }
        Ok(read)
    }

    /// The conversations of the pull request `number` of `repo` that are not resolved, for the file an
    /// agent is handed.
    ///
    /// # Errors
    ///
    /// The arguments are not what GitHub's names are, or why GitHub did not say.
    pub fn threads(
        &self,
        repo: &str,
        number: u64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<Thread>, Problem> {
        let Some((owner, name)) = validate::repo(repo) else {
            return Err(Problem::Failed("that is not a repository".to_owned()));
        };
        let data = self.graphql(
            "PullThreads",
            THREADS,
            &json!({ "owner": owner, "name": name, "number": number }),
            stopped,
        )?;
        Ok(read_threads(&data))
    }

    /// The discussion `number` of `repo` in full.
    ///
    /// # Errors
    ///
    /// The arguments are not what GitHub's names are, or why GitHub did not say.
    pub fn discussion(
        &self,
        repo: &str,
        number: u64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<DiscussionDetail, Problem> {
        let Some((owner, name)) = validate::repo(repo) else {
            return Err(Problem::Failed("that is not a repository".to_owned()));
        };
        let data = self.graphql(
            "DiscussionDetail",
            DISCUSSION,
            &json!({ "owner": owner, "name": name, "number": number }),
            stopped,
        )?;
        read_discussion(&data, repo)
    }

    /// The issue `number` of `repo` in full.
    ///
    /// # Errors
    ///
    /// The arguments are not what GitHub's names are, or why GitHub did not say.
    pub fn issue(
        &self,
        repo: &str,
        number: u64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<IssueDetail, Problem> {
        let Some((owner, name)) = validate::repo(repo) else {
            return Err(Problem::Failed("that is not a repository".to_owned()));
        };
        let data = self.graphql(
            "IssueDetail",
            ISSUE,
            &json!({ "owner": owner, "name": name, "number": number }),
            stopped,
        )?;
        let mut read = read_issue(&data, repo)?;
        // (Which issues are under it and which pull requests close it is a part of the page that
        // GitHub may not tell: asked on its own, and a failure of it leaves the rest as it is.)
        let variables = json!({ "owner": owner, "name": name, "number": number });
        if let Ok(links) = self.graphql("IssueLinks", LINKS, &variables, stopped) {
            read_links(&mut read, &links);
        }
        Ok(read)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_there_are_more_entries_than_are_shown_the_newest_are_kept() {
        let comment = |day: usize| {
            entry(
                "comment",
                &json!({ "author": { "login": "ada" }, "createdAt": format!("2026-11-{day:02}T10:00:00Z"), "body": format!("day {day}") }),
            )
        };
        let all = entries((1..=ENTRIES_MOST + 1).map(comment).collect(), Vec::new());
        assert_eq!(all.len(), ENTRIES_MOST);
        assert_eq!(all.first().map(|e| e.body.as_str()), Some("day 2"));
        assert_eq!(
            all.last().map(|e| e.body.as_str()),
            Some(format!("day {}", ENTRIES_MOST + 1).as_str())
        );
    }

    fn pull(extra: Value) -> Value {
        let mut base = json!({ "repository": { "pullRequest": {
            "id": "PR_1", "number": 231, "title": "Add limits", "url": "https://github.com/acme/api/pull/231",
            "body": "Adds limits.", "isDraft": false, "state": "OPEN", "mergeable": "MERGEABLE",
            "mergeStateStatus": "BLOCKED", "reviewDecision": "CHANGES_REQUESTED",
            "headRefName": "ada/limits", "baseRefName": "main", "additions": 40, "deletions": 3,
            "viewerDidAuthor": true, "author": { "login": "ada" },
            "reviewRequests": { "nodes": [
                { "requestedReviewer": { "__typename": "User", "login": "mert" } },
                { "requestedReviewer": { "__typename": "Team", "name": "api-reviewers" } },
                { "requestedReviewer": null } ] },
            "latestReviews": { "nodes": [
                { "state": "CHANGES_REQUESTED", "author": { "login": "deniz" } },
                { "state": "APPROVED", "author": { "login": "lena" } },
                { "state": "PENDING", "author": { "login": "x" } } ] },
            "reviewThreads": { "nodes": [ { "isResolved": false }, { "isResolved": true } ] },
            "statusCheckRollup": { "state": "FAILURE", "contexts": { "nodes": [
                { "__typename": "CheckRun", "name": "test (linux)", "status": "COMPLETED", "conclusion": "FAILURE", "databaseId": 777, "detailsUrl": "https://github.com/acme/api/actions/runs/1/job/777" },
                { "__typename": "CheckRun", "name": "lint", "status": "COMPLETED", "conclusion": "SUCCESS", "databaseId": 778 },
                { "__typename": "CheckRun", "name": "deploy preview", "status": "IN_PROGRESS", "conclusion": null, "databaseId": 779 },
                { "__typename": "StatusContext", "context": "ci/legacy", "state": "FAILURE", "description": "Build broke", "targetUrl": "https://ci.example/1" } ] } },
            "files": { "totalCount": 2, "nodes": [
                { "path": "src/api/limits.rs", "additions": 38, "deletions": 3, "changeType": "MODIFIED" },
                { "path": "src/api/new.rs", "additions": 2, "deletions": 0, "changeType": "ADDED" } ] },
            "comments": { "nodes": [ { "author": { "login": "mert" }, "createdAt": "2026-11-05T10:00:00Z", "body": "Looks fine." } ] },
            "reviews": { "nodes": [
                { "author": { "login": "deniz" }, "createdAt": "2026-11-04T10:00:00Z", "state": "CHANGES_REQUESTED", "body": "Needs a test." },
                { "author": { "login": "lena" }, "createdAt": "2026-11-06T10:00:00Z", "state": "COMMENTED", "body": "" } ] }
        } } });
        if let Some(object) = extra.as_object() {
            for (key, value) in object {
                base["repository"]["pullRequest"][key] = value.clone();
            }
        }
        base
    }

    #[test]
    fn a_pull_request_is_read_with_its_checks_people_files_and_conversation() {
        let read = read_pull(&pull(json!({})), "acme/api").unwrap();
        assert_eq!(read.id, "acme/api#231");
        assert_eq!(read.state, "open");
        assert!(read.mine);
        assert_eq!(read.merge, "Blocked: 2 checks failing, changes requested");
        assert_eq!(
            (read.checks.failed, read.checks.running, read.checks.passed),
            (2, 1, 1)
        );
        // The failed first, then the running; what passed is only counted.
        let names: Vec<&str> = read
            .checks
            .rows
            .iter()
            .map(|row| row.name.as_str())
            .collect();
        assert_eq!(names, ["test (linux)", "ci/legacy", "deploy preview"]);
        assert_eq!(read.checks.rows[0].job, Some(777));
        assert_eq!(read.checks.rows[1].says, "Build broke");
        assert_eq!(read.review.decision, Some("changes"));
        assert_eq!(read.review.people.len(), 2, "a pending review is not told");
        assert_eq!(read.review.waiting, ["mert", "api-reviewers"]);
        assert_eq!(read.review.unresolved, 1);
        assert_eq!(read.files.len(), 2);
        assert_eq!(read.files[1].status, "added");
        // The conversation is in the order of time, and a review with nothing to say is left out.
        let kinds: Vec<(&str, &str)> = read
            .conversation
            .iter()
            .map(|each| (each.kind, each.author.as_str()))
            .collect();
        assert_eq!(kinds, [("review", "deniz"), ("comment", "mert")]);
    }

    #[test]
    fn a_pull_request_with_no_checks_and_one_that_is_gone_are_read_or_refused() {
        let plain = read_pull(&pull(json!({ "statusCheckRollup": null, "reviewDecision": "APPROVED", "mergeStateStatus": "CLEAN" })), "acme/api").unwrap();
        assert_eq!(plain.merge, "Ready to merge");
        assert!(plain.checks.rows.is_empty());
        // The repository is shown and the pull request is not in it: it is gone. A repository that is not
        // shown may be one the person cannot see now, and is a failure like any other.
        let gone = json!({ "repository": { "pullRequest": null } });
        assert!(matches!(
            read_pull(&gone, "acme/api"),
            Err(Problem::Gone(_))
        ));
        let hidden = json!({ "repository": null });
        assert!(matches!(
            read_pull(&hidden, "acme/api"),
            Err(Problem::Failed(_))
        ));
        assert!(matches!(
            read_issue(&json!({ "repository": { "issue": null } }), "acme/api"),
            Err(Problem::Gone(_))
        ));
        assert!(matches!(
            read_issue(&hidden, "acme/api"),
            Err(Problem::Failed(_))
        ));
        assert!(matches!(
            read_discussion(&json!({ "repository": { "discussion": null } }), "acme/api"),
            Err(Problem::Gone(_))
        ));
    }

    #[test]
    fn a_long_description_is_cut_and_says_so() {
        let long = "x".repeat(BODY_MOST + 5);
        let read = read_pull(&pull(json!({ "body": long })), "acme/api").unwrap();
        assert!(read.body_cut);
        assert_eq!(read.body.chars().count(), BODY_MOST);
    }

    #[test]
    fn an_issue_is_read_with_its_labels_assignees_and_comments() {
        let data = json!({ "repository": { "issue": {
            "id": "I_1", "number": 224, "title": "Headers are missing", "url": "https://github.com/acme/api/issues/224",
            "body": "On a 304.", "closed": false, "author": { "login": "kofi-dev" },
            "labels": { "nodes": [ { "name": "bug", "color": "d73a4a" } ] },
            "assignees": { "nodes": [ { "login": "ada" } ] },
            "milestone": { "title": "v3" }, "status": null,
            "comments": { "nodes": [ { "author": null, "createdAt": "2026-11-05T10:00:00Z", "body": "Same here." } ] }
        } } });
        let read = read_issue(&data, "acme/api").unwrap();
        assert_eq!(read.state, "open");
        assert_eq!(read.labels[0].name, "bug");
        assert_eq!(read.assignees, ["ada"]);
        assert_eq!(read.milestone.as_deref(), Some("v3"));
        assert_eq!(read.conversation[0].author, "ghost");
    }

    #[test]
    fn the_questions_are_one_line_and_name_their_operations() {
        for (name, text) in [
            ("PullDetail", PULL),
            ("IssueDetail", ISSUE),
            ("IssueLinks", LINKS),
        ] {
            assert!(text.starts_with(&format!("query {name}")));
            assert!(!text.contains('\n'));
        }
    }

    fn comment(id: &str, who: &str, state: &str, mine: bool, body: &str) -> Value {
        json!({ "id": id, "author": { "login": who }, "createdAt": "2026-11-20T10:00:00Z",
                "body": body, "state": state, "viewerDidAuthor": mine })
    }

    fn thread(id: &str, extra: Value, comments: Vec<Value>) -> Value {
        let mut base = json!({ "id": id, "isResolved": false, "isOutdated": false, "path": "src/api/limits.rs",
            "line": 48, "startLine": null, "diffSide": "RIGHT", "startDiffSide": null, "subjectType": "LINE",
            "viewerCanReply": true, "viewerCanResolve": true, "viewerCanUnresolve": false,
            "comments": { "totalCount": comments.len(), "nodes": comments } });
        if let Some(object) = extra.as_object() {
            for (key, value) in object {
                base[key] = value.clone();
            }
        }
        base
    }

    #[test]
    fn the_conversations_on_the_lines_of_the_files_are_told_with_what_the_person_may_do_to_them() {
        let data = pull(json!({
            "reviewThreads": { "nodes": [
                thread("PRRT_a", json!({ "startLine": 45, "startDiffSide": "LEFT" }),
                    vec![comment("PRRC_1", "deniz", "SUBMITTED", false, "Why?"),
                         comment("PRRC_2", "ada", "SUBMITTED", false, "Because.")]),
                thread("PRRT_b", json!({ "isResolved": true, "viewerCanResolve": false, "viewerCanUnresolve": true,
                                         "diffSide": "LEFT", "line": null }),
                    vec![comment("PRRC_3", "lena", "SUBMITTED", false, "ok")]),
                thread("PRRT_file", json!({ "subjectType": "FILE" }),
                    vec![comment("PRRC_4", "lena", "SUBMITTED", false, "whole file")]),
            ] },
            "files": { "totalCount": 3, "nodes": [
                { "path": "a", "additions": 1, "deletions": 0, "changeType": "ADDED", "viewerViewedState": "VIEWED" },
                { "path": "b", "additions": 1, "deletions": 0, "changeType": "MODIFIED", "viewerViewedState": "DISMISSED" },
                { "path": "c", "additions": 1, "deletions": 0, "changeType": "MODIFIED", "viewerViewedState": "UNVIEWED" } ] },
        }));
        let read = read_pull(&data, "acme/api").unwrap();
        // (The file's whole-file conversation is not one on lines.)
        assert_eq!(read.code_threads.len(), 2);
        let first = &read.code_threads[0];
        assert_eq!(first.id, "PRRT_a");
        assert_eq!((first.side, first.line), ("right", Some(48)));
        assert_eq!(
            (first.start_line, first.start_side),
            (Some(45), Some("left"))
        );
        assert!(first.can_reply && first.can_resolve && !first.can_unresolve);
        assert_eq!((first.total, first.comments.len()), (2, 2));
        let second = &read.code_threads[1];
        assert!(second.resolved && second.can_unresolve && !second.can_resolve);
        assert_eq!((second.side, second.line), ("left", None));
        // Viewed is what GitHub says it is: a file changed since was seen is not.
        assert_eq!(
            read.files
                .iter()
                .map(|file| file.viewed)
                .collect::<Vec<_>>(),
            [true, false, false]
        );
        // The panel's own counts are as they were: one conversation is not resolved, one is, and the one
        // on a whole file is told with them.
        assert_eq!(read.review.unresolved, 2);
        assert_eq!(read.resolved, 1);
        assert_eq!(read.threads.len(), 2);
        assert_eq!(read.threads[0].id, "PRRT_a");
    }

    #[test]
    fn a_review_that_waits_is_told_with_its_count_and_its_own_comments_and_is_not_a_review_that_was_said()
     {
        let data = pull(json!({
            "reviewThreads": { "nodes": [
                thread("PRRT_wait", json!({}), vec![comment("PRRC_9", "me", "PENDING", true, "A note to myself")]),
                thread("PRRT_mixed", json!({}), vec![
                    comment("PRRC_5", "deniz", "SUBMITTED", false, "Why?"),
                    comment("PRRC_6", "me", "PENDING", true, "Because (draft)")]),
                thread("PRRT_theirs", json!({}), vec![comment("PRRC_7", "deniz", "SUBMITTED", false, "x")]),
            ] },
            "pending": { "nodes": [ { "id": "PRR_mine", "comments": { "totalCount": 2 } } ] },
            "reviews": { "nodes": [
                { "author": { "login": "me" }, "createdAt": "2026-11-21T10:00:00Z", "state": "PENDING", "body": "draft words" },
                { "author": { "login": "deniz" }, "createdAt": "2026-11-04T10:00:00Z", "state": "CHANGES_REQUESTED", "body": "Needs a test." } ] },
        }));
        let read = read_pull(&data, "acme/api").unwrap();
        let pending = read.pending.as_ref().expect("a review begun");
        assert_eq!((pending.id.as_str(), pending.count), ("PRR_mine", 2));
        // The comments of the person's own that the program lets be taken out: the ones that wait.
        assert_eq!(read.own_pending, ["PRRC_9", "PRRC_6"]);
        // The conversation that is only the person's waiting comment is not among those left unresolved
        // (either way GitHub tells it), but it is among those on the lines, for the diff.
        assert_eq!(read.review.unresolved, 2);
        assert_eq!(read.threads.len(), 2);
        assert_eq!(read.code_threads.len(), 3);
        let waiting = read.code_threads[0].comments[0].clone();
        assert!(waiting.pending && waiting.mine);
        // A review not sent is not part of what was said.
        assert!(
            read.conversation
                .iter()
                .all(|entry| entry.body != "draft words")
        );
        // No review begun: nothing is told of it.
        let none = read_pull(&pull(json!({})), "acme/api").unwrap();
        assert!(none.pending.is_none() && none.own_pending.is_empty());
        // One begun and empty is there all the same, with a count of none.
        let empty = pull(
            json!({ "pending": { "nodes": [ { "id": "PRR_e", "comments": { "totalCount": 0 } } ] } }),
        );
        let read = read_pull(&empty, "acme/api").unwrap();
        assert_eq!(read.pending.map(|pending| pending.count), Some(0));
    }

    #[test]
    fn what_the_conversations_are_told_in_is_held_below_what_a_message_may_be() {
        let long = "\u{1F600}".repeat(5_000);
        let many: Vec<Value> = (0..40)
            .map(|index| comment(&format!("PRRC_{index}"), "deniz", "SUBMITTED", false, &long))
            .collect();
        let threads: Vec<Value> = (0..100)
            .map(|index| thread(&format!("PRRT_{index}"), json!({}), many.clone()))
            .collect();
        let flood: Vec<Value> = (0..30)
            .map(|_| json!({ "author": { "login": "deniz" }, "createdAt": "2026-11-05T10:00:00Z", "body": long }))
            .collect();
        let data = pull(json!({
            "reviewThreads": { "nodes": threads },
            "body": long.repeat(5),
            "comments": { "nodes": flood },
        }));
        let read = read_pull(&data, "acme/api").unwrap();
        let told: usize = read
            .code_threads
            .iter()
            .flat_map(|thread| thread.comments.iter())
            .map(|comment| crate::model::detail::told(&comment.body))
            .sum();
        assert!(told <= crate::model::detail::TALK_BYTES_MOST, "{told}");
        assert!(
            read.code_threads
                .iter()
                .all(|thread| thread.comments.len() <= 20)
        );
        // A comment is cut where it is long, and a conversation is told how many comments it has.
        let first = &read.code_threads[0];
        assert!(first.comments[0].cut);
        assert_eq!(first.comments[0].body.chars().count(), 2_000);
        assert_eq!(first.total, 40);
        // The whole of what the page is told stays within a message (1 MiB).
        let message = serde_json::to_string(&read).unwrap();
        assert!(message.len() < 1024 * 1024, "{}", message.len());
    }

    #[test]
    fn the_conversations_that_are_not_resolved_are_read_with_where_they_are_and_who_said_what() {
        let data = json!({ "repository": { "pullRequest": { "reviewThreads": { "nodes": [
            { "isResolved": false, "isOutdated": false, "path": "src/a.rs", "line": 42,
              "comments": { "nodes": [
                { "author": { "login": "deniz" }, "body": "Does it reset?" },
                { "author": null, "body": "No." } ] } },
            { "isResolved": true, "path": "src/b.rs", "line": 1, "comments": { "nodes": [] } },
            { "isResolved": false, "isOutdated": true, "path": "src/c.rs", "line": null,
              "comments": { "nodes": [] } } ] } } } });
        let threads = read_threads(&data);
        assert_eq!(threads.len(), 2, "{threads:?}");
        assert_eq!(threads[0].path, "src/a.rs");
        assert_eq!(threads[0].line, Some(42));
        assert!(!threads[0].outdated);
        assert_eq!(
            threads[0].comments,
            [
                ("deniz".to_owned(), "Does it reset?".to_owned()),
                ("ghost".to_owned(), "No.".to_owned())
            ]
        );
        assert!(threads[1].outdated);
        assert_eq!(threads[1].line, None);
        assert!(read_threads(&json!({ "repository": null })).is_empty());
    }

    #[test]
    fn a_first_timer_and_one_with_no_tie_are_outside_and_the_rest_are_not() {
        for each in ["FIRST_TIME_CONTRIBUTOR", "FIRST_TIMER", "NONE"] {
            assert!(outside(&json!({ "authorAssociation": each })), "{each}");
        }
        for each in [
            "MEMBER",
            "OWNER",
            "CONTRIBUTOR",
            "COLLABORATOR",
            "MANNEQUIN",
        ] {
            assert!(!outside(&json!({ "authorAssociation": each })), "{each}");
        }
        assert!(!outside(&json!({})));
    }

    #[test]
    fn what_the_person_may_do_is_read_with_the_pull_request_and_the_issue() {
        let pull: Value = serde_json::from_str(include_str!(
            "../../../test/stand-in/pulls/acme-api-231.json"
        ))
        .unwrap();
        let mut read = read_pull(&pull["data"], "acme/api").unwrap();
        assert!(read.can_close && !read.can_reopen);
        assert_eq!(read.head_oid.len(), 40);
        let action = read.action.clone().unwrap();
        assert_eq!(action.kind, "merge");
        assert_eq!(action.default, Some("squash"));
        // A repository that merges through a queue is not merged into from here.
        read_queue(
            &mut read,
            &json!({ "repository": { "pullRequest": { "isMergeQueueEnabled": true } } }),
        );
        let queued = read.action.unwrap();
        assert!(!queued.enabled);
        assert!(queued.why.unwrap().contains("queue"));
        let issue: Value = serde_json::from_str(include_str!(
            "../../../test/stand-in/issues/acme-api-224.json"
        ))
        .unwrap();
        let read = read_issue(&issue["data"], "acme/api").unwrap();
        assert!(read.can_close && !read.can_reopen);
        assert_eq!(read.reason, None);
        // A closed issue says why it was closed, and the ids of its assignees stay with the program.
        let mut closed = issue;
        closed["data"]["repository"]["issue"]["closed"] = true.into();
        closed["data"]["repository"]["issue"]["stateReason"] = "NOT_PLANNED".into();
        let read = read_issue(&closed["data"], "acme/api").unwrap();
        assert_eq!(read.reason, Some("not-planned"));
        assert!(!read.assignee_ids.is_empty());
        assert!(
            !serde_json::to_string(&read)
                .unwrap()
                .contains("assigneeIds")
        );
    }
}
