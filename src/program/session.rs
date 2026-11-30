//! What the program holds while it runs: what GitHub last said of each list, whether `gh` is there and
//! signed in, and the threads that ask. The page reads it through `api/`; nothing here knows the page.
//!
//! One thing asks GitHub for a list at a time (a list being asked is `loading`), the answer is kept
//! with the moment it came, and every change of what is held is a new `generation`, which what listens
//! (the topic of the page) waits on.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::json;

use crate::expect::{self, Change, Expected, Fresh};
use crate::github::exec::Gh;
use crate::github::log;
use crate::github::read::{self, Mine, Reviewing};
use crate::github::write::{Failed, Write, prepare};
use crate::github::{Client, Problem, queries};
use crate::model::detail::{DiscussionDetail, IssueDetail, PullDetail};
use crate::model::diff::FileDiff;
use crate::model::issue::Issue;
use crate::model::new::{Created, Options as NewOptions};
use crate::model::note::Note;
use crate::model::pull::{Checks, Pull};
use crate::model::time;
use crate::state::Paths;
use crate::work::bateri::{self, Place};
use crate::work::handoff::Thread;
use crate::work::runner::Runner;
use crate::work::{self, Setup};

/// How often the lists the person looks at are asked again, and what `⌘R` does at once.
pub const REFRESH_EVERY: Duration = Duration::from_secs(300);

/// How often the person's open pull requests are asked for alone while the checks of some of them run: one
/// search, so that a check that ends is seen within the half minute.
pub const CHECKS_EVERY: Duration = Duration::from_secs(30);

/// How often the notifications are asked again: GitHub's own least wait between two askings of them
/// (`X-Poll-Interval`, which `gh api` does not show without a flag the pen does not use).
pub const INBOX_EVERY: Duration = Duration::from_secs(60);

/// How many of the checks that ended are kept to tell the page, the last.
const FINISHED_KEPT: usize = 5;

/// How far before a new issue was sent GitHub is looked at for it, where the answer was lost, seconds:
/// the person's clock and GitHub's are not the same.
const LOOK_BACK_SECONDS: u64 = 30;

/// The days a merged or closed pull request stays in My pull requests.
pub const LATELY_DAYS: i64 = 14;

/// The four lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum List {
    Mine,
    Reviews,
    Inbox,
    Issues,
}

impl List {
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "mine" => Some(Self::Mine),
            "reviews" => Some(Self::Reviews),
            "inbox" => Some(Self::Inbox),
            "issues" => Some(Self::Issues),
            _ => None,
        }
    }

    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Mine => "mine",
            Self::Reviews => "reviews",
            Self::Inbox => "inbox",
            Self::Issues => "issues",
        }
    }
}

/// What a GitHub search looks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Pulls,
    Issues,
}

impl Kind {
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "pulls" => Some(Self::Pulls),
            "issues" => Some(Self::Issues),
            _ => None,
        }
    }
}

/// What a search found.
#[derive(Debug, Clone)]
pub enum Found {
    Pulls(Vec<Pull>),
    Issues(Vec<Issue>),
}

/// The search the page last asked for: its words, what it found, and why it did not.
#[derive(Debug, Clone)]
pub struct Search {
    pub kind: Kind,
    pub query: String,
    pub data: Option<Found>,
    pub error: Option<String>,
    pub loading: bool,
    pub at_epoch: Option<u64>,
}

/// Why a write was not made, or whether it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteError {
    /// The words are not what the write takes.
    Bad(String),
    /// It was not made: the words.
    Refused(String),
    /// Nothing says whether GitHub has it: the words. The program does not send it again.
    Lost(String),
}

/// An agent at work on a pull request or an issue: which, in which pane, and whether it has stopped
/// writing (it is done, or it waits for the person: which cannot be told).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Working {
    pub agent: &'static str,
    pub pane: String,
    pub idle: bool,
}

/// How often the panes of bateri are looked at for agents.
pub const AGENTS_EVERY: Duration = Duration::from_secs(3);

/// Why a pull request, an issue or a discussion could not be read: the words for the person, and whether
/// GitHub said it is not there (any more), as against not being able to ask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    pub words: String,
    pub gone: bool,
}

/// Whether `gh` is there and signed in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    /// Not yet looked at.
    Unknown,
    Missing,
    SignedOut(String),
    Ready,
}

/// What is held of one list.
#[derive(Debug, Clone)]
pub struct Slot<T> {
    pub data: Option<T>,
    /// Why the last asking failed, where it did.
    pub error: Option<String>,
    pub loading: bool,
    /// When the data came.
    pub at: Option<Instant>,
    /// When the data came, seconds since the epoch.
    pub at_epoch: Option<u64>,
}

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self {
            data: None,
            error: None,
            loading: false,
            at: None,
            at_epoch: None,
        }
    }
}

/// Everything held.
#[derive(Debug, Default)]
pub struct State {
    pub generation: u64,
    pub link: Option<Link>,
    pub login: Option<String>,
    /// GitHub's id of the person (what assigning them takes), where it told it.
    pub viewer_id: Option<String>,
    pub mine: Slot<Mine>,
    pub reviews: Slot<Reviewing>,
    pub issues: Slot<Vec<Issue>>,
    pub inbox: Slot<Vec<Note>>,
    /// The search the page last asked for.
    pub search: Option<Search>,
    /// GitHub asked to wait: until when (seconds since the epoch), where it said.
    pub paused: Option<Option<u64>>,
    /// The list the page last asked for.
    pub shown: Option<List>,
    /// A pane for `gh auth login` is open and waited for.
    pub signing_in: bool,
    /// The agents at work, by the reference of what they work on (`acme/api#231`).
    pub working: std::collections::HashMap<String, Working>,
    /// The file of the pull request or the issue each agent started in this run was handed (by the
    /// reference it works on): it is not put away while the agent is watched.
    pub contexts: std::collections::HashMap<String, std::path::PathBuf>,
    /// The checks of the person's pull requests that ended while they were seen to run.
    pub ended: Ended,
    /// A notification was marked read while the notifications were being asked for: what comes may have
    /// been made before it, so they are asked for once more.
    pub inbox_stale: bool,
    /// What the person wrote that GitHub's lists may not say yet (`expect.rs`).
    pub expected: Vec<Expected>,
    /// The person's own comments that wait in a review not sent yet, by the pull request (its node id), as
    /// the last look at it told: the only comments `pending_delete` takes out.
    pub pending_comments: std::collections::HashMap<String, Vec<String>>,
}

/// A pull request of the person's whose checks were running and have ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    pub repo: String,
    pub number: u64,
    pub title: String,
    /// All passed, or at least one failed.
    pub passed: bool,
    /// How many failed.
    pub failed: usize,
}

/// The checks that ended: how many ever (`seq`, which only goes up) and the last few.
#[derive(Debug, Default)]
pub struct Ended {
    pub seq: u64,
    pub items: Vec<Finished>,
}

impl State {
    fn note_ended(&mut self, items: Vec<Finished>) {
        for item in items {
            self.ended.seq += 1;
            self.ended.items.push(item);
        }
        let extra = self.ended.items.len().saturating_sub(FINISHED_KEPT);
        self.ended.items.drain(..extra);
    }
}

/// The pull requests of `new` whose checks were running in `old` and are not any more: only a pull request
/// seen running is one whose checks ended (one that came with its checks done, or was never seen, is not).
fn ended_between(old: &[Pull], new: &[Pull]) -> Vec<Finished> {
    new.iter()
        .filter_map(|pull| {
            let before = old
                .iter()
                .find(|before| before.repo == pull.repo && before.number == pull.number)?;
            if before.checks.state != Checks::Running {
                return None;
            }
            let passed = match pull.checks.state {
                Checks::Pass => true,
                Checks::Fail => false,
                Checks::Running | Checks::None => return None,
            };
            Some(Finished {
                repo: pull.repo.clone(),
                number: pull.number,
                title: pull.title.clone(),
                passed,
                failed: if passed { 0 } else { pull.checks.failed.max(1) },
            })
        })
        .collect()
}

impl std::fmt::Debug for Mine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Mine({} open)", self.open.len())
    }
}

impl std::fmt::Debug for Reviewing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Reviewing({} direct)", self.direct.len())
    }
}

type Clock = Box<dyn Fn() -> u64 + Send + Sync>;

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    client: Client,
    setup: Setup,
    runner: Arc<dyn Runner>,
    clock: Clock,
    refresh_every: Duration,
    agents_every: Duration,
    checks_every: Duration,
    inbox_every: Duration,
    started: std::sync::atomic::AtomicBool,
}

