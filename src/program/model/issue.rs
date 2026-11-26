//! An issue as My issues reads it.

/// A label: its name and its colour, six hex digits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    pub name: String,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    /// GitHub's id of it (the node id a mutation takes).
    pub node_id: String,
    pub repo: String,
    pub number: u64,
    pub title: String,
    pub url: String,
    pub updated_at: String,
    pub closed: bool,
    pub labels: Vec<Label>,
    /// The status of the issue's own, where the issue has one (a preview of GitHub's: most have none).
    pub status: Option<String>,
}

impl Issue {
    #[must_use]
    pub fn reference(&self) -> String {
        format!("{}#{}", self.repo, self.number)
    }
}
