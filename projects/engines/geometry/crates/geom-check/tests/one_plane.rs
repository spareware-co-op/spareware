//! Group 3 on faces that lie on one plane: two that the line of a side of one parts are settled by
//! a sign for each corner, and two that meet where they share nothing are still found (job A230).
//!
//! The bodies: prisms whose level tops are cut into triangles in ways that part each pair of
//! them differently (along a shared side; a side that runs on past the one shared; on one line
//! but apart along it), whose checks are pinned to the work and the logical bytes they charge,
//! since a pair the signs do not settle is cut line by line, at more of both; and two pyramids, in
//! one solid, whose flat bottoms touch at one point that each has a vertex of its own at.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::many_single_char_names,
    reason = "test code: a failure should stop loudly; rows and corners named as in the builder"
)]

mod common;

use common::{Rows, faces_into, ix, polyhedron};
use geom_check::{Entity, Fault, FaultKind, Level, check};
use geom_num::Exactness;
use geom_run::{Budget, BudgetKind, Stop, Stopped, WorkMeter};
use geom_topo::{BodyKind, RegionKind};

/// The faults of a full check of `rows` as an exact solid, the work it charged and the logical
/// bytes it reserved.
fn used(rows: &Rows) -> (Vec<Fault>, u128, u128) {
    let mut meter = WorkMeter::new(Budget::UNLIMITED);
    let report = check(
        &rows.body(BodyKind::Solid),
        Exactness::Exact,
        Level::Full,
        &mut meter,
    );
    let usage = meter.used();
    (
        report.unwrap().faults().to_vec(),
        usage.work,
        usage.logical_bytes,
    )
}

/// A prism 1,000 steps high over the plan points `plan` (in thousands of steps): its top the
/// faces `top` (rows of `plan`, anticlockwise from above), its bottom `outline` flat at 0
/// run the other way, and an upright side under each outline edge.
fn prism(plan: &[[i64; 2]], top: &[&[u32]], outline: &[u32]) -> Rows {
    let n = plan.len() as u32;
    let mut points: Vec<[i64; 3]> = plan
        .iter()
        .map(|&[x, y]| [x * 1_000, y * 1_000, 1_000])
        .collect();
    points.extend(outline.iter().map(|&k| {
        let [x, y] = plan[k as usize];
        [x * 1_000, y * 1_000, 0]
    }));
    let foot = |k: usize| n + k as u32;
    let mut faces: Vec<Vec<u32>> = top.iter().map(|t| t.to_vec()).collect();
    faces.push((0..outline.len()).rev().map(foot).collect());
    for k in 0..outline.len() {
        let next = (k + 1) % outline.len();
        faces.push(vec![foot(k), foot(next), outline[next], outline[k]]);
    }
    let faces: Vec<&[u32]> = faces.iter().map(Vec::as_slice).collect();
    polyhedron(&points, &faces)
}

/// The level top cut into triangles along the line y = 0 that the strip test below describes.
fn strip() -> Rows {
    let plan = [
        [0, 0],
        [2, 0],
        [4, 0],
        [6, 0],
        [6, 2],
        [1, -2],
        [3, -2],
        [5, -2],
    ];
    let [a, b, c, d, e, h, f, g] = [0, 1, 2, 3, 4, 5, 6, 7];
    let top: [&[u32]; 8] = [
        &[a, b, e],
        &[b, c, e],
        &[c, d, e],
        &[a, h, b],
        &[b, h, f],
        &[b, f, c],
        &[c, f, g],
        &[c, g, d],
    ];
    prism(&plan, &top, &[a, h, f, g, d, e])
}

#[test]
fn a_strip_of_level_triangles_on_one_line_passes_by_signs() {
    // Along y = 0 lie the corners A, B, C and D. Above the line, A B E, B C E and C D E; below
    // it, A H B, B H F, B F C, C F G and C G D. A B E and C G D both hold a side of the line, A B
    // and C D, apart along it, and their boxes meet along C D: the line parts them though
    // neither reaches it only at what they share.
    let (faults, work, bytes) = used(&strip());
    assert_eq!(faults, vec![]);
    // Cutting the lines of the pairs on the top instead cost 3,708 work and 307,096 bytes.
    assert_eq!((work, bytes), (1_779, 21_784));
}

