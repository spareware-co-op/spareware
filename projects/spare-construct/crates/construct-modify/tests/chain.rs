//! A chain of joined walls offset at once (plan job 25.6, piece A214), worked from main's reading
//! of the other program on 7 Dec: an L of two walls, (0,0)-(8000,0) and (8000,0)-(8000,6000), a
//! door on each, offset 1000 mm to the inside.

// The crate denies these outside tests (Cargo.toml); a broken helper must stop the test loudly.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

mod fixtures;

use construct_model::element::Element;
use construct_modify::ModifyError;
use construct_modify::chain::offset_chain;
use construct_regen::hosting::{self, Hosting};
use fixtures::*;
use kit_core::Id;

/// A point in millimetres, as steps.
fn at(x: i64, y: i64) -> [i64; 2] {
    [x * MM, y * MM]
}

/// A wall's ends, start first.
fn ends(record: &Element) -> [[i64; 2]; 2] {
    [point_of(record, "start"), point_of(record, "end")]
}

/// A hosted element's offset along its host and its host.
fn on(record: &Element) -> (Id, i64) {
    match hosting::read(record) {
        Ok(Some(Hosting::OnFace { host, along, .. })) => (host, along.steps()),
        other => panic!("{other:?}"),
    }
}

/// The L: W-1 along x, W-2 up y from W-1's end, D-1 4 m along W-1, D-2 3 m along W-2.
fn the_l() -> std::collections::BTreeMap<Id, Element> {
    document(vec![
        wall("W-1", [0, 0], [8000, 0]),
        wall("W-2", [8000, 0], [8000, 6000]),
        door("D-1", "W-1", 4000),
        door("D-2", "W-2", 3000),
    ])
}

const SENSE: Fixed = Fixed { flipped: false };

/// Copy off: both walls move to (0,1000)-(7000,1000) and (7000,1000)-(7000,6000), meeting at their
/// own corner. D-2, on the wall whose start was the corner, keeps its place along the line: its
/// offset from the start goes from 3000 to 2000; D-1, on the wall whose start did not move along
/// its line, is not written. Both walls are asked to hold what they host.
#[test]
fn a_chain_moved_meets_at_its_own_corner_and_keeps_its_doors_along_the_line() {
    let model = the_l();
    let walls = [i("W-1"), i("W-2")];
    let plan = offset_chain(
        &model,
        &SENSE,
        &i("W-1"),
        &walls,
        1000 * MM,
        at(4000, 3000),
        None,
    )
    .unwrap();
    let ids: Vec<String> = plan.changed.iter().map(|r| r.id.to_string()).collect();
    assert_eq!(ids, ["D-2", "W-1", "W-2"]);
    assert_eq!(ends(&plan.changed[1]), [at(0, 1000), at(7000, 1000)]);
    assert_eq!(ends(&plan.changed[2]), [at(7000, 1000), at(7000, 6000)]);
    assert_eq!(on(&plan.changed[0]), (i("W-2"), 2000 * MM));
    assert_eq!(plan.made, []);
    assert_eq!(
        plan.hosts.iter().map(Id::to_string).collect::<Vec<_>>(),
        ["W-1", "W-2"]
    );
}

/// The same chain named the other way round, picked by its other wall, with the side given from
/// it: the same walls, the same door.
#[test]
fn a_chain_is_the_same_whichever_wall_is_picked_and_in_whatever_order() {
    let model = the_l();
    let one = offset_chain(
        &model,
        &SENSE,
        &i("W-1"),
        &[i("W-1"), i("W-2")],
        1000 * MM,
        at(4000, 3000),
        None,
    )
    .unwrap();
    let other = offset_chain(
        &model,
        &SENSE,
        &i("W-2"),
        &[i("W-2"), i("W-1")],
        1000 * MM,
        at(4000, 3000),
        None,
    )
    .unwrap();
    assert_eq!(one.changed, other.changed);
}

