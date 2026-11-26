//! Handing a pull request or an issue to an agent, and the panes of bateri that run an agent or the
//! person's sign-in. It takes and gives plain Rust values and knows nothing of the page.
//!
//! What it needs of the machine (the `PATH`, whether the pen runs in bateri, the folder it started
//! in) is read once, in `main.rs`, as a [`Setup`]; what it runs is run by a [`Runner`], so that a
//! test says what `bateri` answers without running it.
//!
//!   agents     which agents are installed, and the command that starts one
//!   branch     the check of the name of a branch
//!   handoff    the file of the pull request or the issue, and the prompt that names it
//!   bateri     the pane that runs the agent, and the wait for its end
//!   runner     the way a program is run

pub mod agents;
pub mod bateri;
pub mod branch;
pub mod handoff;
pub mod runner;

use std::path::{Path, PathBuf};

use agents::Agent;
use bateri::Place;
use runner::Runner;

/// What the machine says: where programs are, whether the pen runs in a pane of bateri, and the
/// folder it started in.
#[derive(Debug, Clone, Default)]
pub struct Setup {
    /// The directories of the `PATH`.
    pub path: Vec<PathBuf>,
    /// The pen runs in a pane of bateri, which is where a pane can be made: one of `PANE_ADDRESS` is
    /// set.
    pub in_bateri: bool,
    /// The folder the pen was started in.
    pub folder: Option<PathBuf>,
}

/// Whether `program` is a file that can be run in one of the directories of the `PATH`.
#[must_use]
pub fn on_path(path: &[PathBuf], program: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.iter().any(|dir| {
        std::fs::metadata(dir.join(program))
            .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
    })
}

/// The variables that hold the address of the pane the pen runs in: the first is in the shells
/// bateri holds on its own machine, the second is what `ssh` carries to a server, whose shells have
/// no other. bateri's own command takes either to know whose pane asks, so a pane on a server is
/// one too.
const PANE_ADDRESS: [&str; 2] = ["BATERI_TAB_URL", "LC_BATERI_TAB_URL"];

impl Setup {
    /// The setup of an environment, given the way to look a variable up and the folder.
    pub fn resolve(get: &dyn Fn(&str) -> Option<String>, folder: Option<PathBuf>) -> Self {
        let path = get("PATH")
            .map(|paths| {
                std::env::split_paths(&paths)
                    .filter(|p| !p.as_os_str().is_empty())
                    .collect()
            })
            .unwrap_or_default();
        Self {
            path,
            in_bateri: PANE_ADDRESS
                .iter()
                .any(|name| get(name).is_some_and(|url| !url.is_empty())),
            folder,
        }
    }

    /// Why a pane cannot be made here, or nothing.
    #[must_use]
    pub fn no_pane(&self) -> Option<String> {
        if !self.in_bateri {
            return Some("ghpen is not in a bateri pane, which is where a pane is made".to_owned());
        }
        if !on_path(&self.path, bateri::PROGRAM) {
            return Some("bateri is not in your PATH".to_owned());
        }
        None
    }

    /// Why no agent can be started here, or nothing: no pane, or no agent installed.
    #[must_use]
    pub fn unavailable(&self) -> Option<String> {
        if let Some(why) = self.no_pane() {
            return Some(why);
        }
        if agents::installed(&self.path).is_empty() {
            return Some(
                "No agent is installed: claude, codex or cursor-agent in your PATH".to_owned(),
            );
        }
        None
    }
}

/// Where the agent works.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Folder {
    /// The folder the pen was started in.
    Here,
    /// A new worktree, which the agent makes by the project's own rules, of the repository the work
    /// is in. The pen does not look: it asks `git` nothing.
    Worktree,
}

impl Folder {
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "here" => Some(Self::Here),
            "worktree" => Some(Self::Worktree),
            _ => None,
        }
    }

    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Here => "here",
            Self::Worktree => "worktree",
        }
    }
}

/// What is asked.
pub struct Request<'a> {
    /// The pull request or the issue, with what the file tells of it.
    pub item: &'a handoff::Item,
    pub agent: Agent,
    pub folder: Folder,
    pub place: Place,
    /// What the agent is asked to do with a pull request; none for an issue.
    pub task: Option<handoff::Task>,
    /// The repository of the work is not the one of the pen's folder.
    pub elsewhere: bool,
    /// What the person wrote for the agent, as [`handoff::words`] made it.
    pub words: Option<&'a str>,
}