#[test]
fn a_budget_short_of_the_strip_s_work_stops_its_check_wherever_it_runs_out() {
    // Every unit of work short of the whole check's need, the signs against each side's line and
    // the corners each face holds of it among the places it runs out, stops the check for its
    // work; the whole need lets it pass.
    let body = strip().body(BodyKind::Solid);
    let run_with = |work: u64| {
        let mut meter = WorkMeter::new(Budget::new(work, u64::MAX));
        check(&body, Exactness::Exact, Level::Full, &mut meter)
            .map(|report| report.passed())
            .map_err(Stopped::reason)
    };
    assert_eq!(run_with(1_779), Ok(true));
    for short in 0..1_779 {
        assert_eq!(
            run_with(short),
            Err(Stop::OverBudget(BudgetKind::Work)),
            "{short} of 1,779 work"
        );
    }
}

#[test]
fn a_level_side_that_runs_on_past_the_shared_one_passes_by_signs() {
    // P T Q below the line y = 0 and P Q R S above it share the side P Q; the second runs on
    // along the line to R, so only the first reaches the line at what the two share alone.
    let plan = [[0, 0], [1, -2], [2, 0], [4, 0], [2, 2]];
    let [p, t, q, r, s] = [0, 1, 2, 3, 4];
    let rows = prism(&plan, &[&[p, t, q], &[p, q, r, s]], &[p, t, q, r, s]);
    let (faults, work, bytes) = used(&rows);
    assert_eq!(faults, vec![]);
    // Cutting the lines of the two instead cost 967 work and 31,168 bytes.
    assert_eq!((work, bytes), (871, 15_552));
}

/// Two pyramids in one solid, each its own shell, their flat bottoms on z = 0 touching at one
/// point, (1000, 1000, 0), where each has a vertex of its own; `mirror` turns x round.
fn touching(mirror: bool) -> Rows {
    let x = |v: i64| if mirror { -v } else { v };
    let mut r = Rows::empty();
    let solid = r.region(RegionKind::Solid);
    let first = [
        [0, 0, 0],
        [2_000, 0, 0],
        [1_000, 1_000, 0],
        [1_000, 300, 1_000],
        [1_000, 1_000, 0],
        [0, 2_000, 0],
        [2_000, 2_000, 0],
        [1_000, 1_700, 1_000],
    ];
    for [px, py, pz] in first {
        r.vertex([x(px), py, pz]);
    }
    let turn = |f: [u32; 3]| if mirror { [f[0], f[2], f[1]] } else { f };
    for faces in [
        [[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]],
        [[4, 5, 6], [4, 6, 7], [6, 5, 7], [5, 4, 7]],
    ] {
        let s = r.shell(solid);
        let faces: Vec<[u32; 3]> = faces.into_iter().map(turn).collect();
        let faces: Vec<&[u32]> = faces.iter().map(<[u32; 3]>::as_slice).collect();
        faces_into(&mut r, s, &faces);
    }
    r
}

#[test]
fn two_bottoms_on_one_plane_touching_at_a_point_they_do_not_share_cross() {
    // Each bottom holds a side of the line x + y = 2000 (turned round, x - y = -2000), the one
    // ending where the other starts, at the point they touch at by vertices of their own: the
    // line parts them only where it is a vertex both have, so the two are cut line by line and
    // found to cross. So is each bottom with the other pyramid's sides through that point.
    let pairs: [(u32, u32); 9] = [
        (0, 4),
        (0, 5),
        (0, 7),
        (2, 4),
        (2, 5),
        (2, 7),
        (3, 4),
        (3, 5),
        (3, 7),
    ];
    let expected: Vec<Fault> = pairs
        .iter()
        .map(|&(f, g)| {
            Fault::at(FaultKind::FacesCross, Entity::Face(ix(f))).with(Entity::Face(ix(g)))
        })
        .collect();
    for mirror in [false, true] {
        let (faults, _, _) = used(&touching(mirror));
        assert_eq!(faults, expected, "turned round: {mirror}");
    }
}
