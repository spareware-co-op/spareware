//! Point: an item that is a point, exactly as stored.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, circle, find, found, mm, point, wall};
use construct_snap::{Class, Of};

#[test]
fn a_point_item_is_its_point() {
    let items = vec![
        point(Of::ELEMENT, mm(250, 750)),
        wall(mm(0, 0), mm(1000, 0)),
    ];
    let snaps = find(items, &common::ask(mm(260, 740), 50 * MM, &["point"]));
    assert_eq!(found(&snaps), vec![("point", [250 * MM, 750 * MM])]);
    assert_eq!(snaps[0].class, Class::Point);
    assert_eq!(snaps[0].name, "Point");
    assert_eq!(snaps[0].items, vec![0]);
}

#[test]
fn segments_and_circles_are_not_points() {
    let items = vec![
        wall(mm(0, 0), mm(10, 0)),
        circle(Of::ELEMENT, mm(0, 0), 10 * MM),
    ];
    assert_eq!(
        find(items, &common::ask(mm(0, 0), 50 * MM, &["point"])),
        common::NO_SNAPS
    );
}

#[test]
fn the_point_is_named_typed_and_drawn() {
    // An x 10 across in a ring of radius 7.
    let h = 5;
    let glyph = [
        common::stroke_line(&[[-h, -h], [h, h]]),
        common::stroke_line(&[[-h, h], [h, -h]]),
        common::stroke_ring([0, 0], 7),
    ];
    assert_eq!(
        common::kind_json("point"),
        serde_json::json!({ "id": "point", "name": "Point", "keys": "sx", "rank": 100,
                "glyph": glyph })
    );
}
