//! Walls as their solids are joined (job 28.1, piece A259): the join rule on [`solids`], against
//! the other program's 2027 (read 12 Dec 2026, construct-standard 02-walls "Default corner"): a
//! 4-layer 265 mm type (Finish 1 20, Substrate 15, Structure 200, Finish 2 30), centre lines,
//! an L of a 4000 wall and a 3000 wall from its end, and a T of an 8000 wall and a 3000 leg from
//! its middle. Each layer's solid is its thickness times one length: the wall running through
//! 4132.5 mm (to the far face of the other), the other 2867.5 (from the near face); at the T the
//! through wall 8000, whole, and the leg 2867.5. Its numbers mirrored across the first wall's line
//! here (its exteriors are on the left of their lines, these on the right).

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_params::Length;
use construct_walls::joins::join;
use construct_walls::{
    Choice, Function, JoinKind, Joined, Joining, PlanLayer, PlanWall, Stroke, plan_lines, solids,
};
use serde_json::json;

/// Steps in a tenth of a millimetre.
const TENTH: i64 = 640;

/// The 4-layer type's layers, from the exterior: function, exterior and interior offsets in
/// tenths of a millimetre from the centre line.
const LAYERS: [(Function, i64, i64); 4] = [
    (Function::Finish, 1325, 1125),
    (Function::Substrate, 1125, 975),
    (Function::Structure, 975, -1025),
    (Function::Finish2, -1025, -1325),
];

fn wall(id: &str, start: [i64; 2], end: [i64; 2]) -> PlanWall {
    let mm = |v: i64| Length::from_steps(v * 10 * TENTH);
    let layers = LAYERS
        .iter()
        .map(|&(function, exterior, interior)| PlanLayer {
            function,
            priority: function.priority(),
            material: format!("{function:?}"),
            exterior: Length::from_steps(exterior * TENTH),
            interior: Length::from_steps(interior * TENTH),
            wraps: false,
        })
        .collect();
    PlanWall::new(
        id.to_owned(),
        ([mm(start[0]), mm(start[1])], [mm(end[0]), mm(end[1])]),
        (Length::from_mm(0), Length::from_mm(3000)),
        layers,
        [2, 3],
    )
}

/// Each layer's plan area, in square tenths of a millimetre, of wall `me` among `walls`.
fn areas(walls: &[PlanWall], me: usize) -> Vec<i128> {
    join(walls, me)
        .layers
        .iter()
        .map(|pieces| {
            let twice: i128 = pieces
                .iter()
                .map(|p| {
                    (0..p.len())
                        .map(|i| {
                            let (a, b) = (p[i], p[(i + 1) % p.len()]);
                            i128::from(a[0].steps()) * i128::from(b[1].steps())
                                - i128::from(b[0].steps()) * i128::from(a[1].steps())
                        })
                        .sum::<i128>()
                })
                .sum();
            twice.abs() / 2 / i128::from(TENTH * TENTH)
        })
        .collect()
}

/// Each layer's thickness times `length`, both in tenths of a millimetre.
fn each_layer(length: i128) -> Vec<i128> {
    LAYERS
        .iter()
        .map(|&(_, e, i)| i128::from(e - i) * length)
        .collect()
}

/// An L with no choice: a butt in its solids, every layer of the wall of the lower ID through to
/// the other's far face, the other's from its near face.
#[test]
fn an_l_with_no_choice_is_a_butt_in_its_solids() {
    let walls = solids(&[
        wall("a", [0, 0], [4000, 0]),
        wall("b", [4000, 0], [4000, -3000]),
    ]);
    assert_eq!(areas(&walls, 0), each_layer(41_325));
    assert_eq!(areas(&walls, 1), each_layer(28_675));
}

/// A T: the through wall whole, the leg stopping at its face, every layer.
#[test]
fn a_ts_leg_stops_at_the_through_walls_face_in_its_solids() {
    let walls = solids(&[
        wall("a", [0, 0], [8000, 0]),
        wall("b", [4000, 0], [4000, -3000]),
    ]);
    assert_eq!(areas(&walls, 0), each_layer(80_000));
    assert_eq!(areas(&walls, 1), each_layer(28_675));
}

/// A corner the walls chose a mitre for stays a mitre in its solids, each wall its own length,
/// as the other program's Miter join cuts its solids.
#[test]
fn a_chosen_mitre_stays_a_mitre_in_its_solids() {
    let mut a = wall("a", [0, 0], [4000, 0]);
    a.joining.with.insert(
        "b".to_owned(),
        Choice {
            kind: JoinKind::Mitre,
            first: None,
        },
    );
    let walls = solids(&[a, wall("b", [4000, 0], [4000, -3000])]);
    let whole = |me| areas(&walls, me).iter().sum::<i128>();
    assert_eq!(whole(0), 2650 * 40_000);
    assert_eq!(whole(1), 2650 * 30_000);
}

/// The wall whose end was at the corner first runs through, whatever the IDs (the other program,
/// B made first: B 2.49034 m³, 3132.5 mm long, A 3.07466 m³, 3867.5 mm long); arrivals in the
/// same entry fall back to the lower ID.
#[test]
fn the_wall_at_the_corner_first_runs_through() {
    let (mut a, mut b) = (
        wall("a", [0, 0], [4000, 0]),
        wall("b", [4000, 0], [4000, -3000]),
    );
    a.joining.arrived = [3, 9];
    b.joining.arrived = [5, 1];
    let walls = solids(&[a.clone(), b.clone()]);
    assert_eq!(areas(&walls, 1), each_layer(31_325), "b was there first");
    assert_eq!(areas(&walls, 0), each_layer(38_675));
    b.joining.arrived = [9, 1];
    let walls = solids(&[a, b]);
    assert_eq!(
        areas(&walls, 0),
        each_layer(41_325),
        "the same entry: the lower ID"
    );
}

