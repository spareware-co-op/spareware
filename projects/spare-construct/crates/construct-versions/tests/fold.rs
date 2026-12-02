//! The fold that finds automatic versions: quiet gaps, counts of edits, settings read out of the
//! log in order, and that the same log gives the same versions however it is fed.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_versions::{
    Fold, Kind, MAX_COMMENT_CHARS, MAX_COUNT, MAX_GAP_MINUTES, Settings, Version, Why,
    counts_as_edit,
};
use kit_core::Id;
use kit_ops::{Change, Edit, Entry};
use serde_json::{Value, json};

const MINUTE: u64 = 60_000;

fn id(text: &str) -> Id {
    Id::parse(text).unwrap()
}

/// An entry of the log as the orderer writes it: number, the log's time, author, model, command.
fn entry(
    seq: u64,
    at_ms: u64,
    by: &str,
    model: &str,
    cmd: &str,
    args: Value,
    edits: bool,
) -> Entry {
    let edit = Edit {
        person: id(by),
        client: id("tab-1"),
        counter: seq,
        base: seq.saturating_sub(1),
        target: id(model),
        cmd: cmd.to_owned(),
        args,
        author_ms: 0,
    };
    let changes = if edits {
        vec![Change {
            piece: id(&format!("E-{seq}")),
            before: None,
            after: Some(id(&format!("h{seq}"))),
        }]
    } else {
        Vec::new()
    };
    Entry::new(seq, &edit, 1, at_ms, changes, Vec::new(), None)
}

fn edit(seq: u64, at_ms: u64, by: &str, model: &str) -> Entry {
    entry(seq, at_ms, by, model, "element.create", json!({}), true)
}

fn settings(seq: u64, at_ms: u64, gap: u32, count: u32) -> Entry {
    settings_of("arch", seq, at_ms, gap, count)
}

/// A settings entry for the model it targets.
fn settings_of(model: &str, seq: u64, at_ms: u64, gap: u32, count: u32) -> Entry {
    entry(
        seq,
        at_ms,
        "anna",
        model,
        "version.settings",
        json!({ "gap_minutes": gap, "count": count }),
        false,
    )
}

/// Every automatic version a log makes, fed one entry at a time.
fn made(log: &[Entry]) -> Vec<Version> {
    let mut fold = Fold::new();
    log.iter().flat_map(|entry| fold.see(entry)).collect()
}

/// Only the versions the log's rhythm marked.
fn automatic(versions: &[Version]) -> Vec<Version> {
    versions
        .iter()
        .filter(|v| v.kind == Kind::Automatic)
        .cloned()
        .collect()
}

fn marks(versions: &[Version]) -> Vec<(u64, Why)> {
    versions
        .iter()
        .map(|v| (v.seq, v.why.expect("an automatic version says why")))
        .collect()
}

#[test]
fn a_new_fold_has_the_default_settings() {
    assert_eq!(Fold::new().settings("arch"), Settings::DEFAULT);
    assert_eq!(Settings::DEFAULT.gap_minutes, 15);
    assert_eq!(Settings::DEFAULT.count, 200);
}

#[test]
fn a_quiet_gap_marks_the_model_as_the_last_edit_left_it() {
    let log = [
        edit(1, 0, "anna", "arch"),
        edit(2, 2 * MINUTE, "ben", "arch"),
        // Fifteen minutes after the edit at 2 minutes: the model as edit 2 left it is a version.
        edit(3, 17 * MINUTE, "anna", "arch"),
    ];
    let versions = made(&log);
    assert_eq!(versions.len(), 1);
    let version = &versions[0];
    assert_eq!(
        version.seq, 2,
        "the point is the last edit before the quiet"
    );
    assert_eq!(
        version.at_ms,
        2 * MINUTE,
        "its time is that edit's, from the log"
    );
    assert_eq!(version.by, "ben", "its person is that edit's author");
    assert_eq!(version.kind, Kind::Automatic);
    assert_eq!(version.why, Some(Why::Gap));
    assert_eq!(version.model, "arch");
    assert_eq!(version.comment, "");
}

