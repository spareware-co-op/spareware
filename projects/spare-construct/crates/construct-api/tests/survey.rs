//! The survey read (src/cloud/survey.rs): a file's kind worked out from its bytes, columns shown
//! until they are picked, every group listed, the kept groups put on the plan through the survey
//! point, and every refusal in words. Every file is written here; no project's survey is in the
//! repository.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]

use cadkit_core::{Document, Entity, LengthUnit, Point3};
use construct_api::cloud::survey::{
    Choices, FIRST_SKIPPED, GroupView, LineSkippedView, MOST_EDGE_SHOWN, MOST_PLACED, Middle,
    SkippedView, read,
};
use construct_dimensions::SurveyPoint;
use construct_grids::Point;
use construct_params::{Angle, Length};
use serde_json::{Map, Value};
use std::fmt::Write as _;

/// Grid steps in a millimetre and in a metre.
const MM: i64 = 6_400;
const M: i64 = 6_400_000;

/// The choices `pairs` name, as the page sends them.
fn choices(pairs: &[(&str, &str)]) -> Choices {
    let map: Map<String, Value> = pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), Value::String((*value).to_owned())))
        .collect();
    serde_json::from_value(Value::Object(map)).unwrap()
}

fn with(pairs: &[(&str, &str)], more: &[(&str, &str)]) -> Choices {
    let all: Vec<(&str, &str)> = pairs.iter().chain(more).copied().collect();
    choices(&all)
}

/// No survey point set: the model's origin reads north and east zero.
const fn origin() -> Option<&'static SurveyPoint> {
    None
}

fn group(name: &str, points: usize, lines: usize) -> GroupView {
    GroupView {
        name: name.to_owned(),
        points,
        lines,
    }
}

/// Point number, north, east, elevation and code, in metres: two ground shots, a tree, a line
/// whose north is not a length, under a header.
const CSV: &str = "P,N,E,Z,D\n1,100.0,200.0,10.5,GROUND\n2,110,200,11,GROUND\n3,100,210,12,TREE\n\
                   4,bad,1,1,GROUND\n";

const PICKED: [(&str, &str); 5] = [
    ("east", "3"),
    ("north", "2"),
    ("elevation", "4"),
    ("code", "5"),
    ("unit", "m"),
];

/// Columns are shown, how they are separated and the first rows, until east, north and elevation
/// are picked; then every group is listed with the lines skipped, and nothing is placed until
/// groups are kept.
#[test]
fn columns_are_shown_until_picked_then_listed_by_code() {
    let shown = read(CSV.as_bytes(), &Choices::default(), origin()).unwrap();
    assert_eq!(shown.kind, "columns");
    let peek = shown.peek.as_ref().unwrap();
    assert_eq!(peek.delimiter, "comma");
    assert_eq!(peek.rows.len(), 5);
    assert_eq!(peek.rows[1], ["1", "100.0", "200.0", "10.5", "GROUND"]);
    assert_eq!(shown.numbering, None);
    assert_eq!(shown.groups, []);
    assert_eq!((shown.skipped, shown.middle, shown.placed), (0, None, None));

    let listed = read(CSV.as_bytes(), &choices(&PICKED), origin()).unwrap();
    assert_eq!(listed.kind, "columns");
    assert_eq!(listed.peek, shown.peek);
    assert_eq!(listed.numbering, Some("line"));
    assert_eq!(listed.groups, [group("GROUND", 2, 0), group("TREE", 1, 0)]);
    assert_eq!(listed.skipped, 1);
    assert_eq!(
        listed.first_skipped,
        [SkippedView {
            line: 5,
            why: "column 2 is \"bad\", which does not read as a length".to_owned(),
        }]
    );
    assert_eq!(
        (listed.middle, listed.placed, listed.unplaced),
        (None, None, None)
    );

    // Without a column of codes, every point is one group.
    let all = read(CSV.as_bytes(), &choices(&PICKED[..4]), origin());
    assert_eq!(
        all.unwrap_err(),
        "Name the unit the file's lengths are in: mm, cm, m, km, in, ft, usft or mi."
    );
    let all = with(&PICKED[..3], &[("unit", "m")]);
    let all = read(CSV.as_bytes(), &all, origin()).unwrap();
    assert_eq!(all.groups, [group("Points", 3, 0)]);
    // Read in millimetres, the same digits are a thousandth of the length.
    let small = read(
        CSV.as_bytes(),
        &with(&PICKED[..4], &[("unit", "mm"), ("keep", "0")]),
        origin(),
    )
    .unwrap();
    assert_eq!(
        small.placed.unwrap().points[0],
        [200 * MM, 100 * MM, 10 * MM + MM / 2]
    );
    // The separator named over the one found: by semicolons each line is one value.
    let semicolons = with(&PICKED, &[("delimiter", "semicolon")]);
    assert_eq!(
        read(CSV.as_bytes(), &semicolons, origin()).unwrap_err(),
        "The file holds no point with an east, a north and an elevation."
    );
}

