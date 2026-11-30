//! The page (src/view/) and the program's own handlers in one process, as a terminal runs them: the
//! kit's interpreter under pencere's host with no screen (`pencere-drive`), a clock the test moves,
//! the calls and the topic of `api/` served as `serve` serves them, over a `gh` of memory that answers
//! with the fixtures of test/stand-in/. Nothing here starts a process, reaches GitHub or reads the
//! person's login. What the page shows is read as words; what the person does is done to it as a
//! terminal does it.
//!
//! Each opens the interpreter (compiled once a run): `make test-page` runs them, in `make check`.

use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use pencere_drive::headless::{Calls, Error, Headless, InProcess, Peer};

use crate::github::exec::{Call, Gh};
use crate::options;
use crate::session::{Session, WriteError};
use crate::state::Paths;
use crate::work::Setup;
use crate::work::runner::{Ran, Runner};

/// A page as large as the docs' pictures, a page in the band where the head has the list's button, and
/// an 80 by 24 pane.
pub(crate) const WIDE: (f32, f32) = (1280.0, 800.0);
pub(crate) const MID: (f32, f32) = (1000.0, 720.0);
pub(crate) const PANE: (f32, f32) = (680.0, 440.0);

/// How long a test waits for what the program says on its own (a list, a call).
pub(crate) const WITHIN: Duration = Duration::from_secs(20);

pub(crate) type Page = Headless<InProcess>;

const VIEWER: &str = include_str!("../../test/stand-in/viewer.json");
const MY_PULLS: &str = include_str!("../../test/stand-in/my-pulls.json");
const MY_PULLS_DONE: &str = include_str!("../../test/stand-in/my-pulls-done.json");
const REVIEW_PULLS: &str = include_str!("../../test/stand-in/review-pulls.json");
const MY_ISSUES: &str = include_str!("../../test/stand-in/my-issues.json");
const SEARCH_PULLS: &str = include_str!("../../test/stand-in/search-pulls.json");
const SEARCH_ISSUES: &str = include_str!("../../test/stand-in/search-issues.json");
const JOB_LOG: &str = include_str!("../../test/stand-in/job-log.txt");
const NOTIFICATIONS: &str = include_str!("../../test/stand-in/notifications.json");
const RATE_LIMIT: &str = include_str!("../../test/stand-in/rate-limit.json");
const RATE_LIMITED: &str = include_str!("../../test/stand-in/rate-limited.json");

/// How the `gh` of a test stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mode {
    /// There, and signed in.
    Fine,
    /// Not installed.
    Missing,
    /// Installed, no account signed in.
    SignedOut,
    /// GitHub answers with an error.
    Failing,
    /// GitHub asks to wait.
    RateLimited,
}

/// What a write of the test's `gh` does.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Writes {
    /// It is made.
    Made,
    /// The call times out: nothing says whether GitHub has it.
    Lost,
    /// GitHub does not take it, and says why.
    Refused,
    /// A comment is made, and so is any other write but the closing of an issue, which GitHub does not take.
    ClosingRefused,
}

/// What a write that was made did, as GitHub's lists show it afterwards (unless the index is behind).
#[derive(Clone)]
enum Did {
    Issue {
        id: String,
        closed: bool,
        reason: &'static str,
    },
    Pull {
        id: String,
        state: &'static str,
    },
    Ready {
        id: String,
    },
    Assign {
        subject: String,
        person: String,
    },
    Unassign {
        subject: String,
        person: String,
    },
    Read {
        thread: String,
    },
    Done {
        thread: String,
    },
    AllRead {
        at: String,
    },
}

impl Did {
    /// Whether this takes the element of an array out of it.
    fn removes(&self, item: &serde_json::Value) -> bool {
        let id = item["id"].as_str().unwrap_or_default();
        match self {
            Self::Done { thread } => id == thread,
            Self::Unassign { subject, person } => id == subject || id == person,
            _ => false,
        }
    }

    /// What this does to the object with the id `id`.
    fn change(&self, id: &str, object: &mut serde_json::Map<String, serde_json::Value>) {
        match self {
            Self::Issue {
                id: of,
                closed,
                reason,
            } if of == id => {
                object.insert("closed".to_owned(), (*closed).into());
                object.insert("viewerCanClose".to_owned(), (!*closed).into());
                object.insert("viewerCanReopen".to_owned(), (*closed).into());
                if *closed {
                    object.insert("stateReason".to_owned(), (*reason).into());
                }
            }
            Self::Pull { id: of, state } if of == id => {
                object.insert("state".to_owned(), (*state).into());
                object.insert("viewerCanClose".to_owned(), (*state == "OPEN").into());
                object.insert("viewerCanReopen".to_owned(), (*state == "CLOSED").into());
            }
            Self::Ready { id: of } if of == id => {
                object.insert("isDraft".to_owned(), false.into());
            }
            Self::Assign { subject, person } if subject == id => {
                if let Some(nodes) = object
                    .get_mut("assignees")
                    .and_then(|assignees| assignees["nodes"].as_array_mut())
                    && !nodes.iter().any(|node| node["id"] == person.as_str())
                {
                    nodes.push(serde_json::json!({ "login": "ada", "id": person }));
                }
            }
            Self::Read { thread } if thread == id && object.contains_key("unread") => {
                object.insert("unread".to_owned(), false.into());
            }
            Self::AllRead { at }
                if object.contains_key("unread")
                    && object
                        .get("updated_at")
                        .and_then(serde_json::Value::as_str)
                        .is_some_and(|updated| updated <= at.as_str()) =>
            {
                object.insert("unread".to_owned(), false.into());
            }
            _ => {}
        }
    }
}

/// `value` as it is after `did`.
fn shown(value: &mut serde_json::Value, did: &[Did]) {
    match value {
        serde_json::Value::Array(items) => {
            items.retain(|item| !did.iter().any(|each| each.removes(item)));
            for item in items.iter_mut() {
                shown(item, did);
            }
        }
        serde_json::Value::Object(object) => {
            if let Some(id) = object
                .get("id")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
            {
                for each in did {
                    each.change(&id, object);
                }
            }
            for inner in object.values_mut() {
                shown(inner, did);
            }
        }
        _ => {}
    }
}

/// `gh` as a test has it. What it was asked is kept: the arguments of each run, and for a GraphQL call
/// the name of its operation.
pub(crate) struct Canned {
    mode: Mutex<Mode>,
    /// What a write does: it goes through, its answer is lost, or GitHub does not take it.
    writes: Mutex<Writes>,
    asked: Mutex<Vec<(Vec<String>, String)>>,
    /// The body of each GraphQL call, by the name of its operation.
    bodies: Mutex<Vec<(String, String)>>,
    /// The checks that were running have ended.
    done: Mutex<bool>,
    /// They ended with one that failed (#88's deploy preview).
    failing: Mutex<bool>,
    /// The checks of these pull requests alone have ended (by number).
    ended_of: Mutex<Vec<u64>>,
    /// My pull requests are not answered while this is set: a list that takes a while.
    held: std::sync::atomic::AtomicBool,
    /// What the writes that were made did: the lists show it from then on (GitHub's own do).
    did: Mutex<Vec<Did>>,
    /// The index of its searches may be behind: then the answers go on saying what they said.
    stale: std::sync::atomic::AtomicBool,
    /// The issues that were made (`(owner/name, title, number, assigned)`), the newest last.
    created: Mutex<Vec<(String, String, u64, bool)>>,
    /// A new issue whose answer is lost has been made all the same, and the look for it finds it.
    lost_made: std::sync::atomic::AtomicBool,
    /// The look for an issue whose answer was lost does not come back.
    lookup_fails: std::sync::atomic::AtomicBool,
    /// The person's review that is not sent yet, as GitHub holds it: its id and how many comments are in it.
    desk: Mutex<Option<(String, u64)>>,
    /// The conversations resolved (`true`) or opened again (`false`) since the test began, by their id: the
    /// pull request's read says so after, as GitHub's does.
    resolved: Mutex<std::collections::HashMap<String, bool>>,
    /// The pull requests and issues (by number) that GitHub has not any more: their reads say so.
    gone: Mutex<Vec<u64>>,
    /// The writes are not answered while this is set: they are on their way.
    writes_held: std::sync::atomic::AtomicBool,
    /// GitHub does not answer the read of a pull request, an issue or a discussion in time.
    unreachable: std::sync::atomic::AtomicBool,
}

impl Canned {
    pub(crate) fn new(mode: Mode) -> Arc<Self> {
        Arc::new(Self {
            mode: Mutex::new(mode),
            writes: Mutex::new(Writes::Made),
            asked: Mutex::new(Vec::new()),
            bodies: Mutex::new(Vec::new()),
            done: Mutex::new(false),
            failing: Mutex::new(false),
            ended_of: Mutex::new(Vec::new()),
            held: std::sync::atomic::AtomicBool::new(false),
            did: Mutex::new(Vec::new()),
            stale: std::sync::atomic::AtomicBool::new(false),
            created: Mutex::new(Vec::new()),
            lost_made: std::sync::atomic::AtomicBool::new(false),
            lookup_fails: std::sync::atomic::AtomicBool::new(false),
            desk: Mutex::new(None),
            resolved: Mutex::new(std::collections::HashMap::new()),
            gone: Mutex::new(Vec::new()),
            writes_held: std::sync::atomic::AtomicBool::new(false),
            unreachable: std::sync::atomic::AtomicBool::new(false),
        })
    }

    /// From now on GitHub has no pull request or issue numbered `number`.
    pub(crate) fn lose(&self, number: u64) {
        self.gone
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(number);
    }

    /// From now on the person has a review begun (on github.com, say) with `comments` in it.
    pub(crate) fn begun(&self, comments: u64) {
        *self.desk.lock().unwrap_or_else(PoisonError::into_inner) =
            Some(("PRR_begun".to_owned(), comments));
    }

    /// The review the pull request's own read already shows begun (`id`), with `comments` in it.
    pub(crate) fn waiting(&self, id: &str, comments: u64) {
        *self.desk.lock().unwrap_or_else(PoisonError::into_inner) = Some((id.to_owned(), comments));
    }

    /// The review begun, as `(id, comments)`.
    pub(crate) fn desk(&self) -> Option<(String, u64)> {
        self.desk
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// What the review desk does with a write of a pending review, as GitHub does it: the answer, or the
    /// words it refuses with.
    fn at_desk(&self, operation: &str, stdin: Option<&str>) -> Result<String, String> {
        let body: serde_json::Value = stdin
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_default();
        let variable = |key: &str| {
            body["variables"][key]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        };
        let mut desk = self.desk.lock().unwrap_or_else(PoisonError::into_inner);
        let one = "User can only have one pending review per pull request".to_owned();
        let not_pending = "Could not resolve to a pending review".to_owned();
        let made = r#"{"data":{"added":{"id":"MADE_1","url":"https://github.com/acme/api/pull/235#made"}}}"#;
        match operation {
            "AddReview" if desk.is_some() => Err(one),
            "StartReview" => {
                if desk.is_some() {
                    return Err(one);
                }
                *desk = Some(("PRR_started".to_owned(), 0));
                Ok(r#"{"data":{"addPullRequestReview":{"pullRequestReview":{"id":"PRR_started","state":"PENDING"}}}}"#.to_owned())
            }
            "AddThread" => {
                let count = desk.as_ref().map_or(0, |(_, count)| *count);
                let id = desk
                    .as_ref()
                    .map_or_else(|| "PRR_started".to_owned(), |(id, _)| id.clone());
                *desk = Some((id, count + 1));
                Ok(made.to_owned())
            }
            // An answer into a review that is not waiting (sent or discarded on github.com) is not refused:
            // GitHub answers with no comment and makes nothing (as it did, 2026-11-27).
            "AddReply" => match desk.as_mut() {
                Some((id, count)) if *id == variable("review") => {
                    *count += 1;
                    Ok(r#"{"data":{"addPullRequestReviewThreadReply":{"comment":{"id":"PRRC_made","state":"PENDING"}}}}"#.to_owned())
                }
                _ => Ok(
                    r#"{"data":{"addPullRequestReviewThreadReply":{"comment":null}}}"#.to_owned(),
                ),
            },
            "DeletePending" => match desk.as_mut() {
                Some((_, count)) => {
                    *count = count.saturating_sub(1);
                    Ok(made.to_owned())
                }
                None => Err(not_pending),
            },
            "ResolveThread" | "UnresolveThread" => {
                self.resolved
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(variable("thread"), operation == "ResolveThread");
                Ok(made.to_owned())
            }
            "SubmitReview" | "DiscardReview" => match desk.as_ref() {
                Some((id, _)) if *id == variable("review") => {
                    *desk = None;
                    Ok(made.to_owned())
                }
                _ => Err(not_pending),
            },
            _ => Ok(made.to_owned()),
        }
    }

    /// The pull request as GitHub says it, with the review begun in it where there is one and the
    /// conversations resolved or opened again since.
    fn with_desk(&self, text: String) -> String {
        let desk = self.desk();
        let resolved = self
            .resolved
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if desk.is_none() && resolved.is_empty() {
            return text;
        }
        let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&text) else {
            return text;
        };
        let pull = &mut value["data"]["repository"]["pullRequest"];
        if let Some(nodes) = pull["reviewThreads"]["nodes"].as_array_mut() {
            for thread in nodes {
                let id = thread["id"].as_str().unwrap_or_default().to_owned();
                if let Some(&now) = resolved.get(&id) {
                    thread["isResolved"] = now.into();
                    thread["viewerCanResolve"] = (!now).into();
                    thread["viewerCanUnresolve"] = now.into();
                }
            }
        }
        if let (Some((id, count)), Some(pull)) = (desk, pull.as_object_mut()) {
            pull.insert(
                "pending".to_owned(),
                serde_json::json!({ "nodes": [{ "id": id, "comments": { "totalCount": count } }] }),
            );
        }
        value.to_string()
    }

    /// From now on a new issue whose answer is lost was made all the same.
    pub(crate) fn lost_but_made(&self) {
        self.lost_made
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// From now on the look for an issue whose answer was lost fails too.
    pub(crate) fn lookup_fails(&self) {
        self.lookup_fails
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// The issues that were made, as `(owner/name, title, number, assigned)`.
    pub(crate) fn created(&self) -> Vec<(String, String, u64, bool)> {
        self.created
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// An issue is made in the repository the call names: its number, and where it is.
    fn make_issue(&self, call: &Call<'_>) -> u64 {
        let body: serde_json::Value = call
            .stdin
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_default();
        let variables = &body["variables"];
        let repo = match variables["repo"].as_str() {
            Some("R_kgDOapi") => "acme/api",
            Some("R_kgDOweb") => "acme/web",
            _ => "acme/other",
        };
        let mut made = self.created.lock().unwrap_or_else(PoisonError::into_inner);
        let number = 301 + made.len() as u64;
        made.push((
            repo.to_owned(),
            variables["title"].as_str().unwrap_or_default().to_owned(),
            number,
            variables["assignees"]
                .as_array()
                .is_some_and(|people| !people.is_empty()),
        ));
        number
    }

    /// The detail of an issue that was made: the fixture of #301 with the number and the title of it.
    fn made_detail(&self, call: &Call<'_>) -> Option<String> {
        let body: serde_json::Value = serde_json::from_str(call.stdin?).ok()?;
        let number = body["variables"]["number"].as_u64()?;
        let made = self.created();
        let (_, title, _, _) = made.iter().find(|(_, _, each, _)| *each == number)?;
        let path = format!(
            "{}/test/stand-in/issues/acme-api-301.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let mut data: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
        let issue = &mut data["data"]["repository"]["issue"];
        issue["number"] = number.into();
        issue["title"] = title.clone().into();
        issue["id"] = format!("I_made_{number}").into();
        issue["url"] = format!("https://github.com/acme/api/issues/{number}").into();
        Some(data.to_string())
    }

    /// My issues, with the ones made and assigned to the person in them (not while the index is behind).
    fn my_issues(&self) -> String {
        let text = self.now(MY_ISSUES);
        if self.stale.load(std::sync::atomic::Ordering::SeqCst) {
            return text;
        }
        let made = self.created();
        let Ok(mut data) = serde_json::from_str::<serde_json::Value>(&text) else {
            return text;
        };
        if let Some(nodes) = data["data"]["search"]["nodes"].as_array_mut() {
            for (repo, title, number, assigned) in made.iter().filter(|each| each.3) {
                let _ = assigned;
                nodes.insert(
                    0,
                    serde_json::json!({
                        "id": format!("I_made_{number}"), "number": number, "title": title,
                        "url": format!("https://github.com/{repo}/issues/{number}"),
                        "updatedAt": "2026-11-26T10:00:00Z", "closed": false,
                        "repository": { "nameWithOwner": repo }, "labels": { "nodes": [] }, "status": null
                    }),
                );
            }
        }
        data.to_string()
    }

    /// From now on the answers do not show what the writes did: the index of GitHub's searches is behind.
    pub(crate) fn lag(&self) {
        self.stale.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// What a write that was made did, read from its call.
    fn remember(&self, args: &[&str], stdin: Option<&str>) {
        let body: serde_json::Value = stdin
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_default();
        let var = |key: &str| {
            body["variables"][key]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        };
        let did = match (args, body["operationName"].as_str().unwrap_or_default()) {
            (_, "CloseIssue") => Did::Issue {
                id: var("issue"),
                closed: true,
                reason: if var("reason") == "NOT_PLANNED" {
                    "NOT_PLANNED"
                } else {
                    "COMPLETED"
                },
            },
            (_, "ReopenIssue") => Did::Issue {
                id: var("issue"),
                closed: false,
                reason: "",
            },
            (_, "ClosePull") => Did::Pull {
                id: var("pull"),
                state: "CLOSED",
            },
            (_, "ReopenPull") => Did::Pull {
                id: var("pull"),
                state: "OPEN",
            },
            (_, "MergePull") => Did::Pull {
                id: var("pull"),
                state: "MERGED",
            },
            (_, "ReadyPull") => Did::Ready { id: var("pull") },
            (_, "Assign") => Did::Assign {
                subject: var("subject"),
                person: var("person"),
            },
            (_, "Unassign") => Did::Unassign {
                subject: var("subject"),
                person: var("person"),
            },
            (["api", "--method", "PATCH", path], _) => Did::Read {
                thread: path.trim_start_matches("notifications/threads/").to_owned(),
            },
            (["api", "--method", "DELETE", path], _) => Did::Done {
                thread: path.trim_start_matches("notifications/threads/").to_owned(),
            },
            (["api", "--method", "PUT", "notifications", ..], _) => Did::AllRead {
                at: body["last_read_at"].as_str().unwrap_or_default().to_owned(),
            },
            _ => return,
        };
        let mut done = self.did.lock().unwrap_or_else(PoisonError::into_inner);
        // (What is assigned and taken off again is one or the other, as GitHub has it: the last said.)
        match &did {
            Did::Assign { subject, person } => done.retain(
                |each| !matches!(each, Did::Unassign { subject: s, person: p } if s == subject && p == person),
            ),
            Did::Unassign { subject, person } => done.retain(
                |each| !matches!(each, Did::Assign { subject: s, person: p } if s == subject && p == person),
            ),
            _ => {}
        }
        done.push(did);
    }

    /// What the stand-in files say, as GitHub says it now: with what the writes did, unless the index is
    /// behind.
    fn now(&self, text: &str) -> String {
        let did = self.did.lock().unwrap_or_else(PoisonError::into_inner);
        if did.is_empty() || self.stale.load(std::sync::atomic::Ordering::SeqCst) {
            return text.to_owned();
        }
        match serde_json::from_str::<serde_json::Value>(text) {
            Ok(mut value) => {
                shown(&mut value, &did);
                value.to_string()
            }
            Err(_) => text.to_owned(),
        }
    }

    pub(crate) fn set_writes(&self, writes: Writes) {
        *self.writes.lock().unwrap_or_else(PoisonError::into_inner) = writes;
    }

    /// The bodies of the calls of the operation `name`, in order.
    pub(crate) fn bodies(&self, name: &str) -> Vec<String> {
        self.bodies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|(operation, _)| operation == name)
            .map(|(_, body)| body.clone())
            .collect()
    }

    pub(crate) fn set_mode(&self, mode: Mode) {
        *self.mode.lock().unwrap_or_else(PoisonError::into_inner) = mode;
    }

    /// From now on the checks that were running have ended.
    pub(crate) fn finish_checks(&self) {
        *self.done.lock().unwrap_or_else(PoisonError::into_inner) = true;
    }

    /// The writes are not answered from now until `hold_writes(false)`: each is asked of `gh` (`times` counts it)
    /// and waits.
    pub(crate) fn hold_writes(&self, held: bool) {
        self.writes_held
            .store(held, std::sync::atomic::Ordering::SeqCst);
    }

    /// From now until `reach(true)` GitHub does not answer the read of a pull request, an issue or a
    /// discussion in time (the lists are answered).
    pub(crate) fn reach(&self, reaching: bool) {
        self.unreachable
            .store(!reaching, std::sync::atomic::Ordering::SeqCst);
    }

    /// My pull requests are not answered from now until `hold(false)`.
    pub(crate) fn hold(&self, held: bool) {
        self.held.store(held, std::sync::atomic::Ordering::SeqCst);
    }

    /// The checks that end, end with a failure in #88.
    pub(crate) fn fail_checks(&self) {
        *self.failing.lock().unwrap_or_else(PoisonError::into_inner) = true;
    }

    /// From now on the checks of pull request `number` have ended, the others' go on.
    pub(crate) fn finish_checks_of(&self, number: u64) {
        self.ended_of
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(number);
    }

    /// My pull requests while the checks of some alone have ended: the running ones, those taken from the
    /// ended.
    fn my_pulls_partly(&self) -> String {
        let ended = self
            .ended_of
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let mut data: serde_json::Value = serde_json::from_str(MY_PULLS).expect("the fixture");
        let done: serde_json::Value = serde_json::from_str(MY_PULLS_DONE).expect("the fixture");
        if let (Some(nodes), Some(taken)) = (
            data["data"]["open"]["nodes"].as_array_mut(),
            done["data"]["open"]["nodes"].as_array(),
        ) {
            for node in nodes.iter_mut() {
                let number = node["number"].as_u64().unwrap_or_default();
                if ended.contains(&number)
                    && let Some(replacement) = taken.iter().find(|each| each["number"] == number)
                {
                    *node = replacement.clone();
                }
            }
        }
        data.to_string()
    }

    /// My pull requests when the checks have ended: as the fixture has them, or with #88's deploy preview
    /// failed.
    fn my_pulls_done(&self) -> String {
        if !*self.done.lock().unwrap_or_else(PoisonError::into_inner) {
            return self.my_pulls_partly();
        }
        if !*self.failing.lock().unwrap_or_else(PoisonError::into_inner) {
            return MY_PULLS_DONE.to_owned();
        }
        let mut data: serde_json::Value = serde_json::from_str(MY_PULLS_DONE).expect("the fixture");
        if let Some(nodes) = data["data"]["open"]["nodes"].as_array_mut() {
            for node in nodes.iter_mut().filter(|node| node["number"] == 88) {
                node["statusCheckRollup"]["state"] = "FAILURE".into();
                if let Some(last) = node["statusCheckRollup"]["contexts"]["nodes"]
                    .as_array_mut()
                    .and_then(|contexts| contexts.last_mut())
                {
                    last["conclusion"] = "FAILURE".into();
                }
            }
        }
        data.to_string()
    }

    /// How many times the operation `name` was asked.
    pub(crate) fn times(&self, name: &str) -> usize {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|(_, operation)| operation == name)
            .count()
    }

    /// The operations asked, in order, of those named in `names`.
    pub(crate) fn order_of(&self, names: &[&str]) -> Vec<String> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|(_, operation)| names.contains(&operation.as_str()))
            .map(|(_, operation)| operation.clone())
            .collect()
    }

    /// Every run of `gh`, as its arguments joined.
    pub(crate) fn runs(&self) -> Vec<String> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|(args, _)| args.join(" "))
            .collect()
    }

    /// The answer of the stand-in files for a question about one item: `pulls/acme-api-231.json` (what the
    /// script of the stand-in `gh` reads too).
    fn item(call: &Call<'_>, folder: &str, ending: &str) -> Option<String> {
        let body: serde_json::Value = serde_json::from_str(call.stdin?).ok()?;
        let variables = &body["variables"];
        let file = format!(
            "{}/test/stand-in/{folder}/{}-{}-{}{ending}.json",
            env!("CARGO_MANIFEST_DIR"),
            variables["owner"].as_str()?,
            variables["name"].as_str()?,
            variables["number"].as_u64()?,
        );
        std::fs::read_to_string(file).ok()
    }

    fn operation(call: &Call<'_>) -> String {
        call.stdin
            .and_then(|body| serde_json::from_str::<serde_json::Value>(body).ok())
            .and_then(|value| value["operationName"].as_str().map(str::to_owned))
            .unwrap_or_default()
    }
}

fn ran(ok: bool, out: &str, err: &str) -> io::Result<Ran> {
    Ok(Ran {
        ok,
        out: out.to_owned(),
        err: err.to_owned(),
    })
}

impl Gh for Canned {
    fn run(&self, call: &Call<'_>, _: &dyn Fn() -> bool) -> io::Result<Ran> {
        let operation = Self::operation(call);
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((call.args.to_vec(), operation.clone()));
        if let Some(body) = call.stdin {
            self.bodies
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((operation.clone(), body.to_owned()));
        }
        let mode = *self.mode.lock().unwrap_or_else(PoisonError::into_inner);
        let args: Vec<&str> = call.args.iter().map(String::as_str).collect();
        if mode == Mode::Missing {
            return Err(io::Error::new(io::ErrorKind::NotFound, "gh is not there"));
        }
        if args == ["--version"] {
            return ran(true, "gh version 2.82.1 (stand-in)\n", "");
        }
        match mode {
            Mode::SignedOut => {
                return ran(
                    false,
                    "",
                    "To get started with GitHub CLI, please run:  gh auth login\n",
                );
            }
            Mode::Failing => {
                return ran(
                    false,
                    "",
                    "gh: Something went wrong on GitHub's side (HTTP 502)\n",
                );
            }
            Mode::RateLimited => {
                if args.starts_with(&["api", "rate_limit"]) {
                    return ran(true, RATE_LIMIT, "");
                }
                return ran(
                    false,
                    RATE_LIMITED,
                    "gh: API rate limit already exceeded for user ID 1. (HTTP 403)\n",
                );
            }
            Mode::Fine | Mode::Missing => {}
        }
        if args.starts_with(&["api", "graphql"]) {
            while operation == "MyPulls" && self.held.load(std::sync::atomic::Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(20));
            }
            let ended = self.my_pulls_done();
            let body = match operation.as_str() {
                "Viewer" => VIEWER,
                "MyPulls" | "MyOpen" => &ended,
                "ReviewPulls" => REVIEW_PULLS,
                "MyIssues" => {
                    return ran(true, &self.my_issues(), "");
                }
                "SearchPulls" => SEARCH_PULLS,
                "SearchIssues" => SEARCH_ISSUES,
                "AddComment" | "AddReview" | "CloseIssue" | "ReopenIssue" | "ClosePull"
                | "ReopenPull" | "MergePull" | "ReadyPull" | "Assign" | "Unassign"
                | "StartReview" | "AddThread" | "AddReply" | "DeletePending" | "SubmitReview"
                | "DiscardReview" | "ResolveThread" | "UnresolveThread" | "MarkViewed"
                | "UnmarkViewed" => {
                    while self.writes_held.load(std::sync::atomic::Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    let writes = *self.writes.lock().unwrap_or_else(PoisonError::into_inner);
                    let writes = match (writes, operation.as_str()) {
                        (Writes::ClosingRefused, "CloseIssue") => Writes::Refused,
                        (Writes::ClosingRefused, _) => Writes::Made,
                        (other, _) => other,
                    };
                    return match writes {
                        Writes::Made | Writes::ClosingRefused => {
                            match self.at_desk(&operation, call.stdin) {
                                Ok(answer) => {
                                    self.remember(&args, call.stdin);
                                    ran(true, &answer, "")
                                }
                                Err(why) => ran(
                                    false,
                                    &format!(
                                        r#"{{"data":null,"errors":[{{"type":"UNPROCESSABLE","message":"{why}"}}]}}"#
                                    ),
                                    &format!("gh: {why}\n"),
                                ),
                            }
                        }
                        Writes::Lost => Err(io::Error::new(io::ErrorKind::TimedOut, "slow")),
                        Writes::Refused => ran(
                            false,
                            r#"{"data":null,"errors":[{"type":"UNPROCESSABLE","message":"Can not approve your own pull request"}]}"#,
                            "gh: Can not approve your own pull request\n",
                        ),
                    };
                }
                "NewIssue" => {
                    let body: serde_json::Value = call
                        .stdin
                        .and_then(|text| serde_json::from_str(text).ok())
                        .unwrap_or_default();
                    let repo = format!(
                        "{}/{}",
                        body["variables"]["owner"].as_str().unwrap_or_default(),
                        body["variables"]["name"].as_str().unwrap_or_default()
                    );
                    let said = match repo.as_str() {
                        "acme/api" => {
                            r####"{"data":{"repository":{"id":"R_kgDOapi","nameWithOwner":"acme/api","hasIssuesEnabled":true,"isArchived":false,"issueTemplates":[{"name":"Bug report","title":"[Bug]: ","about":"Something does not work","body":"### What happens\n\n### What should happen\n\n### Steps\n"},{"name":"Feature request","title":"","about":"An idea","body":"### The idea\n"}]}}}"####
                        }
                        "acme/web" => {
                            r#"{"data":{"repository":{"id":"R_kgDOweb","nameWithOwner":"acme/web","hasIssuesEnabled":true,"isArchived":false,"issueTemplates":[]}}}"#
                        }
                        "acme/archived" => {
                            r#"{"data":{"repository":{"id":"R_kgDOold","nameWithOwner":"acme/archived","hasIssuesEnabled":true,"isArchived":true,"issueTemplates":[]}}}"#
                        }
                        _ => {
                            r#"{"data":{"repository":null},"errors":[{"type":"NOT_FOUND","message":"Could not resolve to a Repository"}]}"#
                        }
                    };
                    return ran(true, said, "");
                }
                "NewIssueCan" => {
                    // (acme/web does not say, as a repository whose schema does not: the form goes on.)
                    let web = call.stdin.is_some_and(|text| text.contains("\"web\""));
                    return if web {
                        ran(
                            false,
                            "",
                            "gh: Field 'viewerCanCreateIssues' doesn't exist\n",
                        )
                    } else {
                        ran(
                            true,
                            r#"{"data":{"repository":{"viewerCanCreateIssues":true}}}"#,
                            "",
                        )
                    };
                }
                "CreatedIssues" => {
                    if self.lookup_fails.load(std::sync::atomic::Ordering::SeqCst) {
                        return ran(
                            false,
                            "",
                            "gh: Something went wrong on GitHub's side (HTTP 502)\n",
                        );
                    }
                    // (What is asked: the repository, the person, and since when; the issues are the ones made
                    // there, by that person, as of then.)
                    let body: serde_json::Value = call
                        .stdin
                        .and_then(|text| serde_json::from_str(text).ok())
                        .unwrap_or_default();
                    let asked = &body["variables"];
                    let repo_asked = format!(
                        "{}/{}",
                        asked["owner"].as_str().unwrap_or_default(),
                        asked["name"].as_str().unwrap_or_default()
                    );
                    let since = asked["since"].as_str().unwrap_or_default();
                    let login = asked["login"].as_str().unwrap_or_default();
                    let nodes: Vec<serde_json::Value> = if login.is_empty() || since.is_empty() {
                        Vec::new()
                    } else {
                        self.created()
                            .iter()
                            .rev()
                            .filter(|(repo, ..)| *repo == repo_asked)
                            .map(|(repo, title, number, _)| {
                                serde_json::json!({
                                    "id": format!("I_made_{number}"), "number": number, "title": title,
                                    "url": format!("https://github.com/{repo}/issues/{number}"),
                                    "createdAt": since
                                })
                            })
                            .collect()
                    };
                    return ran(
                        true,
                        &serde_json::json!({ "data": { "repository": { "issues": { "nodes": nodes } } } })
                            .to_string(),
                        "",
                    );
                }
                "CreateIssue" | "CreateSubIssue" => {
                    let writes = *self.writes.lock().unwrap_or_else(PoisonError::into_inner);
                    return match writes {
                        Writes::Made | Writes::ClosingRefused => {
                            let number = self.make_issue(call);
                            let made = self.created();
                            let title = &made[made.len() - 1].1;
                            ran(
                                true,
                                &serde_json::json!({ "data": { "createIssue": { "issue": {
                                    "id": format!("I_made_{number}"), "number": number, "title": title,
                                    "url": format!("https://github.com/acme/api/issues/{number}")
                                } } } })
                                .to_string(),
                                "",
                            )
                        }
                        Writes::Lost => {
                            if self.lost_made.load(std::sync::atomic::Ordering::SeqCst) {
                                self.make_issue(call);
                            }
                            Err(io::Error::new(io::ErrorKind::TimedOut, "slow"))
                        }
                        Writes::Refused => ran(
                            false,
                            r#"{"data":null,"errors":[{"type":"FORBIDDEN","message":"You do not have permission to open an issue here"}]}"#,
                            "gh: You do not have permission to open an issue here\n",
                        ),
                    };
                }
                "PullQueue" => {
                    return ran(
                        true,
                        r#"{"data":{"repository":{"pullRequest":{"isMergeQueueEnabled":false}}}}"#,
                        "",
                    );
                }
                "PullThreads" => {
                    return match Self::item(call, "threads", "") {
                        Some(text) => ran(true, &text, ""),
                        None => ran(
                            true,
                            r#"{"data":{"repository":{"pullRequest":{"reviewThreads":{"nodes":[]}}}}}"#,
                            "",
                        ),
                    };
                }
                "PullDetail" | "IssueDetail" | "IssueLinks" | "DiscussionDetail" => {
                    let (folder, ending) = match operation.as_str() {
                        "PullDetail" => ("pulls", ""),
                        "IssueDetail" => ("issues", ""),
                        "DiscussionDetail" => ("discussions", ""),
                        _ => ("issues", ".links"),
                    };
                    if self.unreachable.load(std::sync::atomic::Ordering::SeqCst) {
                        return Err(io::Error::new(io::ErrorKind::TimedOut, "slow"));
                    }
                    if operation == "IssueDetail"
                        && let Some(text) = self.made_detail(call)
                    {
                        return ran(true, &text, "");
                    }
                    let number = call
                        .stdin
                        .and_then(|body| serde_json::from_str::<serde_json::Value>(body).ok())
                        .and_then(|body| body["variables"]["number"].as_u64());
                    let lost = number.is_some_and(|number| {
                        self.gone
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .contains(&number)
                    });
                    // (The repository is there and the item is not: that is what GitHub says of one it has not any
                    // more, as against a repository the person cannot see.)
                    let missing = match operation.as_str() {
                        "PullDetail" => {
                            r#"{"data":{"repository":{"pullRequest":null}},"errors":[{"type":"NOT_FOUND","message":"Could not resolve to a PullRequest"}]}"#
                        }
                        "IssueDetail" => {
                            r#"{"data":{"repository":{"issue":null}},"errors":[{"type":"NOT_FOUND","message":"Could not resolve to an Issue"}]}"#
                        }
                        "DiscussionDetail" => {
                            r#"{"data":{"repository":{"discussion":null}},"errors":[{"type":"NOT_FOUND","message":"Could not resolve to a Discussion"}]}"#
                        }
                        _ => {
                            r#"{"data":{"repository":null},"errors":[{"type":"NOT_FOUND","message":"Could not resolve to an item"}]}"#
                        }
                    };
                    return match Self::item(call, folder, ending).filter(|_| !lost) {
                        Some(text) => ran(true, &self.with_desk(self.now(&text)), ""),
                        None => ran(true, missing, ""),
                    };
                }
                other => {
                    return ran(
                        false,
                        "",
                        &format!("a query the test does not know: {other}"),
                    );
                }
            };
            return ran(true, &self.now(body), "");
        }
        if args.starts_with(&["api", "rate_limit"]) {
            return ran(true, RATE_LIMIT, "");
        }
        if args.len() == 2 && args[0] == "api" && args[1].contains("/actions/jobs/") {
            return ran(true, JOB_LOG, "");
        }
        if args.len() == 2
            && args[0] == "api"
            && args[1].contains("/pulls/")
            && args[1].contains("/files?")
        {
            // The files of a pull request, a hundred to a page: the first has them all, the next none.
            let path = args[1].split('?').next().unwrap_or_default();
            let mut parts = path.trim_start_matches("repos/").split("/pulls/");
            let repo = parts.next().unwrap_or_default().replace('/', "-");
            let number = parts.next().unwrap_or_default().trim_end_matches("/files");
            if !args[1].ends_with("page=1") {
                return ran(true, "[]", "");
            }
            let file = format!(
                "{}/test/stand-in/pulls-files/{repo}-{number}.json",
                env!("CARGO_MANIFEST_DIR")
            );
            return match std::fs::read_to_string(file) {
                Ok(text) => ran(true, &text, ""),
                Err(_) => ran(false, "", "gh: Not Found (HTTP 404)\n"),
            };
        }
        if (args.starts_with(&["api", "--method", "PATCH"])
            || args.starts_with(&["api", "--method", "DELETE"]))
            && args
                .get(3)
                .is_some_and(|path| path.starts_with("notifications/threads/"))
            || args.starts_with(&["api", "--method", "PUT", "notifications"])
        {
            return match *self.writes.lock().unwrap_or_else(PoisonError::into_inner) {
                Writes::Lost => Err(io::Error::new(io::ErrorKind::TimedOut, "slow")),
                Writes::Made | Writes::ClosingRefused => {
                    self.remember(&args, call.stdin);
                    ran(true, "", "")
                }
                Writes::Refused => ran(true, "", ""),
            };
        }
        if args.starts_with(&["repo", "view"]) {
            return ran(true, "acme/api\n", "");
        }
        if args.len() >= 2 && args[0] == "api" && args[1].starts_with("notifications") {
            return ran(true, &self.now(NOTIFICATIONS), "");
        }
        ran(
            false,
            "",
            &format!("a command the test does not know: {}", args.join(" ")),
        )
    }
}

/// What a test has of `bateri`: every run that does something is kept, and nothing is started. A look at
/// the panes (`bateri ls`, which the page does every few seconds) is not kept: it says what the test set
/// with `show`, or nothing.
pub(crate) struct Panes {
    pub(crate) runs: Mutex<Vec<(String, Vec<String>)>>,
    listing: Mutex<String>,
    refusing: std::sync::atomic::AtomicBool,
}

impl Panes {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            runs: Mutex::new(Vec::new()),
            listing: Mutex::new(String::new()),
            refusing: std::sync::atomic::AtomicBool::new(false),
        })
    }

    /// bateri says no to a new pane, as it does where no app answers.
    pub(crate) fn refuse(&self) {
        self.refusing
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// The runs that did something, each as one line: the program and its arguments.
    pub(crate) fn lines(&self) -> Vec<String> {
        self.runs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|(program, args)| format!("{program} {}", args.join(" ")))
            .collect()
    }

    /// What `bateri ls --json` says from now on.
    pub(crate) fn show(&self, json: &str) {
        json.clone_into(&mut self.listing.lock().unwrap_or_else(PoisonError::into_inner));
    }
}

