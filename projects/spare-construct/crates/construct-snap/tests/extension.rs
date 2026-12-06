//! Extension: past the end of a straight item along its line, wherever the item is, stepped from
//! the last point while the step stays past the end.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, arc, circle, find, found, mm, st, wall, with_from};
use construct_params::Length;
use construct_snap::{Class, Item, Of, shapes::Line};

fn extension(items: Vec<Item>, pointer: construct_grids::Point) -> Vec<construct_snap::Snap> {
    find(items, &common::ask(pointer, 50 * MM, &["extension"]))
}

#[test]
fn past_either_end_of_a_wall_along_its_line() {
    let items = vec![wall(mm(0, 0), mm(1000, 0))];
    let snaps = extension(items.clone(), mm(1500, 10));
    assert_eq!(found(&snaps), vec![("extension", [1500 * MM, 0])]);
    assert_eq!(snaps[0].class, Class::Along);
    assert_eq!(snaps[0].items, vec![0]);
    assert_eq!(snaps[0].name, "Extension");
    assert_eq!(
        found(&extension(items.clone(), mm(-500, -10))),
        vec![("extension", [-500 * MM, 0])]
    );
    // Beside the wall itself, level with its end, and off its line, there is none.
    assert_eq!(extension(items.clone(), mm(1000, 10)), common::NO_SNAPS);
    assert_eq!(extension(items.clone(), mm(500, 10)), common::NO_SNAPS);
    assert_eq!(extension(items, mm(1500, 100)), common::NO_SNAPS);
}

#[test]
fn a_wall_far_from_the_pointer_is_reached_along_its_line() {
    // Fifty metres past the wall's end, far beyond any box within reach.
    let items = vec![wall(mm(0, 0), mm(1000, 0))];
    assert_eq!(
        found(&extension(items, mm(50_000, 10))),
        vec![("extension", [50_000 * MM, 0])]
    );
}

#[test]
fn a_slanted_wall_s_extension_is_the_nearest_step() {
    // The line y = x past (1000, 1000) steps; from (1500, 1501) the foot is (1500.5, 1500.5),
    // a half rounding up.
    let items = vec![wall(st(0, 0), st(1000, 1000))];
    let snaps = find(items, &common::ask(st(1500, 1501), 10, &["extension"]));
    assert_eq!(found(&snaps), vec![("extension", [1501, 1501])]);
}

#[test]
fn a_line_just_beyond_reach_whose_rounded_point_is_within_it_is_looked_at() {
    // The wall from (2, -4) to (3, -9) runs along 5x + y = 6, 1.18 steps from the origin; past
    // its end at (2, -4), the point nearest the origin is (30, 6) / 26, which rounds to (1, 0),
    // within a reach of 1.
    let items = vec![wall(st(2, -4), st(3, -9))];
    let snaps = find(items, &common::ask(st(0, 0), 1, &["extension"]));
    assert_eq!(found(&snaps), vec![("extension", [1, 0])]);
}

#[test]
fn the_extension_steps_from_the_last_point_while_it_stays_past_the_end() {
    let items = vec![wall(mm(0, 0), mm(1000, 0))];
    let mut ask = with_from(common::ask(mm(1234, 10), 50 * MM, &["extension"]), mm(0, 0));
    ask.increment = Some(Length::from_mm(100));
    assert_eq!(
        found(&find(items.clone(), &ask)),
        vec![("extension", [1200 * MM, 0])]
    );
    // A metre's step lands on the end itself, not past it: the point where it is found.
    ask.increment = Some(Length::from_mm(1000));
    assert_eq!(
        found(&find(items, &ask)),
        vec![("extension", [1234 * MM, 0])]
    );
}

#[test]
fn a_slanted_wall_s_extension_steps_while_the_step_stays_past_its_end() {
    // A wall 5 m long from the origin along (3, 4); the pointer 6,122.8 mm along its line and
    // 9.6 mm off it. By 1 m increments from the origin: 6 m along, past the end. By 5 m: the
    // step is the end itself, so the point where it is found, exactly (3,673.68, 4,898.24) mm.
    let items = vec![wall(mm(0, 0), mm(3000, 4000))];
    let mut ask = with_from(
        common::ask(mm(3666, 4904), 200 * MM, &["extension"]),
        mm(0, 0),
    );
    ask.increment = Some(Length::from_mm(1000));
    assert_eq!(
        found(&find(items.clone(), &ask)),
        vec![("extension", [3600 * MM, 4800 * MM])]
    );
    ask.increment = Some(Length::from_mm(5000));
    assert_eq!(
        found(&find(items, &ask)),
        vec![("extension", [23_511_552, 31_348_736])]
    );
}

#[test]
fn curves_points_and_whole_lines_have_no_extension() {
    let r = 1000 * MM;
    let items = vec![
        arc(Of::ELEMENT, mm(0, 0), r, st(r, 0), st(0, r)),
        circle(Of::ELEMENT, mm(3000, 0), r),
        common::point(Of::ELEMENT, mm(0, 0)),
        Item::new(Of::GRID, Line::new(mm(0, 0), [1, 0]).unwrap()),
    ];
    for pointer in [mm(1000, -500), mm(-500, 1000), mm(-500, 0), mm(4000, -500)] {
        assert_eq!(
            extension(items.clone(), pointer),
            common::NO_SNAPS,
            "{pointer:?}"
        );
    }
}

#[test]
fn a_step_along_the_extension_out_of_reach_is_kept_by_where_it_was_found() {
    // 5 mm off the wall's line at 1,240 mm along, past its end, reaching 20 mm, by 100 mm from
    // its start: 1,200 mm along.
    let items = vec![wall(mm(0, 0), mm(1000, 0))];
    let mut ask = with_from(common::ask(mm(1240, 5), 20 * MM, &["extension"]), mm(0, 0));
    ask.increment = Some(Length::from_mm(100));
    assert_eq!(
        found(&find(items, &ask)),
        vec![("extension", [1200 * MM, 0])]
    );
}

#[test]
fn the_extension_is_named_typed_and_drawn() {
    // A stop 6 high at the left edge of the box, then dashes along x past it, each 3 long and 3
    // apart, the last cut at the edge.
    let glyph = [
        common::stroke_line(&[[-8, -3], [-8, 3]]),
        common::stroke_line(&[[-5, 0], [-5 + 3, 0]]),
        common::stroke_line(&[[1, 0], [1 + 3, 0]]),
        common::stroke_line(&[[7, 0], [8, 0]]),
    ];
    assert_eq!(
        common::kind_json("extension"),
        serde_json::json!({ "id": "extension", "name": "Extension", "keys": "sh", "rank": 130,
                "glyph": glyph })
    );
}

#[test]
fn an_extension_step_past_half_an_increment_from_the_point_found_is_not_taken() {
    // Past the end of a wall along x, from (3,000, 300) mm, 200 mm increments: the foot (3,000, 0)
    // is 300 mm away, two increments round it, and the 400 mm ring crosses the line 264.6 mm
    // either side of the foot, past half an increment: the point found is kept.
    let items = vec![wall(mm(0, 0), mm(1000, 0))];
    let mut ask = with_from(
        common::ask(mm(3000, 5), 20 * MM, &["extension"]),
        mm(3000, 300),
    );
    ask.increment = Some(Length::from_mm(200));
    assert_eq!(
        found(&find(items, &ask)),
        vec![("extension", [3000 * MM, 0])]
    );
}
