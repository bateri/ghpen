//! A new issue: what the form is told of a repository (`new_options`) and the issue itself
//! (`create_issue`: one write, once; `github/write.rs` is the door and `session.rs` what is done where
//! its answer is lost). The repositories the person made issues in last, and whether the last was
//! theirs, are kept for the next form.

use std::sync::Arc;

use pencere::Options;
use serde::{Deserialize, Serialize};

use super::{Failure, call};
use crate::github::validate;
use crate::github::write::Write;
use crate::session::{Session, WriteError};
use crate::state::prefs;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Which {
    /// `owner/name`.
    repo: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TemplateMessage {
    name: String,
    title: String,
    about: String,
    body: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OptionsMessage {
    repo: String,
    /// GitHub's id of the repository: what `create_issue` is told.
    id: String,
    /// Why no issue can be made there, where none can.
    why_not: Option<&'static str>,
    templates: Vec<TemplateMessage>,
}

fn options(session: &Session, params: Which) -> Result<OptionsMessage, Failure> {
    if validate::repo(&params.repo).is_none() {
        return Err(Failure::BadParams(format!(
            "repo is {:?}: owner/name",
            params.repo
        )));
    }
    let found = session
        .new_options(&params.repo)
        .map_err(Failure::Unavailable)?;
    Ok(OptionsMessage {
        why_not: found.why_not(),
        repo: found.repo,
        id: found.id,
        templates: found
            .templates
            .into_iter()
            .map(|template| TemplateMessage {
                name: template.name,
                title: template.title,
                about: template.about,
                body: template.body,
            })
            .collect(),
    })
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Create {
    /// `owner/name`, and its node id as `new_options` told it.
    repo: String,
    repo_id: String,
    title: String,
    /// What the person wrote; may be empty.
    body: String,
    /// Whether the person themselves is put on it.
    assign: bool,
    /// The name of one of the repository's issue templates.
    template: Option<String>,
    /// The node id of the issue it is to be under (its `nodeId`): the repository is the parent's.
    parent: Option<String>,
}

#[derive(Serialize)]
struct Made {
    id: String,
    repo: String,
    number: u64,
    title: String,
    url: String,
}

fn create_issue(session: &Session, params: Create) -> Result<Made, Failure> {
    if validate::repo(&params.repo).is_none() {
        return Err(Failure::BadParams(format!(
            "repo is {:?}: owner/name",
            params.repo
        )));
    }
    let person = if params.assign {
        Some(session.person_id().ok_or_else(|| {
            Failure::Unavailable(
                "GitHub has not said who you are yet; try again in a moment".to_owned(),
            )
        })?)
    } else {
        None
    };
    let write = Write::CreateIssue {
        repo: &params.repo_id,
        title: &params.title,
        body: &params.body,
        assignee: person.as_deref(),
        template: params.template.as_deref(),
        parent: params.parent.as_deref(),
    };
    let created = session
        .create_issue(&params.repo, &write, &params.title, params.assign)
        .map_err(|why| match why {
            WriteError::Bad(words) => Failure::BadParams(words),
            WriteError::Refused(words) => Failure::Unavailable(words),
            WriteError::Lost(words) => Failure::Lost(words),
        })?;
    // (The repository as GitHub spells it, which the person may not have typed.)
    let repo = crate::github::create::repo_of(&created.url).unwrap_or(params.repo);
    // (What the next form begins with: best effort, as the other things kept.)
    if let Some(state) = session.paths.state.as_deref() {
        let _ = prefs::update(state, |kept| {
            prefs::put_first(&mut kept.repos, &repo);
            kept.assign = Some(params.assign);
        });
    }
    Ok(Made {
        id: created.id,
        repo,
        number: created.number,
        title: created.title,
        url: created.url,
    })
}

pub fn calls(options_: Options, session: &Arc<Session>) -> Options {
    let options_ = call(options_, session, "new_options", options);
    call(options_, session, "create_issue", create_issue)
}