pub struct Session {
    shared: Arc<Shared>,
    pub paths: Paths,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a list asked for brought.
enum Loaded {
    Mine(Mine),
    Reviews(Reviewing),
    Issues(Vec<Issue>),
    Inbox(Vec<Note>),
}

fn now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

impl Session {
    #[must_use]
    pub fn new(
        gh: Arc<dyn Gh>,
        paths: Paths,
        setup: Setup,
        runner: Arc<dyn Runner>,
        refresh_every: Duration,
    ) -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(State::default()),
                changed: Condvar::new(),
                client: Client::new(gh),
                setup,
                runner,
                clock: Box::new(now_seconds),
                refresh_every,
                agents_every: AGENTS_EVERY,
                checks_every: CHECKS_EVERY,
                inbox_every: INBOX_EVERY,
                started: std::sync::atomic::AtomicBool::new(false),
            }),
            paths,
        }
    }

    /// The same, looking at the panes for agents every `every`: a test's.
    #[cfg(test)]
    #[must_use]
    pub fn with_agent_poll(mut self, every: Duration) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.agents_every = every;
        }
        self
    }

    /// The same, asking for the checks that run every `every` (not under a second, nor over five minutes).
    #[must_use]
    pub fn with_checks_poll(mut self, every: Duration) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.checks_every = every.clamp(Duration::from_secs(1), REFRESH_EVERY);
        }
        self
    }

    /// The same, asking for the notifications every `every`: a test's.
    #[cfg(test)]
    #[must_use]
    pub fn with_inbox_poll(mut self, every: Duration) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.inbox_every = every;
        }
        self
    }

    /// The same, with the clock at what `clock` says (seconds since the epoch): a test's.
    #[cfg(test)]
    #[must_use]
    pub fn with_clock(mut self, clock: impl Fn() -> u64 + Send + Sync + 'static) -> Self {
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.clock = Box::new(clock);
        }
        self
    }

    /// Whether GitHub asked to wait: a test's.
    #[cfg(test)]
    #[must_use]
    pub fn is_paused(&self) -> bool {
        lock(&self.shared.state).paused.is_some()
    }

    /// The way programs are run (`bateri` and the agents).
    #[must_use]
    pub fn runner(&self) -> &dyn Runner {
        &*self.shared.runner
    }

    /// Now, seconds since the epoch, as the session counts it.
    #[must_use]
    pub fn now(&self) -> u64 {
        (self.shared.clock)()
    }

    /// An agent was started in `pane` on `reference`: it has its mark at once, before the next look at
    /// the panes finds it.
    pub fn started(
        &self,
        reference: &str,
        agent: &'static str,
        pane: &str,
        context: &std::path::Path,
    ) {
        {
            let mut state = self.state();
            state
                .contexts
                .insert(reference.to_owned(), context.to_path_buf());
            state.working.insert(
                reference.to_owned(),
                Working {
                    agent,
                    pane: pane.to_owned(),
                    idle: false,
                },
            );
            state.generation += 1;
        }
        self.shared.changed.notify_all();
    }

    /// Puts away the folders of old runs in the state folder (`handoff::prune`), except those of the
    /// agents started in this run that are still at work. Says how many went.
    pub fn tidy(&self) -> usize {
        let Some(state) = self.paths.state.as_deref() else {
            return 0;
        };
        let in_use: Vec<std::path::PathBuf> = {
            let mut held = self.state();
            let State {
                working, contexts, ..
            } = &mut *held;
            contexts.retain(|reference, _| working.contains_key(reference));
            contexts.values().cloned().collect()
        };
        crate::work::handoff::prune(state, self.now(), &in_use)
    }

    /// Takes the keyboard to the pane of the agent at work on `reference`.
    ///
    /// # Errors
    ///
    /// The words that say why not.
    pub fn go_to_agent(&self, reference: &str) -> Result<(), String> {
        let pane = self
            .state()
            .working
            .get(reference)
            .map(|working| working.pane.clone())
            .ok_or_else(|| "No agent is at work on it".to_owned())?;
        bateri::focus(&*self.shared.runner, &pane)
    }

    /// The conversations of the pull request that are not resolved.
    ///
    /// # Errors
    ///
    /// The words that say why not.
    pub fn threads(&self, repo: &str, number: u64) -> Result<Vec<Thread>, String> {
        let answer = self.shared.client.threads(repo, number, &|| false);
        self.noted(answer)
    }

    /// The same, with the clock at `clock` (seconds since the epoch): a test's.
    pub fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.shared.state)
    }

    #[must_use]
    pub fn setup(&self) -> &Setup {
        &self.shared.setup
    }

    #[must_use]
    pub fn generation(&self) -> u64 {
        self.state().generation
    }

    /// Waits until what is held has changed since `generation`, or `limit` has passed.
    pub fn wait_change(&self, generation: u64, limit: Duration) {
        let state = self.state();
        if state.generation != generation {
            return;
        }
        let _ = self
            .shared
            .changed
            .wait_timeout(state, limit)
            .unwrap_or_else(PoisonError::into_inner);
    }

    /// Wakes what waits (a subscription that ended).
    pub fn wake(&self) {
        self.shared.changed.notify_all();
    }

    /// `gh` is there (asked of it once, by `gh --version`).
    #[must_use]
    pub fn gh_here(&self) -> bool {
        self.shared.client.here()
    }

    /// Whoever listens wants the lists: `gh` and the person are asked for, once, and the two lists the
    /// tabs' dots are of with them; and the lists are asked again every `refresh_every`.
    pub fn begin(&self) {
        use std::sync::atomic::Ordering;
        if self.shared.started.swap(true, Ordering::SeqCst) {
            return;
        }
        let shared = Arc::clone(&self.shared);
        std::thread::Builder::new()
            .name("ghpen-connect".to_owned())
            .spawn(move || connect(&shared))
            .map(drop)
            .unwrap_or(());
        let weak = Arc::downgrade(&self.shared);
        std::thread::Builder::new()
            .name("ghpen-tick".to_owned())
            .spawn(move || tick(&weak))
            .map(drop)
            .unwrap_or(());
        let weak = Arc::downgrade(&self.shared);
        std::thread::Builder::new()
            .name("ghpen-watch".to_owned())
            .spawn(move || watch(&weak))
            .map(drop)
            .unwrap_or(());
        // (Agents are looked for only where a pane can be made: that is where they were started.)
        if self.shared.setup.no_pane().is_none() {
            let weak = Arc::downgrade(&self.shared);
            std::thread::Builder::new()
                .name("ghpen-agents".to_owned())
                .spawn(move || watch_agents(&weak))
                .map(drop)
                .unwrap_or(());
        }
    }

    /// The page looks at `list`: it is asked for where nothing of it is held.
    pub fn want(&self, list: List) {
        let ask = {
            let mut state = self.state();
            let changed = state.shown != Some(list);
            state.shown = Some(list);
            let ready = state.link == Some(Link::Ready);
            let (empty, tried) = slot_wants(&state, list);
            if changed {
                state.generation += 1;
            }
            // (While GitHub asks to wait nothing is asked: a list that is not held would be asked for again
            // at every answer of the page.)
            ready && empty && !tried && state.paused.is_none()
        };
        if ask {
            fetch(&self.shared, list);
        }
    }

    /// The page looks at the search `query` for `kind`: it is asked for where it is not held.
    pub fn want_search(&self, kind: Kind, query: &str) {
        let ask = {
            let mut state = self.state();
            let same = state
                .search
                .as_ref()
                .is_some_and(|search| search.kind == kind && search.query == query);
            if !same {
                state.search = Some(Search {
                    kind,
                    query: query.to_owned(),
                    data: None,
                    error: None,
                    loading: false,
                    at_epoch: None,
                });
                state.generation += 1;
            }
            let ready = state.link == Some(Link::Ready) && state.paused.is_none();
            let open = state
                .search
                .as_ref()
                .is_some_and(|s| s.data.is_none() && s.error.is_none() && !s.loading);
            ready && open
        };
        if ask {
            fetch_search(&self.shared, kind, query.to_owned());
        }
    }

    /// `⌘R`: everything the person looks at is asked again, and a failure is tried again.
    pub fn refresh(&self) {
        let shared = &self.shared;
        let link = {
            let mut state = lock(&shared.state);
            for list in [List::Mine, List::Reviews, List::Inbox, List::Issues] {
                clear_error(&mut state, list);
            }
            state.paused = None;
            if let Some(search) = state.search.as_mut() {
                search.data = None;
                search.error = None;
            }
            state.generation += 1;
            state.link.clone()
        };
        shared.changed.notify_all();
        match link {
            Some(Link::Ready) => refresh_lists(shared),
            Some(Link::Unknown) => {}
            // (The first look at `gh` is still going on: a second one would only ask the same twice.)
            None if shared.started.load(std::sync::atomic::Ordering::SeqCst) => {}
            _ => {
                let shared = Arc::clone(shared);
                let _ = std::thread::Builder::new()
                    .name("ghpen-connect".to_owned())
                    .spawn(move || connect(&shared));
            }
        }
    }

    /// The pull request `number` of `repo` in full. What GitHub says that changes what the lists show
    /// (not signed in, asked to wait) is taken as the lists take it.
    ///
    /// # Errors
    ///
    /// The words that say why not.
    pub fn pull(&self, repo: &str, number: u64) -> Result<PullDetail, Unread> {
        let answer = self.shared.client.pull(repo, number, &|| false);
        let mut detail = self.noted_item(answer)?;
        self.state()
            .pending_comments
            .insert(detail.node_id.clone(), detail.own_pending.clone());
        // (The person is told as "you", not by their login.)
        let login = self.state().login.clone();
        if let Some(login) = login {
            for who in &mut detail.review.waiting {
                if who.eq_ignore_ascii_case(&login) {
                    "you".clone_into(who);
                }
            }
        }
        Ok(detail)
    }

    /// Whether `comment` is one of the person's own that waits in their review in the pull request `pull`
    /// (its node id), as the last look at that pull request told.
    #[must_use]
    pub fn holds_pending_comment(&self, pull: &str, comment: &str) -> bool {
        self.state()
            .pending_comments
            .get(pull)
            .is_some_and(|ids| ids.iter().any(|id| id == comment))
    }

    /// What was told of the comments that wait in the review of the pull request `pull`, or of every pull
    /// request, is let go: the review was sent or thrown away, and until the pull request is looked at
    /// again none of them is told to wait.
    pub fn forget_pending(&self, pull: Option<&str>) {
        let mut state = self.state();
        match pull {
            Some(pull) => {
                state.pending_comments.remove(pull);
            }
            None => state.pending_comments.clear(),
        }
    }

    /// `comment` was taken out of the review that waits (or it may have been): it is no more told to wait.
    pub fn took_pending(&self, comment: &str) {
        for ids in self.state().pending_comments.values_mut() {
            ids.retain(|id| id != comment);
        }
    }

    /// The issue `number` of `repo` in full.
    ///
    /// # Errors
    ///
    /// The words that say why not.
    pub fn issue(&self, repo: &str, number: u64) -> Result<IssueDetail, Unread> {
        let answer = self.shared.client.issue(repo, number, &|| false);
        let mut issue = self.noted_item(answer)?;
        // (Whether the person is on it is told here, where their id is held.)
        issue.assigned = self
            .person_id()
            .is_some_and(|me| issue.assignee_ids.contains(&me));
        Ok(issue)
    }

    /// The discussion `number` of `repo`.
    ///
    /// # Errors
    ///
    /// The words that say why not.
    pub fn discussion(&self, repo: &str, number: u64) -> Result<DiscussionDetail, Unread> {
        let answer = self.shared.client.discussion(repo, number, &|| false);
        self.noted_item(answer)
    }

    /// The change of `path` in the pull request `number` of `repo`.
    ///
    /// # Errors
    ///
    /// The words that say why not.
    pub fn file_diff(&self, repo: &str, number: u64, path: &str) -> Result<FileDiff, String> {
        let answer = self.shared.client.file_diff(repo, number, path, &|| false);
        self.noted(answer)
    }

    /// Makes one of the writes there are (`github/write.rs`). Once: where the answer is lost nothing is
    /// sent again, and the words say so. Where it was made, `change` (what the lists are to show of it)
    /// is put on what is held at once and kept until GitHub's lists say the same (`expect.rs`); where
    /// it was lost it is not: nothing says it was made.
    ///
    /// # Errors
    ///
    /// Why it was not made, or that it may have been.
    pub fn write(&self, write: &Write<'_>, change: Option<Change>) -> Result<(), WriteError> {
        match self.shared.client.write(write) {
            Ok(()) => {
                self.made(change);
                Ok(())
            }
            Err(failed) => Err(self.unmade(failed)),
        }
    }

    /// A write that was made: what the lists are to show of it is put on what is held at once and kept
    /// until GitHub's lists say the same.
    fn made(&self, change: Option<Change>) {
        if let Some(change) = change {
            let at = (self.shared.clock)();
            let mut state = self.state();
            // (What is being asked for now was asked before it: it is asked for once more.)
            if matches!(
                change,
                Change::NoteRead { .. } | Change::NoteDone { .. } | Change::AllRead { .. }
            ) {
                state.inbox_stale |= state.inbox.loading;
            }
            expect::apply(&mut state, &change);
            state.expected.push(Expected { change, at });
            state.generation += 1;
        }
        self.shared.changed.notify_all();
    }

    /// Writes an answer to a conversation on the code in the person's pending review. Where the person has
    /// none (`review` is `None`) one is begun first and left empty, because GitHub sends an answer at once
    /// where no pending review takes it: that is two writes, each made once. Where the second is not made the
    /// empty review stays, and the page, reading the pull request again, tells it.
    ///
    /// # Errors
    ///
    /// Why it was not made, or that it may have been.
    pub fn reply(
        &self,
        pull: &str,
        thread: &str,
        review: Option<&str>,
        body: &str,
    ) -> Result<(), WriteError> {
        // (What cannot be sent is said before a review is begun for it.)
        prepare(&Write::ThreadReply {
            thread,
            review: pull,
            body,
        })
        .map_err(WriteError::Bad)?;
        let begun;
        let review = if let Some(review) = review {
            review
        } else {
            let data = self
                .shared
                .client
                .send(&Write::StartReview { pull })
                .map_err(|failed| self.unmade(failed))?;
            self.made(None);
            let id = data
                .get("addPullRequestReview")
                .and_then(|made| made.get("pullRequestReview"))
                .and_then(|review| review.get("id"))
                .and_then(serde_json::Value::as_str);
            let Some(id) = id else {
                return Err(WriteError::Lost(
                    "GitHub began a review and did not say which: look at the pull request"
                        .to_owned(),
                ));
            };
            begun = id.to_owned();
            &begun
        };
        self.write(
            &Write::ThreadReply {
                thread,
                review,
                body,
            },
            None,
        )
    }

    fn unmade(&self, failed: Failed) -> WriteError {
        match failed {
            Failed::Bad(words) => WriteError::Bad(words),
            Failed::Lost(words) => WriteError::Lost(words),
            Failed::Refused(problem) => {
                WriteError::Refused(self.noted::<()>(Err(problem)).err().unwrap_or_default())
            }
        }
    }

    /// What the form of a new issue is told of `repo` (`owner/name`).
    ///
    /// # Errors
    ///
    /// The words that say why not.
    pub fn new_options(&self, repo: &str) -> Result<NewOptions, String> {
        let answer = self.shared.client.new_issue_options(repo, &|| false);
        self.noted(answer)
    }

    /// Makes the issue `write` is (`Write::CreateIssue`), once. Where the answer is lost, GitHub is
    /// asked for the issues the person opened in `repo` since a little before it was sent: where one has
    /// the title it was made, and is told as made; where none has it, it was not, and the person may send
    /// it again; where that cannot be asked, nothing is known and the write is `Lost`. A made issue is
    /// put on the person's list where it is theirs (`assigned`).
    ///
    /// # Errors
    ///
    /// Why it was not made, or that it may have been.
    pub fn create_issue(
        &self,
        repo: &str,
        write: &Write<'_>,
        title: &str,
        assigned: bool,
    ) -> Result<Created, WriteError> {
        let since = time::moment_of((self.shared.clock)().saturating_sub(LOOK_BACK_SECONDS));
        let created = match self.shared.client.send(write) {
            Ok(data) => match crate::github::create::read_created(&data) {
                Some(created) => created,
                // (GitHub took it, and what it answered is not read: the issue is there, and where it
                // is not found it is not said to be a no.)
                None => self.look_for(
                    repo,
                    &since,
                    title,
                    "GitHub answered with something that is not the issue it made",
                    true,
                )?,
            },
            Err(Failed::Lost(words)) => self.look_for(repo, &since, title, &words, false)?,
            Err(failed) => return Err(self.unmade(failed)),
        };
        if assigned {
            // (The repository as GitHub spells it, which the person may not have typed.)
            let repo =
                crate::github::create::repo_of(&created.url).unwrap_or_else(|| repo.to_owned());
            self.made(Some(Change::Assigned {
                issue: Issue {
                    node_id: created.id.clone(),
                    repo,
                    number: created.number,
                    title: created.title.clone(),
                    url: created.url.clone(),
                    updated_at: time::moment_of((self.shared.clock)()),
                    closed: false,
                    labels: Vec::new(),
                    status: None,
                },
            }));
        }
        Ok(created)
    }

    /// Where the answer to a new issue was lost: whether it is among the issues the person opened.
    /// `answered` is where GitHub did answer, with what could not be read: not finding the issue is not
    /// a no then.
    fn look_for(
        &self,
        repo: &str,
        since: &str,
        title: &str,
        lost: &str,
        answered: bool,
    ) -> Result<Created, WriteError> {
        let may = format!(
            "{lost}. It may have been made: look at the repository's issues before pressing Create again"
        );
        let Some(login) = self.state().login.clone() else {
            return Err(WriteError::Lost(may));
        };
        match self
            .shared
            .client
            .find_created(repo, &login, since, title, &|| false)
        {
            Ok(Some(created)) => Ok(created),
            Ok(None) if answered => Err(WriteError::Lost(may)),
            Ok(None) => Err(WriteError::Refused(format!(
                "{lost}. GitHub does not have the issue: it was not made, and Create can be pressed again"
            ))),
            Err(_) => Err(WriteError::Lost(may)),
        }
    }

    /// GitHub's id of the person, where it has been told: what takes them onto an issue or off it.
    #[must_use]
    pub fn viewer_id(&self) -> Option<String> {
        self.state().viewer_id.clone()
    }

    /// GitHub's id of the person, asked of GitHub now where the first look at `gh` did not get it (GitHub
    /// asked to wait, or failed, or has not answered yet): a refresh asks for the lists, not for who the
    /// person is. `None` where GitHub still does not say.
    #[must_use]
    pub fn person_id(&self) -> Option<String> {
        if let Some(id) = self.viewer_id() {
            return Some(id);
        }
        let (login, id) = self.shared.client.who(&|| false).ok()?;
        let mut state = self.state();
        if state.viewer_id.is_none() {
            state.viewer_id.clone_from(&id);
        }
        if state.login.is_none() {
            state.login = Some(login);
            state.generation += 1;
            drop(state);
            self.shared.changed.notify_all();
        }
        id
    }

    /// The issue as My issues holds it, where it is one of them.
    #[must_use]
    pub fn issue_row(&self, repo: &str, number: u64) -> Option<Issue> {
        self.state().issues.data.as_ref().and_then(|issues| {
            issues
                .iter()
                .find(|issue| issue.repo == repo && issue.number == number)
                .cloned()
        })
    }

    /// The part of the log of the job `job` of `repo` that says what went wrong.
    ///
    /// # Errors
    ///
    /// The words that say why not.
    pub fn failure_log(&self, repo: &str, job: u64) -> Result<log::Excerpt, String> {
        let answer = self
            .shared
            .client
            .job_log(repo, job, log::READ_MOST, &|| false);
        self.noted(answer.map(|text| log::excerpt(&text)))
    }

    /// The repository of the folder the pen was opened in, where it is one of GitHub's.
    #[must_use]
    pub fn folder_repo(&self) -> Option<String> {
        let folder = self.shared.setup.folder.as_deref()?;
        self.shared.client.repo_of(folder, &|| false)
    }

    /// What came of asking GitHub for one pull request, issue or discussion: as `noted`, and whether the
    /// answer was that it is not there.
    fn noted_item<T>(&self, answer: Result<T, Problem>) -> Result<T, Unread> {
        let gone = matches!(answer, Err(Problem::Gone(_)));
        self.noted(answer).map_err(|words| Unread { words, gone })
    }

    /// What came of asking GitHub, as words; and what it says of the link is kept for the lists.
    fn noted<T>(&self, answer: Result<T, Problem>) -> Result<T, String> {
        match answer {
            Ok(value) => Ok(value),
            Err(problem) => {
                let words = problem.words();
                {
                    let mut state = self.state();
                    if keep_link(&mut state, problem, (self.shared.clock)()) {
                        state.generation += 1;
                    }
                }
                self.shared.changed.notify_all();
                Err(words)
            }
        }
    }

    /// Opens a pane of bateri that runs `gh auth login`, and looks again when it ends.
    ///
    /// # Errors
    ///
    /// Why no pane was made.
    pub fn sign_in(&self) -> Result<(), String> {
        if let Some(why) = self.shared.setup.no_pane() {
            return Err(why);
        }
        let folder = self
            .shared
            .setup
            .folder
            .clone()
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let program: Vec<String> = ["gh", "auth", "login"].map(str::to_owned).into();
        let pane = bateri::launch(
            &*self.shared.runner,
            Place::Split,
            &folder,
            "gh auth login",
            &program,
        )
        .map_err(|no| no.why)?;
        {
            let mut state = self.state();
            state.signing_in = true;
            state.generation += 1;
        }
        self.shared.changed.notify_all();
        let shared = Arc::clone(&self.shared);
        std::thread::Builder::new()
            .name("ghpen-sign-in".to_owned())
            .spawn(move || {
                bateri::wait(&*shared.runner, &pane);
                {
                    let mut state = lock(&shared.state);
                    state.signing_in = false;
                    state.generation += 1;
                }
                shared.changed.notify_all();
                connect(&shared);
            })
            .map(drop)
            .map_err(|why| format!("the sign-in cannot be waited for: {why}"))
    }
}

