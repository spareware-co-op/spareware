//! A floor, a ceiling and a flat roof whose top face is shape-edited (piece A121) under every
//! motion: the points of the edits go with the element, each moved as the plan point it is, with
//! their IDs and heights and the split lines as they were; the same through a copy and an array;
//! a ceiling's tile grid goes with it (its origin moved, its angle turned) or the motion is
//! refused in words; and nothing is left behind where the element was.

// The crate denies these outside tests (Cargo.toml); a broken helper must stop the test loudly.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

mod fixtures;

use construct_model::element::Element;
use construct_modify::array::linear;
use construct_modify::kinds::moved;
use construct_modify::{Copies, ModifyError, Motion, Request, Turn, plan};
use construct_params::Angle;
use construct_roofs::{Roof, roof_of, slab_shape};
use construct_slabs::{
    Boundary, Edits, Grid, SplitLine, TopPoint, ceiling_record, ceiling_shape_of, grid_of,
    shape_of, with_ceiling_top, with_top,
};
use construct_solver::Point;
use fixtures::*;
use kit_core::Id;
use serde_json::json;

const NOT_FLIPPED: Fixed = Fixed { flipped: false };

fn shift(dx: i64, dy: i64) -> Motion {
    Motion::by([dx * MM, dy * MM])
}

fn quarter() -> Motion {
    Motion::turn_about([0, 0], &Turn::quarters(1))
}

fn mirror_x(x: i64) -> Motion {
    Motion::mirror([x * MM, 0], [x * MM, MM]).unwrap()
}

fn turn_375() -> Motion {
    let angle = Angle::from_units(375 * Angle::UNITS_PER_DEGREE / 10);
    Motion::turn_about([0, 0], &Turn::of_angle(angle))
}

fn point(name: &str, x: i64, y: i64, height: i64) -> TopPoint {
    TopPoint {
        id: i(name),
        at: Point {
            x: x * MM,
            y: y * MM,
        },
        height: mm(height),
    }
}

/// A drain in the middle of a 4 m by 3 m outline, 30 mm down, and a ridge from the middle of its
/// left side to the middle of its right.
fn edits() -> Edits {
    Edits::new(
        vec![
            point("w", 2000, 1500, -30),
            point("a", 0, 1500, 10),
            point("b", 4000, 1500, 10),
        ],
        vec![SplitLine {
            id: i("s0"),
            from: i("a"),
            to: i("b"),
        }],
    )
    .unwrap()
}

/// A drain and a ridge wholly inside the outline: no point on an edge.
fn inside() -> Edits {
    Edits::new(
        vec![
            point("w", 2000, 1500, -30),
            point("p", 1000, 700, 5),
            point("q", 3000, 2200, 5),
        ],
        vec![SplitLine {
            id: i("s0"),
            from: i("p"),
            to: i("q"),
        }],
    )
    .unwrap()
}

/// A floor of 4 m by 3 m with those edits.
fn edited_floor() -> Element {
    floor_with(edits())
}

fn floor_with(edits: Edits) -> Element {
    let plain = floor("F-1", &[[0, 0], [4000, 0], [4000, 3000], [0, 3000]]);
    with_top(plain, Some(edits)).unwrap()
}

/// A ceiling of 4 m by 3 m with those edits, and a 600 by 1200 grid through (100 mm, 200 mm).
fn edited_ceiling(grid: bool) -> Element {
    ceiling_with(grid, edits())
}

fn ceiling_with(grid: bool, edits: Edits) -> Element {
    let boundary =
        Boundary::from_corners(&corners(&[[0, 0], [4000, 0], [4000, 3000], [0, 3000]]), &[])
            .unwrap();
    let tiles = Grid::new(
        mm(600),
        mm(1200),
        Point {
            x: 100 * MM,
            y: 200 * MM,
        },
        0,
    )
    .unwrap();
    let plain = ceiling_record(
        &i("C-1"),
        &doc(),
        "C-1",
        &i("ceiling-plaster"),
        &tie(),
        &boundary,
        grid.then_some(&tiles),
    );
    with_ceiling_top(plain, Some(edits)).unwrap()
}

