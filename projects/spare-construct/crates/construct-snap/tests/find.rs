//! The finder: which kinds are asked, what is within reach, how snaps are ranked and merged, and
//! what is refused.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, circle, find, found, mm, segment, st, wall, with_from};
use construct_grids::LIMIT;
use construct_params::Length;
use construct_snap::{Ask, Class, KINDS, Of, Scene, SnapError};

#[test]
fn a_particular_point_wins_over_a_nearer_point_along_a_wall() {
    let items = vec![wall(mm(0, 0), mm(4000, 0))];
    // The pointer is on the wall, 30 mm from its end: the end comes first, the nearest point after.
    let snaps = find(items, &Ask::new(mm(3970, 0), Length::from_mm(50)));
    assert_eq!(
        found(&snaps),
        vec![("end", [4000 * MM, 0]), ("nearest", [3970 * MM, 0])]
    );
    assert_eq!(snaps[0].class, Class::Point);
    assert_eq!(snaps[1].class, Class::Along);
}

#[test]
fn the_nearer_of_two_particular_points_wins() {
    let items = vec![wall(mm(0, 0), mm(100, 0))];
    let snaps = find(items, &common::ask(mm(40, 0), 70 * MM, &["end", "middle"]));
    assert_eq!(
        found(&snaps),
        vec![
            ("middle", [50 * MM, 0]),
            ("end", [0, 0]),
            ("end", [100 * MM, 0])
        ]
    );
}

#[test]
fn at_one_place_the_list_s_order_names_it_and_both_items_are_kept() {
    // Two walls meeting at a corner: the end of each, and their crossing, at the same point.
    let items = vec![
        wall(mm(0, 0), mm(3000, 0)),
        wall(mm(3000, 0), mm(3000, 3000)),
    ];
    let snaps = find(
        items,
        &common::ask(mm(2990, 10), 50 * MM, &["intersection", "end"]),
    );
    assert_eq!(
        found(&snaps),
        vec![("end", [3000 * MM, 0]), ("intersection", [3000 * MM, 0])]
    );
    assert_eq!(snaps[0].items, vec![0, 1]);
    assert_eq!(snaps[1].items, vec![0, 1]);
}

#[test]
fn only_the_kinds_asked_for_are_found() {
    let items = vec![wall(mm(0, 0), mm(4000, 0))];
    assert_eq!(
        find(items.clone(), &common::ask(mm(3990, 0), 50 * MM, &[])),
        common::NO_SNAPS
    );
    let snaps = find(
        items,
        &common::ask(mm(3990, 0), 50 * MM, &["nearest", "nearest"]),
    );
    assert_eq!(found(&snaps), vec![("nearest", [3990 * MM, 0])]);
}

#[test]
fn an_item_out_of_reach_is_not_looked_at() {
    let items = vec![wall(mm(0, 0), mm(4000, 0)), wall(mm(0, 100), mm(4000, 100))];
    let snaps = find(items, &common::ask(mm(2000, 10), 50 * MM, &["nearest"]));
    assert_eq!(found(&snaps), vec![("nearest", [2000 * MM, 0])]);
    assert_eq!(snaps[0].items, vec![0]);
}

#[test]
fn the_reach_is_measured_from_the_pointer_to_the_rounded_point() {
    // A wall's end 5,000 steps away: found within 5,000, not 4,999; along each axis, and on the
    // diagonal of the box around the pointer, which is outside the reach.
    let items = vec![wall(st(0, 0), st(0, 100_000))];
    assert_eq!(
        find(items.clone(), &common::ask(st(-5_000, 0), 5_000, &["end"])).len(),
        1
    );
    assert_eq!(
        find(items.clone(), &common::ask(st(-5_000, 0), 4_999, &["end"])),
        common::NO_SNAPS
    );
    assert_eq!(
        find(items.clone(), &common::ask(st(0, -5_000), 5_000, &["end"])).len(),
        1
    );
    assert_eq!(
        find(items.clone(), &common::ask(st(0, -5_000), 4_999, &["end"])),
        common::NO_SNAPS
    );
    assert_eq!(
        find(items, &common::ask(st(-4_000, -4_000), 5_000, &["end"])),
        common::NO_SNAPS
    );
}

#[test]
fn a_box_just_within_reach_on_each_side_is_looked_at() {
    // The pointer sits just outside a short wall's box on each side in turn.
    let items = vec![wall(st(0, 0), st(10, 0))];
    for (pointer, end) in [
        (st(-3, 0), [0, 0]),
        (st(13, 0), [10, 0]),
        (st(0, -3), [0, 0]),
        (st(10, 3), [10, 0]),
    ] {
        let snaps = find(items.clone(), &common::ask(pointer, 3, &["end"]));
        assert_eq!(found(&snaps), vec![("end", end)], "{pointer:?}");
        assert_eq!(
            find(items.clone(), &common::ask(pointer, 2, &["end"])),
            common::NO_SNAPS,
            "{pointer:?}"
        );
    }
}

#[test]
fn a_crossing_is_found_only_where_both_boxes_meet_the_reach() {
    // Two long walls crossing at the origin; the pointer near the crossing finds it, a pointer near
    // only one of them does not look for crossings away from it.
    let items = vec![
        wall(mm(-5000, 0), mm(5000, 0)),
        wall(mm(0, -5000), mm(0, 5000)),
    ];
    let snaps = find(
        items.clone(),
        &common::ask(mm(10, 10), 50 * MM, &["intersection"]),
    );
    assert_eq!(found(&snaps), vec![("intersection", [0, 0])]);
    let snaps = find(
        items.clone(),
        &common::ask(mm(-10, 10), 50 * MM, &["intersection"]),
    );
    assert_eq!(found(&snaps), vec![("intersection", [0, 0])]);
    let snaps = find(
        items.clone(),
        &common::ask(mm(10, -10), 50 * MM, &["intersection"]),
    );
    assert_eq!(found(&snaps), vec![("intersection", [0, 0])]);
    assert_eq!(
        find(
            items,
            &common::ask(mm(4000, 10), 50 * MM, &["intersection"])
        ),
        common::NO_SNAPS
    );
}

