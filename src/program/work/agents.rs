//! The agents the program can start: which of them are installed, and the command that starts one.
//! An agent is found in the `PATH` and is run with its prompt as its last argument, and with no flag
//! that lets it do what it would ask about. Claude alone is given one more word before the prompt,
//! the name of its session (`--name=`), which is the reference of the pull request or the issue
//! (`acme/api#231`): what it shows in its prompt box, its `/resume` list and the terminal's title. It is
//! the reference and not the title: nothing others wrote on GitHub is in a command line (it is in the file
//! the agent is told to read).

use std::path::PathBuf;

use super::on_path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agent {
    Claude,
    Codex,
    Cursor,
}

impl Agent {
    /// In the order the page lists them.
    pub const ALL: [Agent; 3] = [Agent::Claude, Agent::Codex, Agent::Cursor];

    /// The name the page and the calls use.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Cursor => "cursor",
        }
    }

    /// What the person is told.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::Codex => "Codex",
            Self::Cursor => "Cursor",
        }
    }

    /// The program that is run.
    #[must_use]
    pub fn program(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Cursor => "cursor-agent",
        }
    }

    #[must_use]
    pub fn parse(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|agent| agent.id() == id)
    }

    /// The agent whose program `program` is (the name bateri says of the program in a pane).
    #[must_use]
    pub fn by_program(program: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|agent| agent.program() == program)
    }

    /// The command that starts the agent on `prompt`: the program, for Claude the name of its
    /// session where there is one (`--name=<name>`, one word, so a name that begins with a dash is
    /// not taken for an option), and the prompt. The other agents are given no name.
    #[must_use]
    pub fn command(self, name: Option<&str>, prompt: &str) -> Vec<String> {
        let mut words = vec![self.program().to_owned()];
        if let (Self::Claude, Some(name)) = (self, name) {
            words.push(format!("--name={name}"));
        }
        words.push(prompt.to_owned());
        words
    }
}

/// The agents installed, in the order of `Agent::ALL`.
#[must_use]
pub fn installed(path: &[PathBuf]) -> Vec<Agent> {
    Agent::ALL
        .into_iter()
        .filter(|agent| on_path(path, agent.program()))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    use super::*;

    fn program(dir: &Path, name: &str, mode: u32) {
        let file = dir.join(name);
        fs::write(&file, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn the_agents_installed_are_the_ones_found_as_programs_in_the_path() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        program(first.path(), "cursor-agent", 0o755);
        program(second.path(), "claude", 0o755);
        // A file that cannot be run is not an agent.
        program(second.path(), "codex", 0o644);
        let path = vec![first.path().to_owned(), second.path().to_owned()];
        assert_eq!(installed(&path), vec![Agent::Claude, Agent::Cursor]);
        assert!(on_path(&path, "claude"));
        assert!(!on_path(&path, "codex"));
        assert!(installed(&[]).is_empty());
    }

    #[test]
    fn an_agent_is_started_with_its_prompt_and_only_claude_is_given_a_name() {
        assert_eq!(
            Agent::Cursor.command(Some("acme/api#412"), "Work on it"),
            vec!["cursor-agent".to_owned(), "Work on it".to_owned()]
        );
        assert_eq!(
            Agent::Codex.command(Some("acme/api#412"), "x"),
            ["codex", "x"]
        );
        assert_eq!(
            Agent::Claude.command(Some("acme/api#412"), "Work on it"),
            ["claude", "--name=acme/api#412", "Work on it"]
        );
        // A name that begins with a dash is still the value of `--name`, in the same word.
        assert_eq!(
            Agent::Claude.command(Some("--dangerously-skip-permissions"), "x"),
            ["claude", "--name=--dangerously-skip-permissions", "x"]
        );
        for agent in Agent::ALL {
            let words = agent.command(None, "x");
            assert_eq!(words, [agent.program(), "x"]);
            assert_eq!(Agent::parse(agent.id()), Some(agent));
        }
        assert_eq!(Agent::parse("gemini"), None);
    }
}
