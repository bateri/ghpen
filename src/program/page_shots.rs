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

use crate::page_tests::{Canned, MID, Mode, PANE, Page, Panes, open, session_over};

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

    // The two Connect screens.
    let page = without(Mode::Missing, BIG, &fonts, "Install GitHub CLI")?;
    save(&page, &fonts, Palette::Dark, "no-gh.png");
    let page = without(Mode::SignedOut, BIG, &fonts, "Sign in to GitHub")?;
    save(&page, &fonts, Palette::Dark, "signed-out.png");
    Ok(())
}
