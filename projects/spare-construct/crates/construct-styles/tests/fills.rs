//! Fill patterns: the standard set read from its files, the two kinds, line families and their
//! refusals, a project's own patterns, and the stored form.
#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]

use construct_params::Length;
use construct_styles::fills::standard;
use construct_styles::fills::unit::{MOST_MODEL_STEPS, MOST_PAPER_MICROMETRES};
use construct_styles::{
    FIRST_USER_FILL_ID, FillBody, FillId, FillKind, FillLength, FillPatternTable, LineFamily,
    LineStyles, Mark, ModelLength, PaperLength, StyleError,
};

fn paper(units: i64) -> PaperLength {
    PaperLength::from_units(units).unwrap()
}

fn model(units: i64) -> ModelLength {
    ModelLength::from_units(units).unwrap()
}

/// A drafting family along `direction`, `offset` apart, no marks.
fn lines(direction: [i32; 2], offset: i64) -> LineFamily<PaperLength> {
    LineFamily {
        direction,
        origin: [paper(0), paper(0)],
        shift: paper(0),
        offset: paper(offset),
        marks: Vec::new(),
    }
}

#[test]
fn every_standard_file_is_a_sound_pattern() {
    assert_eq!(standard::failures(), &[] as &[String]);
    let table = FillPatternTable::default_metric();
    let all = table.patterns();
    // The starting set the job names: a solid fill, diagonal hatches, a crosshatch, concrete,
    // earth, insulation, brick and block courses, and tiles.
    for name in [
        "solid",
        "diagonal",
        "diagonal reverse",
        "crosshatch",
        "concrete",
        "earth",
        "insulation",
        "brick running",
        "block running",
        "tile 300",
        "tile 600",
    ] {
        assert!(
            table.by_name(name).is_some(),
            "{name} is in the standard set"
        );
    }
    let mut ids: Vec<u32> = all.iter().map(|p| p.id.0).collect();
    ids.dedup();
    assert_eq!(ids.len(), all.len(), "no ID is used twice");
    assert!(all.iter().all(|p| p.id.0 < FIRST_USER_FILL_ID));
    let mut names: Vec<&str> = all.iter().map(|p| p.name.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), all.len(), "no name is used twice");
    assert!(
        all.windows(2).all(|pair| pair[0].id < pair[1].id),
        "in order of ID"
    );
}

#[test]
fn the_two_kinds_are_told_apart() {
    let table = FillPatternTable::default_metric();
    let solid = table.by_name("solid").unwrap();
    assert!(solid.is_solid());
    assert_eq!(solid.kind(), FillKind::Drafting);
    assert_eq!(
        table.by_name("concrete").unwrap().kind(),
        FillKind::Drafting
    );
    assert!(!table.by_name("concrete").unwrap().is_solid());
    let brick = table.by_name("brick running").unwrap();
    assert_eq!(brick.kind(), FillKind::Model);
    assert_eq!(brick.family_count(), 2);
    assert!(table.names(FillKind::Model).contains(&"brick running"));
    assert!(!table.names(FillKind::Drafting).contains(&"brick running"));
    assert!(!table.names(FillKind::Model).contains(&"concrete"));
}

#[test]
fn brick_courses_are_real_lengths_held_in_grid_steps() {
    let table = FillPatternTable::default_metric();
    let FillBody::Model(families) = &table.by_name("brick running").unwrap().body else {
        panic!("brick running is a model pattern");
    };
    // 75 mm courses, 112.5 mm between joint lines, joints 75 mm long: all whole grid steps.
    assert_eq!(families[0].offset.length(), Length::from_mm(75));
    assert_eq!(families[1].offset.units(), 720_000);
    assert_eq!(families[1].offset.length().steps(), 112 * 6400 + 3200);
    assert_eq!(families[1].shift.length(), Length::from_mm(75));
    assert_eq!(families[1].cycle(), 960_000);
}

#[test]
fn a_family_says_where_its_lines_are_exactly() {
    // 0 degrees: the offset apart across, the cross step is the offset.
    assert_eq!(lines([1, 0], 1500).cross_step().unwrap(), 1500);
    // 90 degrees: the run axis is y, the lines are x apart, a step the other way round.
    assert_eq!(lines([0, 1], 1500).cross_step().unwrap(), -1500);
    // 45 degrees: y = x + k offset.
    assert_eq!(lines([1, 1], 1500).cross_step().unwrap(), 1500);
    let mut slanted = lines([2, 1], 1000);
    slanted.shift = paper(500);
    assert_eq!(slanted.cross_step().unwrap(), 2 * 1000 - 500);
}

