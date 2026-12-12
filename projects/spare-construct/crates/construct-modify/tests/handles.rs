//! A selected wall's handles (plan job 25.5, piece A153): an end dragged takes the walls that end
//! there with it and keeps what each hosts from the end that stayed; a wall flipped about its
//! location line; and the refusals, each naming the element.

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
use construct_modify::drag::dragged;
use construct_modify::ends::{end_aligned, moved_ends};
use construct_modify::exact::LIMIT;
use construct_modify::flip::flipped;
use construct_modify::{Hand, ModifyError, Plan, Sense};
use construct_params::Value;
use construct_regen::hosting::{self, Hosting};
use fixtures::*;
use kit_core::Id;
use std::collections::BTreeSet;

/// A point in millimetres, in grid steps.
fn at(x: i64, y: i64) -> [i64; 2] {
    [x * MM, y * MM]
}

/// The IDs of what a plan rewrites, in its order.
fn rewritten(plan: &Plan) -> Vec<String> {
    plan.changed.iter().map(|r| r.id.to_string()).collect()
}

/// The walls a plan asks to be checked as hosts.
fn hosts(plan: &Plan, ids: &[&str]) -> bool {
    plan.hosts == ids.iter().map(|id| i(id)).collect::<BTreeSet<Id>>()
}

fn written<'a>(plan: &'a Plan, id: &str) -> &'a Element {
    plan.changed.iter().find(|r| r.id == i(id)).unwrap()
}

/// How far along its host a hosted element is, in grid steps.
fn along(record: &Element) -> i64 {
    match hosting::read(record) {
        Ok(Some(Hosting::OnFace { along, .. })) => along.steps(),
        other => panic!("{other:?}"),
    }
}

/// The far end of W-1 dragged 1000 mm on: the walls that end at it (a corner, a run on, a stacked
/// wall) go with it, so the corner stays joined; the walls at its other end and across its middle
/// stay. A door on W-1 keeps its distance from W-1's start, which stayed; one on the corner wall,
/// whose start moved, keeps its distance from that wall's end: its offset grows by what the wall
/// grew, root 10 metres less 3, 162.277... mm, to the nearest step.
#[test]
fn an_end_dragged_takes_the_walls_that_end_there_and_keeps_what_they_host() {
    let model = document(vec![
        wall("W-1", [0, 0], [4000, 0]),
        wall("W-2", [4000, 0], [4000, 3000]),
        wall("W-3", [8000, 0], [4000, 0]),
        wall("W-4", [0, 0], [0, 3000]),
        wall("W-5", [2000, -1000], [2000, 1000]),
        stacked_wall("S-1", [4000, 0], [4000, -2000]),
        door("D-1", "W-1", 1200),
        door("D-2", "W-2", 500),
    ]);
    let plan = moved_ends(&model, &i("W-1"), [None, Some(at(5000, 0))]).unwrap();
    assert_eq!(rewritten(&plan), ["D-2", "S-1", "W-1", "W-2", "W-3"]);
    assert_eq!(plan.made, Vec::<Element>::new());
    assert!(hosts(&plan, &["S-1", "W-1", "W-2", "W-3"]));
    let ends = |id: &str| {
        let record = written(&plan, id);
        [point_of(record, "start"), point_of(record, "end")]
    };
    assert_eq!(ends("W-1"), [at(0, 0), at(5000, 0)]);
    assert_eq!(ends("W-2"), [at(5000, 0), at(4000, 3000)]);
    assert_eq!(ends("W-3"), [at(8000, 0), at(5000, 0)]);
    assert_eq!(ends("S-1"), [at(5000, 0), at(4000, -2000)]);
    // 6400 root 10 000 000 is 20 238 577.03 steps; less 3000 mm, 1 038 577.03.
    assert_eq!(along(written(&plan, "D-2")), 500 * MM + 1_038_577);
    // Nothing else of a record changes.
    let mut kept = model[&i("W-2")].clone();
    kept.recipe
        .args
        .insert("start".to_owned(), stored_point([5000, 0]));
    assert_eq!(written(&plan, "W-2"), &kept);
}

