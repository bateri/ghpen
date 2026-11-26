//! Handing a pull request or an issue to an agent, and the panes of bateri that run an agent or the
//! person's sign-in. It takes and gives plain Rust values and knows nothing of the page.
//!
//! What it needs of the machine (the `PATH`, whether the pen runs in bateri, the folder it started
//! in) is read once, in `main.rs`, as a [`Setup`]; what it runs is run by a [`Runner`], so that a
//! test says what `bateri` answers without running it.
//!
//!   bateri     the pane that runs the agent, and the wait for its end
//!   runner     the way a program is run

pub mod bateri;
pub mod runner;

use std::path::PathBuf;

/// What the machine says: where programs are, whether the pen runs in a pane of bateri, and the
/// folder it started in.
#[derive(Debug, Clone, Default)]
pub struct Setup {
    /// The directories of the `PATH`.
    pub path: Vec<PathBuf>,
    /// The pen runs in a pane of bateri, which is where a pane can be made: one of `PANE_ADDRESS` is
    /// set.
    pub in_bateri: bool,
    /// The folder the pen was started in.
    pub folder: Option<PathBuf>,
}

/// Whether `program` is a file that can be run in one of the directories of the `PATH`.
#[must_use]
pub fn on_path(path: &[PathBuf], program: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.iter().any(|dir| {
        std::fs::metadata(dir.join(program))
            .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
    })
}

/// The variables that hold the address of the pane the pen runs in: the first is in the shells
/// bateri holds on its own machine, the second is what `ssh` carries to a server, whose shells have
/// no other. bateri's own command takes either to know whose pane asks, so a pane on a server is
/// one too.
const PANE_ADDRESS: [&str; 2] = ["BATERI_TAB_URL", "LC_BATERI_TAB_URL"];

impl Setup {
    /// The setup of an environment, given the way to look a variable up and the folder.
    pub fn resolve(get: &dyn Fn(&str) -> Option<String>, folder: Option<PathBuf>) -> Self {
        let path = get("PATH")
            .map(|paths| {
                std::env::split_paths(&paths)
                    .filter(|p| !p.as_os_str().is_empty())
                    .collect()
            })
            .unwrap_or_default();
        Self {
            path,
            in_bateri: PANE_ADDRESS
                .iter()
                .any(|name| get(name).is_some_and(|url| !url.is_empty())),
            folder,
        }
    }

    /// Why a pane cannot be made here, or nothing.
    #[must_use]
    pub fn no_pane(&self) -> Option<String> {
        if !self.in_bateri {
            return Some("ghpen is not in a bateri pane, which is where a pane is made".to_owned());
        }
        if !on_path(&self.path, bateri::PROGRAM) {
            return Some("bateri is not in your PATH".to_owned());
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(vars: &[(&str, &str)]) -> Setup {
        let vars: Vec<(String, String)> = vars
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        Setup::resolve(
            &|name| vars.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()),
            None,
        )
    }

    #[test]
    fn the_pen_is_in_bateri_where_either_address_is_set() {
        assert!(!setup(&[]).in_bateri);
        assert!(setup(&[("BATERI_TAB_URL", "bateri://t")]).in_bateri);
        assert!(setup(&[("LC_BATERI_TAB_URL", "bateri://t")]).in_bateri);
        assert!(!setup(&[("BATERI_TAB_URL", "")]).in_bateri);
        assert!(setup(&[]).no_pane().is_some());
    }
}
