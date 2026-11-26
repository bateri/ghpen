//! The page (src/view/) and the program's own handlers in one process, as a terminal runs them: the
//! kit's interpreter under pencere's host with no screen (`pencere-drive`), a clock the test moves,
//! the calls and the topic of `api/` served as `serve` serves them, over a `gh` of memory that answers
//! with the fixtures of test/stand-in/. Nothing here starts a process, reaches GitHub or reads the
//! person's login. What the page shows is read as words; what the person does is done to it as a
//! terminal does it.
//!
//! Each opens the interpreter (compiled once a run): `make test-page` runs them, in `make check`.

use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use pencere_drive::headless::{Error, Headless, InProcess};

use crate::github::exec::{Call, Gh};
use crate::options;
use crate::session::Session;
use crate::state::Paths;
use crate::work::Setup;
use crate::work::runner::{Ran, Runner};

/// A page as large as the docs' pictures, a page in the band where the head has the list's button, and
/// an 80 by 24 pane.
pub(crate) const WIDE: (f32, f32) = (1280.0, 800.0);
pub(crate) const MID: (f32, f32) = (1000.0, 720.0);
pub(crate) const PANE: (f32, f32) = (680.0, 440.0);

/// How long a test waits for what the program says on its own (a list, a call).
pub(crate) const WITHIN: Duration = Duration::from_secs(20);

pub(crate) type Page = Headless<InProcess>;

const VIEWER: &str = include_str!("../../test/stand-in/viewer.json");
const MY_PULLS: &str = include_str!("../../test/stand-in/my-pulls.json");
const MY_PULLS_DONE: &str = include_str!("../../test/stand-in/my-pulls-done.json");
const REVIEW_PULLS: &str = include_str!("../../test/stand-in/review-pulls.json");
const MY_ISSUES: &str = include_str!("../../test/stand-in/my-issues.json");
const SEARCH_PULLS: &str = include_str!("../../test/stand-in/search-pulls.json");
const SEARCH_ISSUES: &str = include_str!("../../test/stand-in/search-issues.json");
const JOB_LOG: &str = include_str!("../../test/stand-in/job-log.txt");
const NOTIFICATIONS: &str = include_str!("../../test/stand-in/notifications.json");
const RATE_LIMIT: &str = include_str!("../../test/stand-in/rate-limit.json");
const RATE_LIMITED: &str = include_str!("../../test/stand-in/rate-limited.json");

/// How the `gh` of a test stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mode {
    /// There, and signed in.
    Fine,
    /// Not installed.
    Missing,
    /// Installed, no account signed in.
    SignedOut,
    /// GitHub answers with an error.
    Failing,
    /// GitHub asks to wait.
    RateLimited,
}

/// `gh` as a test has it. What it was asked is kept: the arguments of each run, and for a GraphQL call
/// the name of its operation.
pub(crate) struct Canned {
    mode: Mutex<Mode>,
    asked: Mutex<Vec<(Vec<String>, String)>>,
    /// The checks that were running have ended.
    done: Mutex<bool>,
}

impl Canned {
    pub(crate) fn new(mode: Mode) -> Arc<Self> {
        Arc::new(Self {
            mode: Mutex::new(mode),
            asked: Mutex::new(Vec::new()),
            done: Mutex::new(false),
        })
    }

    pub(crate) fn set_mode(&self, mode: Mode) {
        *self.mode.lock().unwrap_or_else(PoisonError::into_inner) = mode;
    }

    /// From now on the checks that were running have ended.
    pub(crate) fn finish_checks(&self) {
        *self.done.lock().unwrap_or_else(PoisonError::into_inner) = true;
    }

    /// How many times the operation `name` was asked.
    pub(crate) fn times(&self, name: &str) -> usize {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|(_, operation)| operation == name)
            .count()
    }

    /// Every run of `gh`, as its arguments joined.
    pub(crate) fn runs(&self) -> Vec<String> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|(args, _)| args.join(" "))
            .collect()
    }

    /// The answer of the stand-in files for a question about one item: `pulls/acme-api-231.json` (what the
    /// script of the stand-in `gh` reads too).
    fn item(call: &Call<'_>, folder: &str, ending: &str) -> Option<String> {
        let body: serde_json::Value = serde_json::from_str(call.stdin?).ok()?;
        let variables = &body["variables"];
        let file = format!(
            "{}/test/stand-in/{folder}/{}-{}-{}{ending}.json",
            env!("CARGO_MANIFEST_DIR"),
            variables["owner"].as_str()?,
            variables["name"].as_str()?,
            variables["number"].as_u64()?,
        );
        std::fs::read_to_string(file).ok()
    }

    fn operation(call: &Call<'_>) -> String {
        call.stdin
            .and_then(|body| serde_json::from_str::<serde_json::Value>(body).ok())
            .and_then(|value| value["operationName"].as_str().map(str::to_owned))
            .unwrap_or_default()
    }
}

