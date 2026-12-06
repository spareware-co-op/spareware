//! Apparent intersection: where the lines of two straight items cross when at least one of them
//! stops short of the crossing.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, circle, find, found, mm, st, wall};
use construct_snap::{Class, Item, Of, shapes::Line};

fn apparent(
    items: Vec<Item>,
    pointer: construct_grids::Point,
    reach: i64,
) -> Vec<construct_snap::Snap> {
    find(
        items,
        &common::ask(pointer, reach, &["apparent-intersection", "intersection"]),
    )
}

#[test]
fn two_walls_that_stop_short_would_meet_where_their_lines_cross() {
    // Along the x axis to 1 m, and up from (2, 0.5) m: their lines cross at (2, 0) m.
    let items = vec![
        wall(mm(0, 0), mm(1000, 0)),
        wall(mm(2000, 500), mm(2000, 1000)),
    ];
    let snaps = apparent(items, mm(2010, 10), 50 * MM);
    assert_eq!(
        found(&snaps),
        vec![("apparent-intersection", [2000 * MM, 0])]
    );
    assert_eq!(snaps[0].class, Class::Point);
    assert_eq!(snaps[0].items, vec![0, 1]);
    assert_eq!(snaps[0].name, "Apparent intersection");
}

#[test]
fn one_wall_reaching_the_crossing_is_enough_and_both_is_an_intersection() {
    // The first wall runs on to 3 m, the second still stops short.
    let items = vec![
        wall(mm(0, 0), mm(3000, 0)),
        wall(mm(2000, 500), mm(2000, 1000)),
    ];
    assert_eq!(
        found(&apparent(items, mm(2010, 10), 50 * MM)),
        vec![("apparent-intersection", [2000 * MM, 0])]
    );
    // Both reach it: an intersection, not an apparent one.
    let items = vec![
        wall(mm(0, 0), mm(3000, 0)),
        wall(mm(2000, -500), mm(2000, 1000)),
    ];
    assert_eq!(
        found(&apparent(items, mm(2010, 10), 50 * MM)),
        vec![("intersection", [2000 * MM, 0])]
    );
}

#[test]
fn a_crossing_off_the_grid_is_its_nearest_step() {
    // y = 0 from x = 10 to 20 steps, and the line y = 1 - 2x through (2, -3) and (3, -5): they
    // cross at (0.5, 0), a half rounding up.
    let items = vec![wall(st(10, 0), st(20, 0)), wall(st(2, -3), st(3, -5))];
    let snaps = apparent(items, st(1, 0), 3);
    assert_eq!(found(&snaps), vec![("apparent-intersection", [1, 0])]);
}

#[test]
fn parallel_walls_curves_and_whole_lines_have_none() {
    let items = vec![
        wall(mm(0, 0), mm(1000, 0)),
        wall(mm(2000, 100), mm(3000, 100)),
    ];
    assert_eq!(apparent(items, mm(1500, 50), 100 * MM), common::NO_SNAPS);
    // A wall's line and a circle, and a wall's line and a grid line drawn whole, are not looked at.
    let items = vec![
        wall(mm(0, 0), mm(1000, 0)),
        circle(Of::ELEMENT, mm(3000, 0), 500 * MM),
        Item::new(Of::GRID, Line::new(mm(5000, 0), [0, 1]).unwrap()),
    ];
    for pointer in [mm(2500, 0), mm(5000, 0)] {
        assert_eq!(
            apparent(items.clone(), pointer, 50 * MM),
            common::NO_SNAPS,
            "{pointer:?}"
        );
    }
}

#[test]
fn a_line_just_beyond_reach_whose_rounded_crossing_is_within_it_is_looked_at() {
    // y = 0 from x = 10 to 20 steps, and the wall from (1, 1) to (2, 3), whose line crosses it at
    // (0.5, 0), a half rounding up to (1, 0): one step from the pointer at (2, 0), within a reach
    // of 1, though that line passes 3 / sqrt(5) = 1.34 steps from the pointer.
    let items = vec![wall(st(10, 0), st(20, 0)), wall(st(1, 1), st(2, 3))];
    assert_eq!(
        found(&apparent(items, st(2, 0), 1)),
        vec![("apparent-intersection", [1, 0])]
    );
}

#[test]
fn walls_far_from_the_pointer_are_reached_along_their_lines() {
    // Both walls end 10 m or more from the crossing their lines make.
    let items = vec![
        wall(mm(0, 0), mm(1000, 0)),
        wall(mm(20_000, 10_000), mm(20_000, 11_000)),
    ];
    assert_eq!(
        found(&apparent(items, mm(20_000, 10), 50 * MM)),
        vec![("apparent-intersection", [20_000 * MM, 0])]
    );
}

#[test]
fn the_apparent_intersection_is_named_typed_and_drawn() {
    // A square 14 across about the point, with an x 8 across inside it.
    let (h, x) = (7, 4);
    let glyph = [
        common::stroke_loop(&[[-h, -h], [h, -h], [h, h], [-h, h]]),
        common::stroke_line(&[[-x, -x], [x, x]]),
        common::stroke_line(&[[-x, x], [x, -x]]),
    ];
    assert_eq!(
        common::kind_json("apparent-intersection"),
        serde_json::json!({ "id": "apparent-intersection", "name": "Apparent intersection", "keys": null, "rank": 70,
                "glyph": glyph })
    );
}
