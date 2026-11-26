//! The writes ghpen may make to GitHub, and the one door they go out through. The list is the map of
//! what the person can finish from here, and it is closed:
//!
//! - a notification marked read (`PATCH notifications/threads/{id}`), only when the person presses `u`;
//!   done (`DELETE notifications/threads/{id}`); and every notification read up to a moment
//!   (`PUT notifications` with a `last_read_at`);
//! - a comment (`addComment`), on a pull request or an issue;
//! - a review (`addPullRequestReview`) that approves, asks for changes or comments, and never
//!   dismisses one (a verdict cannot be made to say `DISMISS`: there is no word for it here); one that
//!   was begun and kept (`addPullRequestReview` with no verdict: empty, so that an answer waits in it)
//!   is sent (`submitPullRequestReview`) or thrown away (`deletePullRequestReview`);
//! - what waits in that review: a comment on a line or a span of lines (`addPullRequestReviewThread`), an
//!   answer to a conversation (`addPullRequestReviewThreadReply`), and one of those comments taken out
//!   (`deletePullRequestReviewComment`, of one the program told as the person's own);
//! - a conversation on the code resolved and opened again (`resolveReviewThread`,
//!   `unresolveReviewThread`), and a file of a pull request marked viewed and not (`markFileAsViewed`,
//!   `unmarkFileAsViewed`);
//! - an issue closed as completed or as not planned (never as a duplicate, which names another issue),
//!   and reopened; a pull request closed and reopened, merged (by a method the repository allows, onto
//!   the head the person looked at) and made ready for review;
//! - the person themselves assigned to an issue, and taken off it (no one else is named here);
//! - an issue made (`createIssue`), in a repository the person names, with their own title and words,
//!   assigned to the person themselves or to no one, and, where it is a sub-issue, under its parent.
//!
//! Everything else that is read goes through `Client::run_in`, which refuses a call that looks like a
//! write (a method other than the default, a field to send, a GraphQL mutation); a write goes through
//! `Client::write`, which builds the call itself from one of the list and checks it against the list
//! (`allowed`) before `gh` is run. Nothing is sent again by the program: where the answer to a write
//! is lost, `Lost` says so and what to do is the person's.

use std::io;
use std::time::Duration;

use serde_json::{Value, json};

use super::exec::Call;
use super::{Client, Problem, rate_limited, signed_out, validate, words};

/// The most characters of the words of a comment or a review (GitHub's own limit).
pub const BODY_MOST: usize = 65_536;

/// The most characters of the title of an issue (GitHub's own limit).
pub const TITLE_MOST: usize = 256;

/// The most characters of the name of an issue template.
const TEMPLATE_MOST: usize = 255;

/// How long `gh` is given to send a write.
const WRITE_SECONDS: u64 = 30;

/// The mutation that comments on an issue or a pull request.
pub const ADD_COMMENT: &str = "mutation AddComment($subject: ID!, $body: String!) { addComment(input: { subjectId: $subject, body: $body }) { commentEdge { node { id url } } } }";

/// The mutation that reviews a pull request: with an `event` it is sent, not kept as a draft.
pub const ADD_REVIEW: &str = "mutation AddReview($pull: ID!, $event: PullRequestReviewEvent!, $body: String) { addPullRequestReview(input: { pullRequestId: $pull, event: $event, body: $body }) { pullRequestReview { id url state } } }";

/// The mutation that begins a review and sends nothing: it is kept, empty, for an answer to wait in.
const START_REVIEW: &str = "mutation StartReview($pull: ID!) { addPullRequestReview(input: { pullRequestId: $pull }) { pullRequestReview { id state } } }";
/// A comment on a line, or on a span of lines, in the person's pending review (GitHub begins one where
/// there is none).
const ADD_THREAD: &str = "mutation AddThread($pull: ID!, $path: String!, $line: Int!, $side: DiffSide!, $startLine: Int, $startSide: DiffSide, $body: String!) { addPullRequestReviewThread(input: { pullRequestId: $pull, path: $path, line: $line, side: $side, startLine: $startLine, startSide: $startSide, body: $body }) { thread { id isResolved } } }";
/// An answer in the pending review whose id it is given (without it GitHub sends the answer at once).
const ADD_REPLY: &str = "mutation AddReply($thread: ID!, $review: ID!, $body: String!) { addPullRequestReviewThreadReply(input: { pullRequestReviewThreadId: $thread, pullRequestReviewId: $review, body: $body }) { comment { id state } } }";
const DELETE_COMMENT: &str = "mutation DeletePending($comment: ID!) { deletePullRequestReviewComment(input: { id: $comment }) { pullRequestReview { id } } }";
const SUBMIT_REVIEW: &str = "mutation SubmitReview($review: ID!, $event: PullRequestReviewEvent!, $body: String) { submitPullRequestReview(input: { pullRequestReviewId: $review, event: $event, body: $body }) { pullRequestReview { id state } } }";
const DISCARD_REVIEW: &str = "mutation DiscardReview($review: ID!) { deletePullRequestReview(input: { pullRequestReviewId: $review }) { pullRequestReview { id } } }";
const RESOLVE_THREAD: &str = "mutation ResolveThread($thread: ID!) { resolveReviewThread(input: { threadId: $thread }) { thread { id isResolved } } }";
const UNRESOLVE_THREAD: &str = "mutation UnresolveThread($thread: ID!) { unresolveReviewThread(input: { threadId: $thread }) { thread { id isResolved } } }";
const MARK_VIEWED: &str = "mutation MarkViewed($pull: ID!, $path: String!) { markFileAsViewed(input: { pullRequestId: $pull, path: $path }) { pullRequest { id } } }";
const UNMARK_VIEWED: &str = "mutation UnmarkViewed($pull: ID!, $path: String!) { unmarkFileAsViewed(input: { pullRequestId: $pull, path: $path }) { pullRequest { id } } }";
/// The most characters of a file's path, and the most a line number may be.
const PATH_MOST: usize = 4096;
const LINE_MOST: u64 = 10_000_000;

const CLOSE_ISSUE: &str = "mutation CloseIssue($issue: ID!, $reason: IssueClosedStateReason!) { closeIssue(input: { issueId: $issue, stateReason: $reason }) { issue { id state } } }";
const REOPEN_ISSUE: &str = "mutation ReopenIssue($issue: ID!) { reopenIssue(input: { issueId: $issue }) { issue { id state } } }";
const CLOSE_PULL: &str = "mutation ClosePull($pull: ID!) { closePullRequest(input: { pullRequestId: $pull }) { pullRequest { id state } } }";
const REOPEN_PULL: &str = "mutation ReopenPull($pull: ID!) { reopenPullRequest(input: { pullRequestId: $pull }) { pullRequest { id state } } }";
const MERGE_PULL: &str = "mutation MergePull($pull: ID!, $method: PullRequestMergeMethod!, $oid: GitObjectID!) { mergePullRequest(input: { pullRequestId: $pull, mergeMethod: $method, expectedHeadOid: $oid }) { pullRequest { id state } } }";
const READY_PULL: &str = "mutation ReadyPull($pull: ID!) { markPullRequestReadyForReview(input: { pullRequestId: $pull }) { pullRequest { id isDraft } } }";
const ASSIGN: &str = "mutation Assign($subject: ID!, $person: ID!) { addAssigneesToAssignable(input: { assignableId: $subject, assigneeIds: [$person] }) { assignable { __typename } } }";
const CREATE_ISSUE: &str = "mutation CreateIssue($repo: ID!, $title: String!, $body: String, $assignees: [ID!], $template: String) { createIssue(input: { repositoryId: $repo, title: $title, body: $body, assigneeIds: $assignees, issueTemplate: $template }) { issue { id number title url } } }";
/// The same, under a parent: its own text, so that an issue that has none does not depend on what GitHub
/// says of sub-issues.
const CREATE_SUB_ISSUE: &str = "mutation CreateSubIssue($repo: ID!, $title: String!, $body: String, $assignees: [ID!], $template: String, $parent: ID!) { createIssue(input: { repositoryId: $repo, title: $title, body: $body, assigneeIds: $assignees, issueTemplate: $template, parentIssueId: $parent }) { issue { id number title url } } }";
const UNASSIGN: &str = "mutation Unassign($subject: ID!, $person: ID!) { removeAssigneesFromAssignable(input: { assignableId: $subject, assigneeIds: [$person] }) { assignable { __typename } } }";

/// What a review says of the pull request. There is no `Dismiss`: GitHub has it, ghpen cannot say it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Comment,
    Approve,
    RequestChanges,
}

impl Verdict {
    /// GitHub's word for it.
    #[must_use]
    pub const fn event(self) -> &'static str {
        match self {
            Self::Comment => "COMMENT",
            Self::Approve => "APPROVE",
            Self::RequestChanges => "REQUEST_CHANGES",
        }
    }

    /// The page's word for it: `comment`, `approve` or `changes`.
    #[must_use]
    pub fn of(word: &str) -> Option<Self> {
        match word {
            "comment" => Some(Self::Comment),
            "approve" => Some(Self::Approve),
            "changes" => Some(Self::RequestChanges),
            _ => None,
        }
    }

    /// Whether the words are what the verdict needs (an approval may have none).
    const fn needs_words(self) -> bool {
        !matches!(self, Self::Approve)
    }
}

