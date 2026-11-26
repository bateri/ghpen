//! The command line beyond `--text`: `ghpen list` (a list, each line with the agent that works on it) and
//! `ghpen agent` (the keyboard to the pane of that agent). They read; nothing here writes to GitHub: its
//! command line is `gh`, and what an agent writes it writes with `gh`. It knows nothing of the page.

pub mod list;

use std::collections::HashMap;

use crate::session::Working;

/// Where the agent of `reference` (`acme/api#231`) is, or why no agent is: for `ghpen agent`.
///
/// # Errors
///
/// The words that say why there is none.
pub fn pane_of<'a>(
    working: &'a HashMap<String, Working>,
    reference: &str,
) -> Result<&'a Working, String> {
    working
        .get(reference)
        .ok_or_else(|| format!("no agent is at work on {reference}"))
}