#[test]
fn a_gap_a_minute_short_of_the_setting_marks_nothing() {
    let log = [
        edit(1, 0, "anna", "arch"),
        edit(2, 15 * MINUTE - 1, "anna", "arch"),
    ];
    assert_eq!(made(&log), Vec::new());
    let log = [
        edit(1, 0, "anna", "arch"),
        edit(2, 15 * MINUTE, "anna", "arch"),
    ];
    assert_eq!(
        marks(&made(&log)),
        [(1, Why::Gap)],
        "exactly the gap is enough"
    );
}

#[test]
fn the_count_marks_the_model_at_its_last_edit() {
    let log = [
        settings(1, 0, 0, 3),
        edit(2, 10, "anna", "arch"),
        edit(3, 20, "ben", "arch"),
        edit(4, 30, "ben", "arch"),
        edit(5, 40, "anna", "arch"),
    ];
    let versions = made(&log);
    assert_eq!(marks(&versions), [(4, Why::Count)]);
    assert_eq!(versions[0].by, "ben");
    assert_eq!(versions[0].at_ms, 30);
}

#[test]
fn a_count_starts_again_after_each_version() {
    let mut log = vec![settings(1, 0, 0, 2)];
    for n in 0..6 {
        log.push(edit(2 + n, 10 * (n + 1), "anna", "arch"));
    }
    assert_eq!(
        marks(&made(&log)),
        [(3, Why::Count), (5, Why::Count), (7, Why::Count)]
    );
}

#[test]
fn a_quiet_gap_and_a_count_can_both_come_from_one_edit() {
    // Count 2: edits 2 and 3 make a version at 3. Then edit 4 follows a quiet gap but no edit
    // is waiting since that version, so the gap marks nothing: 3 is already a version.
    let log = [
        settings(1, 0, 5, 2),
        edit(2, MINUTE, "anna", "arch"),
        edit(3, 2 * MINUTE, "anna", "arch"),
        edit(4, 30 * MINUTE, "anna", "arch"),
    ];
    assert_eq!(marks(&made(&log)), [(3, Why::Count)]);
    // Count 3: edit 4 breaks the quiet with two edits waiting, which marks edit 3 (a gap), and
    // that edit then starts the next stretch.
    let log = [
        settings(1, 0, 5, 3),
        edit(2, MINUTE, "anna", "arch"),
        edit(3, 2 * MINUTE, "anna", "arch"),
        edit(4, 30 * MINUTE, "anna", "arch"),
    ];
    assert_eq!(marks(&made(&log)), [(3, Why::Gap)]);
    // Count 1: every edit is a version at once; a gap before one of them marks nothing, since
    // the model is already a version as the edit before left it.
    let log = [
        settings(1, 0, 5, 1),
        edit(2, MINUTE, "anna", "arch"),
        edit(3, 40 * MINUTE, "ben", "arch"),
    ];
    assert_eq!(marks(&made(&log)), [(2, Why::Count), (3, Why::Count)]);
}

#[test]
fn a_named_version_starts_the_count_again_and_marks_no_gap() {
    let log = [
        settings(1, 0, 10, 100),
        edit(2, MINUTE, "anna", "arch"),
        entry(
            3,
            2 * MINUTE,
            "anna",
            "arch",
            "version.save",
            json!({ "comment": "kept" }),
            false,
        ),
        edit(4, 60 * MINUTE, "ben", "arch"),
    ];
    // The model as edit 2 left it is already named at 3, so the gap before edit 4 adds none.
    assert_eq!(automatic(&made(&log)), Vec::new());
    // Without the name, the gap does mark it.
    let without = [
        settings(1, 0, 10, 100),
        edit(2, MINUTE, "anna", "arch"),
        edit(3, 60 * MINUTE, "ben", "arch"),
    ];
    assert_eq!(marks(&made(&without)), [(2, Why::Gap)]);
}

