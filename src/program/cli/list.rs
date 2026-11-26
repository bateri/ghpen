//! `ghpen list`: a list as lines of text or as JSON, each with the agent at work on it.

use std::collections::HashMap;
use std::fmt::Write;

use serde::Serialize;

use crate::model::groups;
use crate::model::issue::Issue;
use crate::model::pull::{Checks, Pull};
use crate::model::time::short_date;
use crate::session::Working;

/// The list asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    Mine,
    Reviews,
    Issues,
}

impl Which {
    /// What the list is called in the page.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Mine => "My pull requests",
            Self::Reviews => "Reviews",
            Self::Issues => "My issues",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Mine => "mine",
            Self::Reviews => "reviews",
            Self::Issues => "issues",
        }
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct AgentMark {
    /// `Claude`, `Codex` or `Cursor`.
    pub name: &'static str,
    /// It has written nothing for a while: it is done, or it waits for the person.
    pub idle: bool,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub group: String,
    /// `pull` or `issue`.
    pub kind: &'static str,
    pub repo: String,
    pub number: u64,
    pub title: String,
    pub url: String,
    /// `open`, `draft`, `merged` or `closed` of a pull request; `open` or `closed` of an issue.
    pub state: &'static str,
    /// `pass`, `fail` or `running` of a pull request that has checks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checks: Option<&'static str>,
    /// How many checks failed, where some did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed: Option<usize>,
    /// What the list's own word says of a pull request (`Conflicts`, `Changes`, `Approved`, `Waiting`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub word: Option<&'static str>,
    /// Who wrote the pull request.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    pub updated: String,
    /// The agent at work on it, or `null`.
    pub agent: Option<AgentMark>,
}

fn agent_of(working: &HashMap<String, Working>, repo: &str, number: u64) -> Option<AgentMark> {
    working
        .get(&format!("{repo}#{number}"))
        .map(|working| AgentMark {
            name: working.agent,
            idle: working.idle,
        })
}

fn pull_row(group: &str, pull: &Pull, working: &HashMap<String, Working>) -> Row {
    let checks = match pull.checks.state {
        Checks::None => None,
        Checks::Pass => Some("pass"),
        Checks::Fail => Some("fail"),
        Checks::Running => Some("running"),
    };
    let word = pull.word().text();
    Row {
        group: group.to_owned(),
        kind: "pull",
        repo: pull.repo.clone(),
        number: pull.number,
        title: pull.title.clone(),
        url: pull.url.clone(),
        state: if pull.draft && pull.state == crate::model::pull::State::Open {
            "draft"
        } else {
            match pull.state {
                crate::model::pull::State::Open => "open",
                crate::model::pull::State::Merged => "merged",
                crate::model::pull::State::Closed => "closed",
            }
        },
        checks,
        failed: (pull.checks.failed > 0).then_some(pull.checks.failed),
        word: (!word.is_empty()).then_some(word),
        author: Some(pull.author.clone()),
        updated: pull.updated_at.clone(),
        agent: agent_of(working, &pull.repo, pull.number),
    }
}

fn issue_row(group: &str, issue: &Issue, working: &HashMap<String, Working>) -> Row {
    Row {
        group: group.to_owned(),
        kind: "issue",
        repo: issue.repo.clone(),
        number: issue.number,
        title: issue.title.clone(),
        url: issue.url.clone(),
        state: if issue.closed { "closed" } else { "open" },
        checks: None,
        failed: None,
        word: None,
        author: None,
        updated: issue.updated_at.clone(),
        agent: agent_of(working, &issue.repo, issue.number),
    }
}

/// The rows of the groups of pull requests, in the order the page shows them (the folded groups, merged
/// and closed, are listed too: this is for a script).
#[must_use]
pub fn pulls(groups: &[groups::Group<Pull>], working: &HashMap<String, Working>) -> Vec<Row> {
    groups
        .iter()
        .flat_map(|group| {
            group
                .rows
                .iter()
                .map(|pull| pull_row(&group.name, pull, working))
        })
        .collect()
}

