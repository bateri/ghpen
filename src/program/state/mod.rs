//! What the program keeps for the person between runs: how wide the pull request stands beside the
//! list and what the forms were last left at, and the files of what is handed to an agent. It holds no
//! key (`gh` has the person's). It knows nothing of the page.
//!
//! Where things are is read once, in `main.rs`, from the environment, and given here as a lookup:
//! nothing of `state/` reads the environment itself, so a test of it is of the directory it is given
//! and never of the home of whoever runs it.

pub mod prefs;

use std::path::PathBuf;

/// The directories the program uses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Paths {
    /// Where the preferences and what is handed to an agent are kept: `$XDG_STATE_HOME/ghpen`, else
    /// `~/.local/state/ghpen`.
    pub state: Option<PathBuf>,
}

impl Paths {
    /// The directories, given the way to look a variable up (the environment, in the program).
    pub fn resolve(get: &dyn Fn(&str) -> Option<String>) -> Self {
        let set = |name: &str| get(name).filter(|value| !value.is_empty());
        let state = set("XDG_STATE_HOME")
            .map(|base| PathBuf::from(base).join("ghpen"))
            .or_else(|| {
                set("HOME").map(|home| {
                    PathBuf::from(home)
                        .join(".local")
                        .join("state")
                        .join("ghpen")
                })
            });
        Self { state }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(vars: &[(&str, &str)]) -> Paths {
        let vars: Vec<(String, String)> = vars
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        Paths::resolve(&|name| vars.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()))
    }

    #[test]
    fn the_state_directory_is_xdg_then_home() {
        let all = [("XDG_STATE_HOME", "/s"), ("HOME", "/h")];
        assert_eq!(paths(&all).state, Some(PathBuf::from("/s/ghpen")));
        assert_eq!(
            paths(&all[1..]).state,
            Some(PathBuf::from("/h/.local/state/ghpen"))
        );
        assert_eq!(paths(&[]).state, None);
        assert_eq!(
            paths(&[("XDG_STATE_HOME", ""), ("HOME", "/h")]).state,
            Some(PathBuf::from("/h/.local/state/ghpen"))
        );
    }
}