#[test]
fn a_family_that_cannot_be_drawn_is_refused_in_words() {
    let bad = |family: LineFamily<PaperLength>| match family.check() {
        Err(StyleError::BadFillFamily(why)) => why,
        other => panic!("expected a refusal, got {other:?}"),
    };
    assert!(bad(lines([0, 0], 1000)).contains("no length"));
    assert!(bad(lines([2, 2], 1000)).contains("common factor"));
    assert!(bad(lines([-1, 0], 1000)).contains("turn it round"));
    assert!(bad(lines([0, -1], 1000)).contains("turn it round"));
    assert!(bad(lines([2_000_000, 1], 1000)).contains("1,000,000"));
    assert!(bad(lines([1, 0], 0)).contains("lie on one another"));
    // Lines whose offset and shift cancel across the slope lie on one another too.
    let mut cancels = lines([1, 1], 500);
    cancels.shift = paper(500);
    assert!(bad(cancels).contains("lie on one another"));
    let mut gaps = lines([1, 0], 1000);
    gaps.marks = vec![Mark::Gap(paper(500))];
    assert!(bad(gaps).contains("draw nothing"));
    let mut dots = lines([1, 0], 1000);
    dots.marks = vec![Mark::Dot, Mark::Dot];
    assert!(bad(dots).contains("no length"));
    let mut many = lines([1, 0], 1000);
    many.marks = vec![Mark::Dash(paper(10)); 33];
    assert!(bad(many).contains("too many"));
    // And a dashed or dotted family is fine.
    let mut fine = lines([1, 0], 1000);
    fine.marks = vec![Mark::Dash(paper(3000)), Mark::Gap(paper(1000)), Mark::Dot];
    fine.check().unwrap();
    assert_eq!(fine.cycle(), 4000);
}

#[test]
fn lengths_beyond_what_is_stored_are_refused() {
    assert!(PaperLength::from_units(MOST_PAPER_MICROMETRES).is_ok());
    assert!(PaperLength::from_units(-MOST_PAPER_MICROMETRES).is_ok());
    assert!(PaperLength::from_units(MOST_PAPER_MICROMETRES + 1).is_err());
    assert!(ModelLength::from_units(MOST_MODEL_STEPS).is_ok());
    assert!(ModelLength::from_units(-MOST_MODEL_STEPS - 1).is_err());
    assert_eq!(
        PaperLength::from_units(i64::MIN),
        Err(StyleError::BadFillLength { units: i64::MIN })
    );
}

