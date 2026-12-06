//! Endpoint: the ends of segments and arcs, exactly as stored, and only within reach.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, arc, circle, find, found, mm, point, st, wall};
use construct_snap::{Class, Of};

#[test]
fn a_segment_has_two_ends() {
    let items = vec![wall(mm(0, 0), mm(3000, 0))];
    let near_start = find(items.clone(), &common::ask(mm(10, 5), 50 * MM, &["end"]));
    assert_eq!(found(&near_start), vec![("end", [0, 0])]);
    let near_end = find(items, &common::ask(mm(2990, -5), 50 * MM, &["end"]));
    assert_eq!(found(&near_end), vec![("end", [3000 * MM, 0])]);
    assert_eq!(near_end[0].class, Class::Point);
    assert_eq!(near_end[0].items, vec![0]);
    assert_eq!(near_end[0].name, "Endpoint");
}

#[test]
fn an_arc_s_ends_are_its_stored_points_even_a_little_off_its_circle() {
    // A quarter arc of radius 1 m about the origin whose start is 30 steps outside its circle.
    let start = st(1000 * MM + 30, 0);
    let items = vec![arc(Of::ELEMENT, mm(0, 0), 1000 * MM, start, mm(0, 1000))];
    let snaps = find(items.clone(), &common::ask(mm(1001, 1), 10 * MM, &["end"]));
    assert_eq!(found(&snaps), vec![("end", [1000 * MM + 30, 0])]);
    let snaps = find(items, &common::ask(mm(2, 999), 10 * MM, &["end"]));
    assert_eq!(found(&snaps), vec![("end", [0, 1000 * MM])]);
}

#[test]
fn circles_and_points_have_no_ends() {
    let items = vec![
        circle(Of::ELEMENT, mm(0, 0), 1000 * MM),
        point(Of::ELEMENT, mm(1000, 0)),
    ];
    assert_eq!(
        find(items, &common::ask(mm(1000, 0), 50 * MM, &["end"])),
        common::NO_SNAPS
    );
    // Nor do a circle, a point or a whole line at the origin, with the pointer there.
    let items = vec![
        circle(Of::ELEMENT, mm(0, 0), 1000 * MM),
        point(Of::ELEMENT, mm(0, 0)),
        construct_snap::Item::new(
            Of::GRID,
            construct_snap::shapes::Line::new(mm(0, 0), [1, 0]).unwrap(),
        ),
    ];
    assert_eq!(
        find(items, &common::ask(mm(0, 0), 2, &["end"])),
        common::NO_SNAPS
    );
}

#[test]
fn an_end_exactly_at_the_reach_is_found_and_one_step_further_is_not() {
    let items = vec![wall(st(0, 0), st(100_000, 0))];
    // 3-4-5: the end at the origin is exactly 5,000 steps from (3,000, 4,000).
    let at = find(
        items.clone(),
        &common::ask(st(3_000, 4_000), 5_000, &["end"]),
    );
    assert_eq!(found(&at), vec![("end", [0, 0])]);
    assert_eq!(
        find(items, &common::ask(st(3_000, 4_000), 4_999, &["end"])),
        common::NO_SNAPS
    );
}

#[test]
fn ends_of_any_sort_of_item_are_found() {
    let items = vec![common::segment(Of::GRID, mm(0, 0), mm(0, 5000))];
    let snaps = find(items, &common::ask(mm(3, 4995), 20 * MM, &["end"]));
    assert_eq!(found(&snaps), vec![("end", [0, 5000 * MM])]);
}

#[test]
fn an_arc_s_stored_end_outside_its_circle_s_box_is_looked_at() {
    // A quarter arc of radius 1 m whose start is 60 steps outside its circle: the pointer 20
    // steps past that start is 80 steps from the circle's box, out of a reach of 30.
    let start = st(1000 * MM + 60, 0);
    let items = vec![arc(Of::ELEMENT, mm(0, 0), 1000 * MM, start, mm(0, 1000))];
    let snaps = find(items, &common::ask(st(1000 * MM + 80, 0), 30, &["end"]));
    assert_eq!(found(&snaps), vec![("end", [1000 * MM + 60, 0])]);
}

#[test]
fn the_endpoint_is_named_typed_and_drawn() {
    // A square 12 across about the point.
    let h = 6;
    let glyph = [common::stroke_loop(&[[-h, -h], [h, -h], [h, h], [-h, h]])];
    assert_eq!(
        common::kind_json("end"),
        serde_json::json!({ "id": "end", "name": "Endpoint", "keys": "se", "rank": 20,
                "glyph": glyph })
    );
}
