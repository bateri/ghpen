//! The calls that write to GitHub (`github/write.rs` is the list of them and the one door): `mark_read`,
//! `done`, `mark_all_read`, `comment`, `review`, `close_issue`, `reopen_issue`, `close_pull`,
//! `reopen_pull`, `merge_pull`, `ready_pull`, `assign_me` and `unassign_me`. Each is made once; a write
//! whose answer was lost is `may-have-been-sent`, and nothing here (nor the page) sends it again. A
//! write that was made is told to the session as what the lists are to show of it (`expect.rs`).

use std::sync::Arc;

use pencere::Options;
use serde::{Deserialize, Serialize};

use super::detail::{Which, which};
use super::{Failure, call};
use crate::expect::{Change, PullTo};
use crate::github::write::{Method, Reason, Verdict, Write};
use crate::model::issue::Issue;
use crate::model::time;
use crate::session::{Session, WriteError};

#[derive(Serialize)]
struct Done {
    ok: bool,
}

fn made(answer: Result<(), WriteError>) -> Result<Done, Failure> {
    match answer {
        Ok(()) => Ok(Done { ok: true }),
        Err(WriteError::Bad(words)) => Err(Failure::BadParams(words)),
        Err(WriteError::Refused(words)) => Err(Failure::Unavailable(words)),
        Err(WriteError::Lost(words)) => Err(Failure::Lost(words)),
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Thread {
    /// The notification's thread (digits).
    thread: String,
}

fn mark_read(session: &Session, params: Thread) -> Result<Done, Failure> {
    let change = Change::NoteRead {
        thread: params.thread.clone(),
    };
    made(session.write(
        &Write::MarkRead {
            thread: &params.thread,
        },
        Some(change),
    ))
}

fn done(session: &Session, params: Thread) -> Result<Done, Failure> {
    let change = Change::NoteDone {
        thread: params.thread.clone(),
    };
    made(session.write(
        &Write::Done {
            thread: &params.thread,
        },
        Some(change),
    ))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Until {
    /// The moment the Inbox the person sees came, seconds since the epoch (the list's `updated`).
    at: u64,
}

fn mark_all_read(session: &Session, params: Until) -> Result<Done, Failure> {
    if params.at == 0 || params.at > session.now() {
        return Err(Failure::BadParams(format!(
            "at is {}: the moment of a list the program told, in seconds since the epoch",
            params.at
        )));
    }
    let upto = time::moment_of(params.at);
    made(session.write(
        &Write::MarkAllRead { at: &upto },
        Some(Change::AllRead { upto: upto.clone() }),
    ))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Comment {
    /// The node id of the pull request or the issue, as `pull` and `issue` told it.
    id: String,
    body: String,
}

fn comment(session: &Session, params: Comment) -> Result<Done, Failure> {
    made(session.write(
        &Write::Comment {
            subject: &params.id,
            body: &params.body,
        },
        None,
    ))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Review {
    /// The node id of the pull request, as `pull` told it.
    id: String,
    /// `comment`, `approve` or `changes`.
    verdict: String,
    body: String,
}

fn review(session: &Session, params: Review) -> Result<Done, Failure> {
    let Some(verdict) = Verdict::of(&params.verdict) else {
        return Err(Failure::BadParams(format!(
            "verdict is {:?}: comment, approve or changes",
            params.verdict
        )));
    };
    made(session.write(
        &Write::Review {
            pull: &params.id,
            verdict,
            body: &params.body,
        },
        None,
    ))
}

/// An issue or a pull request the page names: its node id, and the place the lists know it by.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    /// The node id, as `pull` and `issue` told it.
    id: String,
    repo: String,
    number: u64,
}

fn item(params: &Item) -> Result<(), Failure> {
    which(&Which {
        repo: params.repo.clone(),
        number: params.number,
    })
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CloseIssue {
    id: String,
    repo: String,
    number: u64,
    /// `completed` or `not-planned`.
    reason: String,
}

fn close_issue(session: &Session, params: CloseIssue) -> Result<Done, Failure> {
    let this = Item {
        id: params.id,
        repo: params.repo,
        number: params.number,
    };
    item(&this)?;
    let Some(reason) = Reason::of(&params.reason) else {
        return Err(Failure::BadParams(format!(
            "reason is {:?}: completed or not-planned",
            params.reason
        )));
    };
    let change = Change::Issue {
        row: session.issue_row(&this.repo, this.number),
        repo: this.repo,
        number: this.number,
        closed: true,
    };
    made(session.write(
        &Write::CloseIssue {
            issue: &this.id,
            reason,
        },
        Some(change),
    ))
}

fn reopen_issue(session: &Session, params: Item) -> Result<Done, Failure> {
    item(&params)?;
    let change = Change::Issue {
        row: session.issue_row(&params.repo, params.number),
        repo: params.repo,
        number: params.number,
        closed: false,
    };
    made(session.write(&Write::ReopenIssue { issue: &params.id }, Some(change)))
}

fn pull_change(params: &Item, to: PullTo) -> Change {
    Change::Pull {
        repo: params.repo.clone(),
        number: params.number,
        to,
    }
}

fn close_pull(session: &Session, params: Item) -> Result<Done, Failure> {
    item(&params)?;
    let change = pull_change(&params, PullTo::Closed);
    made(session.write(&Write::ClosePull { pull: &params.id }, Some(change)))
}

fn reopen_pull(session: &Session, params: Item) -> Result<Done, Failure> {
    item(&params)?;
    let change = pull_change(&params, PullTo::Reopened);
    made(session.write(&Write::ReopenPull { pull: &params.id }, Some(change)))
}

fn ready_pull(session: &Session, params: Item) -> Result<Done, Failure> {
    item(&params)?;
    let change = pull_change(&params, PullTo::Ready);
    made(session.write(&Write::ReadyPull { pull: &params.id }, Some(change)))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Merge {
    id: String,
    repo: String,
    number: u64,
    /// `merge`, `squash` or `rebase`: one of what `pull` said the repository allows.
    method: String,
    /// The commit the pull request was at when the person looked (`pull`'s `headOid`).
    head: String,
}

fn merge_pull(session: &Session, params: Merge) -> Result<Done, Failure> {
    let this = Item {
        id: params.id,
        repo: params.repo,
        number: params.number,
    };
    item(&this)?;
    let Some(method) = Method::of(&params.method) else {
        return Err(Failure::BadParams(format!(
            "method is {:?}: merge, squash or rebase",
            params.method
        )));
    };
    let change = pull_change(&this, PullTo::Merged);
    made(session.write(
        &Write::MergePull {
            pull: &this.id,
            method,
            head: &params.head,
        },
        Some(change),
    ))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AssignMe {
    id: String,
    repo: String,
    number: u64,
    /// What the issue is called and where it is, to show it on the person's list at once.
    title: String,
    url: String,
    /// Whether the issue is closed: it is then in the Closed group of the list, not the open ones.
    #[serde(default)]
    closed: bool,
}

/// The id of the person themselves, which only the program holds: the page names no one.
fn me(session: &Session) -> Result<String, Failure> {
    session.person_id().ok_or_else(|| {
        Failure::Unavailable(
            "GitHub has not said who you are yet; try again in a moment".to_owned(),
        )
    })
}

fn assign_me(session: &Session, params: AssignMe) -> Result<Done, Failure> {
    let this = Item {
        id: params.id,
        repo: params.repo,
        number: params.number,
    };
    item(&this)?;
    if !params.url.starts_with("https://") || params.url.chars().count() > 2000 {
        return Err(Failure::BadParams(format!(
            "url is {:?}: the address of the issue",
            params.url
        )));
    }
    let person = me(session)?;
    let issue = Issue {
        node_id: this.id.clone(),
        repo: this.repo,
        number: this.number,
        title: params.title.chars().take(300).collect(),
        url: params.url,
        updated_at: time::moment_of(session.now()),
        closed: params.closed,
        labels: Vec::new(),
        status: None,
    };
    made(session.write(
        &Write::Assign {
            subject: &this.id,
            person: &person,
        },
        Some(Change::Assigned { issue }),
    ))
}

fn unassign_me(session: &Session, params: Item) -> Result<Done, Failure> {
    item(&params)?;
    let person = me(session)?;
    made(session.write(
        &Write::Unassign {
            subject: &params.id,
            person: &person,
        },
        Some(Change::Unassigned {
            repo: params.repo,
            number: params.number,
        }),
    ))
}

pub fn calls(options: Options, session: &Arc<Session>) -> Options {
    let options = call(options, session, "mark_read", mark_read);
    let options = call(options, session, "done", done);
    let options = call(options, session, "mark_all_read", mark_all_read);
    let options = call(options, session, "comment", comment);
    let options = call(options, session, "review", review);
    let options = call(options, session, "close_issue", close_issue);
    let options = call(options, session, "reopen_issue", reopen_issue);
    let options = call(options, session, "close_pull", close_pull);
    let options = call(options, session, "reopen_pull", reopen_pull);
    let options = call(options, session, "ready_pull", ready_pull);
    let options = call(options, session, "merge_pull", merge_pull);
    let options = call(options, session, "assign_me", assign_me);
    call(options, session, "unassign_me", unassign_me)
}
