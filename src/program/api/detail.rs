//! The calls about one pull request or issue: `pull`, `issue` and `failure_log`. What each asks is
//! checked before `gh` is run: a repository is an owner and a name of what GitHub allows, a number is
//! a positive whole number.

use std::sync::Arc;

use pencere::Options;
use serde::{Deserialize, Serialize};

use super::{Failure, call};
use crate::github::validate;
use crate::model::detail::{DiscussionDetail, IssueDetail, PullDetail};
use crate::model::diff::FileDiff;
use crate::session::Session;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Which {
    pub(super) repo: String,
    pub(super) number: u64,
}

pub(super) fn which(params: &Which) -> Result<(), Failure> {
    if validate::repo(&params.repo).is_none() {
        return Err(Failure::BadParams(format!(
            "repo is {:?}: an owner and a name, owner/name",
            params.repo
        )));
    }
    if params.number == 0 || params.number > 999_999_999_999 {
        return Err(Failure::BadParams(format!(
            "number is {}: a number is 1 or more",
            params.number
        )));
    }
    Ok(())
}

fn pull(session: &Session, params: Which) -> Result<PullDetail, Failure> {
    which(&params)?;
    session
        .pull(&params.repo, params.number)
        .map_err(Failure::Unavailable)
}

fn issue(session: &Session, params: Which) -> Result<IssueDetail, Failure> {
    which(&params)?;
    session
        .issue(&params.repo, params.number)
        .map_err(Failure::Unavailable)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Job {
    repo: String,
    job: u64,
}

#[derive(Serialize)]
struct Excerpt {
    lines: Vec<String>,
    more: bool,
}

fn discussion(session: &Session, params: Which) -> Result<DiscussionDetail, Failure> {
    which(&params)?;
    session
        .discussion(&params.repo, params.number)
        .map_err(Failure::Unavailable)
}

fn failure_log(session: &Session, params: Job) -> Result<Excerpt, Failure> {
    which(&Which {
        repo: params.repo.clone(),
        number: params.job,
    })?;
    let excerpt = session
        .failure_log(&params.repo, params.job)
        .map_err(Failure::Unavailable)?;
    Ok(Excerpt {
        lines: excerpt.lines,
        more: excerpt.more,
    })
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    repo: String,
    number: u64,
    /// The file's path in the pull request: it is looked for in GitHub's list, never an argument.
    path: String,
}

fn diff(session: &Session, params: Change) -> Result<FileDiff, Failure> {
    which(&Which {
        repo: params.repo.clone(),
        number: params.number,
    })?;
    if params.path.is_empty() || params.path.chars().count() > 1024 {
        return Err(Failure::BadParams(
            "path is 1 to 1024 characters".to_owned(),
        ));
    }
    session
        .file_diff(&params.repo, params.number, &params.path)
        .map_err(Failure::Unavailable)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

#[derive(Serialize)]
struct Folder {
    /// `owner/name` of the repository of the folder the pen was opened in, where it is on GitHub.
    repo: Option<String>,
}

fn folder_repo(session: &Session, _: Nothing) -> Result<Folder, Failure> {
    Ok(Folder {
        repo: session.folder_repo(),
    })
}

pub fn calls(options: Options, session: &Arc<Session>) -> Options {
    let options = call(options, session, "pull", pull);
    let options = call(options, session, "issue", issue);
    let options = call(options, session, "discussion", discussion);
    let options = call(options, session, "failure_log", failure_log);
    let options = call(options, session, "diff", diff);
    call(options, session, "folder_repo", folder_repo)
}
