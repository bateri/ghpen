//! A pull request or an issue as the panel beside the list tells it: what the lists do not carry. These
//! are the messages the page is given (`pull` and `issue` of `docs/calls.md`), so they are `Serialize`;
//! the words that are GitHub's own text are cut where they are long.

use serde::Serialize;

/// The most characters of a description, and of one comment, the panel is told; the rest is read on
/// GitHub.
pub const BODY_MOST: usize = 20_000;
pub const COMMENT_MOST: usize = 4_000;
/// The most comments, reviews, files and checks told.
pub const ENTRIES_MOST: usize = 30;
pub const FILES_MOST: usize = 100;
pub const CHECKS_MOST: usize = 100;

/// `text` cut to `most` characters, and whether it was cut.
#[must_use]
pub fn cut(text: &str, most: usize) -> (String, bool) {
    if text.chars().count() <= most {
        return (text.to_owned(), false);
    }
    (text.chars().take(most).collect(), true)
}

/// One check that is not passing: failed or running.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CheckRow {
    pub name: String,
    /// `fail` or `run`.
    pub state: &'static str,
    /// The job whose log is read (a check run of GitHub Actions), where it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job: Option<u64>,
    /// Where GitHub shows it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    /// What a status says of itself (the older kind of check has no log).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub says: String,
}

#[derive(Debug, Clone, Serialize, Default, PartialEq, Eq)]
pub struct ChecksDetail {
    pub failed: usize,
    pub running: usize,
    pub passed: usize,
    pub skipped: usize,
    /// The failed ones first, then the running; the ones that passed are only counted.
    pub rows: Vec<CheckRow>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Person {
    pub login: String,
    /// `approved`, `changes`, `commented` or `dismissed`.
    pub state: &'static str,
}

#[derive(Debug, Clone, Serialize, Default, PartialEq, Eq)]
pub struct ReviewDetail {
    /// `approved`, `changes`, `required`, or none where no review is wanted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decision: Option<&'static str>,
    /// Each person's last review.
    pub people: Vec<Person>,
    /// Whom a review is asked of and has not come from (a person's login, or a team's name).
    pub waiting: Vec<String>,
    /// The conversations on the code that are not resolved.
    pub unresolved: usize,
}

/// A conversation on the code that is not resolved: where it is, who began it and what they said first,
/// and how many answered.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ThreadRow {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u64>,
    /// The code it is on has changed since.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub outdated: bool,
    pub author: String,
    /// When the first comment was made (GitHub's time).
    pub at: String,
    pub body: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
    pub replies: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileRow {
    pub path: String,
    /// `added`, `modified`, `removed`, `renamed`…, as GitHub says it.
    pub status: String,
    pub additions: u64,
    pub deletions: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// `comment` or `review`.
    pub kind: &'static str,
    pub author: String,
    pub at: String,
    /// A review's verdict: `approved`, `changes`, `commented`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<&'static str>,
    pub body: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
}

/// How sure the merge line is, in words of the page's colours.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    Ok,
    /// Something to look at, not a stop: a conflict.
    Warn,
    /// Waiting for what will come (a review, a check): a ring, not a cross.
    Wait,
    Bad,
    Dim,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PullDetail {
    /// GitHub's id of it, which a review or a comment is written on.
    pub node_id: String,
    pub id: String,
    pub repo: String,
    pub number: u64,
    pub title: String,
    pub url: String,
    /// `open`, `draft`, `merged` or `closed`.
    pub state: &'static str,
    pub author: String,
    pub head: String,
    pub base: String,
    /// The person opened it themselves.
    pub mine: bool,
    /// Whoever wrote it has not written to the project before (a first-time contributor).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub outside: bool,
    /// It cannot be merged as it is: its branch and the base have changes that meet.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub conflicting: bool,
    /// The merge line: one sentence, and how it is to be read.
    pub merge: String,
    pub tone: Tone,
    pub checks: ChecksDetail,
    pub review: ReviewDetail,
    pub files: Vec<FileRow>,
    pub files_total: u64,
    pub additions: u64,
    pub deletions: u64,
    pub body: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub body_cut: bool,
    pub conversation: Vec<Entry>,
    /// The conversations on the code that are not resolved, each by its first comment.
    pub threads: Vec<ThreadRow>,
    /// How many conversations on the code are resolved.
    pub resolved: u64,
}

/// An issue or a pull request that is of the issue open: a sub-issue, or a pull request that closes it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Related {
    pub repo: String,
    pub number: u64,
    pub title: String,
    /// `open`, `draft`, `merged` or `closed`.
    pub state: &'static str,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IssueDetail {
    pub node_id: String,
    pub id: String,
    pub repo: String,
    pub number: u64,
    pub title: String,
    pub url: String,
    /// `open` or `closed`.
    pub state: &'static str,
    pub author: String,
    /// Whoever wrote it has not written to the project before (a first-time contributor).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub outside: bool,
    /// When it was opened (GitHub's time).
    pub created: String,
    pub labels: Vec<LabelRow>,
    pub assignees: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub milestone: Option<String>,
    pub body: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub body_cut: bool,
    pub conversation: Vec<Entry>,
    /// The issues under it, and the pull requests that close it: asked for after the rest, and left out
    /// where GitHub does not tell them.
    pub sub_issues: Vec<Related>,
    pub pulls: Vec<Related>,
}