/// Which file of a change a line is of: the old one (`LEFT`, a line that was taken away) or the new.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    /// GitHub's word for it.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Left => "LEFT",
            Self::Right => "RIGHT",
        }
    }

    /// The page's word for it: `left` or `right`.
    #[must_use]
    pub fn of(word: &str) -> Option<Self> {
        match word {
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            _ => None,
        }
    }
}

/// Why an issue is closed. There is no duplicate: it names the issue it copies, and that is a choice
/// this pen has no place for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Completed,
    NotPlanned,
}

impl Reason {
    /// GitHub's word for it.
    #[must_use]
    pub const fn state_reason(self) -> &'static str {
        match self {
            Self::Completed => "COMPLETED",
            Self::NotPlanned => "NOT_PLANNED",
        }
    }

    /// The page's word for it: `completed` or `not-planned`.
    #[must_use]
    pub fn of(word: &str) -> Option<Self> {
        match word {
            "completed" => Some(Self::Completed),
            "not-planned" => Some(Self::NotPlanned),
            _ => None,
        }
    }
}

/// How a pull request is merged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Merge,
    Squash,
    Rebase,
}

impl Method {
    /// GitHub's word for it.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Merge => "MERGE",
            Self::Squash => "SQUASH",
            Self::Rebase => "REBASE",
        }
    }

    /// The page's word for it: `merge`, `squash` or `rebase`.
    #[must_use]
    pub fn of(word: &str) -> Option<Self> {
        match word {
            "merge" => Some(Self::Merge),
            "squash" => Some(Self::Squash),
            "rebase" => Some(Self::Rebase),
            _ => None,
        }
    }
}

/// One of the writes there are.
#[derive(Debug, Clone, Copy)]
pub enum Write<'a> {
    /// The thread of a notification (digits).
    MarkRead {
        thread: &'a str,
    },
    /// The thread of a notification (digits): done, it leaves the Inbox.
    Done {
        thread: &'a str,
    },
    /// Every notification up to `at` (`2026-11-26T10:00:00Z`) is read: not the ones that came after.
    MarkAllRead {
        at: &'a str,
    },
    /// `subject` is the node id of the pull request or issue.
    Comment {
        subject: &'a str,
        body: &'a str,
    },
    /// `pull` is the node id of the pull request; the body is where the verdict needs words.
    Review {
        pull: &'a str,
        verdict: Verdict,
        body: &'a str,
    },
    /// A review begun and kept, empty (no verdict is said): an answer waits in it.
    StartReview {
        pull: &'a str,
    },
    /// A comment on a line (`line` of `side`), or on a span of lines from `start`, in the pending review.
    ThreadAdd {
        pull: &'a str,
        path: &'a str,
        line: u64,
        side: Side,
        start: Option<(u64, Side)>,
        body: &'a str,
    },
    /// An answer to a conversation, in the pending review `review` (the node id of it).
    ThreadReply {
        thread: &'a str,
        review: &'a str,
        body: &'a str,
    },
    /// One comment of the person's pending review taken out.
    PendingDelete {
        comment: &'a str,
    },
    /// The pending review `review` sent with a verdict; the words may be none, the comments in it say
    /// something.
    ReviewSubmit {
        review: &'a str,
        verdict: Verdict,
        body: &'a str,
    },
    /// The pending review `review` thrown away, with every comment in it.
    ReviewDiscard {
        review: &'a str,
    },
    /// A conversation on the code resolved, or opened again.
    ThreadResolve {
        thread: &'a str,
        resolved: bool,
    },
    /// A file of a pull request marked viewed, or not.
    FileViewed {
        pull: &'a str,
        path: &'a str,
        viewed: bool,
    },
    CloseIssue {
        issue: &'a str,
        reason: Reason,
    },
    ReopenIssue {
        issue: &'a str,
    },
    ClosePull {
        pull: &'a str,
    },
    ReopenPull {
        pull: &'a str,
    },
    /// Merged only onto the head the person looked at (`head`, a commit's id): a commit that came
    /// after it stops the merge.
    MergePull {
        pull: &'a str,
        method: Method,
        head: &'a str,
    },
    ReadyPull {
        pull: &'a str,
    },
    /// `person` is the node id of the person themselves, which the program holds: the page names none.
    Assign {
        subject: &'a str,
        person: &'a str,
    },
    Unassign {
        subject: &'a str,
        person: &'a str,
    },
    /// `repo` is the node id of the repository (what the form was told of it), `assignee` the person
    /// themselves where the issue is to be theirs, `template` the name of one of the repository's issue
    /// templates, `parent` the node id of the issue it is to be under.
    CreateIssue {
        repo: &'a str,
        title: &'a str,
        body: &'a str,
        assignee: Option<&'a str>,
        template: Option<&'a str>,
        parent: Option<&'a str>,
    },
}

/// What is run for a write: the arguments of `gh` and what is on its stdin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sending {
    pub args: Vec<String>,
    pub stdin: Option<String>,
}

/// Why a write was not made, or whether it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failed {
    /// It was not sent, or GitHub said no: the problem.
    Refused(Problem),
    /// Nothing says whether GitHub has it (the answer was lost): the words. It is not sent again.
    Lost(String),
    /// The words are not what the write takes: said before anything is run.
    Bad(String),
}

fn argv(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

/// A moment as GitHub writes it, to the second and in UTC: `2026-11-26T10:00:00Z`.
fn moment(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 20
        && bytes.iter().enumerate().all(|(at, byte)| match at {
            4 | 7 => *byte == b'-',
            10 => *byte == b'T',
            13 | 16 => *byte == b':',
            19 => *byte == b'Z',
            _ => byte.is_ascii_digit(),
        })
}

/// A commit's id: 40 hexadecimal digits (64 where the repository is of the newer kind).
fn commit(text: &str) -> bool {
    matches!(text.len(), 40 | 64) && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// The title of an issue: a line of words, not more than GitHub takes.
fn title_ok(title: &str) -> Result<(), String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("An issue needs a title".to_owned());
    }
    if title.chars().count() > TITLE_MOST {
        return Err(format!("A title is up to {TITLE_MOST} characters"));
    }
    if title.chars().any(char::is_control) {
        return Err("A title is one line".to_owned());
    }
    Ok(())
}

/// The path of a file of a pull request: a line of words, within what GitHub holds.
fn path_ok(path: &str) -> Result<(), String> {
    if path.is_empty() || path.chars().count() > PATH_MOST || path.chars().any(char::is_control) {
        return Err("That is not the path of a file of the pull request".to_owned());
    }
    Ok(())
}

/// A line number of a file: 1 or more, and not beyond what a file has.
fn line_ok(line: u64) -> Result<(), String> {
    if line == 0 || line > LINE_MOST {
        return Err("That is not a line of a file".to_owned());
    }
    Ok(())
}

/// The name of an issue template: a short line.
fn name_ok(name: &str) -> Result<(), String> {
    if name.is_empty() || name.chars().count() > TEMPLATE_MOST || name.chars().any(char::is_control)
    {
        return Err("That is not the name of an issue template".to_owned());
    }
    Ok(())
}