/// Copy on: the originals stay; the copies are the moved walls, each with a copy of its door, D-1's
/// 4 m along its copy and D-2's 2 m along its (its place along the line kept).
#[test]
fn a_chain_copied_carries_its_doors_joined_at_its_own_corner() {
    let model = the_l();
    let plan = offset_chain(
        &model,
        &SENSE,
        &i("W-1"),
        &[i("W-1"), i("W-2")],
        1000 * MM,
        at(4000, 3000),
        Some("K"),
    )
    .unwrap();
    assert_eq!(plan.changed, []);
    let walls: Vec<&Element> = plan.made.iter().filter(|r| r.kind == "wall").collect();
    let doors: Vec<&Element> = plan.made.iter().filter(|r| r.kind == "door").collect();
    assert_eq!(walls.len(), 2);
    assert_eq!(doors.len(), 2);
    assert_eq!(ends(walls[0]), [at(0, 1000), at(7000, 1000)]);
    assert_eq!(ends(walls[1]), [at(7000, 1000), at(7000, 6000)]);
    let mut placed: Vec<(Id, i64)> = doors.iter().map(|d| on(d)).collect();
    placed.sort();
    let mut want = vec![
        (walls[0].id.clone(), 4000 * MM),
        (walls[1].id.clone(), 2000 * MM),
    ];
    want.sort();
    assert_eq!(placed, want);
    assert!(plan.hosts.contains(&walls[0].id) && plan.hosts.contains(&walls[1].id));
    // No copy has an original's ID, and each is named from the key.
    assert!(
        plan.made
            .iter()
            .all(|r| !model.contains_key(&r.id) && r.id.to_string().starts_with("K."))
    );
}

/// A closed chain, a 4 m square, offset 100 mm inside: every corner moves in on both axes.
#[test]
fn a_closed_chain_moves_every_corner() {
    let model = document(vec![
        wall("W-a", [0, 0], [4000, 0]),
        wall("W-b", [4000, 0], [4000, 4000]),
        wall("W-c", [4000, 4000], [0, 4000]),
        wall("W-d", [0, 4000], [0, 0]),
    ]);
    let walls = [i("W-a"), i("W-b"), i("W-c"), i("W-d")];
    let plan = offset_chain(
        &model,
        &SENSE,
        &i("W-a"),
        &walls,
        100 * MM,
        at(2000, 2000),
        None,
    )
    .unwrap();
    let got: Vec<[[i64; 2]; 2]> = plan.changed.iter().map(ends).collect();
    assert_eq!(
        got,
        [
            [at(100, 100), at(3900, 100)],
            [at(3900, 100), at(3900, 3900)],
            [at(3900, 3900), at(100, 3900)],
            [at(100, 3900), at(100, 100)],
        ]
    );
}

/// At an angle the corner is the nearest step to where the moved lines meet: a 3:4:5 wall and a
/// wall along x from its end, offset 5 mm, meet exactly.
#[test]
fn a_chain_at_an_angle_meets_at_the_nearest_step() {
    let model = document(vec![
        wall("W-1", [0, 0], [3000, 4000]),
        wall("W-2", [3000, 4000], [9000, 4000]),
    ]);
    let plan = offset_chain(
        &model,
        &SENSE,
        &i("W-2"),
        &[i("W-1"), i("W-2")],
        5 * MM,
        at(6000, 3000),
        None,
    )
    .unwrap();
    // W-2 moves down 5 mm; W-1 square to itself by (4, -3) mm. W-1's moved line, (4, -3) + t (3, 4),
    // reaches y = 3995 at t = 999.5: x = 4 + 2998.5 = 3002.5 mm, a whole number of steps.
    let w1 = ends(&plan.changed[0]);
    let w2 = ends(&plan.changed[1]);
    let corner = [3002 * MM + MM / 2, 3995 * MM];
    assert_eq!(w1, [at(4, -3), corner]);
    assert_eq!(w2, [corner, at(9000, 3995)]);
}

