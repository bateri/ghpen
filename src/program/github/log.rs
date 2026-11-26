//! What a failed job's log shows the person: the lines around the first error, not the whole log. A
//! job's log is plain text that ends in the steps that clean up, so its tail says nothing: the error is
//! in the middle (`--- FAIL`, `error:`, `panicked`).

/// How many lines before the first error the excerpt begins, and how many it has at the most.
const BEFORE: usize = 8;
const LINES_MOST: usize = 40;
/// The longest line kept, in characters.
const LINE_MOST: usize = 240;
/// The most of a log that is read, bytes: the rest is not looked at.
pub const READ_MOST: usize = 8 * 1024 * 1024;

/// What is told of a log: the lines, and whether there are more before and after them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Excerpt {
    pub lines: Vec<String>,
    pub more: bool,
}

/// A line with the marks of the runner taken off: the time stamp, the colours (ANSI) and the control
/// characters.
fn clean(line: &str) -> String {
    let line = line.strip_suffix('\r').unwrap_or(line);
    // `2026-11-09T10:00:00.1234567Z `
    let rest = match line.split_once(' ') {
        Some((stamp, rest))
            if stamp.len() >= 20 && stamp.ends_with('Z') && stamp.as_bytes()[4] == b'-' =>
        {
            rest
        }
        _ => line,
    };
    let mut out = String::with_capacity(rest.len());
    let mut chars = rest.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            // An ANSI sequence: `ESC [ … letter`.
            if chars.peek() == Some(&'[') {
                chars.next();
                for next in chars.by_ref() {
                    if next.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else if c == '\t' {
            out.push_str("    ");
        } else if !c.is_control() {
            out.push(c);
        }
    }
    out
}

/// How surely the line says something went wrong: 2 for what a test runner or compiler says, 1 for a
/// word that may be of something else, 0 for neither.
fn failing(line: &str) -> u8 {
    // (The runner's own `##[group]` and `##[endgroup]` are not it; its `##[error]` is.)
    if line.starts_with("##[") && !line.starts_with("##[error]") {
        return 0;
    }
    let strong = [
        "--- FAIL", "panicked", "Error:", "error:", "error[", "\u{2715}", "FAILED",
    ];
    if strong.iter().any(|mark| line.contains(mark)) {
        2
    } else {
        u8::from(line.contains("failed"))
    }
}

/// The excerpt of `log`: the part of the failing step from `BEFORE` lines before the first line that says
/// something went wrong (not before the step's own beginning), at most `LINES_MOST` lines, and not past
/// the runner's `##[error]` or the end of the step: what comes after is the steps that clean up. A log with
/// no such line shows its last lines.
#[must_use]
pub fn excerpt(log: &str) -> Excerpt {
    let cleaned: Vec<String> = log.lines().map(clean).collect();
    // (The first line that surely says it; failing that, the first that may.)
    let first = cleaned
        .iter()
        .position(|line| failing(line) == 2)
        .or_else(|| cleaned.iter().position(|line| failing(line) == 1));
    let (start, end) = match first {
        Some(at) => {
            let step = cleaned[..at]
                .iter()
                .rposition(|line| line.starts_with("##[group]"))
                .map_or(0, |group| group + 1);
            let start = at.saturating_sub(BEFORE).max(step);
            let over = cleaned[at..]
                .iter()
                .position(|line| line.starts_with("##[error]") || line.starts_with("##[endgroup]"))
                .map(|found| {
                    // (The runner's own words of the error are the last line shown.)
                    at + found + usize::from(cleaned[at + found].starts_with("##[error]"))
                });
            (start, over.unwrap_or(cleaned.len()).min(start + LINES_MOST))
        }
        None => {
            let start = cleaned.len().saturating_sub(LINES_MOST);
            (start, cleaned.len())
        }
    };
    let lines: Vec<String> = cleaned[start..end]
        .iter()
        .filter(|line| !line.starts_with("##[group]") && !line.starts_with("##[endgroup]"))
        .map(|line| line.strip_prefix("##[error]").unwrap_or(line))
        .map(|line| line.chars().take(LINE_MOST).collect())
        .collect();
    Excerpt {
        lines,
        more: start > 0 || end < cleaned.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A log as the runner writes it: stamped lines, the groups of its steps, an error in the middle and
    /// the steps that clean up at the end.
    fn log() -> String {
        let mut text = String::new();
        let mut line = |words: &str| {
            text.push_str("2026-11-09T10:00:01.1234567Z ");
            text.push_str(words);
            text.push('\n');
        };
        line("##[group]Run actions/checkout@v4");
        for index in 0..20 {
            line(&format!("setup step {index}"));
        }
        line("##[endgroup]");
        line("##[group]Run cargo test");
        line("   Compiling api v0.1.0");
        line("    Finished `test` profile in 41.20s");
        line("     Running unittests src/lib.rs");
        line("running 14 tests");
        line(
            "\u{1b}[31mthread 'limits::retry_after' panicked at src/api/limits.rs:118:9:\u{1b}[0m",
        );
        line("assertion `left == right` failed");
        line("  left: Some(60)");
        line(" right: Some(59)");
        line("test result: FAILED. 13 passed; 1 failed");
        line("##[error]Process completed with exit code 101.");
        line("##[endgroup]");
        for index in 0..30 {
            line(&format!("Post job cleanup {index}"));
        }
        text
    }

    #[test]
    fn the_excerpt_begins_before_the_first_error_and_leaves_out_the_cleanup() {
        let said = excerpt(&log());
        assert!(said.more);
        assert!(said.lines.len() <= LINES_MOST);
        let text = said.lines.join("\n");
        assert!(
            text.contains("panicked at src/api/limits.rs:118:9:"),
            "{text}"
        );
        assert!(text.contains("left: Some(60)"), "{text}");
        assert!(text.contains("Finished `test` profile"), "{text}");
        assert!(!text.contains("Post job cleanup"), "{text}");
        assert!(
            text.contains("Process completed with exit code 101."),
            "{text}"
        );
        // No stamp, no colour, no group marker.
        assert!(!text.contains("2026-11-09T"), "{text}");
        assert!(!text.contains('\u{1b}'), "{text}");
        assert!(!text.contains("##[group]"), "{text}");
        // Eight lines before the first line that says something went wrong, not the whole setup.
        assert!(!text.contains("setup step 3"), "{text}");
    }

    #[test]
    fn a_log_with_no_error_shows_its_last_lines() {
        let plain: String = (0..100).map(|n| format!("line {n}\n")).collect();
        let said = excerpt(&plain);
        assert_eq!(said.lines.len(), LINES_MOST);
        assert_eq!(said.lines.last().unwrap(), "line 99");
        assert!(said.more);
    }

    #[test]
    fn a_short_log_is_whole_and_a_long_line_is_cut() {
        let said = excerpt("one\ntwo\n");
        assert_eq!(said.lines, ["one", "two"]);
        assert!(!said.more);
        let long = "x".repeat(1000);
        assert_eq!(excerpt(&long).lines[0].chars().count(), LINE_MOST);
    }
}
