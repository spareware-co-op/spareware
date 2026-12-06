//! Centre: a circle's or an arc's centre, exactly as stored.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, arc, circle, find, found, mm, point, st, wall};
use construct_snap::{Class, Of};

#[test]
fn circles_and_arcs_have_their_centres() {
    let items = vec![
        circle(Of::ELEMENT, mm(100, 200), 300 * MM),
        arc(
            Of::GRID,
            mm(5000, 0),
            1000 * MM,
            mm(6000, 0),
            mm(5000, 1000),
        ),
    ];
    let snaps = find(
        items.clone(),
        &common::ask(mm(110, 190), 50 * MM, &["centre"]),
    );
    assert_eq!(found(&snaps), vec![("centre", [100 * MM, 200 * MM])]);
    assert_eq!(snaps[0].class, Class::Point);
    assert_eq!(snaps[0].name, "Centre");
    let snaps = find(items, &common::ask(mm(5000, 30), 50 * MM, &["centre"]));
    assert_eq!(found(&snaps), vec![("centre", [5000 * MM, 0])]);
    assert_eq!(snaps[0].items, vec![1]);
}

#[test]
fn a_centre_is_offered_when_the_pointer_is_on_its_circle_or_near_it() {
    // The pointer on the circle, its centre 1 m away: the centre is offered, ranked by how near
    // the pointer is to the circle, before the circle's nearest point.
    let r = 1000 * MM;
    let items = vec![circle(Of::ELEMENT, mm(0, 0), r)];
    let snaps = find(
        items.clone(),
        &common::ask(mm(1000, 20), 50 * MM, &["centre", "nearest"]),
    );
    assert_eq!(found(&snaps)[0], ("centre", [0, 0]));
    assert_eq!(snaps[1].kind, "nearest");
    // Just within reach of the circle, and just out of it.
    let on = |x: i64| find(items.clone(), &common::ask(st(r + x, 0), 50, &["centre"]));
    assert_eq!(found(&on(50)), vec![("centre", [0, 0])]);
    assert_eq!(on(51), common::NO_SNAPS);
    assert_eq!(found(&on(-50)), vec![("centre", [0, 0])]);
    assert_eq!(on(-51), common::NO_SNAPS);
    // Half way between the circle and its centre: neither is within reach.
    assert_eq!(
        find(items, &common::ask(mm(500, 0), 50 * MM, &["centre"])),
        common::NO_SNAPS
    );
    // On an arc, and on its circle where the arc is not: offered, then not.
    let quarter = vec![arc(Of::ELEMENT, mm(0, 0), r, mm(1000, 0), mm(0, 1000))];
    let snaps = find(
        quarter.clone(),
        &common::ask(mm(707, 707), 50 * MM, &["centre"]),
    );
    assert_eq!(found(&snaps), vec![("centre", [0, 0])]);
    assert_eq!(
        find(quarter, &common::ask(mm(-707, -707), 50 * MM, &["centre"])),
        common::NO_SNAPS
    );
}

#[test]
fn segments_and_points_have_no_centre() {
    let items = vec![wall(mm(-10, 0), mm(10, 0)), point(Of::ELEMENT, mm(0, 0))];
    assert_eq!(
        find(items, &common::ask(mm(0, 0), 50 * MM, &["centre"])),
        common::NO_SNAPS
    );
}

#[test]
fn a_corner_within_reach_comes_before_a_centre_offered_through_its_circle() {
    // The pointer 9.5 mm from a wall's corner and 1 mm from a circle whose centre is 301 mm off:
    // the corner first, though the circle is nearer, then the centre.
    let items = vec![
        wall(mm(0, 0), mm(1000, 0)),
        circle(Of::ELEMENT, mm(0, 310), 300 * MM),
    ];
    let snaps = find(items, &common::ask(mm(3, 9), 20 * MM, &["end", "centre"]));
    assert_eq!(
        found(&snaps),
        vec![("end", [0, 0]), ("centre", [0, 310 * MM])]
    );
}

#[test]
fn the_centre_is_named_typed_and_drawn() {
    // A ring about the point with a small cross, 4 across, at the point itself.
    let arm = 2;
    let glyph = [
        common::stroke_ring([0, 0], 7),
        common::stroke_line(&[[-arm, 0], [arm, 0]]),
        common::stroke_line(&[[0, -arm], [0, arm]]),
    ];
    assert_eq!(
        common::kind_json("centre"),
        serde_json::json!({ "id": "centre", "name": "Centre", "keys": "sc", "rank": 40,
                "glyph": glyph })
    );
}