/// How long the lists are let be where GitHub asked to wait and did not say until when (a refused write
/// does not): the half of a minute is what its secondary limit asks for at least.
const WAIT_SECONDS: u64 = 60;

/// The least the lists are let be: an hour GitHub gave that has passed already is no reason to ask again
/// at once, over and over.
const WAIT_LEAST_SECONDS: u64 = 10;

/// Until when the lists are let be: where GitHub said, then (and not for less than `WAIT_LEAST_SECONDS`);
/// else a minute from `now`. A wait with no end would stop everything until `⌘R`.
fn wait_until(until: Option<u64>, now: u64) -> Option<u64> {
    Some(until.map_or(now + WAIT_SECONDS, |until| {
        until.max(now + WAIT_LEAST_SECONDS)
    }))
}

/// What GitHub said of the link (not there, not signed in, asked to wait) is kept; whether it was
/// something to keep.
fn keep_link(state: &mut State, problem: Problem, now: u64) -> bool {
    match problem {
        Problem::Missing => state.link = Some(Link::Missing),
        Problem::SignedOut(why) => state.link = Some(Link::SignedOut(why)),
        Problem::RateLimited { until } => state.paused = Some(wait_until(until, now)),
        Problem::Failed(_) | Problem::Gone(_) => return false,
    }
    true
}