/// Kept groups, by their place in the list, are put on the plan through the survey point, a
/// group named twice kept once: each point at its east along x and its north along y from the
/// survey point's place, at its elevation, in the order a site holds them; with the middle of the
/// kept points in whole metres.
#[test]
fn kept_groups_are_placed_through_the_survey_point() {
    let ground = read(CSV.as_bytes(), &with(&PICKED, &[("keep", "0")]), origin()).unwrap();
    assert!(!ground.survey_set);
    let placed = ground.placed.unwrap();
    assert_eq!(
        placed.points,
        [[200 * M, 100 * M, 10_500 * MM], [200 * M, 110 * M, 11 * M]]
    );
    assert_eq!((placed.skipped, placed.first_skipped), (0, vec![]));
    assert_eq!(
        ground.middle,
        Some(Middle {
            north: 105,
            east: 200
        })
    );
    assert_eq!(ground.unplaced, None);
    // Listing is the same whatever is kept.
    assert_eq!(ground.groups, [group("GROUND", 2, 0), group("TREE", 1, 0)]);

    let both = read(
        CSV.as_bytes(),
        &with(&PICKED, &[("keep", "1, 0,1")]),
        origin(),
    )
    .unwrap();
    assert_eq!(
        both.placed.unwrap().points,
        [
            [200 * M, 100 * M, 10_500 * MM],
            [200 * M, 110 * M, 11 * M],
            [210 * M, 100 * M, 12 * M],
        ]
    );
    assert_eq!(
        both.middle,
        Some(Middle {
            north: 105,
            east: 205
        })
    );

    // A survey point at 1 m, 2 m in plan reading north 100 m and east 200 m.
    let set = SurveyPoint::new(
        Point::new(Length::from_steps(M), Length::from_steps(2 * M)),
        Length::from_steps(100 * M),
        Length::from_steps(200 * M),
        Angle::from_units(0),
    )
    .unwrap();
    let moved = read(CSV.as_bytes(), &with(&PICKED, &[("keep", "0")]), Some(&set)).unwrap();
    assert!(moved.survey_set);
    assert_eq!(
        moved.placed.unwrap().points,
        [[M, 2 * M, 10_500 * MM], [M, 12 * M, 11 * M]]
    );
}

