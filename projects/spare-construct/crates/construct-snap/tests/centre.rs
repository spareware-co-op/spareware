//! Centre: a circle's or an arc's centre, exactly as stored.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, arc, circle, find, found, mm, point, wall};
use construct_snap::{Class, Of};

#[test]
fn circles_and_arcs_have_their_centres() {
    let items = vec![
        circle(Of::Element, mm(100, 200), 300 * MM),
        arc(
            Of::Grid,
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
fn a_centre_is_found_only_within_reach_of_it() {
    // The circle passes near the pointer, but its centre is 1 m away.
    let items = vec![circle(Of::Element, mm(0, 0), 1000 * MM)];
    assert_eq!(
        find(items, &common::ask(mm(1000, 0), 50 * MM, &["centre"])),
        common::NO_SNAPS
    );
}

#[test]
fn segments_and_points_have_no_centre() {
    let items = vec![wall(mm(-10, 0), mm(10, 0)), point(Of::Element, mm(0, 0))];
    assert_eq!(
        find(items, &common::ask(mm(0, 0), 50 * MM, &["centre"])),
        common::NO_SNAPS
    );
}