#[test]
fn snaps_by_tab_come_in_one_order_every_time() {
    let items = vec![
        wall(mm(0, 0), mm(1000, 0)),
        wall(mm(1000, 0), mm(1000, 1000)),
        circle(Of::Element, mm(1000, 0), 100 * MM),
        segment(Of::Grid, mm(-2000, 20), mm(2000, 20)),
    ];
    let ask = with_from(Ask::new(mm(990, 15), Length::from_mm(150)), mm(500, 500));
    let first = Scene::new(items.clone()).find(&ask).unwrap();
    let again = Scene::new(items).find(&ask).unwrap();
    assert_eq!(first, again);
    assert!(first.len() > 5);
    // Every particular point before every point along a curve, and within a class by distance.
    let classes: Vec<Class> = first.iter().map(|s| s.class).collect();
    let mut sorted = classes.clone();
    sorted.sort();
    assert_eq!(classes, sorted);
}

#[test]
fn every_kind_is_asked_by_default_and_named_once() {
    let ask = Ask::new(mm(0, 0), Length::from_mm(1));
    let ids: Vec<&str> = KINDS.iter().map(|k| k.id).collect();
    assert_eq!(ask.kinds, ids);
    assert_eq!(
        ids,
        vec![
            "end",
            "middle",
            "centre",
            "quadrant",
            "intersection",
            "perpendicular",
            "tangent",
            "point",
            "tracking",
            "nearest",
            "grid",
            "level",
            "reference-plane"
        ]
    );
    let mut keys: Vec<&str> = KINDS.iter().map(|k| k.keys).collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), KINDS.len());
    assert!(
        KINDS
            .iter()
            .all(|k| k.keys.len() == 2 && k.keys.starts_with('s'))
    );
    let mut names: Vec<&str> = KINDS.iter().map(|k| k.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), KINDS.len());
    assert!(KINDS.iter().all(|k| !k.glyph.is_empty()));
}

#[test]
fn a_question_that_cannot_be_answered_is_refused_in_words() {
    let scene = Scene::new(vec![wall(mm(0, 0), mm(1000, 0))]);
    let mut ask = Ask::new(mm(0, 0), Length::from_mm(10));
    ask.kinds = vec!["corner".to_owned()];
    assert_eq!(
        scene.find(&ask),
        Err(SnapError::UnknownKind("corner".to_owned()))
    );
    assert_eq!(
        SnapError::UnknownKind("corner".to_owned()).to_string(),
        "there is no snap called \"corner\""
    );
    for reach in [0, -1, LIMIT.steps() + 1] {
        let ask = Ask::new(mm(0, 0), Length::from_steps(reach));
        assert_eq!(scene.find(&ask), Err(SnapError::NoReach), "{reach}");
    }
    assert!(scene.find(&Ask::new(mm(0, 0), LIMIT)).is_ok());
    let ask = Ask::new(st(LIMIT.steps() + 1, 0), Length::from_mm(10));
    assert_eq!(scene.find(&ask), Err(SnapError::OutOfRange));
    let ask = with_from(
        Ask::new(mm(0, 0), Length::from_mm(10)),
        st(0, -LIMIT.steps() - 1),
    );
    assert_eq!(scene.find(&ask), Err(SnapError::OutOfRange));
}

#[test]
fn a_snap_beyond_the_limit_is_left_out() {
    // An end at the limit is found.
    let edge = LIMIT.steps();
    let items = vec![wall(st(edge - 100, 0), st(edge, 0))];
    let snaps = find(items, &common::ask(st(edge, 0), 10, &["end"]));
    assert_eq!(found(&snaps), vec![("end", [edge, 0])]);
    // Two tracking lines crossing 3 steps past the limit, and the foot on the slanted one past it
    // too, within reach of a pointer at the limit: only the foot on the level one is kept.
    let tracks = vec![
        construct_snap::Track::across(st(0, 0)).unwrap(),
        construct_snap::Track::new(st(edge, 3), [1, -1]).unwrap(),
    ];
    let ask = common::with_tracks(common::ask(st(edge, 0), 10, &["tracking"]), tracks);
    let snaps = find(Vec::new(), &ask);
    assert_eq!(found(&snaps), vec![("tracking", [edge, 0])]);
    assert_eq!(snaps[0].tracks, vec![0]);
    // The same on the other side and along y.
    let tracks = vec![
        construct_snap::Track::up(st(0, -edge)).unwrap(),
        construct_snap::Track::new(st(3, -edge), [1, 1]).unwrap(),
    ];
    let ask = common::with_tracks(common::ask(st(0, -edge), 10, &["tracking"]), tracks);
    let snaps = find(Vec::new(), &ask);
    assert_eq!(found(&snaps), vec![("tracking", [0, -edge])]);
}

#[test]
fn the_best_is_the_first() {
    let scene = Scene::new(vec![wall(mm(0, 0), mm(4000, 0))]);
    let ask = Ask::new(mm(3970, 0), Length::from_mm(50));
    assert_eq!(scene.best(&ask).unwrap().unwrap().kind, "end");
    let far = Ask::new(mm(3970, 900), Length::from_mm(50));
    assert_eq!(scene.best(&far).unwrap(), None);
    assert_eq!(scene.items().len(), 1);
}
