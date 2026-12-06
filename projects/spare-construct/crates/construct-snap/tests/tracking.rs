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
        circle(Of::ELEMENT, mm(0, 0), 1000 * MM),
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

#[test]
fn along_a_tracking_line_the_point_steps_by_the_increment_from_the_last_point() {
    let tracks = vec![Track::across(mm(0, 500)).unwrap()];
    let mut ask = with_tracks(
        common::with_from(
            common::ask(mm(1234, 505), 100 * MM, &["tracking"]),
            mm(0, 500),
        ),
        tracks,
    );
    ask.increment = Some(construct_params::Length::from_mm(100));
    assert_eq!(
        found(&find(vec![], &ask)),
        vec![("tracking", [1200 * MM, 500 * MM])]
    );
    // The other way along it: the step on that side, not the one on this.
    ask.pointer = mm(-1234, 505);
    assert_eq!(
        found(&find(vec![], &ask)),
        vec![("tracking", [-1200 * MM, 500 * MM])]
    );
}

#[test]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "test code; the rules are for the crate's own code"
)]
fn tracking_lines_across_and_up_a_turned_frame() {
    let deg = |d: i64| construct_params::Angle::from_units(d * 9_000_000);
    let long = (1i64 << 39) as f64;
    // Whole quarter turns are exact.
    assert_eq!(
        Track::at(mm(0, 0), deg(0)).unwrap().direction(),
        [1 << 39, 0]
    );
    assert_eq!(
        Track::at(mm(0, 0), deg(90)).unwrap().direction(),
        [0, 1 << 39]
    );
    assert_eq!(
        Track::at(mm(0, 0), deg(180)).unwrap().direction(),
        [-(1 << 39), 0]
    );
    // A frame turned 30 degrees: across at 30 and up at 120, each the nearest steps to 2^39 long.
    let [across, up] = Track::frame(mm(1000, 0), deg(30)).unwrap();
    let (c, s) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
    let near = |got: [i64; 2], want: [f64; 2]| {
        got.iter()
            .zip(want)
            .all(|(&g, w)| (g as f64 - w).abs() <= 1.0)
    };
    assert!(near(across.direction(), [long * c, long * s]), "{across:?}");
    assert!(near(up.direction(), [-long * s, long * c]), "{up:?}");
    assert_eq!(across.through(), mm(1000, 0));
    // The pointer a little off the across line 2 m along it lands on the line.
    let [dx, dy] = across.direction().map(|v| v as f64);
    let along = 2000.0 * MM as f64;
    let pointer = [1000.0 * MM as f64 + along * c, along * s + 10.0];
    let t = ((pointer[0] - 1000.0 * MM as f64) * dx + pointer[1] * dy) / (dx * dx + dy * dy);
    let truth = [1000.0 * MM as f64 + t * dx, t * dy];
    let snaps = tracking(
        vec![],
        st(pointer[0] as i64, pointer[1] as i64),
        10 * MM,
        vec![across, up],
    );
    assert_eq!(snaps.len(), 1);
    assert!(
        common::rounds_to(common::xy(snaps[0].point), truth),
        "{snaps:?}"
    );
}

#[test]
fn a_step_along_a_tracking_line_out_of_reach_is_kept_by_where_it_was_found() {
    // 5 mm off the line at 1,240 mm along, reaching 20 mm, by 100 mm: 1,200 mm along.
    let tracks = vec![Track::across(mm(0, 500)).unwrap()];
    let mut ask = with_tracks(
        common::with_from(
            common::ask(mm(1240, 505), 20 * MM, &["tracking"]),
            mm(0, 500),
        ),
        tracks,
    );
    ask.increment = Some(construct_params::Length::from_mm(100));
    assert_eq!(
        found(&find(vec![], &ask)),
        vec![("tracking", [1200 * MM, 500 * MM])]
    );
}

#[test]
fn tracking_is_named_typed_and_drawn() {
    // A cross, 14 across and 14 up.
    let h = 7;
    let glyph = [
        common::stroke_line(&[[-h, 0], [h, 0]]),
        common::stroke_line(&[[0, -h], [0, h]]),
    ];
    assert_eq!(
        common::kind_json("tracking"),
        serde_json::json!({ "id": "tracking", "name": "Tracking", "keys": null, "rank": 110,
                "glyph": glyph })
    );
}

#[test]
fn a_tracking_step_past_half_an_increment_from_the_point_found_is_not_taken() {
    // A tracking line up through the origin, from (300, 0) mm, 200 mm increments: the pointer's
    // foot (0, 10) mm is 300.2 mm away, two increments round it, and the 400 mm ring crosses the
    // line at y = +-264.6 mm, 254.6 mm from the foot, past half an increment: the point found is
    // kept.
    let tracks = vec![Track::up(mm(0, 0)).unwrap()];
    let mut ask = common::with_from(
        with_tracks(common::ask(mm(5, 10), 20 * MM, &["tracking"]), tracks),
        mm(300, 0),
    );
    ask.increment = Some(construct_params::Length::from_mm(200));
    assert_eq!(
        found(&find(Vec::new(), &ask)),
        vec![("tracking", [0, 10 * MM])]
    );
}