/// A survey in its own far coordinates lands beyond the model's reach from a survey point at the
/// origin: nothing is placed, why is said, and the middle is given to put the survey point at;
/// put there, the points land round the model's origin. The middle is rounded to the nearest
/// metre, a half up.
#[test]
fn a_survey_beyond_reach_says_so_and_gives_its_middle() {
    let far = "N,E,Z\n5920000,1757000,12\n5920010.5,1757001,13\n5920001,1757020,14\n";
    let picked = [
        ("east", "2"),
        ("north", "1"),
        ("elevation", "3"),
        ("unit", "m"),
        ("keep", "0"),
    ];
    let beyond = read(far.as_bytes(), &choices(&picked), origin()).unwrap();
    assert_eq!(beyond.placed, None);
    assert_eq!(
        beyond.unplaced.as_deref(),
        Some(
            "No kept point lands within the model's reach from the survey point: put the survey \
             point near the survey's middle."
        )
    );
    // North from 5,920,000 to 5,920,010.5: halfway 5,920,005.25, to 5,920,005; east from
    // 1,757,000 to 1,757,020: 1,757,010.
    let middle = beyond.middle.unwrap();
    assert_eq!(
        middle,
        Middle {
            north: 5_920_005,
            east: 1_757_010
        }
    );
    let there = SurveyPoint::new(
        Point::new(Length::from_steps(0), Length::from_steps(0)),
        Length::from_steps(middle.north * M),
        Length::from_steps(middle.east * M),
        Angle::from_units(0),
    )
    .unwrap();
    let placed = read(far.as_bytes(), &choices(&picked), Some(&there))
        .unwrap()
        .placed
        .unwrap();
    assert_eq!(
        placed.points,
        [
            [-10 * M, -5 * M, 12 * M],
            [-9 * M, 5 * M + M / 2, 13 * M],
            [10 * M, -4 * M, 14 * M],
        ]
    );
    // A half metre goes up: north from 0.5 m to 1.5 m is halfway at 1 m; from 0 to 1 m, at 0.5 m,
    // goes to 1 m; from -1 m to 0, at -0.5 m, goes to 0.
    for (rows, north) in [
        ("0.5,0,0\n1.5,1,0\n", 1),
        ("0,0,0\n1,1,0\n", 1),
        ("-1,0,0\n0,1,0\n", 0),
    ] {
        let rows = format!("N,E,Z\n{rows}");
        let read_ = read(rows.as_bytes(), &choices(&picked), origin()).unwrap();
        assert_eq!(read_.middle.unwrap().north, north, "{rows}");
    }
}

/// A file starting with `<`, after any blank space, is read as `LandXML`, its points numbered by
/// their lines; one that is not `LandXML` is refused in construct-survey's words.
#[test]
fn landxml_is_read_by_its_first_mark() {
    let file = "\n  <LandXML><Units><Metric linearUnit=\"meter\"/></Units>\n\
                <CgPoints>\n<CgPoint name=\"1\" code=\"NS\">100 200 10</CgPoint>\n\
                <CgPoint name=\"2\" code=\"NS\">110 200 11</CgPoint>\n\
                <CgPoint name=\"3\" code=\"NS\">110 1x 11</CgPoint>\n</CgPoints></LandXML>";
    let read_ = read(file.as_bytes(), &Choices::default(), origin()).unwrap();
    assert_eq!(read_.kind, "landxml");
    assert_eq!((read_.peek, read_.drawn_in), (None, None));
    assert_eq!(read_.numbering, Some("line"));
    assert_eq!(read_.groups, [group("Coordinate points coded NS", 2, 0)]);
    assert_eq!(read_.skipped, 1);
    assert_eq!(read_.first_skipped[0].line, 6);
    let kept = read(file.as_bytes(), &choices(&[("keep", "0")]), origin()).unwrap();
    assert_eq!(
        kept.placed.unwrap().points,
        [[200 * M, 100 * M, 10 * M], [200 * M, 110 * M, 11 * M]]
    );
    assert_eq!(
        read(b"<gpx></gpx>", &Choices::default(), origin()).unwrap_err(),
        "The file is not LandXML: it starts with the element gpx."
    );
}

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(x, y, z)
}

fn dxf(unit: LengthUnit, entities: Vec<Entity>) -> Vec<u8> {
    let mut document = Document::new();
    document.units.unit = unit;
    document.model_space_mut().entities = entities;
    cadkit_dxf::write_bytes(&document, &cadkit_dxf::WriteOptions::default()).unwrap()
}

