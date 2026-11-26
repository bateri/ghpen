//! Work on: what can be chosen to start an agent (`work_options`), the start itself (`work_start`: the
//! file of the pull request or the issue, the prompt, the pane of bateri) and the way to the pane of an
//! agent at work (`go_to_agent`). The agents at work are in the topic `lists`.

use std::path::Path;
use std::sync::Arc;

use pencere::Options;
use serde::{Deserialize, Serialize};

use super::{Failure, call};
use crate::github::validate;
use crate::model::detail::{IssueDetail, PullDetail};
use crate::session::Session;
use crate::state::prefs;
use crate::work::agents::{self, Agent};
use crate::work::bateri::Place;
use crate::work::handoff::{self, Failure as Failed, Item, Kind, Talk, Task, Thread};
use crate::work::{Env, Folder, Refused, Request};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

#[derive(Serialize)]
struct AgentMessage {
    id: &'static str,
    name: &'static str,
}

#[derive(Serialize)]
struct FolderMessage {
    /// The name of the folder the pen began in.
    name: Option<String>,
    /// The repository of GitHub's that folder is, where it is one.
    repo: Option<String>,
}

#[derive(Serialize)]
struct OptionsMessage {
    /// The agents installed, in the order the form lists them.
    agents: Vec<AgentMessage>,
    /// Why nothing can be started here, where it cannot.
    unavailable: Option<String>,
    folder: FolderMessage,
}