fn fetch_search(shared: &Arc<Shared>, kind: Kind, query: String) {
    {
        let mut state = lock(&shared.state);
        let Some(search) = state.search.as_mut() else {
            return;
        };
        search.loading = true;
        state.generation += 1;
    }
    shared.changed.notify_all();
    let work = Arc::clone(shared);
    let asked = query.clone();
    let spawned = std::thread::Builder::new()
        .name("ghpen-search".to_owned())
        .spawn(move || {
            let answer = search(&work, kind, &asked);
            settle_search(&work, kind, &asked, answer);
        });
    if spawned.is_err() {
        settle_search(
            shared,
            kind,
            &query,
            Err(Problem::Failed(
                "a thread for asking GitHub could not be made".to_owned(),
            )),
        );
    }
}

fn search(shared: &Shared, kind: Kind, query: &str) -> Result<Found, Problem> {
    let client = &shared.client;
    match kind {
        Kind::Pulls => {
            let variables = json!({ "query": queries::search::pulls(query) });
            let data =
                client.graphql("SearchPulls", &queries::search_pulls(), &variables, &|| {
                    false
                })?;
            read::found_pulls(&data).map(Found::Pulls)
        }
        Kind::Issues => {
            let variables = json!({ "query": queries::search::issues(query) });
            let data =
                client.graphql("SearchIssues", queries::SEARCH_ISSUES, &variables, &|| {
                    false
                })?;
            read::issues(&data).map(Found::Issues)
        }
    }
}

fn settle_search(shared: &Shared, kind: Kind, query: &str, answer: Result<Found, Problem>) {
    let epoch = (shared.clock)();
    {
        let mut state = lock(&shared.state);
        // (The person has gone on to other words: what came is not for them.)
        let current = state
            .search
            .as_ref()
            .is_some_and(|search| search.kind == kind && search.query == query);
        if current {
            match answer {
                Ok(found) => {
                    if let Some(search) = state.search.as_mut() {
                        search.loading = false;
                        search.error = None;
                        search.data = Some(found);
                        search.at_epoch = Some(epoch);
                    }
                }
                Err(problem) => {
                    let words = problem.words();
                    let kept = keep_link(&mut state, problem, epoch);
                    let ready = state.paused.is_none() && state.link == Some(Link::Ready);
                    if let Some(search) = state.search.as_mut() {
                        search.loading = false;
                        search.error = (ready || !kept).then_some(words);
                    }
                }
            }
        }
        state.generation += 1;
    }
    shared.changed.notify_all();
}

