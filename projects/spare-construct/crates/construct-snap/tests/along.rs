//! Nearest, grid, level and reference plane: the point of an item nearest the pointer, each snap
//! on its own sort of item.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, arc, circle, find, found, mm, point, rounds_to, segment, st, wall, xy};
use construct_snap::{Class, Of};

#[test]
fn nearest_is_the_foot_on_an_element_s_segment() {
    let items = vec![wall(mm(0, 0), mm(4000, 0))];
    let snaps = find(items, &common::ask(mm(1234, 30), 50 * MM, &["nearest"]));
    assert_eq!(found(&snaps), vec![("nearest", [1234 * MM, 0])]);
    assert_eq!(snaps[0].class, Class::Along);
    assert_eq!(snaps[0].name, "Nearest");
}

#[test]
fn beyond_a_segment_s_end_the_nearest_point_is_the_end() {
    let items = vec![wall(mm(0, 0), mm(4000, 0))];
    let snaps = find(
        items.clone(),
        &common::ask(mm(4010, 10), 50 * MM, &["nearest"]),
    );
    assert_eq!(found(&snaps), vec![("nearest", [4000 * MM, 0])]);
    let snaps = find(items, &common::ask(mm(-10, -10), 50 * MM, &["nearest"]));
    assert_eq!(found(&snaps), vec![("nearest", [0, 0])]);
}

#[test]
fn the_foot_on_a_slanted_segment_is_rounded_once() {
    // The line y = 2x; the pointer (5, 0) has its foot at (1, 2); (1, 0) has (0.2, 0.4) -> (0, 0).
    let items = vec![wall(st(-100, -200), st(100, 200))];
    let snaps = find(items.clone(), &common::ask(st(5, 0), 10, &["nearest"]));
    assert_eq!(found(&snaps), vec![("nearest", [1, 2])]);
    let snaps = find(items, &common::ask(st(1, 0), 10, &["nearest"]));
    assert_eq!(found(&snaps), vec![("nearest", [0, 0])]);
}

#[test]
fn nearest_on_a_circle_is_towards_the_pointer_and_none_at_its_centre() {
    let r = 1000 * MM;
    let items = vec![circle(Of::ELEMENT, mm(0, 0), r)];
    let snaps = find(
        items.clone(),
        &common::ask(mm(1000, 1000), 500 * MM, &["nearest"]),
    );
    let v = (0.5f64).sqrt() * r as f64;
    assert_eq!(snaps.len(), 1);
    assert!(rounds_to(xy(snaps[0].point), [v, v]));
    assert_eq!(
        find(items, &common::ask(mm(0, 0), 2 * r, &["nearest"])),
        common::NO_SNAPS
    );
}

#[test]
fn nearest_on_an_arc_is_on_it_or_at_its_nearer_end() {
    let r = 1000 * MM;
    // The upper half arc.
    let items = vec![arc(Of::ELEMENT, mm(0, 0), r, st(r, 0), st(-r, 0))];
    let snaps = find(
        items.clone(),
        &common::ask(mm(0, 1100), 200 * MM, &["nearest"]),
    );
    assert_eq!(found(&snaps), vec![("nearest", [0, r])]);
    // Below it, right of the centre: the start; left: the end.
    let snaps = find(
        items.clone(),
        &common::ask(mm(900, -100), 500 * MM, &["nearest"]),
    );
    assert_eq!(found(&snaps), vec![("nearest", [r, 0])]);
    let snaps = find(
        items.clone(),
        &common::ask(mm(-900, -100), 500 * MM, &["nearest"]),
    );
    assert_eq!(found(&snaps), vec![("nearest", [-r, 0])]);
    // Straight below the centre, as near to both ends: the start.
    let snaps = find(
        items.clone(),
        &common::ask(mm(0, -100), 1100 * MM, &["nearest"]),
    );
    assert_eq!(found(&snaps), vec![("nearest", [r, 0])]);
    assert_eq!(
        find(items, &common::ask(mm(0, 0), 2 * r, &["nearest"])),
        common::NO_SNAPS
    );
}

