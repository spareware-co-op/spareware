//! Real fonts under the layout: the bundled Roboto's files are the ones that were checked, and a
//! note is laid out in it with numbers worked out by hand from the font's own advances (read from
//! the file by an independent reading: cmap, hmtx, hhea and the GPOS pair lookups).
//!
//! Roboto Regular, 2048 units to the em: "hello wide" is 9164 units, "hello wide world" 14726,
//! "world" 5054, "wide" 4278; thousandths of the size are those over 2.048, rounded up once:
//! 4475, 7191, 2468, 2089. A line is ascent 1900 plus descent 500, 2400 units: 1172 thousandths.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_params::Length;
use construct_text::{
    Align, Face, FontMetrics, Fonts, ListKind, TextError, TextNote, TextStyle, lay_out,
};
use engine_text::roboto;
use kit_core::Id;
use sha2::{Digest, Sha256};

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

fn fonts() -> Fonts<'static> {
    Fonts::new(vec![roboto::family().unwrap()])
}

fn style(size_mm: i32) -> TextStyle {
    TextStyle::new(i("ST-1"), "Notes", "Roboto", Length::from_mm(size_mm)).unwrap()
}

fn note(text: &str) -> TextNote {
    TextNote::new(
        i("N-1"),
        i("V-1"),
        i("ST-1"),
        (Length::from_mm(100), Length::from_mm(200)),
        text,
    )
    .unwrap()
}

fn hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

#[test]
fn every_bundled_file_matches_its_written_checksum() {
    let sums = include_str!("../../../../engines/crates/engine-text/fonts/roboto/SHA256SUMS");
    let files: [(&str, &[u8]); 5] = [
        (
            "LICENSE",
            include_bytes!("../../../../engines/crates/engine-text/fonts/roboto/LICENSE"),
        ),
        ("Roboto-Regular.ttf", roboto::REGULAR),
        ("Roboto-Bold.ttf", roboto::BOLD),
        ("Roboto-Italic.ttf", roboto::ITALIC),
        ("Roboto-BoldItalic.ttf", roboto::BOLD_ITALIC),
    ];
    assert_eq!(sums.lines().count(), files.len());
    for (name, bytes) in files {
        let line = format!("{}  {name}", hex(bytes));
        assert!(
            sums.lines().any(|l| l == line),
            "{name} is not the file that was checked"
        );
    }
    let notice = include_str!("../../../../engines/crates/engine-text/fonts/NOTICE");
    assert!(notice.contains("Roboto") && notice.contains("Apache License, Version 2.0"));
}

#[test]
fn the_fonts_measure_as_the_font_says() {
    let fonts = fonts();
    let regular = Face {
        font: "Roboto",
        bold: false,
        italic: false,
    };
    assert_eq!(fonts.advance(&regular, "hello wide").unwrap(), 4475);
    assert_eq!(fonts.advance(&regular, "hello wide world").unwrap(), 7191);
    assert_eq!(fonts.line_height(&regular).unwrap(), 1172);
    // Bold is its own file: "hello" is 4498 units there, 2197 thousandths, against 2138.
    let bold = Face {
        bold: true,
        ..regular
    };
    assert_eq!(fonts.advance(&bold, "hello").unwrap(), 2197);
    assert_eq!(fonts.advance(&regular, "hello").unwrap(), 2138);
    // The name is matched without regard to case, and the fonts are listed for a page to offer.
    let lower = Face {
        font: "roboto",
        ..regular
    };
    assert_eq!(fonts.advance(&lower, "hello").unwrap(), 2138);
    assert_eq!(fonts.names(), ["Roboto"]);
}

#[test]
fn a_font_the_server_lacks_is_refused_naming_the_ones_it_has() {
    let face = Face {
        font: "Papyrus",
        bold: false,
        italic: false,
    };
    let Err(TextError::Metrics(why)) = fonts().advance(&face, "x") else {
        panic!("an unknown font must be refused");
    };
    assert_eq!(
        why,
        "The font Papyrus isn't one this server has: it has Roboto."
    );
}

#[test]
fn a_wrapped_note_breaks_where_the_advances_say_and_is_sized_by_hand() {
    // 5 mm is 32,000 steps. At a width of 30 mm (192,000 steps) "hello wide" fits: 4475 thousandths
    // of 32,000 is 143,200 steps (22.375 mm); adding " world" makes 7191 thousandths, 230,112
    // steps, which does not. So the lines are "hello wide" and "world" (2468 thousandths, 78,976).
    let note = note("hello wide world")
        .with_width(Some(Length::from_mm(30)))
        .unwrap();
    let laid = lay_out(&note, &style(5), &fonts()).unwrap();
    let shown: Vec<(&str, i64)> = laid
        .lines
        .iter()
        .map(|l| (l.text.as_str(), l.width.steps()))
        .collect();
    assert_eq!(shown, [("hello wide", 143_200), ("world", 78_976)]);
    // A line is 1172 thousandths of 32,000 steps: 37,504 steps (5.86 mm), at 100 percent spacing.
    assert_eq!(laid.line_height.steps(), 37_504);
    assert_eq!(laid.lines[1].top.steps(), 37_504);
    assert_eq!(laid.width.steps(), 192_000);
    assert_eq!(laid.height.steps(), 75_008);
    assert_eq!(laid.lines[0].x.steps(), 0);
}

#[test]
fn alignment_and_a_list_are_whole_steps_of_the_same_advances() {
    let wrapped = note("hello wide world")
        .with_width(Some(Length::from_mm(30)))
        .unwrap();
    let centred = lay_out(
        &wrapped.clone().with_align(Align::Centre),
        &style(5),
        &fonts(),
    )
    .unwrap();
    // (192,000 - 143,200) / 2 and (192,000 - 78,976) / 2.
    assert_eq!(centred.lines[0].x.steps(), 24_400);
    assert_eq!(centred.lines[1].x.steps(), 56_512);
    let right = lay_out(&wrapped.with_align(Align::Right), &style(5), &fonts()).unwrap();
    assert_eq!(right.lines[1].x.steps(), 113_024);
    // A bullet is 338 thousandths (10,816 steps) and a space 249 (7,968): the text hangs 18,784
    // steps in, and every line of the item sits under the first.
    let listed = note("hello wide world")
        .with_list(ListKind::Bullet)
        .with_width(Some(Length::from_steps(192_000)))
        .unwrap();
    let laid = lay_out(&listed, &style(5), &fonts()).unwrap();
    assert_eq!(laid.lines[0].marker, "\u{2022}");
    assert_eq!(laid.lines[0].indent.steps(), 18_784);
    assert_eq!(laid.lines[1].indent.steps(), 18_784);
    assert_eq!(laid.lines[0].text, "hello wide");
    assert_eq!(laid.lines[1].marker, "");
}

#[test]
fn the_size_on_paper_scales_every_measure() {
    // Twice the size is twice the steps, exactly: 10 mm is 64,000 steps.
    let one = lay_out(&note("hello wide"), &style(5), &fonts()).unwrap();
    let two = lay_out(&note("hello wide"), &style(10), &fonts()).unwrap();
    assert_eq!(one.width.steps(), 143_200);
    assert_eq!(two.width.steps(), 286_400);
    assert_eq!(two.line_height.steps(), 75_008);
}
