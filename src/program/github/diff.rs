//! The change of one file of a pull request: GitHub's REST list of the files (`pulls/{n}/files`, a
//! hundred to a page, three pages at the most), where each has its `patch` unless GitHub does not diff
//! it. The path asked for is never an argument of the child's command line: the list is read and the
//! file is looked for in it.

use serde_json::Value;

use super::{Client, Problem, validate};
use crate::model::diff::{FileDiff, pair_lines, parse_patch};

/// The pages of the list that are asked for (a hundred files each).
const PAGES_MOST: u32 = 3;
/// The most bytes of a page of the list that are read.
const PAGE_BYTES: usize = 32 * 1024 * 1024;

/// The file `path` of the list `text` (one page of `pulls/{n}/files`), read, if it is there.
///
/// # Errors
///
/// The page is not JSON that GitHub's list is.
pub fn find(text: &str, path: &str) -> Result<Option<FileDiff>, Problem> {
    let files: Vec<Value> = serde_json::from_str(text).map_err(|_| {
        Problem::Failed("GitHub told the files in a form this pen does not read".to_owned())
    })?;
    let Some(file) = files
        .iter()
        .find(|file| file.get("filename").and_then(Value::as_str) == Some(path))
    else {
        return Ok(None);
    };
    let count = |key: &str| file.get(key).and_then(Value::as_u64).unwrap_or(0);
    let lines = file
        .get("patch")
        .and_then(Value::as_str)
        .and_then(parse_patch);
    Ok(Some(FileDiff {
        path: path.to_owned(),
        status: file
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("modified")
            .to_owned(),
        additions: count("additions"),
        deletions: count("deletions"),
        previous: file
            .get("previous_filename")
            .and_then(Value::as_str)
            .map(str::to_owned),
        too_large: lines.is_none(),
        pairs: lines.as_deref().map(pair_lines).unwrap_or_default(),
        lines: lines.unwrap_or_default(),
    }))
}

impl Client {
    /// The change of `path` in the pull request `number` of `repo`.
    ///
    /// # Errors
    ///
    /// The arguments are not what GitHub's names are, the file is not in the pull request, or why
    /// GitHub did not say.
    pub fn file_diff(
        &self,
        repo: &str,
        number: u64,
        path: &str,
        stopped: &dyn Fn() -> bool,
    ) -> Result<FileDiff, Problem> {
        let Some((owner, name)) = validate::repo(repo) else {
            return Err(Problem::Failed("that is not a repository".to_owned()));
        };
        for page in 1..=PAGES_MOST {
            let args = vec![
                "api".to_owned(),
                format!("repos/{owner}/{name}/pulls/{number}/files?per_page=100&page={page}"),
            ];
            let ran = self.run_in(
                &args,
                None,
                super::exec::LIST_SECONDS,
                None,
                Some(PAGE_BYTES),
                stopped,
            )?;
            if !ran.ok {
                return Err(self.refused(&ran, stopped));
            }
            if let Some(found) = find(&ran.out, path)? {
                return Ok(found);
            }
            // (A page of fewer than a hundred is the last.)
            let held = serde_json::from_str::<Vec<Value>>(&ran.out).map_or(0, |files| files.len());
            if held < 100 {
                break;
            }
        }
        Err(Problem::Failed(
            "GitHub does not list that file in the pull request".to_owned(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_found_by_its_path_and_one_without_a_patch_is_too_large() {
        let page = r#"[
            {"filename":"src/a.rs","status":"modified","additions":1,"deletions":1,"patch":"@@ -1,1 +1,1 @@\n-a\n+b"},
            {"filename":"big.sql","status":"added","additions":90000,"deletions":0},
            {"filename":"new.rs","status":"renamed","previous_filename":"old.rs","additions":0,"deletions":0,"patch":""}
        ]"#;
        let a = find(page, "src/a.rs").unwrap().unwrap();
        assert!(!a.too_large);
        assert_eq!(a.lines.len(), 3);
        let big = find(page, "big.sql").unwrap().unwrap();
        assert!(big.too_large);
        assert!(big.lines.is_empty());
        let renamed = find(page, "new.rs").unwrap().unwrap();
        assert_eq!(renamed.previous.as_deref(), Some("old.rs"));
        assert!(find(page, "nope.rs").unwrap().is_none());
        assert!(find("not json", "a").is_err());
    }
}