/// A flat roof of 4 m by 3 m with 300 mm of overhang and those edits (its points inside its eaves
/// outline).
fn edited_roof() -> Element {
    let plain = json!({
        "footprint": { "outer": [
            { "id": "e0", "at": [0, 0] },
            { "id": "e1", "at": [4000 * MM, 0] },
            { "id": "e2", "at": [4000 * MM, 3000 * MM] },
            { "id": "e3", "at": [0, 3000 * MM] },
        ] },
        "edges": {
            "e0": { "overhang": 300 * MM },
            "e1": { "overhang": 300 * MM },
            "e2": { "overhang": 300 * MM },
            "e3": { "overhang": 300 * MM },
        },
    });
    let roof = Roof::from_plain(&plain)
        .unwrap()
        .with_edits(Some(edits()))
        .unwrap();
    construct_roofs::roof_record(&i("R-1"), &doc(), "R-1", &i("roof-tiles"), &tie(), &roof)
}

/// The points of an element's edits, as `(id, [x, y] in steps, height in steps)`.
fn points_of(record: &Element) -> Vec<(String, [i64; 2], i64)> {
    let edits = if record.kind == "roof" {
        slab_shape(&roof_of(&record.recipe).unwrap())
            .unwrap()
            .edits()
            .cloned()
    } else if record.kind == "ceiling" {
        ceiling_shape_of(&record.recipe).unwrap().edits().cloned()
    } else {
        shape_of(&record.recipe).unwrap().edits().cloned()
    }
    .unwrap();
    edits
        .points()
        .iter()
        .map(|p| (p.id.to_string(), [p.at.x, p.at.y], p.height.steps()))
        .collect()
}

fn splits_of(record: &Element) -> Vec<String> {
    let shape = if record.kind == "roof" {
        slab_shape(&roof_of(&record.recipe).unwrap()).unwrap()
    } else if record.kind == "ceiling" {
        ceiling_shape_of(&record.recipe).unwrap()
    } else {
        shape_of(&record.recipe).unwrap()
    };
    shape
        .edits()
        .unwrap()
        .splits()
        .iter()
        .map(|s| format!("{}:{}-{}", s.id, s.from, s.to))
        .collect()
}

/// Where each point of `edits()` goes under `motion`, by the motion's own rule, each the nearest
/// step to where it goes: id, place, and the height it keeps.
fn expected(motion: &Motion) -> Vec<(String, [i64; 2], i64)> {
    edits()
        .points()
        .iter()
        .map(|p| {
            (
                p.id.to_string(),
                motion.apply([p.at.x, p.at.y]).unwrap(),
                p.height.steps(),
            )
        })
        .collect()
}

/// The edits of each kind go with it through a move, a quarter turn and a mirror, to the very
/// points the motion takes them to, keeping their IDs, their heights and their split lines; the
/// record stays a shape-edited one; nothing is left at the old places. (Before piece A121's review
/// a moved floor kept its points where they were and was refused, a moved roof likewise, and a
/// ceiling was not moved at all.)
#[test]
fn each_kinds_points_go_with_it_through_a_move_a_quarter_turn_and_a_mirror() {
    for (name, record) in [
        ("floor", edited_floor()),
        ("ceiling", edited_ceiling(false)),
        ("roof", edited_roof()),
    ] {
        for (what, motion) in [
            ("a move", shift(1000, 2000)),
            ("a quarter turn", quarter()),
            ("a mirror", mirror_x(0)),
        ] {
            let out = moved(&record, &motion, &NOT_FLIPPED)
                .unwrap_or_else(|why| panic!("{name} under {what}: {why}"));
            assert_eq!(points_of(&out), expected(&motion), "{name} under {what}");
            assert_eq!(splits_of(&out), ["s0:a-b"], "{name} under {what}");
            assert_eq!(out.props, record.props, "{name} under {what}");
            assert_ne!(
                points_of(&out),
                points_of(&record),
                "{name} under {what}: the points left"
            );
        }
    }
}

