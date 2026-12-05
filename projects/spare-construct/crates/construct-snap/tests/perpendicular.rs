//! Perpendicular: from the last point picked, the foot on a segment and the points of a circle or
//! an arc in line with its centre.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, arc, circle, find, found, mm, point, points, rounds_to, st, wall, with_from};
use construct_snap::{Class, Of};

fn perpendicular(
    items: Vec<construct_snap::Item>,
    pointer: construct_grids::Point,
    reach: i64,
    from: construct_grids::Point,
) -> Vec<construct_snap::Snap> {
    find(
        items,
        &with_from(common::ask(pointer, reach, &["perpendicular"]), from),
    )
}

#[test]
fn the_foot_on_a_segment_is_exact() {
    let items = vec![wall(mm(0, 0), mm(4000, 0))];
    let snaps = perpendicular(items, mm(1010, 20), 50 * MM, mm(1000, 3000));
    assert_eq!(found(&snaps), vec![("perpendicular", [1000 * MM, 0])]);
    assert_eq!(snaps[0].class, Class::Point);
    assert_eq!(snaps[0].name, "Perpendicular");
    assert_eq!(snaps[0].items, vec![0]);
}

#[test]
fn the_foot_on_a_slanted_segment_is_its_nearest_step() {
    // From (0, 1000) to the line y = x: the foot is (500, 500); from (0, 1001): (500.5, 500.5)
    // -> (501, 501), a half rounding up.
    let items = vec![wall(st(-1000, -1000), st(1000, 1000))];
    let snaps = perpendicular(items.clone(), st(500, 500), 3, st(0, 1000));
    assert_eq!(found(&snaps), vec![("perpendicular", [500, 500])]);
    let snaps = perpendicular(items, st(501, 501), 3, st(0, 1001));
    assert_eq!(found(&snaps), vec![("perpendicular", [501, 501])]);
}

#[test]
fn a_foot_beyond_the_segment_is_not_found() {
    let items = vec![wall(mm(0, 0), mm(1000, 0))];
    assert_eq!(
        perpendicular(items, mm(1500, 0), 600 * MM, mm(1500, 1000)),
        common::NO_SNAPS
    );
}

#[test]
fn nothing_without_a_last_point_or_from_a_point_on_the_line() {
    let items = vec![wall(mm(0, 0), mm(4000, 0))];
    assert_eq!(
        find(
            items.clone(),
            &common::ask(mm(1000, 0), 50 * MM, &["perpendicular"])
        ),
        common::NO_SNAPS
    );
    assert_eq!(
        perpendicular(items, mm(1000, 0), 50 * MM, mm(1000, 0)),
        common::NO_SNAPS
    );
}

#[test]
fn a_circle_has_a_near_and_a_far_point_in_line_with_its_centre() {
    let r = 1000 * MM;
    let items = vec![circle(Of::ELEMENT, mm(0, 0), r)];
    let snaps = perpendicular(items, mm(0, 0), 2 * r, mm(3000, 0));
    assert_eq!(points(&snaps), vec![[-r, 0], [r, 0]]);
    // At an angle: from (3, 4) m, the near point is (0.6, 0.8) m.
    let items = vec![circle(Of::ELEMENT, mm(0, 0), r)];
    let snaps = perpendicular(items, mm(600, 800), 10 * MM, mm(3000, 4000));
    assert_eq!(found(&snaps), vec![("perpendicular", [600 * MM, 800 * MM])]);
    // From (1, 1) m: (sqrt(1/2), sqrt(1/2)) m, irrational.
    let items = vec![circle(Of::ELEMENT, mm(0, 0), r)];
    let snaps = perpendicular(items, mm(707, 707), 10 * MM, mm(1000, 1000));
    let v = (0.5f64).sqrt() * r as f64;
    assert_eq!(snaps.len(), 1);
    assert!(rounds_to(common::xy(snaps[0].point), [v, v]));
}

