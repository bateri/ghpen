//! The calls that write to GitHub: `mark_read`, `comment` and `review`, the three there are
//! (`github/write.rs`). Each is made once; a write whose answer was lost is `may-have-been-sent`, and
//! nothing here (nor the page) sends it again.

use std::sync::Arc;

use pencere::Options;
use serde::{Deserialize, Serialize};

use super::{Failure, call};
use crate::github::write::{Verdict, Write};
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
    made(session.write(&Write::MarkRead {
        thread: &params.thread,
    }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Comment {
    /// The node id of the pull request or the issue, as `pull` and `issue` told it.
    id: String,
    body: String,
}

fn comment(session: &Session, params: Comment) -> Result<Done, Failure> {
    made(session.write(&Write::Comment {
        subject: &params.id,
        body: &params.body,
    }))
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
    made(session.write(&Write::Review {
        pull: &params.id,
        verdict,
        body: &params.body,
    }))
}

pub fn calls(options: Options, session: &Arc<Session>) -> Options {
    let options = call(options, session, "mark_read", mark_read);
    let options = call(options, session, "comment", comment);
    call(options, session, "review", review)
}
