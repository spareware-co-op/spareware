//! Parallel: from the last point picked, the line parallel to a straight item a person has paused
//! on; the point of it nearest the pointer and where it crosses items near the pointer.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, circle, find, found, mm, wall, with_from};
use construct_params::Length;
use construct_snap::{Ask, Class, Of};

fn paused(pointer: construct_grids::Point, from: construct_grids::Point, on: Vec<usize>) -> Ask {
    let mut ask = with_from(common::ask(pointer, 50 * MM, &["parallel"]), from);
    ask.paused = on;
    ask
}

#[test]
fn the_line_through_the_last_point_parallel_to_a_wall_paused_on() {
    let items = vec![wall(mm(0, 0), mm(1000, 0))];
    let snaps = find(items.clone(), &paused(mm(2500, 310), mm(0, 300), vec![0]));
    assert_eq!(found(&snaps), vec![("parallel", [2500 * MM, 300 * MM])]);
    assert_eq!(snaps[0].class, Class::Along);
    assert_eq!(snaps[0].items, vec![0]);
    assert_eq!(snaps[0].name, "Parallel");
    // Not paused on, or nothing drawn from: none.
    assert_eq!(
        find(items.clone(), &paused(mm(2500, 310), mm(0, 300), vec![])),
        common::NO_SNAPS
    );
    let mut ask = paused(mm(2500, 310), mm(0, 300), vec![0]);
    ask.from = None;
    assert_eq!(find(items, &ask), common::NO_SNAPS);
}

#[test]
fn where_the_parallel_line_crosses_an_item_is_a_particular_point() {
    let items = vec![wall(mm(0, 0), mm(1000, 0)), wall(mm(600, 0), mm(600, 1000))];
    let snaps = find(items, &paused(mm(605, 305), mm(0, 300), vec![0]));
    assert_eq!(
        found(&snaps),
        vec![
            ("parallel", [600 * MM, 300 * MM]),
            ("parallel", [605 * MM, 300 * MM])
        ]
    );
    assert_eq!(snaps[0].class, Class::Point);
    assert_eq!(snaps[0].items, vec![0, 1]);
}

#[test]
fn a_curve_paused_on_has_no_parallel() {
    let items = vec![circle(Of::ELEMENT, mm(0, 0), 1000 * MM)];
    assert_eq!(
        find(items, &paused(mm(2500, 310), mm(0, 300), vec![0])),
        common::NO_SNAPS
    );
}

#[test]
fn along_the_parallel_line_the_point_steps_from_the_last_point() {
    let items = vec![wall(mm(0, 0), mm(1000, 0))];
    let mut ask = paused(mm(1234, 310), mm(0, 300), vec![0]);
    ask.increment = Some(Length::from_mm(100));
    assert_eq!(
        found(&find(items, &ask)),
        vec![("parallel", [1200 * MM, 300 * MM])]
    );
}

#[test]
fn a_step_along_the_parallel_line_out_of_reach_is_kept_by_where_it_was_found() {
    // 5 mm off the parallel line at 1,240 mm along, reaching 20 mm, by 100 mm: 1,200 mm along.
    let items = vec![wall(mm(0, 0), mm(1000, 0))];
    let mut ask = with_from(
        common::ask(mm(1240, 305), 20 * MM, &["parallel"]),
        mm(0, 300),
    );
    ask.paused = vec![0];
    ask.increment = Some(Length::from_mm(100));
    assert_eq!(
        found(&find(items, &ask)),
        vec![("parallel", [1200 * MM, 300 * MM])]
    );
}

#[test]
fn parallel_is_named_typed_and_drawn() {
    // Two strokes rising 14 over 10, 4 apart along x.
    let stroke = |x: i64| common::stroke_line(&[[x, -7], [x + 10, 7]]);
    let glyph = [stroke(-7), stroke(-3)];
    assert_eq!(
        common::kind_json("parallel"),
        serde_json::json!({ "id": "parallel", "name": "Parallel", "keys": null, "rank": 120,
                "glyph": glyph })
    );
}

#[test]
fn a_parallel_step_is_always_within_half_an_increment_and_is_taken() {
    // The parallel line runs through the last point, so its step moves the point found by half
    // an increment at most: 1,250 mm along by 100 mm is a half, up to 1,300 mm, and is taken.
    let items = vec![wall(mm(0, 0), mm(1000, 0))];
    let mut ask = paused(mm(1250, 305), mm(0, 300), vec![0]);
    ask.increment = Some(Length::from_mm(100));
    assert_eq!(
        found(&find(items, &ask)),
        vec![("parallel", [1300 * MM, 300 * MM])]
    );
}