#[test]
fn an_arc_keeps_only_its_own_points_and_none_from_its_centre() {
    let r = 1000 * MM;
    // The upper half arc, from below the centre: only the top, not the bottom.
    let items = vec![arc(Of::ELEMENT, mm(0, 0), r, st(r, 0), st(-r, 0))];
    let snaps = perpendicular(items.clone(), mm(0, 0), 2 * r, mm(0, -3000));
    assert_eq!(points(&snaps), vec![[0, r]]);
    assert_eq!(
        perpendicular(items, mm(0, 0), 2 * r, mm(0, 0)),
        common::NO_SNAPS
    );
}

#[test]
fn from_a_point_on_a_circle_only_the_far_side_is_found() {
    let r = 1000 * MM;
    let items = vec![circle(Of::ELEMENT, mm(0, 0), r)];
    let snaps = perpendicular(items, mm(0, 0), 2 * r, st(r, 0));
    assert_eq!(points(&snaps), vec![[-r, 0]]);
}

#[test]
fn points_have_no_perpendicular() {
    let items = vec![point(Of::ELEMENT, mm(0, 0))];
    assert_eq!(
        perpendicular(items, mm(0, 0), 50 * MM, mm(100, 100)),
        common::NO_SNAPS
    );
}

#[test]
fn a_circle_away_from_the_origin_has_its_points_in_line_with_its_centre() {
    let (c, r) = (
        [3000.0 * MM as f64, -2000.0 * MM as f64],
        1000.0 * MM as f64,
    );
    let items = vec![circle(Of::ELEMENT, mm(3000, -2000), 1000 * MM)];
    let from = [5000.0 * MM as f64, 1000.0 * MM as f64];
    let (wx, wy) = (from[0] - c[0], from[1] - c[1]);
    let size = wx.hypot(wy);
    for side in [1.0, -1.0] {
        let truth = [c[0] + side * r * wx / size, c[1] + side * r * wy / size];
        let pointer = st(truth[0].round() as i64, truth[1].round() as i64);
        let snaps = perpendicular(items.clone(), pointer, 4, mm(5000, 1000));
        assert_eq!(snaps.len(), 1, "{side}");
        assert!(
            rounds_to(common::xy(snaps[0].point), truth),
            "{side}: {snaps:?}"
        );
    }
}

#[test]
fn a_last_point_within_the_tolerance_of_an_item_counts_as_on_it() {
    // One step outside a circle of 1 m: only the far side; just past the tolerance, both sides.
    let r = 1000 * MM;
    let t = construct_snap::TOLERANCE.steps();
    let items = vec![circle(Of::ELEMENT, mm(0, 0), r)];
    let snaps = perpendicular(items.clone(), mm(0, 0), 2 * r, st(r + 1, 0));
    assert_eq!(points(&snaps), vec![[-r, 0]]);
    let snaps = perpendicular(items, mm(0, 0), 2 * r, st(r + t + 1, 0));
    assert_eq!(points(&snaps), vec![[-r, 0], [r, 0]]);
    // One step off a wall: none; just past the tolerance, the foot.
    let items = vec![wall(mm(0, 0), mm(4000, 0))];
    assert_eq!(
        perpendicular(items.clone(), mm(1000, 0), 50 * MM, st(1000 * MM, 1)),
        common::NO_SNAPS
    );
    assert_eq!(
        found(&perpendicular(
            items,
            mm(1000, 0),
            50 * MM,
            st(1000 * MM, t + 1)
        )),
        vec![("perpendicular", [1000 * MM, 0])]
    );
}

#[test]
fn the_perpendicular_is_named_typed_and_drawn() {
    // A base line 6 below the point, an upright from its middle to 7 above the point, and a
    // square corner mark 4 each way where they meet.
    let (base, mark) = (-6, 4);
    let glyph = [
        common::stroke_line(&[[-7, base], [7, base]]),
        common::stroke_line(&[[0, base], [0, 7]]),
        common::stroke_line(&[[0, base + mark], [mark, base + mark], [mark, base]]),
    ];
    assert_eq!(
        common::kind_json("perpendicular"),
        serde_json::json!({ "id": "perpendicular", "name": "Perpendicular", "keys": "sp", "rank": 80,
                "glyph": glyph })
    );
}