#[test]
fn a_project_adds_changes_and_removes_its_own() {
    let table = FillPatternTable::default_metric();
    assert_eq!(table.next_id(), FillId(FIRST_USER_FILL_ID));
    let body = FillBody::Drafting(vec![lines([1, 1], -2500)]);
    let (one, id) = table.with_pattern("screed", 1, body.clone()).unwrap();
    assert_eq!(id, FillId(FIRST_USER_FILL_ID));
    assert_eq!(one.get(id).unwrap().name, "screed");
    assert_eq!(one.by_name("screed").unwrap().id, id);
    assert_eq!(one.next_id(), FillId(FIRST_USER_FILL_ID + 1));
    // The old table is as it was, and the standard set comes first.
    assert!(table.by_name("screed").is_none());
    let names: Vec<&str> = one.patterns().iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names.last(), Some(&"screed"));

    // A name in use, standard or own, is refused; so are bad names and pens.
    assert_eq!(
        one.with_pattern("screed", 1, body.clone()),
        Err(StyleError::DuplicateName)
    );
    assert_eq!(
        one.with_pattern("concrete", 1, body.clone()),
        Err(StyleError::DuplicateName)
    );
    assert_eq!(
        one.with_pattern(" x", 1, body.clone()),
        Err(StyleError::BadName)
    );
    assert_eq!(
        one.with_pattern("y", 0, body.clone()),
        Err(StyleError::NoSuchPen { pen: 0 })
    );
    // A model pattern needs a family; a drafting one may have none (the solid fill).
    assert!(matches!(
        one.with_pattern("empty", 1, FillBody::Model(Vec::new())),
        Err(StyleError::BadFillFamily(_))
    ));
    assert!(
        one.with_pattern("plain", 1, FillBody::Drafting(Vec::new()))
            .is_ok()
    );

    // Changing keeps the ID and the kind; the name may be its own again.
    let changed = one
        .with_changed(
            id,
            "screed",
            2,
            FillBody::Drafting(vec![lines([1, -1], 1000)]),
        )
        .unwrap();
    assert_eq!(changed.get(id).unwrap().pen, 2);
    assert_eq!(
        one.with_changed(
            id,
            "screed",
            1,
            FillBody::Model(vec![LineFamily {
                direction: [1, 0],
                origin: [model(0), model(0)],
                shift: model(0),
                offset: model(640_000),
                marks: Vec::new(),
            }])
        ),
        Err(StyleError::FillKindChanged)
    );
    assert_eq!(
        one.with_changed(id, "concrete", 1, body.clone()),
        Err(StyleError::DuplicateName)
    );
    assert_eq!(
        one.with_changed(FillId(5), "x", 1, body.clone()),
        Err(StyleError::BuiltIn { id: 5 })
    );
    assert_eq!(
        one.with_changed(FillId(5000), "x", 1, body),
        Err(StyleError::NoSuchFill { id: 5000 })
    );

    // Removing frees the name but never the ID.
    let gone = one.without_pattern(id).unwrap();
    assert!(gone.by_name("screed").is_none());
    assert_eq!(gone.next_id(), FillId(FIRST_USER_FILL_ID + 1));
    assert_eq!(
        gone.without_pattern(FillId(1)),
        Err(StyleError::BuiltIn { id: 1 })
    );
    assert_eq!(
        gone.without_pattern(id),
        Err(StyleError::NoSuchFill { id: id.0 })
    );
}

#[test]
fn the_stored_form_is_one_spelling() {
    let table = FillPatternTable::default_metric();
    // The standard set is not stored: only the project's own.
    assert_eq!(
        table.to_bytes().unwrap(),
        br#"{"format":1,"next_id":1000,"patterns":[]}"#
    );
    let mut dashed = lines([1, 0], 2000);
    dashed.marks = vec![Mark::Dash(paper(3000)), Mark::Gap(paper(1000)), Mark::Dot];
    let (one, _) = table
        .with_pattern("dashed courses", 3, FillBody::Drafting(vec![dashed]))
        .unwrap();
    let bytes = one.to_bytes().unwrap();
    assert_eq!(
        String::from_utf8(bytes.clone()).unwrap(),
        r#"{"format":1,"next_id":1001,"patterns":[{"id":1000,"name":"dashed courses","pen":3,"drafting":[{"direction":[1,0],"origin":[0,0],"shift":0,"offset":2000,"marks":[3000,-1000,0]}]}]}"#
    );
    assert_eq!(FillPatternTable::from_bytes(&bytes).unwrap(), one);
    // Model lengths are stored as whole grid steps.
    let (two, _) = one
        .with_pattern(
            "slates",
            1,
            FillBody::Model(vec![LineFamily {
                direction: [1, 0],
                origin: [model(0), model(0)],
                shift: model(0),
                offset: model(Length::from_mm(250).steps()),
                marks: vec![],
            }]),
        )
        .unwrap();
    let text = String::from_utf8(two.to_bytes().unwrap()).unwrap();
    assert!(text.contains(
        r#""model":[{"direction":[1,0],"origin":[0,0],"shift":0,"offset":1600000,"marks":[]}]"#
    ));
    assert_eq!(FillPatternTable::from_bytes(text.as_bytes()).unwrap(), two);
}

