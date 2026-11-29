//! Measures against Roboto, with numbers worked out by hand from the font file: each character's
//! advance is the font's own (`hmtx`), read here by an independent reading of the file
//! (cmap, hmtx, hhea and the GPOS pair lookups), and the font has 2048 units to the em.
//!
//! Roboto Regular: H 1461, i 498, space 508 units; "Hello" is 4711 (no kerning in it);
//! "hello wide world" is 14726; ascent 1900, descent 500, line gap 0, so a line is 2400 units.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use engine_text::{Font, roboto};

fn regular() -> Font<'static> {
    Font::parse(roboto::REGULAR).unwrap()
}

#[test]
fn the_font_has_2048_units_to_the_em_and_a_line_of_2400_units() {
    let font = regular();
    assert_eq!(font.units_per_em(), 2048);
    // 2400 * 1000 / 2048 = 1171.875, rounded up to a thousandth.
    assert_eq!(font.line_height_thousandths().unwrap(), 1172);
}

#[test]
fn an_advance_is_the_sum_of_the_characters_own() {
    let font = regular();
    assert_eq!(font.advance_units("H").unwrap(), 1461);
    assert_eq!(font.advance_units("i").unwrap(), 498);
    assert_eq!(font.advance_units(" ").unwrap(), 508);
    assert_eq!(font.advance_units("Hello").unwrap(), 4711);
    assert_eq!(font.advance_units("hello wide world").unwrap(), 14726);
    assert_eq!(font.advance_units("").unwrap(), 0);
}

#[test]
fn thousandths_are_rounded_up_once_over_the_whole_text() {
    let font = regular();
    // 1461 * 1000 / 2048 = 713.4..., up to 714.
    assert_eq!(font.advance_thousandths("H").unwrap(), 714);
    // 4711 * 1000 / 2048 = 2300.3..., up to 2301 (not the sum of five rounded letters).
    assert_eq!(font.advance_thousandths("Hello").unwrap(), 2301);
    // 14726 * 1000 / 2048 = 7190.4..., up to 7191.
    assert_eq!(font.advance_thousandths("hello wide world").unwrap(), 7191);
}

#[test]
fn pairs_kern_as_the_font_says() {
    let font = regular();
    // A then V: 2640 plain, 87 units closer; T then o: 2390 plain, 99 closer.
    assert_eq!(font.advance_units("AV").unwrap(), 2553);
    assert_eq!(font.advance_units("To").unwrap(), 2291);
    assert_eq!(font.advance_thousandths("AV").unwrap(), 1247);
    // A pair with no kerning in it is the plain sum.
    assert_eq!(font.advance_units("Hi").unwrap(), 1461 + 498);
}

#[test]
fn bold_and_italic_are_their_own_files() {
    let family = roboto::family().unwrap();
    assert_eq!(family.name(), "Roboto");
    assert_eq!(family.face(true, false).advance_units("H").unwrap(), 1448);
    assert_eq!(family.face(false, true).advance_units("H").unwrap(), 1417);
    assert_eq!(family.face(true, true).advance_units("H").unwrap(), 1405);
    assert_eq!(family.face(false, false).advance_units("H").unwrap(), 1461);
    assert_eq!(
        family.face(true, false).advance_units("hello").unwrap(),
        4498
    );
    assert_eq!(family.face(true, true).advance_units("To").unwrap(), 2144);
}

#[test]
fn a_character_the_font_lacks_measures_as_its_missing_glyph_box() {
    let font = regular();
    // No glyph for this one: the font's glyph 0 answers, the same on every machine.
    assert!(!font.has_glyph('\u{1F600}'));
    assert!(font.advance_units("\u{1F600}").unwrap() > 0);
    assert!(font.has_glyph('•'));
}

#[test]
fn a_file_that_is_not_a_font_is_an_error_not_a_panic() {
    assert!(Font::parse(b"not a font").is_err());
    assert!(Font::parse(&[]).is_err());
}
