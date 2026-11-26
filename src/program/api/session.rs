//! The calls about the session: `boot`, `view`, `refresh`, `sign_in`, `remember_list`, `remember_diff` and
//! `panel_width`.

use std::collections::HashMap;
use std::sync::Arc;

use pencere::Options;
use serde::{Deserialize, Serialize};

use super::lists::{Snapshot, search_snapshot, snapshot};
use super::{Failure, call};
use crate::session::{Kind, List, Session};
use crate::state::prefs;

/// The longest filter taken, in characters, and the most groups folded one way or the other.
const FILTER_MOST: usize = 200;
const FOLDS_MOST: usize = 64;
/// The longest words of a GitHub search taken, in characters.
const SEARCH_MOST: usize = 256;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Boot {
    version: &'static str,
    /// `gh` is there (`present`) or not (`missing`).
    gh: &'static str,
    /// The pen runs in a pane of bateri, where a pane for `gh auth login` and for an agent is made.
    in_bateri: bool,
    /// Why a pane cannot be made here, where it cannot.
    no_pane: Option<String>,
    /// How wide the person last left what stands beside the list, points.
    panel: Option<u32>,
    /// The list the person last looked at.
    list: Option<String>,
    /// How the diff of a file was last shown: `unified` or `split`; `null` until it was chosen.
    diff: Option<String>,
    /// What the last agent was started with, for the form of Work on.
    work: WorkPrefs,
    /// What the last issue was made with, for the form of a new one.
    new: NewPrefs,
}

#[derive(Serialize)]
struct NewPrefs {
    /// The repositories of the last issues, the latest first.
    repos: Vec<String>,
    /// Whether the last was assigned to the person; `null` until one was made.
    assign: Option<bool>,
}

#[derive(Serialize)]
struct WorkPrefs {
    agent: Option<String>,
    folder: Option<String>,
    place: Option<String>,
}