fn ran(ok: bool, out: &str, err: &str) -> io::Result<Ran> {
    Ok(Ran {
        ok,
        out: out.to_owned(),
        err: err.to_owned(),
    })
}

impl Gh for Canned {
    fn run(&self, call: &Call<'_>, _: &dyn Fn() -> bool) -> io::Result<Ran> {
        let operation = Self::operation(call);
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((call.args.to_vec(), operation.clone()));
        let mode = *self.mode.lock().unwrap_or_else(PoisonError::into_inner);
        let args: Vec<&str> = call.args.iter().map(String::as_str).collect();
        if mode == Mode::Missing {
            return Err(io::Error::new(io::ErrorKind::NotFound, "gh is not there"));
        }
        if args == ["--version"] {
            return ran(true, "gh version 2.82.1 (stand-in)\n", "");
        }
        match mode {
            Mode::SignedOut => {
                return ran(
                    false,
                    "",
                    "To get started with GitHub CLI, please run:  gh auth login\n",
                );
            }
            Mode::Failing => {
                return ran(
                    false,
                    "",
                    "gh: Something went wrong on GitHub's side (HTTP 502)\n",
                );
            }
            Mode::RateLimited => {
                if args.starts_with(&["api", "rate_limit"]) {
                    return ran(true, RATE_LIMIT, "");
                }
                return ran(
                    false,
                    RATE_LIMITED,
                    "gh: API rate limit already exceeded for user ID 1. (HTTP 403)\n",
                );
            }
            Mode::Fine | Mode::Missing => {}
        }
        if args.starts_with(&["api", "graphql"]) {
            let done = *self.done.lock().unwrap_or_else(PoisonError::into_inner);
            let body = match operation.as_str() {
                "Viewer" => VIEWER,
                "MyPulls" if done => MY_PULLS_DONE,
                "MyPulls" => MY_PULLS,
                "ReviewPulls" => REVIEW_PULLS,
                "MyIssues" => MY_ISSUES,
                "SearchPulls" => SEARCH_PULLS,
                "SearchIssues" => SEARCH_ISSUES,
                "PullDetail" | "IssueDetail" | "IssueLinks" => {
                    let (folder, ending) = match operation.as_str() {
                        "PullDetail" => ("pulls", ""),
                        "IssueDetail" => ("issues", ""),
                        _ => ("issues", ".links"),
                    };
                    return match Self::item(call, folder, ending) {
                        Some(text) => ran(true, &text, ""),
                        None => ran(
                            true,
                            r#"{"data":{"repository":null},"errors":[{"type":"NOT_FOUND","message":"Could not resolve to an item"}]}"#,
                            "",
                        ),
                    };
                }
                other => {
                    return ran(
                        false,
                        "",
                        &format!("a query the test does not know: {other}"),
                    );
                }
            };
            return ran(true, body, "");
        }
        if args.starts_with(&["api", "rate_limit"]) {
            return ran(true, RATE_LIMIT, "");
        }
        if args.len() == 2 && args[0] == "api" && args[1].contains("/actions/jobs/") {
            return ran(true, JOB_LOG, "");
        }
        if args.len() == 2
            && args[0] == "api"
            && args[1].contains("/pulls/")
            && args[1].contains("/files?")
        {
            // The files of a pull request, a hundred to a page: the first has them all, the next none.
            let path = args[1].split('?').next().unwrap_or_default();
            let mut parts = path.trim_start_matches("repos/").split("/pulls/");
            let repo = parts.next().unwrap_or_default().replace('/', "-");
            let number = parts.next().unwrap_or_default().trim_end_matches("/files");
            if !args[1].ends_with("page=1") {
                return ran(true, "[]", "");
            }
            let file = format!(
                "{}/test/stand-in/pulls-files/{repo}-{number}.json",
                env!("CARGO_MANIFEST_DIR")
            );
            return match std::fs::read_to_string(file) {
                Ok(text) => ran(true, &text, ""),
                Err(_) => ran(false, "", "gh: Not Found (HTTP 404)\n"),
            };
        }
        if args.starts_with(&["repo", "view"]) {
            return ran(true, "acme/api\n", "");
        }
        if args.len() >= 2 && args[0] == "api" && args[1].starts_with("notifications") {
            return ran(true, NOTIFICATIONS, "");
        }
        ran(
            false,
            "",
            &format!("a command the test does not know: {}", args.join(" ")),
        )
    }
}