/// The near end of W-1 dragged 1000 mm back along its line: its door keeps its distance from W-1's
/// end, so it stays where it was in the model; the wall that starts there goes with it. Both ends
/// sent at once: the door still keeps its distance from the end, which here leaves it before the
/// start (the server's fit then refuses it, in the builder's words).
#[test]
fn a_start_dragged_keeps_what_the_wall_hosts_where_it_was() {
    let model = document(vec![
        wall("W-1", [0, 0], [4000, 0]),
        wall("W-4", [0, 0], [0, 3000]),
        door("D-1", "W-1", 1200),
    ]);
    let plan = moved_ends(&model, &i("W-1"), [Some(at(-1000, 0)), None]).unwrap();
    assert_eq!(rewritten(&plan), ["D-1", "W-1", "W-4"]);
    assert!(hosts(&plan, &["W-1", "W-4"]));
    assert_eq!(along(written(&plan, "D-1")), 2200 * MM);
    assert_eq!(point_of(written(&plan, "W-4"), "start"), at(-1000, 0));
    assert_eq!(point_of(written(&plan, "W-4"), "end"), at(0, 3000));

    let plan = moved_ends(&model, &i("W-1"), [Some(at(500, 0)), Some(at(3000, 0))]).unwrap();
    assert_eq!(point_of(written(&plan, "W-1"), "start"), at(500, 0));
    assert_eq!(point_of(written(&plan, "W-1"), "end"), at(3000, 0));
    assert_eq!(along(written(&plan, "D-1")), -300 * MM);
}

/// A wall is read and written in its own frame: its points are its placement's offsets, and the
/// ends sent are points of the model.
#[test]
fn ends_are_points_of_the_model_whatever_a_walls_frame() {
    let mut placed = wall("W-1", [0, 0], [4000, 0]);
    placed.placement = Placement {
        x: 1000,
        y: 500,
        z: 0,
    };
    let model = document(vec![placed, wall("W-2", [5000, 500], [5000, 3000])]);
    let plan = moved_ends(&model, &i("W-1"), [None, Some(at(6000, 500))]).unwrap();
    assert_eq!(point_of(written(&plan, "W-1"), "start"), at(0, 0));
    assert_eq!(point_of(written(&plan, "W-1"), "end"), at(5000, 0));
    assert_eq!(point_of(written(&plan, "W-2"), "start"), at(6000, 500));
}

