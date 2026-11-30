//! ghpen: your GitHub pull requests and reviews in the terminal pane, and an agent started on the one
//! you pick. In a terminal that shows pencere views the client opens in the pane, and in one that
//! speaks Kitty graphics the program draws it itself as pictures; in any other the program prints the
//! lists as text and ends.
//!
//! GitHub is spoken to with `gh` and nothing else (`github/`), as the person `gh` is signed in as:
//! the program holds no key. It reads, and writes only what the person does by a key of the page: a
//! notification marked read, a comment, a review.
//!
//! The program asks GitHub and keeps what it was told; the page (`src/view/`, in pencere's kit) is
//! the client, drawn by the terminal, and asks the program for what it needs with the calls and the
//! topic of `docs/calls.md`.
//!
//! This file is the entry, and the one place that reads the environment: it reads the command line,
//! says where the state is, and prints the text where there is no view.
//!
//!   api/      the calls and the topic of the page; the one place a message is made
//!   cli/      `ghpen list` and `ghpen agent`: what the command line answers beyond the text
//!   github/   what is asked of GitHub with `gh` and how the answers are read; knows nothing of the page
//!   model/    the lists: grouped and filtered; knows nothing of the page
//!   state/    the files kept between runs; knows nothing of the page
//!   text/     the lists as text for a terminal that shows no views; knows nothing of the page
//!   work/     panes of bateri and the agents they run; knows nothing of the page

mod api;
mod cli;
#[cfg(test)]
mod command_guards;
mod command_line;
mod expect;
mod github;
mod icons;
mod model;
#[cfg(test)]
mod page_shots;
#[cfg(test)]
mod page_tests;
mod session;
mod state;
mod text;
mod work;

use std::process::ExitCode;
use std::sync::{Arc, Mutex, PoisonError};

#[cfg(not(feature = "terminal"))]
use pencere::serve;
use pencere::{EndedBy, NoViewReason, Options, Outcome};
#[cfg(feature = "terminal")]
use pencere_tui::serve;

use command_line::Asked;
use github::exec::System as SystemGh;
use github::{Client, Problem, queries, read};
use serde_json::json;
use session::{REFRESH_EVERY, Session};
use state::Paths;
use text::summary::Summary;
use work::Setup;
use work::runner::System;

/// The words under the text of a terminal that shows no views.
#[cfg(feature = "terminal")]
const NO_VIEWS: &str = "This terminal shows no views. ghpen opens as a GitHub client in a terminal that\nhosts pencere (bateri), or draws it itself in one that speaks Kitty graphics (set PENCERE_TUI=1 to\nask for that); run it there, or over ssh from one.";
/// The words under the text of a build that has no screen of its own.
#[cfg(not(feature = "terminal"))]
const NO_VIEWS: &str = "This terminal shows no views. ghpen opens as a GitHub client in a terminal that\nhosts pencere (bateri); run it there, or over ssh from one.";

