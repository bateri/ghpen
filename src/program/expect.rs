//! What the person has just done, held until GitHub's own lists say it too. A search of GitHub's is
//! read from an index that is behind by a little: a pull request merged a second ago is still open in
//! it. So a write that was made is kept as a record (what, and when) and put on every list that comes
//! until the list says the same, or two minutes have gone; then the list is GitHub's.
//!
//! One place does it for every write: the lists are patched where they are held (`apply`, at the write)
//! and where they are put (`reconcile`, at each answer), so the groups, the counts and the dots of the
//! tabs, all made from what is held, never disagree.

use crate::github::read::{Mine, Reviewing};
use crate::model::issue::Issue;
use crate::model::note::Note;
use crate::model::pull::{Pull, State as PullState};
use crate::session::State;

/// How long a record is kept where the lists never say the same.
pub const KEEP_SECONDS: u64 = 120;

/// Where a pull request went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PullTo {
    Merged,
    Closed,
    Reopened,
    /// A draft made ready for review.
    Ready,
}

/// What was written, as the lists show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Pull {
        repo: String,
        number: u64,
        to: PullTo,
    },
    /// An issue closed or reopened; `row` is the issue as the list held it, to put where the lists do
    /// not have it yet (a closed issue is not in the closed ones until the index catches up).
    Issue {
        repo: String,
        number: u64,
        closed: bool,
        row: Option<Issue>,
    },
    /// The person is assigned (or made an issue): it belongs to their list.
    Assigned {
        issue: Issue,
    },
    /// The person is off the issue: it leaves their list.
    Unassigned {
        repo: String,
        number: u64,
    },
    NoteRead {
        thread: String,
    },
    NoteDone {
        thread: String,
    },
    /// Every notification updated up to this moment (`2026-11-26T10:00:00Z`) is read.
    AllRead {
        upto: String,
    },
}

/// A write that was made, and when (seconds since the epoch).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expected {
    pub change: Change,
    pub at: u64,
}

/// Which list has just come, and how much of it is GitHub's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fresh {
    /// All of My pull requests.
    Mine,
    /// Only the open ones (the look at them while checks run).
    MineOpen,
    Reviews,
    Issues,
    Inbox,
}

impl Fresh {
    /// Whether the list is the one the change is about, and so may say the same.
    fn is_home_of(self, change: &Change) -> bool {
        match change {
            Change::Pull { .. } => matches!(self, Self::Mine | Self::MineOpen),
            Change::Issue { .. } | Change::Assigned { .. } | Change::Unassigned { .. } => {
                self == Self::Issues
            }
            Change::NoteRead { .. } | Change::NoteDone { .. } | Change::AllRead { .. } => {
                self == Self::Inbox
            }
        }
    }
}

fn find(pulls: &[Pull], repo: &str, number: u64) -> Option<usize> {
    pulls
        .iter()
        .position(|pull| pull.repo == repo && pull.number == number)
}

fn is(issue: &Issue, repo: &str, number: u64) -> bool {
    issue.repo == repo && issue.number == number
}

/// Takes the pull request out of `from` into `to` as `state`, unless `to` has it.
fn moved(from: &mut Vec<Pull>, to: &mut Vec<Pull>, repo: &str, number: u64, state: PullState) {
    if let Some(at) = find(from, repo, number) {
        let mut pull = from.remove(at);
        pull.state = state;
        if find(to, repo, number).is_none() {
            to.insert(0, pull);
        }
    }
}

fn patch_mine(change: &Change, mine: &mut Mine) {
    let Change::Pull { repo, number, to } = change else {
        return;
    };
    let Mine {
        open,
        merged,
        closed,
    } = mine;
    match to {
        PullTo::Merged => moved(open, merged, repo, *number, PullState::Merged),
        PullTo::Closed => moved(open, closed, repo, *number, PullState::Closed),
        PullTo::Reopened => {
            moved(closed, open, repo, *number, PullState::Open);
            moved(merged, open, repo, *number, PullState::Open);
        }
        PullTo::Ready => {
            if let Some(at) = find(open, repo, *number) {
                open[at].draft = false;
            }
        }
    }
}

fn patch_reviews(change: &Change, reviews: &mut Reviewing) {
    let Change::Pull { repo, number, to } = change else {
        return;
    };
    for rows in [
        &mut reviews.direct,
        &mut reviews.teams,
        &mut reviews.reviewed,
    ] {
        match to {
            PullTo::Merged | PullTo::Closed => {
                rows.retain(|pull| !(pull.repo == *repo && pull.number == *number));
            }
            PullTo::Ready => {
                if let Some(at) = find(rows, repo, *number) {
                    rows[at].draft = false;
                }
            }
            PullTo::Reopened => {}
        }
    }
}

