//! The command line: `ghpen` opens the pane; `--text`, `--version`, `help`, `list` and `agent` are answered
//! here.

use crate::cli::list::Which;

/// What the command line asks.
#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    /// Open the client (or, where no terminal shows it, print the text).
    Run(Line),
    /// Print a list as text or JSON, each line with the agent at work on it, and end.
    List { which: Which, json: bool },
    /// Take the keyboard to the pane of the agent at work on this pull request or issue
    /// (`owner/name#number`), and end.
    Agent(String),
    /// Say these words on stdout and end.
    Say(String),
    /// Refuse: these words on stderr, status 2.
    Refuse(String),
}

/// The options of a run of the client.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Line {
    /// Print the lists as text and end, in any terminal.
    pub text: bool,
}

const HELP: &str = "ghpen: GitHub in the terminal pane: the pull requests and reviews waiting for you,\ntheir checks and diffs, and an agent started on the one you open.\n\n  ghpen                       open it in this pane\n  ghpen --text                print the lists as text and end\n  ghpen list [--reviews|--issues] [--json]\n                              print a list, each line with the agent at work on it\n  ghpen agent owner/repo#n    go to the pane of the agent at work on it\n  ghpen --version             say the version\n  ghpen help                  this\n\nIt asks GitHub through `gh`, as the person `gh` is signed in as (`gh auth login`), and the command line\nwrites nothing to it (the pane writes only a comment, a review or a notification read, when you do it).\nWhat an agent writes it writes with `gh`. The agents are found in the panes of bateri.\n";

/// Whether `word` is the reference of a pull request or an issue: `owner/name#number`.
fn is_reference(word: &str) -> bool {
    word.rsplit_once('#').is_some_and(|(repo, number)| {
        crate::github::validate::repo(repo).is_some()
            && crate::github::validate::number(number).is_some()
    })
}

fn list(rest: &[String]) -> Asked {
    let mut which = Which::Mine;
    let mut json = false;
    let mut chosen = false;
    for word in rest {
        match word.as_str() {
            "--json" => json = true,
            "--reviews" | "--issues" if chosen => {
                return Asked::Refuse(
                    "ghpen: list takes one of --reviews and --issues, not both".to_owned(),
                );
            }
            "--reviews" => {
                which = Which::Reviews;
                chosen = true;
            }
            "--issues" => {
                which = Which::Issues;
                chosen = true;
            }
            other => {
                return Asked::Refuse(format!(
                    "ghpen: {other:?} is not an option of list: --reviews, --issues, --json"
                ));
            }
        }
    }
    Asked::List { which, json }
}

/// Reads the arguments (without the program's name).
pub fn read(args: impl Iterator<Item = String>) -> Asked {
    let args: Vec<String> = args.collect();
    match args.as_slice() {
        [] => Asked::Run(Line::default()),
        [one] if one == "--text" => Asked::Run(Line { text: true }),
        [one] if one == "--version" || one == "-V" => {
            Asked::Say(format!("ghpen {}\n", env!("CARGO_PKG_VERSION")))
        }
        [one] if one == "help" || one == "--help" || one == "-h" => Asked::Say(HELP.to_owned()),
        [first, rest @ ..] if first == "list" => list(rest),
        [first, reference] if first == "agent" && is_reference(reference) => {
            Asked::Agent(reference.clone())
        }
        [first, ..] if first == "agent" => Asked::Refuse(
            "ghpen: agent takes the reference of a pull request or an issue: owner/repo#number"
                .to_owned(),
        ),
        [first, ..] => Asked::Refuse(format!(
            "ghpen: {first:?} is not a command; `ghpen help` lists them"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(words: &[&str]) -> Asked {
        read(words.iter().map(|word| (*word).to_owned()))
    }

    #[test]
    fn the_arguments_are_read_into_what_is_asked() {
        assert_eq!(asked(&[]), Asked::Run(Line { text: false }));
        assert_eq!(asked(&["--text"]), Asked::Run(Line { text: true }));
        assert!(matches!(asked(&["--version"]), Asked::Say(text) if text.starts_with("ghpen 0.")));
        assert!(matches!(asked(&["help"]), Asked::Say(_)));
        assert!(matches!(asked(&["frob"]), Asked::Refuse(_)));
    }

    #[test]
    fn list_takes_one_list_and_json_and_agent_takes_a_reference() {
        assert_eq!(
            asked(&["list"]),
            Asked::List {
                which: Which::Mine,
                json: false
            }
        );
        assert_eq!(
            asked(&["list", "--reviews", "--json"]),
            Asked::List {
                which: Which::Reviews,
                json: true
            }
        );
        assert!(matches!(
            asked(&["list", "--reviews", "--issues"]),
            Asked::Refuse(_)
        ));
        assert!(matches!(asked(&["list", "--text"]), Asked::Refuse(_)));
        assert_eq!(
            asked(&["agent", "acme/api#231"]),
            Asked::Agent("acme/api#231".to_owned())
        );
        for bad in [
            "acme/api",
            "acme/api#0",
            "acme#1",
            "-a/b#1",
            "acme/api#1; ls",
        ] {
            assert!(matches!(asked(&["agent", bad]), Asked::Refuse(_)), "{bad}");
        }
        assert!(matches!(asked(&["agent"]), Asked::Refuse(_)));
    }
}
