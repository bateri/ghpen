//! What is asked of GitHub around an issue that is to be made (the write itself is in `write.rs`): what
//! the repository says of itself, for the form, and, where the answer to the write was lost, whether the
//! issue is there all the same.

use serde_json::{Value, json};

use super::write::TITLE_MOST;
use super::{Client, Problem, validate};
use crate::model::detail::cut;
use crate::model::new::{Created, Options, Template};

/// What the form is told of a repository: its id, whether it takes issues, and its templates.
const OPTIONS: &str = "query NewIssue($owner: String!, $name: String!) { \
repository(owner: $owner, name: $name) { id nameWithOwner hasIssuesEnabled isArchived \
issueTemplates { name title about body } } }";

/// Whether the person may open an issue there: asked on its own, and a failure of it leaves the choice to
/// GitHub's answer to the write.
const CAN: &str = "query NewIssueCan($owner: String!, $name: String!) { \
repository(owner: $owner, name: $name) { viewerCanCreateIssues } }";

/// The issues the person opened in a repository lately, newest first: what a write whose answer was lost
/// is looked for among.
const CREATED: &str = "query CreatedIssues($owner: String!, $name: String!, $login: String!, $since: DateTime!) { \
repository(owner: $owner, name: $name) { issues(first: 10, orderBy: { field: CREATED_AT, direction: DESC }, \
filterBy: { createdBy: $login, since: $since }) { nodes { id number title url createdAt } } } }";

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// The most templates and the most characters of the words of one that the form is told: what a
/// repository says of itself is not trusted to be small.
const TEMPLATES_MOST: usize = 20;
const TEMPLATE_BODY_MOST: usize = 8_000;

/// The text under `key`, cut to `most` characters.
fn short(value: &Value, key: &str, most: usize) -> String {
    cut(&text(value, key), most).0
}

/// What `NewIssue` told, as options; `asked` is the `owner/name` it was asked of.
///
/// # Errors
///
/// Where the repository is not there to be seen.
pub fn read_options(data: &Value, asked: &str) -> Result<Options, Problem> {
    let Some(repository) = data
        .get("repository")
        .filter(|repository| !repository.is_null())
    else {
        return Err(Problem::Failed(
            "GitHub has no such repository, or you cannot see it".to_owned(),
        ));
    };
    let id = text(repository, "id");
    if validate::node_id(&id).is_none() {
        return Err(Problem::Failed(
            "GitHub did not say what the repository is".to_owned(),
        ));
    }
    let templates = repository
        .get("issueTemplates")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|template| !template.is_null())
        .map(|template| Template {
            name: short(template, "name", TITLE_MOST),
            title: short(template, "title", TITLE_MOST),
            about: short(template, "about", TITLE_MOST),
            body: short(template, "body", TEMPLATE_BODY_MOST),
        })
        .filter(|template| !template.name.is_empty())
        .take(TEMPLATES_MOST)
        .collect();
    let name = text(repository, "nameWithOwner");
    Ok(Options {
        repo: if name.is_empty() {
            asked.to_owned()
        } else {
            name
        },
        id,
        issues_enabled: repository
            .get("hasIssuesEnabled")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        archived: repository.get("isArchived").and_then(Value::as_bool) == Some(true),
        can_create: None,
        templates,
    })
}

/// The issue a `createIssue` answered with, from its `data`.
#[must_use]
pub fn read_created(data: &Value) -> Option<Created> {
    let issue = data.get("createIssue")?.get("issue")?;
    created_of(issue)
}

fn created_of(issue: &Value) -> Option<Created> {
    let id = text(issue, "id");
    let url = text(issue, "url");
    let number = issue.get("number").and_then(Value::as_u64)?;
    (validate::node_id(&id).is_some() && url.starts_with("https://") && number > 0).then(|| {
        Created {
            id,
            number,
            title: text(issue, "title"),
            url,
        }
    })
}

/// The repository (`owner/name`, as GitHub spells it) an issue is in, from its address: where the
/// person typed it in other letters than GitHub's, the address is the one that is GitHub's.
#[must_use]
pub fn repo_of(url: &str) -> Option<String> {
    let path = url.strip_prefix("https://github.com/")?;
    let mut parts = path.split('/');
    let (owner, name) = (parts.next()?, parts.next()?);
    let repo = format!("{owner}/{name}");
    (parts.next() == Some("issues") && validate::repo(&repo).is_some()).then_some(repo)
}

/// The one of the issues of `CreatedIssues` whose title is `title` and that was made since `since`
/// (`2026-11-26T10:00:00Z`: `since` of the question is the time an issue was last touched, which an older
/// issue of the same title may have been), newest first.
#[must_use]
pub fn read_found(data: &Value, title: &str, since: &str) -> Option<Created> {
    data.get("repository")?
        .get("issues")?
        .get("nodes")?
        .as_array()?
        .iter()
        .filter(|issue| !issue.is_null())
        .filter(|issue| text(issue, "title").trim() == title.trim())
        .filter(|issue| text(issue, "createdAt").as_str() >= since)
        .find_map(created_of)
}