/// A DXF drawing is read in the unit it says, which the answer names, or the one the person
/// names; levels written as text are in metres unless the person names another unit; a drawing
/// that says no unit is refused until one is named. Its points are numbered by entity.
#[test]
fn a_drawing_is_read_in_its_own_unit_or_the_one_named() {
    let entities = || {
        vec![
            Entity::point(at(200.0, 100.0, 10.0)).on_layer("Ground"),
            Entity::line(at(200.0, 110.0, 11.0), at(210.0, 100.0, 12.0)).on_layer("Ground"),
            Entity::text(at(300.0, 300.0, 0.0), 1.0, "12.5").on_layer("Spot"),
        ]
    };
    let file = dxf(LengthUnit::Meter, entities());
    let read_ = read(&file, &Choices::default(), origin()).unwrap();
    assert_eq!(read_.kind, "drawing");
    assert_eq!(read_.drawn_in, Some("m"));
    assert_eq!(read_.numbering, Some("entity"));
    assert_eq!(
        read_.groups,
        [group("Ground", 3, 1), group("Spot: levels", 1, 0)]
    );
    let kept = read(&file, &choices(&[("keep", "0,1")]), origin()).unwrap();
    assert_eq!(
        kept.placed.unwrap().points,
        [
            [200 * M, 100 * M, 10 * M],
            [200 * M, 110 * M, 11 * M],
            [210 * M, 100 * M, 12 * M],
            [300 * M, 300 * M, 12_500 * MM],
        ]
    );
    let levels_in_mm = read(
        &file,
        &choices(&[("keep", "1"), ("levels", "mm")]),
        origin(),
    )
    .unwrap();
    assert_eq!(
        levels_in_mm.placed.unwrap().points,
        [[300 * M, 300 * M, 12 * MM + MM / 2]]
    );
    let named = read(&file, &choices(&[("unit", "mm"), ("keep", "0")]), origin()).unwrap();
    assert_eq!(named.drawn_in, Some("m"));
    assert_eq!(
        named.placed.unwrap().points[0],
        [200 * MM, 100 * MM, 10 * MM]
    );

    let unitless = dxf(LengthUnit::Unitless, entities());
    assert_eq!(
        read(&unitless, &Choices::default(), origin()).unwrap_err(),
        "The drawing does not say what unit it is drawn in: name it (mm, cm, m, km, in, ft, usft or mi)."
    );
    let named = read(&unitless, &choices(&[("unit", "m")]), origin()).unwrap();
    assert_eq!(named.drawn_in, None);
    assert_eq!(named.groups, read_.groups);
}

/// Every choice that cannot be followed, and every file that cannot be read, is refused in words
/// that name what to change.
#[test]
fn every_refusal_names_what_to_change() {
    let refused =
        |bytes: &[u8], pairs: &[(&str, &str)]| read(bytes, &choices(pairs), origin()).unwrap_err();
    let csv = CSV.as_bytes();
    let cases: Vec<(&[u8], Choices, &str)> = vec![
        (b"", Choices::default(), "The file is empty."),
        (
            b"hello\nworld\n",
            Choices::default(),
            "The file is not columns of values separated by commas, tabs, semicolons or spaces, \
             three or more to a line.",
        ),
        (
            csv,
            choices(&[("unit", "yards")]),
            "There is no unit yards for the lengths: name mm, cm, m, km, in, ft, usft or mi.",
        ),
        (
            csv,
            choices(&[("levels", "yd")]),
            "There is no unit yd for the levels: name mm, cm, m, km, in, ft, usft or mi.",
        ),
        (csv, choices(&[("east", "3")]), "Pick the north column."),
        (
            csv,
            choices(&[("east", "3"), ("north", "2")]),
            "Pick the elevation column.",
        ),
        (
            csv,
            choices(&[("north", "2"), ("elevation", "4")]),
            "Pick the east column.",
        ),
        (
            csv,
            with(&PICKED[1..], &[("east", "0")]),
            "The east column is a number from 1, not 0.",
        ),
        (
            csv,
            with(&PICKED[..4], &[("code", "x"), ("unit", "m")]),
            "The code column is a number from 1, not x.",
        ),
        (
            csv,
            with(&PICKED[1..], &[("east", "2")]),
            "East, north and elevation must be three different columns.",
        ),
        (
            csv,
            with(&PICKED, &[("delimiter", "pipe")]),
            "There is no separator pipe: name comma, tab, semicolon or spaces.",
        ),
        (
            csv,
            with(&PICKED, &[("keep", "2")]),
            "There is no group 2: the file has groups 0 to 1.",
        ),
        (
            csv,
            with(&PICKED, &[("keep", "0,a")]),
            "There is no group a: the file has groups 0 to 1.",
        ),
        (
            csv,
            with(&PICKED, &[("keep", " ")]),
            "Keep at least one group.",
        ),
    ];
    for (bytes, picked, words) in cases {
        assert_eq!(read(bytes, &picked, origin()).unwrap_err(), words);
    }
    assert_eq!(
        refused(b"AC1032 not a drawing", &[]).split(':').next(),
        Some("The drawing cannot be read")
    );
}