fn patch_issues(change: &Change, issues: &mut Vec<Issue>) {
    match change {
        Change::Issue {
            repo,
            number,
            closed,
            row,
        } => {
            if let Some(issue) = issues.iter_mut().find(|issue| is(issue, repo, *number)) {
                issue.closed = *closed;
            } else if let Some(row) = row {
                let mut row = row.clone();
                row.closed = *closed;
                issues.insert(0, row);
            }
        }
        Change::Assigned { issue } => {
            if !issues
                .iter()
                .any(|held| is(held, &issue.repo, issue.number))
            {
                issues.insert(0, issue.clone());
            }
        }
        Change::Unassigned { repo, number } => {
            issues.retain(|issue| !is(issue, repo, *number));
        }
        _ => {}
    }
}

fn patch_inbox(change: &Change, notes: &mut Vec<Note>) {
    match change {
        Change::NoteRead { thread } => {
            for note in notes.iter_mut().filter(|note| note.id == *thread) {
                note.unread = false;
            }
        }
        Change::NoteDone { thread } => notes.retain(|note| note.id != *thread),
        Change::AllRead { upto } => {
            for note in notes.iter_mut().filter(|note| note.updated_at <= *upto) {
                note.unread = false;
            }
        }
        _ => {}
    }
}

/// Puts `change` on what is held, all of it that it is about.
pub fn apply(state: &mut State, change: &Change) {
    if let Some(mine) = state.mine.data.as_mut() {
        patch_mine(change, mine);
    }
    if let Some(reviews) = state.reviews.data.as_mut() {
        patch_reviews(change, reviews);
    }
    if let Some(issues) = state.issues.data.as_mut() {
        patch_issues(change, issues);
    }
    if let Some(notes) = state.inbox.data.as_mut() {
        patch_inbox(change, notes);
    }
}

/// Whether the list that came says what `change` says.
fn agrees(change: &Change, state: &State, fresh: Fresh) -> bool {
    match change {
        Change::Pull { repo, number, to } => {
            let Some(mine) = state.mine.data.as_ref() else {
                return false;
            };
            let in_open = find(&mine.open, repo, *number);
            let all = fresh == Fresh::Mine;
            match to {
                PullTo::Merged => {
                    in_open.is_none() && (!all || find(&mine.merged, repo, *number).is_some())
                }
                PullTo::Closed => {
                    in_open.is_none() && (!all || find(&mine.closed, repo, *number).is_some())
                }
                PullTo::Reopened => in_open.is_some(),
                PullTo::Ready => in_open.is_none_or(|at| !mine.open[at].draft),
            }
        }
        Change::Issue {
            repo,
            number,
            closed,
            ..
        } => state.issues.data.as_ref().is_some_and(|issues| {
            issues
                .iter()
                .any(|issue| is(issue, repo, *number) && issue.closed == *closed)
        }),
        Change::Assigned { issue } => state.issues.data.as_ref().is_some_and(|issues| {
            issues
                .iter()
                .any(|held| is(held, &issue.repo, issue.number))
        }),
        Change::Unassigned { repo, number } => state
            .issues
            .data
            .as_ref()
            .is_some_and(|issues| !issues.iter().any(|issue| is(issue, repo, *number))),
        Change::NoteRead { thread } => state
            .inbox
            .data
            .as_ref()
            .is_some_and(|notes| notes.iter().all(|note| note.id != *thread || !note.unread)),
        Change::NoteDone { thread } => state
            .inbox
            .data
            .as_ref()
            .is_some_and(|notes| notes.iter().all(|note| note.id != *thread)),
        Change::AllRead { upto } => state.inbox.data.as_ref().is_some_and(|notes| {
            notes
                .iter()
                .all(|note| !note.unread || note.updated_at > *upto)
        }),
    }
}

/// A list has just been put (`fresh`, at `now`): the records its list says the same of are done with;
/// the ones that are old are done with; the rest are put on what came.
pub fn reconcile(state: &mut State, fresh: Fresh, now: u64) {
    let held = std::mem::take(&mut state.expected);
    let mut kept = Vec::new();
    for expected in held {
        if now.saturating_sub(expected.at) >= KEEP_SECONDS {
            continue;
        }
        if fresh.is_home_of(&expected.change) && agrees(&expected.change, state, fresh) {
            continue;
        }
        match fresh {
            Fresh::Mine | Fresh::MineOpen => {
                if let Some(mine) = state.mine.data.as_mut() {
                    patch_mine(&expected.change, mine);
                }
            }
            Fresh::Reviews => {
                if let Some(reviews) = state.reviews.data.as_mut() {
                    patch_reviews(&expected.change, reviews);
                }
            }
            Fresh::Issues => {
                if let Some(issues) = state.issues.data.as_mut() {
                    patch_issues(&expected.change, issues);
                }
            }
            Fresh::Inbox => {
                if let Some(notes) = state.inbox.data.as_mut() {
                    patch_inbox(&expected.change, notes);
                }
            }
        }
        kept.push(expected);
    }
    state.expected = kept;
}