#[test]
fn each_of_the_four_finds_only_its_own_sort_of_item() {
    let items = vec![
        wall(mm(0, 0), mm(4000, 0)),
        segment(Of::GRID, mm(0, 10), mm(4000, 10)),
        segment(Of::LEVEL, mm(0, 20), mm(4000, 20)),
        segment(Of::REFERENCE_PLANE, mm(0, 30), mm(4000, 30)),
        point(Of::ELEMENT, mm(1000, 15)),
    ];
    let one = |kind: &str| {
        found(&find(
            items.clone(),
            &common::ask(mm(1000, 15), 50 * MM, &[kind]),
        ))
    };
    assert_eq!(one("nearest"), vec![("nearest", [1000 * MM, 0])]);
    assert_eq!(one("grid"), vec![("grid", [1000 * MM, 10 * MM])]);
    assert_eq!(one("level"), vec![("level", [1000 * MM, 20 * MM])]);
    assert_eq!(
        one("reference-plane"),
        vec![("reference-plane", [1000 * MM, 30 * MM])]
    );
    let names: Vec<&str> = ["grid", "level", "reference-plane"]
        .iter()
        .map(|k| find(items.clone(), &common::ask(mm(1000, 15), 50 * MM, &[k]))[0].name)
        .collect();
    assert_eq!(names, vec!["Grid", "Level", "Reference plane"]);
}

#[test]
fn a_grid_arc_and_a_level_far_away_are_left_out() {
    let r = 2000 * MM;
    let items = vec![
        arc(Of::GRID, mm(0, 0), r, st(r, 0), st(0, r)),
        segment(Of::LEVEL, mm(0, 5000), mm(4000, 5000)),
    ];
    let snaps = find(
        items,
        &common::ask(mm(1414, 1414), 50 * MM, &["grid", "level"]),
    );
    assert_eq!(snaps.len(), 1);
    assert_eq!(snaps[0].kind, "grid");
    let v = (0.5f64).sqrt() * r as f64;
    assert!(rounds_to(xy(snaps[0].point), [v, v]));
}

#[test]
fn nearest_on_a_circle_away_from_the_origin_is_towards_the_pointer() {
    let (c, r) = ([-4000.0 * MM as f64, 2500.0 * MM as f64], 700.0 * MM as f64);
    let items = vec![circle(Of::ELEMENT, mm(-4000, 2500), 700 * MM)];
    for pointer in [mm(-3000, 3000), mm(-4200, 1700), mm(-4000, 2600)] {
        let [px, py] = xy(pointer).map(|v| v as f64);
        let (wx, wy) = (px - c[0], py - c[1]);
        let size = wx.hypot(wy);
        let truth = [c[0] + r * wx / size, c[1] + r * wy / size];
        let snaps = find(
            items.clone(),
            &common::ask(pointer, 1000 * MM, &["nearest"]),
        );
        assert_eq!(snaps.len(), 1, "{pointer:?}");
        assert!(
            rounds_to(xy(snaps[0].point), truth),
            "{pointer:?}: {snaps:?}"
        );
    }
}

#[test]
fn nearest_on_a_clockwise_arc_is_on_it_or_at_its_nearer_end() {
    // From the top to the right, clockwise: the short way round.
    let r = 1000 * MM;
    let short = vec![common::clockwise(
        Of::ELEMENT,
        mm(0, 0),
        r,
        st(0, r),
        st(r, 0),
    )];
    let snaps = find(
        short.clone(),
        &common::ask(mm(800, 600), 10 * MM, &["nearest"]),
    );
    assert_eq!(found(&snaps), vec![("nearest", [800 * MM, 600 * MM])]);
    // Off it on the left: its nearer end, the top. The same ends anticlockwise pass the left.
    let snaps = find(short, &common::ask(mm(-1000, 100), 2 * r, &["nearest"]));
    assert_eq!(found(&snaps), vec![("nearest", [0, r])]);
    let long = vec![arc(Of::ELEMENT, mm(0, 0), r, st(0, r), st(r, 0))];
    let snaps = find(long, &common::ask(mm(-1000, 0), 10 * MM, &["nearest"]));
    assert_eq!(found(&snaps), vec![("nearest", [-r, 0])]);
}

#[test]
fn a_whole_grid_line_just_beyond_reach_whose_rounded_point_is_within_it_is_found() {
    // The line 5x + y = 6 through (1, 1) is 1.18 steps from the origin; its point nearest the
    // origin, (30, 6) / 26, rounds to (1, 0), within a reach of 1.
    let items = vec![construct_snap::Item::new(
        Of::GRID,
        construct_snap::shapes::Line::new(st(1, 1), [1, -5]).unwrap(),
    )];
    let snaps = find(items, &common::ask(st(0, 0), 1, &["grid"]));
    assert_eq!(found(&snaps), vec![("grid", [1, 0])]);
}