/// The lines skipped are all counted, the first [`FIRST_SKIPPED`] listed, in the whole file and in
/// the kept groups.
#[test]
fn skipped_lines_are_counted_and_the_first_listed() {
    let mut file = String::from("E,N,Z\n1,1,1\n2,1,1\n1,2,1\n");
    for n in 0..150 {
        writeln!(file, "x{n},1,1").unwrap();
    }
    let picked = [
        ("east", "1"),
        ("north", "2"),
        ("elevation", "3"),
        ("unit", "m"),
    ];
    let listed = read(file.as_bytes(), &choices(&picked), origin()).unwrap();
    assert_eq!(listed.skipped, 150);
    assert_eq!(listed.first_skipped.len(), FIRST_SKIPPED);
    assert_eq!(listed.first_skipped[0].line, 5);
    assert_eq!(
        listed.first_skipped[FIRST_SKIPPED - 1].line,
        4 + FIRST_SKIPPED
    );
    // Three points at one place, at three elevations: two left out on placing.
    let mut file = String::from("E,N,Z\n");
    for n in 0..150 {
        writeln!(file, "1,1,{n}").unwrap();
    }
    let kept = read(file.as_bytes(), &with(&picked, &[("keep", "0")]), origin()).unwrap();
    let placed = kept.placed.unwrap();
    assert_eq!(placed.points.len(), 1);
    assert_eq!(placed.skipped, 149);
    assert_eq!(placed.first_skipped.len(), FIRST_SKIPPED);
    assert_eq!(
        placed.first_skipped[0],
        SkippedView {
            line: 3,
            why: "its point stands where the point of line 2 does".to_owned(),
        }
    );
}

/// At most [`MOST_PLACED`] kept points are placed in one read: that many are, one more is refused
/// before any is placed.
#[test]
fn at_most_so_many_points_are_placed() {
    let side = 1_000;
    assert_eq!(side * side, MOST_PLACED);
    let mut file = String::with_capacity(MOST_PLACED * 12);
    for n in 0..MOST_PLACED {
        writeln!(file, "{} {} 0", n % side, n / side).unwrap();
    }
    let picked = [
        ("east", "1"),
        ("north", "2"),
        ("elevation", "3"),
        ("unit", "m"),
        ("keep", "0"),
    ];
    let most = read(file.as_bytes(), &choices(&picked), origin()).unwrap();
    assert_eq!(most.placed.unwrap().points.len(), MOST_PLACED);
    file.push_str("-1 -1 0\n");
    assert_eq!(
        read(file.as_bytes(), &choices(&picked), origin()).unwrap_err(),
        format!(
            "{} points are kept, and one read places at most {MOST_PLACED}: keep fewer groups.",
            MOST_PLACED + 1
        )
    );
}