/// What `write` is, as a call of `gh`, or why it cannot be one.
///
/// # Errors
///
/// The words that say what is wrong with it.
pub fn prepare(write: &Write<'_>) -> Result<Sending, String> {
    let body_ok = |body: &str, needed: bool| {
        if body.chars().count() > BODY_MOST {
            return Err(format!("The words are more than {BODY_MOST} characters"));
        }
        if needed && body.trim().is_empty() {
            return Err("There are no words to send".to_owned());
        }
        Ok(())
    };
    let id = |text: &str, what: &str| {
        if validate::node_id(text).is_some() {
            Ok(())
        } else {
            Err(format!("That is not {what} GitHub can be told of"))
        }
    };
    let graphql = |name: &str, query: &str, variables: Value| Sending {
        args: argv(&["api", "graphql", "--input", "-"]),
        stdin: Some(
            json!({ "operationName": name, "query": query, "variables": variables }).to_string(),
        ),
    };
    let thread_path = |thread: &str| {
        validate::thread(thread)
            .map(|thread| format!("notifications/threads/{thread}"))
            .ok_or_else(|| "That is not a notification".to_owned())
    };
    match *write {
        Write::MarkRead { thread } => Ok(Sending {
            args: vec![
                "api".into(),
                "--method".into(),
                "PATCH".into(),
                thread_path(thread)?,
            ],
            stdin: None,
        }),
        Write::Done { thread } => Ok(Sending {
            args: vec![
                "api".into(),
                "--method".into(),
                "DELETE".into(),
                thread_path(thread)?,
            ],
            stdin: None,
        }),
        Write::MarkAllRead { at } => {
            if !moment(at) {
                return Err("That is not a moment the notifications can be read up to".to_owned());
            }
            Ok(Sending {
                args: argv(&["api", "--method", "PUT", "notifications", "--input", "-"]),
                stdin: Some(json!({ "last_read_at": at }).to_string()),
            })
        }
        Write::Comment { subject, body } => {
            id(subject, "something a comment can be written on")?;
            body_ok(body, true)?;
            Ok(graphql(
                "AddComment",
                ADD_COMMENT,
                json!({ "subject": subject, "body": body }),
            ))
        }
        Write::Review {
            pull,
            verdict,
            body,
        } => {
            id(pull, "a pull request a review can be written of")?;
            body_ok(body, verdict.needs_words())?;
            let said = if body.trim().is_empty() {
                Value::Null
            } else {
                Value::String(body.to_owned())
            };
            Ok(graphql(
                "AddReview",
                ADD_REVIEW,
                json!({ "pull": pull, "event": verdict.event(), "body": said }),
            ))
        }
        Write::StartReview { pull } => {
            id(pull, "a pull request a review can be begun of")?;
            Ok(graphql(
                "StartReview",
                START_REVIEW,
                json!({ "pull": pull }),
            ))
        }
        Write::ThreadAdd {
            pull,
            path,
            line,
            side,
            start,
            body,
        } => {
            id(pull, "a pull request a comment can be written on")?;
            path_ok(path)?;
            line_ok(line)?;
            if let Some((start_line, _)) = start {
                line_ok(start_line)?;
            }
            body_ok(body, true)?;
            Ok(graphql(
                "AddThread",
                ADD_THREAD,
                json!({
                    "pull": pull,
                    "path": path,
                    "line": line,
                    "side": side.word(),
                    "startLine": start.map(|(line, _)| line),
                    "startSide": start.map(|(_, side)| side.word()),
                    "body": body,
                }),
            ))
        }
        Write::ThreadReply {
            thread,
            review,
            body,
        } => {
            id(thread, "a conversation")?;
            id(review, "a review an answer can wait in")?;
            body_ok(body, true)?;
            Ok(graphql(
                "AddReply",
                ADD_REPLY,
                json!({ "thread": thread, "review": review, "body": body }),
            ))
        }
        Write::PendingDelete { comment } => {
            id(comment, "a comment")?;
            Ok(graphql(
                "DeletePending",
                DELETE_COMMENT,
                json!({ "comment": comment }),
            ))
        }
        Write::ReviewSubmit {
            review,
            verdict,
            body,
        } => {
            id(review, "a review that can be sent")?;
            body_ok(body, false)?;
            let said = if body.trim().is_empty() {
                Value::Null
            } else {
                Value::String(body.to_owned())
            };
            Ok(graphql(
                "SubmitReview",
                SUBMIT_REVIEW,
                json!({ "review": review, "event": verdict.event(), "body": said }),
            ))
        }
        Write::ReviewDiscard { review } => {
            id(review, "a review that can be thrown away")?;
            Ok(graphql(
                "DiscardReview",
                DISCARD_REVIEW,
                json!({ "review": review }),
            ))
        }
        Write::ThreadResolve { thread, resolved } => {
            id(thread, "a conversation")?;
            let (name, query) = if resolved {
                ("ResolveThread", RESOLVE_THREAD)
            } else {
                ("UnresolveThread", UNRESOLVE_THREAD)
            };
            Ok(graphql(name, query, json!({ "thread": thread })))
        }
        Write::FileViewed { pull, path, viewed } => {
            id(pull, "a pull request")?;
            path_ok(path)?;
            let (name, query) = if viewed {
                ("MarkViewed", MARK_VIEWED)
            } else {
                ("UnmarkViewed", UNMARK_VIEWED)
            };
            Ok(graphql(name, query, json!({ "pull": pull, "path": path })))
        }
        Write::CloseIssue { issue, reason } => {
            id(issue, "an issue")?;
            Ok(graphql(
                "CloseIssue",
                CLOSE_ISSUE,
                json!({ "issue": issue, "reason": reason.state_reason() }),
            ))
        }
        Write::ReopenIssue { issue } => {
            id(issue, "an issue")?;
            Ok(graphql(
                "ReopenIssue",
                REOPEN_ISSUE,
                json!({ "issue": issue }),
            ))
        }
        Write::ClosePull { pull } => {
            id(pull, "a pull request")?;
            Ok(graphql("ClosePull", CLOSE_PULL, json!({ "pull": pull })))
        }
        Write::ReopenPull { pull } => {
            id(pull, "a pull request")?;
            Ok(graphql("ReopenPull", REOPEN_PULL, json!({ "pull": pull })))
        }
        Write::MergePull { pull, method, head } => {
            id(pull, "a pull request")?;
            if !commit(head) {
                return Err("That is not the commit the pull request was looked at on".to_owned());
            }
            Ok(graphql(
                "MergePull",
                MERGE_PULL,
                json!({ "pull": pull, "method": method.word(), "oid": head }),
            ))
        }
        Write::ReadyPull { pull } => {
            id(pull, "a pull request")?;
            Ok(graphql("ReadyPull", READY_PULL, json!({ "pull": pull })))
        }
        Write::CreateIssue {
            repo,
            title,
            body,
            assignee,
            template,
            parent,
        } => {
            id(repo, "a repository")?;
            title_ok(title)?;
            body_ok(body, false)?;
            if let Some(person) = assignee {
                id(person, "a person")?;
            }
            if let Some(name) = template {
                name_ok(name)?;
            }
            let mut variables = json!({
                "repo": repo,
                "title": title.trim(),
                "body": if body.trim().is_empty() { Value::Null } else { Value::String((*body).to_owned()) },
                "assignees": assignee.map_or_else(Vec::new, |person| vec![person]),
                "template": template.map_or(Value::Null, |name| Value::String(name.to_owned())),
            });
            if let Some(parent) = parent {
                id(parent, "an issue")?;
                variables["parent"] = Value::String((*parent).to_owned());
                return Ok(graphql("CreateSubIssue", CREATE_SUB_ISSUE, variables));
            }
            Ok(graphql("CreateIssue", CREATE_ISSUE, variables))
        }
        Write::Assign { subject, person } | Write::Unassign { subject, person } => {
            id(subject, "an issue")?;
            id(person, "a person")?;
            let (name, query) = if matches!(write, Write::Assign { .. }) {
                ("Assign", ASSIGN)
            } else {
                ("Unassign", UNASSIGN)
            };
            Ok(graphql(
                name,
                query,
                json!({ "subject": subject, "person": person }),
            ))
        }
    }
}

/// How a variable of a mutation is checked.
#[derive(Clone, Copy)]
enum Var {
    /// A node id of GitHub's.
    Id,
    /// One of the words, as GitHub spells them.
    OneOf(&'static [&'static str]),
    /// A commit's id.
    Commit,
    /// The person's words: a string within GitHub's limit, or nothing.
    Words,
    /// The title of an issue: one line of words that is not empty, within GitHub's limit.
    Title,
    /// The name of an issue template, or nothing.
    Name,
    /// No one, or one person: a list of at most one node id.
    Person,
    /// The path of a file.
    Path,
    /// A line number of a file.
    Line,
    /// No line, or a line number.
    MaybeLine,
    /// No side, or one of the words.
    MaybeOneOf(&'static [&'static str]),
    /// Words that are not empty, within GitHub's limit.
    Said,
}

impl Var {
    fn holds(self, value: &Value) -> bool {
        match self {
            Self::Id => value
                .as_str()
                .is_some_and(|id| validate::node_id(id).is_some()),
            Self::OneOf(words) => value.as_str().is_some_and(|word| words.contains(&word)),
            Self::Commit => value.as_str().is_some_and(commit),
            Self::Words => {
                value.is_null()
                    || value
                        .as_str()
                        .is_some_and(|words| words.chars().count() <= BODY_MOST)
            }
            Self::Title => value.as_str().is_some_and(|title| title_ok(title).is_ok()),
            Self::Path => value.as_str().is_some_and(|path| path_ok(path).is_ok()),
            Self::Line => value.as_u64().is_some_and(|line| line_ok(line).is_ok()),
            Self::MaybeLine => {
                value.is_null() || value.as_u64().is_some_and(|line| line_ok(line).is_ok())
            }
            Self::MaybeOneOf(words) => {
                value.is_null() || value.as_str().is_some_and(|word| words.contains(&word))
            }
            Self::Said => value.as_str().is_some_and(|words| {
                !words.trim().is_empty() && words.chars().count() <= BODY_MOST
            }),
            Self::Name => {
                value.is_null() || value.as_str().is_some_and(|name| name_ok(name).is_ok())
            }
            Self::Person => value.as_array().is_some_and(|people| {
                people.len() <= 1
                    && people.iter().all(|person| {
                        person
                            .as_str()
                            .is_some_and(|id| validate::node_id(id).is_some())
                    })
            }),
        }
    }
}

