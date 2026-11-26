//! The questions put to GitHub, in one file: each is a GraphQL operation with a name (the name is what
//! a stand-in answers by, and what the list of what may be written is kept by), and none is built
//! from anyone's words: what varies goes in `variables`.

/// What a list of pull requests says of each.
const LIST_PULL: &str = "fragment ListPull on PullRequest { id number title url isDraft state mergeable \
mergeStateStatus reviewDecision createdAt updatedAt headRefName baseRefName authorAssociation \
repository { nameWithOwner } author { login } reviewRequests { totalCount } \
statusCheckRollup { state contexts(first: 100) { nodes { __typename \
... on CheckRun { name status conclusion } ... on StatusContext { context state } } } } }";

pub const VIEWER: &str = "query Viewer { viewer { login id } }";

/// My open pull requests alone: what is asked while the checks of some of them run, to see them end.
#[must_use]
pub fn my_open() -> String {
    format!(
        "query MyOpen($open: String!) {{ \
open: search(query: $open, type: ISSUE, first: 50) {{ nodes {{ ... on PullRequest {{ ...ListPull }} }} }} }} {LIST_PULL}"
    )
}

#[must_use]
pub fn my_pulls() -> String {
    format!(
        "query MyPulls($open: String!, $merged: String!, $closed: String!) {{ \
open: search(query: $open, type: ISSUE, first: 50) {{ nodes {{ ... on PullRequest {{ ...ListPull }} }} }} \
merged: search(query: $merged, type: ISSUE, first: 30) {{ issueCount nodes {{ ... on PullRequest {{ ...ListPull }} }} }} \
closed: search(query: $closed, type: ISSUE, first: 30) {{ issueCount nodes {{ ... on PullRequest {{ ...ListPull }} }} }} }} {LIST_PULL}"
    )
}

#[must_use]
pub fn review_pulls() -> String {
    format!(
        "query ReviewPulls($direct: String!, $teams: String!, $reviewed: String!) {{ \
direct: search(query: $direct, type: ISSUE, first: 50) {{ nodes {{ ... on PullRequest {{ ...ListPull }} }} }} \
teams: search(query: $teams, type: ISSUE, first: 50) {{ nodes {{ ... on PullRequest {{ ...ListPull }} }} }} \
reviewed: search(query: $reviewed, type: ISSUE, first: 30) {{ issueCount nodes {{ ... on PullRequest {{ ...ListPull }} }} }} }} {LIST_PULL}"
    )
}

#[must_use]
pub fn search_pulls() -> String {
    format!(
        "query SearchPulls($query: String!) {{ search(query: $query, type: ISSUE, first: 50) {{ \
nodes {{ ... on PullRequest {{ ...ListPull }} }} }} }} {LIST_PULL}"
    )
}

pub const SEARCH_ISSUES: &str = "query SearchIssues($query: String!) { search(query: $query, type: ISSUE, first: 50) { \
nodes { ... on Issue { id number title url updatedAt closed repository { nameWithOwner } \
labels(first: 6) { nodes { name color } } status { name } } } } }";

/// My issues: the open ones assigned to the person, and the ones closed lately (a group of its own).
pub const MY_ISSUES: &str = "query MyIssues($query: String!, $closed: String!) { search(query: $query, type: ISSUE, first: 50) { \
nodes { ... on Issue { id number title url updatedAt closed repository { nameWithOwner } \
labels(first: 6) { nodes { name color } } status { name } } } } \
closed: search(query: $closed, type: ISSUE, first: 30) { \
nodes { ... on Issue { id number title url updatedAt closed repository { nameWithOwner } \
labels(first: 6) { nodes { name color } } status { name } } } } }";

/// The searches of the lists (the viewer is `@me`).
pub mod search {
    #[must_use]
    pub fn mine_open() -> String {
        "is:pr is:open author:@me archived:false sort:updated-desc".to_owned()
    }
    #[must_use]
    pub fn mine_merged(since: &str) -> String {
        format!("is:pr is:merged author:@me archived:false merged:>={since} sort:updated-desc")
    }
    #[must_use]
    pub fn mine_closed(since: &str) -> String {
        format!(
            "is:pr is:closed is:unmerged author:@me archived:false closed:>={since} sort:updated-desc"
        )
    }
    #[must_use]
    pub fn review_direct() -> String {
        "is:pr is:open user-review-requested:@me archived:false sort:updated-desc".to_owned()
    }
    #[must_use]
    pub fn review_teams() -> String {
        "is:pr is:open review-requested:@me archived:false sort:updated-desc".to_owned()
    }
    #[must_use]
    pub fn reviewed() -> String {
        "is:pr is:open reviewed-by:@me -author:@me archived:false sort:updated-desc".to_owned()
    }
    /// What the person typed, as a search of pull requests: their words are GitHub's search language.
    #[must_use]
    pub fn pulls(words: &str) -> String {
        format!("is:pr archived:false {}", words.trim())
    }
    #[must_use]
    pub fn issues(words: &str) -> String {
        format!("is:issue archived:false {}", words.trim())
    }
    #[must_use]
    pub fn assigned_issues() -> String {
        "is:issue is:open assignee:@me archived:false sort:updated-desc".to_owned()
    }
    /// The issues assigned to the person that were closed since `since` (a day).
    #[must_use]
    pub fn closed_issues(since: &str) -> String {
        format!("is:issue is:closed assignee:@me archived:false closed:>={since} sort:updated-desc")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_query_is_one_line_and_names_its_operation() {
        for (name, text) in [
            ("MyPulls", my_pulls()),
            ("ReviewPulls", review_pulls()),
            ("MyIssues", MY_ISSUES.to_owned()),
            ("SearchPulls", search_pulls()),
            ("SearchIssues", SEARCH_ISSUES.to_owned()),
            ("Viewer", VIEWER.to_owned()),
        ] {
            assert!(text.starts_with(&format!("query {name}")), "{name}");
            assert!(!text.contains('\n'), "{name}");
        }
    }
}
