//! A pull request as the lists read it, and the two things the lists say of it: the group it is in
//! and the word that says why (set 001, Karar 8).

/// How far the pull request is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Open,
    Merged,
    Closed,
}

/// What its checks say together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Checks {
    /// It has none.
    #[default]
    None,
    Pass,
    Fail,
    Running,
}

/// The checks of its last commit: the state they say together, and how many of each kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CheckCount {
    pub state: Checks,
    pub failed: usize,
    pub running: usize,
    pub passed: usize,
    pub skipped: usize,
}

/// What the reviews decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Review {
    /// No review is asked of it, or none has been given where one is not required.
    None,
    Approved,
    Changes,
    /// A review is required and not given.
    Required,
}

/// Whether it can merge into its base: GitHub says `UNKNOWN` until it has worked it out, and that is
/// not a conflict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Merge {
    Clean,
    Conflicting,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pull {
    /// GitHub's id of it (the node id a mutation takes).
    pub node_id: String,
    /// `owner/name`.
    pub repo: String,
    pub number: u64,
    pub title: String,
    pub url: String,
    pub draft: bool,
    pub state: State,
    pub author: String,
    pub head: String,
    pub base: String,
    pub created_at: String,
    pub updated_at: String,
    pub merge: Merge,
    pub review: Review,
    /// How many people and teams a review is asked of.
    pub requested: usize,
    pub checks: CheckCount,
    /// What the author is to the repository (`FIRST_TIME_CONTRIBUTOR`, `MEMBER`…).
    pub association: String,
}

/// The groups of My pull requests, in the order they stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MineGroup {
    Needs,
    Ready,
    InReview,
    Draft,
    Merged,
    Closed,
}

/// The word of the row, by priority: Conflicts, Changes, Approved, Waiting, none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Word {
    Conflicts,
    Changes,
    Approved,
    Waiting,
    None,
}

impl Word {
    #[must_use]
    pub fn text(self) -> &'static str {
        match self {
            Self::Conflicts => "Conflicts",
            Self::Changes => "Changes",
            Self::Approved => "Approved",
            Self::Waiting => "Waiting",
            Self::None => "",
        }
    }
}

impl Pull {
    #[must_use]
    pub fn word(&self) -> Word {
        if self.merge == Merge::Conflicting {
            Word::Conflicts
        } else if self.review == Review::Changes {
            Word::Changes
        } else if self.review == Review::Approved {
            Word::Approved
        } else if self.review == Review::Required || self.requested > 0 {
            Word::Waiting
        } else {
            Word::None
        }
    }

    /// Whether nothing but the merge is left to do: no change asked, nothing failing, no conflict, and
    /// the review given or not wanted.
    #[must_use]
    pub fn ready(&self) -> bool {
        self.merge != Merge::Conflicting
            && matches!(self.checks.state, Checks::Pass | Checks::None)
            && (self.review == Review::Approved
                || (self.review == Review::None && self.requested == 0))
    }

    /// What is asked of the person: a failing check, a change asked or a conflict.
    #[must_use]
    pub fn needs_you(&self) -> bool {
        self.checks.state == Checks::Fail
            || self.review == Review::Changes
            || self.merge == Merge::Conflicting
    }

    /// The group of My pull requests it is in. A draft is in its own whatever its checks say: it is
    /// the person's work in progress.
    #[must_use]
    pub fn mine_group(&self) -> MineGroup {
        match self.state {
            State::Merged => MineGroup::Merged,
            State::Closed => MineGroup::Closed,
            State::Open if self.draft => MineGroup::Draft,
            State::Open if self.needs_you() => MineGroup::Needs,
            State::Open if self.ready() => MineGroup::Ready,
            State::Open => MineGroup::InReview,
        }
    }

    /// `acme/api#231`: what the pull request is called in a pane's name, a copy and a prompt.
    #[must_use]
    pub fn reference(&self) -> String {
        format!("{}#{}", self.repo, self.number)
    }
}