fn slot_wants(state: &State, list: List) -> (bool, bool) {
    match list {
        List::Mine => (
            state.mine.data.is_none() && !state.mine.loading,
            state.mine.error.is_some(),
        ),
        List::Reviews => (
            state.reviews.data.is_none() && !state.reviews.loading,
            state.reviews.error.is_some(),
        ),
        List::Inbox => (
            state.inbox.data.is_none() && !state.inbox.loading,
            state.inbox.error.is_some(),
        ),
        List::Issues => (
            state.issues.data.is_none() && !state.issues.loading,
            state.issues.error.is_some(),
        ),
    }
}

fn clear_error(state: &mut State, list: List) {
    match list {
        List::Mine => state.mine.error = None,
        List::Reviews => state.reviews.error = None,
        List::Inbox => state.inbox.error = None,
        List::Issues => state.issues.error = None,
    }
}

/// Looks at `gh` and at who it is signed in as, and asks for the first lists.
fn connect(shared: &Arc<Shared>) {
    let set = |link: Link, login: Option<String>| {
        let mut state = lock(&shared.state);
        state.link = Some(link);
        if login.is_some() {
            state.login = login;
        }
        state.generation += 1;
        drop(state);
        shared.changed.notify_all();
    };
    if !shared.client.here() {
        set(Link::Missing, None);
        return;
    }
    match shared.client.who(&|| false) {
        Ok((login, id)) => {
            lock(&shared.state).viewer_id = id;
            set(Link::Ready, Some(login));
            refresh_lists(shared);
        }
        Err(Problem::Missing) => set(Link::Missing, None),
        Err(Problem::SignedOut(why)) => set(Link::SignedOut(why), None),
        Err(Problem::RateLimited { until }) => {
            let mut state = lock(&shared.state);
            state.link = Some(Link::Ready);
            state.paused = Some(wait_until(until, (shared.clock)()));
            state.generation += 1;
            drop(state);
            shared.changed.notify_all();
        }
        Err(Problem::Failed(why) | Problem::Gone(why)) => {
            // `gh` answered, but not the person: it is not known whether they are signed in; the
            // reason is on the list that is asked.
            set(Link::Ready, None);
            let mut state = lock(&shared.state);
            state.mine.error = Some(why);
            state.generation += 1;
            drop(state);
            shared.changed.notify_all();
        }
    }
}

/// Asks again for the lists the tabs' dots are of, and the one the page looks at.
fn refresh_lists(shared: &Arc<Shared>) {
    let shown = lock(&shared.state).shown;
    fetch(shared, List::Mine);
    fetch(shared, List::Reviews);
    // (The inbox is asked each time as well: the dot of its tab is of it.)
    fetch(shared, List::Inbox);
    if shown == Some(List::Issues) {
        fetch(shared, List::Issues);
    }
}

/// Whether GitHub asked to wait: nothing is asked for on the side until the lists are asked again.
fn waiting(shared: &Shared) -> bool {
    lock(&shared.state).paused.is_some()
}

/// Lets go of the wait GitHub asked for where its end has come, and whether it did.
fn release_wait(shared: &Shared) -> bool {
    let mut state = lock(&shared.state);
    let over = state.link == Some(Link::Ready)
        && matches!(state.paused, Some(Some(until)) if until <= (shared.clock)());
    if over {
        state.paused = None;
        state.generation += 1;
    }
    over
}

/// What is asked between the five minutes: the person's pull requests alone every half minute while the
/// checks of some run, and the notifications every minute (the dot of their tab). Nothing while GitHub
/// asked to wait, or `gh` is not signed in.
fn watch(shared: &Weak<Shared>) {
    let step = Duration::from_millis(100);
    let mut checks = Duration::ZERO;
    let mut inbox = Duration::ZERO;
    loop {
        std::thread::sleep(step);
        let Some(shared) = shared.upgrade() else {
            return;
        };
        checks += step;
        inbox += step;
        // (A wait that is over is let go of at once, not at the next of the five minutes.)
        if release_wait(&shared) {
            shared.changed.notify_all();
            refresh_lists(&shared);
        }
        if checks >= shared.checks_every {
            checks = Duration::ZERO;
            // (Not while the whole list is asked for: an answer that was asked for before this one would
            // put back what this one has taken out, and the end of the checks would be told twice.)
            let (ready, running) = {
                let state = lock(&shared.state);
                (
                    state.link == Some(Link::Ready),
                    !state.mine.loading
                        && state.mine.data.as_ref().is_some_and(|mine| {
                            mine.open
                                .iter()
                                .any(|pull| pull.checks.state == Checks::Running)
                        }),
                )
            };
            if ready && running && !waiting(&shared) {
                poll_checks(&shared);
            }
        }
        if inbox >= shared.inbox_every {
            inbox = Duration::ZERO;
            if lock(&shared.state).link == Some(Link::Ready) && !waiting(&shared) {
                fetch(&shared, List::Inbox);
            }
        }
    }
}

/// Asks for the person's open pull requests alone and puts what GitHub says in the ones held, to see the
/// checks that run end. Where one came or went the whole list is asked for instead. A failure is not said:
/// the lists' own asking says it, and this is asked again in the half minute.
fn poll_checks(shared: &Arc<Shared>) {
    let never = || false;
    let variables = json!({ "open": queries::search::mine_open() });
    let asked = shared
        .client
        .graphql("MyOpen", &queries::my_open(), &variables, &never)
        .and_then(|data| read::mine_open(&data));
    match asked {
        Ok(open) => merge_open(shared, open),
        Err(Problem::RateLimited { until }) => {
            let mut state = lock(&shared.state);
            state.paused = Some(wait_until(until, (shared.clock)()));
            state.generation += 1;
            drop(state);
            shared.changed.notify_all();
        }
        Err(_) => {}
    }
}

fn merge_open(shared: &Arc<Shared>, open: Vec<Pull>) {
    let mut state = lock(&shared.state);
    let Some(held) = state.mine.data.as_ref() else {
        return;
    };
    let same = held.open.len() == open.len()
        && open.iter().all(|new| {
            held.open
                .iter()
                .any(|old| old.repo == new.repo && old.number == new.number)
        });
    if !same {
        // (One was opened, merged or closed: the groups are not the ones held.)
        drop(state);
        fetch(shared, List::Mine);
        return;
    }
    if held.open == open {
        return;
    }
    let ended = ended_between(&held.open, &open);
    if let Some(held) = state.mine.data.as_mut() {
        held.open = open;
    }
    let now = (shared.clock)();
    state.mine.at = Some(Instant::now());
    state.mine.at_epoch = Some(now);
    state.note_ended(ended);
    expect::reconcile(&mut state, Fresh::MineOpen, now);
    state.generation += 1;
    drop(state);
    shared.changed.notify_all();
}

fn tick(shared: &Weak<Shared>) {
    let step = Duration::from_millis(500);
    let mut waited = Duration::ZERO;
    loop {
        std::thread::sleep(step);
        let Some(shared) = shared.upgrade() else {
            return;
        };
        waited += step;
        if waited >= shared.refresh_every {
            waited = Duration::ZERO;
            let (ready, paused) = {
                let state = lock(&shared.state);
                (state.link == Some(Link::Ready), state.paused)
            };
            let still =
                paused.is_some_and(|until| until.is_none_or(|until| until > (shared.clock)()));
            if ready && !still {
                if paused.is_some() {
                    lock(&shared.state).paused = None;
                }
                refresh_lists(&shared);
            }
        }
    }
}

/// `owner/name#number` as a name of a pane, or nothing where it is not one.
fn reference_of(label: &str) -> Option<String> {
    let (repo, number) = label.rsplit_once('#')?;
    (crate::github::validate::repo(repo).is_some()
        && crate::github::validate::number(number).is_some())
    .then(|| label.to_owned())
}

/// The agents at work by what the panes of bateri say: the ones a pane named for a pull request or an
/// issue is running, the last one started of each, and whether each has stopped writing.
pub fn agents_at_work(
    terminals: &[bateri::Terminal],
    now: f64,
) -> std::collections::HashMap<String, Working> {
    let mut found = std::collections::HashMap::new();
    for one in work::at_work(terminals) {
        let Some(reference) = reference_of(one.label) else {
            continue;
        };
        // (A pane that says nothing of when it wrote is taken to be at work.)
        let idle = one
            .terminal
            .output_at
            .is_some_and(|at| bateri::idle(at, now));
        found.insert(
            reference,
            Working {
                agent: one.agent.name(),
                pane: one.terminal.id.clone(),
                idle,
            },
        );
    }
    found
}