/// What was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Started {
    pub pane: String,
    pub folder: PathBuf,
    pub context: PathBuf,
}

/// Why nothing was started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// It cannot be done from here: bateri or the agent is not there.
    Unavailable(String),
    /// It was tried, and failed.
    Failed(String),
}

/// What a start needs besides the request.
pub struct Env<'a> {
    pub setup: &'a Setup,
    pub runner: &'a dyn Runner,
    /// Where the files of what is handed over are kept.
    pub state: Option<&'a Path>,
    /// Now, seconds since the epoch.
    pub now: u64,
}

/// Hands the pull request or the issue to the agent: writes the file and makes the pane that runs the
/// agent, in the pen's folder. A new worktree is the agent's to make: the prompt asks it for one.
///
/// # Errors
///
/// Why it could not be done.
pub fn start(env: &Env<'_>, request: &Request<'_>) -> Result<Started, Refused> {
    if let Some(why) = env.setup.unavailable() {
        return Err(Refused::Unavailable(why));
    }
    if !agents::installed(&env.setup.path).contains(&request.agent) {
        return Err(Refused::Unavailable(format!(
            "{} is not installed: {} is not in your PATH",
            request.agent.name(),
            request.agent.program()
        )));
    }
    let item = request.item;
    let here = env.setup.folder.clone().ok_or_else(|| {
        Refused::Failed("the folder the pen was started in is not known".to_owned())
    })?;
    let state = env
        .state
        .ok_or_else(|| Refused::Failed("there is no folder to keep the file in".to_owned()))?;
    let context = handoff::write(state, &handoff::stamp(env.now), item)
        .map_err(|why| Refused::Failed(format!("the file could not be written: {why}")))?;
    let plan = handoff::Plan {
        kind: item.kind,
        repo: &item.repo,
        number: item.number,
        task: request.task,
        worktree: request.folder == Folder::Worktree,
        elsewhere: request.elsewhere,
    };
    let prompt = handoff::prompt(&context, &plan, request.words);
    // Claude's session is named for the item by its reference, which was checked (`validate`): the title
    // and the rest of what others wrote are in the file, not in a command line.
    let reference = item.reference();
    let name = Some(reference.as_str());
    let pane = bateri::launch(
        env.runner,
        request.place,
        &here,
        &reference,
        &request.agent.command(name, &prompt),
    )
    .map_err(|no| {
        // Nothing runs there, so the file made for it goes. (Where a pane may be there, it is left what
        // it runs on.)
        if !no.maybe {
            handoff::discard(&context);
        }
        Refused::Failed(no.why)
    })?;
    Ok(Started {
        pane,
        folder: here,
        context,
    })
}

/// An agent at work, as bateri's list says it: a pane of this machine whose program has not ended, is
/// one of the agents and is named (its own name, or its tab's) as `start` names it: the reference of
/// the pull request or the issue it works on.
#[derive(Debug, Clone, Copy)]
pub struct AtWork<'a> {
    pub agent: Agent,
    /// The name of the pane: `acme/api#231`.
    pub label: &'a str,
    pub terminal: &'a bateri::Terminal,
}

/// The agents at work in `terminals`, in the order they were started (the ones bateri does not say it
/// of first): of two on one item, the mark is of the one started last. The page and the command line
/// find them by this one rule.
#[must_use]
pub fn at_work(terminals: &[bateri::Terminal]) -> Vec<AtWork<'_>> {
    let mut found: Vec<AtWork<'_>> = terminals
        .iter()
        .filter(|terminal| terminal.running && bateri::is_pane(&terminal.id))
        .filter_map(|terminal| {
            Some(AtWork {
                agent: terminal.program.as_deref().and_then(Agent::by_program)?,
                label: terminal.label.as_deref()?,
                terminal,
            })
        })
        .collect();
    found.sort_by_key(|one| one.terminal.started);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(vars: &[(&str, &str)]) -> Setup {
        let vars: Vec<(String, String)> = vars
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        Setup::resolve(
            &|name| vars.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()),
            None,
        )
    }

    #[test]
    fn the_pen_is_in_bateri_where_either_address_is_set() {
        assert!(!setup(&[]).in_bateri);
        assert!(setup(&[("BATERI_TAB_URL", "bateri://t")]).in_bateri);
        assert!(setup(&[("LC_BATERI_TAB_URL", "bateri://t")]).in_bateri);
        assert!(!setup(&[("BATERI_TAB_URL", "")]).in_bateri);
        assert!(setup(&[]).no_pane().is_some());
    }
}