/// A wall's arrivals are kept in its joining's one spelling, and nothing else reads as them.
#[test]
fn arrivals_are_kept_in_one_spelling() {
    let joining = Joining {
        arrived: [7, 0],
        ..Joining::default()
    };
    let stored = joining.to_json().unwrap();
    assert_eq!(stored, json!({ "arrived": [7, 0] }));
    assert_eq!(Joining::from_json(Some(&stored)).unwrap(), joining);
    assert_eq!(Joining::default().to_json(), None);
    for bad in [
        json!({ "arrived": [7] }),
        json!({ "arrived": [7, -1] }),
        json!({ "arrived": [0, 0] }),
        json!({ "arrived": "7" }),
    ] {
        assert!(Joining::from_json(Some(&bad)).is_err(), "{bad}");
    }
}

/// Every wall's plan joints among `walls`, in their order.
fn plan_joints(walls: &[PlanWall]) -> Vec<Joined> {
    (0..walls.len()).map(|k| join(walls, k)).collect()
}

/// Whether strokes `one` and `two` lie on one line and share more than a point.
fn overlap(one: Stroke, two: Stroke) -> bool {
    let steps =
        |q: [construct_params::Length; 2]| [i128::from(q[0].steps()), i128::from(q[1].steps())];
    let (from, to) = (steps(one[0]), steps(one[1]));
    let run = [to[0] - from[0], to[1] - from[1]];
    let off = |q: [i128; 2]| run[0] * (q[1] - from[1]) - run[1] * (q[0] - from[0]);
    let along = |q: [i128; 2]| run[0] * (q[0] - from[0]) + run[1] * (q[1] - from[1]);
    let span = run[0] * run[0] + run[1] * run[1];
    let near = |q| off(q) * off(q) <= 4 * span;
    let (start, end) = (steps(two[0]), steps(two[1]));
    if !near(start) || !near(end) {
        return false;
    }
    let (lo, hi) = (along(start).min(along(end)), along(start).max(along(end)));
    hi > 0 && lo < span
}

/// No stroke of `a`'s overlaps one of `b`'s.
fn apart(a: &[Stroke], b: &[Stroke]) -> bool {
    a.iter().all(|&s| b.iter().all(|&t| !overlap(s, t)))
}

/// An L of one type, as the plan draws it (the other program's plan, read in its 2027, 12 Dec
/// 2026): each layer turns the corner, no line between the two walls' same layers and none
/// between the walls; each piece keeps its other three edges. A layer of another material in one
/// of them is drawn where it meets the other.
#[test]
fn an_ls_layers_turn_the_corner_with_no_line_between_the_walls() {
    let walls = [
        wall("a", [0, 0], [4000, 0]),
        wall("b", [4000, 0], [4000, -3000]),
    ];
    let joined = plan_joints(&walls);
    let (a_layers, a_outline) = plan_lines(&walls, &joined, 0).unwrap();
    let (b_layers, b_outline) = plan_lines(&walls, &joined, 1).unwrap();
    for (k, (a, b)) in a_layers.iter().zip(&b_layers).enumerate() {
        assert_eq!((a.len(), b.len()), (1, 1), "layer {k}: one piece each");
        assert_eq!(
            (a[0].len(), b[0].len()),
            (3, 3),
            "layer {k}: the joint's edge left out"
        );
        assert!(apart(&a[0], &b[0]), "layer {k}");
    }
    assert_eq!((a_outline.len(), b_outline.len()), (3, 3));
    assert!(apart(&a_outline, &b_outline));

    let mut other = walls.clone();
    other[1].layers[2].material = "concrete".to_owned();
    let joined = plan_joints(&other);
    let (a_layers, _) = plan_lines(&other, &joined, 0).unwrap();
    assert_eq!(
        a_layers[2][0].len(),
        4,
        "structure of another material: its joint drawn"
    );
    assert_eq!(a_layers[0][0].len(), 3, "the lining still turns the corner");
}

/// A T: no line between the walls, nor between the leg's layers and the through wall's of their
/// own kind; every line drawn is a real edge, none of them twice.
#[test]
fn a_ts_leg_runs_into_the_through_walls_layers_of_its_kind() {
    let walls = [
        wall("a", [0, 0], [8000, 0]),
        wall("b", [4000, 0], [4000, -3000]),
    ];
    let joined = plan_joints(&walls);
    let (a_layers, a_outline) = plan_lines(&walls, &joined, 0).unwrap();
    let (b_layers, b_outline) = plan_lines(&walls, &joined, 1).unwrap();
    assert!(apart(&a_outline, &b_outline));
    for (k, (a, b)) in a_layers.iter().zip(&b_layers).enumerate() {
        let (a, b): (Vec<Stroke>, Vec<Stroke>) = (a.concat(), b.concat());
        assert!(!a.is_empty() && !b.is_empty(), "layer {k}");
        assert!(apart(&a, &b), "layer {k}");
    }
    assert!(plan_lines(&walls, &joined, 5).is_none());
}