fn boot(session: &Session, _: Nothing) -> Result<Boot, Failure> {
    let here = session.gh_here();
    // `gh` and the person are asked for as the page opens, if `gh` is there.
    session.begin();
    let kept = session
        .paths
        .state
        .as_deref()
        .map(prefs::load)
        .unwrap_or_default();
    Ok(Boot {
        version: env!("CARGO_PKG_VERSION"),
        gh: if here { "present" } else { "missing" },
        in_bateri: session.setup().in_bateri,
        no_pane: session.setup().no_pane(),
        panel: kept.panel,
        list: kept.list,
        diff: kept.diff,
        work: WorkPrefs {
            agent: kept.agent,
            folder: kept.folder,
            place: kept.place,
        },
        new: NewPrefs {
            repos: kept.repos,
            assign: kept.assign,
        },
    })
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ViewParams {
    list: String,
    filter: Option<String>,
    /// The groups the person folded (`true`) or opened (`false`), by key; the rest are as they begin.
    folds: Option<HashMap<String, bool>>,
    /// The number of this call among the page's `view` calls.
    seq: Option<u64>,
    /// The person's day, `2026-11-24`, by their own clock.
    today: Option<String>,
    /// What `search` is a list of: the words and what they look for.
    search: Option<SearchParams>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchParams {
    /// `pulls` or `issues`.
    kind: String,
    query: String,
}

fn view(session: &Session, params: ViewParams) -> Result<Snapshot, Failure> {
    if params.list == "search" {
        return searched(session, params);
    }
    let Some(list) = List::parse(&params.list) else {
        return Err(Failure::BadParams(format!(
            "list is {:?}: mine, reviews, inbox or issues",
            params.list
        )));
    };
    let filter = params.filter.unwrap_or_default();
    if filter.chars().count() > FILTER_MOST {
        return Err(Failure::BadParams(format!(
            "filter is longer than {FILTER_MOST} characters"
        )));
    }
    let folds = params.folds.unwrap_or_default();
    if folds.len() > FOLDS_MOST {
        return Err(Failure::BadParams(format!(
            "folds names more than {FOLDS_MOST} groups"
        )));
    }
    // (The page numbers its `view` calls and takes the answer of the newest: calls run at the same
    // time and may end out of their order.)
    session.want(list);
    Ok(snapshot(
        session,
        list,
        &filter,
        &folds,
        params.today.as_deref(),
        params.seq,
    ))
}

/// The list of what GitHub found for words of the person's.
fn searched(session: &Session, params: ViewParams) -> Result<Snapshot, Failure> {
    let Some(search) = params.search else {
        return Err(Failure::BadParams(
            "search is needed where list is search".to_owned(),
        ));
    };
    let Some(kind) = Kind::parse(&search.kind) else {
        return Err(Failure::BadParams(format!(
            "kind is {:?}: pulls or issues",
            search.kind
        )));
    };
    let query = search.query.trim();
    if query.is_empty() || query.chars().count() > SEARCH_MOST {
        return Err(Failure::BadParams(format!(
            "query is 1 to {SEARCH_MOST} characters"
        )));
    }
    let filter = params.filter.unwrap_or_default();
    if filter.chars().count() > FILTER_MOST {
        return Err(Failure::BadParams(format!(
            "filter is longer than {FILTER_MOST} characters"
        )));
    }
    let folds = params.folds.unwrap_or_default();
    session.want_search(kind, query);
    Ok(search_snapshot(session, &filter, &folds, params.seq))
}

#[derive(Serialize)]
struct Done {}

fn refresh(session: &Session, _: Nothing) -> Result<Done, Failure> {
    session.refresh();
    Ok(Done {})
}

fn sign_in(session: &Session, _: Nothing) -> Result<Done, Failure> {
    session.sign_in().map_err(Failure::Unavailable)?;
    Ok(Done {})
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PanelWidth {
    width: u32,
}

/// Keeps how wide the person left what stands beside the list, for the next `boot`. Best effort: a
/// file that cannot be written is let be.
fn panel_width(session: &Session, params: PanelWidth) -> Result<Done, Failure> {
    if !(1..=prefs::PANEL_MOST).contains(&params.width) {
        return Err(Failure::BadParams(format!(
            "width is {}: a width is 1 to {} points",
            params.width,
            prefs::PANEL_MOST
        )));
    }
    if let Some(state) = session.paths.state.as_deref() {
        let _ = prefs::update(state, |kept| kept.panel = Some(params.width));
    }
    Ok(Done {})
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RememberList {
    list: String,
}

/// Keeps the list the person looks at, for the next `boot`.
fn remember_list(session: &Session, params: RememberList) -> Result<Done, Failure> {
    if List::parse(&params.list).is_none() {
        return Err(Failure::BadParams(format!(
            "list is {:?}: mine, reviews, inbox or issues",
            params.list
        )));
    }
    if let Some(state) = session.paths.state.as_deref() {
        let _ = prefs::update(state, |kept| kept.list = Some(params.list));
    }
    Ok(Done {})
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RememberDiff {
    diff: String,
}

/// Keeps how the diff of a file is shown, for the next `boot`.
fn remember_diff(session: &Session, params: RememberDiff) -> Result<Done, Failure> {
    if !matches!(params.diff.as_str(), "unified" | "split") {
        return Err(Failure::BadParams(format!(
            "diff is {:?}: unified or split",
            params.diff
        )));
    }
    if let Some(state) = session.paths.state.as_deref() {
        let _ = prefs::update(state, |kept| kept.diff = Some(params.diff));
    }
    Ok(Done {})
}

pub fn calls(options: Options, session: &Arc<Session>) -> Options {
    let options = call(options, session, "boot", boot);
    let options = call(options, session, "view", view);
    let options = call(options, session, "refresh", refresh);
    let options = call(options, session, "sign_in", sign_in);
    let options = call(options, session, "remember_list", remember_list);
    let options = call(options, session, "remember_diff", remember_diff);
    call(options, session, "panel_width", panel_width)
}
