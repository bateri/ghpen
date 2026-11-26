//! What GitHub answers, read into the model: the lists of pull requests and issues (GraphQL) and the
//! notifications (REST).

use serde::Deserialize;
use serde_json::Value;

use super::Problem;
use crate::model::issue::{Issue, Label};
use crate::model::note::{Note, Subject};
use crate::model::pull::{CheckCount, Checks, Merge, Pull, Review, State};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Named {
    name_with_owner: String,
}

#[derive(Debug, Deserialize)]
struct Actor {
    login: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Count {
    total_count: usize,
}

#[derive(Debug, Deserialize)]
struct Contexts {
    #[serde(default)]
    nodes: Vec<Option<RawContext>>,
}

#[derive(Debug, Deserialize)]
struct Rollup {
    state: Option<String>,
    contexts: Option<Contexts>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "__typename")]
enum RawContext {
    CheckRun {
        status: Option<String>,
        conclusion: Option<String>,
    },
    StatusContext {
        state: Option<String>,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPull {
    id: String,
    number: u64,
    title: String,
    url: String,
    is_draft: bool,
    state: String,
    mergeable: Option<String>,
    review_decision: Option<String>,
    created_at: String,
    updated_at: String,
    #[serde(default)]
    head_ref_name: String,
    #[serde(default)]
    base_ref_name: String,
    #[serde(default)]
    author_association: String,
    repository: Named,
    author: Option<Actor>,
    review_requests: Option<Count>,
    status_check_rollup: Option<Rollup>,
}

#[derive(Debug, Deserialize)]
struct Search {
    #[serde(default)]
    nodes: Vec<Value>,
}

fn pulls_of(search: &Search) -> Result<Vec<Pull>, Problem> {
    let mut pulls = Vec::new();
    for node in &search.nodes {
        // A hit that is not a pull request, or one the person may not see, is an empty object or null.
        if node.get("number").is_none() {
            continue;
        }
        let raw: RawPull = serde_json::from_value(node.clone()).map_err(|why| {
            Problem::Failed(format!(
                "GitHub told a pull request in a form this pen does not read: {why}"
            ))
        })?;
        pulls.push(pull_of(raw));
    }
    Ok(pulls)
}

fn checks_of(rollup: Option<&Rollup>) -> CheckCount {
    let Some(rollup) = rollup else {
        return CheckCount::default();
    };
    let mut count = CheckCount::default();
    for context in rollup
        .contexts
        .iter()
        .flat_map(|c| c.nodes.iter().flatten())
    {
        match context {
            RawContext::CheckRun { status, conclusion } => {
                if status.as_deref() != Some("COMPLETED") {
                    count.running += 1;
                } else {
                    match conclusion.as_deref() {
                        Some("SUCCESS") => count.passed += 1,
                        Some("SKIPPED" | "NEUTRAL") => count.skipped += 1,
                        _ => count.failed += 1,
                    }
                }
            }
            RawContext::StatusContext { state } => match state.as_deref() {
                Some("SUCCESS") => count.passed += 1,
                Some("PENDING" | "EXPECTED") => count.running += 1,
                _ => count.failed += 1,
            },
            RawContext::Other => {}
        }
    }
    // What the rollup says together decides the state; the counts say how many of each kind.
    count.state = match rollup.state.as_deref() {
        Some("SUCCESS") => Checks::Pass,
        Some("FAILURE" | "ERROR") => Checks::Fail,
        Some("PENDING" | "EXPECTED") => Checks::Running,
        _ => Checks::None,
    };
    if count.state == Checks::Fail && count.failed == 0 {
        count.failed = 1;
    }
    count
}

fn pull_of(raw: RawPull) -> Pull {
    let checks = checks_of(raw.status_check_rollup.as_ref());
    Pull {
        node_id: raw.id,
        repo: raw.repository.name_with_owner,
        number: raw.number,
        title: raw.title,
        url: raw.url,
        draft: raw.is_draft,
        state: match raw.state.as_str() {
            "MERGED" => State::Merged,
            "CLOSED" => State::Closed,
            _ => State::Open,
        },
        author: raw
            .author
            .map_or_else(|| "ghost".to_owned(), |actor| actor.login),
        head: raw.head_ref_name,
        base: raw.base_ref_name,
        created_at: raw.created_at,
        updated_at: raw.updated_at,
        merge: match raw.mergeable.as_deref() {
            Some("MERGEABLE") => Merge::Clean,
            Some("CONFLICTING") => Merge::Conflicting,
            _ => Merge::Unknown,
        },
        review: match raw.review_decision.as_deref() {
            Some("APPROVED") => Review::Approved,
            Some("CHANGES_REQUESTED") => Review::Changes,
            Some("REVIEW_REQUIRED") => Review::Required,
            _ => Review::None,
        },
        requested: raw.review_requests.map_or(0, |count| count.total_count),
        checks,
        association: raw.author_association,
    }
}

#[derive(Debug, Deserialize)]
struct MyPullsData {
    open: Search,
    merged: Search,
    closed: Search,
}

/// My pull requests as GitHub told them: the open ones, and those merged and closed lately.
pub struct Mine {
    pub open: Vec<Pull>,
    pub merged: Vec<Pull>,
    pub closed: Vec<Pull>,
}

/// # Errors
///
/// GitHub told what is not read.
pub fn mine(data: &Value) -> Result<Mine, Problem> {
    let data: MyPullsData = from(data)?;
    Ok(Mine {
        open: pulls_of(&data.open)?,
        merged: pulls_of(&data.merged)?,
        closed: pulls_of(&data.closed)?,
    })
}

#[derive(Debug, Deserialize)]
struct MyOpenData {
    open: Search,
}

/// My open pull requests as GitHub told them, asked for alone (`queries::my_open`).
///
/// # Errors
///
/// GitHub told what is not read.
pub fn mine_open(data: &Value) -> Result<Vec<Pull>, Problem> {
    let data: MyOpenData = from(data)?;
    pulls_of(&data.open)
}

#[derive(Debug, Deserialize)]
struct SearchData {
    search: Search,
}

/// The pull requests a search found.
///
/// # Errors
///
/// GitHub told what is not read.
pub fn found_pulls(data: &Value) -> Result<Vec<Pull>, Problem> {
    let data: SearchData = from(data)?;
    pulls_of(&data.search)
}

#[derive(Debug, Deserialize)]
struct ReviewData {
    direct: Search,
    teams: Search,
    reviewed: Search,
}

/// The pull requests of Reviews.
pub struct Reviewing {
    pub direct: Vec<Pull>,
    pub teams: Vec<Pull>,
    pub reviewed: Vec<Pull>,
}

/// # Errors
///
/// GitHub told what is not read.
pub fn reviewing(data: &Value) -> Result<Reviewing, Problem> {
    let data: ReviewData = from(data)?;
    Ok(Reviewing {
        direct: pulls_of(&data.direct)?,
        teams: pulls_of(&data.teams)?,
        reviewed: pulls_of(&data.reviewed)?,
    })
}

#[derive(Debug, Deserialize)]
struct RawLabels {
    #[serde(default)]
    nodes: Vec<Option<RawLabel>>,
}

#[derive(Debug, Deserialize)]
struct RawLabel {
    name: String,
    #[serde(default)]
    color: String,
}

#[derive(Debug, Deserialize)]
struct RawStatus {
    name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawIssue {
    id: String,
    number: u64,
    title: String,
    url: String,
    updated_at: String,
    #[serde(default)]
    closed: bool,
    repository: Named,
    labels: Option<RawLabels>,
    status: Option<RawStatus>,
}

#[derive(Debug, Deserialize)]
struct MyIssuesData {
    search: Search,
    /// The ones closed lately, where they were asked for.
    #[serde(default)]
    closed: Option<Search>,
}

/// # Errors
///
/// GitHub told what is not read.
pub fn issues(data: &Value) -> Result<Vec<Issue>, Problem> {
    let data: MyIssuesData = from(data)?;
    let mut issues = Vec::new();
    let nodes = data
        .search
        .nodes
        .iter()
        .chain(data.closed.iter().flat_map(|closed| &closed.nodes));
    for node in nodes {
        if node.get("number").is_none() {
            continue;
        }
        let raw: RawIssue = serde_json::from_value(node.clone()).map_err(|why| {
            Problem::Failed(format!(
                "GitHub told an issue in a form this pen does not read: {why}"
            ))
        })?;
        issues.push(Issue {
            node_id: raw.id,
            repo: raw.repository.name_with_owner,
            number: raw.number,
            title: raw.title,
            url: raw.url,
            updated_at: raw.updated_at,
            closed: raw.closed,
            labels: raw
                .labels
                .into_iter()
                .flat_map(|labels| labels.nodes.into_iter().flatten())
                .map(|label| Label {
                    name: label.name,
                    color: label.color,
                })
                .collect(),
            status: raw.status.map(|status| status.name),
        });
    }
    Ok(issues)
}

#[derive(Debug, Deserialize)]
struct Viewer {
    viewer: Me,
}

#[derive(Debug, Deserialize)]
struct Me {
    login: String,
    /// Left out where an answer has none (an older stand-in): assigning is then not possible.
    #[serde(default)]
    id: Option<String>,
}

/// The login of the person `gh` is signed in as, and GitHub's id of them.
///
/// # Errors
///
/// GitHub told what is not read.
pub fn viewer(data: &Value) -> Result<(String, Option<String>), Problem> {
    let data: Viewer = from(data)?;
    Ok((data.viewer.login, data.viewer.id))
}

#[derive(Debug, Deserialize)]
struct RawNote {
    id: String,
    unread: bool,
    reason: String,
    updated_at: String,
    repository: RawRepo,
    subject: RawSubject,
}

#[derive(Debug, Deserialize)]
struct RawRepo {
    full_name: String,
}

#[derive(Debug, Deserialize)]
struct RawSubject {
    title: String,
    url: Option<String>,
    #[serde(rename = "type")]
    kind: String,
}

/// The notifications of `gh api notifications`.
///
/// # Errors
///
/// What GitHub said is not a list of notifications.
pub fn notes(text: &str) -> Result<Vec<Note>, Problem> {
    let raws: Vec<RawNote> = serde_json::from_str(text).map_err(|why| {
        Problem::Failed(format!(
            "GitHub told the notifications in a form this pen does not read: {why}"
        ))
    })?;
    Ok(raws
        .into_iter()
        .map(|raw| {
            let api_url = raw.subject.url.unwrap_or_default();
            let number = api_url
                .rsplit('/')
                .next()
                .and_then(crate::github::validate::number);
            Note {
                id: raw.id,
                unread: raw.unread,
                reason: raw.reason,
                updated_at: raw.updated_at,
                repo: raw.repository.full_name,
                subject: Subject::of(&raw.subject.kind),
                title: raw.subject.title,
                api_url,
                number,
            }
        })
        .collect())
}

fn from<T: serde::de::DeserializeOwned>(data: &Value) -> Result<T, Problem> {
    serde_json::from_value(data.clone()).map_err(|why| {
        Problem::Failed(format!(
            "GitHub answered in a form this pen does not read: {why}"
        ))
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn node(state: Option<&str>, contexts: Value) -> Value {
        json!({
            "id": "PR_1", "number": 231, "title": "Add limits", "url": "https://github.com/acme/api/pull/231",
            "isDraft": false, "state": "OPEN", "mergeable": "MERGEABLE", "mergeStateStatus": "BLOCKED",
            "reviewDecision": "CHANGES_REQUESTED", "createdAt": "2026-11-01T10:00:00Z", "updatedAt": "2026-11-09T10:00:00Z",
            "headRefName": "ada/limits", "baseRefName": "main", "authorAssociation": "MEMBER",
            "repository": { "nameWithOwner": "acme/api" }, "author": { "login": "ada" },
            "reviewRequests": { "totalCount": 0 },
            "statusCheckRollup": state.map(|state| json!({ "state": state, "contexts": { "nodes": contexts } }))
        })
    }

    #[test]
    fn the_checks_of_a_pull_request_are_counted_by_kind() {
        let contexts = json!([
            { "__typename": "CheckRun", "name": "test", "status": "COMPLETED", "conclusion": "FAILURE" },
            { "__typename": "CheckRun", "name": "lint", "status": "COMPLETED", "conclusion": "SUCCESS" },
            { "__typename": "CheckRun", "name": "docs", "status": "COMPLETED", "conclusion": "SKIPPED" },
            { "__typename": "CheckRun", "name": "deploy", "status": "IN_PROGRESS", "conclusion": null },
            { "__typename": "StatusContext", "context": "ci/legacy", "state": "SUCCESS" },
            { "__typename": "Surprise" }
        ]);
        let search = Search {
            nodes: vec![node(Some("FAILURE"), contexts)],
        };
        let pulls = pulls_of(&search).unwrap();
        let checks = pulls[0].checks;
        assert_eq!(checks.state, Checks::Fail);
        assert_eq!(
            (checks.failed, checks.running, checks.passed, checks.skipped),
            (1, 1, 2, 1)
        );
        assert_eq!(pulls[0].review, Review::Changes);
        assert_eq!(pulls[0].merge, Merge::Clean);
        assert_eq!(pulls[0].repo, "acme/api");
    }

    #[test]
    fn a_pull_request_with_no_rollup_has_no_checks_and_an_empty_hit_is_left_out() {
        let search = Search {
            nodes: vec![json!({}), node(None, json!([])), Value::Null],
        };
        let pulls = pulls_of(&search).unwrap();
        assert_eq!(pulls.len(), 1);
        assert_eq!(pulls[0].checks.state, Checks::None);
    }

    #[test]
    fn the_notifications_of_the_rest_api_are_read() {
        let text = r#"[{"id":"77","unread":true,"reason":"review_requested","updated_at":"2026-11-10T09:00:00Z",
            "repository":{"full_name":"acme/api"},
            "subject":{"title":"Stream the export","url":"https://api.github.com/repos/acme/api/pulls/235","type":"PullRequest"}},
            {"id":"78","unread":false,"reason":"subscribed","updated_at":"2026-11-08T09:00:00Z",
            "repository":{"full_name":"acme/cli"},
            "subject":{"title":"v3.0.0-rc.1","url":null,"type":"Release"}}]"#;
        let notes = notes(text).unwrap();
        assert_eq!(notes[0].number, Some(235));
        assert_eq!(notes[0].subject, Subject::Pull);
        assert!(notes[0].unread);
        assert_eq!(notes[1].number, None);
        assert_eq!(notes[1].subject, Subject::Release);
        assert!(super::notes("{}").is_err());
    }
}
