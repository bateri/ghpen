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
fn the_stand_in_gh_answers_what_the_panel_asks_so_that_the_demo_opens_a_pull_request() {
    let home = Home::new();
    let heard = home.ask(
        &Script::new()
            .call("pull", json!({ "repo": "acme/api", "number": 231 }))
            .call("issue", json!({ "repo": "acme/api", "number": 224 }))
            .call("discussion", json!({ "repo": "acme/api", "number": 212 }))
            .call("pull", json!({ "repo": "acme/api", "number": 99999 })),
    );
    assert_eq!(
        heard[0].result()["title"],
        "Add per-key rate limits to the public API",
        "{:?}",
        heard[0]
    );
    assert!(
        heard[0].result()["merge"]
            .as_str()
            .unwrap_or_default()
            .starts_with("Blocked")
    );
    assert_eq!(heard[1].result()["number"], 224, "{:?}", heard[1]);
    assert!(
        !heard[1].result()["subIssues"]
            .as_array()
            .unwrap_or(&Vec::new())
            .is_empty()
    );
    assert_eq!(
        heard[2].result()["title"],
        "Should a 429 count against the plan quota?",
        "{:?}",
        heard[2]
    );
    assert_eq!(heard[2].result()["category"], "Q&A");
    assert_eq!(
        heard[2].result()["conversation"].as_array().map(Vec::len),
        Some(2)
    );
    assert!(heard[3].failed("unavailable"), "{:?}", heard[3]);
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
fn every_write_is_made_once_and_nothing_the_list_does_not_name_is_written() {
    let home = Home::new();
    let heard = home.ask(
        &Script::new()
            .call("mark_read", json!({ "thread": "9001" }))
            .call(
                "comment",
                json!({ "id": "PR_kwDOABCD1234", "body": "Looks right." }),
            )
            .call(
                "review",
                json!({ "id": "PR_kwDOABCD1234", "verdict": "approve", "body": "" }),
            )
            .call(
                "review",
                json!({ "id": "PR_kwDOABCD1234", "verdict": "changes", "body": "Please look at the flush." }),
            )
            // What is refused before gh is run: a verdict that is not one of three (a dismissal), words
            // where they are needed, a thread or an id that is not what GitHub makes, an extra field.
            .call(
                "review",
                json!({ "id": "PR_kwDOABCD1234", "verdict": "dismiss", "body": "x" }),
            )
            .call(
                "review",
                json!({ "id": "PR_kwDOABCD1234", "verdict": "changes", "body": " " }),
            )
            .call("comment", json!({ "id": "PR_kwDOABCD1234", "body": "" }))
            .call("comment", json!({ "id": "a; rm -rf /", "body": "x" }))
            .call("mark_read", json!({ "thread": "../1" }))
            .call("mark_read", json!({ "thread": "1", "all": true }))
            // The writes that finish what a list shows (10 to 17), each once.
            .call("done", json!({ "thread": "9002" }))
            .call("mark_all_read", json!({ "at": 1_700_000_000_u64 }))
            .call(
                "close_issue",
                json!({ "id": "I_kwDOABCD1", "repo": "acme/api", "number": 224, "reason": "not-planned" }),
            )
            .call(
                "reopen_issue",
                json!({ "id": "I_kwDOABCD1", "repo": "acme/api", "number": 224 }),
            )
            .call(
                "close_pull",
                json!({ "id": "PR_kwDOABCD1234", "repo": "acme/api", "number": 231 }),
            )
            .call(
                "reopen_pull",
                json!({ "id": "PR_kwDOABCD1234", "repo": "acme/api", "number": 231 }),
            )
            .call(
                "ready_pull",
                json!({ "id": "PR_kwDOABCD1234", "repo": "acme/api", "number": 231 }),
            )
            .call(
                "merge_pull",
                json!({ "id": "PR_kwDOABCD1234", "repo": "acme/api", "number": 231, "method": "squash", "head": "0123456789abcdef0123456789abcdef01234567" }),
            )
            // Refused before gh is run (18 to 21): a duplicate, a head that is not a commit, a moment
            // that has not come, a member the call does not take (no one else can be assigned here).
            .call(
                "close_issue",
                json!({ "id": "I_kwDOABCD1", "repo": "acme/api", "number": 224, "reason": "duplicate" }),
            )
            .call(
                "merge_pull",
                json!({ "id": "PR_kwDOABCD1234", "repo": "acme/api", "number": 231, "method": "squash", "head": "main" }),
            )
            .call("mark_all_read", json!({ "at": 99_999_999_999_u64 }))
            .call(
                "assign_me",
                json!({ "id": "I_kwDOABCD1", "repo": "acme/api", "number": 224, "title": "t", "url": "https://github.com/acme/api/issues/224", "person": "U_kgDOother" }),
            ),
    );
    for done in heard[..4].iter().chain(&heard[10..18]) {
        assert_eq!(done.result()["ok"], true, "{done:?}");
    }
    for refused in heard[4..10].iter().chain(&heard[18..22]) {
        assert!(refused.failed("bad-params"), "{refused:?}");
    }
    // What gh was run with: the four writes, once each, and nothing for the refused ones.
    let calls = home.calls();
    let words: Vec<String> = calls.iter().map(|call| call.argv.join(" ")).collect();
    assert_eq!(
        words
            .iter()
            .filter(|each| each.contains("--method PATCH notifications/threads/9001"))
            .count(),
        1,
        "{words:?}"
    );
    let operations: Vec<String> = calls.iter().map(common::Call::operation).collect();
    assert_eq!(
        operations
            .iter()
            .filter(|each| *each == "AddComment")
            .count(),
        1
    );
    assert_eq!(
        operations
            .iter()
            .filter(|each| *each == "AddReview")
            .count(),
        2
    );
    for call in &calls {
        let line = call.argv.join(" ");
        if line.contains("--method") {
            assert!(
                [
                    "api --method PATCH notifications/threads/9001",
                    "api --method DELETE notifications/threads/9002",
                    "api --method PUT notifications --input -",
                ]
                .contains(&line.as_str()),
                "{line}"
            );
        }
        // The words of the person are on stdin, in a variable of one line; never an argument.
        assert!(
            !line.contains("Looks right") && !line.contains("flush"),
            "{line}"
        );
        assert!(!call.stdin.contains("DISMISS"), "{}", call.stdin);
        assert!(!call.stdin.contains('\n'));
    }
    let reviews: Vec<&common::Call> = calls
        .iter()
        .filter(|call| call.operation() == "AddReview")
        .collect();
    assert!(
        reviews[0].stdin.contains("\"event\":\"APPROVE\""),
        "{}",
        reviews[0].stdin
    );
    assert!(
        reviews[0].stdin.contains("\"body\":null"),
        "{}",
        reviews[0].stdin
    );
    assert!(reviews[1].stdin.contains("\"event\":\"REQUEST_CHANGES\""));
    // Each of the writes that finish a list's work went once, as what it is: a merge onto the head
    // the person looked at, a close as not planned, the notifications' moment as GitHub writes it.
    for name in [
        "CloseIssue",
        "ReopenIssue",
        "ClosePull",
        "ReopenPull",
        "ReadyPull",
        "MergePull",
    ] {
        assert_eq!(
            operations.iter().filter(|each| *each == name).count(),
            1,
            "{name}: {operations:?}"
        );
    }
    let stdin_of = |name: &str| {
        calls
            .iter()
            .find(|call| call.operation() == name)
            .map(|call| call.stdin.clone())
            .unwrap_or_default()
    };
    assert!(stdin_of("MergePull").contains("\"method\":\"SQUASH\""));
    assert!(stdin_of("MergePull").contains("\"oid\":\"0123456789abcdef0123456789abcdef01234567\""));
    assert!(stdin_of("CloseIssue").contains("\"reason\":\"NOT_PLANNED\""));
    assert!(
        calls
            .iter()
            .any(|call| call.stdin == r#"{"last_read_at":"2023-11-14T22:13:20Z"}"#),
        "{words:?}"
    );
}

#[test]
fn a_write_whose_answer_is_lost_is_said_so_and_is_not_sent_again_and_a_refusal_is_a_no() {
    let home = Home::new();
    let heard = home.ask(
        &Script::new()
            .env("STANDIN_WRITE", "lost")
            .call(
                "comment",
                json!({ "id": "PR_kwDOABCD1234", "body": "Once." }),
            )
            .call("mark_read", json!({ "thread": "9001" })),
    );
    assert!(heard[0].failed("may-have-been-sent"), "{:?}", heard[0]);
    assert!(heard[1].failed("may-have-been-sent"), "{:?}", heard[1]);
    let sent = home
        .calls()
        .iter()
        .filter(|call| call.operation() == "AddComment" || call.argv.contains(&"PATCH".to_owned()))
        .count();
    assert_eq!(sent, 2, "one run for each, no second");
    let home = Home::new();
    let heard = home.ask(&Script::new().env("STANDIN_WRITE", "refuse").call(
        "review",
        json!({ "id": "PR_kwDOABCD1234", "verdict": "approve", "body": "" }),
    ));
    assert!(heard[0].failed("unavailable"), "{:?}", heard[0]);
    assert!(
        heard[0]
            .message()
            .contains("Can not approve your own pull request")
    );
}

#[test]
fn a_new_issue_is_asked_for_and_made_once_and_what_is_not_an_issue_is_refused_before_gh_is_run() {
    let home = Home::new();
    let draft = |title: &str| json!({ "repo": "acme/api", "repoId": "R_kgDOapi", "title": title, "body": "What happens.", "assign": false, "template": "Bug report", "parent": null });
    let heard = home.ask(
        &Script::new()
            .call("new_options", json!({ "repo": "acme/api" }))
            .call("new_options", json!({ "repo": "acme/archived" }))
            .call("new_options", json!({ "repo": "acme/nowhere" }))
            .call("new_options", json!({ "repo": "acme api" }))
            .call("create_issue", draft("Send Retry-After on 503"))
            // Refused before gh is run: no title, a title of two lines, a member the call does not know
            // (no label, no one else), a repository that is not one, and an id that is not GitHub's.
            .call("create_issue", draft(" "))
            .call("create_issue", draft("two\nlines"))
            .call(
                "create_issue",
                json!({ "repo": "acme/api", "repoId": "R_kgDOapi", "title": "T", "body": "", "assign": false, "labels": ["bug"] }),
            )
            .call(
                "create_issue",
                json!({ "repo": "../x", "repoId": "R_kgDOapi", "title": "T", "body": "", "assign": false }),
            )
            .call(
                "create_issue",
                json!({ "repo": "acme/api", "repoId": "a; rm -rf /", "title": "T", "body": "", "assign": false }),
            )
            .call(
                "create_issue",
                json!({ "repo": "acme/api", "repoId": "R_kgDOapi", "title": "T", "body": "", "assign": false, "parent": "a b" }),
            ),
    );
    let options = heard[0].result();
    assert_eq!(options["id"], "R_kgDOapi");
    assert_eq!(options["templates"].as_array().map(Vec::len), Some(2));
    assert_eq!(options["templates"][0]["name"], "Bug report");
    assert!(options["whyNot"].is_null(), "{options}");
    assert_eq!(heard[1].result()["whyNot"], "This repository is archived");
    assert!(heard[2].failed("unavailable"), "{:?}", heard[2]);
    assert!(heard[3].failed("bad-params"), "{:?}", heard[3]);
    let made = heard[4].result();
    assert_eq!(made["number"], 301);
    assert_eq!(made["repo"], "acme/api");
    assert_eq!(made["title"], "Send Retry-After on 503");
    for refused in &heard[5..] {
        assert!(refused.failed("bad-params"), "{refused:?}");
    }
    let calls = home.calls();
    let creating: Vec<&common::Call> = calls
        .iter()
        .filter(|call| call.operation() == "CreateIssue" || call.operation() == "CreateSubIssue")
        .collect();
    assert_eq!(creating.len(), 1, "once, and nothing for the refused ones");
    assert!(creating[0].stdin.contains("\"template\":\"Bug report\""));
    assert!(creating[0].stdin.contains("\"assignees\":[]"));
    assert!(!creating[0].stdin.contains('\n'));
    // The words are on stdin and in no argument.
    assert!(
        calls
            .iter()
            .all(|call| !call.argv.join(" ").contains("Retry-After")
                && !call.argv.join(" ").contains("What happens"))
    );
    // What it was made with is kept for the next form: the repository, and that it was not assigned.
    let boot = home.ask(&Script::new().call("boot", json!({})));
    assert_eq!(boot[0].result()["new"]["repos"], json!(["acme/api"]));
    assert_eq!(boot[0].result()["new"]["assign"], false);
    // Where GitHub does not take it, it says why; where the answer is lost and nothing says who the
    // person is to look for it as, the words say it may have been made, and nothing is sent again.
    let home = Home::new();
    let heard = home.ask(
        &Script::new()
            .env("STANDIN_WRITE", "refuse")
            .call("create_issue", draft("Refused")),
    );
    assert!(heard[0].failed("unavailable"), "{:?}", heard[0]);
    assert!(heard[0].message().contains("do not have permission"));
    let home = Home::new();
    let heard = home.ask(
        &Script::new()
            .env("STANDIN_WRITE", "lost")
            .call("create_issue", draft("Lost")),
    );
    assert!(heard[0].failed("may-have-been-sent"), "{:?}", heard[0]);
    let sent = home
        .calls()
        .iter()
        .filter(|call| call.operation() == "CreateIssue")
        .count();
    assert_eq!(sent, 1, "one run, no second");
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

// --- Work on and the command line ----------------------------------------------------------------------

/// What the page asks to start Claude on the pull request #231 with.
fn start_231() -> Value {
    json!({
        "repo": "acme/api", "number": 231, "kind": "pull", "agent": "claude",
        "folder": "worktree", "place": "tab", "task": "fix-checks",
        "prompt": "push when the checks pass"
    })
}

const IN_BATERI: (&str, &str) = ("BATERI_TAB_URL", "bateri://stand-in/1");

#[test]
fn work_start_hands_the_pull_request_to_bateri_with_a_private_file_and_nothing_of_githubs_in_the_argv()
 {
    let home = Home::new();
    let heard = home.ask(
        &Script::new()
            .env(IN_BATERI.0, IN_BATERI.1)
            .call("work_options", json!({}))
            .call("work_start", start_231()),
    );
    let options = heard[0].result();
    let agents: Vec<&str> = options["agents"]
        .as_array()
        .expect("agents")
        .iter()
        .filter_map(|agent| agent["id"].as_str())
        .collect();
    assert_eq!(agents, ["claude", "codex", "cursor"], "{options}");
    assert!(options["unavailable"].is_null(), "{options}");
    assert_eq!(options["folder"]["repo"], "acme/api", "{options}");
    let started = heard[1].result();
    assert_eq!(started["pane"], "p41", "{started}");
    // One pane was asked of bateri, a tab, in the folder the pen is in, named for the pull request.
    let calls = home.bateri_calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    let call = &calls[0];
    assert_eq!(call[0], "tab");
    assert_eq!(call[1], "--cwd");
    assert!(call.contains(&"--label".to_owned()));
    assert!(call.contains(&"acme/api#231".to_owned()), "{call:?}");
    let at = call
        .iter()
        .position(|word| word == "--")
        .expect("a program");
    assert_eq!(call[at + 1], "claude");
    let prompt = call.last().expect("a prompt");
    assert!(prompt.contains("acme/api#231"), "{prompt}");
    assert!(prompt.ends_with("push when the checks pass"), "{prompt}");
    // Nothing of what others wrote on GitHub is in a command line: not the title, the description, the
    // comments, the lines of a log, the conversations, the names of people. Claude's session is named
    // by the reference, which was checked.
    let argv = call.join("\u{1}");
    for text in [
        "Add per-key rate limits",
        "Small change",
        "Does the window reset on deploy",
        "left: Some(60)",
        "--- FAIL",
        "kofi-dev",
        "deniz",
    ] {
        assert!(!argv.contains(text), "{text:?} is in the argv: {call:?}");
    }
    let named: Vec<&String> = call
        .iter()
        .filter(|word| word.starts_with("--name="))
        .collect();
    assert_eq!(named, ["--name=acme/api#231"], "{call:?}");
    // No flag lets the agent past its questions.
    for word in call {
        let word = word.to_lowercase();
        assert!(
            !word.contains("dangerously")
                && !word.contains("yolo")
                && !word.contains("bypass")
                && word != "--full-auto",
            "{word}"
        );
    }
    // The file: framed as others' words, with the lines of the failed check, the conversations that are
    // not resolved and the files; private to the person.
    let file = std::path::PathBuf::from(started["context"].as_str().expect("a path"));
    let text = std::fs::read_to_string(&file).expect("the file");
    for part in [
        "written by other people",
        "## Checks that failed",
        "left: Some(60)",
        "## Conversations that are not resolved",
        "src/api/limits.rs:42",
        "Does the window reset on deploy",
        "## Files",
        "## Conversation",
    ] {
        assert!(text.contains(part), "{part:?}: {text}");
    }
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: &std::path::Path| {
        std::fs::metadata(path)
            .expect("metadata")
            .permissions()
            .mode()
            & 0o777
    };
    assert_eq!(mode(&file), 0o600, "the file is the person's alone");
    assert_eq!(mode(file.parent().expect("a folder")), 0o700);
    // GitHub was only read: the pull request, its conversations and the log; no mutation, no method.
    let operations: Vec<String> = home.calls().iter().map(common::Call::operation).collect();
    for name in ["PullDetail", "PullThreads"] {
        assert!(operations.iter().any(|each| each == name), "{operations:?}");
    }
    for call in home.calls() {
        let words = call.argv.join(" ");
        assert!(!call.stdin.contains("mutation"), "{}", call.stdin);
        assert!(
            !words.contains("--method") && !words.contains("-X"),
            "{words}"
        );
    }
}

#[test]
fn work_start_is_refused_outside_bateri_and_for_what_is_not_a_start_and_nothing_is_run() {
    let home = Home::new();
    let heard = home.ask(
        &Script::new()
            .call("work_options", json!({}))
            .call("work_start", start_231())
            .env(IN_BATERI.0, "")
            .call("work_start", json!({ "repo": "acme/api; ls", "number": 231, "kind": "pull", "agent": "claude", "folder": "here", "place": "tab" }))
            .call("work_start", json!({ "repo": "acme/api", "number": 231, "kind": "pull", "agent": "gemini", "folder": "here", "place": "tab" }))
            .call("work_start", json!({ "repo": "acme/api", "number": 231, "kind": "pull", "agent": "claude", "folder": "elsewhere", "place": "tab" }))
            .call("work_start", json!({ "repo": "acme/api", "number": 231, "kind": "pull", "agent": "claude", "folder": "here", "place": "tab", "task": "rm" }))
            .call("work_start", json!({ "repo": "acme/api", "number": 231, "kind": "pull", "agent": "claude", "folder": "here", "place": "tab", "prompt": "\u{1b}[31m" }))
            .call("work_start", json!({ "repo": "acme/api", "number": 231, "kind": "pull", "agent": "claude", "folder": "here", "place": "tab", "extra": 1 })),
    );
    assert!(
        heard[0].result()["unavailable"].is_string(),
        "{:?}",
        heard[0]
    );
    assert!(heard[1].failed("unavailable"), "{:?}", heard[1]);
    for each in &heard[2..] {
        assert!(each.failed("bad-params"), "{each:?}");
    }
    assert!(home.bateri_calls().is_empty(), "{:?}", home.bateri_calls());
}

#[test]
fn go_to_agent_takes_the_keyboard_to_the_pane_of_the_agent_that_was_started_and_says_where_none_is()
{
    let home = Home::new();
    let heard = home.ask(
        &Script::new()
            .env(IN_BATERI.0, IN_BATERI.1)
            .call("go_to_agent", json!({ "id": "acme/api#231" }))
            .call("work_start", start_231())
            .call("go_to_agent", json!({ "id": "acme/api#231" }))
            .call("go_to_agent", json!({ "id": "acme/web#96" }))
            .call("go_to_agent", json!({ "id": "acme/api#231; ls" })),
    );
    // No agent before one was started, and none for another pull request.
    assert!(heard[0].failed("unavailable"), "{:?}", heard[0]);
    assert_eq!(heard[2].result().as_object().map(|map| map.len()), Some(0));
    assert!(heard[3].failed("unavailable"), "{:?}", heard[3]);
    assert!(heard[4].failed("unavailable"), "{:?}", heard[4]);
    let focused: Vec<Vec<String>> = home
        .bateri_calls()
        .into_iter()
        .filter(|call| call[0] == "focus")
        .collect();
    assert_eq!(focused, [["focus", "pane", "p41"]], "{focused:?}");
}

/// The stand-in `bateri` has made the pane `p41`, as a tab named for the pull request: an agent at work
/// that is not the pen's own.
fn an_agent_is_at_work(home: &Home) {
    let mut command = home.command("bateri");
    command.args(["tab", "--label", "acme/api#231"]);
    let ran = home.run(command);
    assert_eq!(ran.stdout.trim(), "p41");
}

#[test]
fn ghpen_list_prints_the_lists_with_the_agent_on_its_line_as_text_and_as_json() {
    let home = Home::new();
    an_agent_is_at_work(&home);
    let mut command = home.ghpen();
    command.args(["list"]).env(IN_BATERI.0, IN_BATERI.1);
    let ran = home.run(command);
    assert_eq!(ran.status, Some(0), "{}", ran.stderr);
    assert!(
        ran.stdout.starts_with("My pull requests\n  Needs you"),
        "{}",
        ran.stdout
    );
    let line = ran
        .stdout
        .lines()
        .find(|line| line.contains("acme/api#231"))
        .expect("the line");
    assert!(line.ends_with("[Claude, at work]"), "{line}");
    assert_eq!(ran.stdout.matches("[Claude").count(), 1, "{}", ran.stdout);
    let mut command = home.ghpen();
    command
        .args(["list", "--json"])
        .env(IN_BATERI.0, IN_BATERI.1);
    let ran = home.run(command);
    let value: Value =
        serde_json::from_str(&ran.stdout).unwrap_or_else(|why| panic!("{why}: {}", ran.stdout));
    assert_eq!(value["list"], "mine");
    assert_eq!(value["login"], "ada");
    let rows = value["rows"].as_array().expect("rows");
    let row = rows.iter().find(|row| row["number"] == 231).expect("#231");
    assert_eq!(row["agent"]["name"], "Claude");
    assert_eq!(row["checks"], "fail");
    assert_eq!(row["group"], "Needs you");
    assert!(rows.iter().any(|row| row["agent"].is_null()));
    // Outside a pane of bateri no agent is looked for and none is told.
    let ran = home.run({
        let mut command = home.ghpen();
        command.args(["list", "--json"]);
        command
    });
    let value: Value = serde_json::from_str(&ran.stdout).expect("JSON");
    assert!(
        value["rows"]
            .as_array()
            .expect("rows")
            .iter()
            .all(|row| row["agent"].is_null())
    );
    // The other lists.
    for (flag, key, word) in [
        ("--reviews", "reviews", "Waiting for you"),
        ("--issues", "issues", "#224"),
    ] {
        let mut command = home.ghpen();
        command.args(["list", flag, "--json"]);
        let ran = home.run(command);
        let value: Value = serde_json::from_str(&ran.stdout)
            .unwrap_or_else(|why| panic!("{flag}: {why}: {}", ran.stdout));
        assert_eq!(value["list"], key);
        assert!(
            !value["rows"].as_array().expect("rows").is_empty(),
            "{flag}"
        );
        let _ = word;
    }
    // Every call of GitHub's was a read.
    for call in home.calls() {
        let words = call.argv.join(" ");
        assert!(!call.stdin.contains("mutation"), "{}", call.stdin);
        assert!(
            !words.contains("--method") && !words.contains("-X"),
            "{words}"
        );
    }
}

#[test]
fn ghpen_agent_goes_to_the_pane_of_the_agent_and_says_where_there_is_none() {
    let home = Home::new();
    an_agent_is_at_work(&home);
    let mut command = home.ghpen();
    command
        .args(["agent", "acme/api#231"])
        .env(IN_BATERI.0, IN_BATERI.1);
    let ran = home.run(command);
    assert_eq!(ran.status, Some(0), "{}", ran.stderr);
    assert!(
        home.bateri_calls()
            .iter()
            .any(|call| call == &["focus", "pane", "p41"]),
        "{:?}",
        home.bateri_calls()
    );
    let mut command = home.ghpen();
    command
        .args(["agent", "acme/api#999"])
        .env(IN_BATERI.0, IN_BATERI.1);
    let ran = home.run(command);
    assert_eq!(ran.status, Some(1));
    assert!(
        ran.stderr.contains("no agent is at work on acme/api#999"),
        "{}",
        ran.stderr
    );
    // What is not a reference is a mistake of the command, before anything is looked at.
    let mut command = home.ghpen();
    command.args(["agent", "acme/api"]);
    let ran = home.run(command);
    assert_eq!(ran.status, Some(2));
    // No write command: `ghpen comment` and the like are not commands.
    for words in [
        ["comment", "acme/api#1"],
        ["review", "acme/api#1"],
        ["start", "acme/api#1"],
    ] {
        let mut command = home.ghpen();
        command.args(words);
        let ran = home.run(command);
        assert_eq!(ran.status, Some(2), "{words:?}");
    }
}

#[test]
fn the_agents_at_work_are_in_the_topic_whoever_started_them() {
    let home = Home::new();
    an_agent_is_at_work(&home);
    let log = home.record(&listening().env(IN_BATERI.0, IN_BATERI.1));
    let told = pushes(&log);
    let working = told
        .iter()
        .find(|topic| topic["working"]["acme/api#231"].is_object())
        .unwrap_or_else(|| panic!("a topic with the agent: {told:?}\n{log}"));
    assert_eq!(working["working"]["acme/api#231"]["agent"], "Claude");
    assert_eq!(working["working"]["acme/api#231"]["idle"], false);
    // Outside a pane of bateri the panes are not looked at.
    let home = Home::new();
    an_agent_is_at_work(&home);
    let log = home.record(&listening());
    assert!(
        pushes(&log).iter().all(|topic| topic["working"]
            .as_object()
            .is_some_and(|map| map.is_empty())),
        "{log}"
    );
    assert!(home.bateri_looks().is_empty(), "{:?}", home.bateri_looks());
}

// --- Watching the checks and the notifications ---------------------------------------------------------

#[test]
fn checks_that_end_are_told_by_the_topic_once_each_and_the_open_pull_requests_are_asked_for_alone()
{
    let home = Home::new();
    // The stand-in has #88 and #233 running, and ends them two seconds after the first answer; the
    // checks are asked for every second.
    let log = home.record(
        &listening()
            .env("GHPEN_CHECKS_EVERY", "1")
            .env("STANDIN_AFTER", "2")
            .limit(10),
    );
    let told = pushes(&log);
    let ended = told
        .iter()
        .find(|topic| topic["finished"]["seq"] == 2)
        .unwrap_or_else(|| panic!("two checks ended: {told:?}\n{log}"));
    let items = ended["finished"]["items"].as_array().expect("items");
    let which: Vec<String> = items
        .iter()
        .map(|item| format!("{}#{} {}", item["repo"], item["number"], item["result"]))
        .collect();
    assert_eq!(items.len(), 2, "{which:?}");
    assert!(
        which.iter().any(|item| item == "\"acme/web\"#88 \"pass\""),
        "{which:?}"
    );
    assert!(
        which.iter().any(|item| item == "\"acme/api\"#233 \"pass\""),
        "{which:?}"
    );
    // Never more than once each: the number only goes up to two.
    assert!(
        told.iter()
            .all(|topic| topic["finished"]["seq"].as_u64() <= Some(2)),
        "{told:?}"
    );
    // Before they ended the topic had none, and the lists did not tell it again.
    assert_eq!(told[0]["finished"]["seq"], 0);
    // GitHub was asked for the open pull requests alone, as a read, and for nothing new.
    let operations: Vec<String> = home.calls().iter().map(common::Call::operation).collect();
    assert!(
        operations.iter().any(|each| each == "MyOpen"),
        "{operations:?}"
    );
    for call in home.calls() {
        let words = call.argv.join(" ");
        assert!(
            call.argv == ["--version"]
                || call.argv == ["api", "graphql", "--input", "-"]
                || call.argv == ["api", "notifications?all=true&per_page=50"],
            "{words}"
        );
        assert!(!call.stdin.contains("mutation"), "{}", call.stdin);
    }
}