/// A mutation that may be sent: its name, its text exactly as it is written here, and its variables
/// with what each may hold (no other variable is allowed).
struct Mutation {
    name: &'static str,
    query: &'static str,
    variables: &'static [(&'static str, Var)],
}

const MUTATIONS: &[Mutation] = &[
    Mutation {
        name: "AddComment",
        query: ADD_COMMENT,
        variables: &[("subject", Var::Id), ("body", Var::Words)],
    },
    Mutation {
        name: "AddReview",
        query: ADD_REVIEW,
        variables: &[
            ("pull", Var::Id),
            (
                "event",
                Var::OneOf(&["COMMENT", "APPROVE", "REQUEST_CHANGES"]),
            ),
            ("body", Var::Words),
        ],
    },
    Mutation {
        name: "StartReview",
        query: START_REVIEW,
        variables: &[("pull", Var::Id)],
    },
    Mutation {
        name: "AddThread",
        query: ADD_THREAD,
        variables: &[
            ("pull", Var::Id),
            ("path", Var::Path),
            ("line", Var::Line),
            ("side", Var::OneOf(&["LEFT", "RIGHT"])),
            ("startLine", Var::MaybeLine),
            ("startSide", Var::MaybeOneOf(&["LEFT", "RIGHT"])),
            ("body", Var::Said),
        ],
    },
    Mutation {
        name: "AddReply",
        query: ADD_REPLY,
        variables: &[
            ("thread", Var::Id),
            ("review", Var::Id),
            ("body", Var::Said),
        ],
    },
    Mutation {
        name: "DeletePending",
        query: DELETE_COMMENT,
        variables: &[("comment", Var::Id)],
    },
    Mutation {
        name: "SubmitReview",
        query: SUBMIT_REVIEW,
        variables: &[
            ("review", Var::Id),
            (
                "event",
                Var::OneOf(&["COMMENT", "APPROVE", "REQUEST_CHANGES"]),
            ),
            ("body", Var::Words),
        ],
    },
    Mutation {
        name: "DiscardReview",
        query: DISCARD_REVIEW,
        variables: &[("review", Var::Id)],
    },
    Mutation {
        name: "ResolveThread",
        query: RESOLVE_THREAD,
        variables: &[("thread", Var::Id)],
    },
    Mutation {
        name: "UnresolveThread",
        query: UNRESOLVE_THREAD,
        variables: &[("thread", Var::Id)],
    },
    Mutation {
        name: "MarkViewed",
        query: MARK_VIEWED,
        variables: &[("pull", Var::Id), ("path", Var::Path)],
    },
    Mutation {
        name: "UnmarkViewed",
        query: UNMARK_VIEWED,
        variables: &[("pull", Var::Id), ("path", Var::Path)],
    },
    Mutation {
        name: "CloseIssue",
        query: CLOSE_ISSUE,
        variables: &[
            ("issue", Var::Id),
            ("reason", Var::OneOf(&["COMPLETED", "NOT_PLANNED"])),
        ],
    },
    Mutation {
        name: "ReopenIssue",
        query: REOPEN_ISSUE,
        variables: &[("issue", Var::Id)],
    },
    Mutation {
        name: "ClosePull",
        query: CLOSE_PULL,
        variables: &[("pull", Var::Id)],
    },
    Mutation {
        name: "ReopenPull",
        query: REOPEN_PULL,
        variables: &[("pull", Var::Id)],
    },
    Mutation {
        name: "MergePull",
        query: MERGE_PULL,
        variables: &[
            ("pull", Var::Id),
            ("method", Var::OneOf(&["MERGE", "SQUASH", "REBASE"])),
            ("oid", Var::Commit),
        ],
    },
    Mutation {
        name: "ReadyPull",
        query: READY_PULL,
        variables: &[("pull", Var::Id)],
    },
    Mutation {
        name: "Assign",
        query: ASSIGN,
        variables: &[("subject", Var::Id), ("person", Var::Id)],
    },
    Mutation {
        name: "CreateIssue",
        query: CREATE_ISSUE,
        variables: &[
            ("repo", Var::Id),
            ("title", Var::Title),
            ("body", Var::Words),
            ("assignees", Var::Person),
            ("template", Var::Name),
        ],
    },
    Mutation {
        name: "CreateSubIssue",
        query: CREATE_SUB_ISSUE,
        variables: &[
            ("repo", Var::Id),
            ("title", Var::Title),
            ("body", Var::Words),
            ("assignees", Var::Person),
            ("template", Var::Name),
            ("parent", Var::Id),
        ],
    },
    Mutation {
        name: "Unassign",
        query: UNASSIGN,
        variables: &[("subject", Var::Id), ("person", Var::Id)],
    },
];

/// Whether `sending` is one of the writes there are, and nothing else: the arguments are exactly those
/// of one of the notifications' calls or of GraphQL, and a GraphQL body is one of the mutations as they
/// are written here, with the variables it names and no other, each of what it may hold (a review's
/// event is not a dismissal).
#[must_use]
pub fn allowed(sending: &Sending) -> bool {
    let args: Vec<&str> = sending.args.iter().map(String::as_str).collect();
    let of_thread = |path: &str| {
        path.strip_prefix("notifications/threads/")
            .is_some_and(|thread| validate::thread(thread).is_some())
    };
    match args.as_slice() {
        ["api", "--method", "PATCH" | "DELETE", path] => {
            return sending.stdin.is_none() && of_thread(path);
        }
        ["api", "--method", "PUT", "notifications", "--input", "-"] => {
            let Some(body) = sending
                .stdin
                .as_deref()
                .and_then(|text| serde_json::from_str::<Value>(text).ok())
            else {
                return false;
            };
            return body.as_object().is_some_and(|object| {
                object.len() == 1
                    && object
                        .get("last_read_at")
                        .and_then(Value::as_str)
                        .is_some_and(moment)
            });
        }
        ["api", "graphql", "--input", "-"] => {}
        _ => return false,
    }
    let Some(body) = sending
        .stdin
        .as_deref()
        .and_then(|text| serde_json::from_str::<Value>(text).ok())
    else {
        return false;
    };
    let (Some(name), Some(query)) = (
        body.get("operationName").and_then(Value::as_str),
        body.get("query").and_then(Value::as_str),
    ) else {
        return false;
    };
    let Some(mutation) = MUTATIONS
        .iter()
        .find(|mutation| mutation.name == name && mutation.query == query)
    else {
        return false;
    };
    let Some(variables) = body.get("variables").and_then(Value::as_object) else {
        return false;
    };
    variables.len() == mutation.variables.len()
        && mutation
            .variables
            .iter()
            .all(|(key, var)| variables.get(*key).is_some_and(|value| var.holds(value)))
}

/// Whether a call looks like a write: a method of its own, a field to send, or a GraphQL body whose
/// operation is a mutation. What asks GitHub to read refuses it (`Client::run_in`).
#[must_use]
pub fn looks_like_write(args: &[String], stdin: Option<&str>) -> bool {
    let sends = args.iter().any(|arg| {
        matches!(
            arg.as_str(),
            "--method" | "-X" | "-f" | "-F" | "--field" | "--raw-field"
        ) || arg.starts_with("--method=")
            || arg.starts_with("--field=")
            || arg.starts_with("--raw-field=")
    });
    let mutation = stdin
        .and_then(|text| serde_json::from_str::<Value>(text).ok())
        .and_then(|body| body.get("query").and_then(Value::as_str).map(str::to_owned))
        .is_some_and(|query| query.trim_start().starts_with("mutation"));
    sends || mutation
}

/// Whether the words of a failed run leave it open that GitHub got the write: the request may have
/// gone out and the answer not come back.
/// Whether what GitHub answered has the result of a write in its `data`, whatever else it said: the
/// answer of a write that failed in a part carries it, and that part may have been made.
fn partly_done(out: &str) -> bool {
    serde_json::from_str::<Value>(out)
        .ok()
        .and_then(|answer| answer.get("data").and_then(Value::as_object).cloned())
        .is_some_and(|data| data.values().any(|value| !value.is_null()))
}

/// Whether the `data` of a write's answer that has no error says something was made: what the write asks
/// back is there. GitHub answers some writes it made nothing of with no error and an empty result: an
/// answer into a review that is not waiting any more (`{"comment": null}`), a comment on a line that is not
/// in the diff (`{"thread": null}`).
fn made_something(data: &Value) -> bool {
    data.as_object().is_some_and(|data| {
        data.values().any(|payload| match payload {
            Value::Object(fields) => fields.values().any(|value| !value.is_null()),
            other => !other.is_null(),
        })
    })
}

fn ambiguous(said: &str) -> bool {
    let said = said.to_ascii_lowercase();
    [
        "(http 5",
        "timeout",
        "timed out",
        "deadline exceeded",
        "connection reset",
        "unexpected eof",
        "eof",
        "broken pipe",
        "request canceled",
    ]
    .iter()
    .any(|sign| said.contains(sign))
}

