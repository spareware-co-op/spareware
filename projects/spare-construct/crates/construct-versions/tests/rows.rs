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
        assert_eq!(
            clean_comment(control).unwrap_err(),
            "A version's comment can't hold a line break or another control character.",
            "{control:?}"
        );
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