fn options(session: &Session, _: Nothing) -> Result<OptionsMessage, Failure> {
    let setup = session.setup();
    let name = setup
        .folder
        .as_deref()
        .and_then(Path::file_name)
        .map(|name| name.to_string_lossy().into_owned());
    Ok(OptionsMessage {
        agents: agents::installed(&setup.path)
            .into_iter()
            .map(|agent| AgentMessage {
                id: agent.id(),
                name: agent.name(),
            })
            .collect(),
        unavailable: setup.unavailable(),
        folder: FolderMessage {
            name,
            repo: session.folder_repo(),
        },
    })
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Hand {
    repo: String,
    number: u64,
    /// `pull` or `issue`.
    kind: String,
    agent: String,
    /// `here` or `worktree`.
    folder: String,
    /// `split` or `tab`.
    place: String,
    /// What to do with a pull request: `fix-checks`, `conflicts`, `comments`, `review` or `continue`.
    task: Option<String>,
    /// What the person wrote for the agent.
    prompt: Option<String>,
}

#[derive(Serialize)]
struct StartedMessage {
    pane: String,
    context: String,
}

/// The most checks whose logs go in the file (all that failed are named).
const LOGS_MOST: usize = 3;

fn talk_of(entries: &[crate::model::detail::Entry]) -> Vec<Talk> {
    entries
        .iter()
        .map(|entry| Talk {
            author: entry.author.clone(),
            at: entry.at.clone(),
            what: entry.state.unwrap_or("comment").to_owned(),
            body: entry.body.clone(),
        })
        .collect()
}

fn item_of_pull(session: &Session, detail: &PullDetail) -> Item {
    // The lines of each check that failed, where its log can be read; what an older status says of
    // itself where it has no log.
    let failures: Vec<Failed> = detail
        .checks
        .rows
        .iter()
        .filter(|row| row.state == "fail")
        .enumerate()
        .map(|(index, row)| {
            // (Every check that failed is named; the logs asked for are the first few.)
            let lines = match row.job {
                Some(job) if index < LOGS_MOST => session
                    .failure_log(&detail.repo, job)
                    .map(|excerpt| excerpt.lines)
                    .unwrap_or_default(),
                Some(_) => Vec::new(),
                None if !row.says.is_empty() => vec![row.says.clone()],
                None => Vec::new(),
            };
            Failed {
                name: row.name.clone(),
                lines,
            }
        })
        .collect();
    // (Where the conversations cannot be had the file goes without them: the rest is still a start.)
    let threads: Vec<Thread> = session
        .threads(&detail.repo, detail.number)
        .unwrap_or_default();
    Item {
        kind: Kind::Pull,
        repo: detail.repo.clone(),
        number: detail.number,
        title: detail.title.clone(),
        url: detail.url.clone(),
        author: detail.author.clone(),
        branches: Some((detail.head.clone(), detail.base.clone())),
        merge: Some(detail.merge.clone()),
        body: detail.body.clone(),
        failures,
        threads,
        files: detail
            .files
            .iter()
            .map(|file| {
                (
                    file.path.clone(),
                    file.status.clone(),
                    file.additions,
                    file.deletions,
                )
            })
            .collect(),
        talk: talk_of(&detail.conversation),
    }
}

fn item_of_issue(detail: &IssueDetail) -> Item {
    Item {
        kind: Kind::Issue,
        repo: detail.repo.clone(),
        number: detail.number,
        title: detail.title.clone(),
        url: detail.url.clone(),
        author: detail.author.clone(),
        branches: None,
        merge: None,
        body: detail.body.clone(),
        failures: Vec::new(),
        threads: Vec::new(),
        files: Vec::new(),
        talk: talk_of(&detail.conversation),
    }
}

fn start(session: &Session, params: Hand) -> Result<StartedMessage, Failure> {
    if validate::repo(&params.repo).is_none() || params.number == 0 {
        return Err(Failure::BadParams(format!(
            "{}#{} is not a pull request or an issue",
            params.repo, params.number
        )));
    }
    let bad = |what: &str, word: &str, ones: &str| {
        Failure::BadParams(format!("{what} is {word:?}: {ones}"))
    };
    let kind = match params.kind.as_str() {
        "pull" => Kind::Pull,
        "issue" => Kind::Issue,
        other => return Err(bad("kind", other, "pull or issue")),
    };
    let agent = Agent::parse(&params.agent)
        .ok_or_else(|| bad("agent", &params.agent, "claude, codex or cursor"))?;
    let folder = Folder::parse(&params.folder)
        .ok_or_else(|| bad("folder", &params.folder, "here or worktree"))?;
    let place =
        Place::parse(&params.place).ok_or_else(|| bad("place", &params.place, "split or tab"))?;
    let task = match params.task.as_deref() {
        None => None,
        Some(word) => Some(Task::parse(word).ok_or_else(|| {
            bad(
                "task",
                word,
                "fix-checks, conflicts, comments, review or continue",
            )
        })?),
    };
    let words =
        handoff::words(params.prompt.as_deref().unwrap_or_default()).map_err(Failure::BadParams)?;
    if let Some(why) = session.setup().unavailable() {
        return Err(Failure::Unavailable(why));
    }
    let item = match kind {
        Kind::Pull => item_of_pull(
            session,
            &session
                .pull(&params.repo, params.number)
                .map_err(Failure::Unavailable)?,
        ),
        Kind::Issue => item_of_issue(
            &session
                .issue(&params.repo, params.number)
                .map_err(Failure::Unavailable)?,
        ),
    };
    // Whether the work is in the repository of the pen's folder: where it is not (or where that is not
    // known), the agent finds the repository or takes it, and "this folder" is not one to work in.
    let here = session.folder_repo();
    let elsewhere = !here
        .as_deref()
        .is_some_and(|here| here.eq_ignore_ascii_case(&item.repo));
    if folder == Folder::Here && elsewhere {
        return Err(Failure::Unavailable(match here {
            Some(here) => format!("This folder holds {here}, not {}", item.repo),
            None => format!(
                "This folder is not a repository of GitHub's, and {} is",
                item.repo
            ),
        }));
    }
    let state = session.paths.state.as_deref();
    let started = crate::work::start(
        &Env {
            setup: session.setup(),
            runner: session.runner(),
            state,
            now: session.now(),
        },
        &Request {
            item: &item,
            agent,
            folder,
            place,
            task: if kind == Kind::Pull { task } else { None },
            elsewhere,
            words: words.as_deref(),
        },
    )
    .map_err(|refused| match refused {
        Refused::Unavailable(words) | Refused::Failed(words) => Failure::Unavailable(words),
    })?;
    session.started(
        &item.reference(),
        agent.name(),
        &started.pane,
        &started.context,
    );
    if let Some(state) = state {
        // (What the person chose is kept for the next form, and the files of runs long past are put
        // away; neither is worth failing a start for.)
        let _ = prefs::update(state, |kept| {
            kept.agent = Some(agent.id().to_owned());
            kept.folder = Some(folder.id().to_owned());
            kept.place = Some(params.place);
        });
        session.tidy();
    }
    Ok(StartedMessage {
        pane: started.pane,
        context: started.context.display().to_string(),
    })
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GoTo {
    /// The reference of what the agent works on: `acme/api#231`.
    id: String,
}

#[derive(Serialize)]
struct Went {}

fn go_to_agent(session: &Session, params: GoTo) -> Result<Went, Failure> {
    session
        .go_to_agent(&params.id)
        .map(|()| Went {})
        .map_err(Failure::Unavailable)
}

pub fn calls(options_: Options, session: &Arc<Session>) -> Options {
    let options_ = call(options_, session, "work_options", options);
    let options_ = call(options_, session, "work_start", start);
    call(options_, session, "go_to_agent", go_to_agent)
}