/// Looks at the panes of bateri every `agents_every` for the agents that work on a pull request or an
/// issue, whoever started them, and tells the page what changed.
fn watch_agents(shared: &Weak<Shared>) {
    let step = Duration::from_millis(100);
    loop {
        let every = {
            let Some(shared) = shared.upgrade() else {
                return;
            };
            if let Some(terminals) = bateri::terminals(&*shared.runner) {
                #[allow(clippy::cast_precision_loss)]
                let now = (shared.clock)() as f64;
                let found = agents_at_work(&terminals, now);
                let changed = {
                    let mut state = lock(&shared.state);
                    if state.working == found {
                        false
                    } else {
                        state.working = found;
                        state.generation += 1;
                        true
                    }
                };
                if changed {
                    shared.changed.notify_all();
                }
            }
            shared.agents_every
        };
        let mut waited = Duration::ZERO;
        while waited < every {
            std::thread::sleep(step);
            waited += step;
            if shared.strong_count() == 0 {
                return;
            }
        }
    }
}

/// Asks for `list` in a thread of its own, unless it is being asked for.
fn fetch(shared: &Arc<Shared>, list: List) {
    {
        let mut state = lock(&shared.state);
        let loading = match list {
            List::Mine => &mut state.mine.loading,
            List::Reviews => &mut state.reviews.loading,
            List::Inbox => &mut state.inbox.loading,
            List::Issues => &mut state.issues.loading,
        };
        if *loading {
            return;
        }
        *loading = true;
        state.generation += 1;
    }
    shared.changed.notify_all();
    let shared = Arc::clone(shared);
    let spawned = std::thread::Builder::new()
        .name(format!("ghpen-{}", list.id()))
        .spawn({
            let shared = Arc::clone(&shared);
            move || {
                let answer = load(&shared, list);
                settle(&shared, list, answer);
            }
        });
    if spawned.is_err() {
        settle(
            &shared,
            list,
            Err(Problem::Failed(
                "a thread for asking GitHub could not be made".to_owned(),
            )),
        );
    }
}

fn load(shared: &Shared, list: List) -> Result<Loaded, Problem> {
    let client = &shared.client;
    let never = || false;
    let today = time::day_of((shared.clock)());
    let since = time::days_before(&today, LATELY_DAYS);
    match list {
        List::Mine => {
            let variables = json!({
                "open": queries::search::mine_open(),
                "merged": queries::search::mine_merged(&since),
                "closed": queries::search::mine_closed(&since),
            });
            let data = client.graphql("MyPulls", &queries::my_pulls(), &variables, &never)?;
            read::mine(&data).map(Loaded::Mine)
        }
        List::Reviews => {
            let variables = json!({
                "direct": queries::search::review_direct(),
                "teams": queries::search::review_teams(),
                "reviewed": queries::search::reviewed(),
            });
            let data =
                client.graphql("ReviewPulls", &queries::review_pulls(), &variables, &never)?;
            read::reviewing(&data).map(Loaded::Reviews)
        }
        List::Issues => {
            let variables = json!({
                "query": queries::search::assigned_issues(),
                "closed": queries::search::closed_issues(&since),
            });
            let data = client.graphql("MyIssues", queries::MY_ISSUES, &variables, &never)?;
            read::issues(&data).map(Loaded::Issues)
        }
        List::Inbox => {
            let text = client.rest("notifications?all=true&per_page=50", &never)?;
            read::notes(&text).map(Loaded::Inbox)
        }
    }
}