impl Runner for Panes {
    fn run_with(
        &self,
        program: &str,
        args: &[String],
        _: Option<&Path>,
        _: &[(&str, &str)],
    ) -> io::Result<Ran> {
        if args.first().map(String::as_str) == Some("ls") {
            let listing = self
                .listing
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            return ran(true, &listing, "");
        }
        self.runs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((program.to_owned(), args.to_vec()));
        // (A pane is made: bateri says its id.)
        let made = matches!(args.first().map(String::as_str), Some("split" | "tab"));
        if made && self.refusing.load(std::sync::atomic::Ordering::SeqCst) {
            return ran(false, "", "bateri: the bateri app is not connected\n");
        }
        ran(true, if made { "p41\n" } else { "" }, "")
    }
}

/// What the page's module is held to. The tests say what the page shows and does, not how fast a
/// machine is: a runner under load takes ten times as long as one at rest, so the kit's 250 ms a
/// call and 2 s to start, which are the wall clock's, are far wider here by default. With
/// `GHPEN_CALL_MS` set (`make check-timing`) a call is held to that many milliseconds.
pub(crate) fn limits(call_ms: Option<u64>) -> pencere_sandbox::ModuleLimits {
    let kit = pencere_sandbox::ModuleLimits::default();
    match call_ms {
        Some(ms) => pencere_sandbox::ModuleLimits {
            call: Duration::from_millis(ms),
            ..kit
        },
        None => pencere_sandbox::ModuleLimits {
            call: GENEROUS_CALL,
            start: GENEROUS_CALL * 6,
            ..kit
        },
    }
}

/// A call of the page, in a test that is not about time: forty times the kit's.
const GENEROUS_CALL: Duration = Duration::from_secs(10);

/// A session over `gh`, in a pane of bateri where `in_bateri`: the state is kept in nobody's folder
/// (`state`), the lists are asked for again only when the page says so.
pub(crate) fn session_over(gh: &Arc<Canned>, in_bateri: bool, panes: &Arc<Panes>) -> Arc<Session> {
    session_keeping(gh, in_bateri, panes, None)
}

/// The same, with a folder to keep what is handed to an agent in, and the panes looked at every 100 ms.
pub(crate) fn session_keeping(
    gh: &Arc<Canned>,
    in_bateri: bool,
    panes: &Arc<Panes>,
    state: Option<&Path>,
) -> Arc<Session> {
    let setup = Setup {
        path: vec![stand_in_bin()],
        in_bateri,
        folder: Some(Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()),
    };
    Arc::new(
        Session::new(
            Arc::clone(gh) as Arc<dyn Gh>,
            Paths {
                state: state.map(Path::to_path_buf),
            },
            setup,
            Arc::clone(panes) as Arc<dyn Runner>,
            Duration::from_secs(3600),
        )
        .with_agent_poll(Duration::from_millis(100)),
    )
}

/// The directory of the stand-in commands (`bateri` and the agents are there as files that can be run:
/// what the program looks for in the `PATH`; nothing runs them).
pub(crate) fn stand_in_bin() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("test/stand-in/bin")
}

/// The page on the handlers of `session`, at `size`, until it says `ready`.
pub(crate) fn open(
    session: &Arc<Session>,
    size: (f32, f32),
    fonts: Option<&pencere_drive::shot::Fonts>,
    ready: &str,
) -> Result<Page, Error> {
    let program = InProcess::new(options(session, &Arc::new(Mutex::new(None))));
    open_on(program, size, fonts, ready)
}

/// The page on `program`, at `size`, until it says `ready`. A program the page ran on before gives it
/// what that one left (`start_anew`).
pub(crate) fn open_on(
    program: InProcess,
    size: (f32, f32),
    fonts: Option<&pencere_drive::shot::Fonts>,
    ready: &str,
) -> Result<Page, Error> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |since| since.as_secs_f64());
    let mut opening = Headless::app(env!("CARGO_MANIFEST_DIR"))
        .size(size.0, size.1)
        .wall_clock(now, 0)
        .limits(limits(
            std::env::var("GHPEN_CALL_MS")
                .ok()
                .and_then(|ms| ms.parse().ok()),
        ));
    if let Some(fonts) = fonts {
        opening = opening.measure(fonts.clone()).scale(2.0);
    }
    let mut page = opening.peer(program).open()?;
    page.wait_for(WITHIN, |page| page.says(ready))?;
    page.advance(0.3)?;
    Ok(page)
}

/// The page over the lists of the fixtures, at `size`.
pub(crate) fn open_lists(size: (f32, f32)) -> (Arc<Canned>, Arc<Session>, Page) {
    let gh = Canned::new(Mode::Fine);
    let session = session_over(&gh, true, &Panes::new());
    let page = open(&session, size, None, "Needs you").expect("the page opens");
    (gh, session, page)
}

/// The words of the page, one string.
pub(crate) fn said(page: &Page) -> String {
    page.words().join("|")
}

/// What the line the cursor is on says to a screen reader, or an empty string.
pub(crate) fn cursor(page: &Page) -> String {
    // (A tab of the head is selected too: it is the list shown, not the line the cursor is on.)
    page.outline()
        .accessible
        .iter()
        .find(|node| node.state.selected && node.role != pencere_view::AccessibleRole::Tab)
        .map(|node| node.words.clone())
        .unwrap_or_default()
}

/// Waits until the cursor is on a line that says `words`.
pub(crate) fn cursor_on(page: &mut Page, words: &str) {
    page.wait_for(WITHIN, |page| cursor(page).contains(words))
        .unwrap_or_else(|why| {
            panic!(
                "the cursor is on {words:?}: {why:?}; it is on {:?}; the page says {}",
                cursor(page),
                said(page)
            )
        });
}

