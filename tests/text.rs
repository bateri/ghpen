//! ghpen as a program with no view: the lists printed as text, through a `gh` that is a stand-in
//! (`test/stand-in/`), in the environment of `common`. The person's own `gh` and login are looked for
//! everywhere they could be seen.

// A test that cannot go on fails where it stands, helpers included.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{Home, stand_in_bin};

#[test]
fn the_environment_of_the_tests_touches_nothing_of_the_machine() {
    let home = Home::new();
    let mut env = home.command("/usr/bin/env");
    // What the person has set in the shell that runs the tests must not get through.
    env.env("GH_TOKEN", "must not survive")
        .env("GITHUB_TOKEN", "must not survive")
        .env("GH_ENTERPRISE_TOKEN", "must not survive")
        .env("GH_HOST", "must not survive")
        .env("BATERI_TAB_URL", "must not survive")
        .env_remove("GH_TOKEN")
        .env_remove("GITHUB_TOKEN")
        .env_remove("GH_ENTERPRISE_TOKEN")
        .env_remove("GH_HOST")
        .env_remove("BATERI_TAB_URL");
    let said = home.run(env).stdout;
    let var = |name: &str| {
        said.lines()
            .find_map(|line| line.strip_prefix(&format!("{name}=")))
            .map(str::to_owned)
    };
    let tmp = home.dir.path().to_str().unwrap().to_owned();
    // The PATH is built from nothing: the stand-ins, then the system's directories.
    assert_eq!(
        var("PATH").unwrap(),
        format!("{}:/usr/bin:/bin", stand_in_bin().display())
    );
    for name in [
        "HOME",
        "XDG_CONFIG_HOME",
        "XDG_STATE_HOME",
        "GH_CONFIG_DIR",
        "TMPDIR",
    ] {
        assert!(
            var(name).unwrap().starts_with(&tmp),
            "{name} is under the test's directory"
        );
    }
    for name in [
        "GH_TOKEN",
        "GITHUB_TOKEN",
        "GH_ENTERPRISE_TOKEN",
        "GH_HOST",
        "BATERI_TAB_URL",
    ] {
        assert_eq!(var(name), None, "{name}");
    }
    // `gh` is the stand-in, and so are `bateri` and the agents.
    for program in ["gh", "bateri", "claude", "codex", "cursor-agent"] {
        let which = home.run({
            let mut which = home.command("/bin/sh");
            which.args(["-c", &format!("command -v {program}")]);
            which
        });
        assert_eq!(
            which.stdout.trim(),
            stand_in_bin().join(program).to_str().unwrap(),
            "{program}"
        );
    }
}

#[test]
fn the_pull_requests_are_printed_in_their_groups_and_the_run_ends_well() {
    let home = Home::new();
    let ran = home.run({
        let mut command = home.ghpen();
        command.arg("--text");
        command
    });
    assert_eq!(ran.status, Some(0), "{}", ran.stderr);
    let out = ran.stdout;
    assert!(out.starts_with("ada on GitHub\n"), "{out}");
    assert!(out.contains("My pull requests (10)"), "{out}");
    let at = |text: &str| {
        out.find(text)
            .unwrap_or_else(|| panic!("{text:?} is in the text: {out}"))
    };
    assert!(at("Needs you (3)") < at("Ready to merge (2)"), "{out}");
    assert!(at("Ready to merge (2)") < at("In review (3)"), "{out}");
    assert!(at("In review (3)") < at("Draft (2)"), "{out}");
    assert!(at("Draft (2)") < at("Merged (12)"), "{out}");
    assert!(out.contains("acme/api#231"), "{out}");
    assert!(out.contains("Conflicts"), "{out}");
    // What is folded in the pane is a count here, not rows.
    assert!(!out.contains("Bump the HTTP client"), "{out}");
    assert!(out.contains("Waiting for you"), "{out}");
    assert!(out.contains("Stream the audit log export"), "{out}");
    assert!(out.contains("unread"), "{out}");
    assert_eq!(ran.stderr, "");
}

#[test]
fn only_reads_reach_gh_and_never_a_login() {
    let home = Home::new();
    let ran = home.run({
        let mut command = home.ghpen();
        command.arg("--text");
        command
    });
    assert_eq!(ran.status, Some(0), "{}", ran.stderr);
    let calls = home.calls();
    assert!(calls.len() >= 4, "{calls:?}");
    for call in &calls {
        let words = call.argv.join(" ");
        assert!(!words.contains("token"), "{words}");
        assert!(!words.contains("login"), "{words}");
        assert!(!call.stdin.contains("mutation"), "{}", call.stdin);
    }
}

#[test]
fn without_gh_the_text_says_where_to_get_it_and_the_run_ends_with_two() {
    let home = Home::new();
    let ran = home.run({
        let mut command =
            home.command_over(common::program(), home.path("empty-bin").to_str().unwrap());
        command.arg("--text");
        command
    });
    assert_eq!(ran.status, Some(2), "{}", ran.stderr);
    assert!(ran.stderr.contains("cli.github.com"), "{}", ran.stderr);
    assert_eq!(ran.stdout, "");
}

#[test]
fn signed_out_the_text_says_how_to_sign_in_and_the_run_ends_with_two() {
    let home = Home::new();
    let ran = home.run({
        let mut command = home.ghpen();
        command.arg("--text").env("STANDIN_GH", "signed-out");
        command
    });
    assert_eq!(ran.status, Some(2), "{}", ran.stderr);
    assert!(ran.stderr.contains("gh auth login"), "{}", ran.stderr);
}

#[test]
fn where_github_asks_to_wait_the_text_says_so_and_the_run_ends_with_one() {
    let home = Home::new();
    let ran = home.run({
        let mut command = home.ghpen();
        command.arg("--text").env("STANDIN_GH", "rate-limited");
        command
    });
    assert_eq!(ran.status, Some(1), "{}", ran.stderr);
    assert!(ran.stderr.contains("wait"), "{}", ran.stderr);
}

#[test]
fn an_argument_it_does_not_know_is_refused_and_help_and_the_version_are_said() {
    let home = Home::new();
    let refused = home.run({
        let mut command = home.ghpen();
        command.arg("destroy");
        command
    });
    assert_ne!(refused.status, Some(0));
    assert!(home.calls().is_empty(), "nothing is asked of GitHub");
    let version = home.run({
        let mut command = home.ghpen();
        command.arg("--version");
        command
    });
    assert_eq!(version.status, Some(0));
    assert!(
        version.stdout.contains(env!("CARGO_PKG_VERSION")),
        "{}",
        version.stdout
    );
    let help = home.run({
        let mut command = home.ghpen();
        command.arg("help");
        command
    });
    assert_eq!(help.status, Some(0));
    assert!(help.stdout.contains("--text"), "{}", help.stdout);
}
