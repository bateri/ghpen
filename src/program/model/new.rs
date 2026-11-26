//! What the form of a new issue is told of a repository, and the issue that was made.

/// One of the repository's own issue templates (Markdown ones: what fills the title and the words).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub name: String,
    /// What the title begins with, where the template says.
    pub title: String,
    /// What the template is for, one line.
    pub about: String,
    /// The words it fills the description with.
    pub body: String,
}

/// What can be said of an issue in a repository before it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// `owner/name`.
    pub repo: String,
    /// GitHub's id of the repository (the node id the write takes).
    pub id: String,
    pub issues_enabled: bool,
    pub archived: bool,
    /// Whether the person may make one, where GitHub says it (a repository that does not say leaves it
    /// to GitHub's answer to the write).
    pub can_create: Option<bool>,
    pub templates: Vec<Template>,
}

impl Options {
    /// Why no issue can be made here, where none can.
    #[must_use]
    pub fn why_not(&self) -> Option<&'static str> {
        if self.archived {
            Some("This repository is archived")
        } else if !self.issues_enabled {
            Some("Issues are turned off in this repository")
        } else if self.can_create == Some(false) {
            Some("You may not open an issue in this repository")
        } else {
            None
        }
    }
}

/// An issue that was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Created {
    pub id: String,
    pub number: u64,
    pub title: String,
    pub url: String,
}