#[test]
fn along_a_wall_the_point_steps_by_the_increment_from_the_last_point() {
    let items = vec![wall(mm(0, 0), mm(4000, 0))];
    let mut ask = common::with_from(common::ask(mm(1234, 10), 100 * MM, &["nearest"]), mm(0, 0));
    ask.increment = Some(construct_params::Length::from_mm(100));
    assert_eq!(
        found(&find(items.clone(), &ask)),
        vec![("nearest", [1200 * MM, 0])]
    );
    // 1,250 mm is a half: up to 1,300 mm.
    ask.pointer = mm(1250, 10);
    assert_eq!(
        found(&find(items.clone(), &ask)),
        vec![("nearest", [1300 * MM, 0])]
    );
    // Within half an increment of the last point: where it is found.
    ask.pointer = mm(40, 10);
    assert_eq!(
        found(&find(items.clone(), &ask)),
        vec![("nearest", [40 * MM, 0])]
    );
    // Measured from a last point off the wall: 1,500 mm from (0, 300) mm, so x is
    // sqrt(1,500^2 - 300^2) mm.
    ask.from = Some(mm(0, 300));
    ask.increment = Some(construct_params::Length::from_mm(500));
    ask.pointer = mm(1234, 10);
    ask.reach = construct_params::Length::from_mm(300);
    let snaps = find(items.clone(), &ask);
    let x = (1500.0f64 * 1500.0 - 300.0 * 300.0).sqrt() * MM as f64;
    assert_eq!(snaps.len(), 1);
    assert!(rounds_to(xy(snaps[0].point), [x, 0.0]), "{snaps:?}");
    // No increment: where it is found.
    ask.increment = None;
    assert_eq!(found(&find(items, &ask)), vec![("nearest", [1234 * MM, 0])]);
}

#[test]
fn of_two_steps_as_near_the_lower_is_taken() {
    // From (0, 300) mm off the wall, 310 mm increments: the pointer's foot (0, 0) is 300 mm away,
    // one increment round it, and the 310 mm ring crosses the wall at x = +-sqrt(6,100) mm, each
    // as near the foot and within half an increment of it: the lower is taken.
    let items = vec![wall(mm(-1000, 0), mm(1000, 0))];
    let mut ask = common::with_from(common::ask(mm(0, 10), 300 * MM, &["nearest"]), mm(0, 300));
    ask.increment = Some(construct_params::Length::from_mm(310));
    let snaps = find(items, &ask);
    assert_eq!(snaps.len(), 1);
    let x = -(6_100.0f64).sqrt() * MM as f64;
    assert!(rounds_to(xy(snaps[0].point), [x, 0.0]), "{snaps:?}");
}

#[test]
fn a_step_further_than_half_an_increment_from_the_point_found_is_not_taken() {
    // From (0, 300) mm, 200 mm increments: the foot (0, 0) is 300 mm away, two increments round
    // it, and the 400 mm ring crosses the wall 264.6 mm either side of the foot, past half an
    // increment: the point found is kept.
    let items = vec![wall(mm(-1000, 0), mm(1000, 0))];
    let mut ask = common::with_from(common::ask(mm(0, 5), 20 * MM, &["nearest"]), mm(0, 300));
    ask.increment = Some(construct_params::Length::from_mm(200));
    assert_eq!(found(&find(items, &ask)), vec![("nearest", [0, 0])]);
    // A circle of 1 m about the origin, from (1,500, 0) mm, 1 m increments: the point nearest
    // the pointer, (1,000, 0) mm, is 500 mm away, a half, so one increment; the 1 m ring crosses
    // the circle at (750, +-661.4) mm, 707 mm from it: the point found is kept.
    let items = vec![circle(Of::ELEMENT, mm(0, 0), 1000 * MM)];
    let mut ask = common::with_from(common::ask(mm(1000, 0), 20 * MM, &["nearest"]), mm(1500, 0));
    ask.increment = Some(construct_params::Length::from_mm(1000));
    assert_eq!(found(&find(items, &ask)), vec![("nearest", [1000 * MM, 0])]);
}