#[test]
fn a_stored_table_that_breaks_a_rule_is_refused() {
    let read = |text: &str| FillPatternTable::from_bytes(text.as_bytes());
    assert!(matches!(read("nonsense"), Err(StyleError::Format(_))));
    assert_eq!(
        read(r#"{"format":2,"next_id":1000,"patterns":[]}"#),
        Err(StyleError::Version { found: 2 })
    );
    // Valid data spelt another way.
    assert_eq!(
        read(r#"{"format":1,"next_id":1000,"patterns":[] }"#),
        Err(StyleError::NotCanonical)
    );
    let one = |extra: &str| format!(r#"{{"format":1,"next_id":1002,"patterns":[{extra}]}}"#);
    let pat = |id: u32, name: &str, body: &str| {
        format!(r#"{{"id":{id},"name":"{name}","pen":1,{body}}}"#)
    };
    let solid = r#""drafting":[]"#;
    // An ID below the first user ID, out of order, or at or past next_id.
    assert_eq!(
        read(&one(&pat(500, "a", solid))),
        Err(StyleError::PatternsNotAscending)
    );
    assert_eq!(
        read(&one(&format!(
            "{},{}",
            pat(1001, "a", solid),
            pat(1000, "b", solid)
        ))),
        Err(StyleError::PatternsNotAscending)
    );
    assert_eq!(
        read(&one(&pat(1002, "a", solid))),
        Err(StyleError::PatternsNotAscending)
    );
    // The same name twice.
    assert_eq!(
        read(&one(&format!(
            "{},{}",
            pat(1000, "a", solid),
            pat(1001, "a", solid)
        ))),
        Err(StyleError::DuplicateName)
    );
    // Families under neither key, or both, or a family that cannot be drawn, or one too long.
    assert!(matches!(
        read(&one(&pat(1000, "a", r#""pen2":0"#))),
        Err(StyleError::Format(_))
    ));
    assert!(matches!(
        read(&one(&pat(1000, "a", r#""drafting":[],"model":[]"#))),
        Err(StyleError::Format(_))
    ));
    assert!(matches!(
        read(&one(&pat(
            1000,
            "a",
            r#""drafting":[{"direction":[2,2],"origin":[0,0],"shift":0,"offset":1,"marks":[]}]"#
        ))),
        Err(StyleError::Format(_))
    ));
    assert!(matches!(
        read(&one(&pat(
            1000,
            "a",
            r#""drafting":[{"direction":[1,0],"origin":[0,0],"shift":0,"offset":2000000,"marks":[]}]"#
        ))),
        Err(StyleError::Format(_))
    ));
}

/// Standard pattern files that are repeated, unreadable or out of range are named, never left out
/// without a word (`build.rs` stops the build on the first two kinds; this is what the reader says
/// of whatever reaches it).
#[test]
fn a_standard_set_with_a_repeated_or_unreadable_file_names_each_fault() {
    let good = r#"{"id": 1, "name": "a", "pen": 1, "drafting": []}"#;
    assert_eq!(
        standard::failures_of(&[("a.json", good)]),
        Vec::<String>::new()
    );
    let same_id = r#"{"id": 1, "name": "b", "pen": 1, "drafting": []}"#;
    let same_name = r#"{"id": 2, "name": "a", "pen": 1, "drafting": []}"#;
    let faults = standard::failures_of(&[
        ("a.json", good),
        ("b.json", same_id),
        ("c.json", same_name),
        ("d.json", "not json"),
        (
            "e.json",
            r#"{"id": 1000, "name": "e", "pen": 1, "drafting": []}"#,
        ),
    ]);
    assert_eq!(faults.len(), 4, "{faults:?}");
    assert!(
        faults[0].starts_with("b.json") && faults[0].contains("ID 1"),
        "{faults:?}"
    );
    assert!(
        faults[1].starts_with("c.json") && faults[1].contains("\"a\""),
        "{faults:?}"
    );
    assert!(faults[2].starts_with("d.json"), "{faults:?}");
    assert!(
        faults[3].starts_with("e.json") && faults[3].contains("1 to 999"),
        "{faults:?}"
    );
}

/// A pattern's pen is checked against the project's pen table, not only as not zero: the standard
/// set prints with pens the default table has, and a pattern of the project's own with a pen it
/// has not is refused by name.
#[test]
fn a_fill_pattern_s_pen_must_be_in_the_pen_table() {
    let pens = LineStyles::default_metric().model_pens;
    let table = FillPatternTable::default_metric();
    assert_eq!(table.check(&pens), Ok(()));
    let body = FillBody::Drafting(vec![lines([1, 0], 1000)]);
    // Pen 99 passes the pattern's own check (it is not zero), and is caught against the pens.
    let (own, _) = table.with_pattern("ghost pen", 99, body.clone()).unwrap();
    assert_eq!(
        own.check(&pens),
        Err(StyleError::NoSuchFillPen {
            name: "ghost pen".to_owned(),
            pen: 99
        })
    );
    let (fine, _) = table.with_pattern("pen two", 2, body).unwrap();
    assert_eq!(fine.check(&pens), Ok(()));
}