/// A discussion, which the panel tells read-only: its words and the comments under them.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiscussionDetail {
    pub node_id: String,
    pub id: String,
    pub repo: String,
    pub number: u64,
    pub title: String,
    pub url: String,
    pub author: String,
    /// When it was opened (GitHub's time).
    pub created: String,
    /// The category it is in (`Q&A`, `Ideas`).
    pub category: String,
    /// A comment was marked as the answer.
    pub answered: bool,
    pub body: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub body_cut: bool,
    pub conversation: Vec<Entry>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LabelRow {
    pub name: String,
    pub color: String,
}

/// What the merge line is made from: how the pull request stands, as GitHub says it.
#[derive(Debug, Clone, Copy)]
pub struct MergeFacts<'a> {
    /// `OPEN`, `MERGED` or `CLOSED`.
    pub state: &'a str,
    pub draft: bool,
    pub conflicting: bool,
    /// GitHub has not worked out yet whether it merges.
    pub unknown: bool,
    pub behind: bool,
    pub checks: &'a ChecksDetail,
    /// `APPROVED`, `CHANGES_REQUESTED` or `REVIEW_REQUIRED`, where the repository asks for one.
    pub decision: Option<&'a str>,
    pub base: &'a str,
}

/// What the merge line of a pull request says, and in what tone. One sentence in one place: why it
/// cannot be merged yet, or that it can.
#[must_use]
pub fn merge_line(facts: &MergeFacts<'_>) -> (String, Tone) {
    let MergeFacts {
        state,
        draft,
        conflicting,
        unknown,
        behind,
        checks,
        decision,
        base,
    } = *facts;
    match state {
        "MERGED" => return ("Merged".to_owned(), Tone::Dim),
        "CLOSED" => return ("Closed without merging".to_owned(), Tone::Dim),
        _ => {}
    }
    if draft {
        return ("This is a draft".to_owned(), Tone::Dim);
    }
    if conflicting {
        // (GitHub's own words for it.)
        return (
            "This branch has conflicts that must be resolved".to_owned(),
            Tone::Warn,
        );
    }
    // What stops it: a check that failed, a change asked for. A check still running does not stop
    // anything that is already stopped, so it is not said beside them.
    let mut blockers: Vec<String> = Vec::new();
    let checks_word = |count: usize| if count == 1 { "check" } else { "checks" };
    if checks.failed > 0 {
        blockers.push(format!(
            "{} {} failing",
            checks.failed,
            checks_word(checks.failed)
        ));
    }
    if decision == Some("CHANGES_REQUESTED") {
        blockers.push("changes requested".to_owned());
    }
    if !blockers.is_empty() {
        return (format!("Blocked: {}", blockers.join(", ")), Tone::Bad);
    }
    // What is waited for: a review that is required, checks that are still running.
    let mut waits: Vec<String> = Vec::new();
    if decision == Some("REVIEW_REQUIRED") {
        waits.push("review required".to_owned());
    }
    if checks.running > 0 {
        waits.push(format!(
            "{} {} running",
            checks.running,
            checks_word(checks.running)
        ));
    }
    if !waits.is_empty() {
        return (format!("Waiting: {}", waits.join(", ")), Tone::Wait);
    }
    if unknown {
        return ("Checking whether it can merge".to_owned(), Tone::Dim);
    }
    if behind {
        return (format!("Behind {base}: update the branch"), Tone::Warn);
    }
    ("Ready to merge".to_owned(), Tone::Ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checks(failed: usize, running: usize) -> ChecksDetail {
        ChecksDetail {
            failed,
            running,
            ..ChecksDetail::default()
        }
    }

    fn facts<'a>(
        state: &'a str,
        checks: &'a ChecksDetail,
        decision: Option<&'a str>,
    ) -> MergeFacts<'a> {
        MergeFacts {
            state,
            draft: false,
            conflicting: false,
            unknown: false,
            behind: false,
            checks,
            decision,
            base: "main",
        }
    }

    fn line(
        conflicting: bool,
        unknown: bool,
        checks: &ChecksDetail,
        decision: Option<&str>,
    ) -> (String, Tone) {
        merge_line(&MergeFacts {
            conflicting,
            unknown,
            ..facts("OPEN", checks, decision)
        })
    }

    #[test]
    fn the_merge_line_is_one_sentence_by_what_stops_the_merge_or_is_waited_for() {
        let (words, tone) = line(false, false, &checks(1, 0), Some("CHANGES_REQUESTED"));
        assert_eq!(words, "Blocked: 1 check failing, changes requested");
        assert_eq!(tone, Tone::Bad);
        // A check still running is not said beside one that failed.
        assert_eq!(
            line(false, false, &checks(2, 1), None).0,
            "Blocked: 2 checks failing"
        );
        let (words, tone) = line(false, false, &checks(0, 2), Some("REVIEW_REQUIRED"));
        assert_eq!(words, "Waiting: review required, 2 checks running");
        assert_eq!(tone, Tone::Wait);
        assert_eq!(
            line(false, false, &checks(0, 0), Some("REVIEW_REQUIRED")).0,
            "Waiting: review required"
        );
        assert_eq!(
            line(false, false, &checks(0, 0), Some("APPROVED")),
            ("Ready to merge".to_owned(), Tone::Ok)
        );
        assert_eq!(line(false, false, &checks(0, 0), None).0, "Ready to merge");
    }

    #[test]
    fn a_conflict_is_said_first_and_an_unknown_merge_is_not_a_conflict() {
        let (words, tone) = line(true, false, &checks(1, 0), None);
        assert_eq!(words, "This branch has conflicts that must be resolved");
        assert_eq!(tone, Tone::Warn);
        let (words, tone) = line(false, true, &checks(0, 0), None);
        assert_eq!(words, "Checking whether it can merge");
        assert_eq!(tone, Tone::Dim);
        // What blocks it is said even where GitHub has not worked out the merge.
        assert!(
            line(false, true, &checks(1, 0), None)
                .0
                .starts_with("Blocked")
        );
    }

    #[test]
    fn a_pull_request_that_is_over_or_a_draft_says_so() {
        let none = checks(0, 0);
        assert_eq!(merge_line(&facts("MERGED", &none, None)).0, "Merged");
        assert_eq!(
            merge_line(&facts("CLOSED", &none, None)).0,
            "Closed without merging"
        );
        let draft = MergeFacts {
            draft: true,
            ..facts("OPEN", &none, None)
        };
        assert_eq!(merge_line(&draft).0, "This is a draft");
    }

    #[test]
    fn long_words_are_cut_by_characters_not_bytes() {
        assert_eq!(cut("abc", 5), ("abc".to_owned(), false));
        assert_eq!(cut("héllo wörld", 5), ("héllo".to_owned(), true));
    }
}