/// A turn by 37.5 degrees takes the floor's, the ceiling's (with no grid) and the roof's points
/// to the nearest step to where it takes them, as it takes the corners, and the result is still
/// a shape-edited element (its points on its turned outline, checked again by construct-slabs). A
/// point that stood on an edge is not on the turned edge once both are rounded to the grid, and is
/// refused by name, never left off the element.
#[test]
fn a_turn_by_any_angle_takes_the_points_to_the_nearest_step() {
    let turn = turn_375();
    let inside_points = |motion: &Motion| -> Vec<(String, [i64; 2], i64)> {
        inside()
            .points()
            .iter()
            .map(|p| {
                (
                    p.id.to_string(),
                    motion.apply([p.at.x, p.at.y]).unwrap(),
                    p.height.steps(),
                )
            })
            .collect()
    };
    // A roof's outline turned off the axes cannot have its overhang (construct-roofs), so a roof
    // with none is turned here.
    let bare_roof = |edits: Edits| {
        let plain = json!({
            "footprint": { "outer": [
                { "id": "e0", "at": [0, 0] },
                { "id": "e1", "at": [4000 * MM, 0] },
                { "id": "e2", "at": [4000 * MM, 3000 * MM] },
                { "id": "e3", "at": [0, 3000 * MM] },
            ] },
        });
        let roof = Roof::from_plain(&plain)
            .unwrap()
            .with_edits(Some(edits))
            .unwrap();
        construct_roofs::roof_record(&i("R-2"), &doc(), "R-2", &i("roof-tiles"), &tie(), &roof)
    };
    for (name, record) in [
        ("floor", floor_with(inside())),
        ("ceiling", ceiling_with(false, inside())),
        ("roof", bare_roof(inside())),
    ] {
        let out = moved(&record, &turn, &NOT_FLIPPED).unwrap_or_else(|why| panic!("{name}: {why}"));
        assert_eq!(points_of(&out), inside_points(&turn), "{name}");
    }
    for (name, id, record) in [
        ("floor", "F-1", edited_floor()),
        ("ceiling", "C-1", edited_ceiling(false)),
        ("roof", "R-2", bare_roof(edits())),
    ] {
        let refused = moved(&record, &turn, &NOT_FLIPPED).unwrap_err();
        let ModifyError::Refused { element, why } = &refused else {
            panic!("{name}: {refused}");
        };
        assert_eq!(
            (element.as_str(), why.as_str()),
            (
                id,
                format!("point a is not on the {name}: it is outside it or in a hole").as_str()
            ),
            "{name}"
        );
    }
}

/// A ceiling's tile grid goes with it: moved, its origin moves and its angle stays; turned a
/// quarter, its origin turns and its angle is 90 degrees; mirrored, its angle is mirrored (0 stays
/// 0). Turned by 37.5 degrees, which no whole degrees are, it is refused by name, and without a
/// grid the same turn is taken.
#[test]
fn a_ceilings_grid_goes_with_it_or_the_motion_is_refused_by_name() {
    let record = edited_ceiling(true);
    let tiles = |r: &Element| grid_of(&r.recipe).unwrap().unwrap();
    let by = moved(&record, &shift(1000, 2000), &NOT_FLIPPED).unwrap();
    let grid = tiles(&by);
    assert_eq!(
        (grid.origin().x, grid.origin().y, grid.angle()),
        (1100 * MM, 2200 * MM, 0)
    );
    assert_eq!((grid.width(), grid.depth()), (mm(600), mm(1200)));
    let turned = moved(&record, &quarter(), &NOT_FLIPPED).unwrap();
    let grid = tiles(&turned);
    assert_eq!(
        (grid.origin().x, grid.origin().y, grid.angle()),
        (-200 * MM, 100 * MM, 90)
    );
    let mirrored = moved(&record, &mirror_x(0), &NOT_FLIPPED).unwrap();
    let grid = tiles(&mirrored);
    assert_eq!(
        (grid.origin().x, grid.origin().y, grid.angle()),
        (-100 * MM, 200 * MM, 0)
    );
    let refused = moved(&record, &turn_375(), &NOT_FLIPPED).unwrap_err();
    let ModifyError::Refused { element, why } = &refused else {
        panic!("{refused}");
    };
    assert_eq!(
        (element.as_str(), why.as_str()),
        (
            "C-1",
            "its tile grid would be turned to an angle that is not whole degrees: take the grid off first"
        )
    );
    assert!(moved(&ceiling_with(false, inside()), &turn_375(), &NOT_FLIPPED).is_ok());
}