/// What cannot be offset as a chain is refused by name.
#[test]
fn what_is_not_a_chain_is_refused() {
    let mut model = the_l();
    model.insert(i("W-3"), wall("W-3", [0, 5000], [1000, 5000]));
    let apart = offset_chain(
        &model,
        &SENSE,
        &i("W-1"),
        &[i("W-1"), i("W-3")],
        MM,
        at(1, 1),
        None,
    );
    assert!(
        matches!(apart, Err(ModifyError::Refused { why, .. }) if why.contains("not one chain"))
    );
    let door = offset_chain(
        &model,
        &SENSE,
        &i("W-1"),
        &[i("W-1"), i("D-1")],
        MM,
        at(1, 1),
        None,
    );
    assert!(
        matches!(door, Err(ModifyError::Refused { why, .. }) if why.contains("only straight walls"))
    );
    assert_eq!(
        offset_chain(
            &model,
            &SENSE,
            &i("W-1"),
            &[i("W-1"), i("W-2")],
            MM,
            at(4000, 0),
            None
        ),
        Err(ModifyError::OnTheLine)
    );
    assert_eq!(
        offset_chain(&model, &SENSE, &i("W-9"), &[i("W-9")], MM, at(1, 1), None),
        Err(ModifyError::Missing(i("W-9")))
    );
    assert_eq!(
        offset_chain(&model, &SENSE, &i("W-1"), &[], MM, at(1, 1), None),
        Err(ModifyError::Nothing)
    );
}

/// A loop with a tail can be walked wall by wall, but three walls meet where the tail joins it: not
/// one chain.
#[test]
fn a_loop_with_a_tail_is_not_one_chain() {
    let model = document(vec![
        wall("W-t", [-1000, 0], [0, 0]),
        wall("W-a", [0, 0], [1000, 0]),
        wall("W-b", [1000, 0], [1000, 1000]),
        wall("W-c", [1000, 1000], [0, 0]),
    ]);
    let walls = [i("W-t"), i("W-a"), i("W-b"), i("W-c")];
    let got = offset_chain(&model, &SENSE, &i("W-a"), &walls, MM, at(600, 300), None);
    assert!(matches!(got, Err(ModifyError::Refused { why, .. }) if why.contains("not one chain")));
}

/// A door hosted by where it was placed, as older doors were, cannot be kept on a wall the chain
/// moves: refused by name, moved or copied, as a move refuses it; nothing is left off its wall.
#[test]
fn a_door_hosted_by_its_position_is_refused() {
    let mut model = the_l();
    model.insert(i("D-9"), old_door("D-9", "W-1"));
    let walls = [i("W-1"), i("W-2")];
    for copy in [None, Some("K")] {
        let got = offset_chain(
            &model,
            &SENSE,
            &i("W-1"),
            &walls,
            1000 * MM,
            at(4000, 3000),
            copy,
        );
        assert_eq!(
            got,
            Err(ModifyError::ByPosition {
                element: "D-9".to_owned()
            }),
            "{copy:?}"
        );
    }
}

/// A wall named twice is the one wall: the same as naming it once, not a closed chain of two.
#[test]
fn a_wall_named_twice_is_the_one_wall() {
    let model = the_l();
    let once = offset_chain(
        &model,
        &SENSE,
        &i("W-1"),
        &[i("W-1")],
        1000 * MM,
        at(4000, 3000),
        None,
    )
    .unwrap();
    let twice = offset_chain(
        &model,
        &SENSE,
        &i("W-1"),
        &[i("W-1"), i("W-1")],
        1000 * MM,
        at(4000, 3000),
        None,
    )
    .unwrap();
    assert_eq!(twice, once);
    assert_eq!(ends(&twice.changed[0]), [at(0, 1000), at(8000, 1000)]);
}

