//! Beams as data: sections and types, the stored text, the record and its recipe, ends on grids
//! that follow the grids, the recipe filled for the builders, ends let go of deleted grids, and
//! quantities and the read-only parameters. Every number below is worked by hand in the comment
//! above it (one millimetre is 6,400 steps).

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_beams::{
    AREA, BEAM_KIND, Beam, BeamError, BeamSection, BeamSpec, End, LENGTH, Line, MASS, OWNER,
    VOLUME, beam_of, beam_record, default_beam_types, default_beams, filled_by_type, filled_line,
    finish, grids_read, is_beam, is_beam_recipe, kept, line_of, meets_read, new_beam_type,
    profile_of, quantities, read_only, reads_section, released, released_from, section_of, spec_of,
    with_beam, with_spec,
};
use construct_categories::{BEAMS, CategoryTable, FLOORS};
use construct_grids::{Datums, Grid, Point, Shape};
use construct_levels::Tie;
use construct_materials::{MaterialId, Materials};
use construct_model::element::Placement;
use construct_model::geometry::Recipe;
use construct_params::{Area, Length, Value, Volume};
use construct_profiles::{PROFILES_ARG, ProfileError};
use construct_types::{ElementType, SystemData};
use kit_core::Id;
use serde_json::{Value as Json, json};

const MM: i64 = 6_400;

fn id(text: &str) -> Id {
    Id::parse(text).unwrap()
}

fn mm(mm: i64) -> Length {
    Length::checked_from_mm(mm).unwrap()
}

fn concrete() -> MaterialId {
    MaterialId::parse("concrete-regular").unwrap()
}

fn rect_300x600() -> BeamSpec {
    BeamSpec {
        section: BeamSection::rectangle(mm(300), mm(600)).unwrap(),
        material: concrete(),
    }
}

fn line(x0: i64, y0: i64, x1: i64, y1: i64) -> Shape {
    Shape::line(Point::new(mm(x0), mm(y0)), Point::new(mm(x1), mm(y1))).unwrap()
}

/// A 3 by 2 grid: vertical lines `g1`, `g2`, `g3` at x = 0, 6000 and 12000 mm, horizontal lines
/// `ga` and `gb` at y = 0 and 5000 mm, each running 1 m past the last crossing.
fn grid_3_by_2() -> Datums {
    let mut datums = Datums::new();
    for (name, x) in [("g1", 0), ("g2", 6000), ("g3", 12000)] {
        datums
            .add_grid(Grid::new(id(name), name, line(x, -1000, x, 6000)).unwrap())
            .unwrap();
    }
    for (name, y) in [("ga", 0), ("gb", 5000)] {
        datums
            .add_grid(Grid::new(id(name), name, line(-1000, y, 13000, y)).unwrap())
            .unwrap();
    }
    datums
}

fn on(first: &str, second: &str) -> End {
    End::Grids {
        first: id(first),
        second: id(second),
        cross: 0,
    }
}

fn base() -> Tie {
    Tie {
        level: id("L-1"),
        offset: mm(-50),
    }
}

fn along_ga() -> Beam {
    Beam {
        start: on("g1", "ga"),
        end: on("g2", "ga"),
        rise: mm(0),
    }
}

#[test]
fn the_default_types_are_three_rectangles_of_our_own() {
    let defaults = default_beams().unwrap();
    let ids: Vec<&str> = defaults.iter().map(|d| d.id).collect();
    assert_eq!(
        ids,
        [
            "beam-concrete-300x600",
            "beam-concrete-400x800",
            "beam-timber-90x290"
        ]
    );
    assert_eq!(defaults[0].spec, rect_300x600());
    let types = default_beam_types(&CategoryTable::new()).unwrap();
    assert_eq!(types.len(), 3);
    for (ty, default) in types.iter().zip(&defaults) {
        assert_eq!(ty.category(), BEAMS);
        assert_eq!(ty.name(), default.name);
        assert_eq!(spec_of(ty).unwrap(), default.spec);
    }
}

// The type's text: one spelling, fields in order, lengths as stored text.
#[test]
fn a_types_text_has_one_spelling() {
    let text = rect_300x600().to_text().unwrap();
    assert_eq!(
        text,
        format!(
            r#"{{"version":1,"section":{{"shape":"rectangle","width":"length:q0:{}","depth":"length:q0:{}"}},"material":"concrete-regular"}}"#,
            300 * MM,
            600 * MM
        )
    );
    assert_eq!(BeamSpec::from_text(&text).unwrap(), rect_300x600());
    let profiled = BeamSpec {
        section: BeamSection::Profile(id("i-200x400")),
        material: MaterialId::parse("steel-aisi-1025").unwrap(),
    };
    let text = profiled.to_text().unwrap();
    assert_eq!(
        text,
        r#"{"version":1,"section":{"shape":"profile","profile":"i-200x400"},"material":"steel-aisi-1025"}"#
    );
    assert_eq!(BeamSpec::from_text(&text).unwrap(), profiled);
}

