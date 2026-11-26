//! The pictures of docs/, made from the page as it is: the page and the program's handlers in one
//! process (as `page_tests` runs them), over the fixtures of test/stand-in/, laid out and drawn in
//! the fonts of this machine (macOS: SF Mono for the terminal's face, as bateri's default is; SF for
//! the system's) by pencere's host with no screen. Not a terminal's drawing, no shaping and
//! no shadows, but the same boxes, words and colours where the kit puts them. Nothing in them is from
//! the machine they are made on: the pull requests are made up, and GitHub is not asked.
//!
//! They draw in the fonts of the machine they are made on, so they are not part of the gate: `make
//! shots` makes them.

use std::path::{Path, PathBuf};

use pencere_drive::headless::Error;
use pencere_drive::shot::{Fonts, Palette};

use crate::page_tests::{
    Canned, MID, Mode, PANE, Page, Panes, open, session_over, session_watching,
};

/// A page as large as a terminal pane on a laptop.
const BIG: (f32, f32) = (1280.0, 800.0);

/// The fonts of this machine: the pictures' own layer (`Fonts::installed`), which draws as the live
/// terminal does: SF Mono and SF on a Mac (as bateri's), and for a character they lack the first face
/// of the machine that has it. Where the machine has none, the faces the program carries.
fn fonts() -> Fonts {
    Fonts::installed()
}

fn docs(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("docs")
        .join(name)
}

fn save(page: &Page, fonts: &Fonts, palette: Palette, name: &str) {
    let png = page.shot_in(fonts, palette).expect("a picture");
    std::fs::write(docs(name), png).expect("the picture written");
}

/// The page over the lists of the fixtures, at `size`.
fn lists(size: (f32, f32), fonts: &Fonts) -> Result<Page, Error> {
    let gh = Canned::new(Mode::Fine);
    let session = session_over(&gh, true, &Panes::new());
    let mut page = open(&session, size, Some(fonts), "Needs you")?;
    page.advance(0.3)?;
    Ok(page)
}

/// The page where `gh` stands as `mode` says, at `size`, until it says `ready`.
fn without(mode: Mode, size: (f32, f32), fonts: &Fonts, ready: &str) -> Result<Page, Error> {
    let gh = Canned::new(mode);
    let session = session_over(&gh, true, &Panes::new());
    let mut page = open(&session, size, Some(fonts), ready)?;
    page.advance(0.4)?;
    Ok(page)
}

/// Opens what is at the cursor in the panel and waits for what GitHub told of it.
fn opened(page: &mut Page, ready: &str) -> Result<(), Error> {
    page.press("enter")?;
    page.wait_for(crate::page_tests::WITHIN, |page| page.says(ready))?;
    page.advance(0.4)
}