/// What a test has of `bateri`: every run is kept, and nothing is started.
pub(crate) struct Panes {
    pub(crate) runs: Mutex<Vec<(String, Vec<String>)>>,
}

impl Panes {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            runs: Mutex::new(Vec::new()),
        })
    }
}

impl Runner for Panes {
    fn run_with(
        &self,
        program: &str,
        args: &[String],
        _: Option<&Path>,
        _: &[(&str, &str)],
    ) -> io::Result<Ran> {
        self.runs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((program.to_owned(), args.to_vec()));
        ran(true, "", "")
    }
}

/// What the page's module is held to. The tests say what the page shows and does, not how fast a
/// machine is: a runner under load takes ten times as long as one at rest, so the kit's 250 ms a
/// call and 2 s to start, which are the wall clock's, are far wider here by default. With
/// `GHPEN_CALL_MS` set (`make check-timing`) a call is held to that many milliseconds.
pub(crate) fn limits(call_ms: Option<u64>) -> pencere_sandbox::ModuleLimits {
    let kit = pencere_sandbox::ModuleLimits::default();
    match call_ms {
        Some(ms) => pencere_sandbox::ModuleLimits {
            call: Duration::from_millis(ms),
            ..kit
        },
        None => pencere_sandbox::ModuleLimits {
            call: GENEROUS_CALL,
            start: GENEROUS_CALL * 6,
            ..kit
        },
    }
}

/// A call of the page, in a test that is not about time: forty times the kit's.
const GENEROUS_CALL: Duration = Duration::from_secs(10);

/// A session over `gh`, in a pane of bateri where `in_bateri`: the state is kept in nobody's folder
/// (`state`), the lists are asked for again only when the page says so.
pub(crate) fn session_over(gh: &Arc<Canned>, in_bateri: bool, panes: &Arc<Panes>) -> Arc<Session> {
    let setup = Setup {
        path: vec![stand_in_bin()],
        in_bateri,
        folder: Some(Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()),
    };
    Arc::new(Session::new(
        Arc::clone(gh) as Arc<dyn Gh>,
        Paths { state: None },
        setup,
        Arc::clone(panes) as Arc<dyn Runner>,
        Duration::from_secs(3600),
    ))
}

/// The directory of the stand-in commands (`bateri` and the agents are there as files that can be run:
/// what the program looks for in the `PATH`; nothing runs them).
pub(crate) fn stand_in_bin() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("test/stand-in/bin")
}

/// The page on the handlers of `session`, at `size`, until it says `ready`.
pub(crate) fn open(
    session: &Arc<Session>,
    size: (f32, f32),
    fonts: Option<&pencere_drive::shot::Fonts>,
    ready: &str,
) -> Result<Page, Error> {
    let program = InProcess::new(options(session, &Arc::new(Mutex::new(None))));
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |since| since.as_secs_f64());
    let mut opening = Headless::app(env!("CARGO_MANIFEST_DIR"))
        .size(size.0, size.1)
        .wall_clock(now, 0)
        .limits(limits(
            std::env::var("GHPEN_CALL_MS")
                .ok()
                .and_then(|ms| ms.parse().ok()),
        ));
    if let Some(fonts) = fonts {
        opening = opening.measure(fonts.clone()).scale(2.0);
    }
    let mut page = opening.peer(program).open()?;
    page.wait_for(WITHIN, |page| page.says(ready))?;
    page.advance(0.3)?;
    Ok(page)
}

/// The page over the lists of the fixtures, at `size`.
pub(crate) fn open_lists(size: (f32, f32)) -> (Arc<Canned>, Arc<Session>, Page) {
    let gh = Canned::new(Mode::Fine);
    let session = session_over(&gh, true, &Panes::new());
    let page = open(&session, size, None, "Needs you").expect("the page opens");
    (gh, session, page)
}

/// The words of the page, one string.
pub(crate) fn said(page: &Page) -> String {
    page.words().join("|")
}

