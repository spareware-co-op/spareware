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
    for (name, record) in [
        ("floor", edited_floor()),
        ("ceiling", edited_ceiling(false)),
        ("roof", bare_roof(edits())),
    ] {
        let refused = moved(&record, &turn, &NOT_FLIPPED).unwrap_err();
        assert!(
            matches!(&refused, ModifyError::Refused { why, .. } if why.contains("point a is not on the")),
            "{name}: {refused}"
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
    assert!(
        matches!(&refused, ModifyError::Refused { element, why } if element == "C-1" && why.contains("take the grid off first")),
        "{refused}"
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