#[test]
fn a_step_half_an_increment_and_one_grid_step_from_the_point_found_is_taken() {
    // In grid steps: from (0, 8) above a wall along x, 10-step increments: the foot (0, 0) is 8
    // away, one increment round it, and the 10-step ring crosses the wall at x = -6 and 6, each 6
    // from the foot: half an increment and one step, the most a step may move it, so the lower
    // is taken.
    let items = vec![wall(st(-100, 0), st(100, 0))];
    let mut ask = common::with_from(common::ask(st(0, 1), 20, &["nearest"]), st(0, 8));
    ask.increment = Some(construct_params::Length::from_steps(10));
    assert_eq!(found(&find(items, &ask)), vec![("nearest", [-6, 0])]);
}

#[test]
fn on_a_grid_line_a_level_and_a_reference_plane_a_step_past_half_an_increment_is_not_taken() {
    for (of, kind) in [
        (Of::GRID, "grid"),
        (Of::LEVEL, "level"),
        (Of::REFERENCE_PLANE, "reference-plane"),
    ] {
        let items = vec![segment(of, mm(-1000, 0), mm(1000, 0))];
        let mut ask = common::with_from(common::ask(mm(0, 5), 20 * MM, &[kind]), mm(0, 300));
        ask.increment = Some(construct_params::Length::from_mm(200));
        assert_eq!(found(&find(items, &ask)), vec![(kind, [0, 0])], "{kind}");
    }
}

#[test]
fn a_step_out_of_reach_is_kept_by_where_it_was_found() {
    // The pointer 5 mm off a wall at 1,240 mm along, reaching 20 mm, stepped by 100 mm from the
    // wall's start: 1,200 mm along, 40 mm from the pointer, kept because the point found was
    // within reach. Each of the four, on its own sort of item.
    for (of, kind) in [
        (Of::ELEMENT, "nearest"),
        (Of::GRID, "grid"),
        (Of::LEVEL, "level"),
        (Of::REFERENCE_PLANE, "reference-plane"),
    ] {
        let items = vec![segment(of, mm(0, 0), mm(4000, 0))];
        let mut ask = common::with_from(common::ask(mm(1240, 5), 20 * MM, &[kind]), mm(0, 0));
        ask.increment = Some(construct_params::Length::from_mm(100));
        assert_eq!(
            found(&find(items.clone(), &ask)),
            vec![(kind, [1200 * MM, 0])]
        );
        // The point found out of reach: nothing.
        ask.pointer = mm(1240, 21);
        assert_eq!(find(items, &ask), common::NO_SNAPS, "{kind}");
    }
}

#[test]
fn nearest_is_named_typed_and_drawn() {
    // An hourglass: the top and bottom of a square 14 across, joined corner to opposite corner.
    let h = 7;
    let glyph = [common::stroke_loop(&[[-h, h], [h, h], [-h, -h], [h, -h]])];
    assert_eq!(
        common::kind_json("nearest"),
        serde_json::json!({ "id": "nearest", "name": "Nearest", "keys": "sn", "rank": 140,
                "glyph": glyph })
    );
}

#[test]
fn grid_is_named_typed_and_drawn() {
    // A grid line's bubble: a ring of radius 4 sitting on the point, and the line down from it to
    // the edge of the box.
    let radius = 4;
    let glyph = [
        common::stroke_ring([0, radius], radius),
        common::stroke_line(&[[0, 0], [0, -8]]),
    ];
    assert_eq!(
        common::kind_json("grid"),
        serde_json::json!({ "id": "grid", "name": "Grid", "keys": "sj", "rank": 150,
                "glyph": glyph })
    );
}

#[test]
fn level_is_named_typed_and_drawn() {
    // A level's line across the box, with a triangle 6 wide and 5 high standing on it.
    let glyph = [
        common::stroke_line(&[[-8, 0], [8, 0]]),
        common::stroke_loop(&[[-3, 0], [3, 0], [0, 5]]),
    ];
    assert_eq!(
        common::kind_json("level"),
        serde_json::json!({ "id": "level", "name": "Level", "keys": "sv", "rank": 160,
                "glyph": glyph })
    );
}

#[test]
fn the_reference_plane_is_named_typed_and_drawn() {
    // Dashes and a dot along the diagonal: a dash from each corner of the box to 3 each way from
    // the point, and a dot from 1 each way below it to 1 above.
    let glyph = [
        common::stroke_line(&[[-8, -8], [-3, -3]]),
        common::stroke_line(&[[-1, -1], [1, 1]]),
        common::stroke_line(&[[3, 3], [8, 8]]),
    ];
    assert_eq!(
        common::kind_json("reference-plane"),
        serde_json::json!({ "id": "reference-plane", "name": "Reference plane", "keys": "sy", "rank": 170,
                "glyph": glyph })
    );
}