/// A U 500 mm across offset 1000 mm inside: its middle wall would come back the other way along
/// its line, and its two sides pass each other. Refused by name; 200 mm inside is a U still.
#[test]
fn an_offset_that_turns_a_wall_over_is_refused() {
    let model = document(vec![
        wall("W-1", [0, 2000], [0, 0]),
        wall("W-2", [0, 0], [500, 0]),
        wall("W-3", [500, 0], [500, 2000]),
    ]);
    let walls = [i("W-1"), i("W-2"), i("W-3")];
    let far = offset_chain(
        &model,
        &SENSE,
        &i("W-2"),
        &walls,
        1000 * MM,
        at(250, 1000),
        None,
    );
    assert!(
        matches!(&far, Err(ModifyError::Refused { element, why }) if element == "W-2" && why.contains("turns this wall over")),
        "{far:?}"
    );
    let near = offset_chain(
        &model,
        &SENSE,
        &i("W-2"),
        &walls,
        200 * MM,
        at(250, 1000),
        None,
    )
    .unwrap();
    let got: Vec<[[i64; 2]; 2]> = near.changed.iter().map(ends).collect();
    assert_eq!(
        got,
        [
            [at(200, 2000), at(200, 200)],
            [at(200, 200), at(300, 200)],
            [at(300, 200), at(300, 2000)],
        ]
    );
}

/// A door 500 mm from the corner on W-2, whose start moves 1000 mm along it: it would be left off
/// the wall's end, so the offset is refused by name, moved or copied; at 1500 mm it is kept, at
/// 500 mm from the new corner.
#[test]
fn a_door_the_offset_would_leave_off_its_wall_is_refused() {
    let mut model = the_l();
    model.insert(i("D-2"), door("D-2", "W-2", 500));
    let walls = [i("W-1"), i("W-2")];
    for copy in [None, Some("K")] {
        let got = offset_chain(
            &model,
            &SENSE,
            &i("W-1"),
            &walls,
            1000 * MM,
            at(4000, 3000),
            copy,
        );
        assert!(
            matches!(&got, Err(ModifyError::Refused { element, why }) if element.starts_with("D-2") && why.contains("off its wall's end")),
            "{copy:?}: {got:?}"
        );
    }
    model.insert(i("D-2"), door("D-2", "W-2", 1500));
    let kept = offset_chain(
        &model,
        &SENSE,
        &i("W-1"),
        &walls,
        1000 * MM,
        at(4000, 3000),
        None,
    )
    .unwrap();
    assert_eq!(on(&kept.changed[0]), (i("W-2"), 500 * MM));
}

/// The ends of a wall are its own: a door at W-2's moved start (1000 mm along, now 0) and one at
/// W-1's new end (7000 mm along the 7000 mm wall) are kept; one 7500 mm along W-1, past its new end,
/// is refused though W-1's start does not move along it.
#[test]
fn a_door_at_a_walls_new_end_is_kept_and_one_past_it_refused() {
    let mut model = the_l();
    model.insert(i("D-2"), door("D-2", "W-2", 1000));
    model.insert(i("D-1"), door("D-1", "W-1", 7000));
    let walls = [i("W-1"), i("W-2")];
    let kept = offset_chain(
        &model,
        &SENSE,
        &i("W-1"),
        &walls,
        1000 * MM,
        at(4000, 3000),
        None,
    )
    .unwrap();
    let ids: Vec<String> = kept.changed.iter().map(|r| r.id.to_string()).collect();
    assert_eq!(ids, ["D-2", "W-1", "W-2"]);
    assert_eq!(on(&kept.changed[0]), (i("W-2"), 0));
    model.insert(i("D-1"), door("D-1", "W-1", 7500));
    let past = offset_chain(
        &model,
        &SENSE,
        &i("W-1"),
        &walls,
        1000 * MM,
        at(4000, 3000),
        None,
    );
    assert!(
        matches!(&past, Err(ModifyError::Refused { element, why }) if element == "D-1" && why.contains("off its wall's end")),
        "{past:?}"
    );
}

/// A door hosted by its position on a wall outside the chain is no matter of the chain's.
#[test]
fn a_door_hosted_by_position_elsewhere_does_not_stop_the_chain() {
    let mut model = the_l();
    model.insert(i("W-3"), wall("W-3", [0, 9000], [3000, 9000]));
    model.insert(i("D-9"), old_door("D-9", "W-3"));
    let walls = [i("W-1"), i("W-2")];
    let plan = offset_chain(
        &model,
        &SENSE,
        &i("W-1"),
        &walls,
        1000 * MM,
        at(4000, 3000),
        None,
    )
    .unwrap();
    assert_eq!(ends(&plan.changed[1]), [at(0, 1000), at(7000, 1000)]);
}