/// A 10 m square of points 5 m apart with none at its middle, in metres, all at 1 m.
fn holed_square() -> String {
    let mut csv = String::from("P,N,E,Z,D\n");
    let mut k = 0;
    for north in [0, 5, 10] {
        for east in [0, 5, 10] {
            if (north, east) != (5, 5) {
                k += 1;
                writeln!(csv, "{k},{north},{east},1,GROUND").unwrap();
            }
        }
    }
    csv
}

/// With a longest side kept chosen, the answer holds the edge the site's ground would have
/// (construct-site's `kept_edge`, note CON-A17-F1-P4), each side with the ground on its left, in
/// order: the holed square keeps its four corner triangles at 8 m (the two across its middle have
/// a side of 10 m), so its edge is the square and the diamond between them; at 12 m every triangle
/// is kept and the edge is the square alone. Left out, there is none; out of range, refused in
/// construct-site's words.
#[test]
fn a_longest_side_kept_gives_the_edge_the_ground_would_have() {
    let csv = holed_square();
    let plain = read(csv.as_bytes(), &with(&PICKED, &[("keep", "0")]), origin()).unwrap();
    assert_eq!(plain.edge, None);
    let asked = |longest: &str| {
        read(
            csv.as_bytes(),
            &with(&PICKED, &[("keep", "0"), ("longest", longest)]),
            origin(),
        )
    };
    let p = |x: i64, y: i64| [x * M, y * M];
    let square = [
        [p(0, 0), p(5, 0)],
        [p(5, 0), p(10, 0)],
        [p(10, 0), p(10, 5)],
        [p(10, 5), p(10, 10)],
        [p(10, 10), p(5, 10)],
        [p(5, 10), p(0, 10)],
        [p(0, 10), p(0, 5)],
        [p(0, 5), p(0, 0)],
    ];
    let diamond = [
        [p(5, 0), p(0, 5)],
        [p(10, 5), p(5, 0)],
        [p(5, 10), p(10, 5)],
        [p(0, 5), p(5, 10)],
    ];
    let sorted = |sides: Vec<[[i64; 2]; 2]>| {
        let mut sides = sides;
        sides.sort_unstable();
        sides
    };
    let tight = asked("8 m").unwrap().edge.unwrap();
    assert_eq!(tight.count, 12);
    assert_eq!(tight.sides, sorted([&square[..], &diamond[..]].concat()));
    let loose = asked("12 m").unwrap().edge.unwrap();
    assert_eq!((loose.count, loose.sides), (8, sorted(square.to_vec())));
    assert_eq!(
        asked("5 mm").unwrap_err(),
        "a site's longest side kept is from 10 mm to 100000000 mm"
    );
    assert!(
        asked("far")
            .unwrap_err()
            .starts_with("Its longest side kept: ")
    );
}

/// An edge of more than so many sides is counted and not listed: 34,225 small triangles 10 m apart,
/// each kept alone at 2 m, are 102,675 sides.
#[test]
fn an_edge_of_too_many_sides_is_only_counted() {
    let mut csv = String::from("P,N,E,Z,D\n");
    let mut k = 0;
    for a in 0..185 {
        for b in 0..185 {
            for (north, east) in [(0, 0), (0, 1), (1, 0)] {
                k += 1;
                writeln!(csv, "{k},{},{},0,GROUND", a * 10 + north, b * 10 + east).unwrap();
            }
        }
    }
    let edge = read(
        csv.as_bytes(),
        &with(&PICKED, &[("keep", "0"), ("longest", "2 m")]),
        origin(),
    )
    .unwrap()
    .edge
    .unwrap();
    assert_eq!(edge.count, 102_675);
    assert!(edge.count > MOST_EDGE_SHOWN && edge.sides.is_empty());
}