#[test]
fn a_types_text_in_another_spelling_or_version_is_refused() {
    let text = rect_300x600().to_text().unwrap();
    for bad in [
        text.replace(r#""version":1"#, r#""version":2"#),
        text.replace(',', ", "),
        text.replace(r#""material""#, r#""colour":"red","material""#),
        text.replace("rectangle", "square"),
        text.replace(&format!("length:q0:{}", 300 * MM), "300 mm"),
    ] {
        assert!(
            matches!(BeamSpec::from_text(&bad), Err(BeamError::Malformed(_))),
            "{bad}"
        );
    }
}

// A rectangle's sizes are construct-profiles' rectangle's: an odd number of steps does not halve.
#[test]
fn a_rectangle_is_checked_as_construct_profiles_checks_one() {
    let odd = Length::from_steps(300 * MM + 1);
    assert!(matches!(
        BeamSection::rectangle(odd, mm(600)),
        Err(BeamError::Profile(ProfileError::OddSteps { .. }))
    ));
    assert!(matches!(
        BeamSection::rectangle(mm(300), mm(2001)),
        Err(BeamError::Profile(ProfileError::TooLarge { .. }))
    ));
    let text = rect_300x600()
        .to_text()
        .unwrap()
        .replace(&format!("{}", 300 * MM), &format!("{}", 300 * MM + 1));
    assert!(matches!(
        BeamSpec::from_text(&text),
        Err(BeamError::Profile(ProfileError::OddSteps { .. }))
    ));
}

#[test]
fn a_beam_type_is_of_the_beams_category_with_its_block() {
    let table = CategoryTable::new();
    let ty = new_beam_type(id("bt-1"), "Beam 1", &rect_300x600(), &table).unwrap();
    assert_eq!(ty.system().unwrap().owner(), OWNER);
    assert_eq!(spec_of(&ty).unwrap(), rect_300x600());
    let floor = ElementType::new(id("ft-1"), "Floor", FLOORS, &table).unwrap();
    assert_eq!(
        with_spec(floor.clone(), &rect_300x600()).unwrap_err(),
        BeamError::NotABeamType { category: FLOORS }
    );
    assert_eq!(spec_of(&floor).unwrap_err().code(), "BadBeamType");
    let bare = ElementType::new(id("bt-2"), "Bare", BEAMS, &table).unwrap();
    assert_eq!(
        spec_of(&bare).unwrap_err(),
        BeamError::NoBeamSection { ty: id("bt-2") }
    );
    let other = bare.with_system(SystemData::new("column", "{}").unwrap());
    assert_eq!(
        spec_of(&other).unwrap_err(),
        BeamError::NoBeamSection { ty: id("bt-2") }
    );
}

// The record: kind beam, level 0, the ends in the recipe, the base tie and the type in props.
#[test]
fn a_beams_record_reads_back_as_written() {
    let record = beam_record(
        &id("B-1"),
        &id("DOC-1"),
        "B-1",
        &id("bt-1"),
        &base(),
        &along_ga(),
    );
    assert_eq!(record.kind, BEAM_KIND);
    assert_eq!(record.level, 0);
    assert_eq!(record.props["@category"], BEAMS.0.to_string());
    assert_eq!(record.props["@type"], "bt-1");
    assert_eq!(record.props["@level"], "L-1");
    assert_eq!(
        record.props["@level.offset"],
        Value::Length(mm(-50)).stored()
    );
    assert_eq!(
        record.recipe.args["start"],
        json!({"grids": ["g1", "ga"], "cross": 0})
    );
    assert_eq!(record.recipe.args["rise"], json!("length:q0:0"));
    assert_eq!(record.recipe.args["section"], json!({"type": "section"}));
    assert_eq!(record.recipe.args.len(), 4);
    assert!(is_beam(&record));
    assert!(reads_section(&record.recipe));
    assert_eq!(beam_of(&record).unwrap(), along_ga());
    let sloped = Beam {
        start: End::Point {
            x: mm(100),
            y: mm(-200),
        },
        rise: mm(450),
        ..along_ga()
    };
    let changed = with_beam(record.clone(), &sloped).unwrap();
    assert_eq!(beam_of(&changed).unwrap(), sloped);
    assert_eq!(changed.props, record.props);
    assert_eq!(
        changed.recipe.args["start"],
        json!({"point": [format!("length:q0:{}", 100 * MM), format!("length:q0:{}", -200 * MM)]})
    );
}

#[test]
fn a_record_not_as_a_beam_is_written_is_refused() {
    let record = beam_record(
        &id("B-1"),
        &id("DOC-1"),
        "B-1",
        &id("bt-1"),
        &base(),
        &along_ga(),
    );
    let mut placed = record.clone();
    placed.placement = Placement { x: 1, y: 0, z: 0 };
    assert!(matches!(beam_of(&placed), Err(BeamError::NotABeam(_))));
    let mut extra = record.clone();
    extra
        .recipe
        .args
        .insert("turn".to_owned(), json!("angle:0"));
    assert!(matches!(beam_of(&extra), Err(BeamError::NotABeam(_))));
    let mut bad_rise = record.clone();
    bad_rise.recipe.args.insert("rise".to_owned(), json!("450"));
    assert!(matches!(beam_of(&bad_rise), Err(BeamError::NotABeam(_))));
    let mut bad_end = record.clone();
    bad_end
        .recipe
        .args
        .insert("end".to_owned(), json!({"grids": ["g1"], "cross": 0}));
    assert!(matches!(beam_of(&bad_end), Err(BeamError::NotABeam(_))));
    let mut other = record.clone();
    other.kind = "column".to_owned();
    assert!(matches!(beam_of(&other), Err(BeamError::NotABeam(_))));
    assert!(!is_beam(&other));
    assert!(matches!(
        with_beam(other, &along_ga()),
        Err(BeamError::NotABeam(_))
    ));
}

// A recipe is a beam's only of this crate's owner, op and version, each checked alone; it reads
// its type's section only when it is a beam's with `{"type":"section"}`; and a length in version
// 1's spelling (`length:450`, whole millimetres) reads as a length but is not its one spelling.
#[test]
fn a_recipe_is_a_beams_only_as_this_crate_writes_it() {
    let record = beam_record(
        &id("B-1"),
        &id("DOC-1"),
        "B-1",
        &id("bt-1"),
        &base(),
        &along_ga(),
    );
    let datums = grid_3_by_2();
    assert!(is_beam_recipe(&record.recipe));
    assert!(reads_section(&record.recipe));
    line_of(&record.recipe, &datums).unwrap();
    let changes: [fn(&mut Recipe); 3] = [
        |r| r.owner = "someone".to_owned(),
        |r| r.op = "column".to_owned(),
        |r| r.op_version = 2,
    ];
    for (n, change) in changes.into_iter().enumerate() {
        let mut recipe = record.recipe.clone();
        change(&mut recipe);
        assert_eq!(is_beam_recipe(&recipe), n == 2, "change {n}");
        assert_eq!(reads_section(&recipe), n == 2, "change {n}");
        assert!(
            matches!(line_of(&recipe, &datums), Err(BeamError::NotABeam(_))),
            "change {n}"
        );
    }
    let mut other_section = record.recipe.clone();
    other_section
        .args
        .insert("section".to_owned(), json!({"type": "other"}));
    assert!(is_beam_recipe(&other_section));
    assert!(!reads_section(&other_section));
    let mut old_rise = record.recipe.clone();
    old_rise.args.insert("rise".to_owned(), json!("length:450"));
    assert!(matches!(
        line_of(&old_rise, &datums),
        Err(BeamError::NotABeam(_))
    ));
}

// Filled by its type: the section as the type holds it and the material; a profile section asks
// for its profile under `profiles`.
#[test]
fn a_recipe_is_filled_by_its_type() {
    let record = beam_record(
        &id("B-1"),
        &id("DOC-1"),
        "B-1",
        &id("bt-1"),
        &base(),
        &along_ga(),
    );
    let filled = filled_by_type(&record.recipe, &rect_300x600());
    assert_eq!(
        filled.args["section"],
        json!({"shape": "rectangle", "width": format!("length:q0:{}", 300 * MM), "depth": format!("length:q0:{}", 600 * MM)})
    );
    assert_eq!(filled.args["material"], json!("concrete-regular"));
    assert!(!filled.args.contains_key(PROFILES_ARG));
    assert_eq!(section_of(&filled).unwrap(), rect_300x600().section);
    assert_eq!(profile_of(&filled).unwrap().width(), mm(300));
    // Filled once, it reads no type again.
    assert_eq!(filled_by_type(&filled, &rect_300x600()), filled);
    let profiled = BeamSpec {
        section: BeamSection::Profile(id("i-200x400")),
        material: concrete(),
    };
    let filled = filled_by_type(&record.recipe, &profiled);
    assert_eq!(filled.args[PROFILES_ARG], json!({"i-200x400": null}));
    assert!(matches!(
        profile_of(&filled),
        Err(BeamError::Profile(ProfileError::Missing(_)))
    ));
    assert!(matches!(
        section_of(&record.recipe),
        Err(BeamError::NotABeam(_))
    ));
}

// Its line follows the grids: g1 x ga is (0, 0), g2 x ga is (6000, 0) mm.
#[test]
fn a_beams_line_is_where_its_grids_cross_now() {
    let record = beam_record(
        &id("B-1"),
        &id("DOC-1"),
        "B-1",
        &id("bt-1"),
        &base(),
        &along_ga(),
    );
    let datums = grid_3_by_2();
    let l = line_of(&record.recipe, &datums).unwrap();
    assert_eq!(
        l,
        Line {
            start: [0, 0, 0],
            end: [6000 * MM, 0, 0]
        }
    );
    // Move g2 to x = 7000: the end follows.
    let mut moved = Datums::new();
    for (name, x) in [("g1", 0), ("g2", 7000)] {
        moved
            .add_grid(Grid::new(id(name), name, line(x, -1000, x, 6000)).unwrap())
            .unwrap();
    }
    moved
        .add_grid(Grid::new(id("ga"), "ga", line(-1000, 0, 13000, 0)).unwrap())
        .unwrap();
    assert_eq!(
        line_of(&record.recipe, &moved).unwrap().end,
        [7000 * MM, 0, 0]
    );
    // A rise is the end's height above the start.
    let rising = Beam {
        rise: mm(300),
        ..along_ga()
    };
    let rising = beam_record(
        &id("B-2"),
        &id("DOC-1"),
        "B-2",
        &id("bt-1"),
        &base(),
        &rising,
    );
    assert_eq!(
        line_of(&rising.recipe, &datums).unwrap().end,
        [6000 * MM, 0, 300 * MM]
    );
}

#[test]
fn an_end_on_grids_that_do_not_cross_is_refused() {
    let parallel = Beam {
        end: on("g1", "g2"),
        ..along_ga()
    };
    let record = beam_record(
        &id("B-1"),
        &id("DOC-1"),
        "B-1",
        &id("bt-1"),
        &base(),
        &parallel,
    );
    let refused = line_of(&record.recipe, &grid_3_by_2()).unwrap_err();
    assert_eq!(
        refused,
        BeamError::NoCrossing {
            first: id("g1"),
            second: id("g2")
        }
    );
    assert_eq!(refused.code(), "BadGrid");
    let second = Beam {
        end: End::Grids {
            first: id("g2"),
            second: id("ga"),
            cross: 1,
        },
        ..along_ga()
    };
    let record = beam_record(
        &id("B-1"),
        &id("DOC-1"),
        "B-1",
        &id("bt-1"),
        &base(),
        &second,
    );
    assert_eq!(
        line_of(&record.recipe, &grid_3_by_2()).unwrap_err(),
        BeamError::NoSuchCrossing {
            first: id("g2"),
            second: id("ga"),
            wanted: 1,
            found: 1
        }
    );
    // Both ends on one crossing: no run.
    let none = Beam {
        end: on("ga", "g1"),
        ..along_ga()
    };
    let record = beam_record(&id("B-1"), &id("DOC-1"), "B-1", &id("bt-1"), &base(), &none);
    assert_eq!(
        line_of(&record.recipe, &grid_3_by_2()).unwrap_err(),
        BeamError::NoRun
    );
}

// What the builders take: the line, the section, the material, the grids and what it met.
#[test]
fn the_finished_recipe_holds_only_what_the_builders_take() {
    let record = beam_record(
        &id("B-1"),
        &id("DOC-1"),
        "B-1",
        &id("bt-1"),
        &base(),
        &along_ga(),
    );
    let filled = filled_by_type(&record.recipe, &rect_300x600());
    let l = Line {
        start: [200 * MM, 0, 0],
        end: [5800 * MM, 0, 0],
    };
    let done = finish(
        &filled,
        &l,
        &[id("C-2"), id("C-1"), id("C-2")],
        &[id("gb"), id("g1")],
    )
    .unwrap();
    let keys: Vec<&str> = done.args.keys().map(String::as_str).collect();
    assert_eq!(keys, ["grids", "line", "material", "meets", "section"]);
    assert_eq!(
        done.args["line"],
        json!([[200 * MM, 0, 0], [5800 * MM, 0, 0]])
    );
    assert_eq!(done.args["grids"], json!(["g1", "g2", "ga", "gb"]));
    assert_eq!(done.args["meets"], json!(["C-1", "C-2"]));
    assert_eq!(filled_line(&done).unwrap(), l);
    assert_eq!(
        grids_read(&done),
        vec![id("g1"), id("g2"), id("ga"), id("gb")]
    );
    assert_eq!(
        grids_read(&record.recipe),
        vec![id("g1"), id("g2"), id("ga")]
    );
    assert_eq!(meets_read(&done), vec![id("C-1"), id("C-2")]);
    assert_eq!(meets_read(&record.recipe), Vec::<Id>::new());
    // A profile section keeps the profiles it was handed.
    let profiled = BeamSpec {
        section: BeamSection::Profile(id("i-200x400")),
        material: concrete(),
    };
    let filled = filled_by_type(&record.recipe, &profiled);
    let done = finish(&filled, &l, &[], &[]).unwrap();
    assert_eq!(done.args[PROFILES_ARG], json!({"i-200x400": null}));
    assert_eq!(done.args["meets"], json!([]));
    // Not filled by its type: refused.
    assert!(matches!(
        finish(&record.recipe, &l, &[], &[]),
        Err(BeamError::NotABeam(_))
    ));
    let mut broken = done.clone();
    broken.args.insert("line".to_owned(), json!([[0, 0, 0]]));
    assert!(matches!(filled_line(&broken), Err(BeamError::NotABeam(_))));
    broken
        .args
        .insert("line".to_owned(), json!([[0, 0, 0], [0, 0, 9]]));
    assert_eq!(filled_line(&broken).unwrap_err(), BeamError::NoRun);
    assert_eq!(grids_read(&json_recipe()), Vec::<Id>::new());
}

fn json_recipe() -> construct_model::geometry::Recipe {
    construct_model::geometry::Recipe::construct("column", std::collections::BTreeMap::new())
}

// A grid deleted under its end: that end stands at its point, the other as it was, with a note.
#[test]
fn an_end_let_go_of_a_deleted_grid_keeps_its_place() {
    let record = beam_record(
        &id("B-1"),
        &id("DOC-1"),
        "B-1",
        &id("bt-1"),
        &base(),
        &along_ga(),
    );
    let let_go = released(record, [None, Some([6000 * MM, 0])], "grid 2").unwrap();
    let beam = beam_of(&let_go).unwrap();
    assert_eq!(beam.start, on("g1", "ga"));
    assert_eq!(
        beam.end,
        End::Point {
            x: mm(6000),
            y: mm(0)
        }
    );
    assert_eq!(released_from(&let_go), Some("grid 2"));
    let placed = kept(let_go);
    assert_eq!(released_from(&placed), None);
    assert_eq!(beam_of(&placed).unwrap(), beam);
}

// A 300 by 600 concrete beam cut to 5,600 mm: area 180,000 mm2, volume 1,008,000,000 mm3.
#[test]
fn quantities_are_worked_out_from_the_cut_line() {
    let library = Materials::default_metric();
    let profile = rect_300x600().section.profile(&json_recipe()).unwrap();
    let l = Line {
        start: [200 * MM, 0, 0],
        end: [5800 * MM, 0, 0],
    };
    let q = quantities(&l, &profile, &concrete(), &library).unwrap();
    assert_eq!(q.length, mm(5600));
    assert_eq!(q.area, Area::from_mm2(180_000));
    assert_eq!(q.volume, Volume::from_mm3(1_008_000_000));
    assert_eq!(
        q.mass_grams,
        Some(library.mass_grams(&concrete(), q.volume).unwrap())
    );
    let rows = read_only(&q).unwrap();
    let ids: Vec<String> = rows.iter().map(|(d, _)| d.id().to_string()).collect();
    assert_eq!(ids, [LENGTH, AREA, VOLUME, MASS]);
    assert_eq!(rows[0].1, Some(Value::Length(mm(5600))));
    assert_eq!(
        rows[2].1,
        Some(Value::Volume(Volume::from_mm3(1_008_000_000)))
    );
    // A material the library lacks has no mass.
    let unknown = MaterialId::parse("unobtainium").unwrap();
    let q = quantities(&l, &profile, &unknown, &library).unwrap();
    assert_eq!(q.mass_grams, None);
    assert_eq!(read_only(&q).unwrap()[3].1, None);
    let _: Json = json!(null);
}
