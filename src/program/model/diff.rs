//! A file's change as the diff view reads it: GitHub's `patch` of the file taken apart into lines, each
//! with the number it had before and the number it has after. What is told is bounded: a diff past
//! `LINES_MOST` lines or `BYTES_MOST` bytes is not told at all (the page says so and links to GitHub).

use std::collections::HashMap;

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

/// A row of the diff in two columns: the line at the left (before the change) and the one at the right
/// (after it), each the place of a line of `lines` counted from 1, or 0 where that side has none and the
/// row is a gap there.
pub type Pair = [usize; 2];

/// The most a run of lines taken away times a run of lines added may be for their lines to be matched by
/// how alike they are (a bigger change is paired one to one, from its top).
const MATCH_AREA: usize = 4096;
/// A line longer than this many bytes is not compared with the others for likeness.
const MATCH_LINE: usize = 2000;
/// How alike two lines must be to be taken as one line that was changed.
const ALIKE: f32 = 0.5;

/// The words of a line, counted: a run of letters, digits and underscores is one, any other mark
/// that is not a space is one, and a space is none.
fn bag(line: &str) -> (HashMap<&str, u32>, u32) {
    let mut words: HashMap<&str, u32> = HashMap::new();
    let mut total = 0;
    let mut start: Option<usize> = None;
    let word = |ch: char| ch.is_alphanumeric() || ch == '_';
    for (at, ch) in line.char_indices() {
        if word(ch) {
            start.get_or_insert(at);
            continue;
        }
        if let Some(from) = start.take() {
            *words.entry(&line[from..at]).or_default() += 1;
            total += 1;
        }
        if !ch.is_whitespace() {
            *words.entry(&line[at..at + ch.len_utf8()]).or_default() += 1;
            total += 1;
        }
    }
    if let Some(from) = start {
        *words.entry(&line[from..]).or_default() += 1;
        total += 1;
    }
    (words, total)
}

/// How much of two lines is the same, from 0 to 1: twice what they share over what each has.
#[allow(clippy::cast_precision_loss)]
fn alike(a: &(HashMap<&str, u32>, u32), b: &(HashMap<&str, u32>, u32)) -> f32 {
    if a.1 == 0 && b.1 == 0 {
        return 1.0;
    }
    if a.1 == 0 || b.1 == 0 {
        return 0.0;
    }
    let (small, large) = if a.0.len() <= b.0.len() {
        (&a.0, &b.0)
    } else {
        (&b.0, &a.0)
    };
    let common: u32 = small
        .iter()
        .map(|(word, count)| (*count).min(large.get(word).copied().unwrap_or(0)))
        .sum();
    2.0 * common as f32 / (a.1 + b.1) as f32
}

/// Which lines taken away and which added are one line that was changed: the pairs `(i, j)` in order
/// (neither a line of the old before one that came after it, nor a line of the new) with the most
/// likeness in all, a line only when it is alike enough. Lines the same to the last byte are alike most.
fn matches(old: &[&str], new: &[&str]) -> Vec<(usize, usize)> {
    let (n, m) = (old.len(), new.len());
    if n * m > MATCH_AREA {
        return Vec::new();
    }
    let bags_old: Vec<_> = old.iter().map(|line| bag(line)).collect();
    let bags_new: Vec<_> = new.iter().map(|line| bag(line)).collect();
    let mut likeness = vec![0.0_f32; n * m];
    for i in 0..n {
        for j in 0..m {
            likeness[i * m + j] = if old[i] == new[j] {
                1.0
            } else if old[i].len() > MATCH_LINE || new[j].len() > MATCH_LINE {
                0.0
            } else {
                let share = alike(&bags_old[i], &bags_new[j]);
                if share >= ALIKE { share } else { 0.0 }
            };
        }
    }
    // The most likeness lines 0..i of the old and 0..j of the new can be matched with.
    let row = m + 1;
    let mut best = vec![0.0_f32; (n + 1) * row];
    for i in 1..=n {
        for j in 1..=m {
            let mut here = best[(i - 1) * row + j].max(best[i * row + j - 1]);
            let like = likeness[(i - 1) * m + j - 1];
            if like > 0.0 {
                here = here.max(best[(i - 1) * row + j - 1] + like);
            }
            best[i * row + j] = here;
        }
    }
    let mut out = Vec::new();
    let (mut i, mut j) = (n, m);
    while i > 0 && j > 0 {
        let like = likeness[(i - 1) * m + j - 1];
        if like > 0.0
            && (best[i * row + j] - (best[(i - 1) * row + j - 1] + like)).abs() < f32::EPSILON
        {
            out.push((i - 1, j - 1));
            i -= 1;
            j -= 1;
        } else if (best[i * row + j] - best[(i - 1) * row + j]).abs() < f32::EPSILON {
            i -= 1;
        } else {
            j -= 1;
        }
    }
    out.reverse();
    out
}

