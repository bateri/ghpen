//! `ghpen --text`: My pull requests in their groups, what waits for the person's review, and how many
//! notifications are unread.

use std::fmt::Write;

use crate::github::read::{Mine, Reviewing};
use crate::model::groups;
use crate::model::note::Note;
use crate::model::pull::{Checks, Pull};
use crate::model::time::short_date;

pub struct Summary<'a> {
    pub login: &'a str,
    pub mine: &'a Mine,
    pub reviews: Option<&'a Reviewing>,
    pub notes: Option<&'a [Note]>,
}

fn checks_of(pull: &Pull) -> String {
    match pull.checks.state {
        Checks::Pass => "ok".to_owned(),
        Checks::Fail => format!("x {}", pull.checks.failed),
        Checks::Running => "..".to_owned(),
        Checks::None => String::new(),
    }
}

impl Summary<'_> {
    /// The text, with `note` under it where there is one (why there is no view).
    #[must_use]
    pub fn text(&self, note: Option<&str>) -> String {
        let mut out = String::new();
        let all: Vec<Pull> = self
            .mine
            .open
            .iter()
            .chain(&self.mine.merged)
            .chain(&self.mine.closed)
            .cloned()
            .collect();
        let _ = writeln!(out, "{} on GitHub\n", self.login);
        let _ = writeln!(out, "My pull requests ({})", self.mine.open.len());
        if all.is_empty() {
            let _ = writeln!(out, "  No pull requests of yours are open.");
        }
        for group in groups::mine(&all) {
            let _ = writeln!(out, "  {} ({})", group.name, group.rows.len());
            // What is folded in the pane (merged, closed) is its count here.
            if group.folded {
                continue;
            }
            for pull in &group.rows {
                let _ = writeln!(
                    out,
                    "    {:<18} {}  {} {} {}",
                    pull.reference(),
                    pull.title,
                    checks_of(pull),
                    pull.word().text(),
                    short_date(&pull.updated_at)
                );
            }
        }
        if let Some(reviews) = self.reviews {
            let _ = writeln!(out, "\nReviews");
            let groups = groups::reviews(&reviews.direct, &reviews.teams, &reviews.reviewed);
            let waiting = groups.first().filter(|group| group.key == "reviews:you");
            match waiting {
                Some(group) => {
                    let _ = writeln!(out, "  Waiting for you ({})", group.rows.len());
                    for pull in &group.rows {
                        let _ = writeln!(
                            out,
                            "    {:<18} {}  {}",
                            pull.reference(),
                            pull.title,
                            pull.author
                        );
                    }
                }
                None => {
                    let _ = writeln!(out, "  Nobody is waiting for your review.");
                }
            }
        }
        if let Some(notes) = self.notes {
            let unread = notes.iter().filter(|note| note.unread).count();
            let _ = writeln!(out, "\nInbox: {unread} unread");
        }
        if let Some(note) = note {
            let _ = write!(out, "\n{note}\n");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::pull::{State, fixture};

    #[test]
    fn the_text_has_the_groups_the_waiting_reviews_and_the_unread_count() {
        let mut failing = fixture(231);
        failing.checks.state = Checks::Fail;
        failing.checks.failed = 2;
        let mut merged = fixture(5);
        merged.state = State::Merged;
        let mine = Mine {
            open: vec![failing, fixture(7)],
            merged: vec![merged],
            closed: vec![],
        };
        let reviews = Reviewing {
            direct: vec![fixture(9)],
            teams: vec![],
            reviewed: vec![],
        };
        let text = Summary {
            login: "ada",
            mine: &mine,
            reviews: Some(&reviews),
            notes: Some(&[]),
        }
        .text(Some("No views."));
        assert!(
            text.starts_with("ada on GitHub\n\nMy pull requests (2)\n"),
            "{text}"
        );
        assert!(text.contains("  Needs you (1)\n    acme/api#231"), "{text}");
        assert!(text.contains("x 2"), "{text}");
        assert!(text.contains("  Merged (1)\n"), "{text}");
        assert!(!text.contains("acme/api#5"), "{text}");
        assert!(
            text.contains("  Waiting for you (1)\n    acme/api#9"),
            "{text}"
        );
        assert!(text.contains("Inbox: 0 unread"), "{text}");
        assert!(text.ends_with("No views.\n"), "{text}");
    }
}
