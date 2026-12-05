//! Quadrant: a circle's four points across and up from its centre, and those on an arc.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, arc, circle, find, mm, points, st, wall};
use construct_snap::Of;

#[test]
fn a_circle_has_four_quadrants() {
    let items = vec![circle(Of::Element, mm(1000, 1000), 500 * MM)];
    let snaps = find(items, &common::ask(mm(1000, 1000), 600 * MM, &["quadrant"]));
    assert_eq!(
        points(&snaps),
        vec![
            [500 * MM, 1000 * MM],
            [1000 * MM, 500 * MM],
            [1000 * MM, 1500 * MM],
            [1500 * MM, 1000 * MM]
        ]
    );
    assert!(snaps.iter().all(|s| s.name == "Quadrant"));
}

/// The point at `deg` degrees on the circle of radius `r` about the origin, to the nearest step.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn at(r: i64, deg: f64) -> construct_grids::Point {
    let t = deg.to_radians();
    st(
        (r as f64 * t.cos()).round() as i64,
        (r as f64 * t.sin()).round() as i64,
    )
}

#[test]
fn an_arc_has_the_quadrants_it_passes() {
    // From 10 degrees round to 100 degrees: only the top.
    let r = 1000 * MM;
    let items = vec![arc(Of::Element, mm(0, 0), r, at(r, 10.0), at(r, 100.0))];
    let snaps = find(items, &common::ask(mm(0, 0), 2 * r, &["quadrant"]));
    assert_eq!(points(&snaps), vec![[0, r]]);
}

#[test]
fn an_arc_s_ends_on_quadrants_count_and_its_far_side_does_not() {
    // A half circle from (r, 0) round to (-r, 0): both ends and the top, not the bottom.
    let r = 1000 * MM;
    let items = vec![arc(Of::Element, mm(0, 0), r, st(r, 0), st(-r, 0))];
    let snaps = find(items, &common::ask(mm(0, 0), 2 * r, &["quadrant"]));
    assert_eq!(points(&snaps), vec![[-r, 0], [0, r], [r, 0]]);
    // The other half: from (-r, 0) round to (r, 0) through the bottom.
    let items = vec![arc(Of::Element, mm(0, 0), r, st(-r, 0), st(r, 0))];
    let snaps = find(items, &common::ask(mm(0, 0), 2 * r, &["quadrant"]));
    assert_eq!(points(&snaps), vec![[-r, 0], [0, -r], [r, 0]]);
}

#[test]
fn an_arc_across_the_start_of_the_turn_has_its_right_hand_quadrant() {
    let r = 1000 * MM;
    let items = vec![arc(Of::Element, mm(0, 0), r, at(r, 315.0), at(r, 45.0))];
    let snaps = find(items, &common::ask(mm(0, 0), 2 * r, &["quadrant"]));
    assert_eq!(points(&snaps), vec![[r, 0]]);
}

#[test]
fn segments_have_no_quadrants() {
    let items = vec![wall(mm(0, 0), mm(1000, 0))];
    assert_eq!(
        find(items, &common::ask(mm(1000, 0), 2000 * MM, &["quadrant"])),
        common::NO_SNAPS
    );
}

/// The point at `deg` degrees on the circle of radius `r` about `centre`, to the nearest step.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn around(centre: [i64; 2], r: i64, deg: f64) -> construct_grids::Point {
    let t = deg.to_radians();
    st(
        centre[0] + (r as f64 * t.cos()).round() as i64,
        centre[1] + (r as f64 * t.sin()).round() as i64,
    )
}

#[test]
fn an_arc_away_from_the_origin_keeps_the_quadrants_between_its_ends() {
    let r = 1000 * MM;
    for centre in [
        [5000 * MM, 3000 * MM],
        [-7000 * MM, -2000 * MM],
        [3000 * MM, -9000 * MM],
    ] {
        let [x, y] = centre;
        let middle = st(x, y);
        let quadrants = |from: f64, to: f64| {
            let items = vec![arc(
                Of::Element,
                middle,
                r,
                around(centre, r, from),
                around(centre, r, to),
            )];
            points(&find(items, &common::ask(middle, r + MM, &["quadrant"])))
        };
        assert_eq!(quadrants(30.0, 120.0), vec![[x, y + r]], "{centre:?}");
        assert_eq!(
            quadrants(120.0, 30.0),
            vec![[x - r, y], [x, y - r], [x + r, y]],
            "{centre:?}"
        );
        assert_eq!(quadrants(300.0, 30.0), vec![[x + r, y]], "{centre:?}");
        assert_eq!(quadrants(200.0, 280.0), vec![[x, y - r]], "{centre:?}");
        assert_eq!(
            quadrants(100.0, 170.0),
            common::NO_POINTS.to_vec(),
            "{centre:?}"
        );
        // An arc that starts at a quadrant keeps it: the start's own direction is on the arc.
        assert_eq!(
            quadrants(0.0, 90.0),
            vec![[x, y + r], [x + r, y]],
            "{centre:?}"
        );
        assert_eq!(
            quadrants(90.0, 200.0),
            vec![[x - r, y], [x, y + r]],
            "{centre:?}"
        );
    }
}
