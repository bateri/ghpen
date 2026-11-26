//! The command line: `ghpen` opens the pane; `--text`, `--version` and `help` are answered here.

/// What the command line asks.
#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    /// Open the client (or, where no terminal shows it, print the text).
    Run(Line),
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

const HELP: &str = "ghpen: GitHub in the terminal pane: the pull requests and reviews waiting for you,\ntheir checks and diffs, and an agent started on the one you open.\n\n  ghpen            open it in this pane\n  ghpen --text     print the lists as text and end\n  ghpen --version  say the version\n  ghpen help       this\n\nIt asks GitHub through `gh`, as the person `gh` is signed in as (`gh auth login`).\n";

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
}