/// What is not a straight wall, ends that do not move, a wall left with no length (the one dragged
/// or one that went with it), a curved wall at a moved end and a point past the model's limit are
/// each refused by name; a curved wall at the end that stays, and a wall whose ends do not read,
/// are left as they are.
#[test]
fn what_end_handles_cannot_do_is_refused_by_name() {
    let mut unread = wall("W-7", [0, 0], [0, 1000]);
    unread.recipe.args.remove("start");
    let model = document(vec![
        wall("W-1", [0, 0], [4000, 0]),
        wall("W-6", [4000, 0], [5000, 0]),
        curved_wall("C-2", [0, -2000], 2000, [0, 0], [-2000, -2000]),
        door("D-1", "W-1", 1200),
        unread,
    ]);
    let refused = |wall: &str, to: [Option<[i64; 2]>; 2]| {
        moved_ends(&model, &i(wall), to).unwrap_err().to_string()
    };
    assert_eq!(
        refused("D-1", [None, Some(at(4000, 500))]),
        "D-1: it is not a straight wall, whose ends are what end handles move"
    );
    assert_eq!(
        refused("W-7", [None, Some(at(0, 500))]),
        "W-7: its ends are not two stored points"
    );
    assert_eq!(
        refused("W-1", [Some(at(0, 0)), Some(at(4000, 0))]),
        "W-1: it already ends there"
    );
    assert_eq!(
        refused("W-1", [None, Some(at(0, 0))]),
        "W-1: it would have no length"
    );
    assert_eq!(
        refused("W-1", [None, Some(at(5000, 0))]),
        "W-6: it would have no length"
    );
    assert_eq!(
        moved_ends(&model, &i("W-9"), [None, Some(at(1, 0))]),
        Err(ModifyError::Missing(i("W-9")))
    );
    // C-2 ends where W-1's start stays, and the unread W-7 meets nothing.
    let plan = moved_ends(&model, &i("W-1"), [None, Some(at(4000, 500))]).unwrap();
    assert_eq!(rewritten(&plan), ["W-1", "W-6"]);
    // A curved wall's own ends, and a curved wall at a moved end, are later parts of the job.
    let model = document(vec![
        wall("W-1", [0, 0], [4000, 0]),
        curved_wall("C-1", [4000, -2000], 2000, [6000, -2000], [4000, 0]),
    ]);
    let refused = |wall: &str, to: [Option<[i64; 2]>; 2]| {
        moved_ends(&model, &i(wall), to).unwrap_err().to_string()
    };
    assert_eq!(
        refused("C-1", [None, Some(at(4000, 500))]),
        "C-1: it is a curved wall, whose end handles are not built yet"
    );
    assert_eq!(
        refused("W-1", [None, Some(at(4000, 500))]),
        "W-1: the curved wall C-1 ends on the end moved, and handles do not move a curved wall's \
         ends yet"
    );
    let model = document(vec![
        wall("W-1", [0, 0], [4000, 0]),
        curved_wall("C-2", [0, -2000], 2000, [0, 0], [-2000, -2000]),
    ]);
    let plan = moved_ends(&model, &i("W-1"), [None, Some(at(3000, 0))]).unwrap();
    assert_eq!(rewritten(&plan), ["W-1"]);
    // The model's limit is the furthest a point goes, either way along either axis.
    let past = ModifyError::PastLimit {
        element: "W-1".to_owned(),
    };
    for point in [[LIMIT + 1, 0], [0, -LIMIT - 1], [i64::MIN, 0]] {
        assert_eq!(
            moved_ends(&model, &i("W-1"), [None, Some(point)]),
            Err(past.clone()),
            "{point:?}"
        );
    }
    let plan = moved_ends(&model, &i("W-1"), [None, Some([LIMIT, -LIMIT])]).unwrap();
    assert_eq!(point_of(written(&plan, "W-1"), "end"), [LIMIT, -LIMIT]);
}

/// Answers that cannot read a wall's side.
struct Unread;

impl Sense for Unread {
    fn flipped(&self, _: &Element) -> Result<bool, String> {
        Err("it has no wall type".to_owned())
    }

    fn hands(&self, _: &Element) -> Result<Vec<Hand>, String> {
        Ok(Vec::new())
    }
}

/// A wall's end aligned on its own (piece A212) goes along the wall's line onto the reference and
/// takes the walls that end there with it: W-1's end onto a line across it at 5 m is the drag of
/// its end dot to 5 m. Its start onto a line at -1 m moves the start, and W-4, which starts there,
/// with it. A reference not square to the wall, and a record that is no straight wall, are refused.
#[test]
fn a_walls_end_aligned_on_its_own_moves_as_its_end_dot_does() {
    let model = document(vec![
        wall("W-1", [0, 0], [4000, 0]),
        wall("W-2", [4000, 0], [4000, 3000]),
        wall("W-4", [0, 0], [0, 3000]),
        door("D-1", "W-1", 1200),
    ]);
    let across = |x: i64| [at(x, -500), at(x, 500)];
    let aligned = end_aligned(&model, &i("W-1"), 1, across(5000)).unwrap();
    let dragged = moved_ends(&model, &i("W-1"), [None, Some(at(5000, 0))]).unwrap();
    assert_eq!(aligned.changed, dragged.changed);
    assert_eq!(rewritten(&aligned), ["W-1", "W-2"]);
    let start = end_aligned(&model, &i("W-1"), 0, across(-1000)).unwrap();
    assert_eq!(rewritten(&start), ["D-1", "W-1", "W-4"]);
    assert_eq!(point_of(written(&start, "W-1"), "start"), at(-1000, 0));
    assert_eq!(point_of(written(&start, "W-4"), "start"), at(-1000, 0));
    assert_eq!(
        end_aligned(&model, &i("W-1"), 1, [at(5000, 0), at(6000, 1000)]),
        Err(ModifyError::NotParallel)
    );
    assert!(matches!(
        end_aligned(&model, &i("D-1"), 1, across(5000)),
        Err(ModifyError::Refused { .. })
    ));
    assert_eq!(
        end_aligned(&model, &i("W-9"), 1, across(5000)),
        Err(ModifyError::Missing(i("W-9")))
    );
}

