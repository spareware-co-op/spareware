//! Trim, extend and split (plan job 25.7; construct-standard 08-modify.md): the cases read in the
//! other program on 7 Dec 2026, the rounding off the axes, what moves with a moved end or a new
//! piece, and the refusals, each naming the wall.

// The crate denies these outside tests (Cargo.toml); a broken helper must stop the test loudly.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

mod fixtures;

use construct_model::element::{Element, Placement};
use construct_modify::split::{Cut, split};
use construct_modify::trim::{Pick, to_corner, to_line};
use construct_modify::{ModifyError, Plan};
use construct_regen::hosting::{self, Hosting};
use construct_walls::{Choice, JOINING, JoinDisplay, JoinKind, Joining};
use fixtures::*;
use kit_core::Id;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

/// A point in millimetres, in grid steps.
fn at(x: i64, y: i64) -> [i64; 2] {
    [x * MM, y * MM]
}

fn pick(wall: &str, x: i64, y: i64) -> Pick {
    Pick {
        wall: i(wall),
        keep: at(x, y),
    }
}

fn rewritten(plan: &Plan) -> Vec<String> {
    plan.changed.iter().map(|r| r.id.to_string()).collect()
}

fn hosts(plan: &Plan, ids: &[&str]) -> bool {
    plan.hosts == ids.iter().map(|id| i(id)).collect::<BTreeSet<Id>>()
}

fn written<'a>(plan: &'a Plan, id: &str) -> &'a Element {
    plan.changed
        .iter()
        .chain(&plan.made)
        .find(|r| r.id == i(id))
        .unwrap()
}

fn ends(plan: &Plan, id: &str) -> [[i64; 2]; 2] {
    let record = written(plan, id);
    [point_of(record, "start"), point_of(record, "end")]
}

/// Where a hosted element is: its host and how far along it, in grid steps.
fn on(record: &Element) -> (String, i64) {
    match hosting::read(record) {
        Ok(Some(Hosting::OnFace { host, along, .. })) => (host.to_string(), along.steps()),
        other => panic!("{other:?}"),
    }
}

fn joining(record: &Element) -> Option<serde_json::Value> {
    record.recipe.args.get(JOINING).cloned()
}

fn refusal(result: Result<Plan, ModifyError>) -> String {
    result.unwrap_err().to_string()
}

/// Two walls short of a corner both run to it, as read in the other program: (0, 0)-(6000, 0) and
/// (8000, 2000)-(8000, 6000) became (0, 0)-(8000, 0) and (8000, 0)-(8000, 6000), each keeping its
/// ID. Nothing else of either record changes.
#[test]
fn two_walls_short_of_a_corner_both_run_to_it() {
    let model = document(vec![
        wall("W-1", [0, 0], [6000, 0]),
        wall("W-2", [8000, 2000], [8000, 6000]),
    ]);
    let plan = to_corner(&model, &pick("W-1", 3000, 0), &pick("W-2", 8000, 4000)).unwrap();
    assert_eq!(rewritten(&plan), ["W-1", "W-2"]);
    assert_eq!(plan.made, Vec::<Element>::new());
    assert!(hosts(&plan, &["W-1", "W-2"]));
    assert_eq!(ends(&plan, "W-1"), [at(0, 0), at(8000, 0)]);
    assert_eq!(ends(&plan, "W-2"), [at(8000, 0), at(8000, 6000)]);
    let mut kept = model[&i("W-1")].clone();
    kept.recipe
        .args
        .insert("end".to_owned(), stored_point([8000, 0]));
    assert_eq!(written(&plan, "W-1"), &kept);
}

/// Two crossing walls keep the arms clicked, as read in the other program: clicked on the upper
/// arm and the left arm, (12000, 10000)-(12000, 15000) and (10500, 13000)-(15000, 13000) became
/// (12000, 13000)-(12000, 15000) and (10500, 13000)-(12000, 13000). Clicked on the other two arms,
/// the other two are kept.
#[test]
fn crossing_walls_keep_the_arms_clicked() {
    let model = document(vec![
        wall("W-3", [12000, 10000], [12000, 15000]),
        wall("W-4", [10500, 13000], [15000, 13000]),
    ]);
    let plan = to_corner(
        &model,
        &pick("W-3", 12000, 14000),
        &pick("W-4", 11000, 13000),
    )
    .unwrap();
    assert_eq!(ends(&plan, "W-3"), [at(12000, 13000), at(12000, 15000)]);
    assert_eq!(ends(&plan, "W-4"), [at(10500, 13000), at(12000, 13000)]);

    let plan = to_corner(
        &model,
        &pick("W-3", 12000, 11000),
        &pick("W-4", 14000, 13000),
    )
    .unwrap();
    assert_eq!(ends(&plan, "W-3"), [at(12000, 10000), at(12000, 13000)]);
    assert_eq!(ends(&plan, "W-4"), [at(12000, 13000), at(15000, 13000)]);
}

