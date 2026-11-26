//! The writes ghpen may make to GitHub, and the one door they go out through. There are three:
//!
//! - a notification marked read (`PATCH notifications/threads/{id}`), only when the person presses `u`;
//! - a comment (`addComment`), on a pull request or an issue;
//! - a review (`addPullRequestReview`) that approves, asks for changes or comments, and never
//!   dismisses one (a verdict cannot be made to say `DISMISS`: there is no word for it here).
//!
//! Everything else that is read goes through `Client::run_in`, which refuses a call that looks like a
//! write (a method other than the default, a field to send, a GraphQL mutation); a write goes through
//! `Client::write`, which builds the call itself from one of the three and checks it against the list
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

/// One of the three writes.
#[derive(Debug, Clone, Copy)]
pub enum Write<'a> {
    /// The thread of a notification (digits).
    MarkRead { thread: &'a str },
    /// `subject` is the node id of the pull request or issue.
    Comment { subject: &'a str, body: &'a str },
    /// `pull` is the node id of the pull request; the body is where the verdict needs words.
    Review {
        pull: &'a str,
        verdict: Verdict,
        body: &'a str,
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
    match *write {
        Write::MarkRead { thread } => {
            let Some(thread) = validate::thread(thread) else {
                return Err("That is not a notification".to_owned());
            };
            let path = format!("notifications/threads/{thread}");
            Ok(Sending {
                args: vec!["api".into(), "--method".into(), "PATCH".into(), path],
                stdin: None,
            })
        }
        Write::Comment { subject, body } => {
            if validate::node_id(subject).is_none() {
                return Err("That is not something GitHub can be told a comment of".to_owned());
            }
            body_ok(body, true)?;
            let stdin = json!({
                "operationName": "AddComment",
                "query": ADD_COMMENT,
                "variables": { "subject": subject, "body": body },
            })
            .to_string();
            Ok(Sending {
                args: argv(&["api", "graphql", "--input", "-"]),
                stdin: Some(stdin),
            })
        }
        Write::Review {
            pull,
            verdict,
            body,
        } => {
            if validate::node_id(pull).is_none() {
                return Err("That is not a pull request GitHub can be told a review of".to_owned());
            }
            body_ok(body, verdict.needs_words())?;
            let said = if body.trim().is_empty() {
                Value::Null
            } else {
                Value::String(body.to_owned())
            };
            let stdin = json!({
                "operationName": "AddReview",
                "query": ADD_REVIEW,
                "variables": { "pull": pull, "event": verdict.event(), "body": said },
            })
            .to_string();
            Ok(Sending {
                args: argv(&["api", "graphql", "--input", "-"]),
                stdin: Some(stdin),
            })
        }
    }
}

/// Whether `sending` is one of the three writes, and nothing else: the arguments are exactly those of
/// a read of the thread's mark or of GraphQL, and a GraphQL body is one of the two mutations as they are
/// written here, with an event that is not a dismissal.
#[must_use]
pub fn allowed(sending: &Sending) -> bool {
    let args: Vec<&str> = sending.args.iter().map(String::as_str).collect();
    if let ["api", "--method", "PATCH", path] = args.as_slice() {
        return sending.stdin.is_none()
            && path
                .strip_prefix("notifications/threads/")
                .is_some_and(|thread| validate::thread(thread).is_some());
    }
    if args != ["api", "graphql", "--input", "-"] {
        return false;
    }
    let Some(body) = sending
        .stdin
        .as_deref()
        .and_then(|text| serde_json::from_str::<Value>(text).ok())
    else {
        return false;
    };
    let query = body.get("query").and_then(Value::as_str);
    let name = body.get("operationName").and_then(Value::as_str);
    let variables = &body["variables"];
    match (name, query) {
        (Some("AddComment"), Some(query)) => {
            query == ADD_COMMENT
                && variables
                    .get("subject")
                    .and_then(Value::as_str)
                    .is_some_and(|id| validate::node_id(id).is_some())
        }
        (Some("AddReview"), Some(query)) => {
            query == ADD_REVIEW
                && variables
                    .get("pull")
                    .and_then(Value::as_str)
                    .is_some_and(|id| validate::node_id(id).is_some())
                && matches!(
                    variables.get("event").and_then(Value::as_str),
                    Some("COMMENT" | "APPROVE" | "REQUEST_CHANGES")
                )
        }
        _ => false,
    }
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
        if sending.stdin.is_none() {
            // (A notification marked read: the answer is no content.)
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
    fn each_of_the_three_writes_is_a_call_the_list_allows() {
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