#[test]
#[ignore = "shots: draws the page in the fonts of this machine into docs/; make shots"]
fn the_pictures_of_the_docs() -> Result<(), Error> {
    let fonts = fonts();

    // My pull requests, in the colours of a dark and of a light terminal, in the band where the head
    // has the button of lists, and in an 80 by 24 pane.
    let page = lists(BIG, &fonts)?;
    save(&page, &fonts, Palette::Dark, "prs-list.png");
    save(&page, &fonts, Palette::Light, "light-prs-list.png");
    let page = lists(MID, &fonts)?;
    save(&page, &fonts, Palette::Dark, "mid-prs.png");
    let page = lists(PANE, &fonts)?;
    save(&page, &fonts, Palette::Dark, "narrow-prs.png");
    let page = lists((1400.0, 800.0), &fonts)?;
    save(&page, &fonts, Palette::Dark, "tabs-prs.png");

    // A pull request beside the list, its failed check unfolded to the lines of its log; the same in the
    // colours of a light terminal; in the band where the head has the button of lists; and in a pane too
    // narrow for both, where it has the pane.
    let mut page = lists(BIG, &fonts)?;
    opened(&mut page, "Blocked: 1 check failing")?;
    page.click("check:1")?;
    page.wait_for(crate::page_tests::WITHIN, |page| {
        page.says("left: Some(60)")
    })?;
    page.advance(0.4)?;
    save(&page, &fonts, Palette::Dark, "pull-panel.png");
    save(&page, &fonts, Palette::Light, "light-pull-panel.png");
    // Shift+C goes to the conversations on the code that are not resolved.
    page.click("check:1")?;
    page.press("shift+c")?;
    page.advance(0.8)?;
    save(&page, &fonts, Palette::Dark, "conversation.png");
    let mut page = lists(MID, &fonts)?;
    opened(&mut page, "Blocked: 1 check failing")?;
    save(&page, &fonts, Palette::Dark, "mid-pr.png");
    let mut page = lists(PANE, &fonts)?;
    opened(&mut page, "Blocked: 1 check failing")?;
    save(&page, &fonts, Palette::Dark, "narrow-pr.png");

    // The diff of a file, in a dark and a light terminal; and a file GitHub does not diff (the last of the
    // pull request that conflicts).
    let mut page = lists(BIG, &fonts)?;
    opened(&mut page, "Blocked: 1 check failing")?;
    page.click("file:1")?;
    page.wait_for(crate::page_tests::WITHIN, |page| {
        page.editor_text("diff")
            .is_some_and(|text| text.contains("pub struct Limiter"))
    })?;
    page.advance(0.6)?;
    save(&page, &fonts, Palette::Dark, "diff.png");
    save(&page, &fonts, Palette::Light, "light-diff.png");
    // A conversation under its line: Shift+C goes to it (the first is the resolved one, a line on its own).
    page.press("shift+c")?;
    page.press("shift+c")?;
    page.advance(0.8)?;
    save(&page, &fonts, Palette::Dark, "diff-thread.png");
    save(&page, &fonts, Palette::Light, "light-diff-thread.png");
    // An answer being written: its box is a field of lines, and Reply wakes.
    page.press("enter")?;
    page.wait_for(crate::page_tests::WITHIN, |page| {
        page.focus()
            == pencere_drive::headless::Focus::Field(pencere_view::Id::named(
                "talk:reply:PRRT_231_a/field",
            ))
    })?;
    page.type_text("Yes: it is read from the plan.")?;
    page.advance(0.6)?;
    save(&page, &fonts, Palette::Dark, "diff-reply.png");
    // A comment on lines: the first and the last, with the field under the last.
    let mut page = lists(BIG, &fonts)?;
    opened(&mut page, "Blocked: 1 check failing")?;
    page.click("file:1")?;
    page.wait_for(crate::page_tests::WITHIN, |page| {
        page.editor_text("diff")
            .is_some_and(|text| text.contains("pub struct Limiter"))
    })?;
    page.advance(0.6)?;
    let text = page.editor_text("diff").expect("the document");
    let first = text.find("let used = ").expect("a line added");
    let last = text.find("let wait = ").expect("a line added later") + 3;
    page.select("diff", first, last)?;
    page.advance(0.2)?;
    page.press("enter")?;
    page.wait_for(crate::page_tests::WITHIN, |page| {
        page.says("Comment on lines 39 to 41")
    })?;
    page.type_text("These two lines want a name, and the wait is in the plan.")?;
    page.advance(0.6)?;
    save(&page, &fonts, Palette::Dark, "diff-comment.png");
    // Two sides: what was before the change at the left, what is after it at the right, the gaps hatched, and a
    // conversation with an empty box as tall at the other side.
    let mut page = lists(BIG, &fonts)?;
    opened(&mut page, "Blocked: 1 check failing")?;
    page.click("file:1")?;
    page.wait_for(crate::page_tests::WITHIN, |page| {
        page.editor_text("diff")
            .is_some_and(|text| text.contains("pub struct Limiter"))
    })?;
    page.press("s")?;
    page.wait_for(crate::page_tests::WITHIN, |page| {
        page.editor_text("diff-left").is_some() && page.editor_text("diff-right").is_some()
    })?;
    page.advance(0.8)?;
    page.press("shift+c")?;
    page.press("shift+c")?;
    page.advance(1.0)?;
    save(&page, &fonts, Palette::Dark, "diff-split.png");
    save(&page, &fonts, Palette::Light, "light-diff-split.png");
    // A file that is new has one column of numbers; a pane that is narrow has no column of files.
    let mut page = lists(BIG, &fonts)?;
    opened(&mut page, "Blocked: 1 check failing")?;
    page.click("file:3")?;
    page.wait_for(crate::page_tests::WITHIN, |page| page.says("New file"))?;
    page.advance(0.6)?;
    save(&page, &fonts, Palette::Dark, "diff-new-file.png");
    let mut page = lists(PANE, &fonts)?;
    opened(&mut page, "Blocked: 1 check failing")?;
    page.press("d")?;
    page.wait_for(crate::page_tests::WITHIN, |page| {
        page.editor_text("diff")
            .is_some_and(|text| text.contains("pub struct Limiter"))
    })?;
    page.advance(0.6)?;
    save(&page, &fonts, Palette::Dark, "narrow-diff.png");
    let mut page = lists(BIG, &fonts)?;
    page.press("j")?;
    opened(&mut page, "This branch has conflicts")?;
    page.click("file:3")?;
    page.wait_for(crate::page_tests::WITHIN, |page| {
        page.says("This diff is too large to show here")
    })?;
    page.advance(0.4)?;
    save(&page, &fonts, Palette::Dark, "diff-large.png");

    // One of the person's own that is ready to merge: the conversation, and no check to look at.
    let mut page = lists(BIG, &fonts)?;
    for _ in 0..4 {
        page.press("j")?;
    }
    opened(&mut page, "No unresolved conversations")?;
    page.advance(0.4)?;
    save(&page, &fonts, Palette::Dark, "own-panel.png");

    // A review asked of the person.
    let mut page = lists(BIG, &fonts)?;
    page.press("2")?;
    page.wait_for(crate::page_tests::WITHIN, |page| {
        page.says("Stream the audit log export")
    })?;
    opened(&mut page, "Waiting: review required")?;
    page.advance(0.4)?;
    save(&page, &fonts, Palette::Dark, "reviews-panel.png");

    // An issue, and the card of lists with the folder's repository.
    let mut page = lists(BIG, &fonts)?;
    page.press("4")?;
    page.wait_for(crate::page_tests::WITHIN, |page| page.says("#224"))?;
    opened(&mut page, "Count 304s in the usage numbers")?;
    page.advance(0.4)?;
    save(&page, &fonts, Palette::Dark, "issue-panel.png");
    // The card of the reasons to close it, by its button.
    page.press("x")?;
    page.wait_for(crate::page_tests::WITHIN, |page| {
        page.says("Close as not planned")
    })?;
    page.advance(0.4)?;
    save(&page, &fonts, Palette::Dark, "issue-close.png");
    page.press("escape")?;
    page.advance(0.3)?;
    page.press("escape")?;
    page.press("g")?;
    page.wait_for(crate::page_tests::WITHIN, |page| {
        page.says("Pull requests in acme/api")
    })?;
    page.advance(0.4)?;
    save(&page, &fonts, Palette::Dark, "more-card.png");
    // The card of keys: each key once, the diff and the inbox among them.
    page.press("escape")?;
    page.press("?")?;
    page.wait_for(crate::page_tests::WITHIN, |page| page.says("Mark as read"))?;
    page.advance(0.4)?;
    save(&page, &fonts, Palette::Dark, "keys.png");

    // What is finished from the panel: a pull request that is ready with the dialog of the ways to merge
    // it, and a draft with Ready for review (the issue's Close place and Assign are in issue-panel.png).
    let mut page = lists(BIG, &fonts)?;
    crate::page_tests::go_to(&mut page, "#227");
    opened(&mut page, "No unresolved conversations")?;
    page.press("m")?;
    page.wait_for(crate::page_tests::WITHIN, |page| {
        page.says("Merge #227 into main?")
    })?;
    page.advance(0.4)?;
    save(&page, &fonts, Palette::Dark, "merge-dialog.png");
    let mut page = lists(BIG, &fonts)?;
    crate::page_tests::go_to(&mut page, "#233");
    opened(&mut page, "acme/api #233")?;
    save(&page, &fonts, Palette::Dark, "draft-panel.png");

    // The Inbox, a pull request of it beside the list.
    let mut page = lists(BIG, &fonts)?;
    page.press("3")?;
    page.wait_for(crate::page_tests::WITHIN, |page| {
        page.says("Stream the audit log export")
    })?;
    page.press("j")?;
    page.press("j")?;
    opened(&mut page, "DESCRIPTION")?;
    save(&page, &fonts, Palette::Dark, "inbox.png");

    // A discussion of it, to read, and a release.
    let mut page = lists(BIG, &fonts)?;
    page.press("3")?;
    page.wait_for(crate::page_tests::WITHIN, |page| {
        page.says("Stream the audit log export")
    })?;
    page.press("j")?;
    opened(&mut page, "No: it is a refusal")?;
    save(&page, &fonts, Palette::Dark, "discussion-panel.png");

    // The review of a pull request: the words written, in a dark and a light terminal, in the band where
    // the head has the button of lists, and the comment under a conversation.
    for (size, name, palette) in [
        (BIG, "review-form.png", Palette::Dark),
        (BIG, "light-review-form.png", Palette::Light),
        (MID, "mid-review-form.png", Palette::Dark),
    ] {
        let mut page = lists(size, &fonts)?;
        page.press("2")?;
        page.wait_for(crate::page_tests::WITHIN, |page| {
            page.says("Stream the audit log export")
        })?;
        opened(&mut page, "Waiting: review required")?;
        page.press("v")?;
        page.wait_for(crate::page_tests::WITHIN, |page| {
            page.says("Review acme/api #235")
        })?;
        page.press("right")?;
        page.press("tab")?;
        page.type_text("Read it twice. The flush on close covers the last rows.")?;
        page.advance(0.5)?;
        save(&page, &fonts, palette, name);
    }
    let mut page = lists(BIG, &fonts)?;
    page.press("2")?;
    page.wait_for(crate::page_tests::WITHIN, |page| {
        page.says("Stream the audit log export")
    })?;
    opened(&mut page, "Waiting: review required")?;
    page.press("shift+m")?;
    page.type_text("Is the flush on close covered by a test?")?;
    page.advance(0.5)?;
    save(&page, &fonts, Palette::Dark, "comment-field.png");

    // Work on: the form, in a dark and a light terminal; its menu of tasks; the form of a pull request of
    // another repository than the folder's; one written by someone outside the project; and the list with an
    // agent at work on one of its lines.
    for (name, palette) in [
        ("work-form.png", Palette::Dark),
        ("light-work-form.png", Palette::Light),
    ] {
        let mut page = lists(BIG, &fonts)?;
        opened(&mut page, "Blocked: 1 check failing")?;
        page.press("w")?;
        page.wait_for(crate::page_tests::WITHIN, |page| page.says("Start Claude"))?;
        page.advance(0.5)?;
        save(&page, &fonts, palette, name);
    }
    let mut page = lists(BIG, &fonts)?;
    opened(&mut page, "Blocked: 1 check failing")?;
    page.press("w")?;
    page.wait_for(crate::page_tests::WITHIN, |page| page.says("Start Claude"))?;
    page.click("work-task")?;
    page.wait_for(crate::page_tests::WITHIN, |page| page.says("No conflicts"))?;
    page.advance(0.5)?;
    save(&page, &fonts, Palette::Dark, "work-task.png");
    let mut page = lists(BIG, &fonts)?;
    page.press("j")?;
    opened(&mut page, "This branch has conflicts")?;
    page.press("w")?;
    page.wait_for(crate::page_tests::WITHIN, |page| page.says("Start Claude"))?;
    page.advance(0.5)?;
    save(&page, &fonts, Palette::Dark, "work-other.png");
    let mut page = lists(BIG, &fonts)?;
    page.press("2")?;
    page.wait_for(crate::page_tests::WITHIN, |page| {
        page.says("Fix the wording of the 429 message")
    })?;
    page.press("j")?;
    opened(&mut page, "Waiting: review required")?;
    page.press("w")?;
    page.wait_for(crate::page_tests::WITHIN, |page| page.says("Start Claude"))?;
    page.advance(0.5)?;
    save(&page, &fonts, Palette::Dark, "work-outside.png");
    let gh = Canned::new(Mode::Fine);
    let panes = Panes::new();
    let session = session_watching(
        &gh,
        &panes,
        std::time::Duration::from_secs(1),
        std::time::Duration::from_secs(3600),
    );
    let mut page = open(&session, BIG, Some(&fonts), "Needs you")?;
    panes.show(
        r#"{"windows":null,"terminals":[{"id":"p41","state":"running","program":"claude","label":"acme/api#231"}]}"#,
    );
    page.wait_for(crate::page_tests::WITHIN, |page| page.says("Go to Claude"))?;
    // The checks of #88 end while the agent works (the ones of #233 go on): the toast, and the row.
    gh.finish_checks_of(88);
    page.wait_for(crate::page_tests::WITHIN, |page| {
        page.says("Checks passed \u{b7} acme/web #88")
    })?;
    page.advance(0.5)?;
    save(&page, &fonts, Palette::Dark, "started.png");

    // New issue: the form with the Bug report template and a title of its own, in a dark and a light
    // terminal; and Create sub-issue from #224.
    for (name, palette) in [
        ("new-issue.png", Palette::Dark),
        ("light-new-issue.png", Palette::Light),
    ] {
        let mut page = lists(BIG, &fonts)?;
        page.press("4")?;
        page.wait_for(crate::page_tests::WITHIN, |page| page.says("#224"))?;
        page.press("c")?;
        page.wait_for(crate::page_tests::WITHIN, |page| page.says("Template"))?;
        page.click("new-template")?;
        page.wait_for(crate::page_tests::WITHIN, |page| {
            page.says("Feature request")
        })?;
        page.press("down")?;
        page.press("enter")?;
        page.wait_for(crate::page_tests::WITHIN, |page| {
            page.says("What should happen")
        })?;
        page.press("tab")?;
        page.type_text("Send Retry-After on 503 during a deploy")?;
        page.advance(0.5)?;
        save(&page, &fonts, palette, name);
    }
    let mut page = lists(BIG, &fonts)?;
    page.press("4")?;
    page.wait_for(crate::page_tests::WITHIN, |page| page.says("#224"))?;
    opened(&mut page, "Count 304s in the usage numbers")?;
    page.advance(0.5)?;
    page.click("sub-issue")?;
    page.wait_for(crate::page_tests::WITHIN, |page| page.says("Parent"))?;
    page.type_text("Set the limit headers in the edge rule")?;
    page.press("tab")?;
    page.type_text("The CDN strips the X-RateLimit headers from a 304. Set them in the edge rule too (lena, on #224).")?;
    page.advance(0.5)?;
    save(&page, &fonts, Palette::Dark, "new-sub-issue.png");

    // The two Connect screens.
    let page = without(Mode::Missing, BIG, &fonts, "Install GitHub CLI")?;
    save(&page, &fonts, Palette::Dark, "no-gh.png");
    let page = without(Mode::SignedOut, BIG, &fonts, "Sign in to GitHub")?;
    save(&page, &fonts, Palette::Dark, "signed-out.png");
    Ok(())
}