/// Rows for a run of lines taken away (`old`) and a run added (`new`), each the place of the line in
/// `lines` counted from 1: the lines alike side by side, and between them the others one to one from the top,
/// the side that has fewer lines left with gaps.
fn change_rows(old: &[usize], new: &[usize], texts: &[&str], rows: &mut Vec<Pair>) {
    let old_texts: Vec<&str> = old.iter().map(|at| texts[at - 1]).collect();
    let new_texts: Vec<&str> = new.iter().map(|at| texts[at - 1]).collect();
    let matched = if old.len() == 1 && new.len() == 1 {
        // One line that became one: it was changed, whatever is left of it.
        vec![(0, 0)]
    } else {
        matches(&old_texts, &new_texts)
    };
    let between = |from: (usize, usize), to: (usize, usize), rows: &mut Vec<Pair>| {
        let (taken, added) = (to.0 - from.0, to.1 - from.1);
        for k in 0..taken.max(added) {
            rows.push([
                if k < taken { old[from.0 + k] } else { 0 },
                if k < added { new[from.1 + k] } else { 0 },
            ]);
        }
    };
    let (mut o, mut n) = (0, 0);
    for (a, b) in matched {
        between((o, n), (a, b), rows);
        rows.push([old[a], new[b]]);
        (o, n) = (a + 1, b + 1);
    }
    between((o, n), (old.len(), new.len()), rows);
}

