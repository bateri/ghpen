//! A notification as the Inbox reads it.

/// What a notification is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
    Pull,
    Issue,
    Discussion,
    Release,
    /// Anything else GitHub notifies of (a commit, a check suite, an alert…): its type, as GitHub says it.
    Other(String),
}

impl Subject {
    #[must_use]
    pub fn of(kind: &str) -> Self {
        match kind {
            "PullRequest" => Self::Pull,
            "Issue" => Self::Issue,
            "Discussion" => Self::Discussion,
            "Release" => Self::Release,
            other => Self::Other(other.to_owned()),
        }
    }

    #[must_use]
    pub fn word(&self) -> &'static str {
        match self {
            Self::Pull => "pr",
            Self::Issue => "issue",
            Self::Discussion => "discussion",
            Self::Release => "release",
            Self::Other(_) => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// GitHub's id of the thread (digits): what marking it read takes.
    pub id: String,
    pub unread: bool,
    /// Why the person is notified, as GitHub says it (`review_requested`).
    pub reason: String,
    pub updated_at: String,
    pub repo: String,
    pub subject: Subject,
    pub title: String,
    /// The API address of the subject (`…/pulls/235`), where it has one.
    pub api_url: String,
    /// The number the address ends in, for a pull request, an issue or a discussion.
    pub number: Option<u64>,
}

impl Note {
    /// The reason as the list writes it: `Review requested`.
    #[must_use]
    pub fn reason_words(&self) -> String {
        let words = self.reason.replace('_', " ");
        let mut chars = words.chars();
        chars
            .next()
            .map(|first| first.to_uppercase().collect::<String>() + chars.as_str())
            .map(|text| match text.as_str() {
                "Ci activity" => "CI activity".to_owned(),
                "Assign" => "Assigned".to_owned(),
                _ => text,
            })
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reason_is_written_as_words() {
        let mut note = Note {
            id: "1".to_owned(),
            unread: true,
            reason: "review_requested".to_owned(),
            updated_at: String::new(),
            repo: "acme/api".to_owned(),
            subject: Subject::Pull,
            title: String::new(),
            api_url: String::new(),
            number: None,
        };
        assert_eq!(note.reason_words(), "Review requested");
        note.reason = "ci_activity".to_owned();
        assert_eq!(note.reason_words(), "CI activity");
        note.reason = "mention".to_owned();
        assert_eq!(note.reason_words(), "Mention");
        note.reason = "assign".to_owned();
        assert_eq!(note.reason_words(), "Assigned");
    }
}
