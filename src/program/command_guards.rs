//! Guards over the page's table of commands (`src/view/parts/commands.lua`): what the pointer does has a
//! command, and no key of the table is a shifted sign or digit (what a key of that kind types depends on
//! the keyboard, so the table never names one).

use std::path::{Path, PathBuf};

fn view() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/view")
}

fn lua_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            lua_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "lua") {
            out.push(path);
        }
    }
}

/// What a line of the table says: its id and its keys.
struct Entry {
    id: String,
    group: String,
    keys: Vec<String>,
}

fn table() -> Vec<Entry> {
    let text = std::fs::read_to_string(view().join("parts/commands.lua")).unwrap();
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            let rest = line.strip_prefix("{ id = \"")?;
            let (id, rest) = rest.split_once('"')?;
            let group = rest
                .split_once("group = \"")?
                .1
                .split_once('"')?
                .0
                .to_owned();
            let keys = rest.split_once("keys = {")?.1.split_once('}')?.0;
            Some(Entry {
                id: id.to_owned(),
                group,
                keys: keys
                    .split(',')
                    .map(|key| key.trim().trim_matches('"').to_owned())
                    .filter(|key| !key.is_empty())
                    .collect(),
            })
        })
        .collect()
}

#[test]
fn the_table_is_read() {
    let table = table();
    assert!(table.len() > 30, "{}", table.len());
    let down = table.iter().find(|entry| entry.id == "down").unwrap();
    assert_eq!(down.keys, ["down", "j"]);
    let checkout = table
        .iter()
        .find(|entry| entry.id == "copy_checkout")
        .unwrap();
    assert!(checkout.keys.is_empty());
}

/// The keys that are no letter and are named by words: a shifted one is what the keyboard says it is.
const NAMED: &[&str] = &[
    "enter",
    "space",
    "up",
    "down",
    "left",
    "right",
    "home",
    "end",
    "tab",
    "escape",
    "page_up",
    "page_down",
];

#[test]
fn no_key_of_the_table_is_a_shifted_sign_or_digit() {
    for entry in table() {
        for key in &entry.keys {
            let parts: Vec<&str> = key.split('+').collect();
            let (last, mods) = parts.split_last().unwrap();
            if !mods.contains(&"shift") {
                continue;
            }
            let letter = last.len() == 1 && last.chars().all(|c| c.is_ascii_alphabetic());
            assert!(
                letter || NAMED.contains(last),
                "{} has {key}: shift with `{last}` types what the keyboard says (name a letter or a named key)",
                entry.id
            );
        }
    }
}

/// What the pointer does in a button of the page, and the command that does the same from the keyboard
/// and the palette: the id of the button (a dynamic one by what it begins with) and the command.
const BUTTONS: &[(&str, &str)] = &[
    ("comment-send", "comment_send"),
    ("close-slot", "close_item"),
    ("panel-merge", "merge"),
    ("panel-ready", "ready"),
    ("assign-me", "assign"),
    ("mark-all", "mark_all"),
    ("sub-issue", "sub_issue"),
    ("new-issue", "new_issue"),
    ("new-cancel", "back"),
    ("new-create", "create_issue"),
    ("new-repo", "new_repo"),
    ("new-template", "new_template"),
    ("diff-back", "back"),
    ("diff-previous", "diff_previous"),
    ("diff-next", "diff_next"),
    ("diff-github", "link"),
    ("diff-retry", "refresh"),
    ("diff-viewed", "diff_viewed"),
    ("talk-delete", "talk_delete"),
    ("talk-reply", "talk_send"),
    ("talk-resolve", "talk_resolve"),
    ("talk-show", "talk_reply"),
    ("talk-send", "talk_send"),
    ("talk-cancel", "talk_cancel"),
    ("lists", "lists"),
    ("more", "lists"),
    ("filter-clear", "back"),
    ("help-close", "back"),
    ("panel-work", "work"),
    ("panel-review", "review"),
    ("panel-github", "link"),
    ("panel-close", "back"),
    ("panel-agent", "go_to_agent"),
    ("panel-retry", "refresh"),
    ("check-github", "log_link"),
    ("review-cancel", "back"),
    ("review-send", "review_send"),
    ("review-discard", "review_discard"),
    ("retry", "refresh"),
    ("open-cli", "open_cli"),
    ("again", "refresh"),
    ("sign-in", "sign_in"),
    ("copy-login", "copy_login"),
    ("work-cancel", "back"),
    ("work-start", "work_start"),
    // The lines and marks the pointer presses, which are not buttons by `kit.button`.
    ("row:", "open"),
    ("arrow:", "fold"),
    ("tab:", "list_mine"),
    ("check:", "check_lines"),
    ("file:", "diff_open"),
    ("column:", "diff_open"),
    ("thread:", "talk_next"),
    ("linked:", "linked"),
    ("panel-unresolved", "conversation"),
    ("agent:", "go_to_agent"),
];

