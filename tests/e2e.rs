//! ghpen in a terminal pane, end to end: the view is opened, the page's calls and topic reach the
//! program through the tty, GitHub is the stand-in `gh`, the ways out (⌃C, the view closed) end it, and
//! a terminal that shows no views is given the text. See `common` for how the stand-in terminal is
//! found and why the environment is the one it is.

// A test that cannot go on fails where it stands, helpers included.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::time::Duration;

use common::{Home, Script, answers, host, program, pushes, run};
use serde_json::{Value, json};

/// The topic of the lists, listened to until the stand-in's time is up.
fn listening() -> Script {
    Script::new()
        .host_args(&["--subscribe", "lists", "--cancel-after", "99"])
        .then(&["--then", "wait"])
        .limit(5)
}

#[test]
fn the_view_is_opened_and_the_page_boots() {
    let home = Home::new();
    let log = home.record(&Script::new().call("boot", json!({})));
    assert!(
        log.lines().any(|line| line.starts_with("program: open id=")
            && line.contains(" title=\"GitHub\"")),
        "{log}"
    );
    assert!(
        log.contains("view: title=\"GitHub\" program=\"ghpen\""),
        "{log}"
    );
    assert!(log.contains("view: icons png 32x32 dark"), "{log}");
    let heard = answers(&log);
    assert_eq!(heard.len(), 1, "{log}");
    let boot = heard[0].result();
    assert_eq!(boot["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(boot["gh"], "present");
    // The tests are not in a pane of bateri: no pane is made, and the page is told why.
    assert_eq!(boot["inBateri"], false);
    assert!(boot["noPane"].is_string(), "{boot}");
}

#[test]
fn on_a_machine_with_no_gh_the_boot_says_so_and_nothing_is_run() {
    let home = Home::new();
    let heard = home.ask(&Script::new().no_gh().call("boot", json!({})));
    assert_eq!(heard[0].result()["gh"], "missing");
    assert!(home.calls().is_empty());
}

#[test]
fn the_width_the_panel_was_left_at_is_kept_and_the_next_boot_tells_it() {
    let home = Home::new();
    let heard = home.ask(
        &Script::new()
            .call("boot", json!({}))
            .call("panel_width", json!({ "width": 560 }))
            .call("panel_width", json!({ "width": 0 }))
            .call("panel_width", json!({ "width": "wide" }))
            .call("panel_width", json!({ "width": 600, "more": true })),
    );
    assert_eq!(heard[0].result()["panel"], Value::Null, "{:?}", heard[0]);
    assert_eq!(heard[1].result(), &json!({}), "{:?}", heard[1]);
    for refused in &heard[2..] {
        assert!(refused.failed("bad-params"), "{refused:?}");
    }
    // The next run is told the width that was kept.
    let again = home.ask(&Script::new().call("boot", json!({})));
    assert_eq!(again[0].result()["panel"], 560, "{:?}", again[0]);
    let file = std::fs::read_to_string(home.path("state").join("ghpen/prefs.json")).unwrap();
    let kept: Value = serde_json::from_str(&file).unwrap();
    assert_eq!(kept["panel"], 560, "{file}");
}

#[test]
fn the_list_the_person_looked_at_last_is_kept_and_the_next_boot_tells_it() {
    let home = Home::new();
    let heard = home.ask(
        &Script::new()
            .call("remember_list", json!({ "list": "reviews" }))
            .call("remember_list", json!({ "list": "everything" })),
    );
    assert_eq!(heard[0].result(), &json!({}));
    assert!(heard[1].failed("bad-params"), "{:?}", heard[1]);
    let again = home.ask(&Script::new().call("boot", json!({})));
    assert_eq!(again[0].result()["list"], "reviews", "{:?}", again[0]);
}

#[test]
fn the_lists_topic_tells_who_the_person_is_and_what_waits_and_gh_is_asked_only_to_read() {
    let home = Home::new();
    let log = home.record(&listening());
    let told = pushes(&log);
    let ready = told
        .iter()
        .find(|topic| topic["link"] == "ready" && topic["login"] == "ada")
        .unwrap_or_else(|| panic!("a topic that is ready: {told:?}\n{log}"));
    assert_eq!(ready["signingIn"], false);
    // The fixtures hold a review asked of the person and unread notifications.
    let settled = told
        .iter()
        .find(|topic| topic["dots"]["reviews"] == true && topic["dots"]["inbox"] == true)
        .unwrap_or_else(|| panic!("the dots came: {told:?}\n{log}"));
    assert_eq!(settled["link"], "ready");
    let calls = home.calls();
    assert!(calls.len() >= 4, "{calls:?}");
    for call in &calls {
        let words = call.argv.join(" ");
        assert!(!words.contains("token"), "no key is asked for: {words}");
        assert!(
            !words.contains("--method") && !words.contains("-X"),
            "{words}"
        );
        assert!(!call.stdin.contains("mutation"), "{}", call.stdin);
        assert!(
            call.argv == ["--version"]
                || call.argv == ["api", "graphql", "--input", "-"]
                || call.argv == ["api", "notifications?all=true&per_page=50"],
            "an argument list that is not a read of the lists: {words}"
        );
    }
    // The GraphQL bodies are the operations of the lists, named.
    let operations: Vec<String> = calls
        .iter()
        .filter(|call| call.argv.first().map(String::as_str) == Some("api"))
        .map(common::Call::operation)
        .collect();
    for name in ["Viewer", "MyPulls", "ReviewPulls"] {
        assert!(operations.iter().any(|each| each == name), "{operations:?}");
    }
    // My issues are asked for when they are shown, not before.
    assert!(!operations.iter().any(|each| each == "MyIssues"));
}

#[test]
fn the_view_call_takes_a_list_a_filter_and_the_groups_folded_and_refuses_the_rest() {
    let home = Home::new();
    let heard = home.ask(
        &Script::new()
            .call("view", json!({ "list": "mine" }))
            .call(
                "view",
                json!({ "list": "mine", "filter": "redis", "seq": 3 }),
            )
            .call(
                "view",
                json!({ "list": "reviews", "folds": { "reviews:you": true } }),
            )
            .call("view", json!({ "list": "sprints" }))
            .call("view", json!({ "list": "mine", "speed": 1 }))
            .call("view", json!({ "list": "mine", "filter": "x".repeat(201) }))
            .call("view", json!({ "list": "mine", "folds": "all" })),
    );
    // (The program has not been asked for its lists before the first `view`: it says it is loading.)
    assert_eq!(heard[0].result()["list"], "mine", "{:?}", heard[0]);
    assert_eq!(heard[1].result()["seq"], 3, "{:?}", heard[1]);
    assert_eq!(heard[2].result()["list"], "reviews", "{:?}", heard[2]);
    for refused in &heard[3..] {
        assert!(refused.failed("bad-params"), "{refused:?}");
    }
}

#[test]
fn the_diff_call_reads_one_file_of_the_list_of_files_and_the_path_is_never_an_argument() {
    let home = Home::new();
    let heard = home.ask(
        &Script::new()
            .call(
                "diff",
                json!({ "repo": "acme/api", "number": 231, "path": "src/api/limits.rs" }),
            )
            .call(
                "diff",
                json!({ "repo": "acme/web", "number": 96, "path": "web/package-lock.json" }),
            )
            .call(
                "diff",
                json!({ "repo": "acme/api", "number": 231, "path": "no/such/file.rs" }),
            )
            .call(
                "diff",
                json!({ "repo": "acme/api; rm", "number": 231, "path": "a" }),
            )
            .call(
                "diff",
                json!({ "repo": "acme/api", "number": 0, "path": "a" }),
            )
            .call(
                "diff",
                json!({ "repo": "acme/api", "number": 231, "path": "" }),
            )
            .call(
                "diff",
                json!({ "repo": "acme/api", "number": 231, "path": "a", "ref": "x" }),
            ),
    );
    let file = heard[0].result();
    assert_eq!(file["path"], "src/api/limits.rs", "{:?}", heard[0]);
    assert_eq!(file["additions"], 120);
    assert_eq!(file["tooLarge"], false);
    let lines = file["lines"].as_array().expect("lines");
    assert_eq!(lines[0]["kind"], "hunk");
    assert_eq!(lines[1]["kind"], "ctx");
    assert_eq!(lines[1]["old"], 1);
    assert_eq!(lines[1]["new"], 1);
    assert_eq!(lines[3]["kind"], "del");
    assert_eq!(lines[3]["text"], "use crate::config::LIMIT;");
    assert!(lines[3].get("new").is_none(), "{}", lines[3]);
    // A file GitHub gives no patch for is told as one that is too large, with no lines.
    assert_eq!(heard[1].result()["tooLarge"], true, "{:?}", heard[1]);
    assert_eq!(heard[1].result()["lines"].as_array().map(Vec::len), Some(0));
    // A file that is not in the pull request is a failure that says so; the rest are refused.
    assert!(heard[2].failed("unavailable"), "{:?}", heard[2]);
    for refused in &heard[3..] {
        assert!(refused.failed("bad-params"), "{refused:?}");
    }
    // What was run: the files of a pull request, read; the path is looked for in them, never run.
    let calls = home.calls();
    let reads: Vec<String> = calls
        .iter()
        .map(|call| call.argv.join(" "))
        .filter(|words| words.contains("/pulls/"))
        .collect();
    assert!(!reads.is_empty(), "{calls:?}");
    for words in &reads {
        assert!(
            words.starts_with("api repos/acme/") && words.contains("/files?per_page=100&page="),
            "{words}"
        );
        assert!(
            !words.contains("limits.rs") && !words.contains("package-lock"),
            "{words}"
        );
    }
}

#[test]
fn a_call_the_program_does_not_know_is_not_found() {
    let home = Home::new();
    let heard = home.ask(&Script::new().call("mutate", json!({})));
    assert!(heard[0].failed("not-found"), "{:?}", heard[0]);
}

#[test]
fn a_gh_that_is_signed_out_is_told_and_the_lists_are_not_asked_for() {
    let home = Home::new();
    let log = home.record(&listening().env("STANDIN_GH", "signed-out"));
    let told = pushes(&log);
    assert!(
        told.iter().any(|topic| topic["link"] == "signed-out"),
        "{told:?}\n{log}"
    );
    let calls = home.calls();
    assert!(
        calls
            .iter()
            .all(|call| call.operation() == "Viewer" || call.argv == ["--version"]),
        "{calls:?}"
    );
}

#[test]
fn a_gh_that_asks_to_wait_pauses_the_lists_until_it_is_asked_again() {
    let home = Home::new();
    let log = home.record(&listening().env("STANDIN_GH", "rate-limited"));
    let told = pushes(&log);
    assert!(
        told.iter().any(|topic| !topic["paused"].is_null()),
        "{told:?}\n{log}"
    );
    // Nothing is asked over and over meanwhile.
    assert!(home.calls().len() < 12, "{:?}", home.calls());
}

#[test]
fn interrupt_ends_ghpen_as_a_shell_says() {
    let home = Home::new();
    let log = home.record(&Script::new().call("boot", json!({})));
    assert!(log.contains("program: exited with status 130"), "{log}");
}

#[test]
fn closing_the_view_ends_ghpen_with_success() {
    let home = Home::new();
    let log = home.record(&Script::new().then(&["--then", "close"]));
    assert!(log.contains("reason=user"), "{log}");
    assert!(log.contains("program: exited with status 0"), "{log}");
}

#[test]
fn a_terminal_without_pencere_is_given_the_text_and_the_words_that_say_why() {
    let home = Home::new();
    let mut command = home.command(host());
    command
        .args(["--no-host", "--passthrough", "--limit", "15", "--"])
        .arg(program());
    let ran = run(command, None, Duration::from_secs(30));
    assert!(ran.stdout.contains("Needs you"), "{}", ran.stdout);
    assert!(ran.stdout.contains("acme/api#231"), "{}", ran.stdout);
    assert!(
        ran.stdout.contains("This terminal shows no views"),
        "{}",
        ran.stdout
    );
    assert!(
        ran.stderr.contains("exited with status 0"),
        "{}",
        ran.stderr
    );
}