#[cfg(test)]
pub fn fixture(number: u64) -> Pull {
    Pull {
        node_id: format!("PR_{number}"),
        repo: "acme/api".to_owned(),
        number,
        title: "A change".to_owned(),
        url: format!("https://github.com/acme/api/pull/{number}"),
        draft: false,
        state: State::Open,
        author: "ada".to_owned(),
        head: "ada/change".to_owned(),
        base: "main".to_owned(),
        created_at: "2026-11-01T10:00:00Z".to_owned(),
        updated_at: "2026-11-09T10:00:00Z".to_owned(),
        merge: Merge::Clean,
        review: Review::Required,
        requested: 1,
        checks: CheckCount {
            state: Checks::Pass,
            passed: 3,
            ..CheckCount::default()
        },
        association: "MEMBER".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(change: impl FnOnce(&mut Pull)) -> Pull {
        let mut pull = fixture(1);
        change(&mut pull);
        pull
    }

    #[test]
    fn the_word_is_the_first_that_applies_of_conflicts_changes_approved_waiting() {
        let all = with(|p| {
            p.merge = Merge::Conflicting;
            p.review = Review::Changes;
        });
        assert_eq!(all.word(), Word::Conflicts);
        assert_eq!(with(|p| p.review = Review::Changes).word(), Word::Changes);
        assert_eq!(with(|p| p.review = Review::Approved).word(), Word::Approved);
        assert_eq!(with(|_| ()).word(), Word::Waiting);
        let none = with(|p| {
            p.review = Review::None;
            p.requested = 0;
        });
        assert_eq!(none.word(), Word::None);
        // A review asked of someone, where none is required, is waiting.
        assert_eq!(with(|p| p.review = Review::None).word(), Word::Waiting);
    }

    #[test]
    fn a_failing_check_a_change_asked_or_a_conflict_needs_the_person() {
        assert_eq!(
            with(|p| p.checks.state = Checks::Fail).mine_group(),
            MineGroup::Needs
        );
        assert_eq!(
            with(|p| p.review = Review::Changes).mine_group(),
            MineGroup::Needs
        );
        assert_eq!(
            with(|p| p.merge = Merge::Conflicting).mine_group(),
            MineGroup::Needs
        );
    }

    #[test]
    fn an_unknown_merge_state_is_not_a_conflict() {
        let pull = with(|p| {
            p.merge = Merge::Unknown;
            p.review = Review::Approved;
        });
        assert_eq!(pull.mine_group(), MineGroup::Ready);
        assert_ne!(pull.word(), Word::Conflicts);
    }

    #[test]
    fn ready_is_approved_or_not_asked_with_the_checks_passed_or_none() {
        let approved = with(|p| p.review = Review::Approved);
        assert_eq!(approved.mine_group(), MineGroup::Ready);
        let unasked = with(|p| {
            p.review = Review::None;
            p.requested = 0;
            p.checks.state = Checks::None;
        });
        assert_eq!(unasked.mine_group(), MineGroup::Ready);
        let running = with(|p| {
            p.review = Review::Approved;
            p.checks.state = Checks::Running;
        });
        assert_eq!(running.mine_group(), MineGroup::InReview);
        assert_eq!(with(|_| ()).mine_group(), MineGroup::InReview);
    }

    #[test]
    fn a_draft_is_a_draft_whatever_its_checks_say() {
        let draft = with(|p| {
            p.draft = true;
            p.checks.state = Checks::Fail;
        });
        assert_eq!(draft.mine_group(), MineGroup::Draft);
    }

    #[test]
    fn a_pull_request_that_is_over_is_merged_or_closed() {
        assert_eq!(
            with(|p| p.state = State::Merged).mine_group(),
            MineGroup::Merged
        );
        assert_eq!(
            with(|p| p.state = State::Closed).mine_group(),
            MineGroup::Closed
        );
    }
}