/// A copy and an array carry the edits: each copy's points are the original's moved by that copy's
/// motion, and the original is untouched; a moved selection of the three at once moves all three.
#[test]
fn copies_arrays_and_a_selection_carry_the_edits() {
    let model = document(vec![edited_floor(), edited_ceiling(false), edited_roof()]);
    let ids: Vec<Id> = ["F-1", "C-1", "R-1"].iter().map(|s| i(s)).collect();
    let request = Request::Copy(Copies {
        key: "K".to_owned(),
        motions: vec![shift(0, 5000)],
    });
    let planned = plan(&model, &ids, &request, &NOT_FLIPPED).unwrap();
    assert_eq!(planned.made.len(), 3);
    for made in &planned.made {
        assert_eq!(
            points_of(made),
            expected(&shift(0, 5000)),
            "the copy {}",
            made.id
        );
    }
    let motions = linear([0, 5000 * MM], 3).unwrap();
    let array = Request::Copy(Copies {
        key: "A".to_owned(),
        motions: motions.clone(),
    });
    let planned = plan(&model, &ids, &array, &NOT_FLIPPED).unwrap();
    assert_eq!(planned.made.len(), 6, "two copies of three elements");
    for (k, motion) in motions.iter().enumerate() {
        let copy = format!("A.{}.", k + 1);
        let mine: Vec<&Element> = planned
            .made
            .iter()
            .filter(|r| r.id.as_str().starts_with(&copy))
            .collect();
        assert_eq!(mine.len(), 3, "copy {}", k + 1);
        for made in mine {
            assert_eq!(points_of(made), expected(motion), "{}", made.id);
        }
    }
    let planned = plan(&model, &ids, &Request::Move(shift(1000, 0)), &NOT_FLIPPED).unwrap();
    assert_eq!(planned.changed.len(), 3);
    for out in &planned.changed {
        assert_eq!(points_of(out), expected(&shift(1000, 0)), "{}", out.id);
    }
    assert_eq!(model.len(), 3);
}

/// The edited top of any of the three kinds, whatever it is called.
fn top_of(record: &Element) -> construct_slabs::Top {
    let shape = if record.kind == "roof" {
        slab_shape(&roof_of(&record.recipe).unwrap()).unwrap()
    } else if record.kind == "ceiling" {
        ceiling_shape_of(&record.recipe).unwrap()
    } else {
        shape_of(&record.recipe).unwrap()
    };
    shape.top().unwrap().clone()
}

/// A floor, a ceiling and a roof (no overhang) of 4 m by 3 m with one corner, (4 m, 3 m), 20 mm
/// up: the four corners of a rectangle are on one circle, so either diagonal is Delaunay, and the
/// surface depends on which is taken.
fn one_corner_raised() -> Vec<(&'static str, Element)> {
    let corner = || Edits::new(vec![point("k", 4000, 3000, 20)], vec![]).unwrap();
    let roof = {
        let plain = json!({
            "footprint": { "outer": [
                { "id": "e0", "at": [0, 0] },
                { "id": "e1", "at": [4000 * MM, 0] },
                { "id": "e2", "at": [4000 * MM, 3000 * MM] },
                { "id": "e3", "at": [0, 3000 * MM] },
            ] },
        });
        let roof = Roof::from_plain(&plain)
            .unwrap()
            .with_edits(Some(corner()))
            .unwrap();
        construct_roofs::roof_record(&i("R-1"), &doc(), "R-1", &i("roof-tiles"), &tie(), &roof)
    };
    vec![
        ("floor", floor_with(corner())),
        ("ceiling", ceiling_with(false, corner())),
        ("roof", roof),
    ]
}

/// Whether two exact heights, each a fraction `(numerator, denominator above 0)`, are equal.
fn level(a: (i128, i128), b: (i128, i128)) -> bool {
    a.0 * b.1 == b.0 * a.1
}

