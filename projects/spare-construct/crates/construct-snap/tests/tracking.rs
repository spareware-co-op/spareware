//! Tracking: where tracking lines cross each other and items, and the point of a tracking line
//! nearest the pointer.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, circle, find, found, mm, points, st, wall, with_tracks};
use construct_snap::{Class, Of, SnapError, Track};

fn tracking(
    items: Vec<construct_snap::Item>,
    pointer: construct_grids::Point,
    reach: i64,
    tracks: Vec<Track>,
) -> Vec<construct_snap::Snap> {
    find(
        items,
        &with_tracks(common::ask(pointer, reach, &["tracking"]), tracks),
    )
}

#[test]
fn two_tracking_lines_cross_where_a_corner_lines_up_with_another() {
    // Across through (0, 3) m and up through (5, 0) m: (5, 3) m.
    let tracks = vec![
        Track::across(mm(0, 3000)).unwrap(),
        Track::up(mm(5000, 0)).unwrap(),
    ];
    let snaps = tracking(Vec::new(), mm(5010, 2990), 50 * MM, tracks);
    assert_eq!(snaps[0].kind, "tracking");
    assert_eq!(snaps[0].name, "Tracking");
    assert_eq!(snaps[0].class, Class::Point);
    assert_eq!(common::xy(snaps[0].point), [5000 * MM, 3000 * MM]);
    assert_eq!(snaps[0].tracks, vec![0, 1]);
    assert_eq!(snaps[0].items, Vec::<usize>::new());
}

#[test]
fn a_tracking_line_crosses_a_wall_and_a_circle() {
    let tracks = vec![Track::across(mm(-9000, 1000)).unwrap()];
    let items = vec![
        wall(mm(2000, 0), mm(2000, 4000)),
        circle(Of::Element, mm(0, 0), 1000 * MM),
    ];
    let snaps = tracking(items.clone(), mm(2010, 1010), 50 * MM, tracks.clone());
    assert_eq!(found(&snaps)[0], ("tracking", [2000 * MM, 1000 * MM]));
    assert_eq!(snaps[0].items, vec![0]);
    assert_eq!(snaps[0].tracks, vec![0]);
    // It touches the top of the circle.
    let snaps = tracking(items, mm(0, 1010), 50 * MM, tracks);
    assert_eq!(found(&snaps)[0], ("tracking", [0, 1000 * MM]));
    assert_eq!(snaps[0].items, vec![1]);
}

#[test]
fn along_a_tracking_line_the_pointer_lands_on_it() {
    let tracks = vec![Track::new(mm(0, 0), [1, 1]).unwrap()];
    let snaps = tracking(Vec::new(), st(10, 0), 10, tracks);
    assert_eq!(found(&snaps), vec![("tracking", [5, 5])]);
    assert_eq!(snaps[0].class, Class::Along);
}

#[test]
fn parallel_tracking_lines_do_not_cross() {
    let tracks = vec![
        Track::across(mm(0, 0)).unwrap(),
        Track::across(mm(0, 1)).unwrap(),
    ];
    let snaps = tracking(Vec::new(), mm(0, 0), 2 * MM, tracks);
    assert!(snaps.iter().all(|s| s.class == Class::Along));
    assert_eq!(points(&snaps), vec![[0, 0], [0, MM]]);
}

#[test]
fn a_tracking_line_needs_a_direction_and_a_place_within_the_limit() {
    assert_eq!(Track::new(mm(0, 0), [0, 0]), Err(SnapError::ZeroLength));
    assert_eq!(
        Track::new(mm(0, 0), [construct_snap::MOST_DIRECTION + 1, 0]),
        Err(SnapError::OutOfRange)
    );
    assert_eq!(
        Track::new(mm(0, 0), [0, -construct_snap::MOST_DIRECTION - 1]),
        Err(SnapError::OutOfRange)
    );
    assert!(
        Track::new(
            mm(0, 0),
            [
                construct_snap::MOST_DIRECTION,
                -construct_snap::MOST_DIRECTION
            ]
        )
        .is_ok()
    );
    assert_eq!(Track::across(st(1 << 41, 0)), Err(SnapError::OutOfRange));
    let track = Track::up(mm(7, 8)).unwrap();
    assert_eq!(track.through(), mm(7, 8));
    assert_eq!(track.direction(), [0, 1]);
}
