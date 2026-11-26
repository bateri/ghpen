//! The preferences kept in `prefs.json` of the state directory: small, and never trusted: a file that
//! cannot be read is as if there were none.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// The widest a kept panel width may be taken: a number from a file is not drawn as it is.
pub const PANEL_MOST: u32 = 4000;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// How wide what stands beside the list was last left, points.
    pub panel: Option<u32>,
    /// The list the person last looked at (`mine`, `reviews`, `inbox`, `issues`).
    pub list: Option<String>,
    /// What the last agent was started with: which (`claude`), where it works (`here`, `worktree`) and
    /// where its pane went (`split`, `tab`).
    pub agent: Option<String>,
    pub folder: Option<String>,
    pub place: Option<String>,
}

/// The preferences kept in `dir`, or none.
#[must_use]
pub fn load(dir: &Path) -> Prefs {
    let mut prefs: Prefs = std::fs::read_to_string(dir.join("prefs.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    prefs.panel = prefs.panel.filter(|width| (1..=PANEL_MOST).contains(width));
    prefs.list = prefs
        .list
        .filter(|list| matches!(list.as_str(), "mine" | "reviews" | "inbox" | "issues"));
    prefs.agent = prefs
        .agent
        .filter(|agent| crate::work::agents::Agent::parse(agent).is_some());
    prefs.folder = prefs
        .folder
        .filter(|folder| crate::work::Folder::parse(folder).is_some());
    prefs.place = prefs
        .place
        .filter(|place| crate::work::bateri::Place::parse(place).is_some());
    prefs
}

/// Keeps `prefs` in `dir` (made, `0700`, if it is not there).
///
/// # Errors
///
/// The words of why it could not be written.
pub fn save(dir: &Path, prefs: &Prefs) -> Result<(), String> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .map_err(|why| why.to_string())?;
    let text = serde_json::to_string_pretty(prefs).map_err(|why| why.to_string())?;
    let part = dir.join("prefs.json.part");
    std::fs::write(&part, text).map_err(|why| why.to_string())?;
    std::fs::rename(&part, dir.join("prefs.json")).map_err(|why| why.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_is_read_back_and_what_is_wrong_is_left_out() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(dir.path()), Prefs::default());
        let prefs = Prefs {
            panel: Some(520),
            list: Some("reviews".to_owned()),
            agent: Some("codex".to_owned()),
            folder: Some("worktree".to_owned()),
            place: Some("tab".to_owned()),
        };
        save(&dir.path().join("state"), &prefs).unwrap();
        assert_eq!(load(&dir.path().join("state")), prefs);
        std::fs::write(
            dir.path().join("prefs.json"),
            r#"{"panel":999999,"list":"elsewhere","agent":"gemini","folder":"there","place":"floor"}"#,
        )
        .unwrap();
        assert_eq!(load(dir.path()), Prefs::default());
        std::fs::write(dir.path().join("prefs.json"), "not json").unwrap();
        assert_eq!(load(dir.path()), Prefs::default());
    }
}