/// The lines in two columns, a row each: a line that did not change, and a hunk's head, stands on both
/// sides of one row; lines taken away at the left and lines added at the right are in rows of their
/// own, those that are alike side by side (a changed line is one row), the side with fewer lines in a
/// run left with gaps. Each side keeps the order of its lines. A note (`\ No newline at end of file`) is on
/// the side of the line it follows (both, after a line that did not change) and does not cut a run.
#[must_use]
pub fn pair_lines(lines: &[DiffLine]) -> Vec<Pair> {
    let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
    let mut rows = Vec::with_capacity(lines.len());
    let (mut old, mut new): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
    let (mut old_notes, mut new_notes): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
    let mut last = "hunk";
    let flush = |old: &mut Vec<usize>,
                 new: &mut Vec<usize>,
                 old_notes: &mut Vec<usize>,
                 new_notes: &mut Vec<usize>,
                 rows: &mut Vec<Pair>| {
        if !old.is_empty() || !new.is_empty() {
            change_rows(old, new, &texts, rows);
        }
        for k in 0..old_notes.len().max(new_notes.len()) {
            rows.push([
                old_notes.get(k).copied().unwrap_or(0),
                new_notes.get(k).copied().unwrap_or(0),
            ]);
        }
        old.clear();
        new.clear();
        old_notes.clear();
        new_notes.clear();
    };
    for (at, line) in lines.iter().enumerate() {
        let place = at + 1;
        match (line.kind, last) {
            ("del", _) => old.push(place),
            ("add", _) => new.push(place),
            ("note", "del") => old_notes.push(place),
            ("note", "add") => new_notes.push(place),
            _ => {
                flush(
                    &mut old,
                    &mut new,
                    &mut old_notes,
                    &mut new_notes,
                    &mut rows,
                );
                rows.push([place, place]);
            }
        }
        if line.kind != "note" {
            last = line.kind;
        }
    }
    flush(
        &mut old,
        &mut new,
        &mut old_notes,
        &mut new_notes,
        &mut rows,
    );
    rows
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
    /// The lines in two columns, a row each (`pair_lines`).
    pub pairs: Vec<Pair>,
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
    fn line(kind: &'static str, text: &str) -> DiffLine {
        DiffLine {
            kind,
            old: None,
            new: None,
            text: text.to_owned(),
        }
    }

    #[test]
    fn a_line_that_did_not_change_stands_on_both_sides_of_a_row() {
        let lines = [line("hunk", "@@ -1,1 +1,1 @@"), line("ctx", "same")];
        assert_eq!(pair_lines(&lines), [[1, 1], [2, 2]]);
    }

    #[test]
    fn one_line_that_became_one_is_a_row_whatever_is_left_of_it() {
        let lines = [
            line("ctx", "a"),
            line("del", "old words"),
            line("add", "other"),
            line("ctx", "b"),
        ];
        assert_eq!(pair_lines(&lines), [[1, 1], [2, 3], [4, 4]]);
    }

    #[test]
    fn lines_that_are_alike_stand_side_by_side_and_the_others_in_the_gaps_between() {
        // The line taken away that says `used` and the line added that says `used` are one line that was
        // changed, and so are the two lines that say `wait` and `more`: the line added before them
        // has no line taken away to stand by.
        let lines = [
            line("del", "let used = self.store.count(key);"),
            line("del", "let wait = 1;"),
            line("add", "let first = 0;"),
            line("add", "let used = self.store.hit(key, self.window);"),
            line("add", "let more = 5;"),
        ];
        assert_eq!(pair_lines(&lines), [[0, 3], [1, 4], [2, 5]]);
    }

    #[test]
    fn a_run_with_lines_on_one_side_only_leaves_gaps_on_the_other() {
        let only_new = [line("ctx", "a"), line("add", "b"), line("add", "c")];
        assert_eq!(pair_lines(&only_new), [[1, 1], [0, 2], [0, 3]]);
        let only_old = [line("del", "b"), line("del", "c"), line("ctx", "d")];
        assert_eq!(pair_lines(&only_old), [[1, 0], [2, 0], [3, 3]]);
    }

    #[test]
    fn lines_unlike_are_paired_one_to_one_from_the_top_and_the_shorter_side_has_the_gaps() {
        let lines = [
            line("del", "alpha"),
            line("del", "beta"),
            line("del", "gamma"),
            line("add", "one two"),
            line("add", "three four"),
        ];
        assert_eq!(pair_lines(&lines), [[1, 4], [2, 5], [3, 0]]);
    }

    #[test]
    fn each_side_keeps_the_order_of_its_lines_and_every_line_is_in_one_row() {
        let lines = [
            line("hunk", "@@"),
            line("del", "a b c"),
            line("del", "x"),
            line("del", "d e f"),
            line("add", "d e f g"),
            line("add", "new"),
            line("add", "a b c d"),
            line("ctx", "end"),
        ];
        let rows = pair_lines(&lines);
        let left: Vec<usize> = rows.iter().map(|row| row[0]).filter(|at| *at > 0).collect();
        let right: Vec<usize> = rows.iter().map(|row| row[1]).filter(|at| *at > 0).collect();
        assert!(left.windows(2).all(|pair| pair[0] < pair[1]), "{rows:?}");
        assert!(right.windows(2).all(|pair| pair[0] < pair[1]), "{rows:?}");
        let mut all: Vec<usize> = rows
            .iter()
            .flat_map(|row| row.iter().copied())
            .filter(|at| *at > 0)
            .collect();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), lines.len(), "{rows:?}");
    }

    #[test]
    fn a_change_too_big_to_compare_is_paired_from_the_top() {
        let big = 70;
        let mut lines: Vec<DiffLine> = (0..big).map(|n| line("del", &format!("old {n}"))).collect();
        lines.extend((0..big).map(|n| line("add", &format!("new {n}"))));
        let rows = pair_lines(&lines);
        assert_eq!(rows.len(), big);
        assert_eq!(rows[0], [1, big + 1]);
        assert_eq!(rows[big - 1], [big, 2 * big]);
    }
    #[test]
    fn a_note_is_on_the_side_of_its_line_and_does_not_cut_the_run() {
        let lines = [
            line("del", "last"),
            line("note", "No newline at end of file"),
            line("add", "last"),
        ];
        assert_eq!(pair_lines(&lines), [[1, 3], [2, 0]]);
        let lines = [
            line("ctx", "a"),
            line("add", "b"),
            line("note", "No newline at end of file"),
        ];
        assert_eq!(pair_lines(&lines), [[1, 1], [0, 2], [0, 3]]);
        let lines = [line("ctx", "a"), line("note", "No newline at end of file")];
        assert_eq!(pair_lines(&lines), [[1, 1], [2, 2]]);
    }
}