#[test]
fn models_are_counted_apart() {
    let log = [
        settings(1, 0, 0, 2),
        settings_of("site", 2, 0, 0, 2),
        edit(3, 10, "anna", "arch"),
        edit(4, 20, "ben", "site"),
        edit(5, 30, "anna", "arch"),
        edit(6, 40, "ben", "site"),
    ];
    let versions = made(&log);
    assert_eq!(marks(&versions), [(5, Why::Count), (6, Why::Count)]);
    assert_eq!(versions[0].model, "arch");
    assert_eq!(versions[1].model, "site");
}

#[test]
fn a_change_of_setting_applies_from_its_place_in_the_log_and_erases_nothing() {
    let log = [
        settings(1, 0, 10, 0),
        edit(2, MINUTE, "anna", "arch"),
        edit(3, 30 * MINUTE, "anna", "arch"), // marks 2 (gap 10)
        settings(4, 31 * MINUTE, 0, 0),       // everything off
        edit(5, 90 * MINUTE, "anna", "arch"), // would mark 3 under gap 10: off now
        settings(6, 91 * MINUTE, 10, 0),
        edit(7, 150 * MINUTE, "anna", "arch"), // marks 5
    ];
    assert_eq!(marks(&made(&log)), [(2, Why::Gap), (5, Why::Gap)]);
}

#[test]
fn what_is_not_an_edit_is_not_counted() {
    let mut turned_back = edit(3, 20, "anna", "arch");
    turned_back.failed = Some("No.".to_owned());
    let claim = entry(4, 30, "anna", "arch", "element.claim", json!({}), false);
    let checkpoint = entry(
        5,
        40,
        "system",
        "arch",
        "document.checkpoint",
        json!({}),
        true,
    );
    let publish = entry(6, 50, "anna", "arch", "package.publish", json!({}), false);
    for not in [&turned_back, &claim, &checkpoint, &publish] {
        assert!(!counts_as_edit(not), "{}", not.cmd);
    }
    assert!(counts_as_edit(&edit(7, 60, "anna", "arch")));
    let log = [
        settings(1, 0, 0, 2),
        edit(2, 10, "anna", "arch"),
        turned_back,
        claim,
        checkpoint,
        publish,
        edit(7, 60, "anna", "arch"),
    ];
    assert_eq!(
        marks(&made(&log)),
        [(7, Why::Count)],
        "only 2 and 7 were edits"
    );
}

#[test]
fn arguments_that_are_not_whole_numbers_leave_the_settings_alone() {
    let mut fold = Fold::new();
    for args in [
        json!({ "gap_minutes": -1, "count": 1 }),
        json!({ "gap_minutes": 5 }),
        json!({ "count": 5 }),
        json!({ "gap_minutes": 1.5, "count": 5 }),
        json!({ "gap_minutes": "5", "count": 5 }),
        json!("text"),
    ] {
        fold.see(&entry(
            1,
            0,
            "anna",
            "arch",
            "version.settings",
            args,
            false,
        ));
        assert_eq!(fold.settings("arch"), Settings::DEFAULT);
    }
    fold.see(&settings(2, 0, 5, 7));
    assert_eq!(
        fold.settings("arch"),
        Settings {
            gap_minutes: 5,
            count: 7
        }
    );
}

/// The command checked the numbers when it was ordered, under the rules of that day. The fold takes
/// them as written: a range that is tightened later, or a field the command did not mind, does not
/// change what the entry set, so a refold gives the versions the first fold gave.
#[test]
fn settings_are_taken_as_written_whatever_the_ranges_are_now() {
    let mut fold = Fold::new();
    fold.see(&entry(
        1,
        0,
        "anna",
        "arch",
        "version.settings",
        json!({ "gap_minutes": MAX_GAP_MINUTES + 560, "count": MAX_COUNT + 10_000 }),
        false,
    ));
    assert_eq!(
        fold.settings("arch"),
        Settings {
            gap_minutes: 2_000,
            count: 20_000
        },
        "numbers past today's ranges are what the entry set"
    );
    fold.see(&entry(
        2,
        0,
        "anna",
        "arch",
        "version.settings",
        json!({ "gap_minutes": 5, "count": 5, "more": 1 }),
        false,
    ));
    assert_eq!(
        fold.settings("arch"),
        Settings {
            gap_minutes: 5,
            count: 5
        },
        "a field the command does not read is not a reason to ignore the numbers"
    );
    // A refold of a log whose count was 20,000 when it was written: the versions are the ones a
    // count of 20,000 makes (none within a short log), not those of the defaults or of today's
    // largest count.
    let mut log = vec![entry(
        1,
        0,
        "anna",
        "arch",
        "version.settings",
        json!({ "gap_minutes": 0, "count": MAX_COUNT + 1 }),
        false,
    )];
    for n in 0..=MAX_COUNT {
        log.push(edit(2 + u64::from(n), 10 + u64::from(n), "anna", "arch"));
    }
    assert_eq!(
        marks(&made(&log)),
        [(u64::from(MAX_COUNT) + 2, Why::Count)],
        "the version is made at the 10,001st edit, as the entry set"
    );
}