/// A flip turns the wall's side over, whichever it was; what it hosts on a face is written again
/// as it was, so the server seats it on that face where it now is, and nothing else is written; it
/// is asked of the wall as a host. Anything but a layered wall, and a wall whose side does not
/// read, are refused by name.
#[test]
fn a_flip_turns_the_walls_side_over() {
    let model = document(vec![
        wall("W-1", [0, 0], [4000, 0]),
        wall("W-2", [0, 2000], [4000, 2000]),
        stacked_wall("S-1", [0, 0], [0, 4000]),
        door("D-1", "W-1", 1200),
        door("D-2", "W-2", 1200),
    ]);
    let side = |plan: &Plan| written(plan, "W-1").props[construct_walls::FLIPPED].clone();
    let plan = flipped(&model, &i("W-1"), &Fixed { flipped: false }).unwrap();
    assert_eq!(rewritten(&plan), ["D-1", "W-1"]);
    assert_eq!(plan.made, Vec::<Element>::new());
    assert!(hosts(&plan, &["W-1"]));
    assert_eq!(side(&plan), Value::YesNo(true).stored());
    assert_eq!(written(&plan, "D-1"), &model[&i("D-1")]);
    let mut kept = written(&plan, "W-1").clone();
    kept.props.remove(construct_walls::FLIPPED);
    assert_eq!(kept, model[&i("W-1")]);
    let plan = flipped(&model, &i("W-1"), &Fixed { flipped: true }).unwrap();
    assert_eq!(side(&plan), Value::YesNo(false).stored());

    let refused = |id: &str, sense: &dyn Sense| flipped(&model, &i(id), sense).unwrap_err();
    for id in ["D-1", "S-1"] {
        assert_eq!(
            refused(id, &Fixed { flipped: false }).to_string(),
            format!("{id}: it is not a layered wall, which is what flip arrows flip")
        );
    }
    assert_eq!(
        refused("W-1", &Unread).to_string(),
        "W-1: it has no wall type"
    );
    assert_eq!(
        refused("W-9", &Fixed { flipped: false }),
        ModifyError::Missing(i("W-9"))
    );
}

/// W-1 dragged by its body, a pull of 500 mm along it and 1000 mm across it: as in the other
/// program (construct-standard 02-walls, read 12 Dec 2026), only the part across its line counts,
/// so it moves 1000 mm square to its line and keeps its length. The walls at its corners go with
/// it, their far ends staying; a wall abutting it at a T keeps abutting it, its end moved along its
/// own line, square here and at an angle (rounded once, to the nearest step); a wall near it but not
/// joined to it stays. W-1's own door keeps its place along it, and so does one on the T wall,
/// whose start stayed: neither is written.
#[test]
fn a_wall_dragged_moves_square_to_its_line_and_takes_the_walls_joined_to_it() {
    let model = document(vec![
        wall("W-1", [0, 0], [4000, 0]),
        wall("W-2", [4000, 0], [4000, 3000]),
        wall("W-4", [0, 3000], [0, 0]),
        wall("W-5", [2000, 3000], [2000, 0]),
        wall("W-6", [1000, -2000], [1000, -500]),
        wall("W-7", [3000, 3000], [3500, 0]),
        door("D-1", "W-1", 1200),
        door("D-5", "W-5", 500),
    ]);
    let plan = dragged(&model, &i("W-1"), at(500, 1000)).unwrap();
    assert_eq!(rewritten(&plan), ["W-1", "W-2", "W-4", "W-5", "W-7"]);
    assert!(hosts(&plan, &["W-1", "W-2", "W-4", "W-5", "W-7"]));
    let ends = |id: &str| {
        let record = written(&plan, id);
        [point_of(record, "start"), point_of(record, "end")]
    };
    assert_eq!(ends("W-1"), [at(0, 1000), at(4000, 1000)]);
    assert_eq!(ends("W-2"), [at(4000, 1000), at(4000, 3000)]);
    assert_eq!(ends("W-4"), [at(0, 3000), at(0, 1000)]);
    assert_eq!(ends("W-5"), [at(2000, 3000), at(2000, 1000)]);
    // W-7 from (3000, 3000) towards (3500, 0) meets y 1000 two thirds of the way: x 3333.33 mm,
    // 21 333 333.33 steps, 21 333 333 to the nearest.
    assert_eq!(ends("W-7"), [at(3000, 3000), [21_333_333, 1000 * MM]]);
    // Dragged the other way, 750 mm below: the same walls, the T wall now longer.
    let plan = dragged(&model, &i("W-1"), at(0, -750)).unwrap();
    assert_eq!(point_of(written(&plan, "W-5"), "end"), at(2000, -750));
    assert_eq!(point_of(written(&plan, "W-2"), "start"), at(4000, -750));
}