/// Off the axes the corner is the nearest grid step to the exact crossing, rounded once, and both
/// walls land on that one step: the line y = x / 3 crosses x = 2000 mm at y = 666.66... mm,
/// 4 266 666.67 steps, so 4 266 667. One wall is cut back to it, the other lengthened.
#[test]
fn off_the_axes_both_walls_land_on_one_step() {
    let model = document(vec![
        wall("W-1", [0, 0], [3000, 1000]),
        wall("W-2", [2000, -1000], [2000, 500]),
    ]);
    let plan = to_corner(&model, &pick("W-1", 600, 200), &pick("W-2", 2000, 0)).unwrap();
    let corner = [2000 * MM, 4_266_667];
    assert_eq!(ends(&plan, "W-1"), [at(0, 0), corner]);
    assert_eq!(ends(&plan, "W-2"), [at(2000, -1000), corner]);
}

/// A moved end carries what a dragged end carries: a wall that ends on it goes with it, so a
/// chain stays joined, and a door on a wall whose start moved keeps its distance from the end
/// that stayed.
#[test]
fn a_moved_end_takes_what_ends_there_and_doors_keep_their_place() {
    let model = document(vec![
        wall("W-1", [2000, 0], [6000, 0]),
        wall("W-2", [0, 1000], [0, 5000]),
        wall("W-5", [2000, 0], [2000, -3000]),
        door("D-1", "W-1", 2500),
    ]);
    // W-1's start runs back to W-2's line, x = 0; W-2 runs down to W-1's line, y = 0.
    let plan = to_corner(&model, &pick("W-1", 4000, 0), &pick("W-2", 0, 3000)).unwrap();
    assert_eq!(rewritten(&plan), ["D-1", "W-1", "W-2", "W-5"]);
    assert!(hosts(&plan, &["W-1", "W-2", "W-5"]));
    assert_eq!(ends(&plan, "W-1"), [at(0, 0), at(6000, 0)]);
    assert_eq!(ends(&plan, "W-2"), [at(0, 0), at(0, 5000)]);
    assert_eq!(ends(&plan, "W-5"), [at(0, 0), at(2000, -3000)]);
    // W-1 grew 2000 mm at its start, so its door is 2000 mm further from it: where it was.
    assert_eq!(on(written(&plan, "D-1")), ("W-1".to_owned(), 4500 * MM));
}

/// What trim to a corner cannot do is refused by name.
#[test]
fn what_a_corner_cannot_do_is_refused_by_name() {
    let model = document(vec![
        wall("W-1", [0, 0], [6000, 0]),
        wall("W-2", [0, 3000], [6000, 3000]),
        wall("W-3", [6000, 0], [6000, 3000]),
        curved_wall("C-1", [0, 0], 5000, [5000, 0], [0, 5000]),
        door("D-1", "W-1", 1000),
    ]);
    assert_eq!(
        refusal(to_corner(&model, &pick("W-1", 1, 0), &pick("W-1", 2, 0))),
        "W-1: pick two different walls to trim or extend to a corner"
    );
    assert_eq!(
        refusal(to_corner(&model, &pick("W-1", 1, 0), &pick("W-2", 1, 3000))),
        "W-1: it runs parallel to the line it is to meet, so it never reaches it"
    );
    assert_eq!(
        refusal(to_corner(&model, &pick("W-1", 1, 0), &pick("W-3", 6000, 1))),
        "W-1: it already meets W-3 at that corner"
    );
    assert_eq!(
        refusal(to_corner(&model, &pick("C-1", 1, 0), &pick("W-3", 6000, 1))),
        "C-1: it is a curved wall, which trim and extend do not change yet"
    );
    assert_eq!(
        refusal(to_corner(&model, &pick("W-3", 6000, 1), &pick("D-1", 1, 0))),
        "D-1: it is not a wall: trim and extend change walls"
    );
    assert_eq!(
        to_corner(&model, &pick("W-1", 1, 0), &pick("W-9", 1, 0)).unwrap_err(),
        ModifyError::Missing(i("W-9"))
    );
    // A corner that would leave a wall with no length: W-1 is cut back to its own start.
    let model = document(vec![
        wall("W-1", [0, 0], [6000, 0]),
        wall("W-4", [0, -1000], [0, 1000]),
    ]);
    assert_eq!(
        refusal(to_corner(&model, &pick("W-1", -1, 0), &pick("W-4", 0, 500))),
        "W-1: it would have no length"
    );
}

