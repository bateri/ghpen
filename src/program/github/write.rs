//! The writes ghpen may make to GitHub, and the one door they go out through. The list is the map of
//! what the person can finish from here, and it is closed:
//!
//! - a notification marked read (`PATCH notifications/threads/{id}`), only when the person presses `u`;
//!   done (`DELETE notifications/threads/{id}`); and every notification read up to a moment
//!   (`PUT notifications` with a `last_read_at`);
//! - a comment (`addComment`), on a pull request or an issue;
//! - a review (`addPullRequestReview`) that approves, asks for changes or comments, and never
//!   dismisses one (a verdict cannot be made to say `DISMISS`: there is no word for it here);
//! - an issue closed as completed or as not planned (never as a duplicate, which names another issue),
//!   and reopened; a pull request closed and reopened, merged (by a method the repository allows, onto
//!   the head the person looked at) and made ready for review;
//! - the person themselves assigned to an issue, and taken off it (no one else is named here).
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

/// How long `gh` is given to send a write.
const WRITE_SECONDS: u64 = 30;

/// The mutation that comments on an issue or a pull request.
pub const ADD_COMMENT: &str = "mutation AddComment($subject: ID!, $body: String!) { addComment(input: { subjectId: $subject, body: $body }) { commentEdge { node { id url } } } }";

/// The mutation that reviews a pull request: with an `event` it is sent, not kept as a draft.
pub const ADD_REVIEW: &str = "mutation AddReview($pull: ID!, $event: PullRequestReviewEvent!, $body: String) { addPullRequestReview(input: { pullRequestId: $pull, event: $event, body: $body }) { pullRequestReview { id url state } } }";

const CLOSE_ISSUE: &str = "mutation CloseIssue($issue: ID!, $reason: IssueClosedStateReason!) { closeIssue(input: { issueId: $issue, stateReason: $reason }) { issue { id state } } }";
const REOPEN_ISSUE: &str = "mutation ReopenIssue($issue: ID!) { reopenIssue(input: { issueId: $issue }) { issue { id state } } }";
const CLOSE_PULL: &str = "mutation ClosePull($pull: ID!) { closePullRequest(input: { pullRequestId: $pull }) { pullRequest { id state } } }";
const REOPEN_PULL: &str = "mutation ReopenPull($pull: ID!) { reopenPullRequest(input: { pullRequestId: $pull }) { pullRequest { id state } } }";
const MERGE_PULL: &str = "mutation MergePull($pull: ID!, $method: PullRequestMergeMethod!, $oid: GitObjectID!) { mergePullRequest(input: { pullRequestId: $pull, mergeMethod: $method, expectedHeadOid: $oid }) { pullRequest { id state } } }";
const READY_PULL: &str = "mutation ReadyPull($pull: ID!) { markPullRequestReadyForReview(input: { pullRequestId: $pull }) { pullRequest { id isDraft } } }";
const ASSIGN: &str = "mutation Assign($subject: ID!, $person: ID!) { addAssigneesToAssignable(input: { assignableId: $subject, assigneeIds: [$person] }) { assignable { __typename } } }";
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
            return Ok(());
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
        let made = answer
            .get("data")
            .and_then(Value::as_object)
            .is_some_and(|data| data.values().any(|value| !value.is_null()));
        if made {
            Ok(())
        } else {
            Err(Failed::Refused(Problem::Failed(
                "GitHub did not take it".to_owned(),
            )))
        }
    }
}

#[cfg(test)]
mod tests {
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