/// The environment, which is read here and nowhere else.
fn lookup(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// Why there is no text: what to say on stderr, and the status to end with.
struct Failed {
    words: String,
    status: u8,
}

fn failed(problem: Problem) -> Failed {
    match problem {
        Problem::Missing => Failed {
            words: "ghpen: gh, GitHub's command, is not installed (https://cli.github.com)"
                .to_owned(),
            status: 2,
        },
        Problem::SignedOut(_) => Failed {
            words: "ghpen: gh is not signed in to GitHub: run `gh auth login`".to_owned(),
            status: 2,
        },
        Problem::RateLimited { .. } => Failed {
            words: "ghpen: GitHub asks to wait before the next question".to_owned(),
            status: 1,
        },
        Problem::Failed(why) | Problem::Gone(why) => Failed {
            words: format!("ghpen: GitHub did not answer: {why}"),
            status: 1,
        },
    }
}

/// The lists as text: from GitHub, with `note` under them.
fn summary(note: Option<&str>) -> Result<String, Failed> {
    let client = Client::new(Arc::new(SystemGh));
    let never = || false;
    let login = client.viewer(&never).map_err(failed)?;
    let today = model::time::day_of(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs()),
    );
    let since = model::time::days_before(&today, 14);
    let mine = client
        .graphql(
            "MyPulls",
            &queries::my_pulls(),
            &json!({
                "open": queries::search::mine_open(),
                "merged": queries::search::mine_merged(&since),
                "closed": queries::search::mine_closed(&since),
            }),
            &never,
        )
        .and_then(|data| read::mine(&data))
        .map_err(failed)?;
    let reviews = client
        .graphql(
            "ReviewPulls",
            &queries::review_pulls(),
            &json!({
                "direct": queries::search::review_direct(),
                "teams": queries::search::review_teams(),
                "reviewed": queries::search::reviewed(),
            }),
            &never,
        )
        .and_then(|data| read::reviewing(&data))
        .ok();
    let notes = client
        .rest("notifications?all=true&per_page=50", &never)
        .and_then(|text| read::notes(&text))
        .ok();
    Ok(Summary {
        login: &login,
        mine: &mine,
        reviews: reviews.as_ref(),
        notes: notes.as_deref(),
    }
    .text(note))
}

/// Prints the text, and says how the program ends.
fn print_summary(note: Option<&str>) -> u8 {
    match summary(note) {
        Ok(text) => {
            print!("{text}");
            0
        }
        Err(failed) => {
            eprintln!("{}", failed.words);
            failed.status
        }
    }
}

/// The agents at work, by the reference of what they work on: found in the panes of bateri, where the pen
/// is in one; none elsewhere.
fn agents_at_work() -> std::collections::HashMap<String, session::Working> {
    let setup = Setup::resolve(&lookup, std::env::current_dir().ok());
    if setup.no_pane().is_some() {
        return std::collections::HashMap::new();
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |since| since.as_secs_f64());
    work::bateri::terminals(&System)
        .map(|terminals| session::agents_at_work(&terminals, now))
        .unwrap_or_default()
}

/// `ghpen list`: the list as text or JSON, each row with the agent at work on it.
fn list(which: cli::list::Which, as_json: bool) -> Result<String, Failed> {
    use cli::list::Which;
    let client = Client::new(Arc::new(SystemGh));
    let never = || false;
    let login = client.viewer(&never).map_err(failed)?;
    let working = agents_at_work();
    let rows = match which {
        Which::Mine => {
            let today = model::time::day_of(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |since| since.as_secs()),
            );
            let since = model::time::days_before(&today, session::LATELY_DAYS);
            let data = client
                .graphql(
                    "MyPulls",
                    &queries::my_pulls(),
                    &json!({
                        "open": queries::search::mine_open(),
                        "merged": queries::search::mine_merged(&since),
                        "closed": queries::search::mine_closed(&since),
                    }),
                    &never,
                )
                .and_then(|data| read::mine(&data))
                .map_err(failed)?;
            let all: Vec<_> = data
                .open
                .iter()
                .chain(&data.merged)
                .chain(&data.closed)
                .cloned()
                .collect();
            cli::list::pulls(&model::groups::mine(&all), &working)
        }
        Which::Reviews => {
            let data = client
                .graphql(
                    "ReviewPulls",
                    &queries::review_pulls(),
                    &json!({
                        "direct": queries::search::review_direct(),
                        "teams": queries::search::review_teams(),
                        "reviewed": queries::search::reviewed(),
                    }),
                    &never,
                )
                .and_then(|data| read::reviewing(&data))
                .map_err(failed)?;
            cli::list::pulls(
                &model::groups::reviews(&data.direct, &data.teams, &data.reviewed),
                &working,
            )
        }
        Which::Issues => {
            let data = client
                .graphql(
                    "MyIssues",
                    queries::MY_ISSUES,
                    &json!({
                        "query": queries::search::assigned_issues(),
                        "closed": queries::search::closed_issues(&model::time::days_before(
                            &model::time::day_of(
                                std::time::SystemTime::now()
                                    .duration_since(std::time::UNIX_EPOCH)
                                    .map_or(0, |since| since.as_secs()),
                            ),
                            session::LATELY_DAYS,
                        )),
                    }),
                    &never,
                )
                .and_then(|data| read::issues(&data))
                .map_err(failed)?;
            cli::list::issues(&model::groups::issues(&data), &working)
        }
    };
    Ok(if as_json {
        cli::list::json(which, &login, &rows)
    } else {
        cli::list::text(which, &rows)
    })
}

