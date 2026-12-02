//! What a version's row, a setting and a comment may be, and the words a refusal gives.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_versions::{
    Kind, MAX_COMMENT_CHARS, MAX_COUNT, MAX_GAP_MINUTES, SAVE_COMMAND, SETTINGS_COMMAND, Settings,
    Version, Why, clean_comment,
};
use serde_json::json;

/// What a refusal says of a comment that holds a character that moves the text or shows nothing.
const HIDDEN: &str = "A version's comment can't hold a line break, a control character, or a character that shows nothing (such as a zero-width space or a text-direction mark).";
/// What a refusal says of a comment with nothing to read in it.
const EMPTY: &str = "Say what this version is for: type a comment.";

#[test]
fn the_commands_are_named_as_the_page_sends_them() {
    assert_eq!(SAVE_COMMAND, "version.save");
    assert_eq!(SETTINGS_COMMAND, "version.settings");
}

#[test]
fn a_comment_is_trimmed_and_kept() {
    assert_eq!(
        clean_comment("  Before the stair  ").unwrap(),
        "Before the stair"
    );
    assert_eq!(
        clean_comment("Réunion, 3 décembre").unwrap(),
        "Réunion, 3 décembre"
    );
    let longest = "x".repeat(MAX_COMMENT_CHARS);
    assert_eq!(clean_comment(&longest).unwrap(), longest);
    let longest_in_letters_of_two_bytes = "é".repeat(MAX_COMMENT_CHARS);
    assert_eq!(
        clean_comment(&longest_in_letters_of_two_bytes).unwrap(),
        longest_in_letters_of_two_bytes,
        "characters are counted, not bytes"
    );
}

#[test]
fn a_comment_that_is_not_allowed_is_refused_in_words() {
    for blank in ["", "   ", "\t \n"] {
        assert_eq!(
            clean_comment(blank).unwrap_err(),
            "Say what this version is for: type a comment."
        );
    }
    assert_eq!(
        clean_comment(&"x".repeat(MAX_COMMENT_CHARS + 1)).unwrap_err(),
        "A version's comment can be at most 200 characters."
    );
    for control in ["two\nlines", "tab\there", "bell\u{7}", "nul\u{0}"] {
        assert_eq!(clean_comment(control).unwrap_err(), HIDDEN, "{control:?}");
    }
}

#[test]
fn the_settings_read_two_whole_numbers_in_range() {
    let read = |args| Settings::from_args(&args);
    assert_eq!(
        read(json!({ "gap_minutes": 15, "count": 200 })).unwrap(),
        Settings {
            gap_minutes: 15,
            count: 200
        }
    );
    assert_eq!(
        read(json!({ "gap_minutes": 0, "count": 0 })).unwrap(),
        Settings {
            gap_minutes: 0,
            count: 0
        },
        "0 turns a rule off"
    );
    assert_eq!(
        read(json!({ "gap_minutes": MAX_GAP_MINUTES, "count": MAX_COUNT })).unwrap(),
        Settings {
            gap_minutes: MAX_GAP_MINUTES,
            count: MAX_COUNT
        }
    );
    assert_eq!(
        Settings {
            gap_minutes: 2,
            count: 0
        }
        .gap_ms(),
        120_000
    );
}

#[test]
fn settings_out_of_range_or_of_the_wrong_shape_are_refused_in_words() {
    let read = |args| Settings::from_args(&args).unwrap_err();
    assert_eq!(
        read(json!({ "gap_minutes": MAX_GAP_MINUTES + 1, "count": 1 })),
        "The quiet gap is a whole number of minutes from 0 to 1440; 0 turns it off."
    );
    assert_eq!(
        read(json!({ "gap_minutes": 1, "count": MAX_COUNT + 1 })),
        "The number of edits is a whole number from 0 to 10000; 0 turns it off."
    );
    let shape = "Automatic versions are set by two whole numbers: the quiet gap in minutes (0 to 1440) and the number of edits (0 to 10000). 0 turns a rule off.";
    for args in [
        json!({}),
        json!({ "gap_minutes": 5 }),
        json!({ "count": 5 }),
        json!({ "gap_minutes": -1, "count": 5 }),
        json!({ "gap_minutes": 1.5, "count": 5 }),
        json!({ "gap_minutes": "5", "count": 5 }),
        json!(null),
    ] {
        assert_eq!(read(args.clone()), shape, "{args}");
    }
    assert_eq!(
        read(json!({ "gap_minutes": 5, "count": 5, "more": 1 })),
        "Automatic versions are set by the quiet gap and the number of edits, and nothing else."
    );
}