/// What the line the cursor is on says to a screen reader, or an empty string.
pub(crate) fn cursor(page: &Page) -> String {
    // (A tab of the head is selected too: it is the list shown, not the line the cursor is on.)
    page.outline()
        .accessible
        .iter()
        .find(|node| node.state.selected && node.role != pencere_view::AccessibleRole::Tab)
        .map(|node| node.words.clone())
        .unwrap_or_default()
}

/// Waits until the cursor is on a line that says `words`.
pub(crate) fn cursor_on(page: &mut Page, words: &str) {
    page.wait_for(WITHIN, |page| cursor(page).contains(words))
        .unwrap_or_else(|why| {
            panic!(
                "the cursor is on {words:?}: {why:?}; it is on {:?}; the page says {}",
                cursor(page),
                said(page)
            )
        });
}

/// Whether the control `name` is on the page and can be pressed.
pub(crate) fn pressable(page: &Page, name: &str) -> bool {
    let id = pencere_view::Id::named(name);
    page.outline()
        .accessible
        .iter()
        .any(|node| node.id == Some(id) && !node.state.disabled)
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn my_pull_requests_come_in_groups_by_what_they_need() {
    let (_gh, _session, page) = open_lists(WIDE);
    for words in [
        "Needs you",
        "Ready to merge",
        "In review",
        "Draft",
        "Merged",
        "Closed",
        "#231",
        "Add per-key rate limits to the public API",
        "Changes",
        "Conflicts",
        "Approved",
        "Waiting",
    ] {
        assert!(page.says(words), "{words:?}: {}", said(&page));
    }
    // The merged and the closed are folded: their rows are not on the page.
    assert!(!page.says("Bump the HTTP client"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_row_says_what_its_checks_and_its_review_say_in_words_for_a_screen_reader() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    cursor_on(&mut page, "#231");
    let words = cursor(&page);
    assert!(words.contains("1 check failing"), "{words}");
    assert!(words.contains("Changes"), "{words}");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_arrow_keys_and_the_letters_move_the_cursor() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    cursor_on(&mut page, "#231");
    page.press("down").expect("down");
    cursor_on(&mut page, "#96");
    page.press("j").expect("j");
    cursor_on(&mut page, "#226");
    page.press("k").expect("k");
    cursor_on(&mut page, "#96");
    page.press("home").expect("home");
    cursor_on(&mut page, "Needs you");
    page.press("end").expect("end");
    cursor_on(&mut page, "Closed");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn left_folds_the_cursors_group_and_right_opens_it_and_enter_turns_a_head_over() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    page.press("left").expect("left");
    page.wait_for(WITHIN, |page| !page.says("#231"))
        .expect("the group is folded");
    cursor_on(&mut page, "Needs you");
    page.press("right").expect("right");
    page.wait_for(WITHIN, |page| page.says("#231"))
        .expect("the group is open");
    page.press("home").expect("home");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| !page.says("#231"))
        .expect("enter folds the head it is on");
    // A group that begins folded opens with Enter on its head.
    page.press("end").expect("end");
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says("Duplicate of the rate limit work"))
        .expect("the closed ones are there");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_filter_narrows_the_list_and_escape_takes_it_off() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    page.press("/").expect("slash");
    page.type_text("redis").expect("the filter is typed");
    page.wait_for(WITHIN, |page| page.says("1 of 25") && !page.says("#231"))
        .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
    assert!(page.says("#233"), "{}", said(&page));
    cursor_on(&mut page, "#233");
    // The first escape clears the field, which keeps the keyboard.
    page.press("escape").expect("escape");
    page.wait_for(WITHIN, |page| page.says("#231") && !page.says("1 of 25"))
        .expect("the filter is gone");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_filter_that_lets_nothing_through_says_so() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    page.press("/").expect("slash");
    page.type_text("zzzz").expect("the filter is typed");
    page.wait_for(WITHIN, |page| {
        page.says("Nothing in My pull requests matches")
    })
    .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_digits_go_to_the_lists_and_g_opens_the_card_of_them() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    page.press("2").expect("2");
    page.wait_for(WITHIN, |page| page.says("Waiting for you"))
        .unwrap_or_else(|why| panic!("the reviews: {why:?}: {}", said(&page)));
    assert!(page.says("Stream the audit log export"), "{}", said(&page));
    // The reviews say whose each is, in the place of the word.
    assert!(page.says("deniz"), "{}", said(&page));
    page.press("3").expect("3");
    page.wait_for(WITHIN, |page| page.says("Unread"))
        .unwrap_or_else(|why| panic!("the inbox: {why:?}: {}", said(&page)));
    page.press("4").expect("4");
    page.wait_for(WITHIN, |page| {
        page.says("Rate limit headers are missing on 304")
    })
    .unwrap_or_else(|why| panic!("my issues: {why:?}: {}", said(&page)));
    page.press("g").expect("g");
    page.wait_for(WITHIN, |page| page.says("Opened by you"))
        .unwrap_or_else(|why| panic!("the card of lists: {why:?}: {}", said(&page)));
    page.type_text("1").expect("1");
    page.wait_for(WITHIN, |page| page.says("Needs you"))
        .unwrap_or_else(|why| panic!("my pull requests again: {why:?}: {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn refresh_asks_github_again_by_the_key() {
    let (gh, _session, mut page) = open_lists(WIDE);
    let before = gh.times("MyPulls");
    page.press("cmd+r").expect("refresh");
    page.wait_for(WITHIN, |_| gh.times("MyPulls") > before)
        .unwrap_or_else(|why| panic!("GitHub was asked again: {why:?}: {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_page_without_gh_says_how_to_get_it() {
    let gh = Canned::new(Mode::Missing);
    let session = session_over(&gh, true, &Panes::new());
    let page = open(&session, WIDE, None, "Install GitHub CLI").expect("the page opens");
    assert!(page.says("Open cli.github.com"), "{}", said(&page));
    assert!(page.says("Check again"), "{}", said(&page));
    assert!(!page.says("Needs you"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_page_with_no_account_says_how_to_sign_in_and_signs_in_in_a_pane() {
    let gh = Canned::new(Mode::SignedOut);
    let panes = Panes::new();
    let session = session_over(&gh, true, &panes);
    let mut page = open(&session, WIDE, None, "Sign in to GitHub").expect("the page opens");
    assert!(page.says("gh auth login"), "{}", said(&page));
    assert!(pressable(&page, "sign-in"), "{}", said(&page));
    page.click("sign-in").expect("sign in is pressed");
    page.wait_for(WITHIN, |_| {
        !panes
            .runs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
    })
    .unwrap_or_else(|why| panic!("a pane is made: {why:?}: {}", said(&page)));
    let runs = panes.runs.lock().unwrap_or_else(PoisonError::into_inner);
    let (program, args) = &runs[0];
    assert_eq!(program, "bateri");
    assert!(args.iter().any(|arg| arg == "auth"), "{args:?}");
    assert!(args.iter().any(|arg| arg == "login"), "{args:?}");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn outside_bateri_signing_in_in_a_pane_is_dim_and_says_why() {
    let gh = Canned::new(Mode::SignedOut);
    let session = session_over(&gh, false, &Panes::new());
    let page = open(&session, WIDE, None, "Sign in to GitHub").expect("the page opens");
    assert!(!pressable(&page, "sign-in"), "{}", said(&page));
    assert!(pressable(&page, "again"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_list_github_could_not_give_says_so_and_tries_again() {
    let gh = Canned::new(Mode::Failing);
    let session = session_over(&gh, true, &Panes::new());
    let mut page = open(&session, WIDE, None, "GitHub did not answer").expect("the page opens");
    assert!(page.says("HTTP 502"), "{}", said(&page));
    gh.set_mode(Mode::Fine);
    page.click("retry").expect("try again is pressed");
    page.wait_for(WITHIN, |page| page.says("Needs you"))
        .unwrap_or_else(|why| panic!("the list: {why:?}: {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn where_github_asks_to_wait_the_page_says_until_when() {
    let gh = Canned::new(Mode::RateLimited);
    let session = session_over(&gh, true, &Panes::new());
    let page = open(&session, WIDE, None, "GitHub asks to wait").expect("the page opens");
    assert!(page.says("does not ask again"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_dates_leave_where_the_list_is_narrow_and_the_rows_stay() {
    let (_gh, _session, page) = open_lists(PANE);
    assert!(page.says("#231"), "{}", said(&page));
    assert!(!page.says("Nov 9"), "{}", said(&page));
    let (_gh, _session, page) = open_lists(WIDE);
    assert!(page.says("Nov 9"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_wide_head_has_the_tabs_and_the_middle_one_has_the_button_of_lists() {
    let (_gh, _session, wide) = open_lists((1400.0, 800.0));
    assert!(pressable(&wide, "tab:reviews"), "{}", said(&wide));
    assert!(!pressable(&wide, "lists"), "{}", said(&wide));
    let (_gh, _session, mid) = open_lists(MID);
    assert!(pressable(&mid, "lists"), "{}", said(&mid));
    assert!(!pressable(&mid, "tab:reviews"), "{}", said(&mid));
    // Refresh is a button of no width: its key is on the line of keys.
    assert!(!pressable(&mid, "refresh"), "{}", said(&mid));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn gh_is_asked_only_to_read_and_never_for_a_key() {
    let (gh, _session, _page) = open_lists(WIDE);
    let runs = gh.runs();
    assert!(runs.len() >= 4, "{runs:?}");
    for run in runs {
        assert!(
            run == "--version"
                || run == "api graphql --input -"
                || run.starts_with("api notifications")
                || run.starts_with("api rate_limit")
                || run.starts_with("repo view ")
                || (run.starts_with("api repos/") && run.contains("/actions/jobs/")),
            "an argument list that is not a read: {run}"
        );
    }
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_check_that_ended_is_seen_where_the_list_is_asked_again() {
    let (gh, _session, mut page) = open_lists(WIDE);
    page.press("j").expect("j");
    for _ in 0..5 {
        page.press("j").expect("j");
    }
    // #88's checks are running: the cursor's words say so.
    page.wait_for(WITHIN, |page| page.says("#88")).expect("#88");
    gh.finish_checks();
    page.press("cmd+r").expect("refresh");
    page.wait_for(WITHIN, |page| {
        page.outline()
            .accessible
            .iter()
            .any(|node| node.words.contains("#88") && node.words.contains("checks passed"))
    })
    .unwrap_or_else(|why| panic!("#88 passed: {why:?}: {}", said(&page)));
}

/// Opens what is at the cursor (`on`) in the panel, and waits for what GitHub told of it (`ready`).
fn open_panel(page: &mut Page, on: &str, ready: &str) {
    cursor_on(page, on);
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| page.says(ready))
        .unwrap_or_else(|why| panic!("{ready:?}: {why:?}; the page says {}", said(page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn enter_opens_the_pull_request_beside_the_list_and_escape_closes_it() {
    let (gh, _session, mut page) = open_lists(WIDE);
    open_panel(
        &mut page,
        "#231",
        "Blocked: 1 check failing, changes requested",
    );
    // The list is still there, and the panel is a pull request whole: its head, its sections.
    assert!(page.says("#96"), "{}", said(&page));
    for words in [
        "acme/api #231",
        "ada",
        "ada/rate-limits",
        "CHECKS",
        "1 failed",
        "1 running",
        "3 passed",
        "1 skipped",
        "test (linux)",
        "deploy preview",
        "REVIEW",
        "deniz",
        "Waiting for mert, api-reviewers",
        "2 unresolved conversations",
        "FILES",
        "limits.rs",
        "DESCRIPTION",
        "CONVERSATION",
        "Does the window reset on deploy?",
    ] {
        assert!(page.says(words), "{words:?}: {}", said(&page));
    }
    for name in ["panel-close", "panel-github"] {
        assert!(pressable(&page, name), "{name}: {}", said(&page));
    }
    assert_eq!(gh.times("PullDetail"), 1);
    page.press("escape").expect("escape");
    page.wait_for(WITHIN, |page| !page.says("DESCRIPTION"))
        .expect("the panel is closed");
    assert!(page.says("#231"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_failed_check_unfolds_to_the_lines_around_its_error_and_folds_again() {
    let (gh, _session, mut page) = open_lists(WIDE);
    open_panel(&mut page, "#231", "Blocked: 1 check failing");
    page.click("check:1").expect("the check is pressed");
    page.wait_for(WITHIN, |page| page.says("left: Some(60)"))
        .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
    let text = said(&page);
    assert!(text.contains("Finished `test` profile"), "{text}");
    assert!(!text.contains("Post job cleanup"), "{text}");
    assert!(!text.contains("setup step"), "{text}");
    assert!(!text.contains("2026-11-09T"), "{text}");
    assert!(
        gh.runs()
            .iter()
            .any(|run| run == "api repos/acme/api/actions/jobs/7000/logs"),
        "{:?}",
        gh.runs()
    );
    assert!(pressable(&page, "check-github:1"), "{text}");
    page.click("check:1").expect("the check is pressed again");
    page.wait_for(WITHIN, |page| !page.says("left: Some(60)"))
        .expect("the log is folded");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_panel_follows_the_cursor_once_it_rests_and_asks_github_once_for_each() {
    let (gh, _session, mut page) = open_lists(WIDE);
    open_panel(&mut page, "#231", "Blocked: 1 check failing");
    page.press("down").expect("down");
    page.wait_for(WITHIN, |page| page.says("acme/web #96"))
        .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
    assert!(
        page.says("Conflicts with main must be resolved"),
        "{}",
        said(&page)
    );
    assert_eq!(gh.times("PullDetail"), 2);
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn where_the_pane_is_narrow_the_pull_request_has_it_and_j_and_k_go_to_the_next() {
    let (_gh, _session, mut page) = open_lists(PANE);
    open_panel(&mut page, "#231", "Blocked: 1 check failing");
    assert!(!page.says("#96"), "the list is not drawn: {}", said(&page));
    assert!(pressable(&page, "panel-close"), "{}", said(&page));
    page.press("j").expect("j");
    page.wait_for(WITHIN, |page| page.says("acme/web #96"))
        .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
    page.press("k").expect("k");
    page.wait_for(WITHIN, |page| page.says("acme/api #231"))
        .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
    page.press("escape").expect("escape");
    page.wait_for(WITHIN, |page| page.says("#96"))
        .expect("the list is back");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn an_issue_has_its_facts_its_sub_issues_the_pull_request_that_closes_it_and_its_comments() {
    let (gh, _session, mut page) = open_lists(WIDE);
    page.press("4").expect("4");
    page.wait_for(WITHIN, |page| page.says("#224"))
        .expect("the issues are there");
    open_panel(&mut page, "#224", "Count 304s in the usage numbers");
    for words in [
        "Labels",
        "bug",
        "Assignees",
        "ada",
        "Milestone",
        "3.0",
        "Sub-issue",
        "Pull request",
        "Add per-key rate limits to the public API",
        "DESCRIPTION",
        "COMMENTS",
        "The CDN strips them on 304.",
    ] {
        assert!(page.says(words), "{words:?}: {}", said(&page));
    }
    assert_eq!(gh.times("IssueDetail"), 1);
    assert_eq!(gh.times("IssueLinks"), 1);
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_card_of_lists_finds_the_folders_repository_and_searches_github_by_typing() {
    let (gh, _session, mut page) = open_lists(MID);
    page.press("g").expect("g");
    page.wait_for(WITHIN, |page| page.says("Pull requests in acme/api"))
        .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
    assert!(page.says("Issues in acme/api"), "{}", said(&page));
    // Typing words offers to search GitHub for them.
    page.type_text("retry").expect("typed");
    page.wait_for(WITHIN, |page| {
        page.says("Search pull requests on GitHub for")
    })
    .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
    page.press("enter").expect("enter");
    page.wait_for(WITHIN, |page| {
        page.says("Search: retry") && page.says("Results")
    })
    .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
    assert_eq!(gh.times("SearchPulls"), 1);
    // Escape goes back to the list it came from.
    page.press("escape").expect("escape");
    page.wait_for(WITHIN, |page| page.says("Needs you"))
        .unwrap_or_else(|why| panic!("{why:?}: {}", said(&page)));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_review_asked_of_the_person_says_what_it_waits_for_and_names_them_as_you() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    page.press("2").expect("2");
    page.wait_for(WITHIN, |page| page.says("#235"))
        .expect("the reviews are there");
    open_panel(&mut page, "#235", "Waiting: review required");
    // Not a stop: a ring, and the person is "you", not their login. The line of the conversations on the
    // code says how many are open, and is pressable.
    assert!(page.says("Waiting for you"), "{}", said(&page));
    assert!(page.says("3 unresolved conversations"), "{}", said(&page));
    assert!(pressable(&page, "panel-unresolved"), "{}", said(&page));
    assert!(!page.says("Blocked"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn the_line_of_unresolved_conversations_is_there_where_there_are_none() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    open_panel(&mut page, "#231", "Blocked: 1 check failing");
    page.press("escape").expect("escape");
    for _ in 0..4 {
        page.press("j").expect("j");
    }
    open_panel(&mut page, "#227", "No unresolved conversations");
    assert!(page.says("Ready to merge"), "{}", said(&page));
    assert!(!pressable(&page, "panel-unresolved"), "{}", said(&page));
}

/// Opens the diff of the file `index` of the pull request on `on`, from the Files of its panel.
fn open_diff(page: &mut Page, on: &str, ready: &str, index: usize) {
    open_panel(page, on, ready);
    page.click(&format!("file:{index}")).expect("a file");
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_file_opens_its_diff_over_the_pane_and_the_files_step_with_p_and_n() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    open_diff(&mut page, "#231", "Blocked: 1 check failing", 1);
    page.wait_for(WITHIN, |page| {
        page.editor_text("diff")
            .is_some_and(|text| text.contains("pub struct Limiter"))
    })
    .unwrap_or_else(|why| panic!("the diff is in the editor: {why:?}; {}", said(&page)));
    // The document is the code, with nothing of the diff's marks in it; the hunks' heads are lines of it.
    let text = page.editor_text("diff").expect("the document");
    assert!(text.contains("use crate::plans::Plan;"), "{text}");
    assert!(!text.contains("+use crate"), "{text}");
    assert!(!text.contains("-use crate"), "{text}");
    assert!(text.contains("@@ -1,8 +1,10 @@"), "{text}");
    // The list and its head are not on the page; what is: the way back, the file, the others, GitHub.
    for words in [
        "Back",
        "limits.rs",
        "+120",
        "Previous file",
        "Next file",
        "Open on GitHub",
    ] {
        assert!(page.says(words), "{words:?}: {}", said(&page));
    }
    assert!(!page.says("My pull requests"), "{}", said(&page));
    assert!(!page.says("Filter"), "{}", said(&page));
    // The numbers and the marks are text the editor draws, and the language's colours and the grounds of
    // the lines are in layers of its own.
    let buffer = page.editor("diff").expect("the editor");
    assert!(buffer.has_widgets());
    assert!(buffer.layer_names().iter().any(|name| name == "diff"));
    // The space bar reads on, a page at a time, as it does in the panel.
    let at = page.editor("diff").expect("the editor").main().head;
    page.press("space").expect("space");
    page.advance(0.3).expect("a moment");
    assert!(
        page.editor("diff").expect("the editor").main().head > at,
        "the space bar moves the caret a page down"
    );
    // The first file has nothing before it.
    assert!(!pressable(&page, "diff-previous"), "{}", said(&page));
    assert!(pressable(&page, "diff-next"));
    // N is the next file, P the one before it.
    page.press("n").expect("n");
    page.wait_for(WITHIN, |page| page.says("mod.rs"))
        .unwrap_or_else(|why| panic!("the next file: {why:?}; {}", said(&page)));
    assert!(pressable(&page, "diff-previous"));
    page.press("p").expect("p");
    page.wait_for(WITHIN, |page| page.says("limits.rs"))
        .unwrap_or_else(|why| panic!("the first file again: {why:?}; {}", said(&page)));
    // Esc goes back to the pull request, which is where it was left.
    page.press("escape").expect("escape");
    page.wait_for(WITHIN, |page| page.says("Blocked: 1 check failing"))
        .unwrap_or_else(|why| panic!("back: {why:?}; {}", said(&page)));
    assert!(!page.says("Previous file"), "{}", said(&page));
    assert!(page.says("My pull requests"), "{}", said(&page));
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn lines_selected_in_a_diff_are_copied_as_code_with_no_marks_or_numbers() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    open_diff(&mut page, "#231", "Blocked: 1 check failing", 1);
    page.wait_for(WITHIN, |page| {
        page.editor_text("diff")
            .is_some_and(|text| text.contains("pub struct Limiter"))
    })
    .expect("the diff is in the editor");
    let text = page.editor_text("diff").expect("the document");
    let first = text.find("use crate::plans::Plan;").expect("a line added");
    let last =
        text.find("use crate::store::Store;").expect("the next") + "use crate::store::Store;".len();
    page.select("diff", first, last).expect("select");
    page.press("cmd+c").expect("copy");
    assert_eq!(
        page.pasteboard(),
        Some("use crate::plans::Plan;\nuse crate::store::Store;")
    );
}

#[test]
#[ignore = "opens the kit's interpreter: make test-page"]
fn a_file_github_does_not_diff_says_so_and_the_buttons_that_have_nowhere_to_go_are_dim() {
    let (_gh, _session, mut page) = open_lists(WIDE);
    page.press("j").expect("j");
    open_diff(&mut page, "#96", "Conflicts with main must be resolved", 3);
    page.wait_for(WITHIN, |page| {
        page.says("This diff is too large to show here")
    })
    .unwrap_or_else(|why| panic!("too large: {why:?}; {}", said(&page)));
    assert!(page.says("package-lock.json"), "{}", said(&page));
    // The last file has none after it; GitHub has the whole of it.
    assert!(pressable(&page, "diff-previous"));
    assert!(!pressable(&page, "diff-next"));
    assert!(pressable(&page, "diff-github"));
    assert!(page.editor("diff").is_none());
}
