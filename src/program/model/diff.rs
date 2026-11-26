//! A file's change as the diff view reads it: GitHub's `patch` of the file taken apart into lines, each
//! with the number it had before and the number it has after. What is told is bounded: a diff past
//! `LINES_MOST` lines or `BYTES_MOST` bytes is not told at all (the page says so and links to GitHub).

use serde::Serialize;

/// The most lines, and the most bytes of the patch, that are told; and the longest line kept.
pub const LINES_MOST: usize = 3000;
pub const BYTES_MOST: usize = 256 * 1024;
const LINE_MOST: usize = 600;

/// One line of a diff.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DiffLine {
    /// `hunk` (the `@@` line), `add`, `del`, `ctx` or `note` (`\ No newline at end of file`).
    pub kind: &'static str,
    /// The line's number before the change, where it had one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old: Option<u64>,
    /// The line's number after the change, where it has one.
    #[serde(rename = "new", skip_serializing_if = "Option::is_none")]
    pub new: Option<u64>,
    pub text: String,
}

/// The numbers a hunk's `@@ -12,7 +14,8 @@` begins at: (old, new).
fn starts(header: &str) -> Option<(u64, u64)> {
    let rest = header.strip_prefix("@@ -")?;
    let (old, rest) = rest.split_once(' ')?;
    let new = rest.strip_prefix('+')?.split(' ').next()?;
    let first = |range: &str| range.split(',').next()?.parse::<u64>().ok();
    Some((first(old)?, first(new)?))
}

fn cut(text: &str) -> String {
    text.chars().take(LINE_MOST).collect()
}

/// The lines of `patch`, or `None` where it is past what is told.
#[must_use]
pub fn parse_patch(patch: &str) -> Option<Vec<DiffLine>> {
    if patch.len() > BYTES_MOST {
        return None;
    }
    let mut lines = Vec::new();
    let (mut old, mut new) = (0u64, 0u64);
    for line in patch.lines() {
        if let Some(header) = line.strip_prefix("@@") {
            if let Some((o, n)) = starts(&format!("@@{header}")) {
                (old, new) = (o, n);
            }
            lines.push(DiffLine {
                kind: "hunk",
                old: None,
                new: None,
                text: cut(line),
            });
        } else if let Some(text) = line.strip_prefix('+') {
            lines.push(DiffLine {
                kind: "add",
                old: None,
                new: Some(new),
                text: cut(text),
            });
            new += 1;
        } else if let Some(text) = line.strip_prefix('-') {
            lines.push(DiffLine {
                kind: "del",
                old: Some(old),
                new: None,
                text: cut(text),
            });
            old += 1;
        } else if line.starts_with('\\') {
            lines.push(DiffLine {
                kind: "note",
                old: None,
                new: None,
                text: cut(line.trim_start_matches('\\').trim()),
            });
        } else {
            lines.push(DiffLine {
                kind: "ctx",
                old: Some(old),
                new: Some(new),
                text: cut(line.strip_prefix(' ').unwrap_or(line)),
            });
            old += 1;
            new += 1;
        }
        if lines.len() > LINES_MOST {
            return None;
        }
    }
    Some(lines)
}

/// One file of a pull request, as the diff view is told it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileDiff {
    pub path: String,
    /// `added`, `modified`, `removed`, `renamed`…
    pub status: String,
    pub additions: u64,
    pub deletions: u64,
    /// The path it had, where it was renamed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous: Option<String>,
    /// GitHub sent no patch (a file it does not diff: too large, binary), or it is past what is told.
    pub too_large: bool,
    pub lines: Vec<DiffLine>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATCH: &str = "@@ -10,4 +10,5 @@ fn limit()\n context\n-old line\n+new line\n+another\n tail\n\\ No newline at end of file";

    #[test]
    fn a_patch_is_lines_with_the_numbers_before_and_after() {
        let lines = parse_patch(PATCH).unwrap();
        let shown: Vec<(&str, Option<u64>, Option<u64>, &str)> = lines
            .iter()
            .map(|line| (line.kind, line.old, line.new, line.text.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                ("hunk", None, None, "@@ -10,4 +10,5 @@ fn limit()"),
                ("ctx", Some(10), Some(10), "context"),
                ("del", Some(11), None, "old line"),
                ("add", None, Some(11), "new line"),
                ("add", None, Some(12), "another"),
                ("ctx", Some(12), Some(13), "tail"),
                ("note", None, None, "No newline at end of file"),
            ]
        );
    }

    #[test]
    fn a_second_hunk_starts_its_numbers_again() {
        let lines = parse_patch("@@ -1,1 +1,1 @@\n-a\n+b\n@@ -40,1 +50,1 @@\n x").unwrap();
        assert_eq!(lines[4].old, Some(40));
        assert_eq!(lines[4].new, Some(50));
    }

    #[test]
    fn a_patch_past_what_is_told_is_not_told() {
        let many: String = (0..LINES_MOST + 5)
            .map(|n| format!("+line {n}\n"))
            .collect();
        assert_eq!(parse_patch(&many), None);
        assert_eq!(parse_patch(&"x".repeat(BYTES_MOST + 1)), None);
    }
}