impl Client {
    /// What the form of a new issue is told of `repo` (`owner/name`).
    ///
    /// # Errors
    ///
    /// The arguments are not what GitHub's names are, or why GitHub did not say.
    pub fn new_issue_options(
        &self,
        repo: &str,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Options, Problem> {
        let Some((owner, name)) = validate::repo(repo) else {
            return Err(Problem::Failed("that is not a repository".to_owned()));
        };
        let variables = json!({ "owner": owner, "name": name });
        let data = self.graphql("NewIssue", OPTIONS, &variables, stopped)?;
        let mut options = read_options(&data, repo)?;
        // (Whether the person may is a part of the form that GitHub may not tell: asked on its own.)
        if let Ok(can) = self.graphql("NewIssueCan", CAN, &variables, stopped) {
            options.can_create = can
                .get("repository")
                .and_then(|repository| repository.get("viewerCanCreateIssues"))
                .and_then(Value::as_bool);
        }
        Ok(options)
    }

    /// The issue titled `title` that `login` opened in `repo` since `since` (`2026-11-26T10:00:00Z`), where
    /// there is one.
    ///
    /// # Errors
    ///
    /// The arguments are not what GitHub's names are, or why GitHub did not say.
    pub fn find_created(
        &self,
        repo: &str,
        login: &str,
        since: &str,
        title: &str,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Option<Created>, Problem> {
        let Some((owner, name)) = validate::repo(repo) else {
            return Err(Problem::Failed("that is not a repository".to_owned()));
        };
        let data = self.graphql(
            "CreatedIssues",
            CREATED,
            &json!({ "owner": owner, "name": name, "login": login, "since": since }),
            stopped,
        )?;
        Ok(read_found(&data, title, since))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_options_of_a_repository_are_what_it_says_and_a_missing_one_is_a_refusal() {
        let data = json!({ "repository": {
            "id": "R_kgDOabc", "nameWithOwner": "acme/api", "hasIssuesEnabled": true, "isArchived": false,
            "issueTemplates": [
                { "name": "Bug report", "title": "[Bug]: ", "about": "Something broke", "body": "### What happens\n" },
                null,
                { "name": "", "title": "", "about": "", "body": "" }
            ]
        } });
        let options = read_options(&data, "acme/api").unwrap();
        assert_eq!(options.id, "R_kgDOabc");
        assert_eq!(options.templates.len(), 1);
        assert_eq!(options.templates[0].title, "[Bug]: ");
        // What a repository says of itself is cut: its templates in number, their words in length.
        let many = json!({ "repository": {
            "id": "R_kgDOabc", "nameWithOwner": "acme/api", "hasIssuesEnabled": true, "isArchived": false,
            "issueTemplates": (0..40)
                .map(|number| json!({ "name": format!("T{number}"), "title": "", "about": "", "body": "x".repeat(20_000) }))
                .collect::<Vec<_>>()
        } });
        let cut_options = read_options(&many, "acme/api").unwrap();
        assert_eq!(cut_options.templates.len(), TEMPLATES_MOST);
        assert_eq!(
            cut_options.templates[0].body.chars().count(),
            TEMPLATE_BODY_MOST
        );
        assert_eq!(options.why_not(), None);
        assert!(read_options(&json!({ "repository": null }), "acme/api").is_err());
        let archived = Options {
            archived: true,
            ..options.clone()
        };
        assert_eq!(archived.why_not(), Some("This repository is archived"));
        let off = Options {
            issues_enabled: false,
            ..options.clone()
        };
        assert!(off.why_not().is_some());
        let may_not = Options {
            can_create: Some(false),
            ..options
        };
        assert!(may_not.why_not().is_some());
    }

    #[test]
    fn a_created_issue_is_read_from_the_answer_and_found_by_its_title() {
        let data = json!({ "createIssue": { "issue": {
            "id": "I_kwDOnew", "number": 301, "title": "Send Retry-After", "url": "https://github.com/acme/api/issues/301"
        } } });
        let made = read_created(&data).unwrap();
        assert_eq!((made.number, made.id.as_str()), (301, "I_kwDOnew"));
        assert!(read_created(&json!({ "createIssue": { "issue": null } })).is_none());
        let found = json!({ "repository": { "issues": { "nodes": [
            { "id": "I_kwDOb", "number": 300, "title": "Another", "url": "https://github.com/acme/api/issues/300", "createdAt": "2026-11-26T10:00:20Z" },
            { "id": "I_kwDOold", "number": 12, "title": "Send Retry-After", "url": "https://github.com/acme/api/issues/12", "createdAt": "2026-10-01T09:00:00Z" },
            { "id": "I_kwDOnew", "number": 299, "title": "Send Retry-After ", "url": "https://github.com/acme/api/issues/299", "createdAt": "2026-11-26T10:00:10Z" }
        ] } } });
        assert_eq!(
            repo_of("https://github.com/Acme/API/issues/301").as_deref(),
            Some("Acme/API")
        );
        assert_eq!(repo_of("https://github.com/acme/api/pull/301"), None);
        assert_eq!(repo_of("https://example.com/acme/api/issues/1"), None);
        let since = "2026-11-26T10:00:00Z";
        // The one made since, not the older of the same title that was touched since.
        assert_eq!(
            read_found(&found, "Send Retry-After", since)
                .unwrap()
                .number,
            299
        );
        assert!(read_found(&found, "Not there", since).is_none());
        assert!(read_found(&found, "Send Retry-After", "2026-11-26T10:00:30Z").is_none());
        assert!(read_found(&json!({ "repository": null }), "x", since).is_none());
    }
}