/// Trim/Extend Single, as read in the other program: (0, 12000)-(4000, 12000) run to the line of a
/// wall at x = 6000 became (0, 12000)-(6000, 12000).
#[test]
fn one_wall_runs_to_a_boundary() {
    let model = document(vec![wall("W-1", [0, 12000], [4000, 12000])]);
    let boundary = [at(6000, 11000), at(6000, 15000)];
    let plan = to_line(&model, boundary, &[pick("W-1", 2000, 12000)]).unwrap();
    assert_eq!(rewritten(&plan), ["W-1"]);
    assert!(hosts(&plan, &["W-1"]));
    assert_eq!(ends(&plan, "W-1"), [at(0, 12000), at(6000, 12000)]);
}

/// Trim/Extend Multiple: each wall runs to the boundary, one that crosses it cut back to the part
/// clicked, one that ends on it already left as it is. A wall whose door would be left past the
/// cut is planned as asked: the server's fit check refuses it, in the builder's words.
#[test]
fn many_walls_run_to_one_boundary() {
    let model = document(vec![
        wall("W-1", [0, 0], [4000, 0]),
        wall("W-2", [8000, 2000], [12000, 2000]),
        wall("W-3", [0, 4000], [6000, 4000]),
        wall("W-4", [0, 9000], [12000, 9000]),
        door("D-1", "W-4", 9000),
    ]);
    let boundary = [at(6000, -1000), at(6000, 10000)];
    let picks = [
        pick("W-1", 1000, 0),
        pick("W-2", 10000, 2000),
        pick("W-3", 1000, 4000),
        pick("W-4", 3000, 9000),
    ];
    let plan = to_line(&model, boundary, &picks).unwrap();
    assert_eq!(rewritten(&plan), ["W-1", "W-2", "W-4"]);
    assert!(hosts(&plan, &["W-1", "W-2", "W-4"]));
    assert_eq!(ends(&plan, "W-1"), [at(0, 0), at(6000, 0)]);
    assert_eq!(ends(&plan, "W-2"), [at(6000, 2000), at(12000, 2000)]);
    assert_eq!(ends(&plan, "W-4"), [at(0, 9000), at(6000, 9000)]);
    // The door's start stayed, so its offset does: it is past the new end.
    assert!(!rewritten(&plan).contains(&"D-1".to_owned()));
}

/// What trim to a boundary cannot do is refused by name.
#[test]
fn what_a_boundary_cannot_do_is_refused_by_name() {
    let model = document(vec![
        wall("W-1", [0, 0], [6000, 0]),
        wall("W-2", [0, 3000], [4000, 3000]),
    ]);
    let boundary = [at(6000, -1000), at(6000, 5000)];
    assert_eq!(
        to_line(&model, boundary, &[]).unwrap_err(),
        ModifyError::Nothing
    );
    assert_eq!(
        to_line(&model, [at(6000, 0), at(6000, 0)], &[pick("W-2", 1, 3000)]).unwrap_err(),
        ModifyError::NoDirection
    );
    assert_eq!(
        refusal(to_line(&model, boundary, &[pick("W-1", 1, 0)])),
        "W-1: it already ends on that line"
    );
    assert_eq!(
        refusal(to_line(
            &model,
            boundary,
            &[pick("W-2", 1, 3000), pick("W-2", 2, 3000)]
        )),
        "W-2: it is picked twice"
    );
    assert_eq!(
        refusal(to_line(
            &model,
            [at(0, -500), at(9000, -500)],
            &[pick("W-1", 1, 0)]
        )),
        "W-1: it runs parallel to the line it is to meet, so it never reaches it"
    );
}

