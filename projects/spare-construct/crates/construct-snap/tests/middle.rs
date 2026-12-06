//! Midpoint: a segment's middle, exact and rounded a half up; an arc's middle on its circle half
//! way round, checked against angles worked out in floating point.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, arc, circle, find, found, mm, rounds_to, st, wall, xy};
use construct_snap::{Class, Of};

#[test]
fn a_segment_s_middle_is_exact() {
    let items = vec![wall(mm(0, 0), mm(3000, 1000))];
    let snaps = find(items, &common::ask(mm(1490, 510), 50 * MM, &["middle"]));
    assert_eq!(found(&snaps), vec![("middle", [1500 * MM, 500 * MM])]);
    assert_eq!(snaps[0].class, Class::Point);
    assert_eq!(snaps[0].name, "Midpoint");
}

#[test]
fn half_a_step_rounds_up_on_either_side_of_the_origin() {
    // (0 + 3) / 2 = 1.5 -> 2; (-3 + 0) / 2 = -1.5 -> -1.
    let items = vec![wall(st(0, -3), st(3, 0))];
    let snaps = find(items, &common::ask(st(0, 0), 100, &["middle"]));
    assert_eq!(found(&snaps), vec![("middle", [2, -1])]);
}

fn true_middle(centre: [f64; 2], r: f64, from_deg: f64, to_deg: f64) -> [f64; 2] {
    let mut to = to_deg;
    if to <= from_deg {
        to += 360.0;
    }
    let mid = f64::midpoint(from_deg, to).to_radians();
    [centre[0] + r * mid.cos(), centre[1] + r * mid.sin()]
}

fn arc_at(r: i64, from_deg: f64, to_deg: f64) -> (construct_snap::Item, [f64; 2]) {
    let middle = [1_234_567.0, -7_654_321.0];
    let end = |deg: f64| {
        let turn = deg.to_radians();
        st(
            (middle[0] + r as f64 * turn.cos()).round() as i64,
            (middle[1] + r as f64 * turn.sin()).round() as i64,
        )
    };
    let centre = st(middle[0] as i64, middle[1] as i64);
    // The ends, rounded to the grid, are what the arc's directions are taken from.
    let (start, finish) = (end(from_deg), end(to_deg));
    let direction = |at: construct_grids::Point| {
        let [x, y] = xy(at);
        (y as f64 - middle[1])
            .atan2(x as f64 - middle[0])
            .to_degrees()
            .rem_euclid(360.0)
    };
    let truth = true_middle(middle, r as f64, direction(start), direction(finish));
    (arc(Of::ELEMENT, centre, r, start, finish), truth)
}

#[test]
fn an_arc_s_middle_is_half_way_round_from_its_start_to_its_end() {
    let r = 7_000 * MM + 13;
    for (from, to) in [
        (0.0, 90.0),
        (10.0, 100.0),
        (0.0, 270.0),
        (315.0, 45.0),
        (200.0, 10.0),
        (33.3, 33.4),
        (90.0, 89.0),
    ] {
        let (item, truth) = arc_at(r, from, to);
        let pointer = st(truth[0].round() as i64, truth[1].round() as i64);
        let snaps = find(vec![item], &common::ask(pointer, 100, &["middle"]));
        assert_eq!(snaps.len(), 1, "{from} to {to}");
        assert!(
            rounds_to(xy(snaps[0].point), truth),
            "{from} to {to}: {:?} vs {truth:?}",
            snaps[0].point
        );
    }
}

#[test]
fn a_half_circle_s_middle_is_exactly_at_the_top() {
    let items = vec![arc(
        Of::ELEMENT,
        mm(0, 0),
        2000 * MM,
        mm(2000, 0),
        mm(-2000, 0),
    )];
    let snaps = find(items, &common::ask(mm(1, 1999), 10 * MM, &["middle"]));
    assert_eq!(found(&snaps), vec![("middle", [0, 2000 * MM])]);
}

#[test]
fn a_circle_has_no_middle() {
    let items = vec![circle(Of::ELEMENT, mm(0, 0), 1000 * MM)];
    assert_eq!(
        find(items, &common::ask(mm(0, 1000), 2000 * MM, &["middle"])),
        common::NO_SNAPS
    );
}

#[test]
fn an_arc_s_middle_is_half_way_round_whichever_way_it_runs() {
    // From the top to the right: anticlockwise the long way, its middle at 225 degrees;
    // clockwise the short way, at 45.
    let r = 1000 * MM;
    let half = (0.5f64).sqrt() * r as f64;
    let near = |x: f64, y: f64| st(x as i64, y as i64);
    let long = vec![arc(Of::ELEMENT, mm(0, 0), r, st(0, r), st(r, 0))];
    let snaps = find(long, &common::ask(near(-half, -half), 10 * MM, &["middle"]));
    assert_eq!(snaps.len(), 1);
    assert!(rounds_to(xy(snaps[0].point), [-half, -half]), "{snaps:?}");
    let short = vec![common::clockwise(
        Of::ELEMENT,
        mm(0, 0),
        r,
        st(0, r),
        st(r, 0),
    )];
    let snaps = find(short, &common::ask(near(half, half), 10 * MM, &["middle"]));
    assert_eq!(snaps.len(), 1);
    assert!(rounds_to(xy(snaps[0].point), [half, half]), "{snaps:?}");
}

#[test]
fn the_midpoint_is_named_typed_and_drawn() {
    // A triangle standing on a base 14 wide, 5 below the point, its top 7 above.
    let glyph = [common::stroke_loop(&[[-7, -5], [7, -5], [0, 7]])];
    assert_eq!(
        common::kind_json("middle"),
        serde_json::json!({ "id": "middle", "name": "Midpoint", "keys": "sm", "rank": 30,
                "glyph": glyph })
    );
}
