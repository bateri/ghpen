//! The four lists in their groups, and the filter the person types over them.

use super::issue::Issue;
use super::note::Note;
use super::pull::{MineGroup, Pull};

/// A group of a list: a stable key (what the person's folding is kept by), its name, its rows, and
/// whether it is folded until the person opens it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group<T> {
    pub key: String,
    pub name: String,
    pub rows: Vec<T>,
    pub folded: bool,
}

fn group<T>(key: &str, name: &str, rows: Vec<T>, folded: bool) -> Option<Group<T>> {
    (!rows.is_empty()).then(|| Group {
        key: key.to_owned(),
        name: name.to_owned(),
        rows,
        folded,
    })
}

/// What a search found: one group, in the order GitHub gave.
#[must_use]
pub fn found<T>(rows: Vec<T>) -> Vec<Group<T>> {
    group("search:results", "Results", rows, false)
        .into_iter()
        .collect()
}

/// My pull requests: Needs you, Ready to merge, In review, Draft, and Merged and Closed folded.
#[must_use]
pub fn mine(pulls: &[Pull]) -> Vec<Group<Pull>> {
    let of = |which: MineGroup| -> Vec<Pull> {
        pulls
            .iter()
            .filter(|pull| pull.mine_group() == which)
            .cloned()
            .collect()
    };
    [
        group("mine:needs", "Needs you", of(MineGroup::Needs), false),
        group("mine:ready", "Ready to merge", of(MineGroup::Ready), false),
        group("mine:review", "In review", of(MineGroup::InReview), false),
        group("mine:draft", "Draft", of(MineGroup::Draft), false),
        group("mine:merged", "Merged", of(MineGroup::Merged), true),
        group("mine:closed", "Closed", of(MineGroup::Closed), true),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Reviews: the ones asked of the person by name, those asked of a team of theirs only, and those the
/// person reviewed that are open and not asked of them again.
#[must_use]
pub fn reviews(direct: &[Pull], teams: &[Pull], reviewed: &[Pull]) -> Vec<Group<Pull>> {
    let seen = |rows: &[Pull], pull: &Pull| rows.iter().any(|row| row.node_id == pull.node_id);
    let teams_only: Vec<Pull> = teams
        .iter()
        .filter(|pull| !seen(direct, pull))
        .cloned()
        .collect();
    let reviewed_only: Vec<Pull> = reviewed
        .iter()
        .filter(|pull| !seen(direct, pull) && !seen(&teams_only, pull))
        .cloned()
        .collect();
    [
        group("reviews:you", "Waiting for you", direct.to_vec(), false),
        group("reviews:teams", "Your teams", teams_only, false),
        group("reviews:reviewed", "Reviewed", reviewed_only, true),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// My issues: by the status the issue has, in the order of a board; the ones that have none are Open.
/// The ones closed lately are a folded group of their own, last (as Merged and Closed are of the pull
/// requests).
#[must_use]
pub fn issues(issues: &[Issue]) -> Vec<Group<Issue>> {
    const ORDER: [&str; 3] = ["Todo", "In progress", "In review"];
    let name_of = |issue: &Issue| {
        if issue.closed {
            "Closed".to_owned()
        } else {
            issue.status.clone().unwrap_or_else(|| "Open".to_owned())
        }
    };
    let mut names: Vec<String> = Vec::new();
    for issue in issues {
        let name = name_of(issue);
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let rank = |name: &String| {
        if name == "Open" {
            0
        } else if let Some(at) = ORDER.iter().position(|known| known == name) {
            1 + at
        } else if name == "Closed" {
            1000
        } else if name == "Backlog" {
            100
        } else {
            10
        }
    };
    names.sort_by_key(rank);
    names
        .into_iter()
        .filter_map(|name| {
            let rows: Vec<Issue> = issues
                .iter()
                .filter(|issue| name_of(issue) == name)
                .cloned()
                .collect();
            let folded = name == "Backlog" || name == "Closed";
            group(&format!("issues:{name}"), &name, rows, folded)
        })
        .collect()
}

/// The Inbox: Unread, then Read.
#[must_use]
pub fn inbox(notes: &[Note]) -> Vec<Group<Note>> {
    let of = |unread: bool| -> Vec<Note> {
        notes
            .iter()
            .filter(|note| note.unread == unread)
            .cloned()
            .collect()
    };
    [
        group("inbox:unread", "Unread", of(true), false),
        group("inbox:read", "Read", of(false), false),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// What the filter looks in.
pub trait Searchable {
    /// The words of the row, lower case: its title, its repository, its number, its branch and who.
    fn haystack(&self) -> String;
}

impl Searchable for Pull {
    fn haystack(&self) -> String {
        format!(
            "{} {} #{} {} {}",
            self.title, self.repo, self.number, self.head, self.author
        )
        .to_lowercase()
    }
}

impl Searchable for Issue {
    fn haystack(&self) -> String {
        format!("{} {} #{}", self.title, self.repo, self.number).to_lowercase()
    }
}

impl Searchable for Note {
    fn haystack(&self) -> String {
        let number = self.number.map(|n| format!(" #{n}")).unwrap_or_default();
        format!(
            "{} {}{number} {}",
            self.title,
            self.repo,
            self.reason_words()
        )
        .to_lowercase()
    }
}

/// The groups with only the rows that hold every word of `filter`; a group left empty goes, and a
/// folded group that has a match is opened (the person is looking for it).
#[must_use]
pub fn filtered<T: Searchable + Clone>(groups: &[Group<T>], filter: &str) -> Vec<Group<T>> {
    let words: Vec<String> = filter
        .split_whitespace()
        .map(|word| word.trim_start_matches('#').to_lowercase())
        .filter(|word| !word.is_empty())
        .collect();
    if words.is_empty() {
        return groups.to_vec();
    }
    groups
        .iter()
        .filter_map(|group| {
            let rows: Vec<T> = group
                .rows
                .iter()
                .filter(|row| {
                    let haystack = row.haystack();
                    words.iter().all(|word| haystack.contains(word.as_str()))
                })
                .cloned()
                .collect();
            (!rows.is_empty()).then(|| Group {
                key: group.key.clone(),
                name: group.name.clone(),
                rows,
                folded: false,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::pull::{Checks, MineGroup, State, fixture};
    use super::*;

    #[test]
    fn the_groups_of_my_pull_requests_stand_in_their_order_and_empty_ones_are_left_out() {
        let mut failing = fixture(1);
        failing.checks.state = Checks::Fail;
        let mut draft = fixture(2);
        draft.draft = true;
        let mut merged = fixture(3);
        merged.state = State::Merged;
        let groups = mine(&[merged, draft, failing]);
        let names: Vec<&str> = groups.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["Needs you", "Draft", "Merged"]);
        assert!(groups[2].folded);
        assert_eq!(groups[0].rows[0].mine_group(), MineGroup::Needs);
    }

    #[test]
    fn a_pull_request_asked_of_the_person_and_their_team_is_in_the_first_group_alone() {
        let a = fixture(1);
        let b = fixture(2);
        let c = fixture(3);
        let groups = reviews(
            std::slice::from_ref(&a),
            &[a.clone(), b.clone()],
            &[a.clone(), b.clone(), c.clone()],
        );
        let sizes: Vec<(String, usize)> = groups
            .iter()
            .map(|g| (g.key.clone(), g.rows.len()))
            .collect();
        assert_eq!(
            sizes,
            [
                ("reviews:you".to_owned(), 1),
                ("reviews:teams".to_owned(), 1),
                ("reviews:reviewed".to_owned(), 1)
            ]
        );
        assert_eq!(groups[1].rows[0].number, 2);
        assert_eq!(groups[2].rows[0].number, 3);
    }

    #[test]
    fn issues_without_a_status_are_open_and_the_ones_with_one_stand_as_a_board() {
        let issue = |n: u64, status: Option<&str>| Issue {
            node_id: format!("I_{n}"),
            repo: "acme/api".to_owned(),
            number: n,
            title: "t".to_owned(),
            url: String::new(),
            updated_at: String::new(),
            closed: false,
            labels: vec![],
            status: status.map(str::to_owned),
        };
        let none = issues(&[issue(1, None), issue(2, None)]);
        assert_eq!(none.len(), 1);
        assert_eq!(none[0].name, "Open");
        let board = super::issues(&[
            issue(1, Some("Backlog")),
            issue(2, Some("In progress")),
            issue(3, Some("Todo")),
        ]);
        let names: Vec<&str> = board.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["Todo", "In progress", "Backlog"]);
        assert!(board[2].folded);
        // The ones closed lately are last, folded, whatever status they had.
        let mut gone = issue(4, Some("Todo"));
        gone.closed = true;
        let with_closed = super::issues(&[gone, issue(1, None), issue(2, Some("Backlog"))]);
        let names: Vec<&str> = with_closed.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["Open", "Backlog", "Closed"]);
        assert!(with_closed[2].folded);
        assert_eq!(with_closed[2].rows[0].number, 4);
    }

    #[test]
    fn the_filter_holds_every_word_and_opens_a_folded_group_that_matches() {
        let mut merged = fixture(7);
        merged.state = State::Merged;
        merged.title = "Add rate limits".to_owned();
        let groups = mine(&[merged, fixture(8)]);
        let found = filtered(&groups, "rate #7");
        assert_eq!(found.len(), 1);
        assert!(!found[0].folded);
        assert_eq!(found[0].rows[0].number, 7);
        assert!(filtered(&groups, "rate nothing").is_empty());
        assert_eq!(filtered(&groups, "  ").len(), groups.len());
    }
}