/// A wall split between its doors, as read in the other program: (0, 9000)-(12000, 9000) split at
/// x = 6000 became (0, 9000)-(6000, 9000), the same wall, and (6000, 9000)-(12000, 9000), a new
/// one; each door stayed on the piece it stands on, where it was. The point clicked falls square
/// onto the wall's line. The new piece is the wall's record, named by its own ID, with its ends.
#[test]
fn a_wall_split_between_its_doors_keeps_each_on_its_piece() {
    let model = document(vec![
        wall("W-1", [0, 9000], [12000, 9000]),
        door("D-1", "W-1", 3000),
        door("D-2", "W-1", 9000),
    ]);
    let plan = split(&model, &i("W-1"), &Cut::At(at(6000, 9100)), &i("W-9")).unwrap();
    assert_eq!(rewritten(&plan), ["D-2", "W-1"]);
    assert_eq!(plan.made.len(), 1);
    assert!(hosts(&plan, &["W-1", "W-9"]));
    assert_eq!(ends(&plan, "W-1"), [at(0, 9000), at(6000, 9000)]);
    assert_eq!(ends(&plan, "W-9"), [at(6000, 9000), at(12000, 9000)]);
    assert_eq!(on(written(&plan, "D-2")), ("W-9".to_owned(), 3000 * MM));
    let mut piece = model[&i("W-1")].clone();
    piece.id = i("W-9");
    "W-9".clone_into(&mut piece.name);
    piece
        .recipe
        .args
        .insert("start".to_owned(), stored_point([6000, 9000]));
    assert_eq!(written(&plan, "W-9"), &piece);
    // A plain split leaves joins allowed at the cut, as they were: nothing is written.
    assert_eq!(joining(written(&plan, "W-1")), None);
    assert_eq!(joining(written(&plan, "W-9")), None);
}

/// Split with Gap, as read in the other program: (0, 12000)-(6000, 12000) clicked at x = 3000 with
/// the default 25 mm gap became (0, 12000)-(2987.5, 12000) and (3012.5, 12000)-(6000, 12000),
/// joins disallowed at the two ends at the gap.
#[test]
fn a_gap_is_centred_on_the_click_and_disallows_joins_there() {
    let model = document(vec![wall("W-1", [0, 12000], [6000, 12000])]);
    let gap = Cut::Gap(at(3000, 12000), 25 * MM);
    let plan = split(&model, &i("W-1"), &gap, &i("W-9")).unwrap();
    assert_eq!(
        ends(&plan, "W-1"),
        [at(0, 12000), [3000 * MM - 80_000, 12000 * MM]]
    );
    assert_eq!(
        ends(&plan, "W-9"),
        [[3000 * MM + 80_000, 12000 * MM], at(6000, 12000)]
    );
    assert_eq!(
        joining(written(&plan, "W-1")),
        Some(json!({ "disallow": ["end"] }))
    );
    assert_eq!(
        joining(written(&plan, "W-9")),
        Some(json!({ "disallow": ["start"] }))
    );
    // Off the axes on a 3-4-5 wall, 100 mm is (60, 80) mm along it, exactly.
    let model = document(vec![wall("W-2", [0, 0], [3000, 4000])]);
    let gap = Cut::Gap(at(1500, 2000), 100 * MM);
    let plan = split(&model, &i("W-2"), &gap, &i("W-8")).unwrap();
    assert_eq!(ends(&plan, "W-2"), [at(0, 0), at(1470, 1960)]);
    assert_eq!(ends(&plan, "W-8"), [at(1530, 2040), at(3000, 4000)]);
}

/// Delete Inner Segment: the part between two points is cut away, the points in either order; what
/// stands past it goes onto the new piece, and what stands in it stays on the wall (the server's
/// fit refuses it, in the builder's words).
#[test]
fn a_piece_between_two_points_is_cut_away() {
    let model = document(vec![
        wall("W-1", [0, 0], [10000, 0]),
        door("D-1", "W-1", 5000),
        door("D-2", "W-1", 8000),
    ]);
    let between = Cut::Between(at(7000, 0), at(3000, 0));
    let plan = split(&model, &i("W-1"), &between, &i("W-9")).unwrap();
    assert_eq!(rewritten(&plan), ["D-2", "W-1"]);
    assert_eq!(ends(&plan, "W-1"), [at(0, 0), at(3000, 0)]);
    assert_eq!(ends(&plan, "W-9"), [at(7000, 0), at(10000, 0)]);
    assert_eq!(on(written(&plan, "D-2")), ("W-9".to_owned(), 1000 * MM));
    assert_eq!(joining(written(&plan, "W-1")), None);
}

