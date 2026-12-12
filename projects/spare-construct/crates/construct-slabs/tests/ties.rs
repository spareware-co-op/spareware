//! A slab's edges tied to walls (piece A173): the tie's one stored spelling, the outline reshaped
//! from the lines its tied edges now run along, and the ties kept when the outline changes.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{id, rectangle};
use construct_params::Length;
use construct_slabs::{
    Boundary, Ring, SlabError, Ties, WallTie, kept_on, reshaped, ties_of, ties_value,
};
use construct_solver::Point;
use serde_json::json;
use std::collections::BTreeMap;

/// The 4 m by 3 m outline, edges `e0` (along the bottom) to `e3` anticlockwise from the origin.
fn rect() -> Boundary {
    Boundary::from_corners(&rectangle("e", 0, 0, 4000, 3000), &[]).unwrap()
}

fn tie(wall: &str) -> WallTie {
    WallTie {
        wall: id(wall),
        exterior: false,
        core: true,
        offset: Length::from_mm(300),
    }
}

fn corners(boundary: &Boundary) -> Vec<(String, Point)> {
    boundary
        .corners(Ring::Outer)
        .unwrap()
        .into_iter()
        .map(|(edge, p)| (edge.to_string(), p))
        .collect()
}

#[test]
fn a_tie_is_stored_in_one_spelling_and_read_strictly() {
    let mut ties = Ties::new();
    ties.insert(id("e1"), tie("w-east"));
    let stored = ties_value(&ties).unwrap();
    assert_eq!(
        stored,
        json!({ "e1": { "wall": "w-east", "exterior": false, "core": true, "offset": "length:q0:1920000" } })
    );
    let mut args = BTreeMap::new();
    args.insert(construct_slabs::TIES_ARG.to_owned(), stored);
    assert_eq!(ties_of(&args).unwrap(), ties);
    // None held: no argument at all, and none read back.
    assert_eq!(ties_value(&Ties::new()), None);
    assert!(ties_of(&BTreeMap::new()).unwrap().is_empty());
    // A key more, a key less, or an empty set is refused, never repaired.
    for bad in [
        json!({ "e1": { "wall": "w", "exterior": false, "core": true, "offset": "length:q0:0", "more": 1 } }),
        json!({ "e1": { "wall": "w", "exterior": false, "core": true } }),
        json!({}),
    ] {
        args.insert(construct_slabs::TIES_ARG.to_owned(), bad);
        assert!(matches!(ties_of(&args), Err(SlabError::Malformed(_))));
    }
}

/// The east edge `e1` tied to a line 500 mm further east (x 4500): its two corners go there, the
/// bottom and top edges run on to meet it, the west corners stay exactly where they were, and every
/// edge keeps its ID.
#[test]
fn a_tied_edge_runs_along_its_new_line_and_its_neighbours_meet_it() {
    let mut lines = BTreeMap::new();
    lines.insert(id("e1"), (Point::mm(4500, -100), Point::mm(4500, 100)));
    let moved = reshaped(&rect(), &lines).unwrap();
    let at = |x: i32, y: i32| Point::mm(x, y);
    assert_eq!(
        corners(&moved),
        vec![
            ("e0".to_owned(), at(0, 0)),
            ("e1".to_owned(), at(4500, 0)),
            ("e2".to_owned(), at(4500, 3000)),
            ("e3".to_owned(), at(0, 3000)),
        ]
    );
    // No line: the outline as it was.
    assert_eq!(reshaped(&rect(), &BTreeMap::new()).unwrap(), rect());
}

#[test]
fn a_tie_goes_with_its_edge() {
    let mut ties = Ties::new();
    ties.insert(id("e1"), tie("w-east"));
    ties.insert(id("gone"), tie("w-other"));
    let kept = kept_on(&ties, &rect());
    assert_eq!(kept.len(), 1);
    assert!(kept.contains_key(&id("e1")));
}

/// A ceiling's and a floor's ties are set on their records (a tie of an edge the slab has not is
/// dropped), taken off again by an empty set (the argument gone, not left empty), and refused on a
/// record of the other kind.
#[test]
fn a_ceilings_and_a_floors_ties_are_set_and_cleared_on_their_records() {
    let level = construct_levels::Tie {
        level: id("level-1"),
        offset: common::mm(0),
    };
    let ceiling = construct_slabs::ceiling_record(
        &id("c1"),
        &id("doc"),
        "Hall ceiling",
        &id("ct-1"),
        &level,
        &rect(),
        None,
    );
    let floor =
        construct_slabs::floor_record(&id("f1"), &id("doc"), "Slab", &id("ft-1"), &level, &rect());
    let mut ties = Ties::new();
    ties.insert(id("e1"), tie("w-east"));
    let kept = ties.clone();
    ties.insert(id("gone"), tie("w-other"));
    for (record, set) in [
        (
            ceiling.clone(),
            construct_slabs::with_ceiling_ties as fn(_, &Ties) -> _,
        ),
        (floor.clone(), construct_slabs::with_floor_ties),
    ] {
        let held = set(record, &ties).unwrap();
        assert_eq!(ties_of(&held.recipe.args).unwrap(), kept);
        let cleared = set(held, &Ties::new()).unwrap();
        assert!(!cleared.recipe.args.contains_key(construct_slabs::TIES_ARG));
    }
    assert!(matches!(
        construct_slabs::with_ceiling_ties(floor, &ties),
        Err(SlabError::NotACeiling(_))
    ));
    assert!(construct_slabs::with_floor_ties(ceiling, &ties).is_err());
}