#[test]
fn a_version_is_written_and_read_back_exactly() {
    let named = Version::named(
        41,
        "arch",
        "anna",
        1_700_000_000_000,
        "Issued for consent".to_owned(),
    );
    let text = serde_json::to_string(&named).unwrap();
    assert_eq!(
        text,
        r#"{"seq":41,"model":"arch","by":"anna","at_ms":1700000000000,"kind":"named","comment":"Issued for consent"}"#
    );
    assert_eq!(serde_json::from_str::<Version>(&text).unwrap(), named);
    let automatic = Version::automatic(40, "arch", "ben", 9, Why::Count);
    let text = serde_json::to_string(&automatic).unwrap();
    assert_eq!(
        text,
        r#"{"seq":40,"model":"arch","by":"ben","at_ms":9,"kind":"automatic","why":"count","comment":""}"#
    );
    assert_eq!(serde_json::from_str::<Version>(&text).unwrap(), automatic);
    assert_eq!(automatic.kind, Kind::Automatic);
    assert!(
        serde_json::from_str::<Version>(
            r#"{"seq":1,"model":"a","by":"b","at_ms":1,"kind":"named","comment":"","more":1}"#
        )
        .is_err(),
        "a row with a field no version has is not one"
    );
}

/// A line or paragraph separator breaks a line as a newline does, so a comment cannot hold one
/// (it was the one class the comment's own words, "cannot hold a line break", did not cover).
#[test]
fn a_line_or_paragraph_separator_is_a_line_break_and_is_refused() {
    for text in [
        "two\u{2028}lines",
        "two\u{2029}paragraphs",
        "next\u{85}line",
        "form\u{c}feed",
        "return\rhere",
        "vertical\u{b}tab",
    ] {
        assert_eq!(clean_comment(text).unwrap_err(), HIDDEN, "{text:?}");
    }
}

/// A format character moves or hides text without showing anything of its own: a bidirectional
/// override reorders what follows it on the page, a zero-width character makes two comments that
/// read alike differ, a byte-order mark is nothing at all. Each class is refused.
#[test]
fn a_format_character_is_refused_whatever_class_it_is_of() {
    for (what, text) in [
        ("right-to-left override", "gnp.exe\u{202e}fdp"),
        ("left-to-right override", "a\u{202d}b"),
        ("embedding", "a\u{202b}b\u{202c}"),
        ("isolate", "a\u{2066}b\u{2069}"),
        ("directional mark", "a\u{200e}b"),
        ("zero-width space", "a\u{200b}b"),
        ("zero-width non-joiner", "a\u{200c}b"),
        ("zero-width joiner", "a\u{200d}b"),
        ("word joiner", "a\u{2060}b"),
        ("byte-order mark", "a\u{feff}b"),
        ("soft hyphen", "a\u{ad}b"),
        ("invisible separator", "a\u{2063}b"),
        ("language tag", "a\u{e0041}b"),
    ] {
        assert_eq!(clean_comment(text).unwrap_err(), HIDDEN, "{what}");
        // At the start and the end, where a trim would not reach them.
        assert_eq!(
            clean_comment(&format!("{text}!")).unwrap_err(),
            HIDDEN,
            "{what}, then more"
        );
        assert_eq!(
            clean_comment(&format!("!{text}")).unwrap_err(),
            HIDDEN,
            "{what}, after more"
        );
    }
}

/// A code point no Unicode version has given a character yet shows nothing now and may show anything
/// later, so a comment cannot hold one, in the middle, at either end, or as a noncharacter.
#[test]
fn an_unassigned_code_point_is_refused_in_a_comment() {
    for (what, text) in [
        ("unassigned U+0378", "a\u{378}b"),
        ("unassigned U+0378 at the end", "word\u{378}"),
        ("unassigned U+0378 at the start", "\u{378}word"),
        ("a noncharacter", "a\u{ffff}b"),
        ("an unassigned code point of plane 5", "a\u{50000}b"),
    ] {
        assert_eq!(clean_comment(text).unwrap_err(), HIDDEN, "{what}");
    }
    assert_eq!(
        clean_comment("a\u{379}b").unwrap_err(),
        HIDDEN,
        "the other unassigned code point beside U+0378"
    );
}