/// The settings of a model are its own: an entry targets a model, and another model's versions
/// come from its own entries (or the defaults), whatever the first one sets.
#[test]
fn a_models_settings_are_its_own() {
    let mut fold = Fold::new();
    fold.see(&settings(1, 0, 0, 2));
    assert_eq!(
        fold.settings("arch"),
        Settings {
            gap_minutes: 0,
            count: 2
        }
    );
    assert_eq!(fold.settings("site"), Settings::DEFAULT);
    fold.see(&settings_of("site", 2, 0, 7, 0));
    assert_eq!(
        fold.settings("arch"),
        Settings {
            gap_minutes: 0,
            count: 2
        },
        "the second entry set the site's and left the arch's"
    );
    assert_eq!(
        fold.settings("site"),
        Settings {
            gap_minutes: 7,
            count: 0
        }
    );
    // And what each makes: the arch's count of 2 marks the arch; the site, with its count off
    // and its quiet gap of 7 minutes, marks nothing for two edits close together.
    let log = [
        settings(1, 0, 0, 2),
        settings_of("site", 2, 0, 7, 0),
        edit(3, 10, "anna", "arch"),
        edit(4, 20, "ben", "site"),
        edit(5, 30, "anna", "arch"),
        edit(6, 40, "ben", "site"),
    ];
    let versions = made(&log);
    assert_eq!(marks(&versions), [(5, Why::Count)]);
    assert_eq!(versions[0].model, "arch");
}

/// The log fed in two halves, with the fold's state carried between them through its stored
/// form, gives what feeding it whole does: the server keeps the state beside the log.
#[test]
fn a_fold_picked_up_from_its_stored_state_gives_the_same_versions() {
    let mut log = vec![settings(1, 0, 4, 5)];
    let mut at = 0_u64;
    for n in 0..40_u64 {
        // Edits come in bursts with a quiet between every seventh.
        at += if n % 7 == 6 { 6 * MINUTE } else { 20_000 };
        let (by, model) = if n % 3 == 0 {
            ("ben", "site")
        } else {
            ("anna", "arch")
        };
        log.push(edit(2 + n, at, by, model));
    }
    let whole = made(&log);
    assert!(
        whole.len() >= 4,
        "the log makes several versions: {}",
        whole.len()
    );
    for cut in [1, 2, 9, 17, 30, log.len() - 1] {
        let mut first = Fold::new();
        let mut versions: Vec<Version> = log[..cut].iter().flat_map(|e| first.see(e)).collect();
        let stored = serde_json::to_string(&first).unwrap();
        let mut second: Fold = serde_json::from_str(&stored).unwrap();
        assert_eq!(second, first, "the stored state reads back the same");
        versions.extend(log[cut..].iter().flat_map(|e| second.see(e)));
        assert_eq!(versions, whole, "cut at {cut}");
    }
}