/// `ghpen agent`: the keyboard to the pane of the agent at work on `reference`.
fn agent(reference: &str) -> u8 {
    let working = agents_at_work();
    match cli::pane_of(&working, reference) {
        Ok(found) => match work::bateri::focus(&System, &found.pane) {
            Ok(()) => 0,
            Err(why) => {
                eprintln!("ghpen: {why}");
                1
            }
        },
        Err(why) => {
            eprintln!("ghpen: {why}");
            1
        }
    }
}

/// What `serve` is given: the app, its name and icons, the calls and the topic of `api/`, and the
/// text for a terminal that shows no views, whose status goes to `fallen_back`.
fn options(session: &Arc<Session>, fallen_back: &Arc<Mutex<Option<u8>>>) -> Options {
    let mut options = Options::new()
        .app(pencere::app!())
        .program("ghpen")
        // What a terminal writes above the view.
        .title("GitHub");
    for icon in icons::all() {
        options = options.icon(icon);
    }
    let options = api::serve(options, session);
    let status = Arc::clone(fallen_back);
    options.fallback(move |why| {
        // A pipe is a script's: it is given the text alone.
        let note = (why.reason != NoViewReason::NoTty).then_some(NO_VIEWS);
        *status.lock().unwrap_or_else(PoisonError::into_inner) = Some(print_summary(note));
    })
}

/// The session of a run: GitHub is asked with the system's `gh`.
fn session() -> Arc<Session> {
    let setup = Setup::resolve(&lookup, std::env::current_dir().ok());
    let session = Session::new(
        Arc::new(SystemGh),
        Paths::resolve(&lookup),
        setup,
        Arc::new(System),
        REFRESH_EVERY,
    );
    // (`make demo` has the checks asked for every few seconds, to see one end in a minute.)
    let session = match lookup("GHPEN_CHECKS_EVERY").and_then(|seconds| seconds.parse::<u64>().ok())
    {
        Some(seconds) => session.with_checks_poll(std::time::Duration::from_secs(seconds)),
        None => session,
    };
    Arc::new(session)
}

fn main() -> ExitCode {
    let line = match command_line::read(std::env::args().skip(1)) {
        Asked::Run(line) => line,
        Asked::Say(words) => {
            print!("{words}");
            return ExitCode::SUCCESS;
        }
        Asked::List { which, json } => {
            return match list(which, json) {
                Ok(text) => {
                    print!("{text}");
                    ExitCode::SUCCESS
                }
                Err(failed) => {
                    eprintln!("{}", failed.words);
                    ExitCode::from(failed.status)
                }
            };
        }
        Asked::Agent(reference) => return ExitCode::from(agent(&reference)),
        Asked::Refuse(words) => {
            eprintln!("{words}");
            return ExitCode::from(2);
        }
    };
    if line.text {
        return ExitCode::from(print_summary(None));
    }
    let fallen_back = Arc::new(Mutex::new(None));
    let session = session();
    let status = match serve(options(&session, &fallen_back)) {
        // The terminal took the client down: what it said is the one trace of why, so it is left
        // under the prompt rather than lost with the view.
        Ok(Outcome::Closed(closed)) if closed.by == EndedBy::Error => {
            let words = closed
                .message
                .as_deref()
                .unwrap_or("the terminal gave no reason");
            eprintln!("ghpen: the client stopped: {words}");
            1
        }
        Ok(outcome) => fallen_back
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .unwrap_or_else(|| outcome.shell_status()),
        Err(why) => {
            eprintln!("ghpen: {why}");
            1
        }
    };
    ExitCode::from(status)
}