/// The surface of an edited top is the same under every rigid motion: at several points its height
/// equals the moved top's at each point's image, exactly, for a floor, a ceiling and a roof, under
/// a move, a quarter turn, a half turn, a mirror about each axis, and a turn between two
/// directions of whole length (3, 4, 5), which takes every point of a whole millimetre to one.
/// (Before piece A121's second review the order the points came in picked the diagonal of a
/// rectangle's four corners, so a turn or a mirror of a raised corner could pick the other, and
/// the surface was another.) The rule, in construct-slabs' `triangles`: of the two diagonals of
/// four points on one circle, the one whose lifted segment is lower where the diagonals cross; for
/// the raised corner here that is the diagonal not through it, so the middle of the rectangle is
/// at 0.
#[test]
fn the_surface_is_the_same_under_every_rigid_motion() {
    let motions = [
        ("a move", shift(1000, 2000)),
        ("a quarter turn", quarter()),
        (
            "a half turn",
            Motion::turn_about([0, 0], &Turn::quarters(2)),
        ),
        ("a mirror about x = 0", mirror_x(0)),
        (
            "a mirror about y = 0",
            Motion::mirror([0, 0], [MM, 0]).unwrap(),
        ),
        (
            "a 3-4-5 turn",
            Motion::turn_about([0, 0], &Turn::between([3, 4], [1, 0]).unwrap()),
        ),
    ];
    let samples: [[i64; 2]; 6] = [
        [500, 300],
        [3500, 2700],
        [1000, 2000],
        [3000, 400],
        [2000, 1500],
        [3900, 100],
    ];
    for (name, record) in one_corner_raised() {
        let before = top_of(&record);
        // The middle of the rectangle is on the diagonal not through the raised corner: level.
        assert_eq!(
            before
                .height_at(Point {
                    x: 2000 * MM,
                    y: 1500 * MM
                })
                .unwrap()
                .0,
            0,
            "{name}: the surface keeps the diagonal not through the raised corner"
        );
        for (what, motion) in &motions {
            let out = moved(&record, motion, &NOT_FLIPPED)
                .unwrap_or_else(|why| panic!("{name} under {what}: {why}"));
            let after = top_of(&out);
            for [x, y] in samples {
                let here = Point {
                    x: x * MM,
                    y: y * MM,
                };
                let there = motion.apply([here.x, here.y]).unwrap();
                let image = Point {
                    x: there[0],
                    y: there[1],
                };
                let (a, b) = (
                    before.height_at(here).unwrap(),
                    after.height_at(image).unwrap(),
                );
                assert!(
                    level(a, b),
                    "{name} under {what} at ({x}, {y}): {a:?} against {b:?}"
                );
            }
        }
    }
}

/// A plain ceiling (no edits) is moved: its outline and its grid move, it stays version 1 with no
/// top. A grid at 30 degrees is turned a quarter to 120 and mirrored about the y axis to 150
/// (a half turn less its angle), its origin moved as a point.
#[test]
fn a_plain_ceiling_is_moved_and_its_tilted_grid_turns_and_mirrors() {
    let boundary =
        Boundary::from_corners(&corners(&[[0, 0], [4000, 0], [4000, 3000], [0, 3000]]), &[])
            .unwrap();
    let tiles = Grid::new(
        mm(600),
        mm(1200),
        Point {
            x: 100 * MM,
            y: 200 * MM,
        },
        30,
    )
    .unwrap();
    let plain = ceiling_record(
        &i("C-9"),
        &doc(),
        "C-9",
        &i("ceiling-plaster"),
        &tie(),
        &boundary,
        Some(&tiles),
    );
    let by = moved(&plain, &shift(1000, 2000), &NOT_FLIPPED).unwrap();
    assert_eq!(by.recipe.op_version, 1);
    assert!(!by.recipe.args.contains_key("top"));
    let corners_of = |r: &Element| {
        ceiling_shape_of(&r.recipe)
            .unwrap()
            .boundary()
            .corners(construct_slabs::Ring::Outer)
            .unwrap()
            .into_iter()
            .map(|(id, p)| (id.to_string(), [p.x, p.y]))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        corners_of(&by)[0],
        ("e0".to_owned(), [1000 * MM, 2000 * MM])
    );
    let grid = grid_of(&by.recipe).unwrap().unwrap();
    assert_eq!(
        (grid.origin().x, grid.origin().y, grid.angle()),
        (1100 * MM, 2200 * MM, 30)
    );
    let turned = grid_of(&moved(&plain, &quarter(), &NOT_FLIPPED).unwrap().recipe)
        .unwrap()
        .unwrap();
    assert_eq!(
        (turned.origin().x, turned.origin().y, turned.angle()),
        (-200 * MM, 100 * MM, 120)
    );
    let mirrored = grid_of(&moved(&plain, &mirror_x(0), &NOT_FLIPPED).unwrap().recipe)
        .unwrap()
        .unwrap();
    assert_eq!(
        (mirrored.origin().x, mirrored.origin().y, mirrored.angle()),
        (-100 * MM, 200 * MM, 150)
    );
}