/// A `LandXML` surface G of a kite, north, east and elevation in metres: A (0, 0), B (6, -2),
/// C (12, 0) and D (6, 2), all at 1 m, with the breaklines `lines` (each its `PntList3D`).
fn kite(lines: &[&str]) -> String {
    let mut xml = String::from(
        "<LandXML><Units><Metric linearUnit=\"meter\"/></Units><Surfaces><Surface name=\"G\">\
         <SourceData><Breaklines>",
    );
    for line in lines {
        write!(xml, "<Breakline><PntList3D>{line}</PntList3D></Breakline>").unwrap();
    }
    xml.push_str(
        "</Breaklines></SourceData><Definition><Pnts><P>0 0 1</P><P>-2 6 1</P><P>0 12 1</P>\
         <P>2 6 1</P></Pnts></Definition></Surface></Surfaces></LandXML>",
    );
    xml
}

/// The kept groups' breaklines are placed with their points, each segment between two of them,
/// and the edge the ground would have follows them: the kite's ground is triangles A B D and
/// B C D, every side under 10 m, its edge the kite's four sides; with the breakline A C its
/// triangles are A B C and A C D, each with a side of 12 m, so at 10 m none is kept and the edge
/// has no side, and at 13 m it is the kite again. A breakline crossing one placed before it is
/// left out, listed with its group, its number in the group and why.
#[test]
fn breaklines_are_placed_and_the_edge_follows_them() {
    let keep = |file: &str, more: &[(&str, &str)]| {
        read(file.as_bytes(), &with(&[("keep", "0")], more), origin()).unwrap()
    };
    let plain = kite(&[]);
    let along = kite(&["0 0 1 0 12 1", "-2 6 1 2 6 1"]);
    let placed = keep(&along, &[]).placed.unwrap();
    assert_eq!(placed.points.len(), 4);
    assert_eq!(placed.breaks, [[[0, 0], [12 * M, 0]]]);
    assert_eq!(placed.lines_skipped, 1);
    assert_eq!(
        placed.first_lines_skipped,
        [LineSkippedView {
            group: "G".to_owned(),
            breakline: 2,
            why: "the breakline from x 6000 mm, y -2000 mm to x 6000 mm, y 2000 mm crosses the \
                  breakline from x 0 mm, y 0 mm to x 12000 mm, y 0 mm: breaklines meet only at \
                  their corners"
                .to_owned(),
        }]
    );
    let none = keep(&plain, &[]).placed.unwrap();
    assert_eq!(none.breaks, Vec::<[[i64; 2]; 2]>::new());
    assert_eq!((none.lines_skipped, none.first_lines_skipped), (0, vec![]));
    let p = |x: i64, y: i64| [x * M, y * M];
    let sides = vec![
        [p(0, 0), p(6, -2)],
        [p(6, -2), p(12, 0)],
        [p(6, 2), p(0, 0)],
        [p(12, 0), p(6, 2)],
    ];
    let edge = |file: &str, longest: &str| keep(file, &[("longest", longest)]).edge.unwrap();
    let free = edge(&plain, "10 m");
    assert_eq!((free.count, free.sides), (4, sides.clone()));
    let followed = edge(&along, "10 m");
    assert_eq!((followed.count, followed.sides), (0, vec![]));
    let loose = edge(&along, "13 m");
    assert_eq!((loose.count, loose.sides), (4, sides));
}

/// More than so many breakline corners are refused before they are placed; so many are placed.
/// Every corner here stands at one place, so there is no segment to check.
#[test]
fn at_most_so_many_breakline_corners_are_placed() {
    let file = |corners: usize| {
        let mut xml = String::with_capacity(corners * 6 + 300);
        xml.push_str(
            "<LandXML><Units><Metric linearUnit=\"meter\"/></Units><Surfaces><Surface name=\"G\">\
             <SourceData><Breaklines><Breakline><PntList3D>",
        );
        for _ in 0..corners {
            xml.push_str("0 0 1 ");
        }
        xml.push_str(
            "</PntList3D></Breakline></Breaklines></SourceData><Definition><Pnts><P>0 0 1</P>\
             </Pnts></Definition></Surface></Surfaces></LandXML>",
        );
        xml
    };
    let keep = choices(&[("keep", "0")]);
    let most = read(file(MOST_PLACED).as_bytes(), &keep, origin()).unwrap();
    let placed = most.placed.unwrap();
    assert_eq!((placed.points.len(), placed.breaks.len()), (1, 0));
    assert_eq!(
        read(file(MOST_PLACED + 1).as_bytes(), &keep, origin()).unwrap_err(),
        format!(
            "{} breakline corners are kept, and one read places at most {MOST_PLACED}: keep \
             fewer groups.",
            MOST_PLACED + 1
        )
    );
}