#[test]
fn every_button_of_the_page_has_a_command_of_the_table() {
    let ids: Vec<String> = table().into_iter().map(|entry| entry.id).collect();
    for (button, command) in BUTTONS {
        assert!(
            ids.iter().any(|id| id == command),
            "{button} is said to do {command}, which the table has not"
        );
    }
    let mut files = Vec::new();
    lua_files(&view(), &mut files);
    let mut found = 0;
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for pattern in ["kit.button(\"", "u:icon_button(\""] {
            for (at, _) in text.match_indices(pattern) {
                let id = text[at + pattern.len()..].split('"').next().unwrap();
                let id = id.trim_end_matches(':');
                found += 1;
                assert!(
                    BUTTONS
                        .iter()
                        .any(|(button, _)| button.trim_end_matches(':') == id),
                    "{}: the button {id} has no command: add one to commands.lua and name it in BUTTONS",
                    file.display()
                );
            }
        }
    }
    assert!(found > 20, "{found}");
}

#[test]
fn every_group_of_the_table_is_in_the_order_of_the_card_of_keys() {
    let help = std::fs::read_to_string(view().join("parts/help.lua")).unwrap();
    let order = help
        .split_once("local ORDER = {")
        .unwrap()
        .1
        .split_once('}')
        .unwrap()
        .0;
    for entry in table() {
        assert!(
            order.contains(&format!("\"{}\"", entry.group)),
            "the group {} of {} is not in ORDER of help.lua: the card would leave it out",
            entry.group,
            entry.id
        );
    }
}

/// The lines and choices of the page that are pressed with the pointer without being buttons by
/// `kit.button` (`kit.buttons[id] = true`): how many each file has, and what does the same from the
/// keyboard. The choices of a form (the verdict of a review, the agent, the folder, the pane, the menu of
/// the tasks) are reached with Tab, the arrows and Enter, which the card says (`←` `→` choose in a form).
const PRESSABLES: &[(&str, usize, &str)] = &[
    ("parts/row.lua", 1, "the arrow of a group: fold and unfold"),
    ("parts/head.lua", 1, "a tab: the lists' keys"),
    (
        "parts/pull.lua",
        4,
        "a check (E), the unresolved conversations (Shift+C), a file (D), a conversation (Enter, after Shift+C)",
    ),
    (
        "parts/diff.lua",
        2,
        "a file of the column: Previous file and Next file (P, N); the view, Unified or Split (S)",
    ),
    (
        "parts/talk.lua",
        1,
        "the box of an answer: Enter in the conversation (Shift+C) takes the keyboard into it",
    ),
    (
        "parts/issue.lua",
        1,
        "a sub-issue or a pull request of an issue (the menu of them)",
    ),
    ("parts/review.lua", 1, "the verdict, a choice of the form"),
    (
        "parts/work.lua",
        2,
        "the choices of the form and the menu of the tasks",
    ),
    (
        "parts/new.lua",
        1,
        "whether the issue is the person's, a choice of the form",
    ),
];

#[test]
fn the_lines_the_pointer_presses_are_all_accounted_for() {
    let mut files = Vec::new();
    lua_files(&view(), &mut files);
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        let count = text
            .lines()
            .filter(|line| line.contains("kit.buttons[") && line.contains("] = true"))
            .count();
        let known = PRESSABLES
            .iter()
            .find(|(name, _, _)| file.ends_with(name))
            .map_or(0, |(_, count, _)| *count);
        assert_eq!(
            count,
            known,
            "{}: {count} lines are pressed with the pointer and {known} are accounted for in PRESSABLES: give the new one a command and name it",
            file.display()
        );
    }
}