/// A wall at an angle (3-4-5) dragged straight across x: only the part square to its line counts,
/// (6.4, -4.8) mm for each 10 mm pulled, exact in steps as 6400 is a multiple of 25; its ends move
/// by the same amount, so it keeps its direction and length. A door on a corner wall whose start
/// moved keeps its distance from that wall's end.
#[test]
fn a_wall_at_an_angle_moves_square_to_its_line_and_keeps_its_direction() {
    let model = document(vec![
        wall("W-1", [0, 0], [3000, 4000]),
        wall("W-2", [3000, 4000], [6000, 4000]),
        door("D-2", "W-2", 1000),
    ]);
    let plan = dragged(&model, &i("W-1"), at(1000, 0)).unwrap();
    let ends = |id: &str| {
        let record = written(&plan, id);
        [point_of(record, "start"), point_of(record, "end")]
    };
    assert_eq!(ends("W-1"), [at(640, -480), at(3640, 3520)]);
    assert_eq!(ends("W-2"), [at(3640, 3520), at(6000, 4000)]);
    assert_eq!(rewritten(&plan), ["D-2", "W-1", "W-2"]);
    // W-2 grew from 3000 to root(2360^2 + 480^2) = 2408.32... mm: its door keeps its distance from
    // W-2's end, its offset 591.67... mm less, to the nearest step.
    let before = 3000_i64 * MM;
    let after = ((2360_i128 * 2360 + 480 * 480) * i128::from(MM) * i128::from(MM)).isqrt();
    let grew = i64::try_from(after).unwrap() - before;
    let along = along(written(&plan, "D-2"));
    assert!((along - (1000 * MM + grew)).abs() <= 1, "{along}");
}

/// Refused in words: a pull along the line, which moves nothing; a record that is not a straight
/// wall; a curved wall abutting it; and a pull past the model's limit.
#[test]
fn a_drag_along_the_line_or_of_what_is_not_a_straight_wall_is_refused() {
    let model = document(vec![
        wall("W-1", [0, 0], [4000, 0]),
        door("D-1", "W-1", 1200),
        curved_wall("C-1", [2000, 2000], 2000, [2000, 0], [4000, 2000]),
    ]);
    let refused = |id: &str, by: [i64; 2]| dragged(&model, &i(id), by).unwrap_err().to_string();
    assert_eq!(
        refused("W-1", at(700, 0)),
        "W-1: the pull is along its line, and a wall dragged moves only square to its line"
    );
    assert_eq!(
        refused("D-1", at(0, 700)),
        "D-1: it is not a straight wall, which is what a drag of a wall moves"
    );
    assert_eq!(
        refused("C-1", at(0, 700)),
        "C-1: it is not a straight wall, which is what a drag of a wall moves"
    );
    assert_eq!(
        refused("W-1", at(0, 700)),
        "W-1: the curved wall C-1 abuts it, and a drag does not move a curved wall's ends yet"
    );
    let model = document(vec![wall("W-1", [0, 0], [4000, 0])]);
    assert_eq!(
        dragged(&model, &i("W-1"), [0, LIMIT + 1]),
        Err(ModifyError::PastLimit {
            element: "W-1".to_owned()
        })
    );
    assert_eq!(
        dragged(&model, &i("W-9"), at(0, 1)),
        Err(ModifyError::Missing(i("W-9")))
    );
}