/// Whether the control `name` is on the page and can be pressed.
pub(crate) fn pressable(page: &Page, name: &str) -> bool {
    let id = pencere_view::Id::named(name);
    page.outline()
        .accessible
        .iter()
        .any(|node| node.id == Some(id) && !node.state.disabled)
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn my_pull_requests_come_in_groups_by_what_they_need() {
    let (_gh, _session, page) = open_lists(WIDE);
    for words in [
        "Needs you",
        "Ready to merge",
        "In review",
        "Draft",
        "Merged",
        "Closed",
        "#231",
        "Add per-key rate limits to the public API",
        "Changes",
        "Conflicts",
        "Approved",
        "Waiting",
    ] {
        assert!(page.says(words), "{words:?}: {}", said(&page));
    }
    // The merged and the closed are folded: their rows are not on the page.
    assert!(!page.says("Bump the HTTP client"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_row_says_what_its_checks_and_its_review_say_in_words_for_a_screen_reader() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    cursor_on(&mut page, "#231");
    let words = cursor(&page);
    assert!(words.contains("1 check failing"), "{words}");
    assert!(words.contains("Changes"), "{words}");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_arrow_keys_and_the_letters_move_the_cursor() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    cursor_on(&mut page, "#231");
    page.press("down").expect("down");
    cursor_on(&mut page, "#96");
    page.press("j").expect("j");
    cursor_on(&mut page, "#226");
    page.press("k").expect("k");
    cursor_on(&mut page, "#96");
    page.press("home").expect("home");
    cursor_on(&mut page, "Needs you");
    page.press("end").expect("end");
    cursor_on(&mut page, "Closed");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn left_folds_the_cursors_group_and_right_opens_it_and_enter_turns_a_head_over() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    page.press("left").expect("left");
    page.wait_for(WITHIN, |page| !page.says("#231"))
        .expect("the group is folded");
    cursor_on(&mut page, "Needs you");
    page.press("right").expect("right");
    page.wait_for(WITHIN, |page| page.says("#231"))
        .expect("the group is open");
    page.press("home").expect("home");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| !page.says("#231"))
        .expect("enter folds the head it is on");
    // A group that begins folded opens with Enter on its head.
    page.press("end").expect("end");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("Duplicate of the rate limit work"))
        .expect("the closed ones are there");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_filter_narrows_the_list_and_escape_takes_it_off() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    page.press("/").expect("slash");
    page.type_text("redis").expect("the filter is typed");
    page.wait_for(WITHIN, |page| page.says("1 of 25") && !page.says("#231"))
        .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
    assert!(page.says("#233"), "{}", said(&page));
    cursor_on(&mut page, "#233");
    // The first escape clears the field, which keeps the keyboard.
    page.press("escape").expect("escape");
    page.wait_for(WITHIN, |page| page.says("#231") && !page.says("1 of 25"))
        .expect("the filter is gone");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_filter_that_lets_nothing_through_says_so() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    page.press("/").expect("slash");
    page.type_text("zzzz").expect("the filter is typed");
    page.wait_for(WITHIN, |page| {
        page.says("Nothing in My pull requests matches")
    })
    .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_filter_longer_than_the_program_takes_is_cut_and_still_filters() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    page.press("/").expect("slash");
    page.type_text(&"z".repeat(250))
        .expect("the filter is typed");
    // (A filter the program refused would leave the list as it was.)
    page.wait_for(WITHIN, |page| {
        page.says("Nothing in My pull requests matches")
    })
    .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_digits_go_to_the_lists_and_g_opens_the_card_of_them() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    page.press("2").expect("2");
    page.wait_for(WITHIN, |page| page.says("Waiting for you"))
        .unwrap_or_else(|why| panic!("the reviews: {why:?}: {}", said(&page)));
    assert!(page.says("Stream the audit log export"), "{}", said(&page));
    // The reviews say whose each is, in the place of the word.
    assert!(page.says("deniz"), "{}", said(&page));
    page.press("3").expect("3");
    page.wait_for(WITHIN, |page| page.says("Unread"))
        .unwrap_or_else(|why| panic!("the inbox: {why:?}: {}", said(&page)));
    page.press("4").expect("4");
    page.wait_for(WITHIN, |page| {
        page.says("Rate limit headers are missing on 304")
    })
    .unwrap_or_else(|why| panic!("my issues: {why:?}: {}", said(&page)));
    page.press("g").expect("g");
    page.wait_for(WITHIN, |page| page.says("Opened by you"))
        .unwrap_or_else(|why| panic!("the card of lists: {why:?}: {}", said(&page)));
    page.type_text("1").expect("1");
    page.wait_for(WITHIN, |page| page.says("Needs you"))
        .unwrap_or_else(|why| panic!("my pull requests again: {why:?}: {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn refresh_asks_github_again_by_the_key() {
    let (gh, _session, mut page) = open_lists(WIDE);
    let before = gh.times("MyPulls");
    page.press("cmd+r").expect("refresh");
    page.wait_for(WITHIN, |_| gh.times("MyPulls") > before)
        .unwrap_or_else(|why| panic!("GitHub was asked again: {why:?}: {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_page_without_gh_says_how_to_get_it() {
    let gh = Canned::new(Mode::Missing);
    let session = session_over(&gh, true, &Panes::new());
    let page = open(&session, WIDE, None, "Install GitHub CLI").expect("the page opens");
    assert!(page.says("Open cli.github.com"), "{}", said(&page));
    assert!(page.says("Check again"), "{}", said(&page));
    assert!(!page.says("Needs you"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_page_with_no_account_says_how_to_sign_in_and_signs_in_in_a_pane() {
    let gh = Canned::new(Mode::SignedOut);
    let panes = Panes::new();
    let session = session_over(&gh, true, &panes);
    let mut page = open(&session, WIDE, None, "Sign in to GitHub").expect("the page opens");
    assert!(page.says("gh auth login"), "{}", said(&page));
    assert!(pressable(&page, "sign-in"), "{}", said(&page));
    page.click("sign-in").expect("sign in is pressed");
    page.wait_for(WITHIN, |_| {
        !panes
            .runs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
    })
    .unwrap_or_else(|why| panic!("a pane is made: {why:?}: {}", said(&page)));
    let runs = panes.runs.lock().unwrap_or_else(PoisonError::into_inner);
    let (program, args) = &runs[0];
    assert_eq!(program, "bateri");
    assert!(args.iter().any(|arg| arg == "auth"), "{args:?}");
    assert!(args.iter().any(|arg| arg == "login"), "{args:?}");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn outside_bateri_signing_in_in_a_pane_is_dim_and_says_why() {
    let gh = Canned::new(Mode::SignedOut);
    let session = session_over(&gh, false, &Panes::new());
    let page = open(&session, WIDE, None, "Sign in to GitHub").expect("the page opens");
    assert!(!pressable(&page, "sign-in"), "{}", said(&page));
    assert!(pressable(&page, "again"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_list_github_could_not_give_says_so_and_tries_again() {
    let gh = Canned::new(Mode::Failing);
    let session = session_over(&gh, true, &Panes::new());
    let mut page = open(&session, WIDE, None, "GitHub did not answer").expect("the page opens");
    assert!(page.says("HTTP 502"), "{}", said(&page));
    gh.set_mode(Mode::Fine);
    page.click("retry").expect("try again is pressed");
    page.wait_for(WITHIN, |page| page.says("Needs you"))
        .unwrap_or_else(|why| panic!("the list: {why:?}: {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn where_github_asks_to_wait_the_page_says_until_when() {
    let gh = Canned::new(Mode::RateLimited);
    let session = session_over(&gh, true, &Panes::new());
    let page = open(&session, WIDE, None, "GitHub asks to wait").expect("the page opens");
    assert!(page.says("does not ask again"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_dates_leave_where_the_list_is_narrow_and_the_rows_stay() {
    let (_gh, _session, page) = open_lists(PANE);
    assert!(page.says("#231"), "{}", said(&page));
    assert!(!page.says("Nov 9"), "{}", said(&page));
    let (_gh, _session, page) = open_lists(WIDE);
    assert!(page.says("Nov 9"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_wide_head_has_the_tabs_and_the_middle_one_has_the_button_of_lists() {
    let (_gh, _session, wide) = open_lists((1400.0, 800.0));
    assert!(pressable(&wide, "tab:reviews"), "{}", said(&wide));
    assert!(!pressable(&wide, "lists"), "{}", said(&wide));
    let (_gh, _session, mid) = open_lists(MID);
    assert!(pressable(&mid, "lists"), "{}", said(&mid));
    assert!(!pressable(&mid, "tab:reviews"), "{}", said(&mid));
    // Refresh is a button of no width: its key is on the line of keys.
    assert!(!pressable(&mid, "refresh"), "{}", said(&mid));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn gh_is_asked_only_to_read_and_never_for_a_key() {
    let (gh, _session, _page) = open_lists(WIDE);
    let runs = gh.runs();
    assert!(runs.len() >= 4, "{runs:?}");
    for run in runs {
        assert!(
            run == "--version"
                || run == "api graphql --input -"
                || run.starts_with("api notifications")
                || run.starts_with("api rate_limit")
                || run.starts_with("repo view ")
                || (run.starts_with("api repos/") && run.contains("/actions/jobs/")),
            "an argument list that is not a read: {run}"
        );
    }
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_check_that_ended_is_seen_where_the_list_is_asked_again() {
    let (gh, _session, mut page) = open_lists(WIDE);
    page.press("j").expect("j");
    for _ in 0..5 {
        page.press("j").expect("j");
    }
    // #88's checks are running: the cursor's words say so.
    page.wait_for(WITHIN, |page| page.says("#88")).expect("#88");
    gh.finish_checks();
    page.press("cmd+r").expect("refresh");
    page.wait_for(WITHIN, |page| {
        page.outline()
            .accessible
            .iter()
            .any(|node| node.words.contains("#88") && node.words.contains("checks passed"))
    })
    .unwrap_or_else(|why| panic!("#88 passed: {why:?}: {}", said(&page)));
}

/// Opens what is at the cursor (`on`) in the panel, and waits for what GitHub told of it (`ready`).
fn open_panel(page: &mut Page, on: &str, ready: &str) {
    cursor_on(page, on);
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says(ready))
        .unwrap_or_else(|why| panic!("{ready:?}: {why:?}; the page says {}", said(page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn enter_opens_the_pull_request_beside_the_list_and_escape_closes_it() {
    let (gh, _session, mut page) = open_lists(WIDE);
    open_panel(&mut page, "#231", "Blocked: 1 check failing");
    // The list is still there, and the panel is a pull request whole: its head, its sections.
    assert!(page.says("#96"), "{}", said(&page));
    for words in [
        "acme/api #231",
        "ada",
        "ada/rate-limits",
        "CHECKS",
        "1 failed",
        "1 running",
        "3 passed",
        "1 skipped",
        "test (linux)",
        "deploy preview",
        "REVIEW",
        "deniz",
        "Waiting for mert, api-reviewers",
        "2 unresolved conversations",
        "FILES",
        "limits.rs",
        "DESCRIPTION",
        "CONVERSATION",
        "Does the window reset on deploy?",
    ] {
        assert!(page.says(words), "{words:?}: {}", said(&page));
    }
    for name in ["panel-close", "panel-github"] {
        assert!(pressable(&page, name), "{name}: {}", said(&page));
    }
    assert_eq!(gh.times("PullDetail"), 1);
    page.press("escape").expect("escape");
    page.wait_for(WITHIN, |page| !page.says("DESCRIPTION"))
        .expect("the panel is closed");
    assert!(page.says("#231"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_failed_check_unfolds_to_the_lines_around_its_error_and_folds_again() {
    let (gh, _session, mut page) = open_lists(WIDE);
    open_panel(&mut page, "#231", "Blocked: 1 check failing");
    page.click("check:1").expect("the check is pressed");
    page.wait_for(WITHIN, |page| page.says("left: Some(60)"))
        .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
    let text = said(&page);
    assert!(text.contains("Finished `test` profile"), "{text}");
    assert!(!text.contains("Post job cleanup"), "{text}");
    assert!(!text.contains("setup step"), "{text}");
    assert!(!text.contains("2026-11-09T"), "{text}");
    assert!(
        gh.runs()
            .iter()
            .any(|run| run == "api repos/acme/api/actions/jobs/7000/logs"),
        "{:?}",
        gh.runs()
    );
    assert!(pressable(&page, "check-github:1"), "{text}");
    page.click("check:1").expect("the check is pressed again");
    page.wait_for(WITHIN, |page| !page.says("left: Some(60)"))
        .expect("the log is folded");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_panel_follows_the_cursor_once_it_rests_and_asks_github_once_for_each() {
    let (gh, _session, mut page) = open_lists(WIDE);
    open_panel(&mut page, "#231", "Blocked: 1 check failing");
    page.press("down").expect("down");
    page.wait_for(WITHIN, |page| page.says("acme/web #96"))
        .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
    assert!(page.says("This branch has conflicts"), "{}", said(&page));
    assert_eq!(gh.times("PullDetail"), 2);
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn where_the_pane_is_narrow_the_pull_request_has_it_and_j_and_k_go_to_the_next() {
    let (_gh, _session, mut page) = open_lists(PANE);
    open_panel(&mut page, "#231", "Blocked: 1 check failing");
    assert!(!page.says("#96"), "the list is not drawn: {}", said(&page));
    assert!(pressable(&page, "panel-close"), "{}", said(&page));
    page.press("j").expect("j");
    page.wait_for(WITHIN, |page| page.says("acme/web #96"))
        .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
    page.press("k").expect("k");
    page.wait_for(WITHIN, |page| page.says("acme/api #231"))
        .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
    page.press("escape").expect("escape");
    page.wait_for(WITHIN, |page| page.says("#96"))
        .expect("the list is back");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn an_issue_has_its_facts_its_sub_issues_the_pull_request_that_closes_it_and_its_comments() {
    let (gh, _session, mut page) = open_lists(WIDE);
    page.press("4").expect("4");
    page.wait_for(WITHIN, |page| page.says("#224"))
        .expect("the issues are there");
    open_panel(&mut page, "#224", "Count 304s in the usage numbers");
    for words in [
        "Labels",
        "bug",
        "Assignees",
        "ada",
        "Milestone",
        "3.0",
        "Sub-issue",
        "Development",
        "Add per-key rate limits to the public API",
        "DESCRIPTION",
        "COMMENTS",
        "The CDN strips them on 304.",
    ] {
        assert!(page.says(words), "{words:?}: {}", said(&page));
    }
    assert_eq!(gh.times("IssueDetail"), 1);
    assert_eq!(gh.times("IssueLinks"), 1);
}

/// The titles of the entries of the menu that is open.
fn menu_titles(page: &Page) -> Vec<String> {
    page.menu()
        .expect("a menu is open")
        .entries
        .iter()
        .filter_map(|entry| match entry {
            pencere_view::MenuEntry::Item { title, .. } => Some(title.clone()),
            _ => None,
        })
        .collect()
}

/// The card of the reasons to close an issue is open (the kit's, by the button): `reason` is chosen in it by the
/// keyboard, the first (completed) where it opens and the other a row down.
fn close_as(page: &mut Page, reason: &str) {
    page.wait_for(WITHIN, |page| {
        page.says("Close as completed") && page.says("Close as not planned")
    })
    .unwrap_or_else(|why| panic!("the card of reasons: {why:?}: {}", said(page)));
    assert!(page.menu().is_none(), "not the host's menu: {}", said(page));
    if reason == "Close as not planned" {
        page.press("down").expect("down");
    }
    page.press("enter").expect("enter");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn what_an_issue_is_tied_to_opens_in_the_panel_by_a_press_and_by_the_menu_of_its_key() {
    let (gh, _session, mut page) = open_lists(WIDE);
    page.press("4").expect("4");
    page.wait_for(WITHIN, |page| page.says("#224"))
        .expect("the issues are there");
    open_panel(&mut page, "#224", "Count 304s in the usage numbers");
    // A press on the pull request that closes it opens it beside the issues, which do not hold it.
    page.click("linked:3").expect("the pull request is pressed");
    page.wait_for(WITHIN, |page| page.says("Blocked: 1 check failing"))
        .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
    assert!(page.says("acme/api #231"), "{}", said(&page));
    assert!(
        page.says("#218"),
        "the issues are still beside it: {}",
        said(&page)
    );
    // The lists asked for again do not take it away: the cursor was not moved by the person.
    let asked = gh.times("MyIssues");
    page.press("mod+r").expect("refresh");
    page.wait_for(WITHIN, |_| gh.times("MyIssues") > asked)
        .expect("the lists are asked again");
    page.advance(0.6).expect("a moment");
    assert!(page.says("acme/api #231"), "{}", said(&page));
    // The keys of one thing are for what the panel shows, not for the issue under the cursor.
    page.press("mod+shift+i").expect("copy the reference");
    assert_eq!(page.pasteboard(), Some("acme/api#231"));
    page.press("shift+o").expect("open on GitHub");
    assert_eq!(
        page.links().last().map(String::as_str),
        Some("https://github.com/acme/api/pull/231")
    );
    // Esc closes it; the cursor is still on the issue, and Enter opens it again.
    page.press("escape").expect("escape");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("The CDN strips them on 304."))
        .unwrap_or_else(|why| panic!("the issue again: {why:?}: {}", said(&page)));
    // Its key opens the menu of them all, each with its way; a pick opens that one.
    page.press("mod+shift+down").expect("the key");
    page.wait_for(WITHIN, |page| page.menu().is_some())
        .unwrap_or_else(|why| panic!("the menu: {why:?}: {}", said(&page)));
    assert_eq!(
        menu_titles(&page),
        vec![
            "#225  Count 304s in the usage numbers  \u{b7} Sub-issue",
            "#219  Send Retry-After on 429  \u{b7} Sub-issue",
            "#231  Add per-key rate limits to the public API  \u{b7} Development",
        ]
    );
    page.pick_titled("#225  Count 304s in the usage numbers  \u{b7} Sub-issue")
        .expect("the pick");
    page.wait_for(WITHIN, |page| page.says("The export can take a new column"))
        .unwrap_or_else(|why| panic!("the sub-issue: {why:?}: {}", said(&page)));
    assert!(page.says("acme/api #225"), "{}", said(&page));
    // An issue with nothing under it has nothing for the key.
    page.press("mod+shift+down").expect("the key");
    assert!(page.menu().is_none(), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn tab_brings_the_keyboard_to_a_line_an_issue_is_tied_to_and_enter_opens_it() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    page.press("4").expect("4");
    page.wait_for(WITHIN, |page| page.says("#224"))
        .expect("the issues are there");
    open_panel(&mut page, "#224", "Count 304s in the usage numbers");
    // Tab goes by the order the page is written in, from nowhere to the first: as many presses as the
    // place of the line in that order.
    let name = pencere_view::Id::named("linked:1");
    let place = page
        .laid()
        .expect("laid out")
        .focus_order()
        .iter()
        .position(|id| *id == name)
        .unwrap_or_else(|| panic!("the line is not one the keyboard reaches: {}", said(&page)));
    for _ in 0..=place {
        page.press("tab").expect("tab");
    }
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("The export can take a new column"))
        .unwrap_or_else(|why| panic!("Enter on the line opens it: {why:?}: {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn in_a_narrow_pane_what_an_issue_is_tied_to_opens_over_the_list_and_esc_then_enter_bring_the_issue_back()
 {
    let (_gh, _session, mut page) = open_lists(PANE);
    page.press("4").expect("4");
    page.wait_for(WITHIN, |page| page.says("#224"))
        .expect("the issues are there");
    open_panel(&mut page, "#224", "Milestone");
    page.press("mod+shift+down").expect("the key");
    page.wait_for(WITHIN, |page| page.menu().is_some())
        .unwrap_or_else(|why| panic!("the menu: {why:?}: {}", said(&page)));
    page.pick_titled("#231  Add per-key rate limits to the public API  \u{b7} Development")
        .expect("the pick");
    page.wait_for(WITHIN, |page| page.says("acme/api #231"))
        .unwrap_or_else(|why| panic!("the pull request: {why:?}: {}", said(&page)));
    page.press("escape").expect("escape");
    page.wait_for(WITHIN, |page| {
        page.says("#218") && !page.says("acme/api #231")
    })
    .unwrap_or_else(|why| panic!("the list: {why:?}: {}", said(&page)));
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("acme/api #224"))
        .unwrap_or_else(|why| panic!("the issue again: {why:?}: {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_card_of_lists_finds_the_folders_repository_and_searches_github_by_typing() {
    let (gh, _session, mut page) = open_lists(MID);
    page.press("g").expect("g");
    page.wait_for(WITHIN, |page| page.says("Pull requests in acme/api"))
        .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
    assert!(page.says("Issues in acme/api"), "{}", said(&page));
    // Typing words offers to search GitHub for them.
    page.type_text("retry").expect("typed");
    page.wait_for(WITHIN, |page| {
        page.says("Search pull requests on GitHub for")
    })
    .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| {
        page.says("Search: retry") && page.says("Results")
    })
    .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
    assert_eq!(gh.times("SearchPulls"), 1);
    // Escape goes back to the list it came from.
    page.press("escape").expect("escape");
    page.wait_for(WITHIN, |page| page.says("Needs you"))
        .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_review_asked_of_the_person_says_what_it_waits_for_and_names_them_as_you() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    page.press("2").expect("2");
    page.wait_for(WITHIN, |page| page.says("#235"))
        .expect("the reviews are there");
    open_panel(&mut page, "#235", "Waiting: review required");
    // Not a stop: a ring, and the person is "you", not their login. The line of the conversations on the
    // code says how many are open, and is pressable.
    assert!(page.says("Waiting for you"), "{}", said(&page));
    assert!(page.says("3 unresolved conversations"), "{}", said(&page));
    assert!(pressable(&page, "panel-unresolved"), "{}", said(&page));
    assert!(!page.says("Blocked"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_conversations_on_the_code_are_blocks_and_shift_c_goes_to_the_first_of_them() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    open_panel(&mut page, "#231", "Blocked: 1 check failing");
    // Out of view to begin with: the conversation is at the end of the panel.
    let before = page.bounds("panel-thread").expect("the first block");
    let scroll = page.bounds("panel-scroll").expect("the box that scrolls");
    assert!(before.y > scroll.y + scroll.h, "{before:?} {scroll:?}");
    page.press("shift+c").expect("shift and c");
    page.wait_for(WITHIN, |page| {
        page.says("This 600 should come from the plan, not a constant.")
    })
    .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
    page.advance(0.8).expect("the scroll");
    let text = said(&page);
    for words in [
        "src/api/limits.rs:42",
        "src/api/window.rs:18",
        "2 replies",
        "No replies",
        "2 resolved conversations",
        "Reset the window on the minute, not on the first hit.",
    ] {
        assert!(text.contains(words), "{words:?}: {text}");
    }
    // The first block is in view (the end of the panel is as far as it scrolls, so it may not be at the top).
    let thread = page.bounds("panel-thread").expect("the first block");
    let scroll = page.bounds("panel-scroll").expect("the box that scrolls");
    assert!(
        thread.y >= scroll.y && thread.y + thread.h <= scroll.y + scroll.h + 1.0,
        "the block is at {} to {} of a box from {} to {}",
        thread.y,
        thread.y + thread.h,
        scroll.y,
        scroll.y + scroll.h
    );
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_card_of_keys_writes_each_key_once_and_has_the_diff_and_the_inbox() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    page.press("?").expect("?");
    page.wait_for(WITHIN, |page| page.says("Mark as read"))
        .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
    let text = said(&page);
    for words in [
        // The groups the table has that the card left out.
        "Previous file",
        "Next file",
        "Mark as read",
        // The copies, with the one that has no key.
        "Copy the reference",
        "Copy the branch name",
        "Copy the checkout command",
        "Copy the link",
        // A key said once: the commands that are command and enter are one line (its words wrap).
        "Add the words to your review, send the review",
        "Ask GitHub again",
    ] {
        assert!(text.contains(words), "{words:?}: {text}");
    }
    assert_eq!(text.matches("Ask GitHub again").count(), 1, "{text}");
    assert_eq!(text.matches("send the review").count(), 1, "{text}");
    // The caps of a key are once on the screen: the line of keys under the card says nothing.
    assert_eq!(text.matches("refresh").count(), 0, "{text}");
    assert_eq!(text.matches("\u{2318}|R|").count(), 1, "{text}");
    // What is finished from the panel has its keys on the card.
    for words in [
        "Close it, or open it again",
        "Merge the pull request",
        "Make the draft ready for review",
        "Assign yourself, or unassign me",
    ] {
        assert!(text.contains(words), "{words:?}: {text}");
    }
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn what_the_pointer_does_on_the_panel_the_keyboard_does_as_well() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    open_panel(&mut page, "#231", "Blocked: 1 check failing");
    // E unfolds the lines of the failed check, and goes on from it.
    page.press("e").expect("e");
    page.wait_for(WITHIN, |page| page.says("left: Some(60)"))
        .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
    page.press("e").expect("e again");
    page.wait_for(WITHIN, |page| !page.says("left: Some(60)"))
        .expect("the lines are folded after the last check");
    // D opens the diff from the first file.
    page.press("d").expect("d");
    page.wait_for(WITHIN, |page| {
        page.editor_text("diff")
            .is_some_and(|text| text.contains("pub struct Limiter"))
    })
    .unwrap_or_else(|why| panic!("the diff is in the editor: {why:?}; {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn e_goes_from_one_failed_check_to_the_next_and_folds_the_last() {
    let (gh, _session, mut page) = open_lists(WIDE);
    for _ in 0..2 {
        page.press("j").expect("j");
    }
    open_panel(&mut page, "#226", "2 checks failing");
    let read = |job: &str| {
        let wanted = format!("api repos/acme/api/actions/jobs/{job}/logs");
        gh.runs().contains(&wanted)
    };
    page.press("e").expect("e");
    page.wait_for(WITHIN, |_| read("7000"))
        .unwrap_or_else(|why| panic!("the first log: {why:?}: {}", said(&page)));
    assert!(!read("7001"));
    page.press("e").expect("e again");
    page.wait_for(WITHIN, |_| read("7001"))
        .unwrap_or_else(|why| panic!("the second log: {why:?}: {}", said(&page)));
    page.press("e").expect("e a third time");
    page.wait_for(WITHIN, |page| !page.says("left: Some(60)"))
        .expect("both are folded");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_palette_with_a_pull_request_open_offers_what_has_no_key() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    open_panel(&mut page, "#231", "Blocked: 1 check failing");
    page.press("cmd+k").expect("the palette");
    page.wait_for(WITHIN, |page| page.says("Do it"))
        .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
    page.type_text("checkout").expect("the words");
    page.wait_for(WITHIN, |page| page.says("Copy the checkout command"))
        .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_palette_is_there_on_the_screen_of_the_missing_sign_in_and_does_what_its_button_does() {
    let gh = Canned::new(Mode::SignedOut);
    let panes = Panes::new();
    let session = session_over(&gh, true, &panes);
    let mut page = open(&session, WIDE, None, "Sign in to GitHub").expect("the page opens");
    page.press("cmd+k").expect("the palette");
    page.wait_for(WITHIN, |page| page.says("Do it"))
        .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
    // (No list to filter here.)
    assert!(!page.says("Filter the list"), "{}", said(&page));
    page.type_text("Sign in").expect("the words");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |_| {
        !panes
            .runs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
    })
    .unwrap_or_else(|why| panic!("a pane is made: {why:?}: {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_line_of_unresolved_conversations_is_there_where_there_are_none() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    open_panel(&mut page, "#231", "Blocked: 1 check failing");
    page.press("escape").expect("escape");
    for _ in 0..4 {
        page.press("j").expect("j");
    }
    open_panel(&mut page, "#227", "No unresolved conversations");
    assert!(page.says("Ready to merge"), "{}", said(&page));
    assert!(!pressable(&page, "panel-unresolved"), "{}", said(&page));
}

/// Opens the diff of the file `index` of the pull request on `on`, from the Files of its panel.
fn open_diff(page: &mut Page, on: &str, ready: &str, index: usize) {
    open_panel(page, on, ready);
    page.click(&format!("file:{index}")).expect("a file");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_file_opens_its_diff_over_the_pane_and_the_files_step_with_p_and_n() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    open_diff(&mut page, "#231", "Blocked: 1 check failing", 1);
    page.wait_for(WITHIN, |page| {
        page.editor_text("diff")
            .is_some_and(|text| text.contains("pub struct Limiter"))
    })
    .unwrap_or_else(|why| panic!("the diff is in the editor: {why:?}; {}", said(&page)));
    // The document is the code, with nothing of the diff's marks in it; the hunks' heads are lines of it.
    let text = page.editor_text("diff").expect("the document");
    assert!(text.contains("use crate::plans::Plan;"), "{text}");
    assert!(!text.contains("+use crate"), "{text}");
    assert!(!text.contains("-use crate"), "{text}");
    assert!(text.contains("@@ -1,8 +1,10 @@"), "{text}");
    // The list and its head are not on the page; what is: the way back, the file, the others, GitHub.
    for words in [
        "Back",
        "limits.rs",
        "+120",
        "Previous file",
        "Next file",
        "Open on GitHub",
    ] {
        assert!(page.says(words), "{words:?}: {}", said(&page));
    }
    assert!(!page.says("My pull requests"), "{}", said(&page));
    assert!(!page.says("Filter"), "{}", said(&page));
    // The numbers and the marks are text the editor draws, and the language's colours and the grounds of
    // the lines are in layers of its own.
    let buffer = page.editor("diff").expect("the editor");
    assert!(buffer.has_widgets());
    assert!(buffer.layer_names().iter().any(|name| name == "diff"));
    // The space bar reads on, a page at a time, as it does in the panel.
    let at = page.editor("diff").expect("the editor").main().head;
    page.press("space").expect("space");
    page.advance(0.3).expect("a moment");
    assert!(
        page.editor("diff").expect("the editor").main().head > at,
        "the space bar moves the caret a page down"
    );
    // The first file has nothing before it.
    assert!(!pressable(&page, "diff-previous"), "{}", said(&page));
    assert!(pressable(&page, "diff-next"));
    // N is the next file, P the one before it.
    page.press("n").expect("n");
    page.wait_for(WITHIN, |page| page.says("mod.rs"))
        .unwrap_or_else(|why| panic!("the next file: {why:?}; {}", said(&page)));
    assert!(pressable(&page, "diff-previous"));
    page.press("p").expect("p");
    page.wait_for(WITHIN, |page| page.says("limits.rs"))
        .unwrap_or_else(|why| panic!("the first file again: {why:?}; {}", said(&page)));
    // Esc goes back to the pull request, which is where it was left.
    page.press("escape").expect("escape");
    page.wait_for(WITHIN, |page| page.says("Blocked: 1 check failing"))
        .unwrap_or_else(|why| panic!("back: {why:?}; {}", said(&page)));
    assert!(!page.says("Previous file"), "{}", said(&page));
    assert!(page.says("My pull requests"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn lines_selected_in_a_diff_are_copied_as_code_with_no_marks_or_numbers() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    open_diff(&mut page, "#231", "Blocked: 1 check failing", 1);
    page.wait_for(WITHIN, |page| {
        page.editor_text("diff")
            .is_some_and(|text| text.contains("pub struct Limiter"))
    })
    .expect("the diff is in the editor");
    let text = page.editor_text("diff").expect("the document");
    let first = text.find("use crate::plans::Plan;").expect("a line added");
    let last =
        text.find("use crate::store::Store;").expect("the next") + "use crate::store::Store;".len();
    page.select("diff", first, last).expect("select");
    page.press("cmd+c").expect("copy");
    assert_eq!(
        page.pasteboard(),
        Some("use crate::plans::Plan;\nuse crate::store::Store;")
    );
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_file_github_does_not_diff_says_so_and_the_buttons_that_have_nowhere_to_go_are_dim() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    page.press("j").expect("j");
    open_diff(&mut page, "#96", "This branch has conflicts", 3);
    page.wait_for(WITHIN, |page| {
        page.says("This diff is too large to show here")
    })
    .unwrap_or_else(|why| panic!("too large: {why:?}; {}", said(&page)));
    assert!(page.says("package-lock.json"), "{}", said(&page));
    // The last file has none after it; GitHub has the whole of it.
    assert!(pressable(&page, "diff-previous"));
    assert!(!pressable(&page, "diff-next"));
    assert!(pressable(&page, "diff-github"));
    assert!(page.editor("diff").is_none());
}

// --- Review in the diff: what is said on the lines -------------------------------------------------

/// The diff of the first file of #231 (src/api/limits.rs) over the wide page, its conversations under their
/// lines: one open with an answer of the person's that waits, one resolved.
fn open_limits() -> (Arc<Canned>, Arc<Session>, Page) {
    let (gh, session, mut page) = open_lists(WIDE);
    // (The fixture of the pull request shows a review of the person's that waits, with one comment.)
    gh.waiting("PRR_231_pending", 1);
    open_diff(&mut page, "#231", "Blocked: 1 check failing", 1);
    page.wait_for(WITHIN, |page| {
        page.editor_text("diff")
            .is_some_and(|text| text.contains("pub struct Limiter"))
            && page.says("This 600 should come from the plan")
    })
    .unwrap_or_else(|why| panic!("the diff and its conversations: {why:?}; {}", said(&page)));
    page.advance(0.5).expect("the zones settle");
    (gh, session, page)
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_conversation_stands_under_its_line_and_a_resolved_one_is_one_line_until_it_is_shown() {
    let (_gh, _session, mut page) = open_limits();
    let text = said(&page);
    for words in [
        "This 600 should come from the plan, not a constant.",
        "Pending",
        "Delete",
        "Resolve conversation",
        "Resolved",
        "Show",
        "1|pending comment",
    ] {
        assert!(text.contains(words), "{words:?}: {text}");
    }
    // The resolved one is a line, which opens with Show.
    assert!(!page.says("Unresolve conversation"), "{text}");
    // Each stands under its own line: the resolved one (line 3) above the open one (line 42).
    let resolved = page
        .bounds("talk-PRRT_231_c/e")
        .expect("the zone of the resolved one");
    let open = page
        .bounds("talk-PRRT_231_a/e")
        .expect("the zone of the open one");
    assert!(resolved.y < open.y, "{resolved:?} {open:?}");
    page.click("talk-show:PRRT_231_c").expect("Show");
    page.wait_for(WITHIN, |page| page.says("Unresolve conversation"))
        .unwrap_or_else(|why| panic!("shown: {why:?}; {}", said(&page)));
    assert!(page.says("Take impl Write here"), "{}", said(&page));
}

/// The name of the host's field of the words written in place `slot` under the lines of a diff.
fn talk_field(slot: &str) -> String {
    format!("talk:{slot}/field")
}

/// Whether the keyboard is in the host's field `name`.
fn typing_in_field(page: &Page, name: &str) -> bool {
    page.focus() == pencere_drive::headless::Focus::Field(pencere_view::Id::named(name))
}

/// Puts the caret on the line of the diff that holds `words`.
fn caret_on(page: &mut Page, words: &str) {
    let text = page.editor_text("diff").expect("the document");
    let at = text
        .find(words)
        .unwrap_or_else(|| panic!("{words:?} is a line of the diff: {text}"));
    page.select("diff", at, at).expect("the caret");
    page.advance(0.1).expect("a moment");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn enter_opens_the_field_under_the_caret_line_and_command_enter_sends_the_comment_once() {
    let (gh, _session, mut page) = open_limits();
    caret_on(&mut page, "let plan = Plan::of(key);");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("Comment on line 38"))
        .unwrap_or_else(|why| panic!("the field: {why:?}; {}", said(&page)));
    let slot = "acme/api#231:src/api/limits.rs:right:38-38";
    assert!(
        typing_in_field(&page, &talk_field(slot)),
        "{:?}",
        page.focus()
    );
    // It is under the line, above the one that follows it, and the open conversation (line 42) is below.
    page.advance(0.4).expect("the gap");
    let field = page
        .bounds("talk-comment/e")
        .expect("the zone of the field");
    let after = page.bounds("talk-PRRT_231_a/e").expect("the conversation");
    assert!(field.y < after.y, "{field:?} {after:?}");
    // Nothing to send while it is empty.
    assert!(!pressable(&page, "talk-send"), "{}", said(&page));
    page.type_text("Why a Duration here?").expect("the words");
    page.wait_for(WITHIN, |page| pressable(page, "talk-send"))
        .unwrap_or_else(|why| panic!("Add review comment: {why:?}; {}", said(&page)));
    page.press("mod+enter").expect("command and enter");
    page.wait_for(WITHIN, |_| gh.times("AddThread") == 1)
        .unwrap_or_else(|why| panic!("the comment: {why:?}; {}", said(&page)));
    let sent = sent_variables(&gh, "AddThread", 0);
    assert_eq!(sent["path"], "src/api/limits.rs");
    assert_eq!(sent["line"], 38);
    assert_eq!(sent["side"], "RIGHT");
    assert!(sent["startLine"].is_null(), "{sent}");
    assert_eq!(sent["body"], "Why a Duration here?");
    // It is in the review that waits now (the pull request is read again), the field is put away and the
    // keyboard is the code's. It is sent once.
    page.wait_for(WITHIN, |page| {
        !page.says("Comment on line 38") && said(page).contains("2|pending comments")
    })
    .unwrap_or_else(|why| panic!("put away: {why:?}; {}", said(&page)));
    assert_eq!(
        page.focus(),
        pencere_drive::headless::Focus::Editor(pencere_view::Id::named("diff"))
    );
    page.advance(0.6).expect("a moment");
    assert_eq!(gh.times("AddThread"), 1);
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn lines_selected_are_one_comment_with_their_first_and_last_and_a_line_taken_away_is_the_left_side()
{
    let (gh, _session, mut page) = open_limits();
    let text = page.editor_text("diff").expect("the document");
    let first = text.find("let used = ").expect("a line added");
    let last = text.find("let wait = ").expect("a line added later") + 3;
    page.select("diff", first, last).expect("select");
    page.advance(0.1).expect("a moment");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("Comment on lines 39 to 41"))
        .unwrap_or_else(|why| panic!("the field: {why:?}; {}", said(&page)));
    page.type_text("These two lines want a name")
        .expect("the words");
    page.press("mod+enter").expect("command and enter");
    page.wait_for(WITHIN, |_| gh.times("AddThread") == 1)
        .unwrap_or_else(|why| panic!("the comment: {why:?}; {}", said(&page)));
    let sent = sent_variables(&gh, "AddThread", 0);
    assert_eq!(
        (sent["startLine"].as_u64(), sent["line"].as_u64()),
        (Some(39), Some(41))
    );
    assert_eq!(
        (sent["startSide"].as_str(), sent["side"].as_str()),
        (Some("RIGHT"), Some("RIGHT"))
    );
    // A line that was taken away is a comment on the side that was: LEFT, by its number before the change.
    page.wait_for(WITHIN, |page| !page.says("Comment on lines 39 to 41"))
        .expect("put away");
    caret_on(&mut page, "if self.count(key) > LIMIT {");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("Comment on line 36"))
        .unwrap_or_else(|why| panic!("the field of the old line: {why:?}; {}", said(&page)));
    page.type_text("Keep the old check").expect("the words");
    page.press("mod+enter").expect("command and enter");
    page.wait_for(WITHIN, |_| gh.times("AddThread") == 2)
        .unwrap_or_else(|why| panic!("the second comment: {why:?}; {}", said(&page)));
    let sent = sent_variables(&gh, "AddThread", 1);
    assert_eq!(
        (sent["line"].as_u64(), sent["side"].as_str()),
        (Some(36), Some("LEFT"))
    );
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn shift_down_selects_lines_of_the_read_only_diff_and_enter_comments_on_them() {
    let (_gh, _session, mut page) = open_limits();
    caret_on(&mut page, "let used = ");
    page.press("shift+down").expect("shift and down");
    page.press("shift+down").expect("shift and down");
    page.advance(0.2).expect("a moment");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("Comment on lines 39 to 41"))
        .unwrap_or_else(|why| panic!("the field of three lines: {why:?}; {}", said(&page)));
    // The words go in the field and not in the document.
    page.wait_for(WITHIN, |page| {
        typing_in_field(
            page,
            &talk_field("acme/api#231:src/api/limits.rs:right:39-41"),
        )
    })
    .unwrap_or_else(|why| panic!("the keyboard: {why:?}; {:?}", page.focus()));
}

/// Opens the diff of limits.rs in two sides (the key S), at the width of a wide pane.
fn open_two_sides() -> (Arc<Canned>, Arc<Session>, Page) {
    let (gh, session, mut page) = open_limits();
    page.press("s").expect("s");
    wait_two_sides(&mut page);
    (gh, session, page)
}

fn wait_two_sides(page: &mut Page) {
    page.wait_for(WITHIN, |page| {
        page.editor_text("diff-left")
            .is_some_and(|text| text.contains("config::LIMIT"))
            && page
                .editor_text("diff-right")
                .is_some_and(|text| text.contains("plans::Plan"))
            && page.says("This 600 should come from the plan")
    })
    .unwrap_or_else(|why| panic!("two sides: {why:?}; {}", said(page)));
    page.advance(0.8).expect("the zones settle");
}

/// The top of a box, or none.
fn top_of(page: &Page, name: &str) -> Option<f32> {
    page.bounds(name).map(|at| at.y)
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn two_sides_have_the_lines_before_at_the_left_and_after_at_the_right_at_the_same_height() {
    let (_gh, _session, mut page) = open_two_sides();
    let left = page.editor_text("diff-left").expect("the left");
    let right = page.editor_text("diff-right").expect("the right");
    assert!(page.editor_text("diff").is_none());
    // What was taken away is at the left only, what was added at the right only, what did not change at both.
    assert!(
        left.contains("config::LIMIT") && !right.contains("config::LIMIT"),
        "{left}\n{right}"
    );
    assert!(
        right.contains("store::Store") && !left.contains("store::Store"),
        "{left}\n{right}"
    );
    assert!(left.contains("pub struct Limiter") && right.contains("pub struct Limiter"));
    // The conversation of the new line 3 (resolved) stands under it at the right, and an empty box as tall stands
    // at the left.
    let (real, mirror) = (
        top_of(&page, "talk-PRRT_231_c/e"),
        top_of(&page, "mirror:talk-PRRT_231_c/e"),
    );
    assert!(real.is_some(), "{}", said(&page));
    assert!(mirror.is_some());
    assert_eq!(real, mirror);
    assert_eq!(
        page.bounds("talk-PRRT_231_c/e").map(|at| at.h),
        page.bounds("mirror:talk-PRRT_231_c/e").map(|at| at.h)
    );
    // Far down, after the gaps of the changes before it, the conversation of the open one is still at the height of
    // its empty box: the two sides were scrolled to the same place, and the rows are the same height.
    page.press("shift+c").expect("shift and c");
    page.press("shift+c").expect("shift and c");
    page.advance(1.0).expect("the scroll");
    let (real, mirror) = (
        top_of(&page, "talk-PRRT_231_a/e"),
        top_of(&page, "mirror:talk-PRRT_231_a/e"),
    );
    assert!(
        real.is_some() && mirror.is_some(),
        "{real:?} {mirror:?}; {}",
        said(&page)
    );
    assert!(
        (real.unwrap() - mirror.unwrap()).abs() < 0.6,
        "{real:?} {mirror:?}"
    );
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_two_sides_are_scrolled_together() {
    let (_gh, _session, mut page) = open_two_sides();
    page.press("shift+c").expect("shift and c");
    page.press("shift+c").expect("shift and c");
    page.advance(1.0).expect("the scroll");
    // Down a page by the key (in the editor that has the keyboard): the other goes with it.
    page.press("space").expect("space");
    page.advance(1.0).expect("the scroll");
    let (real, mirror) = (
        top_of(&page, "talk-PRRT_231_a/e"),
        top_of(&page, "mirror:talk-PRRT_231_a/e"),
    );
    if let (Some(real), Some(mirror)) = (real, mirror) {
        assert!((real - mirror).abs() < 0.6, "{real} {mirror}");
    }
    // Back up to the top by the keys: a conversation of the top is at the same height on both.
    page.press("shift+c").expect("shift and c");
    page.advance(1.0).expect("the scroll");
    let (real, mirror) = (
        top_of(&page, "talk-PRRT_231_c/e"),
        top_of(&page, "mirror:talk-PRRT_231_c/e"),
    );
    assert!(real.is_some() && mirror.is_some(), "{real:?} {mirror:?}");
    assert!(
        (real.unwrap() - mirror.unwrap()).abs() < 0.6,
        "{real:?} {mirror:?}"
    );
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_choice_is_kept_for_every_pull_request_and_is_dim_where_there_is_no_room_or_one_side() {
    let gh = Canned::new(Mode::Fine);
    let state = tempfile::tempdir().expect("a folder");
    let session = session_keeping(&gh, true, &Panes::new(), Some(state.path()));
    let mut page = open(&session, WIDE, None, "Needs you").expect("the page opens");
    gh.waiting("PRR_231_pending", 1);
    open_diff(&mut page, "#231", "Blocked: 1 check failing", 1);
    page.wait_for(WITHIN, |page| {
        page.editor_text("diff")
            .is_some_and(|text| text.contains("pub struct Limiter"))
            && page.says("This 600 should come from the plan")
    })
    .unwrap_or_else(|why| panic!("the diff: {why:?}; {}", said(&page)));
    page.advance(0.5).expect("the zones settle");
    assert!(pressable(&page, "diff-view:split"));
    assert!(pressable(&page, "diff-view:unified"));
    let places = |page: &Page| {
        [
            "diff-back",
            "diff-pending",
            "diff-view",
            "diff-github",
            "diff-viewed",
            "diff-next",
            "diff-files",
        ]
        .map(|name| page.bounds(name).map(|r| (r.x, r.y, r.w, r.h)))
    };
    let one_column = places(&page);
    // The pointer: the choice is made, kept by the program, and nothing at the top or in the file's row moves.
    page.click("diff-view:split").expect("Split");
    wait_two_sides(&mut page);
    assert_eq!(places(&page), one_column);
    let state = session.paths.state.clone().expect("a state directory");
    assert_eq!(
        crate::state::prefs::load(&state).diff.as_deref(),
        Some("split")
    );
    // A file that is new has one side: the choice is dim and says why; the choice itself is kept.
    page.press("n").expect("n");
    page.press("n").expect("n");
    page.wait_for(WITHIN, |page| {
        page.says("New file")
            && page
                .editor_text("diff")
                .is_some_and(|text| text.contains("pub"))
    })
    .unwrap_or_else(|why| panic!("the new file: {why:?}; {}", said(&page)));
    assert!(page.editor_text("diff-left").is_none());
    assert!(!pressable(&page, "diff-view:split"));
    assert!(pressable(&page, "diff-view:unified"));
    assert!(said(&page).contains("Split"));
    // The key does nothing where it is dim.
    page.press("s").expect("s");
    page.advance(0.3).expect("a moment");
    assert!(page.editor_text("diff-left").is_none());
    assert_eq!(
        crate::state::prefs::load(&state).diff.as_deref(),
        Some("split")
    );
    // Back to the file of two sides, and the key makes it one column again, kept.
    page.press("p").expect("p");
    page.press("p").expect("p");
    wait_two_sides(&mut page);
    page.press("s").expect("s");
    page.wait_for(WITHIN, |page| {
        page.editor_text("diff")
            .is_some_and(|text| text.contains("config::LIMIT"))
    })
    .unwrap_or_else(|why| panic!("one column: {why:?}; {}", said(&page)));
    assert_eq!(
        crate::state::prefs::load(&state).diff.as_deref(),
        Some("unified")
    );
    assert!(page.editor_text("diff-left").is_none());
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_diff_opens_in_two_sides_where_the_person_kept_them() {
    let gh = Canned::new(Mode::Fine);
    let state = tempfile::tempdir().expect("a folder");
    std::fs::write(state.path().join("prefs.json"), r#"{"diff":"split"}"#).expect("kept");
    let session = session_keeping(&gh, true, &Panes::new(), Some(state.path()));
    let mut page = open(&session, WIDE, None, "Needs you").expect("the page opens");
    gh.waiting("PRR_231_pending", 1);
    open_diff(&mut page, "#231", "Blocked: 1 check failing", 1);
    wait_two_sides(&mut page);
    assert!(page.editor_text("diff").is_none());
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_pane_with_no_room_for_two_sides_has_one_column_and_the_choice_dim() {
    let (_gh, _session, mut page) = open_lists(PANE);
    open_panel(&mut page, "#231", "Blocked: 1 check failing");
    page.press("d").expect("d");
    page.wait_for(WITHIN, |page| {
        page.editor_text("diff")
            .is_some_and(|t| t.contains("pub struct Limiter"))
    })
    .expect("the diff");
    assert!(!pressable(&page, "diff-view:split"));
    assert!(pressable(&page, "diff-view:unified"));
    page.press("s").expect("s");
    page.advance(0.3).expect("a moment");
    assert!(page.editor_text("diff-left").is_none());
    assert!(page.editor_text("diff").is_some());
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_comment_at_the_left_is_on_the_line_that_was_and_the_keys_go_from_side_to_side() {
    let (gh, _session, mut page) = open_two_sides();
    // H: the keyboard goes to the left; the caret is put on the line it is on at the right.
    page.press("h").expect("h");
    page.advance(0.3).expect("a moment");
    assert!(matches!(
        page.focus(),
        pencere_drive::headless::Focus::Editor(_)
    ));
    let text = page.editor_text("diff-left").expect("the left");
    let at = text
        .find("if self.count(key) > LIMIT {")
        .expect("a line taken away");
    page.select("diff-left", at, at).expect("the caret");
    page.advance(0.2).expect("a moment");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("Comment on line 36"))
        .unwrap_or_else(|why| panic!("the field of the old line: {why:?}; {}", said(&page)));
    page.type_text("Keep the old check").expect("the words");
    page.press("mod+enter").expect("command and enter");
    page.wait_for(WITHIN, |_| gh.times("AddThread") == 1)
        .unwrap_or_else(|why| panic!("the comment: {why:?}; {}", said(&page)));
    let sent = sent_variables(&gh, "AddThread", 0);
    assert_eq!(
        (sent["side"].as_str(), sent["line"].as_u64()),
        (Some("LEFT"), Some(36))
    );
    assert!(sent["startLine"].is_null(), "{sent}");
    // The keyboard is the code's again (the side it came from), and L goes to the right.
    page.wait_for(WITHIN, |page| !page.says("Comment on line 36"))
        .expect("put away");
    page.press("l").expect("l");
    page.advance(0.3).expect("a moment");
    assert!(matches!(
        page.focus(),
        pencere_drive::headless::Focus::Editor(_)
    ));
    let text = page.editor_text("diff-right").expect("the right");
    let at = text.find("let used = ").expect("a line added");
    page.select("diff-right", at, at).expect("the caret");
    page.advance(0.2).expect("a moment");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("Comment on line 39"))
        .unwrap_or_else(|why| panic!("the field of the new line: {why:?}; {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_comment_is_put_away_with_escape_and_its_words_are_kept_for_its_place() {
    let (gh, _session, mut page) = open_limits();
    caret_on(&mut page, "let plan = Plan::of(key);");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("Comment on line 38"))
        .expect("the field");
    page.type_text("Half a thought").expect("the words");
    page.press("escape").expect("escape");
    page.wait_for(WITHIN, |page| !page.says("Comment on line 38"))
        .unwrap_or_else(|why| panic!("put away: {why:?}; {}", said(&page)));
    assert_eq!(
        page.focus(),
        pencere_drive::headless::Focus::Editor(pencere_view::Id::named("diff"))
    );
    // Still in the diff (Esc did not go back), nothing was sent, and the words wait where they were written.
    assert!(page.says("Previous file"), "{}", said(&page));
    assert_eq!(gh.times("AddThread"), 0);
    page.press("enter").expect("enter again");
    page.wait_for(WITHIN, |page| page.says("Comment on line 38"))
        .expect("the field again");
    let slot = "acme/api#231:src/api/limits.rs:right:38-38";
    assert_eq!(page.field(&talk_field(slot)), Some("Half a thought"));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn shift_c_goes_from_conversation_to_conversation_and_enter_answers_in_the_one_it_is_in() {
    let (gh, _session, mut page) = open_limits();
    // The resolved one is shown first: it is gone to as the others are.
    page.click("talk-show:PRRT_231_c").expect("Show");
    page.wait_for(WITHIN, |page| page.says("Unresolve conversation"))
        .expect("shown");
    page.press("shift+c").expect("shift and c");
    page.advance(0.4).expect("the code moves");
    assert_eq!(page.focus(), pencere_drive::headless::Focus::Page);
    // Enter answers the one that is framed: the first of them, the resolved one (line 3).
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| {
        typing_in_field(page, &talk_field("reply:PRRT_231_c"))
    })
    .unwrap_or_else(|why| {
        panic!(
            "the answer's field: {why:?}; {:?} bounds {:?} (c: {}, a: {})",
            page.focus(),
            page.bounds(&talk_field("reply:PRRT_231_c")),
            typing_in_field(&page, &talk_field("reply:PRRT_231_c")),
            typing_in_field(&page, &talk_field("reply:PRRT_231_a"))
        )
    });
    page.press("escape").expect("escape");
    page.wait_for(WITHIN, |page| {
        page.focus() == pencere_drive::headless::Focus::Page
    })
    .expect("the keyboard is not in the field");
    // The next one is the open one: its answer waits in the review once it is sent.
    page.press("shift+c").expect("shift and c");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| {
        typing_in_field(page, &talk_field("reply:PRRT_231_a"))
    })
    .unwrap_or_else(|why| panic!("the answer's field: {why:?}; {:?}", page.focus()));
    page.type_text("Agreed.").expect("the words");
    page.press("mod+enter").expect("command and enter");
    page.wait_for(WITHIN, |_| gh.times("AddReply") == 1)
        .unwrap_or_else(|why| panic!("the answer: {why:?}; {}", said(&page)));
    // The review that waits (PRR_231_pending) takes it: none is begun.
    let sent = sent_variables(&gh, "AddReply", 0);
    assert_eq!(sent["thread"], "PRRT_231_a");
    assert_eq!(sent["review"], "PRR_231_pending");
    assert_eq!(sent["body"], "Agreed.");
    assert_eq!(gh.times("StartReview"), 0);
    // The answer is sent, its words are gone and the keyboard is the code's again.
    page.advance(0.6).expect("a moment");
    assert_eq!(
        page.focus(),
        pencere_drive::headless::Focus::Editor(pencere_view::Id::named("diff"))
    );
    // Esc in a conversation goes back to the code and not to the pull request.
    page.press("shift+c").expect("shift and c");
    page.press("escape").expect("escape");
    page.advance(0.3).expect("a moment");
    assert!(page.says("Previous file"), "{}", said(&page));
    assert_eq!(
        page.focus(),
        pencere_drive::headless::Focus::Editor(pencere_view::Id::named("diff"))
    );
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn an_answer_is_a_row_while_it_is_empty_and_away_and_a_box_of_lines_while_it_has_words_or_the_keyboard()
 {
    let (_gh, _session, mut page) = open_limits();
    let field = talk_field("reply:PRRT_231_a");
    // (The conversation of line 38 is below the first screen: Shift+C goes to it, past the one on line 3.)
    page.press("shift+c").expect("shift and c");
    page.press("shift+c").expect("shift and c");
    page.advance(0.8).expect("the scroll");
    let height = |page: &Page, name: &str| page.bounds(name).map(|at| at.h);
    let top = |page: &Page, name: &str| page.bounds(name).map(|at| at.y);
    // Empty and away: the page's own box, one row high; the two buttons stand at its top.
    assert_eq!(height(&page, "talk-answer:PRRT_231_a"), Some(28.0));
    assert!(page.bounds(&field).is_none());
    // (Reply is dim while nothing is written: it has no place of its own to be pressed at.)
    let resolve = top(&page, "talk-resolve:PRRT_231_a");
    assert!(resolve.is_some());
    // The pointer takes the keyboard into it: a box of lines with room inside (63 at the least, 10 and 6 of
    // padding), and the buttons have not moved.
    page.click("talk-answer:PRRT_231_a")
        .expect("the box of the answer");
    page.wait_for(WITHIN, |page| typing_in_field(page, &field))
        .unwrap_or_else(|why| panic!("the field: {why:?}; {:?}", page.focus()));
    page.advance(0.5).expect("the zone is measured");
    let at = page.bounds(&field).expect("the field");
    assert!(at.h >= 63.0 - 12.0 - 2.0, "{at:?}");
    assert!(page.bounds("talk-answer:PRRT_231_a").is_none());
    assert_eq!(top(&page, "talk-resolve:PRRT_231_a"), resolve);
    // Esc with nothing written: small again.
    page.press("escape").expect("escape");
    page.wait_for(WITHIN, |page| {
        height(page, "talk-answer:PRRT_231_a") == Some(28.0)
    })
    .unwrap_or_else(|why| panic!("small again: {why:?}; {}", said(&page)));
    // With words in it the box stays a box when the keyboard goes: they are never taken out of it.
    page.click("talk-answer:PRRT_231_a")
        .expect("the box of the answer");
    page.wait_for(WITHIN, |page| typing_in_field(page, &field))
        .unwrap_or_else(|why| panic!("the field: {why:?}; {:?}", page.focus()));
    page.type_text("Half a thought").expect("the words");
    page.press("escape").expect("escape");
    page.advance(0.5).expect("a moment");
    assert!(
        page.bounds("talk-answer:PRRT_231_a").is_none(),
        "{}",
        said(&page)
    );
    assert_eq!(page.field(&field), Some("Half a thought"));
    assert_eq!(top(&page, "talk-resolve:PRRT_231_a"), resolve);
    // Reply is no longer dim, and stands at the same top.
    assert_eq!(top(&page, "talk-reply:PRRT_231_a"), resolve);
    // Resolved by the pointer while words are written in it: it folds to its line, and Show brings the words
    // back where they were.
    page.click("talk-resolve:PRRT_231_a")
        .expect("Resolve conversation");
    page.wait_for(WITHIN, |page| pressable(page, "talk-show:PRRT_231_a"))
        .unwrap_or_else(|why| panic!("folded: {why:?}; {}", said(&page)));
    page.click("talk-show:PRRT_231_a").expect("Show");
    page.wait_for(WITHIN, |page| page.field(&field) == Some("Half a thought"))
        .unwrap_or_else(|why| panic!("the words back: {why:?}; {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_conversation_is_resolved_and_opened_again_once_each_by_the_key_and_by_the_pointer() {
    let (gh, _session, mut page) = open_limits();
    // The pointer: a resolved one that is shown opens again.
    page.click("talk-show:PRRT_231_c").expect("Show");
    page.wait_for(WITHIN, |page| pressable(page, "talk-resolve:PRRT_231_c"))
        .expect("Unresolve conversation");
    page.click("talk-resolve:PRRT_231_c")
        .expect("Unresolve conversation");
    page.wait_for(WITHIN, |_| gh.times("UnresolveThread") == 1)
        .unwrap_or_else(|why| panic!("opened again: {why:?}; {}", said(&page)));
    assert_eq!(
        sent_variables(&gh, "UnresolveThread", 0)["thread"],
        "PRRT_231_c"
    );
    // The key: the conversation framed (the first that is not resolved: the one on line 3 is shown, and is the
    // first) is resolved.
    page.press("shift+c").expect("shift and c");
    page.press("shift+c").expect("shift and c");
    page.press("shift+r").expect("shift and r");
    page.wait_for(WITHIN, |_| gh.times("ResolveThread") == 1)
        .unwrap_or_else(|why| panic!("resolved: {why:?}; {}", said(&page)));
    assert_eq!(
        sent_variables(&gh, "ResolveThread", 0)["thread"],
        "PRRT_231_a"
    );
    // Resolved, it is one line until it is shown, as GitHub folds it; the keyboard stays on it, and Enter
    // shows it again (where it can be opened again).
    page.wait_for(WITHIN, |page| pressable(page, "talk-show:PRRT_231_a"))
        .unwrap_or_else(|why| panic!("folded: {why:?}; {}", said(&page)));
    assert!(
        !pressable(&page, "talk-resolve:PRRT_231_a"),
        "{}",
        said(&page)
    );
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| pressable(page, "talk-resolve:PRRT_231_a"))
        .unwrap_or_else(|why| panic!("shown again: {why:?}; {}", said(&page)));
    assert_eq!(
        (gh.times("ResolveThread"), gh.times("UnresolveThread")),
        (1, 1)
    );
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_comment_that_waits_is_taken_out_after_asking_and_only_the_persons_own_has_the_button() {
    let (gh, _session, mut page) = open_limits();
    // Only the person's own comment that waits has Delete: one in the open conversation, none elsewhere.
    assert!(
        pressable(&page, "talk-delete:PRRC_231_a3"),
        "{}",
        said(&page)
    );
    assert!(
        !pressable(&page, "talk-delete:PRRC_231_a1"),
        "{}",
        said(&page)
    );
    page.press("shift+c").expect("shift and c");
    page.press("backspace").expect("backspace");
    page.wait_for(WITHIN, |page| page.says("Delete this comment?"))
        .unwrap_or_else(|why| panic!("it asks: {why:?}; {}", said(&page)));
    assert_eq!(gh.times("DeletePending"), 0);
    page.click("ask-dialog1/action/cancel").expect("Cancel");
    page.wait_for(WITHIN, |page| !page.says("Delete this comment?"))
        .expect("the question is gone");
    assert_eq!(gh.times("DeletePending"), 0);
    // Yes, with the pointer: one write, the comment's own id.
    page.click("talk-delete:PRRC_231_a3").expect("Delete");
    page.wait_for(WITHIN, |page| page.says("Delete this comment?"))
        .expect("it asks");
    page.click("ask-dialog2/action/yes").expect("Delete");
    page.wait_for(WITHIN, |_| gh.times("DeletePending") == 1)
        .unwrap_or_else(|why| panic!("taken out: {why:?}; {}", said(&page)));
    assert_eq!(
        sent_variables(&gh, "DeletePending", 0)["comment"],
        "PRRC_231_a3"
    );
}

/// How many words of the page are the key that sends.
fn sending_keys(page: &Page) -> usize {
    page.words()
        .iter()
        .filter(|word| word.ends_with("Enter") && word.contains('⌘'))
        .count()
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_key_that_sends_is_written_once_on_the_page_where_the_keyboard_is() {
    let (_gh, _session, mut page) = open_limits();
    // Nothing is framed, nothing is typed: no button writes the key.
    assert_eq!(sending_keys(&page), 0, "{:?}", page.words());
    // The conversation framed: its Reply writes it (the one only).
    page.press("shift+c").expect("shift and c");
    page.advance(0.3).expect("a moment");
    assert_eq!(sending_keys(&page), 1, "{:?}", page.words());
    // A comment on a line is begun: the button of its field writes it, and Reply does not.
    page.press("escape").expect("escape");
    caret_on(&mut page, "let plan = Plan::of(key);");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("Comment on line 38"))
        .unwrap_or_else(|why| panic!("the field: {why:?}; {}", said(&page)));
    page.advance(0.3).expect("a moment");
    assert_eq!(sending_keys(&page), 1, "{:?}", page.words());
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_file_is_marked_viewed_by_the_key_and_the_column_ticks_it() {
    let (gh, _session, mut page) = open_limits();
    assert!(page.says("1 / 6 viewed"), "{}", said(&page));
    page.press("shift+v").expect("shift and v");
    page.wait_for(WITHIN, |_| gh.times("MarkViewed") == 1)
        .unwrap_or_else(|why| panic!("viewed: {why:?}; {}", said(&page)));
    let sent = sent_variables(&gh, "MarkViewed", 0);
    assert_eq!(sent["path"], "src/api/limits.rs");
    assert_eq!(sent["pull"], "PR_acme_api_231");
    page.wait_for(WITHIN, |page| page.says("2 / 6 viewed"))
        .unwrap_or_else(|why| panic!("ticked: {why:?}; {}", said(&page)));
    // A file that is viewed is marked not viewed by the same button (mod.rs, which GitHub says is viewed).
    page.click("column:2").expect("the second file");
    page.wait_for(WITHIN, |page| {
        page.says("mod.rs") && pressable(page, "diff-viewed")
    })
    .expect("the file");
    page.click("diff-viewed").expect("Viewed");
    page.wait_for(WITHIN, |_| gh.times("UnmarkViewed") == 1)
        .unwrap_or_else(|why| panic!("not viewed: {why:?}; {}", said(&page)));
    assert_eq!(
        sent_variables(&gh, "UnmarkViewed", 0)["path"],
        "src/api/mod.rs"
    );
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_conversation_of_the_panel_opens_the_diff_at_its_line_and_one_whose_code_changed_does_not() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    open_panel(&mut page, "#231", "Blocked: 1 check failing");
    // Shift+C takes the panel to the conversation, and the keyboard into the first block: Enter opens it.
    page.press("shift+c").expect("shift and c");
    page.wait_for(WITHIN, |page| pressable(page, "thread:PRRT_231_a"))
        .unwrap_or_else(|why| panic!("the block: {why:?}; {}", said(&page)));
    page.advance(0.8).expect("the scroll");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| {
        page.editor_text("diff")
            .is_some_and(|text| text.contains("pub struct Limiter"))
            && page.says("Resolve conversation")
    })
    .unwrap_or_else(|why| panic!("the diff: {why:?}; {}", said(&page)));
    page.advance(0.5).expect("a moment");
    // The caret is on line 42 of the new file, and the keyboard is in the conversation: Enter answers it.
    let editor = page.editor("diff").expect("the editor");
    let text = page.editor_text("diff").expect("the document");
    let line = text.find("return Decision::Refuse {").expect("line 42");
    assert!(
        editor.main().head + 20 >= line && editor.main().head <= line + 30,
        "{:?} at {line}",
        editor.main()
    );
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| {
        typing_in_field(page, &talk_field("reply:PRRT_231_a"))
    })
    .unwrap_or_else(|why| panic!("the answer: {why:?}; {:?}", page.focus()));
    // A conversation whose code has changed since has nowhere to go to.
    let (_gh, _session, mut page) = open_inbox(AUDIT);
    open_panel(&mut page, AUDIT, "Waiting for");
    page.press("shift+c").expect("shift and c");
    page.wait_for(WITHIN, |page| pressable(page, "thread:PRRT_235_a"))
        .unwrap_or_else(|why| panic!("the block: {why:?}; {}", said(&page)));
    assert!(!pressable(&page, "thread:PRRT_235_b"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_places_of_the_top_and_the_file_do_not_move_from_file_to_file_or_under_a_field() {
    let (_gh, _session, mut page) = open_limits();
    // (A button that is dim has no name on the page: the second and third files have both steps.)
    let names = [
        "diff-back",
        "diff-pending",
        "diff-view",
        "diff-github",
        "diff-viewed",
        "diff-previous",
        "diff-next",
        "diff-files",
    ];
    let places = |page: &Page| -> Vec<Option<(f32, f32, f32, f32)>> {
        names
            .iter()
            .map(|name| page.bounds(name).map(|r| (r.x, r.y, r.w, r.h)))
            .collect()
    };
    page.press("n").expect("n");
    page.wait_for(WITHIN, |page| {
        page.says("mod.rs") && page.editor_text("diff").is_some_and(|t| t.contains("pub"))
    })
    .expect("the second file");
    page.advance(0.3).expect("a moment");
    let before = places(&page);
    assert!(before.iter().all(Option::is_some), "{before:?}");
    // The third file (new, one column), and a field under a line of it.
    page.press("n").expect("n");
    page.wait_for(WITHIN, |page| {
        page.says("New file") && page.editor_text("diff").is_some_and(|t| t.contains("pub"))
    })
    .expect("the third file");
    page.advance(0.3).expect("a moment");
    assert_eq!(places(&page), before);
    caret_on(&mut page, "pub");
    page.press("enter").expect("enter");
    page.advance(0.4).expect("a moment");
    assert_eq!(places(&page), before);
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_new_file_has_one_column_of_numbers_and_a_narrow_page_has_no_column_of_files() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    open_diff(&mut page, "#231", "Blocked: 1 check failing", 3);
    page.wait_for(WITHIN, |page| {
        page.says("New file") && page.editor_text("diff").is_some_and(|t| !t.is_empty())
    })
    .unwrap_or_else(|why| panic!("the new file: {why:?}; {}", said(&page)));
    page.advance(0.4).expect("a moment");
    // Only the number after the change: the widget of a line has one number and the mark.
    let text = said(&page);
    // (The spaces of the numbers are no-break spaces.)
    let one = "|    3 |+ |".replace(' ', "\u{a0}");
    let two = "|    3 |    3 |".replace(' ', "\u{a0}");
    assert!(text.contains(&one), "{text}");
    assert!(!text.contains(&two), "{text}");
    assert!(page.bounds("diff-files").is_some());
    // The same file on a narrow page: the column is not there, and P and N go between the files.
    let (_gh, _session, mut page) = open_lists(PANE);
    open_panel(&mut page, "#231", "Blocked: 1 check failing");
    page.press("d").expect("d");
    page.wait_for(WITHIN, |page| {
        page.editor_text("diff")
            .is_some_and(|t| t.contains("pub struct Limiter"))
    })
    .expect("the diff");
    assert!(page.bounds("diff-files").is_none());
    assert!(pressable(&page, "diff-next"));
}

// --- The Inbox and what is written to GitHub -------------------------------------------------------

/// What the row (or the other part) that says `words` says to a screen reader, or an empty string.
fn said_of(page: &Page, words: &str) -> String {
    page.outline()
        .accessible
        .iter()
        .find(|node| node.words.contains(words))
        .map(|node| node.words.clone())
        .unwrap_or_default()
}

/// Whether the tab `title` has its dot lit (it says it is waiting to a screen reader).
fn tab_waits(page: &Page, title: &str) -> bool {
    page.outline().accessible.iter().any(|node| {
        node.role == pencere_view::AccessibleRole::Tab && node.words == format!("{title}, waiting")
    })
}

/// The name of the editor of the words written in `slot` (the first one it has had).
fn compose_editor(slot: &str) -> String {
    format!("compose-{slot}-0")
}

/// Whether the keyboard is in the editor `name`.
fn typing_in(page: &Page, name: &str) -> bool {
    page.focus() == pencere_drive::headless::Focus::Editor(pencere_view::Id::named(name))
}

/// The page on the Inbox, with the cursor on the row that says `on`.
fn open_inbox(on: &str) -> (Arc<Canned>, Arc<Session>, Page) {
    let (gh, session, mut page) = open_lists(WIDE);
    page.press("3").expect("3");
    page.wait_for(WITHIN, |page| page.says(on))
        .unwrap_or_else(|why| panic!("the inbox: {why:?}: {}", said(&page)));
    cursor_on(&mut page, on);
    (gh, session, page)
}

/// How many times `gh` was told to mark a notification as read.
fn marks(gh: &Canned) -> Vec<String> {
    gh.runs()
        .into_iter()
        .filter(|run| run.starts_with("api --method PATCH notifications/threads/"))
        .collect()
}

const AUDIT: &str = "Stream the audit log export";

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn u_marks_a_notification_read_once_and_the_cursor_goes_on_to_the_next_unread_one() {
    let (gh, _session, mut page) = open_inbox(AUDIT);
    assert!(said_of(&page, AUDIT).contains("unread"), "{}", said(&page));
    assert!(page.says("mark read"), "{}", said(&page));
    assert!(tab_waits(&page, "Inbox"), "the dot of the tab is lit");
    page.press("u").expect("u");
    cursor_on(&mut page, "Should a 429 count");
    page.wait_for(WITHIN, |page| !said_of(page, AUDIT).contains("unread"))
        .unwrap_or_else(|why| panic!("the row is read: {why:?}: {}", said(&page)));
    assert_eq!(
        marks(&gh),
        ["api --method PATCH notifications/threads/1001"]
    );
    // The row is among the read ones now, and the dot of the tab is still lit for the three that wait.
    assert!(
        said_of(&page, "Unread, 3").contains("Unread"),
        "{}",
        said(&page)
    );
    assert!(tab_waits(&page, "Inbox"));
    // A row that was read is not marked again: u is nothing there.
    cursor_on(&mut page, "Should a 429 count");
    for _ in 0..8 {
        if cursor(&page).contains("Show the plan limit on the usage page") {
            break;
        }
        page.press("j").expect("j");
        page.advance(0.1).expect("a moment");
    }
    cursor_on(&mut page, "Show the plan limit on the usage page");
    assert!(!page.says("mark read"), "{}", said(&page));
    page.press("u").expect("u");
    page.advance(0.4).expect("a moment");
    assert_eq!(marks(&gh).len(), 1, "{:?}", gh.runs());
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_dot_of_the_inbox_goes_out_with_the_last_unread_notification_and_the_cursor_stays_put() {
    let (gh, _session, mut page) = open_inbox(AUDIT);
    for _ in 0..4 {
        page.press("u").expect("u");
        page.wait_for(WITHIN, |_| {
            gh.runs()
                .iter()
                .filter(|run| run.contains("--method PATCH"))
                .count()
                >= 1
        })
        .expect("a mark");
        page.advance(0.5).expect("a moment");
    }
    page.wait_for(WITHIN, |page| !tab_waits(page, "Inbox"))
        .unwrap_or_else(|why| panic!("the dot is out: {why:?}: {}", said(&page)));
    assert_eq!(marks(&gh).len(), 4, "{:?}", marks(&gh));
    // Nothing is left unread: no group of them, and u is nothing.
    assert!(!page.says("mark read"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_notification_that_github_does_not_take_as_read_says_so_and_stays_unread() {
    let (gh, _session, mut page) = open_inbox(AUDIT);
    gh.set_writes(Writes::Lost);
    page.press("u").expect("u");
    page.wait_for(WITHIN, |page| page.says("could not be marked as read"))
        .unwrap_or_else(|why| panic!("it says so: {why:?}: {}", said(&page)));
    assert!(said_of(&page, AUDIT).contains("unread"), "{}", said(&page));
    // Nothing was sent again by itself.
    page.advance(1.0).expect("a moment");
    assert_eq!(marks(&gh).len(), 1, "{:?}", marks(&gh));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_rows_of_the_inbox_open_in_the_panel_a_discussion_to_read_and_a_release_to_look_at_on_github()
{
    let (gh, _session, mut page) = open_inbox(AUDIT);
    page.press("j").expect("j");
    cursor_on(&mut page, "Should a 429 count");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("No: it is a refusal"))
        .unwrap_or_else(|why| panic!("the discussion: {why:?}: {}", said(&page)));
    for words in [
        "acme/api #212",
        "Q&A",
        "mert",
        "DESCRIPTION",
        "COMMENTS",
        "lena",
    ] {
        assert!(page.says(words), "{words:?}: {}", said(&page));
    }
    // A discussion is read here and not written: no field, no review.
    assert!(!page.says("Leave a comment"), "{}", said(&page));
    assert!(!pressable(&page, "comment-send"));
    assert!(!pressable(&page, "panel-review"));
    assert!(pressable(&page, "panel-github"));
    assert_eq!(gh.times("DiscussionDetail"), 1);
    // A release has no more than its name and its place.
    page.press("escape").expect("escape");
    page.wait_for(WITHIN, |page| !page.says("No: it is a refusal"))
        .expect("the panel is closed");
    cursor_on(&mut page, "Should a 429 count");
    for _ in 0..5 {
        page.press("j").expect("j");
    }
    cursor_on(&mut page, "v3.0.0-rc.1");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("GitHub has the rest of it"))
        .unwrap_or_else(|why| panic!("the release: {why:?}: {}", said(&page)));
    assert!(pressable(&page, "panel-github"));
    assert!(!pressable(&page, "panel-review"));
}

/// The notifications `gh` was told to take out of the Inbox (Done), as it was told.
fn dones(gh: &Canned) -> Vec<String> {
    gh.runs()
        .into_iter()
        .filter(|run| run.starts_with("api --method DELETE notifications/threads/"))
        .collect()
}

/// How many times `gh` was told to mark every notification read.
fn all_marks(gh: &Canned) -> usize {
    gh.runs()
        .iter()
        .filter(|run| run.starts_with("api --method PUT notifications"))
        .count()
}

/// How many times the notifications were read.
fn notes_read(gh: &Canned) -> usize {
    gh.runs()
        .iter()
        .filter(|run| run.starts_with("api notifications"))
        .count()
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn y_takes_a_notification_out_of_the_inbox_once_the_cursor_goes_on_and_a_list_that_lags_does_not_bring_it_back()
 {
    let (gh, _session, mut page) = open_inbox(AUDIT);
    assert!(said(&page).contains("Y|done"), "{}", said(&page));
    page.press("y").expect("y");
    cursor_on(&mut page, "Should a 429 count");
    page.wait_for(WITHIN, |page| !said(page).contains(AUDIT))
        .unwrap_or_else(|why| panic!("the row is gone: {why:?}: {}", said(&page)));
    assert_eq!(
        dones(&gh),
        ["api --method DELETE notifications/threads/1001"]
    );
    assert_eq!(marks(&gh).len(), 0);
    // The three that are unread still wait; the tab's dot is lit.
    assert!(
        said_of(&page, "Unread, 3").contains("Unread"),
        "{}",
        said(&page)
    );
    assert!(tab_waits(&page, "Inbox"));
    // The notifications asked for again while GitHub's list is behind do not bring it back.
    gh.lag();
    let asked = notes_read(&gh);
    page.press("mod+r").expect("refresh");
    page.wait_for(WITHIN, |_| notes_read(&gh) > asked)
        .expect("the Inbox is asked again");
    page.advance(0.8).expect("a moment");
    assert!(!said(&page).contains(AUDIT), "{}", said(&page));
    assert_eq!(dones(&gh).len(), 1);
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn y_on_a_notification_open_in_the_panel_takes_the_panel_to_the_next_one() {
    let (gh, _session, mut page) = open_inbox(AUDIT);
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("DESCRIPTION"))
        .unwrap_or_else(|why| panic!("the pull request: {why:?}: {}", said(&page)));
    // The keys of the pull request are what they were: D shows its diff, and Esc comes back to it.
    page.press("d").expect("d");
    page.wait_for(WITHIN, |page| page.editor_text("diff").is_some())
        .unwrap_or_else(|why| panic!("the diff: {why:?}: {}", said(&page)));
    page.press("escape").expect("escape");
    page.wait_for(WITHIN, |page| page.says("DESCRIPTION"))
        .unwrap_or_else(|why| panic!("the pull request again: {why:?}: {}", said(&page)));
    assert!(dones(&gh).is_empty());
    page.press("y").expect("y");
    page.wait_for(WITHIN, |page| page.says("No: it is a refusal"))
        .unwrap_or_else(|why| panic!("the discussion is open: {why:?}: {}", said(&page)));
    cursor_on(&mut page, "Should a 429 count");
    assert_eq!(dones(&gh).len(), 1);
    assert!(!said(&page).contains(AUDIT), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_done_that_github_does_not_take_says_so_and_the_row_stays() {
    let (gh, _session, mut page) = open_inbox(AUDIT);
    gh.set_writes(Writes::Lost);
    page.press("y").expect("y");
    page.wait_for(WITHIN, |page| page.says("It may be done"))
        .unwrap_or_else(|why| panic!("it says so: {why:?}: {}", said(&page)));
    page.advance(1.0).expect("a moment");
    assert_eq!(dones(&gh).len(), 1);
    assert!(said(&page).contains(AUDIT), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn shift_u_and_the_button_mark_every_notification_read_up_to_the_moment_of_the_list() {
    let (gh, _session, mut page) = open_inbox(AUDIT);
    assert!(pressable(&page, "mark-all"), "{}", said(&page));
    assert!(said(&page).contains("Mark all as read"), "{}", said(&page));
    page.press("shift+u").expect("shift and u");
    page.wait_for(WITHIN, |_| all_marks(&gh) == 1)
        .unwrap_or_else(|why| panic!("one call: {why:?}: {}", said(&page)));
    let bodies = gh.bodies("");
    let sent: serde_json::Value =
        serde_json::from_str(bodies.last().expect("a body")).expect("JSON");
    let at = sent["last_read_at"].as_str().expect("a moment");
    assert!(
        at.len() == 20 && at.ends_with('Z') && at.contains('T'),
        "{at}"
    );
    // It says so, every one is read (the group of the unread is gone, the dot is out), and nothing is sent
    // again.
    page.wait_for(WITHIN, |page| {
        page.says("Marked every notification as read")
    })
    .unwrap_or_else(|why| panic!("it says so: {why:?}: {}", said(&page)));
    page.wait_for(WITHIN, |page| {
        said_of(page, "Unread, ").is_empty() && !tab_waits(page, "Inbox")
    })
    .unwrap_or_else(|why| panic!("they are read: {why:?}: {}", said(&page)));
    assert!(!pressable(&page, "mark-all"));
    page.press("shift+u").expect("shift and u");
    page.advance(0.5).expect("a moment");
    assert_eq!(all_marks(&gh), 1);
    // The same from the button.
    let (gh, _session, mut page) = open_inbox(AUDIT);
    page.click("mark-all").expect("the button");
    page.wait_for(WITHIN, |_| all_marks(&gh) == 1)
        .unwrap_or_else(|why| panic!("one call: {why:?}: {}", said(&page)));
    page.wait_for(WITHIN, |page| said_of(page, "Unread, ").is_empty())
        .expect("they are read");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_other_button_on_a_notification_opens_the_menu_of_what_is_done_with_it_and_a_pick_does_it() {
    let (gh, _session, mut page) = open_inbox(AUDIT);
    page.right_click("row:r:thread:1002")
        .expect("the other button");
    page.wait_for(WITHIN, |page| page.menu().is_some())
        .unwrap_or_else(|why| panic!("the menu: {why:?}: {}", said(&page)));
    assert_eq!(menu_titles(&page), vec!["Mark as read", "Done"]);
    // The cursor went to the row the button pressed.
    assert!(
        cursor(&page).contains("Should a 429 count"),
        "{}",
        cursor(&page)
    );
    page.pick_titled("Mark as read").expect("the pick");
    page.wait_for(WITHIN, |_| marks(&gh).len() == 1)
        .unwrap_or_else(|why| panic!("one mark: {why:?}: {}", said(&page)));
    assert_eq!(
        marks(&gh),
        ["api --method PATCH notifications/threads/1002"]
    );
    // A row that is read has Mark as read dim in the menu; Done does it.
    page.right_click("row:r:thread:1005")
        .expect("the other button");
    page.wait_for(WITHIN, |page| page.menu().is_some())
        .expect("the menu");
    let dim: Vec<bool> = page
        .menu()
        .expect("a menu")
        .entries
        .iter()
        .filter_map(|entry| match entry {
            pencere_view::MenuEntry::Item { enabled, .. } => Some(*enabled),
            _ => None,
        })
        .collect();
    assert_eq!(dim, vec![false, true]);
    page.pick_titled("Done").expect("the pick");
    page.wait_for(WITHIN, |_| dones(&gh).len() == 1)
        .unwrap_or_else(|why| panic!("one done: {why:?}: {}", said(&page)));
    assert_eq!(
        dones(&gh),
        ["api --method DELETE notifications/threads/1005"]
    );
    page.wait_for(WITHIN, |page| {
        !said(page).contains("Show the plan limit on the usage page")
    })
    .unwrap_or_else(|why| panic!("the row is gone: {why:?}: {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_other_button_on_a_pull_request_of_another_list_opens_no_menu() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    page.right_click("row:r:acme/api#231")
        .expect("the other button");
    page.advance(0.4).expect("a moment");
    assert!(page.menu().is_none(), "{}", said(&page));
    assert!(!pressable(&page, "mark-all"));
}

/// The panel of the pull request `#235` of the Inbox, whose conversation is there.
fn open_235() -> (Arc<Canned>, Arc<Session>, Page) {
    let (gh, session, mut page) = open_inbox(AUDIT);
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("Waiting for"))
        .unwrap_or_else(|why| panic!("the pull request: {why:?}: {}", said(&page)));
    (gh, session, page)
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn v_opens_the_review_form_the_arrows_choose_what_it_says_and_the_words_are_sent_once() {
    let (gh, _session, mut page) = open_235();
    assert!(pressable(&page, "panel-review"), "{}", said(&page));
    page.press("v").expect("v");
    page.wait_for(WITHIN, |page| page.says("Review acme/api #235"))
        .unwrap_or_else(|why| panic!("the form: {why:?}: {}", said(&page)));
    for words in [
        "Comment",
        "Approve",
        "Request changes",
        "Same as: gh pr review 235 -R acme/api --comment",
    ] {
        assert!(page.says(words), "{words:?}: {}", said(&page));
    }
    // A comment needs words; an approval does not; a request for changes does.
    assert!(!pressable(&page, "review-send"), "{}", said(&page));
    page.press("right").expect("right");
    page.wait_for(WITHIN, |page| page.says("--approve"))
        .unwrap_or_else(|why| panic!("approve: {why:?}: {}", said(&page)));
    assert!(pressable(&page, "review-send"), "{}", said(&page));
    page.press("right").expect("right");
    page.wait_for(WITHIN, |page| page.says("--request-changes"))
        .unwrap_or_else(|why| panic!("changes: {why:?}: {}", said(&page)));
    assert!(!pressable(&page, "review-send"), "{}", said(&page));
    // Tab goes to the words, where every key is the editor's.
    let editor = compose_editor("review:acme/api#235");
    page.press("tab").expect("tab");
    page.wait_for(WITHIN, |page| typing_in(page, &editor))
        .unwrap_or_else(|why| panic!("the keyboard is in the words: {why:?}: {}", said(&page)));
    page.type_text("Please add a test for the reset window")
        .expect("the words");
    page.press("left").expect("left");
    page.advance(0.3).expect("a moment");
    assert!(page.says("--request-changes"), "{}", said(&page));
    page.wait_for(WITHIN, |page| pressable(page, "review-send"))
        .unwrap_or_else(|why| panic!("it can be sent: {why:?}: {}", said(&page)));
    page.press("mod+enter").expect("command and enter");
    page.wait_for(WITHIN, |_| gh.times("AddReview") == 1)
        .unwrap_or_else(|why| panic!("one review: {why:?}: {}", said(&page)));
    let sent: serde_json::Value =
        serde_json::from_str(&gh.bodies("AddReview")[0]).expect("a JSON body");
    assert_eq!(sent["variables"]["event"], "REQUEST_CHANGES");
    assert_eq!(
        sent["variables"]["body"],
        "Please add a test for the reset window"
    );
    assert!(
        sent["variables"]["pull"]
            .as_str()
            .is_some_and(|id| !id.is_empty())
    );
    // The form is gone, the pull request stays and was read again, and the lists were asked again.
    page.wait_for(WITHIN, |page| {
        !page.says("Same as: gh pr review") && page.says("Waiting for")
    })
    .unwrap_or_else(|why| panic!("back on the pull request: {why:?}: {}", said(&page)));
    page.wait_for(WITHIN, |_| gh.times("PullDetail") >= 2)
        .expect("the pull request is read again");
    assert!(gh.times("ReviewPulls") >= 2, "the lists are asked again");
    // Never a dismissal, and never twice.
    page.advance(0.6).expect("a moment");
    assert_eq!(gh.times("AddReview"), 1);
    assert!(!gh.bodies("AddReview")[0].contains("DISMISS"));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn escape_leaves_the_review_words_and_the_form_with_the_words_kept_for_the_pull_request() {
    let (gh, _session, mut page) = open_235();
    page.press("v").expect("v");
    page.wait_for(WITHIN, |page| page.says("Review acme/api #235"))
        .expect("the form");
    page.press("tab").expect("tab");
    let editor = compose_editor("review:acme/api#235");
    page.wait_for(WITHIN, |page| typing_in(page, &editor))
        .expect("the words");
    page.type_text("Kept for later").expect("the words");
    // Escape gives the keyboard back; a second closes the form; the words stay for the pull request.
    page.press("escape").expect("escape");
    page.wait_for(WITHIN, |page| !typing_in(page, &editor))
        .expect("the keyboard is back");
    assert!(page.says("Review acme/api #235"), "{}", said(&page));
    page.press("escape").expect("escape");
    page.wait_for(WITHIN, |page| !page.says("Review acme/api #235"))
        .expect("the form is closed");
    assert!(page.says("Waiting for"), "{}", said(&page));
    page.press("v").expect("v");
    page.wait_for(WITHIN, |page| {
        page.editor_text(&editor).as_deref() == Some("Kept for later")
    })
    .unwrap_or_else(|why| panic!("the words are back: {why:?}: {}", said(&page)));
    // Nothing was sent by all of that.
    assert_eq!(gh.times("AddReview"), 0);
}

/// #235 of the Inbox open in the panel, with a review begun and not sent (`comments` in it) where it is told.
fn open_235_begun(comments: Option<u64>) -> (Arc<Canned>, Arc<Session>, Page) {
    let gh = Canned::new(Mode::Fine);
    if let Some(count) = comments {
        gh.begun(count);
    }
    let session = session_over(&gh, true, &Panes::new());
    let mut page = open(&session, WIDE, None, "Needs you").expect("the page opens");
    page.press("3").expect("3");
    page.wait_for(WITHIN, |page| page.says(AUDIT))
        .unwrap_or_else(|why| panic!("the inbox: {why:?}: {}", said(&page)));
    open_panel(&mut page, AUDIT, "Waiting for");
    (gh, session, page)
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_review_begun_on_github_is_counted_and_submit_sends_it_once_by_its_id() {
    let (gh, _session, mut page) = open_235_begun(Some(2));
    // The head of the panel says how many comments wait, and the form says it and may throw them away.
    assert!(page.says("pending comments"), "{}", said(&page));
    page.press("v").expect("v");
    page.wait_for(WITHIN, |page| page.says("pending comments in your review"))
        .unwrap_or_else(|why| panic!("the form: {why:?}: {}", said(&page)));
    assert!(pressable(&page, "review-discard"), "{}", said(&page));
    // The comments in it say something: Submit review needs no words, whichever the verdict.
    assert!(pressable(&page, "review-send"), "{}", said(&page));
    page.press("right").expect("right");
    page.press("right").expect("right");
    page.wait_for(WITHIN, |page| pressable(page, "review-send"))
        .expect("it can be sent with a request for changes and no words");
    page.press("left").expect("left");
    page.press("left").expect("left");
    page.press("mod+enter").expect("command and enter");
    page.wait_for(WITHIN, |_| gh.times("SubmitReview") == 1)
        .unwrap_or_else(|why| panic!("the review is sent: {why:?}: {}", said(&page)));
    // (The review that waits is sent: a review made at once is what GitHub refuses where one waits.)
    assert_eq!(gh.times("AddReview"), 0);
    let sent = sent_variables(&gh, "SubmitReview", 0);
    assert_eq!(sent["review"], "PRR_begun");
    assert_eq!(sent["event"], "COMMENT");
    assert!(sent["body"].is_null(), "{sent}");
    page.wait_for(WITHIN, |page| {
        !page.says("pending comments") && !page.says("Same as: gh pr review")
    })
    .unwrap_or_else(|why| panic!("back on the pull request: {why:?}: {}", said(&page)));
    page.advance(0.6).expect("a moment");
    assert_eq!(gh.times("SubmitReview"), 1);
    assert!(gh.desk().is_none());
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_review_begun_where_the_page_was_not_told_is_refused_in_githubs_words_and_then_sent_as_it_is() {
    let (gh, _session, mut page) = open_235_begun(None);
    page.press("v").expect("v");
    page.wait_for(WITHIN, |page| page.says("Same as: gh pr review"))
        .expect("the form");
    let editor = compose_editor("review:acme/api#235");
    page.press("tab").expect("tab");
    page.wait_for(WITHIN, |page| typing_in(page, &editor))
        .expect("the words");
    page.type_text("Looks right to me").expect("the words");
    // A review was begun on github.com after the page read the pull request.
    gh.begun(1);
    page.wait_for(WITHIN, |page| pressable(page, "review-send"))
        .expect("it can be sent");
    page.press("mod+enter").expect("command and enter");
    page.wait_for(WITHIN, |page| page.says("only have one pending review"))
        .unwrap_or_else(|why| panic!("GitHub's words: {why:?}: {}", said(&page)));
    // The program did not turn it into another write: one `AddReview`, and no `SubmitReview`.
    assert_eq!(gh.times("AddReview"), 1);
    assert_eq!(gh.times("SubmitReview"), 0);
    // The pull request is read again, the form is told of the review, and the words are still there.
    page.wait_for(WITHIN, |page| page.says("pending comment in your review"))
        .unwrap_or_else(|why| panic!("the form is told: {why:?}: {}", said(&page)));
    assert_eq!(
        page.editor_text(&editor).as_deref(),
        Some("Looks right to me")
    );
    page.press("mod+enter").expect("command and enter");
    page.wait_for(WITHIN, |_| gh.times("SubmitReview") == 1)
        .unwrap_or_else(|why| panic!("sent as it is: {why:?}: {}", said(&page)));
    let sent = sent_variables(&gh, "SubmitReview", 0);
    assert_eq!(sent["review"], "PRR_begun");
    assert_eq!(sent["body"], "Looks right to me");
    assert_eq!(gh.times("AddReview"), 1);
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn discard_review_asks_and_throws_the_review_away_once_or_not_at_all() {
    let (gh, _session, mut page) = open_235_begun(Some(3));
    page.press("v").expect("v");
    page.wait_for(WITHIN, |page| pressable(page, "review-discard"))
        .expect("the form");
    // The key does it while the words do not have the keyboard.
    page.press("mod+backspace").expect("command and backspace");
    page.wait_for(WITHIN, |page| page.says("Discard your review?"))
        .unwrap_or_else(|why| panic!("it asks: {why:?}: {}", said(&page)));
    assert!(page.says("3 comments are in it"), "{}", said(&page));
    assert_eq!(gh.times("DiscardReview"), 0);
    // No: nothing is sent and the review stays.
    page.click("ask-dialog1/action/cancel").expect("Cancel");
    page.wait_for(WITHIN, |page| !page.says("Discard your review?"))
        .expect("the question is gone");
    assert_eq!(gh.times("DiscardReview"), 0);
    assert!(gh.desk().is_some());
    // Yes, with the pointer: one write, the form is closed and the pull request is told again.
    page.click("review-discard").expect("Discard review");
    page.wait_for(WITHIN, |page| page.says("Discard your review?"))
        .expect("it asks");
    page.click("ask-dialog2/action/yes")
        .expect("Discard review");
    page.wait_for(WITHIN, |_| gh.times("DiscardReview") == 1)
        .unwrap_or_else(|why| panic!("thrown away: {why:?}: {}", said(&page)));
    assert_eq!(
        sent_variables(&gh, "DiscardReview", 0)["review"],
        "PRR_begun"
    );
    page.wait_for(WITHIN, |page| {
        !page.says("Same as: gh pr review") && !page.says("pending comments")
    })
    .unwrap_or_else(|why| panic!("the form is gone: {why:?}: {}", said(&page)));
    assert!(gh.desk().is_none());
    page.advance(0.6).expect("a moment");
    assert_eq!(gh.times("DiscardReview"), 1);
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_review_begun_and_empty_is_sent_and_thrown_away_all_the_same() {
    let (gh, _session, mut page) = open_235_begun(Some(0));
    // No comment waits, so the head says nothing, but the form has the review: Discard review is there.
    assert!(!page.says("pending comment"), "{}", said(&page));
    page.press("v").expect("v");
    page.wait_for(WITHIN, |page| pressable(page, "review-discard"))
        .unwrap_or_else(|why| panic!("Discard review: {why:?}: {}", said(&page)));
    // (A comment of no words and no comments in it is nothing to send.)
    assert!(!pressable(&page, "review-send"), "{}", said(&page));
    page.press("right").expect("right");
    page.wait_for(WITHIN, |page| pressable(page, "review-send"))
        .expect("an approval may have no words");
    page.press("mod+enter").expect("command and enter");
    page.wait_for(WITHIN, |_| gh.times("SubmitReview") == 1)
        .unwrap_or_else(|why| panic!("sent: {why:?}: {}", said(&page)));
    assert_eq!(gh.times("AddReview"), 0);
    assert_eq!(sent_variables(&gh, "SubmitReview", 0)["event"], "APPROVE");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn on_your_own_pull_request_review_is_pressed_and_takes_a_comment_alone() {
    let (gh, _session, mut page) = open_lists(WIDE);
    // (Her own pull request that nothing waits in: the fourth line down.)
    for _ in 0..4 {
        page.press("j").expect("j");
    }
    open_panel(&mut page, "#227", "No unresolved conversations");
    assert!(pressable(&page, "panel-review"), "{}", said(&page));
    page.press("v").expect("v");
    page.wait_for(WITHIN, |page| page.says("Review acme/api #227"))
        .unwrap_or_else(|why| panic!("the form: {why:?}: {}", said(&page)));
    // Approve and Request changes are dim, and neither the arrows nor the pointer choose them.
    assert!(
        !pressable(&page, "review-verdict:approve") && !pressable(&page, "review-verdict:changes"),
        "{}",
        said(&page)
    );
    assert!(pressable(&page, "review-verdict:comment") || page.says("Comment"));
    page.press("right").expect("right");
    page.press("right").expect("right");
    page.advance(0.3).expect("a moment");
    assert!(page.says("--comment"), "{}", said(&page));
    assert!(!page.says("--approve") && !page.says("--request-changes"));
    let editor = compose_editor("review:acme/api#227");
    page.press("tab").expect("tab");
    page.wait_for(WITHIN, |page| typing_in(page, &editor))
        .expect("the words");
    page.type_text("Notes to myself").expect("the words");
    page.press("mod+enter").expect("command and enter");
    page.wait_for(WITHIN, |_| gh.times("AddReview") == 1)
        .unwrap_or_else(|why| panic!("the comment: {why:?}: {}", said(&page)));
    let sent = sent_variables(&gh, "AddReview", 0);
    assert_eq!(sent["event"], "COMMENT");
    assert_eq!(sent["body"], "Notes to myself");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_place_of_pending_comments_in_the_head_of_the_panel_does_not_move_as_the_number_comes_and_goes()
 {
    // The narrowest panel, where the head has the least room.
    let measure = |comments: Option<u64>, count: bool| {
        let gh = Canned::new(Mode::Fine);
        if let Some(n) = comments {
            gh.begun(n);
        }
        let session = session_over(&gh, true, &Panes::new());
        let mut page = open(&session, MID, None, "Needs you").expect("the page opens");
        page.press("3").expect("3");
        page.wait_for(WITHIN, |page| page.says(AUDIT))
            .expect("the inbox");
        open_panel(&mut page, AUDIT, "Waiting for");
        assert_eq!(page.says("pending comment"), count, "{}", said(&page));
        let slot = page.bounds("panel-pending").expect("its place");
        let close = page
            .bounds("close-slot")
            .or_else(|| page.bounds("panel-close"));
        (slot, close, said(&page))
    };
    let (none, _, _) = measure(None, false);
    let (one, _, _) = measure(Some(1), true);
    let (many, _, _) = measure(Some(99), true);
    for other in [one, many] {
        assert_eq!(
            (none.x, none.y, none.w, none.h),
            (other.x, other.y, other.w, other.h)
        );
    }
    // And it is inside the panel: not pushed beyond its right edge.
    assert!(none.x + none.w <= MID.0, "{none:?}");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn an_approval_with_no_words_is_sent_with_none_and_never_as_a_dismissal() {
    let (gh, _session, mut page) = open_235();
    page.press("v").expect("v");
    page.wait_for(WITHIN, |page| page.says("Review acme/api #235"))
        .expect("the form");
    page.press("right").expect("right");
    page.wait_for(WITHIN, |page| pressable(page, "review-send"))
        .expect("it can be sent");
    page.press("mod+enter").expect("command and enter");
    page.wait_for(WITHIN, |_| gh.times("AddReview") == 1)
        .unwrap_or_else(|why| panic!("one review: {why:?}: {}", said(&page)));
    let sent: serde_json::Value =
        serde_json::from_str(&gh.bodies("AddReview")[0]).expect("a JSON body");
    assert_eq!(sent["variables"]["event"], "APPROVE");
    assert!(sent["variables"]["body"].is_null(), "{sent}");
    assert!(!gh.bodies("AddReview")[0].contains("DISMISS"));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn shift_m_writes_a_comment_under_the_conversation_and_command_enter_sends_it_once() {
    let (gh, _session, mut page) = open_235();
    let editor = compose_editor("comment:acme/api#235");
    page.wait_for(WITHIN, |page| page.editor_text(&editor).is_some())
        .unwrap_or_else(|why| panic!("the field is there: {why:?}: {}", said(&page)));
    assert!(!pressable(&page, "comment-send"), "{}", said(&page));
    page.press("shift+m").expect("shift and m");
    page.wait_for(WITHIN, |page| typing_in(page, &editor))
        .unwrap_or_else(|why| panic!("the keyboard is in the field: {why:?}: {}", said(&page)));
    // A letter of a command is a letter of the words here; the arrows move the caret.
    page.type_text("Why j? Looks right").expect("the words");
    page.press("up").expect("up");
    page.advance(0.3).expect("a moment");
    assert_eq!(
        page.editor_text(&editor).as_deref(),
        Some("Why j? Looks right")
    );
    page.wait_for(WITHIN, |page| pressable(page, "comment-send"))
        .unwrap_or_else(|why| panic!("Comment can be pressed: {why:?}: {}", said(&page)));
    page.press("mod+enter").expect("command and enter");
    page.wait_for(WITHIN, |_| gh.times("AddComment") == 1)
        .unwrap_or_else(|why| panic!("one comment: {why:?}: {}", said(&page)));
    let sent: serde_json::Value =
        serde_json::from_str(&gh.bodies("AddComment")[0]).expect("a JSON body");
    assert_eq!(sent["variables"]["body"], "Why j? Looks right");
    // The pull request is read again; the field is another one with nothing in it; nothing is sent twice.
    page.wait_for(WITHIN, |page| {
        page.editor_text("compose-comment:acme/api#235-1")
            .as_deref()
            == Some("")
    })
    .unwrap_or_else(|why| panic!("the field is empty: {why:?}: {}", said(&page)));
    assert!(gh.times("PullDetail") >= 2);
    assert!(!pressable(&page, "comment-send"));
    page.press("mod+enter").expect("command and enter");
    page.advance(0.4).expect("a moment");
    assert_eq!(gh.times("AddComment"), 1);
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_review_whose_answer_was_lost_is_not_sent_again_and_says_to_look_at_the_pull_request() {
    let (gh, _session, mut page) = open_235();
    gh.set_writes(Writes::Lost);
    page.press("v").expect("v");
    page.wait_for(WITHIN, |page| page.says("Review acme/api #235"))
        .expect("the form");
    page.press("right").expect("right");
    page.wait_for(WITHIN, |page| pressable(page, "review-send"))
        .expect("an approval can be sent with no words");
    page.press("mod+enter").expect("command and enter");
    page.wait_for(WITHIN, |page| page.says("It may have been sent"))
        .unwrap_or_else(|why| panic!("it says so: {why:?}: {}", said(&page)));
    // The pull request is read again so that the person can see; the form stays; nothing is sent again.
    page.wait_for(WITHIN, |_| gh.times("PullDetail") >= 2)
        .expect("the pull request is read again");
    page.advance(1.5).expect("a moment");
    assert_eq!(gh.times("AddReview"), 1);
    assert!(page.says("Review acme/api #235"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_review_github_refuses_says_why_under_the_form_and_keeps_the_words() {
    let (gh, _session, mut page) = open_235();
    gh.set_writes(Writes::Refused);
    page.press("v").expect("v");
    page.wait_for(WITHIN, |page| page.says("Review acme/api #235"))
        .expect("the form");
    page.press("right").expect("right");
    page.press("mod+enter").expect("command and enter");
    page.wait_for(WITHIN, |page| {
        page.says("Can not approve your own pull request")
    })
    .unwrap_or_else(|why| panic!("it says why: {why:?}: {}", said(&page)));
    assert!(page.says("Review acme/api #235"), "{}", said(&page));
    assert_eq!(gh.times("AddReview"), 1);
}

// --- What is finished from the panel ---------------------------------------------------------------------

/// Moves the cursor down the lines to the one that says `words`.
pub(crate) fn go_to(page: &mut Page, words: &str) {
    for _ in 0..60 {
        if cursor(page).contains(words) {
            return;
        }
        page.press("j").expect("j");
    }
    panic!("the cursor never came to {words:?}: {}", said(page));
}

/// The words of the issue #224 in the list (the panel says its title too).
const ROW_224: &str = "api|#224|Rate limit headers are missing on 304";

/// The page on My issues with #224 open in the panel.
fn open_issue_224() -> (Arc<Canned>, Arc<Session>, Page) {
    let (gh, session, mut page) = open_lists(WIDE);
    page.press("4").expect("4");
    page.wait_for(WITHIN, |page| page.says("#224"))
        .expect("the issues are there");
    open_panel(&mut page, "#224", "Count 304s in the usage numbers");
    page.wait_for(WITHIN, |page| pressable(page, "close-slot"))
        .unwrap_or_else(|why| panic!("Close issue: {why:?}: {}", said(&page)));
    (gh, session, page)
}

/// The variables of the call number `at` of the operation `name`.
fn sent_variables(gh: &Canned, name: &str, at: usize) -> serde_json::Value {
    let body: serde_json::Value = serde_json::from_str(&gh.bodies(name)[at]).expect("a JSON body");
    body["variables"].clone()
}

#[test]
fn an_answer_begins_a_review_first_where_none_waits_and_each_of_the_two_writes_is_made_once() {
    let gh = Canned::new(Mode::Fine);
    let session = session_over(&gh, false, &Panes::new());
    session
        .reply("PR_acme_api_235", "PRRT_a", None, "Done.")
        .expect("it is made");
    assert_eq!((gh.times("StartReview"), gh.times("AddReply")), (1, 1));
    let reply = sent_variables(&gh, "AddReply", 0);
    // The answer is in the review that was begun: GitHub would send it at once otherwise.
    assert_eq!(reply["review"], "PRR_started");
    assert_eq!(reply["thread"], "PRRT_a");
    assert_eq!(gh.desk(), Some(("PRR_started".to_owned(), 1)));
    // Where one waits the answer goes into it, and none is begun.
    session
        .reply("PR_acme_api_235", "PRRT_a", Some("PRR_started"), "More.")
        .expect("it is made");
    assert_eq!((gh.times("StartReview"), gh.times("AddReply")), (1, 2));
    assert_eq!(gh.desk(), Some(("PRR_started".to_owned(), 2)));
}

#[test]
fn an_answer_into_a_review_that_waits_no_more_is_not_made_and_says_so() {
    // The page's read said a review waited; it was sent on github.com since. GitHub makes nothing and says
    // no more than that: the answer is not taken, so its words stay.
    let gh = Canned::new(Mode::Fine);
    let session = session_over(&gh, false, &Panes::new());
    let Err(WriteError::Refused(why)) =
        session.reply("PR_acme_api_235", "PRRT_a", Some("PRR_sent"), "x")
    else {
        panic!("an answer GitHub made nothing of is not made");
    };
    assert!(why.contains("made nothing"), "{why}");
    assert_eq!((gh.times("StartReview"), gh.times("AddReply")), (0, 1));
    assert_eq!(gh.desk(), None);
}

#[test]
fn an_answer_that_cannot_be_sent_begins_no_review_and_a_beginning_that_is_lost_sends_no_answer() {
    let gh = Canned::new(Mode::Fine);
    let session = session_over(&gh, false, &Panes::new());
    assert!(matches!(
        session.reply("PR_acme_api_235", "PRRT_a", None, "  "),
        Err(WriteError::Bad(_))
    ));
    assert!(matches!(
        session.reply("PR_acme_api_235", "bad id", None, "x"),
        Err(WriteError::Bad(_))
    ));
    assert_eq!(gh.times("StartReview"), 0);
    // The answer of the beginning is lost: nothing says whether the review is there, so no answer is
    // sent after it, and the beginning is not sent again.
    gh.set_writes(Writes::Lost);
    assert!(matches!(
        session.reply("PR_acme_api_235", "PRRT_a", None, "x"),
        Err(WriteError::Lost(_))
    ));
    assert_eq!((gh.times("StartReview"), gh.times("AddReply")), (1, 0));
    // GitHub refuses a second review: its words are told, and the answer is not sent.
    let gh = Canned::new(Mode::Fine);
    gh.begun(1);
    let session = session_over(&gh, false, &Panes::new());
    let Err(WriteError::Refused(why)) = session.reply("PR_acme_api_235", "PRRT_a", None, "x")
    else {
        panic!("a second review is refused");
    };
    assert!(why.contains("only have one pending review"), "{why}");
    assert_eq!((gh.times("StartReview"), gh.times("AddReply")), (1, 0));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn x_closes_an_issue_as_not_planned_the_cursor_and_the_panel_go_on_and_a_list_that_lags_does_not_bring_it_back()
 {
    let (gh, _session, mut page) = open_issue_224();
    assert!(page.says("Close issue"), "{}", said(&page));
    assert!(said(&page).contains(ROW_224), "{}", said(&page));
    page.press("x").expect("x");
    close_as(&mut page, "Close as not planned");
    page.wait_for(WITHIN, |_| gh.times("CloseIssue") == 1)
        .unwrap_or_else(|why| panic!("one closing: {why:?}: {}", said(&page)));
    let sent = sent_variables(&gh, "CloseIssue", 0);
    assert_eq!(sent["issue"], "I_acme_api_224");
    assert_eq!(sent["reason"], "NOT_PLANNED");
    page.wait_for(WITHIN, |page| page.says("Closed #224 as not planned"))
        .unwrap_or_else(|why| panic!("the toast: {why:?}: {}", said(&page)));
    // The row is in the group Closed (folded); the cursor is on the next open issue and the panel has it.
    page.wait_for(WITHIN, |page| {
        !said(page).contains(ROW_224) && said(page).contains("Closed|1")
    })
    .unwrap_or_else(|why| panic!("the row is in Closed: {why:?}: {}", said(&page)));
    cursor_on(&mut page, "#143");
    page.wait_for(WITHIN, |page| page.says("acme/web #143"))
        .unwrap_or_else(|why| panic!("the next issue is open: {why:?}: {}", said(&page)));
    // The lists asked for again while GitHub's index is behind (it still says the issue is open) do not
    // bring the row back.
    gh.lag();
    let asked = gh.times("MyIssues");
    page.press("mod+r").expect("refresh");
    page.wait_for(WITHIN, |_| gh.times("MyIssues") > asked)
        .expect("the lists are asked again");
    page.advance(0.8).expect("a moment");
    assert!(!said(&page).contains(ROW_224), "{}", said(&page));
    assert!(said(&page).contains("Closed|1"), "{}", said(&page));
    assert_eq!(gh.times("CloseIssue"), 1);
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_closed_issue_in_the_closed_group_is_opened_again_by_x_and_goes_back_among_the_open() {
    let (gh, _session, mut page) = open_issue_224();
    page.press("x").expect("x");
    close_as(&mut page, "Close as completed");
    page.wait_for(WITHIN, |page| said(page).contains("Closed|1"))
        .unwrap_or_else(|why| panic!("the row is in Closed: {why:?}: {}", said(&page)));
    assert_eq!(sent_variables(&gh, "CloseIssue", 0)["reason"], "COMPLETED");
    // The group is folded: open it, and the row is in it.
    page.press("end").expect("end");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| said(page).contains("api|#224|Rate limit"))
        .unwrap_or_else(|why| panic!("the group is open: {why:?}: {}", said(&page)));
    go_to(&mut page, "#224");
    page.wait_for(WITHIN, |page| {
        page.says("Reopen issue") && pressable(page, "close-slot")
    })
    .unwrap_or_else(|why| panic!("Reopen issue: {why:?}: {}", said(&page)));
    page.press("x").expect("x");
    // (Opening it again has no reason to give: no menu.)
    page.wait_for(WITHIN, |_| gh.times("ReopenIssue") == 1)
        .unwrap_or_else(|why| panic!("one reopening: {why:?}: {}", said(&page)));
    assert!(page.menu().is_none(), "{}", said(&page));
    assert_eq!(
        sent_variables(&gh, "ReopenIssue", 0)["issue"],
        "I_acme_api_224"
    );
    page.wait_for(WITHIN, |page| {
        page.says("Opened #224 again") && !said(page).contains("Closed|")
    })
    .unwrap_or_else(|why| panic!("it is among the open: {why:?}: {}", said(&page)));
    page.wait_for(WITHIN, |page| page.says("Close issue"))
        .unwrap_or_else(|why| panic!("Close issue again: {why:?}: {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn an_issue_github_does_not_close_says_why_stays_open_and_says_nothing_of_a_comment() {
    let (gh, _session, mut page) = open_issue_224();
    gh.set_writes(Writes::Refused);
    page.press("x").expect("x");
    close_as(&mut page, "Close as completed");
    page.wait_for(WITHIN, |page| {
        page.says("Can not approve your own pull request")
    })
    .unwrap_or_else(|why| panic!("it says why: {why:?}: {}", said(&page)));
    page.advance(0.6).expect("a moment");
    assert_eq!(gh.times("CloseIssue"), 1);
    assert!(said(&page).contains(ROW_224), "{}", said(&page));
    assert!(!page.says("The comment was sent"), "{}", said(&page));
    assert!(page.says("Close issue"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn close_with_comment_sends_the_comment_first_and_closes_only_where_it_went() {
    let (gh, _session, mut page) = open_issue_224();
    let editor = compose_editor("comment:acme/api#224");
    page.wait_for(WITHIN, |page| page.editor_text(&editor).is_some())
        .unwrap_or_else(|why| panic!("the field is there: {why:?}: {}", said(&page)));
    page.press("shift+m").expect("shift and m");
    page.wait_for(WITHIN, |page| typing_in(page, &editor))
        .expect("the keyboard is in the field");
    page.type_text("Not planned for 3.0").expect("the words");
    page.wait_for(WITHIN, |page| page.says("Close with comment"))
        .unwrap_or_else(|why| panic!("the place says so: {why:?}: {}", said(&page)));
    // The answer of the comment is lost: nothing says whether it went, and nothing is closed.
    gh.set_writes(Writes::Lost);
    page.click("close-slot").expect("the place");
    close_as(&mut page, "Close as completed");
    page.wait_for(WITHIN, |page| page.says("It may have been sent"))
        .unwrap_or_else(|why| panic!("it says so: {why:?}: {}", said(&page)));
    page.advance(1.0).expect("a moment");
    assert_eq!(gh.times("AddComment"), 1);
    assert_eq!(gh.times("CloseIssue"), 0);
    assert_eq!(
        page.editor_text(&editor).as_deref(),
        Some("Not planned for 3.0")
    );
    // Now GitHub takes the comment and does not take the closing: the field is empty and says so.
    gh.set_writes(Writes::ClosingRefused);
    page.click("close-slot").expect("the place");
    close_as(&mut page, "Close as not planned");
    page.wait_for(WITHIN, |page| {
        page.says("The comment was sent; the issue is still open")
    })
    .unwrap_or_else(|why| panic!("it says so: {why:?}: {}", said(&page)));
    assert_eq!(gh.times("AddComment"), 2);
    assert_eq!(gh.times("CloseIssue"), 1);
    assert_eq!(
        sent_variables(&gh, "AddComment", 1)["body"],
        "Not planned for 3.0"
    );
    page.wait_for(WITHIN, |page| {
        page.editor_text("compose-comment:acme/api#224-1")
            .as_deref()
            == Some("")
    })
    .unwrap_or_else(|why| panic!("the field is empty: {why:?}: {}", said(&page)));
    // And where both go, the comment goes first, once, and the issue is closed.
    gh.set_writes(Writes::Made);
    page.press("shift+m").expect("shift and m");
    page.type_text("Done in #231").expect("the words");
    page.wait_for(WITHIN, |page| page.says("Close with comment"))
        .expect("the place says so");
    page.click("close-slot").expect("the place");
    close_as(&mut page, "Close as completed");
    page.wait_for(WITHIN, |_| gh.times("CloseIssue") == 2)
        .unwrap_or_else(|why| panic!("the second closing: {why:?}: {}", said(&page)));
    assert_eq!(gh.times("AddComment"), 3);
    // Each time the comment went first and the closing came after it (the one whose comment was lost has
    // no closing at all).
    assert_eq!(
        gh.order_of(&["AddComment", "CloseIssue"]),
        [
            "AddComment",
            "AddComment",
            "CloseIssue",
            "AddComment",
            "CloseIssue"
        ]
    );
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_pull_request_that_cannot_be_merged_has_a_dim_button_and_m_opens_no_dialog() {
    let (gh, _session, mut page) = open_lists(WIDE);
    go_to(&mut page, "#96");
    open_panel(&mut page, "#96", "acme/web #96");
    page.wait_for(WITHIN, |page| page.says("Merge pull request"))
        .unwrap_or_else(|why| panic!("the button: {why:?}: {}", said(&page)));
    assert!(!pressable(&page, "panel-merge"), "{}", said(&page));
    page.press("m").expect("m");
    page.advance(0.5).expect("a moment");
    assert!(!page.says("Merge #96 into main?"), "{}", said(&page));
    assert_eq!(gh.times("MergePull"), 0);
    // A draft has no Merge pull request; it has Ready for review.
    assert!(!page.says("Ready for review"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn m_asks_how_to_merge_in_the_words_of_the_repository_and_the_choice_goes_with_the_commit_looked_at()
 {
    let (gh, _session, mut page) = open_lists(WIDE);
    go_to(&mut page, "#227");
    open_panel(&mut page, "#227", "acme/api #227");
    page.wait_for(WITHIN, |page| pressable(page, "panel-merge"))
        .unwrap_or_else(|why| panic!("Merge pull request: {why:?}: {}", said(&page)));
    page.press("m").expect("m");
    page.wait_for(WITHIN, |page| page.says("Merge #227 into main?"))
        .unwrap_or_else(|why| panic!("the dialog: {why:?}: {}", said(&page)));
    for words in [
        "Return 429 with a Retry-After header",
        "Create a merge commit",
        "Squash and merge",
        "Cancel",
    ] {
        assert!(page.says(words), "{words:?}: {}", said(&page));
    }
    // (The repository does not rebase.)
    assert!(!page.says("Rebase and merge"), "{}", said(&page));
    // Esc gives it up: nothing is merged.
    page.press("escape").expect("escape");
    page.wait_for(WITHIN, |page| !page.says("Merge #227 into main?"))
        .unwrap_or_else(|why| panic!("the dialog is gone: {why:?}: {}", said(&page)));
    assert_eq!(gh.times("MergePull"), 0);
    // The pointer chooses another way than the one GitHub offers first.
    page.click("panel-merge").expect("the button");
    page.wait_for(WITHIN, |page| page.says("Merge #227 into main?"))
        .expect("the dialog again");
    page.click("merge-dialog2/action/merge")
        .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
    page.wait_for(WITHIN, |_| gh.times("MergePull") == 1)
        .unwrap_or_else(|why| panic!("one merge: {why:?}: {}", said(&page)));
    let sent = sent_variables(&gh, "MergePull", 0);
    assert_eq!(sent["pull"], "PR_acme_api_227");
    assert_eq!(sent["method"], "MERGE");
    assert_eq!(sent["oid"], "c4ef50dcb0b3ac7b326086b94462b17eee9dcf36");
    page.wait_for(WITHIN, |page| {
        page.says("Merged #227 into main") && said(page).contains("Merged|13")
    })
    .unwrap_or_else(|why| panic!("it is in Merged: {why:?}: {}", said(&page)));
    page.wait_for(WITHIN, |page| !pressable(page, "panel-merge"))
        .expect("nothing is left to merge");
    // What GitHub offers first is what Enter chooses, and that is a squash.
    go_to(&mut page, "#61");
    open_panel(&mut page, "#61", "acme/infra #61");
    page.wait_for(WITHIN, |page| pressable(page, "panel-merge"))
        .expect("Merge pull request");
    page.press("m").expect("m");
    page.wait_for(WITHIN, |page| page.says("Merge #61 into main?"))
        .expect("the dialog");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |_| gh.times("MergePull") == 2)
        .unwrap_or_else(|why| panic!("the second merge: {why:?}: {}", said(&page)));
    assert_eq!(sent_variables(&gh, "MergePull", 1)["method"], "SQUASH");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn r_makes_a_draft_ready_for_review_and_it_goes_from_draft_to_in_review() {
    let (gh, _session, mut page) = open_lists(WIDE);
    go_to(&mut page, "#233");
    open_panel(&mut page, "#233", "acme/api #233");
    page.wait_for(WITHIN, |page| pressable(page, "panel-ready"))
        .unwrap_or_else(|why| panic!("Ready for review: {why:?}: {}", said(&page)));
    assert!(!page.says("Merge pull request"), "{}", said(&page));
    assert!(said(&page).contains("Draft|2"), "{}", said(&page));
    page.press("r").expect("r");
    page.wait_for(WITHIN, |_| gh.times("ReadyPull") == 1)
        .unwrap_or_else(|why| panic!("one call: {why:?}: {}", said(&page)));
    assert_eq!(
        sent_variables(&gh, "ReadyPull", 0)["pull"],
        "PR_acme_api_233"
    );
    page.wait_for(WITHIN, |page| {
        page.says("Marked #233 ready for review")
            && said(page).contains("Draft|1")
            && said(page).contains("In review|4")
    })
    .unwrap_or_else(|why| panic!("it is in review: {why:?}: {}", said(&page)));
    // It is no draft now: the button is gone, and r does nothing.
    page.wait_for(WITHIN, |page| !pressable(page, "panel-ready"))
        .expect("Ready for review is gone");
    page.press("r").expect("r");
    page.advance(0.5).expect("a moment");
    assert_eq!(gh.times("ReadyPull"), 1);
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn x_closes_a_pull_request_with_no_reason_and_opens_it_again_where_it_was_closed() {
    let (gh, _session, mut page) = open_lists(WIDE);
    go_to(&mut page, "#227");
    open_panel(&mut page, "#227", "acme/api #227");
    page.wait_for(WITHIN, |page| page.says("Close pull request"))
        .unwrap_or_else(|why| panic!("the place: {why:?}: {}", said(&page)));
    page.press("x").expect("x");
    page.wait_for(WITHIN, |_| gh.times("ClosePull") == 1)
        .unwrap_or_else(|why| panic!("one closing: {why:?}: {}", said(&page)));
    assert!(page.menu().is_none(), "{}", said(&page));
    assert_eq!(
        sent_variables(&gh, "ClosePull", 0)["pull"],
        "PR_acme_api_227"
    );
    page.wait_for(WITHIN, |page| {
        page.says("Closed #227") && page.says("Reopen pull request")
    })
    .unwrap_or_else(|why| panic!("it is closed: {why:?}: {}", said(&page)));
    // A closed pull request has nothing to merge.
    assert!(!pressable(&page, "panel-merge"), "{}", said(&page));
    page.press("x").expect("x");
    page.wait_for(WITHIN, |_| gh.times("ReopenPull") == 1)
        .unwrap_or_else(|why| panic!("one reopening: {why:?}: {}", said(&page)));
    page.wait_for(WITHIN, |page| {
        page.says("Opened #227 again") && page.says("Close pull request")
    })
    .unwrap_or_else(|why| panic!("it is open: {why:?}: {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_takes_the_person_off_an_issue_and_puts_them_on_it_again_and_the_panel_stays_on_it() {
    let (gh, _session, mut page) = open_issue_224();
    assert!(page.says("Unassign me"), "{}", said(&page));
    assert!(said(&page).contains(ROW_224), "{}", said(&page));
    page.press("a").expect("a");
    page.wait_for(WITHIN, |_| gh.times("Unassign") == 1)
        .unwrap_or_else(|why| panic!("one call: {why:?}: {}", said(&page)));
    let sent = sent_variables(&gh, "Unassign", 0);
    assert_eq!(sent["subject"], "I_acme_api_224");
    assert_eq!(sent["person"], "U_kgDOada");
    // The issue leaves My issues and the panel stays on it, as it was: now it offers the other.
    page.wait_for(WITHIN, |page| {
        page.says("Assign yourself") && !said(page).contains(ROW_224)
    })
    .unwrap_or_else(|why| panic!("it left the list: {why:?}: {}", said(&page)));
    assert!(
        page.says("Rate limit headers are missing on 304"),
        "{}",
        said(&page)
    );
    // The one that undoes it: the issue is among the person's again.
    page.press("a").expect("a");
    page.wait_for(WITHIN, |_| gh.times("Assign") == 1)
        .unwrap_or_else(|why| panic!("the second call: {why:?}: {}", said(&page)));
    let sent = sent_variables(&gh, "Assign", 0);
    assert_eq!(sent["subject"], "I_acme_api_224");
    assert_eq!(sent["person"], "U_kgDOada");
    page.wait_for(WITHIN, |page| {
        page.says("Unassign me") && said(page).contains(ROW_224)
    })
    .unwrap_or_else(|why| panic!("it is back: {why:?}: {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn in_a_panel_as_narrow_as_it_goes_the_close_place_and_comment_and_the_merge_line_do_not_overlap() {
    // (A page 910 points wide gives the panel its least: 460.)
    let (_gh, _session, mut page) = open_lists((910.0, 720.0));
    open_panel(&mut page, "#231", "Blocked: 1 check failing");
    page.wait_for(WITHIN, |page| page.bounds("close-slot").is_some())
        .unwrap_or_else(|why| panic!("the place: {why:?}: {}", said(&page)));
    // (Words in the field: Comment can be pressed, and has its name.)
    page.press("shift+m").expect("shift and m");
    page.type_text("Looks right").expect("the words");
    page.wait_for(WITHIN, |page| pressable(page, "comment-send"))
        .unwrap_or_else(|why| panic!("Comment: {why:?}: {}", said(&page)));
    let scroll = page.bounds("panel-scroll").expect("the box that scrolls");
    let words = page.bounds("panel-merge-words").expect("the merge words");
    // (Where GitHub would not merge it the button is dim and has no name of its own: its place has.)
    let merge = page.bounds("panel-merge-end").expect("Merge pull request");
    let close = page.bounds("close-slot").expect("the close place");
    let send = page.bounds("comment-send").expect("Comment");
    let right = scroll.x + scroll.w;
    assert!(words.x + words.w <= merge.x + 0.5, "{words:?} {merge:?}");
    assert!(merge.x + merge.w <= right + 0.5, "{merge:?} {right}");
    assert!(close.x + close.w <= send.x + 0.5, "{close:?} {send:?}");
    assert!(send.x + send.w <= right + 0.5, "{send:?} {right}");
    // The close button is on Comment's line.
    assert!((close.y - send.y).abs() < 1.0, "{close:?} {send:?}");
    // An issue's, which has the most to say once there are words in the field (Close with comment and
    // its mark): it is as wide as its words, as GitHub's is, and grows to the left; Comment does not move.
    page.press("escape").expect("escape");
    page.press("4").expect("4");
    page.wait_for(WITHIN, |page| page.says("#224"))
        .expect("the issues are there");
    open_panel(&mut page, "#224", "Count 304s in the usage numbers");
    page.press("shift+m").expect("shift and m");
    page.wait_for(WITHIN, |page| {
        page.says("Close issue") && page.bounds("close-slot").is_some()
    })
    .unwrap_or_else(|why| panic!("Close issue: {why:?}: {}", said(&page)));
    let short = page.bounds("close-slot").expect("Close issue");
    page.type_text("Looks right").expect("the words");
    page.wait_for(WITHIN, |page| {
        page.says("Close with comment") && pressable(page, "comment-send")
    })
    .unwrap_or_else(|why| panic!("the place says so: {why:?}: {}", said(&page)));
    let issue = page.bounds("close-slot").expect("the close place");
    let at = page.bounds("comment-send").expect("Comment");
    assert!((at.x - send.x).abs() < 0.5, "{at:?} {send:?}");
    assert!(
        (issue.x + issue.w - (short.x + short.w)).abs() < 0.5,
        "{issue:?} {short:?}"
    );
    assert!(issue.w > short.w + 0.5, "{issue:?} {short:?}");
    assert!(issue.x >= scroll.x - 0.5, "{issue:?} {scroll:?}");
    assert!(issue.x + issue.w <= at.x + 0.5, "{issue:?} {at:?}");
    assert!(at.x + at.w <= right + 0.5, "{at:?} {right}");
}

// --- Work on and the agents at work -----------------------------------------------------------------

/// The page over a session that keeps what it hands to an agent in a folder of its own, and the panes it
/// asked bateri for.
struct Bench {
    panes: Arc<Panes>,
    session: Arc<Session>,
    page: Page,
    state: tempfile::TempDir,
}

fn bench(in_bateri: bool) -> Bench {
    let gh = Canned::new(Mode::Fine);
    let panes = Panes::new();
    let state = tempfile::tempdir().expect("a folder");
    let session = session_keeping(&gh, in_bateri, &panes, Some(state.path()));
    let page = open(&session, WIDE, None, "Needs you").expect("the page opens");
    Bench {
        panes,
        session,
        page,
        state,
    }
}

/// The page with the form of Work on open for the pull request `on` of the list `list` (its key).
fn work_form(bench: &mut Bench, list: &str, on: &str, ready: &str, form: &str) {
    if list != "1" {
        bench.page.press(list).expect("a list");
        bench
            .page
            .wait_for(WITHIN, |page| page.says(on))
            .unwrap_or_else(|why| panic!("the list: {why:?}: {}", said(&bench.page)));
    }
    // (The cursor goes down the lines to the one that says `on`.)
    for _ in 0..40 {
        if cursor(&bench.page).contains(on) {
            break;
        }
        bench.page.press("j").expect("j");
    }
    open_panel(&mut bench.page, on, ready);
    // (Work on is there once the panel has what the program told of it: on a slow machine a frame or two after
    // the panel says `ready`.)
    bench
        .page
        .wait_for(WITHIN, |page| pressable(page, "panel-work"))
        .unwrap_or_else(|why| panic!("Work on: {why:?}: {}", said(&bench.page)));
    bench.page.press("w").expect("w");
    bench
        .page
        .wait_for(WITHIN, |page| page.says(form))
        .unwrap_or_else(|why| panic!("the form: {why:?}: {}", said(&bench.page)));
    // (The program says what can be chosen: the form is whole when Start is there.)
    bench
        .page
        .wait_for(WITHIN, |page| page.says("Start "))
        .unwrap_or_else(|why| panic!("what can be chosen: {why:?}: {}", said(&bench.page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn w_opens_the_form_of_work_on_and_command_enter_hands_the_pull_request_to_bateri_once() {
    let mut bench = bench(true);
    work_form(
        &mut bench,
        "1",
        "#231",
        "Blocked: 1 check failing",
        "Work on acme/api #231",
    );
    for words in [
        "Claude",
        "Codex",
        "Cursor",
        "This folder",
        "New worktree",
        "Split right",
        "New tab",
        "Fix the failing checks",
        "Start Claude",
        "More, such as: push when the checks pass",
    ] {
        assert!(bench.page.says(words), "{words:?}: {}", said(&bench.page));
    }
    // Nothing is outside: no note under Start.
    assert!(!bench.page.says("first-time contributor"));
    assert!(
        pressable(&bench.page, "work-start"),
        "{}",
        said(&bench.page)
    );
    // Nothing runs until it is pressed.
    assert!(bench.panes.lines().is_empty());
    bench.page.press("mod+enter").expect("command and enter");
    bench
        .page
        .wait_for(WITHIN, |_| !bench.panes.lines().is_empty())
        .unwrap_or_else(|why| panic!("bateri is asked: {why:?}: {}", said(&bench.page)));
    // The form and the panel are put away, and the agent is on its line.
    bench
        .page
        .wait_for(WITHIN, |page| {
            !page.says("Work on acme/api #231") && page.says("Go to Claude")
        })
        .unwrap_or_else(|why| panic!("the agent's mark: {why:?}: {}", said(&bench.page)));
    bench.page.advance(0.5).expect("a moment");
    let lines = bench.panes.lines();
    assert_eq!(lines.len(), 1, "{lines:?}");
    let args = bench.panes.runs.lock().unwrap().clone()[0].1.clone();
    assert_eq!(args[0], "tab", "a new tab is the first form's");
    assert!(args.iter().any(|word| word == "acme/api#231"), "{args:?}");
    let at = args
        .iter()
        .position(|word| word == "--")
        .expect("the program");
    assert_eq!(args[at + 1], "claude");
    // The prompt is the pen's own sentences: the file's place, the task, the branch. Nothing of what
    // others wrote in the pull request is in it, and nothing lets the agent past its questions.
    let prompt = args.last().expect("a prompt");
    for words in [
        "acme/api#231",
        "context.md",
        "fix the checks of this pull request that fail",
        "gh pr checkout 231 -R acme/api",
    ] {
        assert!(prompt.contains(words), "{words:?}: {prompt}");
    }
    assert!(!lines[0].contains("dangerously"), "{}", lines[0]);
    assert!(!lines[0].contains("--yolo") && !lines[0].contains("bypass"));
    // The file is where the prompt says, private, with the failing check's lines and the conversations.
    let file = prompt
        .split_whitespace()
        .find(|word| word.ends_with("context.md,") || word.ends_with("context.md."))
        .expect("the file in the prompt")
        .trim_end_matches([',', '.']);
    let text = std::fs::read_to_string(file).expect("the file");
    assert!(text.contains("## Checks that failed"), "{text}");
    assert!(
        text.contains("## Conversations that are not resolved"),
        "{text}"
    );
    assert!(text.contains("src/api/limits.rs:42"), "{text}");
    assert!(bench.state.path().exists());
    // What was chosen is kept for the next form.
    let kept = std::fs::read_to_string(bench.state.path().join("prefs.json")).expect("prefs");
    assert!(kept.contains("\"agent\": \"claude\""), "{kept}");
    drop(bench.session);
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_menu_of_tasks_has_every_task_and_the_ones_that_do_not_apply_say_why() {
    let mut bench = bench(true);
    // #96 is one of the person's own with conflicts and passing checks.
    work_form(&mut bench, "1", "#96", "Conflicts", "Work on acme/web #96");
    assert!(
        bench.page.says("Resolve the conflicts"),
        "{}",
        said(&bench.page)
    );
    bench.page.click("work-task").expect("the task is pressed");
    bench
        .page
        .wait_for(WITHIN, |page| page.says("No check failed"))
        .unwrap_or_else(|why| panic!("the menu: {why:?}: {}", said(&bench.page)));
    for words in [
        "Fix the failing checks",
        "No check failed",
        "Address the review comments",
        "No changes requested",
        "Review it",
        "Continue the work",
    ] {
        assert!(bench.page.says(words), "{words:?}: {}", said(&bench.page));
    }
    // A task that does not apply is not taken; Enter on the one that does is.
    bench.page.press("down").expect("down");
    bench.page.press("enter").expect("enter");
    bench.page.advance(0.3).expect("a moment");
    bench.page.press("down").expect("down");
    bench.page.press("down").expect("down");
    bench.page.press("down").expect("down");
    bench.page.press("enter").expect("enter");
    bench
        .page
        .wait_for(WITHIN, |page| {
            !page.says("No check failed") && page.says("Continue the work")
        })
        .unwrap_or_else(|why| panic!("the task is chosen: {why:?}: {}", said(&bench.page)));
    bench.page.press("mod+enter").expect("command and enter");
    bench
        .page
        .wait_for(WITHIN, |_| !bench.panes.lines().is_empty())
        .expect("bateri is asked");
    let args = bench.panes.runs.lock().unwrap().clone()[0].1.clone();
    let prompt = args.last().expect("a prompt");
    assert!(
        prompt.contains("continue the work on this pull request"),
        "{prompt}"
    );
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_pull_request_of_another_repository_leaves_this_folder_dim_and_the_prompt_says_where_to_find_it()
 {
    let mut bench = bench(true);
    work_form(&mut bench, "1", "#96", "Conflicts", "Work on acme/web #96");
    // (The folder the pen is in is acme/api's.) Choosing it is not possible, and the start says new worktree.
    assert!(
        !pressable(&bench.page, "work-folder:here"),
        "{}",
        said(&bench.page)
    );
    assert!(pressable(&bench.page, "work-folder:worktree"));
    bench.page.press("mod+enter").expect("command and enter");
    bench
        .page
        .wait_for(WITHIN, |_| !bench.panes.lines().is_empty())
        .expect("bateri is asked");
    let args = bench.panes.runs.lock().unwrap().clone()[0].1.clone();
    let prompt = args.last().expect("a prompt");
    assert!(prompt.contains("gh repo clone acme/web"), "{prompt}");
    assert!(prompt.contains("beside this folder"), "{prompt}");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_pull_request_by_someone_outside_says_so_under_start() {
    let mut bench = bench(true);
    work_form(
        &mut bench,
        "2",
        "#236",
        "acme/api #236",
        "Work on acme/api #236",
    );
    assert!(
        bench
            .page
            .says("Written by someone outside acme (first-time contributor)"),
        "{}",
        said(&bench.page)
    );
    // It is another's: reviewing is the task the form begins with, and the prompt says nothing is sent.
    assert!(bench.page.says("Review it"), "{}", said(&bench.page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn an_issue_is_worked_on_without_a_task_and_the_prompt_asks_for_a_branch_of_its_own() {
    let mut bench = bench(true);
    work_form(
        &mut bench,
        "4",
        "#224",
        "opened it on",
        "Work on acme/api #224",
    );
    assert!(!bench.page.says("Task"), "{}", said(&bench.page));
    bench.page.press("mod+enter").expect("command and enter");
    bench
        .page
        .wait_for(WITHIN, |_| !bench.panes.lines().is_empty())
        .expect("bateri is asked");
    let args = bench.panes.runs.lock().unwrap().clone()[0].1.clone();
    let prompt = args.last().expect("a prompt");
    assert!(prompt.contains("GitHub issue acme/api#224"), "{prompt}");
    assert!(prompt.contains("gh pr create"), "{prompt}");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_words_of_the_person_end_the_prompt_and_stay_with_the_pull_request_until_it_is_started() {
    let mut bench = bench(true);
    work_form(
        &mut bench,
        "1",
        "#231",
        "Blocked: 1 check failing",
        "Work on acme/api #231",
    );
    // Tab goes through the three choices and the task to the words.
    let editor = compose_editor("work:acme/api#231");
    for _ in 0..5 {
        bench.page.press("tab").expect("tab");
        if typing_in(&bench.page, &editor) {
            break;
        }
    }
    assert!(typing_in(&bench.page, &editor), "{}", said(&bench.page));
    bench
        .page
        .type_text("push when the checks pass")
        .expect("the words");
    // Esc takes the keyboard from the words, and Esc again puts the form away; the words are kept.
    bench.page.press("escape").expect("escape");
    bench.page.press("escape").expect("escape");
    bench
        .page
        .wait_for(WITHIN, |page| !page.says("Work on acme/api #231"))
        .unwrap_or_else(|why| panic!("the form goes: {why:?}: {}", said(&bench.page)));
    bench.page.press("w").expect("w");
    bench
        .page
        .wait_for(WITHIN, |page| page.says("Start Claude"))
        .expect("the form again");
    bench
        .page
        .wait_for(WITHIN, |page| {
            page.editor_text(&compose_editor("work:acme/api#231"))
                .is_some_and(|text| text.contains("push when"))
        })
        .unwrap_or_else(|why| panic!("the words came back: {why:?}: {}", said(&bench.page)));
    bench.page.press("mod+enter").expect("command and enter");
    bench
        .page
        .wait_for(WITHIN, |_| !bench.panes.lines().is_empty())
        .expect("bateri is asked");
    let args = bench.panes.runs.lock().unwrap().clone()[0].1.clone();
    let prompt = args.last().expect("a prompt");
    assert!(prompt.ends_with("push when the checks pass"), "{prompt}");
    assert!(
        prompt.contains("The person who started you on this adds:"),
        "{prompt}"
    );
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn where_bateri_says_no_the_form_stays_and_says_why_and_outside_bateri_start_is_dim() {
    let mut bench = bench(true);
    bench.panes.refuse();
    work_form(
        &mut bench,
        "1",
        "#231",
        "Blocked: 1 check failing",
        "Work on acme/api #231",
    );
    bench.page.press("mod+enter").expect("command and enter");
    bench
        .page
        .wait_for(WITHIN, |page| page.says("the bateri app is not"))
        .unwrap_or_else(|why| panic!("it says why: {why:?}: {}", said(&bench.page)));
    assert!(bench.page.says("Work on acme/api #231"));
    // Not in a pane of bateri: the form says why Start is not there.
    let mut outside = self::bench(false);
    outside.page.press("enter").expect("enter");
    outside
        .page
        .wait_for(WITHIN, |page| page.says("Blocked"))
        .expect("the pull request");
    outside.page.press("w").expect("w");
    outside
        .page
        .wait_for(WITHIN, |page| page.says("is not in a bateri pane"))
        .unwrap_or_else(|why| panic!("it says why: {why:?}: {}", said(&outside.page)));
    assert!(!pressable(&outside.page, "work-start"));
}

const AGENTS: &str = r#"{"windows":null,"terminals":[
{"id":"p41","state":"running","program":"claude","label":"acme/api#231","output_at":NOW},
{"id":"p42","state":"running","program":"codex","label":"acme/web#96","output_at":1000},
{"id":"p43","state":"running","program":"zsh","label":"acme/api#226"},
{"id":"p44","state":"running","program":"claude","label":"a title that is not a reference"}]}"#;

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn an_agent_at_work_has_its_mark_on_its_line_and_shift_w_goes_to_its_pane() {
    let mut bench = bench(true);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("a time")
        .as_secs();
    bench.panes.show(&AGENTS.replace("NOW", &now.to_string()));
    bench
        .page
        .wait_for(WITHIN, |page| {
            !said_of(page, "Go to Claude, at work").is_empty()
        })
        .unwrap_or_else(|why| panic!("the mark: {why:?}: {}", said(&bench.page)));
    // The one that has not written for a while has stopped (its dot is a warning); a pane that runs a
    // shell, and one named otherwise, are no agents.
    let words = said(&bench.page);
    assert!(
        !said_of(&bench.page, "Go to Codex, Codex has stopped").is_empty(),
        "{words}"
    );
    assert!(!words.contains("Go to Zsh"), "{words}");
    assert_eq!(words.matches("Go to ").count(), 2, "{words}");
    // The cursor is on #231, which has one: its key is on the line of keys, and it goes to the pane.
    cursor_on(&mut bench.page, "#231");
    bench
        .page
        .wait_for(WITHIN, |page| page.says("go to Claude"))
        .unwrap_or_else(|why| panic!("the hint: {why:?}: {}", said(&bench.page)));
    bench.page.press("shift+w").expect("shift w");
    bench
        .page
        .wait_for(WITHIN, |_| {
            bench
                .panes
                .lines()
                .iter()
                .any(|line| line == "bateri focus pane p41")
        })
        .unwrap_or_else(|why| {
            panic!(
                "bateri goes to the pane: {why:?}: {:?}",
                bench.panes.lines()
            )
        });
    // The mark is pressed as well.
    bench
        .page
        .click("agent:acme/web#96")
        .expect("the mark of #96");
    bench
        .page
        .wait_for(WITHIN, |_| {
            bench
                .panes
                .lines()
                .iter()
                .any(|line| line == "bateri focus pane p42")
        })
        .unwrap_or_else(|why| {
            panic!(
                "bateri goes to its pane: {why:?}: {:?}",
                bench.panes.lines()
            )
        });
    // Where the agent's pane is gone, so is its mark.
    bench.panes.show(r#"{"windows":null,"terminals":[]}"#);
    bench
        .page
        .wait_for(WITHIN, |page| !page.says("Go to Claude"))
        .unwrap_or_else(|why| panic!("the mark goes: {why:?}: {}", said(&bench.page)));
}

// --- What the finger and the ear are given, and what is asked while the page waits (feel.lua) ---------------

/// A session whose checks are asked for every `checks` and notifications every `inbox`.
pub(crate) fn session_watching(
    gh: &Arc<Canned>,
    panes: &Arc<Panes>,
    checks: Duration,
    inbox: Duration,
) -> Arc<Session> {
    let setup = Setup {
        path: vec![stand_in_bin()],
        in_bateri: true,
        folder: Some(Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()),
    };
    Arc::new(
        Session::new(
            Arc::clone(gh) as Arc<dyn Gh>,
            Paths { state: None },
            setup,
            Arc::clone(panes) as Arc<dyn Runner>,
            Duration::from_secs(3600),
        )
        .with_agent_poll(Duration::from_millis(100))
        .with_checks_poll(checks)
        .with_inbox_poll(inbox),
    )
}

/// The sounds the page asked for, by the kit's names, in order.
fn heard(page: &Page) -> Vec<String> {
    page.sounds()
        .iter()
        .filter_map(|ask| match ask {
            pencere_view::sound::Ask::Play(play) => match &play.source {
                pencere_view::sound::Source::Kit(name) => Some(name.clone()),
                pencere_view::sound::Source::File(_) => None,
            },
            pencere_view::sound::Ask::Stop => None,
        })
        .collect()
}

/// The middle of the element named `name`, the host's points.
fn middle_of(page: &Page, name: &str) -> pencere_view::Point {
    let at = page
        .bounds(name)
        .unwrap_or_else(|| panic!("{name}: {}", said(page)));
    pencere_view::Point {
        x: at.x + at.w / 2.0,
        y: at.y + at.h / 2.0,
    }
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_pointer_ticks_once_for_each_line_it_comes_onto_and_never_for_the_wheel_or_the_keys() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    let before = page.haptics().len();
    // Onto a line: one tick, and the pointer is the hand.
    page.move_to(middle_of(&page, "row:r:acme/api#231"))
        .expect("a move");
    assert_eq!(page.haptics().len(), before + 1);
    assert_eq!(page.cursor(), Some(pencere_view::Cursor::Pointer));
    // Along the same line: no more.
    let line = page.bounds("row:r:acme/api#231").expect("the line");
    page.move_to(pencere_view::Point {
        x: line.x + line.w - 60.0,
        y: line.y + line.h / 2.0,
    })
    .expect("a move");
    page.advance(0.1).expect("a moment");
    assert_eq!(page.haptics().len(), before + 1, "{}", said(&page));
    // Onto another line: one more, and the hand stays.
    page.move_to(middle_of(&page, "row:r:acme/web#96"))
        .expect("a move");
    assert_eq!(page.haptics().len(), before + 2);
    // A group's head, by its arrow or its name, is one line too.
    page.move_to(middle_of(&page, "row:g:mine:ready"))
        .expect("a move");
    assert_eq!(page.haptics().len(), before + 3, "{}", said(&page));
    let head = page.bounds("row:g:mine:ready").expect("the head");
    page.move_to(pencere_view::Point {
        x: head.x + 20.0,
        y: head.y + head.h - 10.0,
    })
    .expect("a move");
    assert_eq!(page.haptics().len(), before + 3, "{}", said(&page));
    // Off the lines and back onto one: coming onto a line ticks.
    page.move_to(middle_of(&page, "filter-box"))
        .expect("a move");
    assert_eq!(page.haptics().len(), before + 3);
    let still = middle_of(&page, "row:r:acme/web#96");
    page.move_to(still).expect("a move");
    assert_eq!(page.haptics().len(), before + 4);
    // The wheel under a pointer that stays, and the keys that move the cursor: no finger moved.
    page.wheel_at(still, 0.0, 120.0).expect("the wheel");
    page.advance(0.3).expect("a moment");
    for _ in 0..3 {
        page.press("j").expect("j");
    }
    page.press("k").expect("k");
    page.advance(0.3).expect("a moment");
    assert_eq!(page.haptics().len(), before + 4);
    assert!(page.sounds().is_empty(), "{:?}", heard(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_edge_knocks_once_as_a_drag_takes_it_into_an_end_and_never_for_its_keys() {
    let size = (1900.0, 800.0);
    let (_gh, _session, mut page) = open_lists(size);
    open_panel(&mut page, "#231", "Blocked: 1 check failing");
    let before = page.haptics().len();
    // Dragged a little, between its ends: nothing.
    let handle = middle_of(&page, "side-edge/handle");
    page.drag_between(
        handle,
        pencere_view::Point {
            x: handle.x - 60.0,
            y: handle.y,
        },
    )
    .expect("the edge is dragged");
    page.advance(0.3).expect("a moment");
    assert_eq!(page.haptics().len(), before, "{}", said(&page));
    // As far as it goes, and on past it: one knock.
    let handle = middle_of(&page, "side-edge/handle");
    page.drag_between(
        handle,
        pencere_view::Point {
            x: 100.0,
            y: handle.y,
        },
    )
    .expect("the edge is dragged");
    page.advance(0.3).expect("a moment");
    assert_eq!(page.haptics().len(), before + 1);
    // Its keys step it away from the end and back: no finger, nothing.
    page.press("mod+shift+right").expect("the key");
    page.press("mod+shift+left").expect("the key");
    page.advance(0.3).expect("a moment");
    assert_eq!(page.haptics().len(), before + 1);
    // Into the other end: one more.
    let handle = middle_of(&page, "side-edge/handle");
    page.drag_between(
        handle,
        pencere_view::Point {
            x: size.0 - 20.0,
            y: handle.y,
        },
    )
    .expect("the edge is dragged");
    page.advance(0.3).expect("a moment");
    assert_eq!(page.haptics().len(), before + 2);
    assert!(page.sounds().is_empty(), "{:?}", heard(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_write_github_does_not_take_is_heard_once_and_one_it_takes_is_not() {
    let (gh, _session, mut page) = open_235();
    gh.set_writes(Writes::Refused);
    page.press("v").expect("v");
    page.wait_for(WITHIN, |page| page.says("Review acme/api #235"))
        .expect("the form");
    page.press("right").expect("right");
    page.press("mod+enter").expect("command and enter");
    page.wait_for(WITHIN, |page| {
        page.says("Can not approve your own pull request")
    })
    .unwrap_or_else(|why| panic!("it says why: {why:?}: {}", said(&page)));
    page.advance(0.3).expect("a moment");
    assert_eq!(heard(&page), ["error"]);
    // Taken: the toast says so, and nothing is heard.
    gh.set_writes(Writes::Made);
    page.press("mod+enter").expect("command and enter");
    page.wait_for(WITHIN, |page| page.says("Approved"))
        .unwrap_or_else(|why| panic!("sent: {why:?}: {}", said(&page)));
    page.advance(0.5).expect("a moment");
    assert_eq!(heard(&page), ["error"]);
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn checks_that_end_are_said_and_heard_once_and_the_rows_change_without_the_lists_asked_again() {
    let gh = Canned::new(Mode::Fine);
    let session = session_watching(
        &gh,
        &Panes::new(),
        Duration::from_secs(1),
        Duration::from_secs(3600),
    );
    let mut page = open(&session, WIDE, None, "Needs you").expect("the page opens");
    assert!(heard(&page).is_empty());
    assert_eq!(gh.times("MyOpen"), 0);
    let lists = gh.times("MyPulls");
    gh.finish_checks();
    // Both #88 and #233 end: each is said, and one sound is for the two.
    page.wait_for(WITHIN, |page| {
        page.says("Checks passed · acme/web #88") && page.says("Checks passed · acme/api #233")
    })
    .unwrap_or_else(|why| panic!("said: {why:?}: {}", said(&page)));
    page.advance(0.3).expect("a moment");
    assert_eq!(heard(&page), ["success"]);
    assert!(
        said_of(&page, "#88").contains("checks passed"),
        "{}",
        said(&page)
    );
    // Only the person's open pull requests were asked for, once.
    assert_eq!(gh.times("MyPulls"), lists);
    assert!(gh.times("MyOpen") >= 1);
    // Nothing runs now: they are not asked for again, and nothing more is heard.
    let asked = gh.times("MyOpen");
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(gh.times("MyOpen"), asked);
    page.advance(0.5).expect("a moment");
    assert_eq!(heard(&page), ["success"]);
    assert!(page.haptics().is_empty(), "{}", page.haptics().len());
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_check_that_fails_is_heard_as_a_warning_and_says_how_many() {
    let gh = Canned::new(Mode::Fine);
    gh.fail_checks();
    let session = session_watching(
        &gh,
        &Panes::new(),
        Duration::from_secs(1),
        Duration::from_secs(3600),
    );
    let mut page = open(&session, WIDE, None, "Needs you").expect("the page opens");
    gh.finish_checks();
    page.wait_for(WITHIN, |page| page.says("1 check failed · acme/web #88"))
        .unwrap_or_else(|why| panic!("said: {why:?}: {}", said(&page)));
    page.advance(0.3).expect("a moment");
    // (#233 passed in the same asking: one sound for both, and a failure is the one that is heard.)
    assert!(
        page.says("Checks passed · acme/api #233"),
        "{}",
        said(&page)
    );
    assert_eq!(heard(&page), ["warning"]);
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn checks_that_had_ended_before_the_page_was_there_are_not_news() {
    let gh = Canned::new(Mode::Fine);
    let session = session_watching(
        &gh,
        &Panes::new(),
        Duration::from_secs(1),
        Duration::from_secs(3600),
    );
    // (The lists are asked for once with the checks running, and the page opens; they end, and a second
    // page that opens after is told only of what is ended.)
    let first = open(&session, WIDE, None, "Needs you").expect("the page opens");
    gh.finish_checks();
    let deadline = std::time::Instant::now() + WITHIN;
    while gh.times("MyOpen") == 0 && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    drop(first);
    let mut page = open(&session, WIDE, None, "Needs you").expect("the page opens again");
    page.advance(1.5).expect("a moment");
    assert!(heard(&page).is_empty(), "{:?}", heard(&page));
    assert!(
        !page.says("checks passed") || said_of(&page, "#88").contains("checks passed"),
        "{}",
        said(&page)
    );
    assert!(!said(&page).contains("Checks passed"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_notifications_are_asked_again_every_minute_and_not_while_github_says_wait() {
    let gh = Canned::new(Mode::Fine);
    let session = session_watching(
        &gh,
        &Panes::new(),
        Duration::from_secs(3600),
        Duration::from_millis(700),
    );
    let _page = open(&session, WIDE, None, "Needs you").expect("the page opens");
    let notes = |gh: &Canned| {
        gh.runs()
            .iter()
            .filter(|run| run.contains("notifications"))
            .count()
    };
    // (Asked at the start and twice more, a period apart; on a loaded machine the watch's steps of a tenth of a
    // second run long, so the third is waited for, not timed.)
    let deadline = std::time::Instant::now() + WITHIN;
    while notes(&gh) < 3 && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(notes(&gh) >= 3, "{:?}", gh.runs());
    // GitHub asks to wait: the lists are asked once more and none after.
    gh.set_mode(Mode::RateLimited);
    session.refresh();
    let deadline = std::time::Instant::now() + WITHIN;
    while !session.is_paused() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(session.is_paused());
    std::thread::sleep(Duration::from_millis(300));
    let then = notes(&gh);
    std::thread::sleep(Duration::from_millis(2000));
    assert_eq!(notes(&gh), then, "{:?}", gh.runs());
}

/// What `ls --json` says of the one agent at work on #231, which wrote `ago` seconds ago.
fn ls_of_p41(ago: u64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("a time")
        .as_secs();
    format!(
        r#"{{"windows":null,"terminals":[{{"id":"p41","state":"running","program":"claude","label":"acme/api#231","output_at":{}}}]}}"#,
        now - ago
    )
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn an_agent_that_stops_is_heard_once_and_again_only_a_while_later() {
    let mut bench = bench(true);
    bench.panes.show(&ls_of_p41(0));
    let stopped = |page: &Page| page.bounds("agent-idle:acme/api#231").is_some();
    bench
        .page
        .wait_for(WITHIN, |page| {
            !said_of(page, "Go to Claude, at work").is_empty()
        })
        .unwrap_or_else(|why| panic!("the mark: {why:?}: {}", said(&bench.page)));
    assert!(heard(&bench.page).is_empty());
    // It stops: it is heard.
    bench.panes.show(&ls_of_p41(60));
    bench
        .page
        .wait_for(WITHIN, stopped)
        .unwrap_or_else(|why| panic!("stopped: {why:?}: {}", said(&bench.page)));
    bench.page.advance(0.3).expect("a moment");
    assert_eq!(heard(&bench.page), ["notify"]);
    // It writes and stops again at once (its prompt drawn again): not again.
    bench.panes.show(&ls_of_p41(0));
    bench
        .page
        .wait_for(WITHIN, |page| !stopped(page))
        .unwrap_or_else(|why| panic!("at work: {why:?}: {}", said(&bench.page)));
    bench.panes.show(&ls_of_p41(60));
    bench
        .page
        .wait_for(WITHIN, stopped)
        .unwrap_or_else(|why| panic!("stopped again: {why:?}: {}", said(&bench.page)));
    bench.page.advance(0.3).expect("a moment");
    assert_eq!(heard(&bench.page), ["notify"]);
    // A while later it works and stops: heard again.
    bench.page.advance(31.0).expect("a while");
    bench.panes.show(&ls_of_p41(0));
    bench
        .page
        .wait_for(WITHIN, |page| !stopped(page))
        .unwrap_or_else(|why| panic!("at work: {why:?}: {}", said(&bench.page)));
    bench.panes.show(&ls_of_p41(60));
    bench
        .page
        .wait_for(WITHIN, stopped)
        .unwrap_or_else(|why| panic!("stopped: {why:?}: {}", said(&bench.page)));
    bench.page.advance(0.3).expect("a moment");
    assert_eq!(heard(&bench.page), ["notify", "notify"]);
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn an_agent_found_stopped_when_the_page_begins_is_not_heard() {
    let panes = Panes::new();
    panes.show(&ls_of_p41(60));
    let gh = Canned::new(Mode::Fine);
    let session = session_keeping(&gh, true, &panes, None);
    let mut page = open(&session, WIDE, None, "Needs you").expect("the page opens");
    page.wait_for(WITHIN, |page| {
        page.bounds("agent-idle:acme/api#231").is_some()
    })
    .unwrap_or_else(|why| panic!("the mark: {why:?}: {}", said(&page)));
    page.advance(0.5).expect("a moment");
    assert!(heard(&page).is_empty(), "{:?}", heard(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_line_runs_along_the_top_while_the_lists_are_asked_again_and_leaves_with_the_answer() {
    let (gh, _session, mut page) = open_lists(WIDE);
    assert!(page.bounds("refreshing").is_none(), "{}", said(&page));
    let line_at = page.bounds("row:r:acme/api#231");
    gh.hold(true);
    page.press("cmd+r").expect("refresh");
    page.wait_for(WITHIN, |page| page.bounds("refreshing").is_some())
        .unwrap_or_else(|why| panic!("the line: {why:?}: {}", said(&page)));
    // It is out of the flow: the head and the first line are where they were.
    assert_eq!(page.bounds("row:r:acme/api#231"), line_at);
    gh.hold(false);
    page.wait_for(WITHIN, |page| page.bounds("refreshing").is_none())
        .unwrap_or_else(|why| panic!("the line leaves: {why:?}: {}", said(&page)));
}

// --- A new issue ------------------------------------------------------------------------------------------

/// The page on My issues with the form of a new issue open and what the repository says come.
fn open_new_form() -> (Arc<Canned>, Arc<Session>, Page) {
    let (gh, session, mut page) = open_lists(WIDE);
    page.press("4").expect("4");
    page.wait_for(WITHIN, |page| page.says("#224"))
        .expect("the issues are there");
    page.press("c").expect("c");
    page.wait_for(WITHIN, |page| {
        page.bounds("new-form").is_some() && page.says("Template")
    })
    .unwrap_or_else(|why| panic!("the form: {why:?}: {}", said(&page)));
    (gh, session, page)
}

/// The name of the field of the title of a new issue.
const TITLE: &str = "new-title/field";

/// Whether the form of a new issue is on the page.
fn form_is_open(page: &Page) -> bool {
    page.bounds("new-form").is_some()
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn c_opens_the_form_with_the_folders_repository_and_create_makes_the_issue_once_and_opens_it() {
    let (gh, _session, mut page) = open_new_form();
    // The repository is the folder's; its templates are there; no title yet, so no Create.
    for words in [
        "Repository",
        "acme/api",
        "Template",
        "Blank issue",
        "Title",
        "Assign yourself",
    ] {
        assert!(page.says(words), "{words:?}: {}", said(&page));
    }
    assert!(!pressable(&page, "new-create"), "{}", said(&page));
    assert_eq!(gh.times("NewIssue"), 1);
    assert_eq!(gh.times("NewIssueCan"), 1);
    // The keyboard is in the title: the words go to it, and Tab goes on to the description.
    page.type_text("Send Retry-After on 503")
        .expect("the title");
    page.wait_for(WITHIN, |page| pressable(page, "new-create"))
        .unwrap_or_else(|why| panic!("Create is there: {why:?}: {}", said(&page)));
    page.press("tab").expect("tab");
    page.type_text("A deploy's 503 has no header.")
        .expect("the words");
    page.press("mod+enter").expect("command and enter");
    page.wait_for(WITHIN, |_| gh.times("CreateIssue") == 1)
        .unwrap_or_else(|why| panic!("one creating: {why:?}: {}", said(&page)));
    let sent = sent_variables(&gh, "CreateIssue", 0);
    assert_eq!(sent["repo"], "R_kgDOapi");
    assert_eq!(sent["title"], "Send Retry-After on 503");
    assert_eq!(sent["body"], "A deploy's 503 has no header.");
    // The issue is the person's (the box was on): the person's own id, and no template.
    assert_eq!(sent["assignees"], serde_json::json!(["U_kgDOada"]));
    assert!(sent["template"].is_null(), "{sent}");
    assert!(sent.get("parent").is_none(), "{sent}");
    // The issue is open beside the list, the form is gone, and the issue is in My issues.
    page.wait_for(WITHIN, |page| {
        !form_is_open(page) && page.says("acme/api #301")
    })
    .unwrap_or_else(|why| panic!("the issue is open: {why:?}: {}", said(&page)));
    page.wait_for(WITHIN, |page| {
        said(page).contains("api|#301|Send Retry-After on 503")
    })
    .unwrap_or_else(|why| panic!("it is in My issues: {why:?}: {}", said(&page)));
    page.advance(0.6).expect("a moment");
    assert_eq!(gh.times("CreateIssue"), 1);
    // What the program told is kept for the next form, and the draft is gone.
    page.press("escape").expect("escape");
    page.press("c").expect("c");
    page.wait_for(WITHIN, form_is_open).expect("the form again");
    page.wait_for(WITHIN, |page| page.says("Template"))
        .expect("what the repository says");
    assert!(!pressable(&page, "new-create"), "no title: {}", said(&page));
    assert_eq!(gh.times("CreateIssue"), 1);
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn esc_puts_the_form_away_with_its_draft_and_c_brings_it_back_as_it_was() {
    let (gh, _session, mut page) = open_new_form();
    page.type_text("Draft of a title").expect("the title");
    page.press("tab").expect("tab");
    page.type_text("Words of the draft").expect("the words");
    // Esc: the form goes, and the list has the keys again.
    page.press("escape").expect("escape");
    page.wait_for(WITHIN, |page| !form_is_open(page))
        .unwrap_or_else(|why| panic!("the form is gone: {why:?}: {}", said(&page)));
    assert!(!page.says("Draft of a title"), "{}", said(&page));
    assert_eq!(gh.times("CreateIssue"), 0);
    page.press("c").expect("c");
    page.wait_for(WITHIN, |page| {
        form_is_open(page) && page.field(TITLE) == Some("Draft of a title")
    })
    .unwrap_or_else(|why| panic!("the draft is back: {why:?}: {}", said(&page)));
    page.wait_for(WITHIN, |page| {
        page.editor_text("compose-new-0").as_deref() == Some("Words of the draft")
    })
    .unwrap_or_else(|why| panic!("the words are back: {why:?}: {}", said(&page)));
    // The button of the head and its key are the same: the key is not written twice.
    assert!(!pressable(&page, "new-issue"), "dim while the form is open");
    assert_eq!(gh.times("CreateIssue"), 0);
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_template_fills_the_title_and_the_words_and_is_sent_by_its_name_and_the_box_can_be_left_off() {
    let (gh, _session, mut page) = open_new_form();
    page.click("new-template").expect("the template is pressed");
    page.wait_for(WITHIN, |page| page.says("Feature request"))
        .unwrap_or_else(|why| panic!("the menu: {why:?}: {}", said(&page)));
    assert!(page.says("Something does not work"), "{}", said(&page));
    page.press("down").expect("down");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| {
        page.field(TITLE) == Some("[Bug]: ") && page.says("What should happen")
    })
    .unwrap_or_else(|why| panic!("the template is in: {why:?}: {}", said(&page)));
    // A title of the person's after the template's, the box off, and the issue is made.
    page.press("tab").expect("tab");
    page.type_text("503 has no Retry-After").expect("the title");
    page.wait_for(WITHIN, |page| {
        page.field(TITLE)
            .is_some_and(|title| title.contains("Retry-After"))
    })
    .unwrap_or_else(|why| panic!("the title: {why:?}: {:?}", page.field(TITLE)));
    page.click("new-assign").expect("the box");
    page.wait_for(WITHIN, |page| pressable(page, "new-create"))
        .expect("Create is there");
    page.click("new-create").expect("Create");
    page.wait_for(WITHIN, |_| gh.times("CreateIssue") == 1)
        .unwrap_or_else(|why| panic!("one creating: {why:?}: {}", said(&page)));
    let sent = sent_variables(&gh, "CreateIssue", 0);
    assert_eq!(sent["template"], "Bug report");
    assert_eq!(sent["assignees"], serde_json::json!([]));
    assert!(
        sent["title"]
            .as_str()
            .is_some_and(|title| title.starts_with("[Bug]:") && title.ends_with("Retry-After")),
        "{sent}"
    );
    assert!(
        sent["body"]
            .as_str()
            .is_some_and(|body| body.contains("### What should happen")),
        "{sent}"
    );
    // Not the person's: it is not in My issues (the issue is open beside it).
    page.wait_for(WITHIN, |page| {
        !form_is_open(page) && page.says("acme/api #301")
    })
    .expect("the issue is open");
    page.advance(0.6).expect("a moment");
    assert!(!said(&page).contains("api|#301|"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_repository_is_chosen_from_the_menu_or_typed_and_what_it_says_of_itself_is_asked_for_each() {
    let (gh, _session, mut page) = open_new_form();
    page.click("new-repo").expect("the repository is pressed");
    // The ones the list shows, with the folder's first.
    page.wait_for(WITHIN, |page| {
        page.says("this folder") && page.says("acme/web")
    })
    .unwrap_or_else(|why| panic!("the menu: {why:?}: {}", said(&page)));
    page.type_text("acme/web").expect("the words");
    page.press("enter").expect("enter");
    // acme/web has no template (and does not say whether the person may: the form goes on).
    page.wait_for(WITHIN, |_| gh.times("NewIssue") == 2)
        .unwrap_or_else(|why| panic!("asked again: {why:?}: {}", said(&page)));
    page.wait_for(WITHIN, |page| {
        !page.says("Template") && page.says("acme/web")
    })
    .unwrap_or_else(|why| panic!("no template: {why:?}: {}", said(&page)));
    page.type_text("x").ok();
    page.press("tab").expect("tab");
    page.press("tab").expect("tab");
    // A name that is typed and is not among them is offered, and a repository that is not there says so.
    // (The button is a command of the palette as well.)
    page.press("cmd+k").expect("the palette");
    page.wait_for(WITHIN, |page| page.says("Do it"))
        .unwrap_or_else(|why| panic!("the palette: {why:?}: {}", said(&page)));
    page.type_text("repository of the issue")
        .expect("the words");
    page.wait_for(WITHIN, |page| {
        page.says("Go to the repository of the issue")
    })
    .unwrap_or_else(|why| panic!("its row: {why:?}: {}", said(&page)));
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| !page.says("Do it"))
        .unwrap_or_else(|why| panic!("the palette is gone: {why:?}: {}", said(&page)));
    // The keyboard is on the button, and Enter opens its menu.
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("acme/docs"))
        .unwrap_or_else(|why| panic!("the menu: {why:?}: {}", said(&page)));
    page.type_text("acme/nowhere").expect("the words");
    page.wait_for(WITHIN, |page| page.says("use this one"))
        .unwrap_or_else(|why| panic!("the typed name: {why:?}: {}", said(&page)));
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("no such repository"))
        .unwrap_or_else(|why| panic!("it says so: {why:?}: {}", said(&page)));
    assert!(!pressable(&page, "new-create"));
    // An archived one says so, and Create is not there.
    page.click("new-repo").expect("the repository is pressed");
    page.wait_for(WITHIN, |page| page.says("acme/docs"))
        .expect("the menu");
    page.type_text("acme/archived").expect("the words");
    page.wait_for(WITHIN, |page| page.says("use this one"))
        .expect("the typed name");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("This repository is archived"))
        .unwrap_or_else(|why| panic!("it says so: {why:?}: {}", said(&page)));
    page.type_text("Title").ok();
    assert!(!pressable(&page, "new-create"));
    assert_eq!(gh.times("CreateIssue"), 0);
}

/// Fills the title and the words of the form that is open, and presses Create.
fn write_and_create(page: &mut Page, title: &str, words: &str) {
    page.type_text(title).expect("the title");
    page.press("tab").expect("tab");
    page.type_text(words).expect("the words");
    page.wait_for(WITHIN, |page| pressable(page, "new-create"))
        .unwrap_or_else(|why| panic!("Create is there: {why:?}: {}", said(page)));
    page.press("mod+enter").expect("command and enter");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn an_issue_github_does_not_take_says_why_keeps_the_draft_and_create_sends_the_same_draft_again() {
    let (gh, _session, mut page) = open_new_form();
    gh.set_writes(Writes::Refused);
    write_and_create(&mut page, "Needs a look", "Words of it");
    page.wait_for(WITHIN, |page| page.says("You do not have permission"))
        .unwrap_or_else(|why| panic!("it says why: {why:?}: {}", said(&page)));
    page.advance(0.6).expect("a moment");
    // Nothing is sent again by itself; the form has all it had.
    assert_eq!(gh.times("CreateIssue"), 1);
    assert!(form_is_open(&page));
    assert_eq!(page.field(TITLE), Some("Needs a look"));
    assert_eq!(
        page.editor_text("compose-new-0").as_deref(),
        Some("Words of it")
    );
    assert!(pressable(&page, "new-create"));
    gh.set_writes(Writes::Made);
    page.click("new-create").expect("Create");
    page.wait_for(WITHIN, |_| gh.times("CreateIssue") == 2)
        .unwrap_or_else(|why| panic!("the second: {why:?}: {}", said(&page)));
    assert_eq!(
        sent_variables(&gh, "CreateIssue", 0),
        sent_variables(&gh, "CreateIssue", 1)
    );
    page.wait_for(WITHIN, |page| {
        !form_is_open(page) && page.says("acme/api #301")
    })
    .unwrap_or_else(|why| panic!("the issue is open: {why:?}: {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn where_the_answer_is_lost_the_program_looks_for_the_issue_and_the_page_says_what_it_found() {
    // It was made: the look finds it, and it is told as made, once.
    let (gh, _session, mut page) = open_new_form();
    gh.set_writes(Writes::Lost);
    gh.lost_but_made();
    write_and_create(&mut page, "Found again", "Words");
    page.wait_for(WITHIN, |page| {
        !form_is_open(page) && page.says("acme/api #301")
    })
    .unwrap_or_else(|why| panic!("it is open as made: {why:?}: {}", said(&page)));
    assert_eq!(gh.times("CreateIssue"), 1);
    assert_eq!(gh.times("CreatedIssues"), 1);
    // It was not made: the look finds nothing, the draft stays, and Create can be pressed again.
    let (gh, _session, mut page) = open_new_form();
    gh.set_writes(Writes::Lost);
    write_and_create(&mut page, "Not made", "Words");
    page.wait_for(WITHIN, |page| page.says("does not have the"))
        .unwrap_or_else(|why| panic!("it says so: {why:?}: {}", said(&page)));
    assert_eq!(gh.times("CreateIssue"), 1);
    assert_eq!(gh.times("CreatedIssues"), 1);
    assert!(form_is_open(&page));
    assert_eq!(page.field(TITLE), Some("Not made"));
    gh.set_writes(Writes::Made);
    page.click("new-create").expect("Create");
    page.wait_for(WITHIN, |_| gh.times("CreateIssue") == 2)
        .unwrap_or_else(|why| panic!("the second: {why:?}: {}", said(&page)));
    // The look fails too: nothing is known, the words say so, and nothing is sent again.
    let (gh, _session, mut page) = open_new_form();
    gh.set_writes(Writes::Lost);
    gh.lookup_fails();
    write_and_create(&mut page, "Maybe made", "Words");
    page.wait_for(WITHIN, |page| page.says("It may have been"))
        .unwrap_or_else(|why| panic!("it says so: {why:?}: {}", said(&page)));
    page.advance(0.6).expect("a moment");
    assert_eq!(gh.times("CreateIssue"), 1);
    assert_eq!(gh.times("CreatedIssues"), 1);
    assert!(form_is_open(&page));
    assert_eq!(page.field(TITLE), Some("Maybe made"));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn create_sub_issue_opens_the_form_under_its_parent_and_sends_the_parent_and_esc_goes_back_to_the_issue()
 {
    let (gh, _session, mut page) = open_issue_224();
    // The button is at the end of what the issue is tied to; its key does the same.
    assert!(pressable(&page, "sub-issue"), "{}", said(&page));
    page.click("sub-issue").expect("Create sub-issue");
    page.wait_for(WITHIN, |page| {
        page.bounds("new-form").is_some() && page.says("Parent")
    })
    .unwrap_or_else(|why| panic!("the form: {why:?}: {}", said(&page)));
    // The parent is named, and the repository is its: words, not a menu.
    assert!(page.says("#224"), "{}", said(&page));
    assert!(
        page.says("Rate limit headers are missing on 304"),
        "{}",
        said(&page)
    );
    assert!(!pressable(&page, "new-repo"), "{}", said(&page));
    page.press("escape").expect("escape");
    page.wait_for(WITHIN, |page| {
        !form_is_open(page) && page.says("acme/api #224")
    })
    .unwrap_or_else(|why| panic!("back at the issue: {why:?}: {}", said(&page)));
    assert_eq!(gh.times("CreateIssue") + gh.times("CreateSubIssue"), 0);
    // The key, and the draft the Esc kept (the parent is asked for again, not the repository's choice).
    page.press("shift+n").expect("shift and n");
    page.wait_for(WITHIN, |page| {
        page.bounds("new-form").is_some() && page.says("Parent")
    })
    .unwrap_or_else(|why| panic!("the form by its key: {why:?}: {}", said(&page)));
    write_and_create(
        &mut page,
        "Set the limit headers in the edge rule",
        "The CDN strips them.",
    );
    page.wait_for(WITHIN, |_| gh.times("CreateSubIssue") == 1)
        .unwrap_or_else(|why| panic!("one sub-issue: {why:?}: {}", said(&page)));
    assert_eq!(gh.times("CreateIssue"), 0);
    let sent = sent_variables(&gh, "CreateSubIssue", 0);
    assert_eq!(sent["parent"], "I_acme_api_224");
    assert_eq!(sent["repo"], "R_kgDOapi");
    assert_eq!(sent["title"], "Set the limit headers in the edge rule");
    page.wait_for(WITHIN, |page| {
        !form_is_open(page) && page.says("acme/api #301")
    })
    .unwrap_or_else(|why| panic!("the sub-issue is open: {why:?}: {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_head_has_the_button_where_it_has_room_and_the_line_of_keys_where_it_has_not_and_a_narrow_pane_gives_the_form_all_of_it()
 {
    // Wide: the button is at the end of the head, and the key is not on the line of keys as well.
    let (_gh, _session, mut page) = open_lists(WIDE);
    page.wait_for(WITHIN, |page| page.says("#231"))
        .expect("the lists are there");
    assert!(pressable(&page, "new-issue"), "{}", said(&page));
    assert!(!said(&page).contains("new issue"), "{}", said(&page));
    page.click("new-issue").expect("New issue");
    page.wait_for(WITHIN, form_is_open)
        .unwrap_or_else(|why| panic!("the form: {why:?}: {}", said(&page)));
    // The button is dim while the form is open.
    assert!(!pressable(&page, "new-issue"), "{}", said(&page));
    page.press("escape").expect("escape");
    // Narrow: the key is on the line of keys, and the form has the pane.
    let (_gh, _session, mut page) = open_lists(PANE);
    page.wait_for(WITHIN, |page| page.says("#231"))
        .expect("the lists are there");
    assert!(page.bounds("new-issue").is_none(), "{}", said(&page));
    assert!(said(&page).contains("new issue"), "{}", said(&page));
    page.press("c").expect("c");
    page.wait_for(WITHIN, form_is_open)
        .unwrap_or_else(|why| panic!("the form: {why:?}: {}", said(&page)));
    assert!(
        !said(&page).contains("#231"),
        "the list is not drawn: {}",
        said(&page)
    );
    page.press("escape").expect("escape");
    page.wait_for(WITHIN, |page| !form_is_open(page) && page.says("#231"))
        .unwrap_or_else(|why| panic!("the list is back: {why:?}: {}", said(&page)));
}

// --- A page that starts again ---------------------------------------------------------------------------
//
// The terminal may start the page anew while the program runs on (it was updated, the pane moved to
// another computer). The page begins with nothing, and the program's library gives it back what it left
// (`src/view/parts/memory.lua`). These start it again as a terminal does, on the `InProcess` the page
// ran on: a new one would be a new conversation, which holds nothing.

/// The view is over, and says why.
fn over(result: Result<(), Error>, why: &str) {
    assert!(
        matches!(&result, Err(Error::Closed(said)) if said.contains(why)),
        "{result:?}"
    );
}

/// The terminal starts the view again while the program runs on, and the page is made anew on that program
/// until it says `ready`.
fn start_anew(page: Page, ready: &str) -> Page {
    start_anew_at(page, WIDE, ready)
}

/// The same in a page of `size`.
fn start_anew_at(mut page: Page, size: (f32, f32), ready: &str) -> Page {
    assert!(page.peer_mut().restart(), "the view was shown");
    over(
        page.wait_for(WITHIN, |_| false),
        "the terminal started the view again",
    );
    open_on(page.into_peer(), size, None, ready)
        .unwrap_or_else(|why| panic!("the page again, until {ready:?}: {why:?}"))
}

/// The same where the page failed and the program shows it again: the page is told so.
fn start_anew_after_failure(mut page: Page, ready: &str) -> Page {
    assert!(
        page.peer_mut().restart_after_failure(),
        "the view was shown"
    );
    over(page.wait_for(WITHIN, |_| false), "the page failed");
    open_on(page.into_peer(), WIDE, None, ready)
        .unwrap_or_else(|why| panic!("the page again, until {ready:?}: {why:?}"))
}

/// The words in the filter's field.
fn filter_words(page: &Page) -> Option<String> {
    page.field("filter/field").map(str::to_owned)
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_page_that_starts_again_has_what_it_was_left_with_the_diff_the_words_and_the_list_behind() {
    let (gh, _session, mut page) = open_lists(WIDE);
    gh.waiting("PRR_231_pending", 1);
    // A group that begins folded is opened, and the filter has words.
    page.press("end").expect("end");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("Duplicate of the rate limit work"))
        .unwrap_or_else(|why| panic!("the closed ones: {why:?}: {}", said(&page)));
    page.press("/").expect("slash");
    page.type_text("rate").expect("the filter");
    page.wait_for(WITHIN, |page| {
        page.says("Duplicate of the rate limit work") && !page.says("#233")
    })
    .unwrap_or_else(|why| panic!("the filtered list: {why:?}: {}", said(&page)));
    // The keys of the list are the arrows still: the cursor goes to the first pull request, and is opened.
    for _ in 0..8 {
        if cursor(&page).contains("#231") {
            break;
        }
        page.press("up").expect("up");
        page.advance(0.1).expect("a moment");
    }
    cursor_on(&mut page, "#231");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("Blocked: 1 check failing"))
        .unwrap_or_else(|why| panic!("the pull request: {why:?}: {}", said(&page)));
    // Words for the pull request, which no field holds once its diff covers it.
    page.press("shift+m").expect("shift and m");
    let editor = compose_editor("comment:acme/api#231");
    page.wait_for(WITHIN, |page| typing_in(page, &editor))
        .unwrap_or_else(|why| panic!("the keyboard is in the words: {why:?}: {}", said(&page)));
    page.type_text("A thought for the panel")
        .expect("the words");
    page.press("escape").expect("escape");
    // Its diff, and a comment begun under a line.
    page.click("file:1").expect("a file");
    page.wait_for(WITHIN, |page| {
        page.editor_text("diff")
            .is_some_and(|text| text.contains("pub struct Limiter"))
            && page.says("This 600 should come from the plan")
    })
    .unwrap_or_else(|why| panic!("the diff and its conversations: {why:?}; {}", said(&page)));
    page.advance(0.5).expect("the zones settle");
    caret_on(&mut page, "let plan = Plan::of(key);");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("Comment on line 38"))
        .unwrap_or_else(|why| panic!("the field: {why:?}; {}", said(&page)));
    page.type_text("Half a thought").expect("the words");
    // (The words are left once they have stood still.)
    page.advance(1.0).expect("the words stand still");

    let mut page = start_anew(page, "Comment on line 38");
    let slot = "acme/api#231:src/api/limits.rs:right:38-38";
    assert_eq!(page.field(&talk_field(slot)), Some("Half a thought"));
    assert!(
        typing_in_field(&page, &talk_field(slot)),
        "the keyboard is in the field: {:?}",
        page.focus()
    );
    assert!(page.says("Previous file"), "{}", said(&page));
    let text = page.editor_text("diff").expect("the document");
    let at = text.find("let plan = Plan::of(key);").expect("the line");
    let start = text[..at].rfind('\n').map_or(0, |end| end + 1);
    assert_eq!(
        page.editor("diff").expect("the editor").main().head,
        start,
        "the caret is on the line it was on"
    );
    // Behind the diff is the pull request, with its words, and behind it the list as it was.
    page.press("escape").expect("escape");
    page.click("diff-back").expect("back");
    page.wait_for(WITHIN, |page| page.says("DESCRIPTION"))
        .unwrap_or_else(|why| panic!("the pull request: {why:?}: {}", said(&page)));
    page.wait_for(WITHIN, |page| {
        page.editor_text("compose-comment:acme/api#231-0")
            .as_deref()
            == Some("A thought for the panel")
    })
    .unwrap_or_else(|why| panic!("the words of the panel: {why:?}: {}", said(&page)));
    page.press("escape").expect("escape");
    page.wait_for(WITHIN, |page| !page.says("DESCRIPTION"))
        .unwrap_or_else(|why| panic!("the list: {why:?}: {}", said(&page)));
    assert_eq!(filter_words(&page).as_deref(), Some("rate"));
    assert!(
        page.says("Duplicate of the rate limit work"),
        "{}",
        said(&page)
    );
    assert!(!page.says("#233"), "{}", said(&page));
    cursor_on(&mut page, "#231");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_page_that_starts_again_has_the_cursor_where_it_was_on_the_list_it_was_on() {
    let gh = Canned::new(Mode::Fine);
    let state = tempfile::tempdir().expect("a folder");
    let session = session_keeping(&gh, true, &Panes::new(), Some(state.path()));
    let mut page = open(&session, WIDE, None, "Needs you").expect("the page opens");
    page.press("2").expect("2");
    page.wait_for(WITHIN, |page| page.says("Waiting for you"))
        .unwrap_or_else(|why| panic!("the reviews: {why:?}: {}", said(&page)));
    page.press("down").expect("down");
    page.press("down").expect("down");
    page.advance(0.3).expect("a moment");
    let was = cursor(&page);
    assert!(!was.is_empty(), "{}", said(&page));
    // (The list that is shown is the program's: it remembers it, and the page asks it.)
    let mut page = start_anew(page, "Waiting for you");
    cursor_on(&mut page, &was);
    assert_eq!(cursor(&page), was);
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_page_that_starts_again_is_on_the_search_it_was_on_and_escape_goes_back_to_the_list_it_came_from()
 {
    let (_gh, _session, mut page) = open_lists(MID);
    page.press("2").expect("2");
    page.wait_for(WITHIN, |page| page.says("Waiting for you"))
        .unwrap_or_else(|why| panic!("the reviews: {why:?}: {}", said(&page)));
    page.press("g").expect("g");
    page.wait_for(WITHIN, |page| page.says("Pull requests in acme/api"))
        .unwrap_or_else(|why| panic!("the card: {why:?}: {}", said(&page)));
    page.type_text("retry").expect("typed");
    page.wait_for(WITHIN, |page| {
        page.says("Search pull requests on GitHub for")
    })
    .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| {
        page.says("Search: retry") && page.says("Results")
    })
    .unwrap_or_else(|why| panic!("the search: {why:?}: {}", said(&page)));
    let mut page = start_anew_at(page, MID, "Search: retry");
    page.wait_for(WITHIN, |page| page.says("Results"))
        .unwrap_or_else(|why| panic!("the results: {why:?}: {}", said(&page)));
    // Escape goes back to the list the search was begun from, not to the first one.
    page.press("escape").expect("escape");
    page.wait_for(WITHIN, |page| page.says("Waiting for you"))
        .unwrap_or_else(|why| panic!("the reviews again: {why:?}: {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_comment_that_was_sent_does_not_come_back_when_the_page_starts_again_at_once() {
    let (gh, _session, mut page) = open_235();
    let editor = compose_editor("comment:acme/api#235");
    page.wait_for(WITHIN, |page| page.editor_text(&editor).is_some())
        .unwrap_or_else(|why| panic!("the field is there: {why:?}: {}", said(&page)));
    page.press("shift+m").expect("shift and m");
    page.wait_for(WITHIN, |page| typing_in(page, &editor))
        .unwrap_or_else(|why| panic!("the keyboard is in the field: {why:?}: {}", said(&page)));
    page.type_text("Why j? Looks right").expect("the words");
    // The words are left once they have stood still.
    page.advance(1.0).expect("the words stand still");
    page.wait_for(WITHIN, |page| pressable(page, "comment-send"))
        .unwrap_or_else(|why| panic!("Comment can be pressed: {why:?}: {}", said(&page)));
    page.press("mod+enter").expect("command and enter");
    page.wait_for(WITHIN, |_| gh.times("AddComment") == 1)
        .unwrap_or_else(|why| panic!("one comment: {why:?}: {}", said(&page)));
    page.wait_for(WITHIN, |page| {
        page.editor_text("compose-comment:acme/api#235-1")
            .as_deref()
            == Some("")
    })
    .unwrap_or_else(|why| panic!("the field is empty: {why:?}: {}", said(&page)));
    // The terminal starts the page again before the words could stand still: what GitHub has is not back.
    let mut page = start_anew(page, "Waiting for");
    page.wait_for(WITHIN, |page| page.editor_text(&editor).is_some())
        .unwrap_or_else(|why| panic!("the field is there again: {why:?}: {}", said(&page)));
    assert_eq!(page.editor_text(&editor).as_deref(), Some(""));
    assert!(!page.says("Why j? Looks right"), "{}", said(&page));
    assert_eq!(gh.times("AddComment"), 1);
}

/// A comment of the person's, written and left, is on its way to GitHub (its answer is held) and the terminal starts
/// the page again.
#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_comment_that_is_on_its_way_does_not_come_back_when_the_page_starts_again() {
    let (gh, _session, mut page) = open_235();
    let editor = compose_editor("comment:acme/api#235");
    page.wait_for(WITHIN, |page| page.editor_text(&editor).is_some())
        .unwrap_or_else(|why| panic!("the field is there: {why:?}: {}", said(&page)));
    page.press("shift+m").expect("shift and m");
    page.wait_for(WITHIN, |page| typing_in(page, &editor))
        .unwrap_or_else(|why| panic!("the keyboard is in the field: {why:?}: {}", said(&page)));
    page.type_text("Why j? Looks right").expect("the words");
    // The words are left once they have stood still.
    page.advance(1.0).expect("the words stand still");
    page.wait_for(WITHIN, |page| pressable(page, "comment-send"))
        .unwrap_or_else(|why| panic!("Comment can be pressed: {why:?}: {}", said(&page)));
    gh.hold_writes(true);
    page.press("mod+enter").expect("command and enter");
    page.wait_for(WITHIN, |_| gh.times("AddComment") == 1)
        .unwrap_or_else(|why| panic!("it is on its way: {why:?}: {}", said(&page)));
    // The page is started again while GitHub may be taking it: if the words came back, they would be sent twice.
    let mut page = start_anew(page, "Waiting for");
    page.wait_for(WITHIN, |page| page.editor_text(&editor).is_some())
        .unwrap_or_else(|why| panic!("the field is there again: {why:?}: {}", said(&page)));
    assert_eq!(page.editor_text(&editor).as_deref(), Some(""));
    gh.hold_writes(false);
    assert_eq!(gh.times("AddComment"), 1);
}

/// The page on the diff of #231, with a comment begun under the line of `Plan::of(key)` that says `words`.
fn begin_line_comment(page: &mut Page, words: &str) {
    cursor_on(page, "#231");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("Blocked: 1 check failing"))
        .unwrap_or_else(|why| panic!("the pull request: {why:?}: {}", said(page)));
    page.click("file:1").expect("a file");
    page.wait_for(WITHIN, |page| {
        page.editor_text("diff")
            .is_some_and(|text| text.contains("pub struct Limiter"))
            && page.says("This 600 should come from the plan")
    })
    .unwrap_or_else(|why| panic!("the diff and its conversations: {why:?}; {}", said(page)));
    page.advance(0.5).expect("the zones settle");
    caret_on(page, "let plan = Plan::of(key);");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("Comment on line 38"))
        .unwrap_or_else(|why| panic!("the field: {why:?}; {}", said(page)));
    page.type_text(words).expect("the words");
    // (The words are left once they have stood still.)
    page.advance(1.0).expect("the words stand still");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_comment_under_a_line_that_is_on_its_way_does_not_come_back_when_the_page_starts_again() {
    let (gh, _session, mut page) = open_lists(WIDE);
    begin_line_comment(&mut page, "Half a thought");
    let slot = "acme/api#231:src/api/limits.rs:right:38-38";
    gh.hold_writes(true);
    page.press("mod+enter").expect("command and enter");
    page.wait_for(WITHIN, |_| gh.times("AddThread") == 1)
        .unwrap_or_else(|why| panic!("it is on its way: {why:?}; {}", said(&page)));
    let mut page = start_anew(page, "Previous file");
    // (The diff is open again, under the line it was on, and the field is as it was left: it has no words.)
    page.wait_for(WITHIN, |page| {
        page.says("Comment on line 38")
            && page
                .outline()
                .fields
                .iter()
                .any(|field| field.label.as_deref() == Some("Comment"))
    })
    .unwrap_or_else(|why| panic!("the field again: {why:?}; {}", said(&page)));
    assert_eq!(page.field(&talk_field(slot)).unwrap_or_default(), "");
    assert!(!page.says("Half a thought"), "{}", said(&page));
    gh.hold_writes(false);
    assert_eq!(gh.times("AddThread"), 1);
}

/// The answer of a comment was lost: the page says that it may have been sent and keeps the words. The page that
/// comes back has the words, and one who was not told would send them a second time.
#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_comment_that_may_have_been_sent_says_so_again_when_the_page_starts_again_and_after_it_failed()
{
    let (gh, _session, mut page) = open_235();
    let editor = compose_editor("comment:acme/api#235");
    page.wait_for(WITHIN, |page| page.editor_text(&editor).is_some())
        .unwrap_or_else(|why| panic!("the field is there: {why:?}: {}", said(&page)));
    page.press("shift+m").expect("shift and m");
    page.wait_for(WITHIN, |page| typing_in(page, &editor))
        .unwrap_or_else(|why| panic!("the keyboard is in the field: {why:?}: {}", said(&page)));
    page.type_text("Why j? Looks right").expect("the words");
    page.advance(1.0).expect("the words stand still");
    page.wait_for(WITHIN, |page| pressable(page, "comment-send"))
        .unwrap_or_else(|why| panic!("Comment can be pressed: {why:?}: {}", said(&page)));
    gh.set_writes(Writes::Lost);
    page.press("mod+enter").expect("command and enter");
    page.wait_for(WITHIN, |page| page.says("It may have been sent"))
        .unwrap_or_else(|why| panic!("it says so: {why:?}: {}", said(&page)));
    // (The words are left again once they have stood still, and what is said of them with them.)
    page.advance(1.0).expect("the words stand still");

    let mut page = start_anew(page, "Waiting for");
    page.wait_for(WITHIN, |page| {
        page.editor_text(&editor).as_deref() == Some("Why j? Looks right")
            && page.says("It may have been sent")
    })
    .unwrap_or_else(|why| {
        panic!(
            "the words, and that they may have gone: {why:?}: {}",
            said(&page)
        )
    });
    assert_eq!(gh.times("AddComment"), 1);

    // The page failed and is shown again: the pull request is not open, and its comment says the same once it is.
    page.advance(0.3).expect("a moment");
    let mut page = start_anew_after_failure(page, "Inbox");
    assert!(!page.says("Waiting for"), "{}", said(&page));
    page.press("3").expect("3");
    page.wait_for(WITHIN, |page| page.says(AUDIT))
        .unwrap_or_else(|why| panic!("the inbox: {why:?}: {}", said(&page)));
    cursor_on(&mut page, AUDIT);
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| {
        page.editor_text(&editor).as_deref() == Some("Why j? Looks right")
            && page.says("It may have been sent")
    })
    .unwrap_or_else(|why| {
        panic!(
            "the words, and that they may have gone: {why:?}: {}",
            said(&page)
        )
    });
    assert_eq!(gh.times("AddComment"), 1);
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_comment_under_a_line_that_may_have_been_sent_says_so_again_when_the_page_starts_again() {
    let (gh, _session, mut page) = open_lists(WIDE);
    begin_line_comment(&mut page, "Half a thought");
    let slot = "acme/api#231:src/api/limits.rs:right:38-38";
    gh.set_writes(Writes::Lost);
    page.press("mod+enter").expect("command and enter");
    page.wait_for(WITHIN, |page| page.says("It may have been sent"))
        .unwrap_or_else(|why| panic!("it says so: {why:?}; {}", said(&page)));
    page.advance(1.0).expect("the words stand still");

    // The diff is open again with the field under its line: the words are in it, and what was said of them under it.
    let mut page = start_anew(page, "Previous file");
    page.wait_for(WITHIN, |page| {
        page.says("Comment on line 38")
            && page.field(&talk_field(slot)) == Some("Half a thought")
            && page.says("It may have been sent")
    })
    .unwrap_or_else(|why| {
        panic!(
            "the words, and that they may have gone: {why:?}; {}",
            said(&page)
        )
    });
    assert_eq!(gh.times("AddThread"), 1);
}

/// An approval has no words: what may have been sent is the review, and its form says so when it is opened again.
#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_review_that_may_have_been_sent_says_so_in_its_form_when_the_page_starts_again() {
    let (gh, _session, mut page) = open_235();
    gh.set_writes(Writes::Lost);
    page.press("v").expect("v");
    page.wait_for(WITHIN, |page| page.says("Review acme/api #235"))
        .expect("the form");
    page.press("right").expect("right");
    page.wait_for(WITHIN, |page| pressable(page, "review-send"))
        .expect("an approval can be sent with no words");
    page.press("mod+enter").expect("command and enter");
    page.wait_for(WITHIN, |page| page.says("It may have been sent"))
        .unwrap_or_else(|why| panic!("it says so: {why:?}: {}", said(&page)));
    page.advance(0.5).expect("a moment");

    // The form is not put back (it asks a person), and says it to the one who opens it.
    let mut page = start_anew(page, "Waiting for");
    assert!(!page.says("Review acme/api #235"), "{}", said(&page));
    assert!(!page.says("It may have been sent"), "{}", said(&page));
    page.press("v").expect("v");
    page.wait_for(WITHIN, |page| page.says("Review acme/api #235"))
        .unwrap_or_else(|why| panic!("the form: {why:?}: {}", said(&page)));
    page.wait_for(WITHIN, |page| page.says("It may have been sent"))
        .unwrap_or_else(|why| panic!("it says so again: {why:?}: {}", said(&page)));
    assert_eq!(gh.times("AddReview"), 1);
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_pull_request_that_is_not_there_any_more_leaves_the_list_as_it_is_and_says_nothing() {
    let (gh, _session, mut page) = open_lists(WIDE);
    open_panel(&mut page, "#231", "Blocked: 1 check failing");
    assert_eq!(gh.times("PullDetail"), 1);
    page.advance(0.3).expect("a moment");
    // Gone from GitHub while the terminal was being updated.
    gh.lose(231);
    let mut page = start_anew(page, "Needs you");
    page.wait_for(WITHIN, |_| gh.times("PullDetail") >= 2)
        .unwrap_or_else(|why| panic!("it is asked for again: {why:?}: {}", said(&page)));
    page.advance(0.3).expect("a moment");
    assert!(!page.says("DESCRIPTION"), "{}", said(&page));
    assert!(!pressable(&page, "panel-close"), "{}", said(&page));
    assert!(!said(&page).contains("Could not"), "{}", said(&page));
    assert!(page.says("#231") && page.says("#96"), "{}", said(&page));
    // What it left is what is there now: the list, and the next time too.
    let page = start_anew(page, "Needs you");
    assert!(!page.says("DESCRIPTION"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_pull_request_that_cannot_be_asked_for_is_not_forgotten_when_the_page_starts_again() {
    let (gh, _session, mut page) = open_lists(WIDE);
    open_panel(&mut page, "#231", "Blocked: 1 check failing");
    page.advance(0.3).expect("a moment");
    // The page starts again while GitHub does not answer: it is not that the pull request is not there, and is
    // shown as it is for anything that is opened (with a way to ask again), not as a list that says nothing.
    gh.reach(false);
    let page = start_anew(page, "GitHub did not answer");
    assert!(pressable(&page, "panel-retry"), "{}", said(&page));
    // And again, with nothing done: the place was not given up the first time.
    let mut page = start_anew(page, "GitHub did not answer");
    assert!(pressable(&page, "panel-retry"), "{}", said(&page));
    // GitHub answers: asking again shows it.
    gh.reach(true);
    page.click("panel-retry").expect("Try again");
    page.wait_for(WITHIN, |page| page.says("Blocked: 1 check failing"))
        .unwrap_or_else(|why| panic!("the pull request: {why:?}: {}", said(&page)));
    // The next time it is the pull request too.
    let page = start_anew(page, "Blocked: 1 check failing");
    assert!(page.says("DESCRIPTION"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_page_shown_again_after_it_failed_has_the_words_and_not_the_places_and_neither_does_the_next() {
    let (gh, _session, mut page) = open_lists(WIDE);
    gh.waiting("PRR_231_pending", 1);
    page.press("/").expect("slash");
    page.type_text("rate").expect("the filter");
    page.wait_for(WITHIN, |page| !page.says("#233"))
        .unwrap_or_else(|why| panic!("the filtered list: {why:?}: {}", said(&page)));
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("Blocked: 1 check failing"))
        .unwrap_or_else(|why| panic!("the pull request: {why:?}: {}", said(&page)));
    page.press("shift+m").expect("shift and m");
    let editor = compose_editor("comment:acme/api#231");
    page.wait_for(WITHIN, |page| typing_in(page, &editor))
        .unwrap_or_else(|why| panic!("the keyboard is in the words: {why:?}: {}", said(&page)));
    page.type_text("A thought for the panel")
        .expect("the words");
    page.press("escape").expect("escape");
    page.click("file:1").expect("a file");
    page.wait_for(WITHIN, |page| {
        page.editor_text("diff")
            .is_some_and(|text| text.contains("pub struct Limiter"))
            && page.says("This 600 should come from the plan")
    })
    .unwrap_or_else(|why| panic!("the diff and its conversations: {why:?}; {}", said(&page)));
    page.advance(0.5).expect("the zones settle");
    caret_on(&mut page, "let plan = Plan::of(key);");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("Comment on line 38"))
        .unwrap_or_else(|why| panic!("the field: {why:?}; {}", said(&page)));
    page.type_text("Half a thought").expect("the words");
    page.advance(1.0).expect("the words stand still");

    // The page failed where the person was: it is shown again with the words, and with the list.
    let mut page = start_anew_after_failure(page, "Needs you");
    assert!(
        !page.says("DESCRIPTION") && !page.says("Previous file"),
        "{}",
        said(&page)
    );
    assert_eq!(filter_words(&page).unwrap_or_default(), "");
    assert!(
        page.says("#233"),
        "the list is not filtered: {}",
        said(&page)
    );
    // The next time the terminal starts it again, with nothing done between, it is the same.
    let mut page = {
        page.advance(0.3).expect("a moment");
        start_anew(page, "Needs you")
    };
    assert!(
        !page.says("DESCRIPTION") && !page.says("Previous file"),
        "{}",
        said(&page)
    );
    assert_eq!(filter_words(&page).unwrap_or_default(), "");
    assert!(page.says("#233"), "{}", said(&page));
    // The words of the panel are where they were written. The comment that was begun under a line is not a field
    // that comes back (it is a place), and its words are with the comment on the pull request, where a person
    // sees them.
    cursor_on(&mut page, "#231");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("Blocked: 1 check failing"))
        .unwrap_or_else(|why| panic!("the pull request: {why:?}: {}", said(&page)));
    page.wait_for(WITHIN, |page| {
        page.editor_text("compose-comment:acme/api#231-0")
            .as_deref()
            == Some("A thought for the panel\n\nHalf a thought")
    })
    .unwrap_or_else(|why| panic!("the words of the panel: {why:?}: {}", said(&page)));
    page.click("file:1").expect("a file");
    page.wait_for(WITHIN, |page| {
        page.editor_text("diff")
            .is_some_and(|text| text.contains("pub struct Limiter"))
            && page.says("This 600 should come from the plan")
    })
    .unwrap_or_else(|why| panic!("the diff again: {why:?}; {}", said(&page)));
    page.advance(0.5).expect("the zones settle");
    caret_on(&mut page, "let plan = Plan::of(key);");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| {
        page.says("Comment on line 38")
            && page
                .outline()
                .fields
                .iter()
                .any(|field| field.label.as_deref() == Some("Comment"))
    })
    .unwrap_or_else(|why| panic!("the field again: {why:?}; {}", said(&page)));
    let slot = "acme/api#231:src/api/limits.rs:right:38-38";
    assert_eq!(page.field(&talk_field(slot)).unwrap_or_default(), "");
}

/// A stand-in program that holds the page's `pencere.kept` until the test lets it go, and is a `Calls` in
/// all else (which answers the pair itself, at once).
struct Holding {
    calls: Calls,
    held: Vec<String>,
    holding: bool,
}

impl Peer for Holding {
    fn opened(&mut self) {
        self.calls.opened();
    }
    fn heard(&mut self, message: &str) {
        if self.holding && message.contains("\"pencere.kept\"") {
            self.held.push(message.to_owned());
        } else {
            self.calls.heard(message);
        }
    }
    fn said(&mut self) -> Vec<String> {
        self.calls.said()
    }
}

impl Holding {
    /// The program answers what it held.
    fn let_go(&mut self) {
        self.holding = false;
        for message in std::mem::take(&mut self.held) {
            self.calls.heard(&message);
        }
    }
}

/// The program, and what a page that ran on it before left: the first `pencere.kept` of the page is answered
/// with `seed`, whatever a page could have left (a package that is made wrong, or too big, or old), and what the
/// page leaves is heard (`keeps`, each `pencere.keep` as it was said).
struct Seeded {
    inner: InProcess,
    seed: serde_json::Value,
    asked: Vec<u64>,
    keeps: Vec<String>,
}

impl Peer for Seeded {
    fn opened(&mut self) {
        self.inner.opened();
    }
    fn heard(&mut self, message: &str) {
        if let Ok(heard) = serde_json::from_str::<serde_json::Value>(message) {
            match heard["call"]["method"].as_str() {
                Some("pencere.kept") => self.asked.extend(heard["call"]["id"].as_u64()),
                Some("pencere.keep") => self.keeps.push(message.to_owned()),
                _ => {}
            }
        }
        self.inner.heard(message);
    }
    fn said(&mut self) -> Vec<String> {
        self.inner
            .said()
            .into_iter()
            .map(|said| {
                let Ok(mut answer) = serde_json::from_str::<serde_json::Value>(&said) else {
                    return said;
                };
                let id = answer["response"]["id"].as_u64();
                if id.is_some_and(|id| self.asked.contains(&id))
                    && answer["response"]["result"].get("value").is_some()
                {
                    answer["response"]["result"]["value"] = self.seed.clone();
                    return answer.to_string();
                }
                said
            })
            .collect()
    }
    fn busy(&mut self) -> bool {
        self.inner.busy()
    }
    fn wait(&mut self, within: Duration) {
        self.inner.wait(within);
    }
    fn closed(&mut self) -> Option<String> {
        self.inner.closed()
    }
}

/// The page over the fixtures until it says `ready`, as it is when what a page left before is `seed`.
fn open_seeded(seed: serde_json::Value, ready: &str) -> (Arc<Canned>, Headless<Seeded>) {
    let gh = Canned::new(Mode::Fine);
    let session = session_over(&gh, true, &Panes::new());
    let program = Seeded {
        inner: InProcess::new(options(&session, &Arc::new(Mutex::new(None)))),
        seed,
        asked: Vec::new(),
        keeps: Vec::new(),
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |since| since.as_secs_f64());
    let mut page = Headless::app(env!("CARGO_MANIFEST_DIR"))
        .size(WIDE.0, WIDE.1)
        .wall_clock(now, 0)
        .limits(limits(None))
        .peer(program)
        .open()
        .expect("the page opens");
    page.wait_for(WITHIN, |page| page.says(ready))
        .unwrap_or_else(|why| panic!("{ready:?}: {why:?}: {}", page.words().join("|")));
    (gh, page)
}

/// The pull request #231 as a page leaves it open.
fn left_231() -> serde_json::Value {
    serde_json::json!({
        "kind": "pull", "id": "r:acme/api#231", "repo": "acme/api", "number": 231,
        "title": "Add per-key rate limits to the public API", "state": "open"
    })
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_package_that_is_made_wrong_is_put_back_as_far_as_it_is_right_and_does_not_stop_the_page() {
    // A line that is too big a number to be one (`%d` of it is an error), a cursor that is not a key, and a
    // filter that is not words: the pull request and its diff are put back, and the rest is left out.
    let (_gh, mut page) = open_seeded(
        serde_json::json!({
            "open": left_231(),
            "diff": { "path": "src/api/limits.rs", "side": "right", "line": 1e300 },
            "field": { "path": "src/api/limits.rs", "line": 1e300, "side": "right" },
            "cursor": 5,
            "filter": 7,
            "folds": ["a", [1, 2], ["b", "yes"]],
            "drafts": [7, ["", "words"], ["comment:acme/api#231", 7]],
            "words": "no",
            "maybe": [7, ["comment:acme/api#231"], "review:", "words:", "elsewhere"]
        }),
        "Previous file",
    );
    page.wait_for(WITHIN, |page| page.says("Previous file"))
        .unwrap_or_else(|why| panic!("the diff: {why:?}: {}", page.words().join("|")));
    assert!(!page.says("Comment on line"), "{}", page.words().join("|"));
    assert!(
        !page.says("It may have been sent"),
        "{}",
        page.words().join("|")
    );
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn words_that_may_have_been_sent_say_so_where_they_are_put_with_the_comment_on_the_pull_request() {
    // The comment may have been sent, and its file is not in the pull request any more: the words are with the
    // comment on the pull request, and so is what was said of them.
    let (_gh, mut page) = open_seeded(
        serde_json::json!({
            "open": left_231(),
            "diff": { "path": "src/gone.rs", "side": "right", "line": 38 },
            "field": { "path": "src/gone.rs", "line": 38, "side": "right" },
            "words": [["acme/api#231:src/gone.rs:right:38-38", "Half a thought"]],
            "maybe": ["words:acme/api#231:src/gone.rs:right:38-38"]
        }),
        "Blocked: 1 check failing",
    );
    page.wait_for(WITHIN, |page| {
        page.editor_text("compose-comment:acme/api#231-1")
            .as_deref()
            == Some("Half a thought")
            && page.says("It may have been sent")
    })
    .unwrap_or_else(|why| panic!("the words: {why:?}: {}", page.words().join("|")));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn words_under_a_line_that_the_file_has_not_are_put_with_the_comment_on_the_pull_request() {
    // The comment was begun in a file that the pull request has not any more: the words are not left in a
    // field nobody sees, they are with the comment on the pull request.
    let (_gh, mut page) = open_seeded(
        serde_json::json!({
            "open": left_231(),
            "diff": { "path": "src/gone.rs", "side": "right", "line": 38 },
            "field": { "path": "src/gone.rs", "line": 38, "side": "right" },
            "words": [["acme/api#231:src/gone.rs:right:38-38", "Half a thought"]]
        }),
        "Blocked: 1 check failing",
    );
    page.wait_for(WITHIN, |page| {
        page.editor_text("compose-comment:acme/api#231-1")
            .as_deref()
            == Some("Half a thought")
    })
    .unwrap_or_else(|why| panic!("the words: {why:?}: {}", page.words().join("|")));
    assert!(!page.says("Previous file"), "{}", page.words().join("|"));
    assert!(!page.says("Comment on line"), "{}", page.words().join("|"));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_draft_over_what_a_comment_takes_is_put_back_whole_for_the_person_to_cut() {
    // The editor holds more than a comment takes and says so when it is sent: the words are not cut to fit
    // (a cut comment can be sent, and is not what was written).
    let words = "ab ".repeat(24000);
    let (_gh, mut page) = open_seeded(
        serde_json::json!({
            "open": left_231(),
            "drafts": [["comment:acme/api#231", words]],
        }),
        "Blocked: 1 check failing",
    );
    page.wait_for(WITHIN, |page| {
        page.editor_text("compose-comment:acme/api#231-0")
            .is_some_and(|held| held == words)
    })
    .unwrap_or_else(|why| panic!("the words: {why:?}: {}", page.words().join("|")));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn what_a_page_leaves_is_within_what_the_program_takes_and_words_are_left_whole_or_not_at_all() {
    // More words than a package may hold are put back (each is within what a package is), and what the page
    // leaves next is not over it: the words that would not fit are not left, none of them cut.
    let big = "x".repeat(450_000);
    let (_gh, page) = open_seeded(
        serde_json::json!({
            "drafts": [["comment:acme/api#1", big], ["comment:acme/api#2", big]],
            "words": [["reply:THREAD", "y".repeat(60_000)]],
        }),
        "Needs you",
    );
    let keeps = &page.peer().keeps;
    let last = keeps.last().expect("the page left a package");
    assert!(last.len() <= 900_200, "{} bytes", last.len());
    assert!(last.contains("comment:acme/api#1"), "the first draft stays");
    assert!(
        !last.contains("comment:acme/api#2"),
        "the one that would not fit is not left"
    );
    assert!(last.contains("reply:THREAD"), "what fits after it is left");
    assert!(!last.contains(&"x".repeat(450_001)));
}

/// Whether the page has asked to hear the topic `lists`, which it does only once it is the screen of the
/// lists.
fn asked_for_lists(calls: &Calls) -> bool {
    calls
        .subscriptions()
        .iter()
        .any(|each| each.topic == "lists")
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_page_asks_for_no_list_until_boot_and_what_it_left_have_both_answered() {
    // `boot` is answered; what the page left is not: nothing is asked of the lists, so no change of the
    // person's can come before the answer to be written over by it.
    let mut page = Headless::app(env!("CARGO_MANIFEST_DIR"))
        .size(WIDE.0, WIDE.1)
        .limits(limits(None))
        .peer(Holding {
            calls: Calls::new(),
            held: Vec::new(),
            holding: true,
        })
        .open()
        .expect("the page opens");
    assert!(
        page.peer_mut()
            .calls
            .answer("boot", Ok(serde_json::json!({ "inBateri": false })))
    );
    page.advance(0.5).expect("a moment");
    assert_eq!(page.peer_mut().held.len(), 1, "it asked for what it left");
    assert!(!asked_for_lists(&page.peer_mut().calls));
    assert!(
        !page.says("Filter pull requests"),
        "{}",
        page.words().join("|")
    );
    // The answer comes, and the lists are asked for.
    page.peer_mut().let_go();
    page.wait_for(WITHIN, |page| asked_for_lists(&page.peer().calls))
        .unwrap_or_else(|why| panic!("the lists: {why:?}: {}", page.words().join("|")));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_page_asks_for_no_list_until_boot_has_answered_though_what_it_left_has() {
    let mut page = Headless::app(env!("CARGO_MANIFEST_DIR"))
        .size(WIDE.0, WIDE.1)
        .limits(limits(None))
        .peer(Calls::new())
        .open()
        .expect("the page opens");
    page.advance(0.5).expect("a moment");
    assert_eq!(page.peer_mut().methods(), vec!["boot"]);
    assert!(!asked_for_lists(page.peer_mut()));
    assert!(
        page.peer_mut()
            .answer("boot", Ok(serde_json::json!({ "inBateri": false }))),
        "boot was asked"
    );
    page.wait_for(WITHIN, |page| asked_for_lists(page.peer()))
        .unwrap_or_else(|why| panic!("the lists: {why:?}: {}", page.words().join("|")));
}