impl Client {
    /// Makes `write`: the call is built here from the allowlist and checked against it, then run once.
    ///
    /// # Errors
    ///
    /// `Bad` where the words are not what the write takes, `Refused` where it was not made, `Lost`
    /// where GitHub may have it and did not say.
    pub fn write(&self, write: &Write<'_>) -> Result<(), Failed> {
        self.send(write).map(|_| ())
    }

    /// Makes `write` as `write` does, and gives the `data` GitHub answered with (null where the call was
    /// not GraphQL): what an issue that was made is, for a write that makes something.
    ///
    /// # Errors
    ///
    /// As `write`.
    pub fn send(&self, write: &Write<'_>) -> Result<Value, Failed> {
        let sending = prepare(write).map_err(Failed::Bad)?;
        if !allowed(&sending) {
            return Err(Failed::Refused(Problem::Failed(
                "that is not a write ghpen makes".to_owned(),
            )));
        }
        let call = Call {
            args: &sending.args,
            stdin: sending.stdin.as_deref(),
            limit: Duration::from_secs(WRITE_SECONDS),
            dir: None,
            max: Some(1024 * 1024),
        };
        // (The page letting go of the call does not stop a write that has gone out: nothing here is
        // `stopped`.)
        let ran = match self.gh.run(&call, &|| false) {
            Err(why) if why.kind() == io::ErrorKind::NotFound => {
                return Err(Failed::Refused(Problem::Missing));
            }
            Err(why)
                if matches!(
                    why.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
                ) =>
            {
                return Err(Failed::Lost(format!(
                    "GitHub did not answer in {WRITE_SECONDS} seconds"
                )));
            }
            Err(why) => {
                return Err(Failed::Refused(Problem::Failed(format!(
                    "gh could not be run: {why}"
                ))));
            }
            Ok(ran) => ran,
        };
        if !ran.ok {
            let said = format!("{}\n{}", ran.err, ran.out);
            let line = words(&ran.reason(&ran.out));
            if sending.args.get(1).map(String::as_str) == Some("graphql") && partly_done(&ran.out) {
                // `gh` says an error and GitHub's answer has a part of the write in it: it may have been made.
                return Err(Failed::Lost(line));
            }
            return Err(if signed_out(&said) {
                Failed::Refused(Problem::SignedOut(words(&ran.err)))
            } else if rate_limited(&said) {
                Failed::Refused(Problem::RateLimited { until: None })
            } else if ambiguous(&said) {
                Failed::Lost(line)
            } else {
                Failed::Refused(Problem::Failed(line))
            });
        }
        if sending.args.get(1).map(String::as_str) != Some("graphql") {
            // (The notifications' calls: the answer is no content, or a word about the background.)
            return Ok(Value::Null);
        }
        let answer: Option<Value> = serde_json::from_str(&ran.out).ok();
        let Some(answer) = answer else {
            // The call ended well and what it said is not GitHub's: it may have been made.
            return Err(Failed::Lost(
                "GitHub answered with what is not JSON".to_owned(),
            ));
        };
        if let Some(errors) = answer.get("errors").and_then(Value::as_array)
            && let Some(first) = errors.first()
        {
            if partly_done(&ran.out) {
                return Err(Failed::Lost(words(
                    first
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("GitHub did not take all of it"),
                )));
            }
            let message = first
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("GitHub did not take it");
            return Err(Failed::Refused(if rate_limited(message) {
                Problem::RateLimited { until: None }
            } else {
                Problem::Failed(words(message))
            }));
        }
        let data = answer.get("data").cloned().unwrap_or(Value::Null);
        if made_something(&data) {
            Ok(data)
        } else {
            Err(Failed::Refused(Problem::Failed(
                "GitHub made nothing of it: the pull request may have changed since it was read. Send it again"
                    .to_owned(),
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_write_whose_answer_asks_back_nothing_made_nothing() {
        // GitHub's own answers (2026-11-27).
        let made = |text: &str| super::made_something(&serde_json::from_str(text).unwrap());
        assert!(made(
            r#"{"addPullRequestReviewThreadReply":{"comment":{"id":"PRRC_1","state":"PENDING"}}}"#
        ));
        assert!(made(
            r#"{"deletePullRequestReviewComment":{"pullRequestReview":{"id":"PRR_1"}}}"#
        ));
        assert!(!made(
            r#"{"addPullRequestReviewThreadReply":{"comment":null}}"#
        ));
        assert!(!made(r#"{"addPullRequestReviewThread":{"thread":null}}"#));
        assert!(!made(r#"{"submitPullRequestReview":null}"#));
    }

    use std::sync::{Arc, Mutex, PoisonError};

    use super::*;
    use crate::github::exec::Gh;
    use crate::work::runner::Ran;

    /// A `gh` that keeps what it was asked and says what it is told.
    struct Recorder {
        asked: Mutex<Vec<(Vec<String>, Option<String>)>>,
        answer: Mutex<io::Result<Ran>>,
    }

    impl Recorder {
        fn saying(answer: io::Result<Ran>) -> Arc<Self> {
            Arc::new(Self {
                asked: Mutex::new(Vec::new()),
                answer: Mutex::new(answer),
            })
        }

        fn asked(&self) -> usize {
            self.asked
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .len()
        }
    }

    impl Gh for Recorder {
        fn run(&self, call: &Call<'_>, _: &dyn Fn() -> bool) -> io::Result<Ran> {
            self.asked
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((call.args.to_vec(), call.stdin.map(str::to_owned)));
            match &*self.answer.lock().unwrap_or_else(PoisonError::into_inner) {
                Ok(ran) => Ok(ran.clone()),
                Err(why) => Err(io::Error::new(why.kind(), why.to_string())),
            }
        }
    }

    fn ran(ok: bool, out: &str, err: &str) -> io::Result<Ran> {
        Ok(Ran {
            ok,
            out: out.to_owned(),
            err: err.to_owned(),
        })
    }

    const ID: &str = "PR_kwDOABCD1234";

    #[test]
    fn each_of_the_writes_is_a_call_the_list_allows() {
        let mark = prepare(&Write::MarkRead { thread: "9001" }).unwrap();
        assert_eq!(
            mark.args,
            ["api", "--method", "PATCH", "notifications/threads/9001"]
        );
        assert!(allowed(&mark));
        let comment = prepare(&Write::Comment {
            subject: ID,
            body: "Looks right.\nSecond line.",
        })
        .unwrap();
        assert!(allowed(&comment));
        // The body is one line, and the words are a variable of it, never part of the query.
        let stdin = comment.stdin.as_deref().unwrap();
        assert!(!stdin.contains('\n'));
        assert!(!ADD_COMMENT.contains("Looks right"));
        for verdict in [Verdict::Comment, Verdict::Approve, Verdict::RequestChanges] {
            let review = prepare(&Write::Review {
                pull: ID,
                verdict,
                body: "Read it twice.",
            })
            .unwrap();
            assert!(allowed(&review), "{verdict:?}");
            let body: Value = serde_json::from_str(review.stdin.as_deref().unwrap()).unwrap();
            assert_eq!(body["variables"]["event"], verdict.event());
        }
    }

    const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";
    const ME: &str = "U_kgDOme";

    fn variables(sending: &Sending) -> Value {
        let body: Value = serde_json::from_str(sending.stdin.as_deref().unwrap()).unwrap();
        body["variables"].clone()
    }

    #[test]
    fn what_is_finished_from_a_list_is_each_a_call_the_list_allows() {
        let done = prepare(&Write::Done { thread: "9001" }).unwrap();
        assert_eq!(
            done.args,
            ["api", "--method", "DELETE", "notifications/threads/9001"]
        );
        assert!(allowed(&done));
        let all = prepare(&Write::MarkAllRead {
            at: "2026-11-26T10:00:00Z",
        })
        .unwrap();
        assert_eq!(
            all.args,
            ["api", "--method", "PUT", "notifications", "--input", "-"]
        );
        assert_eq!(
            all.stdin.as_deref(),
            Some(r#"{"last_read_at":"2026-11-26T10:00:00Z"}"#)
        );
        assert!(allowed(&all));
        let closed = prepare(&Write::CloseIssue {
            issue: ID,
            reason: Reason::NotPlanned,
        })
        .unwrap();
        assert!(allowed(&closed));
        assert_eq!(
            variables(&closed),
            json!({ "issue": ID, "reason": "NOT_PLANNED" })
        );
        for (write, name) in [
            (Write::ReopenIssue { issue: ID }, "ReopenIssue"),
            (Write::ClosePull { pull: ID }, "ClosePull"),
            (Write::ReopenPull { pull: ID }, "ReopenPull"),
            (Write::ReadyPull { pull: ID }, "ReadyPull"),
        ] {
            let sending = prepare(&write).unwrap();
            assert!(allowed(&sending), "{name}");
            assert!(sending.stdin.as_deref().unwrap().contains(name));
            let key = if name.ends_with("Issue") {
                "issue"
            } else {
                "pull"
            };
            assert_eq!(variables(&sending), json!({ key: ID }), "{name}");
        }
        // A merge says how, and onto which head the person looked.
        for (method, word) in [
            (Method::Merge, "MERGE"),
            (Method::Squash, "SQUASH"),
            (Method::Rebase, "REBASE"),
        ] {
            let merge = prepare(&Write::MergePull {
                pull: ID,
                method,
                head: HEAD,
            })
            .unwrap();
            assert!(allowed(&merge), "{word}");
            assert_eq!(
                variables(&merge),
                json!({ "pull": ID, "method": word, "oid": HEAD })
            );
        }
        // Assigning names the issue and the person themselves, the one id the program holds.
        for (write, name) in [
            (
                Write::Assign {
                    subject: ID,
                    person: ME,
                },
                "Assign",
            ),
            (
                Write::Unassign {
                    subject: ID,
                    person: ME,
                },
                "Unassign",
            ),
        ] {
            let sending = prepare(&write).unwrap();
            assert!(allowed(&sending), "{name}");
            assert_eq!(variables(&sending), json!({ "subject": ID, "person": ME }));
        }
    }

    #[test]
    fn an_issue_made_is_one_of_two_calls_the_list_allows_and_the_words_are_checked() {
        let plain = prepare(&Write::CreateIssue {
            repo: "R_kgDOapi",
            title: "  Send Retry-After on 503  ",
            body: "### What happens\nA 503 has no header.",
            assignee: Some(ME),
            template: Some("Bug report"),
            parent: None,
        })
        .unwrap();
        assert!(allowed(&plain));
        let said = variables(&plain);
        assert_eq!(said["title"], "Send Retry-After on 503");
        assert_eq!(said["assignees"], json!([ME]));
        assert_eq!(said["template"], "Bug report");
        assert!(said.get("parent").is_none());
        // The words are a variable of one line, never part of the query.
        assert!(!plain.stdin.as_deref().unwrap().contains('\n'));
        assert!(!CREATE_ISSUE.contains("Retry-After"));
        // No assignee, no template, no words: nothing is sent for them, and a blank body is none.
        let bare = prepare(&Write::CreateIssue {
            repo: "R_kgDOapi",
            title: "T",
            body: " \n ",
            assignee: None,
            template: None,
            parent: None,
        })
        .unwrap();
        assert!(allowed(&bare));
        let said = variables(&bare);
        assert_eq!(said["assignees"], json!([]));
        assert!(said["body"].is_null() && said["template"].is_null());
        // Under a parent it is the other call, which names the parent.
        let sub = prepare(&Write::CreateIssue {
            repo: "R_kgDOapi",
            title: "T",
            body: "",
            assignee: Some(ME),
            template: None,
            parent: Some("I_kwDOparent"),
        })
        .unwrap();
        assert!(allowed(&sub));
        assert_eq!(variables(&sub)["parent"], "I_kwDOparent");
        assert!(!CREATE_ISSUE.contains("parentIssueId"));
        // What is not an issue's: no title, a title of two lines or too long, a repository or a person or
        // a parent that is not an id, a template with a control in its name, more words than GitHub takes.
        let with = |change: &dyn Fn(&mut Value)| {
            let mut sending = sub.clone();
            let mut body: Value = serde_json::from_str(sending.stdin.as_deref().unwrap()).unwrap();
            change(&mut body["variables"]);
            sending.stdin = Some(body.to_string());
            sending
        };
        for sending in [
            with(&|v| v["title"] = json!("")),
            with(&|v| v["title"] = json!("two\nlines")),
            with(&|v| v["title"] = json!("x".repeat(TITLE_MOST + 1))),
            with(&|v| v["repo"] = json!("a b")),
            with(&|v| v["assignees"] = json!([ME, ME])),
            with(&|v| v["assignees"] = json!(["a b"])),
            with(&|v| v["assignees"] = json!(ME)),
            with(&|v| v["parent"] = json!("a/b")),
            with(&|v| v["template"] = json!("a\u{7}b")),
            with(&|v| v["body"] = json!("x".repeat(BODY_MOST + 1))),
            with(&|v| v["labelIds"] = json!([ME])),
        ] {
            assert!(!allowed(&sending), "{sending:?}");
        }
        for (title, body) in [
            ("", ""),
            ("a\nb", ""),
            ("T", &"x".repeat(BODY_MOST + 1)[..]),
        ] {
            assert!(
                prepare(&Write::CreateIssue {
                    repo: "R_kgDOapi",
                    title,
                    body,
                    assignee: None,
                    template: None,
                    parent: None,
                })
                .is_err(),
                "{title:?}"
            );
        }
    }

    #[test]
    fn the_words_the_page_gives_a_close_and_a_merge_are_the_ones_there_are() {
        assert_eq!(Reason::of("completed"), Some(Reason::Completed));
        assert_eq!(Reason::of("not-planned"), Some(Reason::NotPlanned));
        for not in ["duplicate", "DUPLICATE", "COMPLETED", ""] {
            assert_eq!(Reason::of(not), None, "{not:?}");
        }
        assert_eq!(Method::of("squash").map(Method::word), Some("SQUASH"));
        for not in ["auto", "queue", "SQUASH", ""] {
            assert_eq!(Method::of(not), None, "{not:?}");
        }
        // The head is a commit's id, the moment is GitHub's own form of one.
        for not in ["", "main", "0123", &"g".repeat(40), &format!("{HEAD}0")] {
            assert!(
                prepare(&Write::MergePull {
                    pull: ID,
                    method: Method::Merge,
                    head: not
                })
                .is_err(),
                "{not:?}"
            );
        }
        for not in [
            "",
            "yesterday",
            "2026-11-26",
            "2026-11-26T10:00:00",
            "2026-11-26 10:00:00Z",
        ] {
            assert!(prepare(&Write::MarkAllRead { at: not }).is_err(), "{not:?}");
        }
        assert!(prepare(&Write::Done { thread: "../x" }).is_err());
        assert!(
            prepare(&Write::Assign {
                subject: ID,
                person: "a b"
            })
            .is_err()
        );
    }

    #[test]
    fn a_verdict_has_no_word_for_a_dismissal_and_its_words_come_from_the_page_as_three() {
        for (word, event) in [
            ("comment", "COMMENT"),
            ("approve", "APPROVE"),
            ("changes", "REQUEST_CHANGES"),
        ] {
            assert_eq!(Verdict::of(word).map(Verdict::event), Some(event));
        }
        for not in ["dismiss", "DISMISS", "request_changes", "", "merge"] {
            assert_eq!(Verdict::of(not), None, "{not:?}");
        }
        // (Whatever the three are, none says DISMISS.)
        for verdict in [Verdict::Comment, Verdict::Approve, Verdict::RequestChanges] {
            assert_ne!(verdict.event(), "DISMISS");
        }
    }

    #[test]
    fn the_words_a_write_needs_are_checked_before_anything_is_run() {
        // An approval may have none; a comment and the other verdicts must.
        assert!(
            prepare(&Write::Review {
                pull: ID,
                verdict: Verdict::Approve,
                body: "  "
            })
            .is_ok()
        );
        for verdict in [Verdict::Comment, Verdict::RequestChanges] {
            assert!(
                prepare(&Write::Review {
                    pull: ID,
                    verdict,
                    body: " \n"
                })
                .is_err()
            );
        }
        assert!(
            prepare(&Write::Comment {
                subject: ID,
                body: ""
            })
            .is_err()
        );
        let long = "x".repeat(BODY_MOST + 1);
        assert!(
            prepare(&Write::Comment {
                subject: ID,
                body: &long
            })
            .is_err()
        );
        // What names the thing is of what GitHub makes its ids of.
        for not in ["", "a b", "x;y", "../x", "a\"b", &"x".repeat(201)] {
            assert!(
                prepare(&Write::Comment {
                    subject: not,
                    body: "hi"
                })
                .is_err(),
                "{not:?}"
            );
            assert!(
                prepare(&Write::MarkRead { thread: not }).is_err(),
                "{not:?}"
            );
        }
    }

    #[test]
    fn what_the_list_does_not_name_is_not_allowed() {
        let graphql = argv(&["api", "graphql", "--input", "-"]);
        let body = |query: &str, name: &str, variables: Value| {
            Some(
                json!({ "operationName": name, "query": query, "variables": variables })
                    .to_string(),
            )
        };
        let dismissed = Sending {
            args: graphql.clone(),
            stdin: body(
                ADD_REVIEW,
                "AddReview",
                json!({ "pull": ID, "event": "DISMISS" }),
            ),
        };
        let merged = Sending {
            args: graphql.clone(),
            stdin: body(
                "mutation Merge($id: ID!) { mergePullRequest(input: { pullRequestId: $id }) { clientMutationId } }",
                "Merge",
                json!({ "id": ID }),
            ),
        };
        // A comment's name on another mutation's query, and a query that has one more word in it.
        let swapped = Sending {
            args: graphql.clone(),
            stdin: body(
                "mutation AddComment($subject: ID!) { deleteIssue(input: { issueId: $subject }) { clientMutationId } }",
                "AddComment",
                json!({ "subject": ID }),
            ),
        };
        let extended = Sending {
            args: graphql.clone(),
            stdin: body(
                &format!("{ADD_COMMENT} "),
                "AddComment",
                json!({ "subject": ID, "body": "x" }),
            ),
        };
        let deleted = Sending {
            args: argv(&["api", "--method", "DELETE", "repos/acme/api"]),
            stdin: None,
        };
        let subscribed = Sending {
            args: argv(&[
                "api",
                "--method",
                "PATCH",
                "notifications/threads/9/subscription",
            ]),
            stdin: None,
        };
        let put = Sending {
            args: argv(&["api", "--method", "PUT", "notifications/threads/9"]),
            stdin: None,
        };
        let merged_rest = Sending {
            args: argv(&["api", "--method", "PUT", "repos/acme/api/pulls/1/merge"]),
            stdin: None,
        };
        let with_field = Sending {
            args: argv(&[
                "api",
                "--method",
                "PATCH",
                "notifications/threads/9",
                "-f",
                "x=1",
            ]),
            stdin: None,
        };
        // What is not one of the writes, though it is next to one: a duplicate, a head that is not a
        // commit, a person added to a body that names one, a field beside the moment, another thread's
        // call, a deletion of anything that is not a notification.
        let with = |sending: &Sending, key: &str, value: Value| {
            let mut body: Value = serde_json::from_str(sending.stdin.as_deref().unwrap()).unwrap();
            body["variables"][key] = value;
            Sending {
                args: sending.args.clone(),
                stdin: Some(body.to_string()),
            }
        };
        let close = prepare(&Write::CloseIssue {
            issue: ID,
            reason: Reason::Completed,
        })
        .unwrap();
        let merge = prepare(&Write::MergePull {
            pull: ID,
            method: Method::Merge,
            head: HEAD,
        })
        .unwrap();
        let assign = prepare(&Write::Assign {
            subject: ID,
            person: ME,
        })
        .unwrap();
        let all = prepare(&Write::MarkAllRead {
            at: "2026-11-26T10:00:00Z",
        })
        .unwrap();
        let more = Sending {
            args: all.args.clone(),
            stdin: Some(
                json!({ "last_read_at": "2026-11-26T10:00:00Z", "read": false }).to_string(),
            ),
        };
        let later = Sending {
            args: all.args.clone(),
            stdin: Some(json!({ "last_read_at": "tomorrow" }).to_string()),
        };
        let removed = Sending {
            args: argv(&[
                "api",
                "--method",
                "DELETE",
                "notifications/threads/9/subscription",
            ]),
            stdin: None,
        };
        let unnamed = Sending {
            args: all.args.clone(),
            stdin: None,
        };
        for sending in [
            dismissed,
            merged,
            swapped,
            extended,
            deleted,
            subscribed,
            put,
            merged_rest,
            with_field,
            with(&close, "reason", json!("DUPLICATE")),
            with(&close, "duplicateOf", json!(ID)),
            with(&merge, "oid", json!("main")),
            with(&merge, "method", json!("AUTO")),
            with(&assign, "person", json!("a b")),
            with(&assign, "other", json!(ID)),
            more,
            later,
            removed,
            unnamed,
        ] {
            assert!(!allowed(&sending), "{sending:?}");
        }
    }

    #[test]
    fn a_read_that_looks_like_a_write_is_refused_before_gh_is_run() {
        let gh = Recorder::saying(ran(true, "{}", ""));
        let client = Client::new(gh.clone());
        let mutation = json!({ "query": "mutation { x }", "variables": {} }).to_string();
        let hostile = [
            (argv(&["api", "--method", "DELETE", "repos/a/b"]), None),
            (argv(&["api", "-X", "PUT", "repos/a/b"]), None),
            (argv(&["api", "notifications", "-f", "read=true"]), None),
            (argv(&["api", "graphql", "--input", "-"]), Some(mutation)),
        ];
        for (args, stdin) in &hostile {
            assert!(looks_like_write(args, stdin.as_deref()), "{args:?}");
            let refused = client.run(args, stdin.as_deref(), 3, &|| false);
            assert!(refused.is_err(), "{args:?}");
        }
        assert_eq!(gh.asked(), 0, "gh was not run for any of them");
        // What a person types to search is data, not an operation: a search for "mutation" is a read.
        let search = json!({
            "query": "query Search($q: String!) { search(query: $q, type: ISSUE, first: 1) { issueCount } }",
            "variables": { "q": "mutation" },
        })
        .to_string();
        assert!(!looks_like_write(
            &argv(&["api", "graphql", "--input", "-"]),
            Some(&search)
        ));
        assert!(!looks_like_write(
            &argv(&["api", "notifications?all=true"]),
            None
        ));
    }

    #[test]
    fn a_write_is_run_once_and_a_lost_answer_is_said_and_never_sent_again() {
        let ok = r#"{"data":{"addComment":{"commentEdge":{"node":{"id":"IC_1","url":"https://github.com/x"}}}}}"#;
        let gh = Recorder::saying(ran(true, ok, ""));
        let client = Client::new(gh.clone());
        let write = Write::Comment {
            subject: ID,
            body: "hi",
        };
        assert_eq!(client.write(&write), Ok(()));
        assert_eq!(gh.asked(), 1);
        // The call timed out: it may have been made. One run, and a `Lost` that says so.
        let gh = Recorder::saying(Err(io::Error::new(io::ErrorKind::TimedOut, "slow")));
        let client = Client::new(gh.clone());
        assert!(matches!(client.write(&write), Err(Failed::Lost(_))));
        assert_eq!(gh.asked(), 1, "the program does not send a write again");
        // A 502 and a call that ended well with what is not JSON are lost too; a 422 is a no.
        let gh = Recorder::saying(ran(false, "", "gh: Bad Gateway (HTTP 502)\n"));
        assert!(matches!(
            Client::new(gh).write(&write),
            Err(Failed::Lost(_))
        ));
        let gh = Recorder::saying(ran(true, "<html>", ""));
        assert!(matches!(
            Client::new(gh).write(&write),
            Err(Failed::Lost(_))
        ));
        let gh = Recorder::saying(ran(false, "", "gh: Validation Failed (HTTP 422)\n"));
        assert!(matches!(
            Client::new(gh).write(&write),
            Err(Failed::Refused(Problem::Failed(_)))
        ));
        // GraphQL's own refusal is a no, with its words.
        let refused = r#"{"data":null,"errors":[{"type":"UNPROCESSABLE","message":"Can not approve your own pull request"}]}"#;
        let gh = Recorder::saying(ran(true, refused, ""));
        let review = Write::Review {
            pull: ID,
            verdict: Verdict::Approve,
            body: "",
        };
        assert_eq!(
            Client::new(gh).write(&review),
            Err(Failed::Refused(Problem::Failed(
                "Can not approve your own pull request".to_owned()
            )))
        );
        // An error beside a result: `gh` ends with a failure and says the body, which has the part of the
        // write that was made. That is not a no: it may have been made, and is said so.
        let partly = r#"{"data":{"createIssue":{"issue":{"id":"I_kwDOABC1","number":9,"url":"https://github.com/o/r/issues/9"}}},"errors":[{"message":"Could not resolve to a node with the global id of 'x'"}]}"#;
        let gh = Recorder::saying(ran(false, partly, "gh: Could not resolve\n"));
        assert!(matches!(
            Client::new(gh.clone()).write(&review),
            Err(Failed::Lost(_))
        ));
        let gh = Recorder::saying(ran(true, partly, ""));
        assert!(matches!(
            Client::new(gh).write(&review),
            Err(Failed::Lost(_))
        ));
    }

    const REVIEW_ID: &str = "PRR_kwDOreview1";
    const THREAD_ID: &str = "PRRT_kwDOthread1";

    #[test]
    fn what_waits_in_a_review_is_written_by_calls_the_list_allows() {
        let begun = prepare(&Write::StartReview { pull: ID }).unwrap();
        assert!(allowed(&begun));
        assert_eq!(variables(&begun), json!({ "pull": ID }));
        // A comment on one line, and on a span from the old file's line to the new file's.
        let line = prepare(&Write::ThreadAdd {
            pull: ID,
            path: "src/api/limits.rs",
            line: 48,
            side: Side::Right,
            start: None,
            body: "Why not a constant?\nSecond line.",
        })
        .unwrap();
        assert!(allowed(&line));
        assert_eq!(line.args, ["api", "graphql", "--input", "-"]);
        assert_eq!(
            variables(&line),
            json!({ "pull": ID, "path": "src/api/limits.rs", "line": 48, "side": "RIGHT",
                    "startLine": null, "startSide": null, "body": "Why not a constant?\nSecond line." })
        );
        // (The words and the path are variables, never part of the query, and the body is one line.)
        assert!(!line.stdin.as_deref().unwrap().contains('\n'));
        assert!(!ADD_THREAD.contains("constant") && !ADD_THREAD.contains("limits.rs"));
        let span = prepare(&Write::ThreadAdd {
            pull: ID,
            path: "a b/c.rs",
            line: 47,
            side: Side::Right,
            start: Some((45, Side::Left)),
            body: "x",
        })
        .unwrap();
        assert!(allowed(&span));
        assert_eq!(variables(&span)["startLine"], 45);
        assert_eq!(variables(&span)["startSide"], "LEFT");
        let reply = prepare(&Write::ThreadReply {
            thread: THREAD_ID,
            review: REVIEW_ID,
            body: "Done.",
        })
        .unwrap();
        assert!(allowed(&reply));
        assert_eq!(
            variables(&reply),
            json!({ "thread": THREAD_ID, "review": REVIEW_ID, "body": "Done." })
        );
        let deleted = prepare(&Write::PendingDelete { comment: "PRRC_1" }).unwrap();
        assert!(allowed(&deleted));
        for verdict in [Verdict::Comment, Verdict::Approve, Verdict::RequestChanges] {
            // A review that waits is sent with the words or with none, whatever the verdict.
            for body in ["Read it twice.", ""] {
                let sent = prepare(&Write::ReviewSubmit {
                    review: REVIEW_ID,
                    verdict,
                    body,
                })
                .unwrap();
                assert!(allowed(&sent), "{verdict:?}");
                assert_eq!(variables(&sent)["event"], verdict.event());
                assert_eq!(variables(&sent)["review"], REVIEW_ID);
            }
        }
        let discarded = prepare(&Write::ReviewDiscard { review: REVIEW_ID }).unwrap();
        assert!(allowed(&discarded));
        for resolved in [true, false] {
            let sending = prepare(&Write::ThreadResolve {
                thread: THREAD_ID,
                resolved,
            })
            .unwrap();
            assert!(allowed(&sending));
            let body: Value = serde_json::from_str(sending.stdin.as_deref().unwrap()).unwrap();
            assert_eq!(
                body["operationName"],
                if resolved {
                    "ResolveThread"
                } else {
                    "UnresolveThread"
                }
            );
        }
        for viewed in [true, false] {
            let sending = prepare(&Write::FileViewed {
                pull: ID,
                path: "src/main.rs",
                viewed,
            })
            .unwrap();
            assert!(allowed(&sending));
            let body: Value = serde_json::from_str(sending.stdin.as_deref().unwrap()).unwrap();
            assert_eq!(
                body["operationName"],
                if viewed { "MarkViewed" } else { "UnmarkViewed" }
            );
        }
    }

    #[test]
    fn a_comment_on_lines_is_checked_before_anything_is_run() {
        let thread = |line: u64, path: &str, body: &str, start: Option<(u64, Side)>| {
            prepare(&Write::ThreadAdd {
                pull: ID,
                path,
                line,
                side: Side::Right,
                start,
                body,
            })
        };
        assert!(thread(1, "a.rs", "x", None).is_ok());
        assert!(thread(0, "a.rs", "x", None).is_err(), "line 0");
        assert!(thread(LINE_MOST + 1, "a.rs", "x", None).is_err());
        assert!(thread(3, "a.rs", "x", Some((0, Side::Right))).is_err());
        assert!(thread(3, "", "x", None).is_err(), "no path");
        assert!(
            thread(3, "a\nb.rs", "x", None).is_err(),
            "a path is one line"
        );
        assert!(
            thread(3, "a.rs", "  ", None).is_err(),
            "a comment needs words"
        );
        assert!(thread(3, "a.rs", &"x".repeat(BODY_MOST + 1), None).is_err());
        // An answer needs words, a review that waits does not, and every id is of what GitHub makes its ids of.
        assert!(
            prepare(&Write::ThreadReply {
                thread: THREAD_ID,
                review: REVIEW_ID,
                body: "\n"
            })
            .is_err()
        );
        for not in ["", "a b", "x;y", "a\"b", &"x".repeat(201)] {
            assert!(prepare(&Write::ReviewDiscard { review: not }).is_err());
            assert!(prepare(&Write::PendingDelete { comment: not }).is_err());
            assert!(
                prepare(&Write::ThreadResolve {
                    thread: not,
                    resolved: true
                })
                .is_err()
            );
        }
        assert_eq!(Side::of("left"), Some(Side::Left));
        assert_eq!(Side::of("right"), Some(Side::Right));
        for not in ["LEFT", "both", ""] {
            assert_eq!(Side::of(not), None, "{not:?}");
        }
    }

    #[test]
    fn what_the_new_writes_may_not_be_is_not_allowed() {
        let graphql = argv(&["api", "graphql", "--input", "-"]);
        let sending = |query: &str, name: &str, variables: Value| Sending {
            args: graphql.clone(),
            stdin: Some(
                json!({ "operationName": name, "query": query, "variables": variables })
                    .to_string(),
            ),
        };
        // A review that waits is never sent as a dismissal, and a comment is on one of the two sides.
        assert!(!allowed(&sending(
            SUBMIT_REVIEW,
            "SubmitReview",
            json!({ "review": REVIEW_ID, "event": "DISMISS", "body": null })
        )));
        assert!(!allowed(&sending(
            ADD_THREAD,
            "AddThread",
            json!({ "pull": ID, "path": "a.rs", "line": 3, "side": "BOTH",
                    "startLine": null, "startSide": null, "body": "x" })
        )));
        // A variable more, a variable less, one of the wrong kind.
        assert!(!allowed(&sending(
            DISCARD_REVIEW,
            "DiscardReview",
            json!({ "review": REVIEW_ID, "extra": 1 })
        )));
        assert!(!allowed(&sending(
            DISCARD_REVIEW,
            "DiscardReview",
            json!({})
        )));
        assert!(!allowed(&sending(
            DELETE_COMMENT,
            "DeletePending",
            json!({ "comment": ["PRRC_1"] })
        )));
        assert!(!allowed(&sending(
            ADD_THREAD,
            "AddThread",
            json!({ "pull": ID, "path": "a.rs", "line": "3", "side": "RIGHT",
                    "startLine": null, "startSide": null, "body": "x" })
        )));
        // One mutation's name on another's text.
        assert!(!allowed(&sending(
            DISCARD_REVIEW,
            "SubmitReview",
            json!({ "review": REVIEW_ID })
        )));
    }

    #[test]
    fn a_review_that_waits_is_written_once_and_a_lost_answer_is_not_sent_again() {
        let ok = r#"{"data":{"submitPullRequestReview":{"pullRequestReview":{"id":"PRR_1","state":"COMMENTED"}}}}"#;
        let send = Write::ReviewSubmit {
            review: REVIEW_ID,
            verdict: Verdict::Comment,
            body: "",
        };
        let gh = Recorder::saying(ran(true, ok, ""));
        assert_eq!(Client::new(gh.clone()).write(&send), Ok(()));
        assert_eq!(gh.asked(), 1);
        let gh = Recorder::saying(Err(io::Error::new(io::ErrorKind::TimedOut, "slow")));
        let client = Client::new(gh.clone());
        let discard = Write::ReviewDiscard { review: REVIEW_ID };
        assert!(matches!(client.write(&discard), Err(Failed::Lost(_))));
        assert!(matches!(client.write(&send), Err(Failed::Lost(_))));
        assert_eq!(gh.asked(), 2, "each write ran once, and none again");
        // GitHub's words for a second review are its no, told as they are.
        let one = r#"{"data":null,"errors":[{"type":"UNPROCESSABLE","message":"User can only have one pending review per pull request"}]}"#;
        let gh = Recorder::saying(ran(true, one, ""));
        assert_eq!(
            Client::new(gh).write(&Write::StartReview { pull: ID }),
            Err(Failed::Refused(Problem::Failed(
                "User can only have one pending review per pull request".to_owned()
            )))
        );
    }

    /// The only place a write is spelled in the program's source is this file: a mutation, a method of
    /// its own, the verdict a dismissal is.
    #[test]
    fn no_other_file_of_the_program_names_a_write() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/program");
        let mut files = Vec::new();
        let mut stack = vec![root];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    files.push(path);
                }
            }
        }
        assert!(files.len() > 20, "{files:?}");
        for path in files {
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            // (This file, and the tests that name the writes to check that they are refused.)
            if matches!(name.as_str(), "write.rs" | "page_tests.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let code: String = text
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
            // (A review that was dismissed is read, as `DISMISSED`; sending `DISMISS` is what is not here.)
            for sign in ["\"mutation", "--method", "\"DISMISS\"", "\"-X\""] {
                assert!(!code.contains(sign), "{name} names a write: {sign}");
            }
        }
    }
}