/// A wall's joining is split with it: the wall keeps its start's, the new piece takes its end's,
/// and the new piece has the wall's choices for its joints, a choice naming the wall as first
/// naming the new piece.
#[test]
fn the_joining_is_split_with_the_wall() {
    let mut record = wall("W-1", [0, 0], [6000, 0]);
    let joining_was = Joining {
        allowed: [false, false],
        with: BTreeMap::from([(
            "W-2".to_owned(),
            Choice {
                kind: JoinKind::Butt,
                first: Some("W-1".to_owned()),
            },
        )]),
        arrived: [3, 9],
        display: BTreeMap::from([(
            "W-2".to_owned(),
            BTreeMap::from([("V-1".to_owned(), JoinDisplay::DontClean)]),
        )]),
    };
    record
        .recipe
        .args
        .insert(JOINING.to_owned(), joining_was.to_json().unwrap());
    let model = document(vec![record, wall("W-2", [6000, 0], [6000, 3000])]);
    let plan = split(&model, &i("W-1"), &Cut::At(at(2000, 0)), &i("W-9")).unwrap();
    let kept = Joining::from_json(joining(written(&plan, "W-1")).as_ref()).unwrap();
    let made = Joining::from_json(joining(written(&plan, "W-9")).as_ref()).unwrap();
    assert_eq!(kept.allowed, [false, true]);
    assert_eq!(kept.with, joining_was.with);
    assert_eq!(made.allowed, [true, false]);
    assert_eq!(made.with["W-2"].first.as_deref(), Some("W-9"));
    // When each end came to its joint: the cut's two ends are new, stamped by the server.
    assert_eq!((kept.arrived, made.arrived), ([3, 0], [0, 9]));
    // How each joint is drawn goes with both pieces, as the choices do (piece A215).
    assert_eq!(
        (&kept.display, &made.display),
        (&joining_was.display, &joining_was.display)
    );
}

/// A wall is read and written in its own frame: the cut is a point of the model.
#[test]
fn a_cut_is_a_point_of_the_model_whatever_a_walls_frame() {
    let mut placed = wall("W-1", [0, 0], [4000, 0]);
    placed.placement = Placement {
        x: 1000,
        y: 500,
        z: 0,
    };
    let model = document(vec![placed]);
    let plan = split(&model, &i("W-1"), &Cut::At(at(3000, 500)), &i("W-9")).unwrap();
    assert_eq!(ends(&plan, "W-1"), [at(0, 0), at(2000, 0)]);
    assert_eq!(ends(&plan, "W-9"), [at(2000, 0), at(4000, 0)]);
}

/// What split cannot do is refused by name.
#[test]
fn what_a_split_cannot_do_is_refused_by_name() {
    let model = document(vec![
        wall("W-1", [0, 0], [6000, 0]),
        curved_wall("C-1", [0, 0], 5000, [5000, 0], [0, 5000]),
        door("D-1", "W-1", 1000),
    ]);
    let cut = |wall: &str, how: Cut, piece: &str| refusal(split(&model, &i(wall), &how, &i(piece)));
    let end = "W-1: the cut is at or past an end of it: cut it between its ends";
    assert_eq!(cut("W-1", Cut::At(at(0, 0)), "W-9"), end);
    assert_eq!(cut("W-1", Cut::At(at(-10, 300)), "W-9"), end);
    assert_eq!(cut("W-1", Cut::At(at(6000, 0)), "W-9"), end);
    assert_eq!(
        cut("W-1", Cut::Gap(at(3000, 0), 0), "W-9"),
        "W-1: a gap is a length above zero"
    );
    assert_eq!(
        cut("W-1", Cut::Gap(at(100, 0), 300 * MM), "W-9"),
        "W-1: the gap would reach past an end of it"
    );
    assert_eq!(
        cut("W-1", Cut::Between(at(2000, 0), at(2000, 50)), "W-9"),
        "W-1: the two points fall on one place: pick two places to cut the part between"
    );
    assert_eq!(
        cut("C-1", Cut::At(at(1, 1)), "W-9"),
        "C-1: it is a curved wall, which split does not cut yet"
    );
    assert_eq!(
        cut("D-1", Cut::At(at(1, 1)), "W-9"),
        "D-1: it is not a wall: split cuts walls"
    );
    assert_eq!(
        split(&model, &i("W-1"), &Cut::At(at(3000, 0)), &i("D-1")).unwrap_err(),
        ModifyError::Taken { id: i("D-1") }
    );
    assert_eq!(
        split(&model, &i("W-7"), &Cut::At(at(3000, 0)), &i("W-9")).unwrap_err(),
        ModifyError::Missing(i("W-7"))
    );
}