fn settle(shared: &Arc<Shared>, list: List, answer: Result<Loaded, Problem>) {
    let epoch = (shared.clock)();
    let mut again = false;
    {
        let mut state = lock(&shared.state);
        macro_rules! put {
            ($slot:ident, $value:expr) => {{
                state.$slot.loading = false;
                state.$slot.error = None;
                state.$slot.data = Some($value);
                state.$slot.at = Some(Instant::now());
                state.$slot.at_epoch = Some(epoch);
            }};
        }
        match answer {
            Ok(Loaded::Mine(value)) => {
                let ended = state
                    .mine
                    .data
                    .as_ref()
                    .map(|held| ended_between(&held.open, &value.open))
                    .unwrap_or_default();
                state.note_ended(ended);
                put!(mine, value);
                expect::reconcile(&mut state, Fresh::Mine, epoch);
            }
            Ok(Loaded::Reviews(value)) => {
                put!(reviews, value);
                expect::reconcile(&mut state, Fresh::Reviews, epoch);
            }
            Ok(Loaded::Issues(value)) => {
                put!(issues, value);
                expect::reconcile(&mut state, Fresh::Issues, epoch);
            }
            Ok(Loaded::Inbox(value)) => {
                again = std::mem::take(&mut state.inbox_stale);
                put!(inbox, value);
                expect::reconcile(&mut state, Fresh::Inbox, epoch);
            }
            Err(problem) => {
                let words = problem.words();
                match problem {
                    Problem::Missing => state.link = Some(Link::Missing),
                    Problem::SignedOut(why) => state.link = Some(Link::SignedOut(why)),
                    Problem::RateLimited { until } => state.paused = Some(wait_until(until, epoch)),
                    Problem::Failed(_) | Problem::Gone(_) => {}
                }
                let slot_error = state.paused.is_none() && state.link == Some(Link::Ready);
                match list {
                    List::Mine => {
                        state.mine.loading = false;
                        state.mine.error = slot_error.then_some(words);
                    }
                    List::Reviews => {
                        state.reviews.loading = false;
                        state.reviews.error = slot_error.then_some(words);
                    }
                    List::Inbox => {
                        state.inbox_stale = false;
                        state.inbox.loading = false;
                        state.inbox.error = slot_error.then_some(words);
                    }
                    List::Issues => {
                        state.issues.loading = false;
                        state.issues.error = slot_error.then_some(words);
                    }
                }
            }
        }
        state.generation += 1;
    }
    shared.changed.notify_all();
    if again {
        fetch(shared, List::Inbox);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane(id: &str, program: &str, label: &str, output_at: Option<f64>) -> bateri::Terminal {
        bateri::Terminal {
            id: id.to_owned(),
            running: true,
            program: Some(program.to_owned()),
            label: Some(label.to_owned()),
            output_at,
            started: None,
        }
    }

    #[test]
    fn a_name_of_a_pane_is_a_reference_only_where_it_is_owner_name_and_number() {
        assert_eq!(
            reference_of("acme/api#231").as_deref(),
            Some("acme/api#231")
        );
        for each in [
            "api#231",
            "acme/api",
            "acme/api#0",
            "acme/api#x",
            "-a/b#1",
            "",
        ] {
            assert_eq!(reference_of(each), None, "{each}");
        }
    }

    #[test]
    fn the_agents_at_work_are_the_panes_named_for_an_item_that_run_an_agent_and_say_if_they_stopped()
     {
        let panes = [
            pane("p1", "zsh", "acme/api#231", Some(100.0)),
            pane("p2", "claude", "scratch", Some(100.0)),
            pane("p3", "claude", "acme/api#231", Some(100.0)),
            pane("p4", "codex", "acme/web#96", Some(95.0)),
            pane("p5", "cursor-agent", "acme/api#7", None),
        ];
        let found = agents_at_work(&panes, 100.0);
        assert_eq!(found.len(), 3, "{found:?}");
        assert_eq!(found["acme/api#231"].agent, "Claude");
        assert_eq!(found["acme/api#231"].pane, "p3");
        assert!(!found["acme/api#231"].idle);
        assert_eq!(found["acme/web#96"].agent, "Codex");
        assert!(!found["acme/web#96"].idle);
        assert!(
            !found["acme/api#7"].idle,
            "a pane that says nothing of its writing is at work"
        );
        let later = agents_at_work(&panes, 130.0);
        assert!(later["acme/api#231"].idle);
        assert!(later["acme/web#96"].idle);
    }

    fn with_checks(number: u64, state: Checks, failed: usize) -> Pull {
        let mut pull = crate::model::pull::fixture(number);
        pull.checks.state = state;
        pull.checks.failed = failed;
        pull
    }

    #[test]
    fn checks_that_ended_are_the_ones_seen_running_and_no_others() {
        let before = [
            with_checks(1, Checks::Running, 0),
            with_checks(2, Checks::Running, 0),
            with_checks(3, Checks::Running, 0),
            with_checks(4, Checks::Pass, 0),
            with_checks(5, Checks::None, 0),
        ];
        let after = [
            with_checks(1, Checks::Pass, 0),
            with_checks(2, Checks::Fail, 2),
            with_checks(3, Checks::Running, 1),
            with_checks(4, Checks::Fail, 1),
            with_checks(5, Checks::Pass, 0),
            // Not seen before: it came with its checks done.
            with_checks(6, Checks::Pass, 0),
        ];
        let ended = ended_between(&before, &after);
        let which: Vec<(u64, bool, usize)> = ended
            .iter()
            .map(|item| (item.number, item.passed, item.failed))
            .collect();
        assert_eq!(which, [(1, true, 0), (2, false, 2)]);
        // Where nothing was held before, nothing ended.
        assert!(ended_between(&[], &after).is_empty());
        // Checks that ended with none failed counted say one.
        let odd = ended_between(
            &[with_checks(1, Checks::Running, 0)],
            &[with_checks(1, Checks::Fail, 0)],
        );
        assert_eq!(odd[0].failed, 1);
    }

    #[test]
    fn the_ended_are_counted_for_ever_and_the_last_few_are_kept() {
        let mut state = State::default();
        for number in 1..=7 {
            state.note_ended(vec![Finished {
                repo: "acme/api".to_owned(),
                number,
                title: "A change".to_owned(),
                passed: true,
                failed: 0,
            }]);
        }
        assert_eq!(state.ended.seq, 7);
        let kept: Vec<u64> = state.ended.items.iter().map(|item| item.number).collect();
        assert_eq!(kept, [3, 4, 5, 6, 7]);
    }

    /// `gh` that says nothing of any notification and counts how often it was asked for them.
    #[derive(Default)]
    struct Counting {
        notifications: std::sync::atomic::AtomicUsize,
    }

    impl Gh for Counting {
        fn run(
            &self,
            call: &crate::github::exec::Call<'_>,
            _stopped: &dyn Fn() -> bool,
        ) -> std::io::Result<crate::work::runner::Ran> {
            if call
                .args
                .iter()
                .any(|arg| arg.starts_with("notifications?"))
            {
                self.notifications
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            Ok(crate::work::runner::Ran {
                ok: true,
                out: "[]".to_owned(),
                err: String::new(),
            })
        }
    }

    struct NoRunner;

    impl crate::work::runner::Runner for NoRunner {
        fn run_with(
            &self,
            _program: &str,
            _args: &[String],
            _cwd: Option<&std::path::Path>,
            _env: &[(&str, &str)],
        ) -> std::io::Result<crate::work::runner::Ran> {
            Err(std::io::ErrorKind::NotFound.into())
        }
    }

    #[test]
    fn a_comment_is_held_as_waiting_in_the_pull_request_it_was_told_in_until_the_review_is_gone() {
        let session = Session::new(
            Arc::new(Counting::default()) as Arc<dyn Gh>,
            Paths { state: None },
            Setup {
                path: Vec::new(),
                in_bateri: false,
                folder: None,
            },
            Arc::new(NoRunner),
            Duration::from_secs(3600),
        );
        session.state().pending_comments.insert(
            "PR_one".to_owned(),
            vec!["PRRC_a".to_owned(), "PRRC_b".to_owned()],
        );
        session
            .state()
            .pending_comments
            .insert("PR_two".to_owned(), vec!["PRRC_c".to_owned()]);
        assert!(session.holds_pending_comment("PR_one", "PRRC_a"));
        // (A comment of one pull request is not one that waits in another.)
        assert!(!session.holds_pending_comment("PR_two", "PRRC_a"));
        assert!(!session.holds_pending_comment("PR_none", "PRRC_a"));
        // Taken out, it is not told to wait again.
        session.took_pending("PRRC_a");
        assert!(!session.holds_pending_comment("PR_one", "PRRC_a"));
        assert!(session.holds_pending_comment("PR_one", "PRRC_b"));
        // The review of one is sent: its comments are not told to wait, the other's are.
        session.forget_pending(Some("PR_one"));
        assert!(!session.holds_pending_comment("PR_one", "PRRC_b"));
        assert!(session.holds_pending_comment("PR_two", "PRRC_c"));
        // A review thrown away: none of them is.
        session.forget_pending(None);
        assert!(!session.holds_pending_comment("PR_two", "PRRC_c"));
    }

    #[test]
    fn notifications_asked_for_while_one_is_marked_read_are_asked_for_once_more() {
        let gh = Arc::new(Counting::default());
        let session = Session::new(
            Arc::clone(&gh) as Arc<dyn Gh>,
            Paths { state: None },
            Setup {
                path: Vec::new(),
                in_bateri: false,
                folder: None,
            },
            Arc::new(NoRunner),
            Duration::from_secs(3600),
        );
        // A marking with nothing being asked for leaves nothing to ask again.
        let read = |thread: &str| Change::NoteRead {
            thread: thread.to_owned(),
        };
        session
            .write(&Write::MarkRead { thread: "1001" }, Some(read("1001")))
            .unwrap();
        assert!(!session.state().inbox_stale);
        // One while they are asked for does: what comes was asked for before it.
        session.state().inbox.loading = true;
        session
            .write(&Write::MarkRead { thread: "1002" }, Some(read("1002")))
            .unwrap();
        assert!(session.state().inbox_stale);
        settle(&session.shared, List::Inbox, Ok(Loaded::Inbox(Vec::new())));
        let until = Instant::now() + Duration::from_secs(10);
        while gh.notifications.load(std::sync::atomic::Ordering::SeqCst) == 0
            && Instant::now() < until
        {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            gh.notifications.load(std::sync::atomic::Ordering::SeqCst),
            1
        );
        assert!(!session.state().inbox_stale);
    }

    #[test]
    fn a_wait_is_let_go_of_where_its_end_has_come_and_not_before() {
        let session = Session::new(
            Arc::new(Counting::default()) as Arc<dyn Gh>,
            Paths { state: None },
            Setup {
                path: Vec::new(),
                in_bateri: false,
                folder: None,
            },
            Arc::new(NoRunner),
            Duration::from_secs(3600),
        );
        let now = session.now();
        let held = |link: Option<Link>, paused: Option<Option<u64>>| {
            let mut state = session.state();
            state.link = link;
            state.paused = paused;
        };
        held(Some(Link::Ready), Some(Some(now + 100)));
        assert!(!release_wait(&session.shared));
        assert!(session.is_paused());
        held(Some(Link::Ready), Some(Some(now - 1)));
        assert!(release_wait(&session.shared));
        assert!(!session.is_paused());
        // (A wait with no end given is not let go of here: it was given one where it was made.)
        held(Some(Link::Ready), Some(None));
        assert!(!release_wait(&session.shared));
        held(Some(Link::Missing), Some(Some(now - 1)));
        assert!(!release_wait(&session.shared));
    }

    #[test]
    fn a_wait_that_has_no_end_of_its_own_ends_in_a_minute() {
        assert_eq!(wait_until(Some(500), 100), Some(500));
        assert_eq!(wait_until(None, 100), Some(160));
        assert_eq!(wait_until(Some(50), 100), Some(110));
        let mut state = State::default();
        assert!(keep_link(
            &mut state,
            Problem::RateLimited { until: None },
            1000
        ));
        assert_eq!(state.paused, Some(Some(1060)));
    }

    #[test]
    fn the_file_of_an_agent_started_in_this_run_and_still_watched_is_not_put_away() {
        let root = tempfile::tempdir().unwrap();
        let state = root.path().join("state");
        // A folder of a run long past, as the pen names them: a stamp, a dash and the reference.
        let folder = state.join("work").join(format!(
            "{}-acme-api-231",
            crate::work::handoff::stamp(1_000_000)
        ));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("context.md");
        std::fs::write(&file, "the file").unwrap();
        let session = Session::new(
            Arc::new(Counting::default()) as Arc<dyn Gh>,
            Paths {
                state: Some(state.clone()),
            },
            Setup {
                path: Vec::new(),
                in_bateri: false,
                folder: None,
            },
            Arc::new(NoRunner),
            Duration::from_secs(3600),
        );
        session.started("acme/api#231", "Claude", "p1", &file);
        // The agent is at work: its file stays however old.
        assert_eq!(session.tidy(), 0);
        assert!(file.exists());
        // It is gone from the panes: the file goes.
        session.state().working.clear();
        assert_eq!(session.tidy(), 1);
        assert!(!file.exists());
        assert!(session.state().contexts.is_empty());
    }

    mod written {
        use super::*;
        use crate::expect::PullTo;
        use crate::github::write::{Method, Reason};
        use crate::page_tests::{Canned, Mode, Writes};
        use crate::session::List;
        use std::sync::atomic::{AtomicU64, Ordering};

        const START: u64 = 1_795_000_000;
        const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

        fn session(gh: &Arc<Canned>) -> (Session, Arc<AtomicU64>) {
            let clock = Arc::new(AtomicU64::new(START));
            let seen = Arc::clone(&clock);
            let session = Session::new(
                Arc::clone(gh) as Arc<dyn Gh>,
                Paths { state: None },
                Setup {
                    path: Vec::new(),
                    in_bateri: false,
                    folder: None,
                },
                Arc::new(NoRunner),
                Duration::from_secs(3600),
            )
            .with_clock(move || seen.load(Ordering::SeqCst));
            for list in [List::Mine, List::Reviews, List::Issues, List::Inbox] {
                ask(&session, list);
            }
            (session, clock)
        }

        /// The list asked for and put, as a thread of the program does.
        fn ask(session: &Session, list: List) {
            let answer = load(&session.shared, list);
            settle(&session.shared, list, answer);
        }

        fn issue(session: &Session, number: u64) -> Option<bool> {
            let state = session.state();
            let issues = state.issues.data.as_ref().unwrap();
            issues
                .iter()
                .find(|issue| issue.number == number)
                .map(|issue| issue.closed)
        }

        fn pull(session: &Session, number: u64) -> Option<(crate::model::pull::State, bool)> {
            let state = session.state();
            let mine = state.mine.data.as_ref().unwrap();
            mine.open
                .iter()
                .chain(&mine.merged)
                .chain(&mine.closed)
                .find(|pull| pull.number == number)
                .map(|pull| (pull.state, pull.draft))
        }

        fn unread(session: &Session) -> Vec<String> {
            let state = session.state();
            let notes = state.inbox.data.as_ref().unwrap();
            notes
                .iter()
                .filter(|note| note.unread)
                .map(|note| note.id.clone())
                .collect()
        }

        fn close(session: &Session, number: u64, id: &str) -> Result<(), WriteError> {
            let change = Change::Issue {
                repo: "acme/api".to_owned(),
                number,
                closed: true,
                row: session.issue_row("acme/api", number),
            };
            session.write(
                &Write::CloseIssue {
                    issue: id,
                    reason: Reason::Completed,
                },
                Some(change),
            )
        }

        #[test]
        fn a_closed_issue_is_closed_in_the_list_at_once_and_while_the_index_says_it_is_open() {
            let gh = Canned::new(Mode::Fine);
            gh.lag();
            let (session, clock) = session(&gh);
            assert_eq!(issue(&session, 224), Some(false));
            close(&session, 224, "I_acme_api_224").unwrap();
            assert_eq!(issue(&session, 224), Some(true));
            // The asking that comes says it is open (the index of the search is behind): the record wins.
            ask(&session, List::Issues);
            assert_eq!(issue(&session, 224), Some(true));
            assert_eq!(session.state().expected.len(), 1);
            // The groups, the number the button says: made from the same list.
            let state = session.state();
            let issues = state.issues.data.as_ref().unwrap();
            let groups = crate::model::groups::issues(issues);
            assert_eq!(groups.last().unwrap().name, "Closed");
            assert_eq!(groups.last().unwrap().rows[0].number, 224);
            assert_eq!(issues.iter().filter(|issue| !issue.closed).count(), 5);
            drop(state);
            // Two minutes on, the list is GitHub's again.
            clock.fetch_add(crate::expect::KEEP_SECONDS, Ordering::SeqCst);
            ask(&session, List::Issues);
            assert_eq!(issue(&session, 224), Some(false));
            assert!(session.state().expected.is_empty());
        }

        #[test]
        fn a_record_is_done_with_where_the_list_says_the_same() {
            let gh = Canned::new(Mode::Fine);
            let (session, _) = session(&gh);
            close(&session, 224, "I_acme_api_224").unwrap();
            assert_eq!(session.state().expected.len(), 1);
            // GitHub's own answer now says it is closed (the fixture shows what the write did).
            ask(&session, List::Issues);
            assert_eq!(issue(&session, 224), Some(true));
            assert!(session.state().expected.is_empty());
        }

        #[test]
        fn a_pull_request_merged_or_made_ready_is_so_in_the_list_whatever_the_index_says() {
            let gh = Canned::new(Mode::Fine);
            gh.lag();
            let (session, _) = session(&gh);
            use crate::model::pull::State;
            assert_eq!(pull(&session, 231), Some((State::Open, false)));
            let merge = |number: u64, id: &str| {
                session.write(
                    &Write::MergePull {
                        pull: id,
                        method: Method::Squash,
                        head: HEAD,
                    },
                    Some(Change::Pull {
                        repo: "acme/api".to_owned(),
                        number,
                        to: PullTo::Merged,
                    }),
                )
            };
            merge(231, "PR_acme_api_231").unwrap();
            session
                .write(
                    &Write::ReadyPull {
                        pull: "PR_acme_api_233",
                    },
                    Some(Change::Pull {
                        repo: "acme/api".to_owned(),
                        number: 233,
                        to: PullTo::Ready,
                    }),
                )
                .unwrap();
            session
                .write(
                    &Write::ClosePull {
                        pull: "PR_acme_api_226",
                    },
                    Some(Change::Pull {
                        repo: "acme/api".to_owned(),
                        number: 226,
                        to: PullTo::Closed,
                    }),
                )
                .unwrap();
            ask(&session, List::Mine);
            assert_eq!(pull(&session, 231), Some((State::Merged, false)));
            assert_eq!(pull(&session, 233), Some((State::Open, false)));
            assert_eq!(pull(&session, 226), Some((State::Closed, false)));
            // The look at the open ones alone, while checks run, does not undo it either.
            let open = {
                let mut open = session.state().mine.data.as_ref().unwrap().open.clone();
                open.retain(|pull| pull.number != 231 && pull.number != 226);
                open
            };
            merge_open(&session.shared, open);
            assert_eq!(pull(&session, 233), Some((State::Open, false)));
            // The count of the button is of what is open.
            assert_eq!(session.state().mine.data.as_ref().unwrap().open.len(), 8);
            assert_eq!(session.state().expected.len(), 3);
        }

        #[test]
        fn where_the_first_look_did_not_say_who_the_person_is_a_write_asks_github_again() {
            // (The first look was told to wait: a refresh asks for the lists, not for the person.)
            let gh = Canned::new(Mode::Fine);
            let (fresh, _) = session(&gh);
            assert_eq!(fresh.viewer_id(), None);
            assert_eq!(fresh.person_id().as_deref(), Some("U_kgDOada"));
            assert_eq!(fresh.state().login.as_deref(), Some("ada"));
            // Held now: GitHub is not asked again.
            let asked = gh.runs().len();
            assert_eq!(fresh.person_id().as_deref(), Some("U_kgDOada"));
            assert_eq!(gh.runs().len(), asked);
            // Where GitHub still does not say, there is none, and the write says to try again.
            let waiting = Canned::new(Mode::Fine);
            let (told_to_wait, _) = session(&waiting);
            waiting.set_mode(Mode::RateLimited);
            assert_eq!(told_to_wait.person_id(), None);
        }

        #[test]
        fn taken_off_an_issue_it_leaves_the_list_and_a_notification_done_leaves_the_inbox() {
            let gh = Canned::new(Mode::Fine);
            gh.lag();
            let (session, _) = session(&gh);
            session.state().viewer_id = Some("U_kgDOada".to_owned());
            session
                .write(
                    &Write::Unassign {
                        subject: "I_acme_web_143",
                        person: "U_kgDOada",
                    },
                    Some(Change::Unassigned {
                        repo: "acme/web".to_owned(),
                        number: 143,
                    }),
                )
                .unwrap();
            ask(&session, List::Issues);
            assert_eq!(issue(&session, 143), None);
            session
                .write(
                    &Write::Done { thread: "1001" },
                    Some(Change::NoteDone {
                        thread: "1001".to_owned(),
                    }),
                )
                .unwrap();
            ask(&session, List::Inbox);
            assert_eq!(unread(&session), ["1002", "1003", "1004"]);
            assert!(
                !session
                    .state()
                    .inbox
                    .data
                    .as_ref()
                    .unwrap()
                    .iter()
                    .any(|note| note.id == "1001")
            );
        }

        #[test]
        fn every_notification_up_to_the_moment_is_read_and_the_ones_after_it_are_not() {
            let gh = Canned::new(Mode::Fine);
            gh.lag();
            let (session, _) = session(&gh);
            // The Inbox came at a moment: the notifications updated after it are not read by this.
            let upto = "2026-11-09T12:00:00Z";
            session
                .write(
                    &Write::MarkAllRead { at: upto },
                    Some(Change::AllRead {
                        upto: upto.to_owned(),
                    }),
                )
                .unwrap();
            assert_eq!(unread(&session), ["1001", "1002"]);
            ask(&session, List::Inbox);
            assert_eq!(unread(&session), ["1001", "1002"]);
        }

        #[test]
        fn a_write_that_was_lost_or_refused_changes_no_list_and_is_not_sent_again() {
            let gh = Canned::new(Mode::Fine);
            let (session, _) = session(&gh);
            let before = gh.runs().len();
            gh.set_writes(Writes::Lost);
            assert!(matches!(
                close(&session, 224, "I_acme_api_224"),
                Err(WriteError::Lost(_))
            ));
            gh.set_writes(Writes::Refused);
            assert!(matches!(
                close(&session, 224, "I_acme_api_224"),
                Err(WriteError::Refused(_))
            ));
            assert_eq!(issue(&session, 224), Some(false));
            assert!(session.state().expected.is_empty());
            // One run for each of the two (nothing sent again by the program).
            assert_eq!(gh.runs().len(), before + 2);
        }
    }
}