#[test]
fn the_same_log_gives_the_same_bytes() {
    let log = [
        settings(1, 0, 3, 4),
        edit(2, 10, "anna", "arch"),
        edit(3, 20, "ben", "arch"),
        edit(4, 10 * MINUTE, "ben", "arch"),
    ];
    let one = serde_json::to_string(&made(&log)).unwrap();
    let two = serde_json::to_string(&made(&log)).unwrap();
    assert_eq!(one, two);
    assert_eq!(
        one,
        r#"[{"seq":3,"model":"arch","by":"ben","at_ms":20,"kind":"automatic","why":"gap","comment":""}]"#
    );
}

/// A named version is read out of the entry that saved it, and nothing else: the person, the log's
/// time and the words are the entry's own, so a log replayed anywhere gives the same version.
#[test]
fn a_saved_entry_is_a_named_version_made_of_the_entry_alone() {
    let save = |seq: u64, at_ms: u64, by: &str, model: &str, comment: &str| {
        entry(
            seq,
            at_ms,
            by,
            model,
            "version.save",
            json!({ "comment": comment }),
            false,
        )
    };
    let log = [
        edit(1, 10, "anna", "arch"),
        save(2, 5 * MINUTE, "ben", "arch", "For the consent set"),
        edit(3, 6 * MINUTE, "anna", "arch"),
        save(4, 7 * MINUTE, "anna", "site", "Site as surveyed"),
    ];
    let versions = made(&log);
    assert_eq!(
        versions,
        [
            Version::named(
                2,
                "arch",
                "ben",
                5 * MINUTE,
                "For the consent set".to_owned()
            ),
            Version::named(4, "site", "anna", 7 * MINUTE, "Site as surveyed".to_owned()),
        ],
        "the entry's number, author and time, the comment as written, and the model the entry \
         targets"
    );
    assert_eq!(versions[0].kind, Kind::Named);
    assert_eq!(versions[0].why, None);
    // The same bytes every time, and from the state stored half way.
    let once = serde_json::to_string(&versions).unwrap();
    assert_eq!(once, serde_json::to_string(&made(&log)).unwrap());
    let mut first = Fold::new();
    let mut halves: Vec<Version> = log[..2].iter().flat_map(|e| first.see(e)).collect();
    let mut second: Fold = serde_json::from_str(&serde_json::to_string(&first).unwrap()).unwrap();
    halves.extend(log[2..].iter().flat_map(|e| second.see(e)));
    assert_eq!(halves, versions);
}

/// A save that was turned back, or whose arguments do not read, is not a version: the log holds
/// the entry but the model was not named.
#[test]
fn a_save_that_did_not_apply_names_nothing() {
    let mut turned_back = entry(
        2,
        20,
        "anna",
        "arch",
        "version.save",
        json!({ "comment": "No" }),
        false,
    );
    turned_back.failed = Some("You can't.".to_owned());
    let no_comment = entry(3, 30, "anna", "arch", "version.save", json!({}), false);
    let not_text = entry(
        4,
        40,
        "anna",
        "arch",
        "version.save",
        json!({ "comment": 7 }),
        false,
    );
    assert_eq!(made(&[turned_back, no_comment, not_text]), Vec::new());
}

/// The command checked the comment when it was ordered, under the rules of that day (a Unicode
/// table of that day, a length, a class of character). The fold takes the comment as written and
/// checks only that it is text, so a rule that changes later does not change a version the log has
/// already made, and a refold gives the bytes the first fold gave.
#[test]
fn a_saved_comment_is_taken_as_written_whatever_the_rules_are_now() {
    let long = "x".repeat(MAX_COMMENT_CHARS + 50);
    let comments = [
        "  padded  ",
        "an unassigned code point: a\u{378}b",
        "a control character:\ttab",
        "\u{200b}",
        long.as_str(),
    ];
    for (n, comment) in comments.iter().enumerate() {
        let seq = 2 + n as u64;
        let save = entry(
            seq,
            seq * 10,
            "ben",
            "arch",
            "version.save",
            json!({ "comment": comment }),
            false,
        );
        let mut fold = Fold::new();
        assert_eq!(
            fold.see(&save),
            [Version::named(
                seq,
                "arch",
                "ben",
                seq * 10,
                (*comment).to_owned()
            )],
            "{comment:?}: exactly the words the entry holds"
        );
    }
}