/// The Unicode tables are the rule a comment is checked by, so their version is pinned with an
/// equals sign, not left to a caret range that moves them under us (pinned in Cargo.lock too).
#[test]
fn the_unicode_tables_are_pinned_to_one_version() {
    let manifest = include_str!("../Cargo.toml");
    assert!(
        manifest.contains("\nunicode-general-category = \"=1.1.0\"\n"),
        "unicode-general-category is pinned with ="
    );
}

/// The numbers of a settings entry as they were written: any whole numbers, with nothing checked
/// beyond that, because the command checked them when it was ordered.
#[test]
fn settings_are_read_as_written() {
    let read = |args| Settings::as_written(&args);
    assert_eq!(
        read(json!({ "gap_minutes": 15, "count": 200 })),
        Some(Settings {
            gap_minutes: 15,
            count: 200
        })
    );
    assert_eq!(
        read(json!({ "gap_minutes": MAX_GAP_MINUTES + 1, "count": MAX_COUNT + 1 })),
        Some(Settings {
            gap_minutes: MAX_GAP_MINUTES + 1,
            count: MAX_COUNT + 1
        }),
        "past today\u{27}s ranges is still what was written"
    );
    assert_eq!(
        read(json!({ "gap_minutes": 5, "count": 5, "more": 1 })),
        Some(Settings {
            gap_minutes: 5,
            count: 5
        }),
        "a field that is not read does not stop the two that are"
    );
    assert_eq!(
        read(json!({ "gap_minutes": u64::from(u32::MAX) + 1, "count": u64::MAX })),
        Some(Settings {
            gap_minutes: u32::MAX,
            count: u32::MAX
        }),
        "a number past what a u32 holds is the largest"
    );
    for args in [
        json!({}),
        json!({ "gap_minutes": 5 }),
        json!({ "count": 5 }),
        json!({ "gap_minutes": -1, "count": 5 }),
        json!({ "gap_minutes": 1.5, "count": 5 }),
        json!({ "gap_minutes": "5", "count": 5 }),
        json!(null),
    ] {
        assert_eq!(read(args.clone()), None, "{args}");
    }
}

/// A comment with nothing visible in it says nothing, whatever it is made of: it is empty, and is
/// turned back with the words for an empty one, not kept to show as a blank line in a list.
#[test]
fn a_comment_with_no_visible_character_is_empty() {
    for (what, text) in [
        ("zero-width spaces", "\u{200b}\u{200b}"),
        ("one zero-width space", "\u{200b}"),
        ("a byte-order mark", "\u{feff}"),
        ("directional marks", "\u{200e}\u{200f}"),
        ("an override and a space", " \u{202e} "),
        ("no-break spaces", "\u{a0}\u{a0}"),
        ("ideographic spaces", "\u{3000}\u{3000}"),
        ("en and em spaces", "\u{2002}\u{2003}"),
        ("a mark with nothing to sit on", "\u{301}"),
        ("an unassigned character", "\u{378}"),
        ("a separator among spaces", " \u{2028} "),
    ] {
        assert_eq!(clean_comment(text).unwrap_err(), EMPTY, "{what}");
    }
}

/// What reads as words stays: every script, punctuation, symbols and numbers, and a space that
/// does not break the line inside the words.
#[test]
fn text_that_shows_ink_is_kept_in_any_script() {
    for text in [
        "Issued for consent",
        "Issue 3: levels 1-2 (draft)",
        "Przegląd – wersja 2",
        "Réunion du 3 décembre",
        "改訂版を発行",
        "مراجعة أولى",
        "Revisión №4 ✓",
        "50\u{a0}mm clash fix",
        "a\u{301}",
        "€ 5 & £ 6",
    ] {
        assert_eq!(clean_comment(text).unwrap(), text, "{text:?}");
    }
}