/// The rows of the groups of issues.
#[must_use]
pub fn issues(groups: &[groups::Group<Issue>], working: &HashMap<String, Working>) -> Vec<Row> {
    groups
        .iter()
        .flat_map(|group| {
            group
                .rows
                .iter()
                .map(|issue| issue_row(&group.name, issue, working))
        })
        .collect()
}

/// The rows as lines: a heading for each group, and under it a line for each row, the reference, the
/// title, what the list says of it and, where an agent is at work, which.
#[must_use]
pub fn text(which: Which, rows: &[Row]) -> String {
    let mut out = String::new();
    if rows.is_empty() {
        let _ = writeln!(
            out,
            "{}\n  {}",
            which.name(),
            match which {
                Which::Mine => "No pull requests of yours are open.",
                Which::Reviews => "Nobody is waiting for your review.",
                Which::Issues => "No issues are assigned to you.",
            }
        );
        return out;
    }
    let _ = writeln!(out, "{}", which.name());
    let mut group: Option<&str> = None;
    for row in rows {
        if group != Some(row.group.as_str()) {
            group = Some(row.group.as_str());
            let count = rows.iter().filter(|other| other.group == row.group).count();
            let _ = writeln!(out, "  {} ({count})", row.group);
        }
        let reference = format!("{}#{}", row.repo, row.number);
        let mut line = format!("    {reference:<18} {}", row.title);
        match row.checks {
            Some("pass") => line.push_str("  ok"),
            Some("fail") => {
                let _ = write!(line, "  x {}", row.failed.unwrap_or(0));
            }
            Some("running") => line.push_str("  .."),
            _ => {}
        }
        if let Some(word) = row.word {
            let _ = write!(line, " {word}");
        }
        if let (Which::Reviews, Some(author)) = (which, &row.author) {
            let _ = write!(line, "  {author}");
        }
        let _ = write!(line, " {}", short_date(&row.updated));
        if let Some(agent) = &row.agent {
            let _ = write!(
                line,
                "  [{}{}]",
                agent.name,
                if agent.idle { ", stopped" } else { ", at work" }
            );
        }
        let _ = writeln!(out, "{line}");
    }
    out
}

/// The rows as JSON, one object with the list's key and the rows.
#[must_use]
pub fn json(which: Which, login: &str, rows: &[Row]) -> String {
    let value = serde_json::json!({
        "list": which.key(),
        "login": login,
        "rows": rows,
    });
    let mut text = serde_json::to_string_pretty(&value).unwrap_or_default();
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::pull::fixture;

    fn at_work() -> HashMap<String, Working> {
        let mut found = HashMap::new();
        found.insert(
            "acme/api#231".to_owned(),
            Working {
                agent: "Claude",
                pane: "p41".to_owned(),
                idle: false,
            },
        );
        found
    }

    #[test]
    fn a_list_is_lines_with_the_agent_on_the_one_it_works_on_and_json_has_the_same_rows() {
        let mut failing = fixture(231);
        failing.checks.state = Checks::Fail;
        failing.checks.failed = 2;
        let pulls_ = [failing, fixture(7)];
        let groups = groups::mine(&pulls_);
        let rows = pulls(&groups, &at_work());
        let text = text(Which::Mine, &rows);
        assert!(
            text.starts_with("My pull requests\n  Needs you (1)\n"),
            "{text}"
        );
        assert!(text.contains("acme/api#231"), "{text}");
        assert!(text.contains("x 2"), "{text}");
        assert!(text.contains("[Claude, at work]"), "{text}");
        assert_eq!(text.matches("[Claude").count(), 1, "{text}");
        let said = json(Which::Mine, "ada", &rows);
        let value: serde_json::Value = serde_json::from_str(&said).expect("JSON");
        assert_eq!(value["list"], "mine");
        assert_eq!(value["rows"][0]["agent"]["name"], "Claude");
        assert_eq!(value["rows"][0]["agent"]["idle"], false);
        assert!(value["rows"][1]["agent"].is_null(), "{said}");
        assert_eq!(value["rows"][0]["failed"], 2);
    }

    #[test]
    fn an_empty_list_says_so() {
        assert!(text(Which::Reviews, &[]).contains("Nobody is waiting for your review."));
        assert!(text(Which::Issues, &[]).contains("No issues are assigned to you."));
    }
}