/// An edge of exactly so many sides is listed: 33,332 of those triangles and one square of 1 m,
/// whose two triangles are kept as one piece of four sides, are 100,000 sides.
#[test]
fn an_edge_of_exactly_so_many_sides_is_listed() {
    let mut csv = String::from("P,N,E,Z,D\n");
    let mut k = 0;
    for n in 0..33_333 {
        let (a, b) = (n / 185, n % 185);
        let corners: &[(i32, i32)] = if n < 33_332 {
            &[(0, 0), (0, 1), (1, 0)]
        } else {
            &[(0, 0), (0, 1), (1, 0), (1, 1)]
        };
        for (north, east) in corners {
            k += 1;
            writeln!(csv, "{k},{},{},0,GROUND", a * 10 + north, b * 10 + east).unwrap();
        }
    }
    let edge = read(
        csv.as_bytes(),
        &with(&PICKED, &[("keep", "0"), ("longest", "2 m")]),
        origin(),
    )
    .unwrap()
    .edge
    .unwrap();
    assert_eq!(edge.count, MOST_EDGE_SHOWN);
    assert_eq!(edge.sides.len(), MOST_EDGE_SHOWN);
}

/// A grid of `columns` by `rows` points 50 mm apart from the survey's origin, all in one group.
fn dense_grid(columns: usize, rows: usize) -> String {
    let mut csv = String::from("P,N,E,Z,D\n");
    let mut k = 0;
    for row in 0..rows {
        for column in 0..columns {
            k += 1;
            writeln!(csv, "{k},{},{},1,GROUND", row * 50, column * 50).unwrap();
        }
    }
    csv
}

/// Kept points are counted in the cells of the site to be made, before anything is sent: a cell
/// that would hold more than a cell keeps is said in words, at the cell size chosen or the
/// default; a cell size that does not read, or is outside a site's sizes, is refused.
#[test]
fn a_cell_too_full_to_keep_its_points_is_said_before_anything_is_sent() {
    let picked = [
        ("east", "3"),
        ("north", "2"),
        ("elevation", "4"),
        ("code", "5"),
        ("unit", "mm"),
        ("keep", "0"),
    ];
    // 101 by 100 points 50 mm apart: 10,100 points within 5.05 by 4.95 m, all in one cell.
    let full = dense_grid(101, 100);
    let read_at = |cell: Option<&str>| {
        let more: Vec<(&str, &str)> = cell.map(|c| ("cell", c)).into_iter().collect();
        read(full.as_bytes(), &with(&picked, &more), origin())
    };
    for cell in [None, Some("10 m"), Some("300 m")] {
        let dense = read_at(cell).unwrap().dense.unwrap();
        assert!(dense.starts_with("The cell from x 0"), "{cell:?}: {dense}");
        assert!(
            dense.ends_with(
                "would hold more than 10000 points: make the site with smaller cells (10100 \
                 would be in it)."
            ),
            "{cell:?}: {dense}"
        );
    }
    // 100 by 100 points: 10,000, as many as a cell keeps.
    let even = dense_grid(100, 100);
    let kept = read(
        even.as_bytes(),
        &with(&picked, &[("cell", "10 m")]),
        origin(),
    )
    .unwrap();
    assert_eq!(kept.dense, None);
    assert_eq!(kept.placed.unwrap().points.len(), 10_000);
    assert!(
        read_at(Some("5 m"))
            .unwrap_err()
            .starts_with("A site's cells are from ")
    );
    assert!(
        read_at(Some("big"))
            .unwrap_err()
            .starts_with("The cell size: ")
    );
}
