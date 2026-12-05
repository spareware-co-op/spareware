//! Tangent: from the last point picked, where a line from it touches a circle or an arc.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, arc, circle, find, mm, points, rounds_to, st, wall, with_from, xy};
use construct_snap::{Class, Item, Of, Snap};

fn tangent(
    items: Vec<Item>,
    pointer: construct_grids::Point,
    reach: i64,
    from: construct_grids::Point,
) -> Vec<Snap> {
    find(
        items,
        &with_from(common::ask(pointer, reach, &["tangent"]), from),
    )
}

#[test]
fn from_outside_a_circle_two_lines_touch_it() {
    // A circle of radius 3 about the origin, from (5, 0): the tangent points are (9/5, +-12/5),
    // which in millimetres times 1,000 are whole: (1,800, +-2,400) mm.
    let items = vec![circle(Of::ELEMENT, mm(0, 0), 3000 * MM)];
    let snaps = tangent(items, mm(0, 0), 4000 * MM, mm(5000, 0));
    assert_eq!(
        points(&snaps),
        vec![[1800 * MM, -2400 * MM], [1800 * MM, 2400 * MM]]
    );
    assert!(
        snaps
            .iter()
            .all(|s| s.class == Class::Point && s.name == "Tangent")
    );
}

#[test]
fn tangent_points_off_the_grid_are_their_nearest_steps() {
    let r = 1_234_567;
    let from = [9_876_543_i64, -3_456_789];
    let items = vec![circle(Of::ELEMENT, st(0, 0), r)];
    let snaps = tangent(items, st(0, 0), 2 * r, st(from[0], from[1]));
    assert_eq!(snaps.len(), 2);
    let (px, py, r) = (from[0] as f64, from[1] as f64, r as f64);
    let q = px * px + py * py;
    let t = (q - r * r).sqrt();
    for sign in [-1.0, 1.0] {
        let truth = [
            (r * r * px - sign * r * py * t) / q,
            (r * r * py + sign * r * px * t) / q,
        ];
        assert!(
            snaps.iter().any(|s| rounds_to(xy(s.point), truth)),
            "{truth:?}"
        );
    }
}

#[test]
fn from_on_or_inside_a_circle_no_line_touches_it() {
    let items = vec![circle(Of::ELEMENT, mm(0, 0), 3000 * MM)];
    assert_eq!(
        tangent(items.clone(), mm(0, 0), 4000 * MM, mm(3000, 0)),
        common::NO_SNAPS
    );
    assert_eq!(
        tangent(items, mm(0, 0), 4000 * MM, mm(1000, 0)),
        common::NO_SNAPS
    );
}

#[test]
fn an_arc_keeps_the_touching_point_it_has() {
    // The upper half arc: from (5, 0) m only the upper tangent point.
    let r = 3000 * MM;
    let items = vec![arc(Of::ELEMENT, mm(0, 0), r, st(r, 0), st(-r, 0))];
    let snaps = tangent(items, mm(0, 0), 4000 * MM, mm(5000, 0));
    assert_eq!(points(&snaps), vec![[1800 * MM, 2400 * MM]]);
}

#[test]
fn nothing_without_a_last_point_and_nothing_on_a_segment() {
    let items = vec![circle(Of::ELEMENT, mm(0, 0), 3000 * MM)];
    assert_eq!(
        find(items, &common::ask(mm(1800, 2400), 50 * MM, &["tangent"])),
        common::NO_SNAPS
    );
    let items = vec![wall(mm(0, 0), mm(1000, 0))];
    assert_eq!(
        tangent(items, mm(500, 0), 600 * MM, mm(500, 1000)),
        common::NO_SNAPS
    );
}

#[test]
fn tangents_to_a_circle_away_from_the_origin_touch_it_where_floats_say() {
    let (c, r) = (
        [3000.0 * MM as f64, -2000.0 * MM as f64],
        1000.0 * MM as f64,
    );
    let items = vec![circle(Of::ELEMENT, mm(3000, -2000), 1000 * MM)];
    let from = [6000.0 * MM as f64, 2000.0 * MM as f64];
    let (wx, wy) = (from[0] - c[0], from[1] - c[1]);
    let q = wx * wx + wy * wy;
    let t = (q - r * r).sqrt();
    for side in [1.0, -1.0] {
        let truth = [
            c[0] + (r * r * wx - side * r * t * wy) / q,
            c[1] + (r * r * wy + side * r * t * wx) / q,
        ];
        let pointer = st(truth[0].round() as i64, truth[1].round() as i64);
        let snaps = tangent(items.clone(), pointer, 4, mm(6000, 2000));
        assert_eq!(snaps.len(), 1, "{side}");
        assert!(rounds_to(xy(snaps[0].point), truth), "{side}: {snaps:?}");
    }
}

#[test]
fn a_last_point_within_the_tolerance_of_a_circle_counts_as_on_it() {
    // One step outside a circle of 1 m: no line touches it, where the square root alone would
    // find two points either side of the last point. Just past the tolerance, two do.
    let r = 1000 * MM;
    let t = construct_snap::TOLERANCE.steps();
    let items = vec![circle(Of::ELEMENT, mm(0, 0), r)];
    for off in [1, t] {
        assert_eq!(
            tangent(items.clone(), st(r, 0), 50 * MM, st(r + off, 0)),
            common::NO_SNAPS,
            "{off}"
        );
    }
    assert_eq!(tangent(items, st(r, 0), 50 * MM, st(r + t + 1, 0)).len(), 2);
}

#[test]
fn the_tangent_is_named_typed_and_drawn() {
    // A ring of radius 5 just below the point, and the line across the box touching its top.
    let (centre, radius) = (-2, 5);
    let top = centre + radius;
    let glyph = [
        common::stroke_ring([0, centre], radius),
        common::stroke_line(&[[-8, top], [8, top]]),
    ];
    assert_eq!(
        common::kind_json("tangent"),
        serde_json::json!({ "id": "tangent", "name": "Tangent", "keys": "st", "rank": 90,
                "glyph": glyph })
    );
}
