//! Group 3 on bodies of many faces: a body of at least 256 faces, every one plain, has its face
//! pairs found by the box tree, and any other body has every pair walked (job 14.16, a site's
//! ground solid). The answers are the same either way; only the work differs.
//!
//! The terrain's rows, as [`terrain`] builds them: the top points first, row by row (point
//! `i·n + j` at `[i·STEP, j·STEP, height]`), then the outline's foot points; faces: two triangles a
//! cell, cell `(i, j)` giving faces `2·(i·(n − 1) + j)` and the one after, then the bottom, then
//! one upright quad under each outline edge.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    reason = "test code: a failure should stop loudly; rows and corners named as in the builder"
)]

mod common;

use common::{Rows, cylinder_into, ix, polyhedron};
use geom_check::{Entity, Fault, FaultKind, Level, check};
use geom_num::Exactness;
use geom_run::{Budget, BudgetKind, Stop, Stopped, WorkMeter};
use geom_topo::BodyKind;

/// Grid steps between neighbouring survey points.
const STEP: i64 = 1_000;

/// The faults of a full check of `rows` as an exact solid, and the work it charged.
fn run(rows: &Rows) -> (Vec<Fault>, u128) {
    let mut meter = WorkMeter::new(Budget::UNLIMITED);
    let report = check(
        &rows.body(BodyKind::Solid),
        Exactness::Exact,
        Level::Full,
        &mut meter,
    );
    (report.unwrap().faults().to_vec(), meter.used().work)
}

/// The outline of an `n` by `n` grid, counter-clockwise from above, as `(i, j)`.
fn ring(n: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    out.extend((0..n - 1).map(|i| (i, 0)));
    out.extend((0..n - 1).map(|j| (n - 1, j)));
    out.extend((1..n).rev().map(|i| (i, n - 1)));
    out.extend((1..n).rev().map(|j| (0, j)));
    out
}

/// A terrain solid on an `n` by `n` grid of points [`STEP`] apart, at `height(i, j)`: two
/// triangles a cell, a flat bottom at 0 and an upright quad under each outline edge.
fn terrain(n: usize, height: impl Fn(usize, usize) -> i64) -> Rows {
    ground(n, |i, j| [i as i64 * STEP, j as i64 * STEP, height(i, j)])
}

/// [`terrain`] with its top points where `top(i, j)` puts them; the foot points stay under the
/// outline's grid points.
fn ground(n: usize, top: impl Fn(usize, usize) -> [i64; 3]) -> Rows {
    let at = |i: usize, j: usize| i * n + j;
    let mut points: Vec<[i64; 3]> = Vec::new();
    for i in 0..n {
        for j in 0..n {
            points.push(top(i, j));
        }
    }
    let outline = ring(n);
    let foot = |k: usize| (n * n + k) as u32;
    for &(i, j) in &outline {
        points.push([i as i64 * STEP, j as i64 * STEP, 0]);
    }
    let mut faces: Vec<Vec<u32>> = Vec::new();
    for i in 0..n - 1 {
        for j in 0..n - 1 {
            let (a, b) = (at(i, j) as u32, at(i + 1, j) as u32);
            let (c, d) = (at(i + 1, j + 1) as u32, at(i, j + 1) as u32);
            faces.push(vec![a, b, c]);
            faces.push(vec![a, c, d]);
        }
    }
    faces.push((0..outline.len()).rev().map(foot).collect());
    for k in 0..outline.len() {
        let next = (k + 1) % outline.len();
        let (p, q) = (outline[k], outline[next]);
        faces.push(vec![
            foot(k),
            foot(next),
            at(q.0, q.1) as u32,
            at(p.0, p.1) as u32,
        ]);
    }
    let faces: Vec<&[u32]> = faces.iter().map(Vec::as_slice).collect();
    polyhedron(&points, &faces)
}

/// A rolling ground, 1,000 to 1,500 steps up.
fn rolling(i: usize, j: usize) -> i64 {
    1_000 + ((i * 7 + j * 13) % 11) as i64 * 50
}

/// A level ground, 1,000 steps up.
fn level(_: usize, _: usize) -> i64 {
    1_000
}

/// A ground sloping evenly, up 40 steps a point along one axis and 20 along the other.
fn sloped(i: usize, j: usize) -> i64 {
    1_000 + (i * 40 + j * 20) as i64
}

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

/// A prism on a convex polygon of `k` corners, on the parabola `y = x²` (in hundreds of steps) and
/// closed by the chord back to its first: `k + 2` plain faces.
fn prism(k: usize) -> Rows {
    let mut points = Vec::new();
    for z in [0, 50_000] {
        for t in 0..k as i64 {
            points.push([t * 1_000, t * t * 100, z]);
        }
    }
    let mut faces: Vec<Vec<u32>> = vec![
        (0..k as u32).rev().collect(),
        (k as u32..2 * k as u32).collect(),
    ];
    for t in 0..k {
        let next = (t + 1) % k;
        faces.push(vec![
            t as u32,
            next as u32,
            (k + next) as u32,
            (k + t) as u32,
        ]);
    }
    let faces: Vec<&[u32]> = faces.iter().map(Vec::as_slice).collect();
    polyhedron(&points, &faces)
}

#[test]
fn a_terrain_costs_in_step_with_its_faces_not_their_pairs() {
    // 97 faces, every pair walked (4,656 pairs), against 1,921 found by the tree: walking all of
    // the larger one's 1,844,160 pairs would cost several times as much a face.
    let (small, large) = (terrain(7, rolling), terrain(31, rolling));
    let ((small_faults, small_work), (large_faults, large_work)) = (run(&small), run(&large));
    assert_eq!((small_faults, large_faults), (vec![], vec![]));
    let (few, many) = (small.faces.len() as u128, large.faces.len() as u128);
    assert!(
        large_work * few < 2 * small_work * many,
        "{small_work} for {few} faces, {large_work} for {many}"
    );
}

#[test]
fn a_body_with_a_face_that_is_not_plain_walks_every_pair() {
    let plain = terrain(13, rolling);
    let mut mixed = terrain(13, rolling);
    cylinder_into(&mut mixed);
    let ((_, alone), (faults, work)) = (run(&plain), run(&mixed));
    let faces = mixed.faces.len() as u128;
    // A unit for each of its pairs, beyond the terrain's own work, give or take the terrain's own
    // pairs, which are far fewer than half.
    assert!(work > alone + faces * (faces - 1) / 4, "{alone} {work}");
    // The cylinder's faces are the last three; the pairs a plane and a cylinder leave unsettled
    // are reported against them.
    let cylinder = (faces - 3) as u32;
    assert!(faults.iter().any(|f| f.kind == FaultKind::PairUnchecked
        && f.with.is_some_and(|w| w == Entity::Face(ix(cylinder)))));
}

#[test]
fn a_point_below_the_bottom_crosses_it_from_each_of_its_triangles_in_row_order() {
    let n = 13;
    let rows = terrain(n, |i, j| {
        if (i, j) == (6, 6) {
            -500
        } else {
            rolling(i, j)
        }
    });
    let (faults, _) = run(&rows);
    let cell = |i: usize, j: usize| 2 * (i * (n - 1) + j) as u32;
    let bottom = (2 * (n - 1) * (n - 1)) as u32;
    // The triangles round point (6, 6), by row: both of cell (5, 5), the first of (5, 6), the
    // second of (6, 5), and both of (6, 6).
    let crossing = [
        cell(5, 5),
        cell(5, 5) + 1,
        cell(5, 6),
        cell(6, 5) + 1,
        cell(6, 6),
        cell(6, 6) + 1,
    ];
    let expected: Vec<Fault> = crossing
        .iter()
        .map(|&t| {
            Fault::at(FaultKind::FacesCross, Entity::Face(ix(t))).with(Entity::Face(ix(bottom)))
        })
        .collect();
    assert_eq!(faults, expected);
}

#[test]
fn the_tree_starts_at_256_faces() {
    // A prism of 256 faces costs less than one of 255: its pairs come from the tree.
    let (walked, walked_work) = run(&prism(253));
    let (treed, treed_work) = run(&prism(254));
    assert_eq!((walked, treed), (vec![], vec![]));
    assert!(treed_work < walked_work, "{treed_work} {walked_work}");
}

#[test]
fn a_budget_short_of_a_many_faced_check_s_need_stops_it() {
    // A prism of 256 faces, its pairs from the tree. A budget of logical bytes short of the whole
    // check's need, wherever it runs out (the tree's entries, build and pairs among the places),
    // stops the check for its logical bytes: a tree the meter refused leaves every pair to the
    // walk, and the walk's first charge stops. The whole need lets the check pass.
    let body = prism(254).body(BodyKind::Solid);
    let run_with = |bytes: u64| {
        let mut meter = WorkMeter::new(Budget::new(u64::MAX, bytes));
        check(&body, Exactness::Exact, Level::Full, &mut meter)
            .map(|report| report.passed())
            .map_err(Stopped::reason)
    };
    let mut meter = WorkMeter::new(Budget::UNLIMITED);
    let whole = check(&body, Exactness::Exact, Level::Full, &mut meter).unwrap();
    assert!(whole.passed());
    let need = u64::try_from(meter.used().logical_bytes).unwrap();
    assert_eq!(run_with(need), Ok(true));
    let shorts: Vec<u64> = (0..64).map(|k| need * k / 64).chain([need - 1]).collect();
    for short in shorts {
        assert_eq!(
            run_with(short),
            Err(Stop::OverBudget(BudgetKind::LogicalBytes)),
            "{short} of {need} logical bytes"
        );
    }
}

#[test]
fn a_level_or_evenly_sloped_ground_costs_about_what_a_rolling_one_does() {
    // Neighbouring triangles of a level or evenly sloped ground lie on one plane. The line of a
    // side of one has the two on its two sides, meeting on it only at the vertices and the edge
    // they share: a sign for each corner settles them, as one for each corner settles two that
    // cross, and keeps no outline. Cutting each side's line against the other face instead cost
    // these grounds twice a rolling one's work and over twice its logical bytes (1,468,460 work
    // and 146,867,264 bytes against 730,618 and 65,617,472 at 31 by 31 points).
    let (_, rolling_work, rolling_bytes) = used(&terrain(31, rolling));
    for (name, height) in [
        ("level", level as fn(usize, usize) -> i64),
        ("sloped", sloped),
    ] {
        let (faults, work, bytes) = used(&terrain(31, height));
        assert_eq!(faults, vec![], "{name}");
        assert!(
            2 * work < 3 * rolling_work && bytes < rolling_bytes,
            "{name}: {work} work and {bytes} bytes, a rolling ground {rolling_work} and              {rolling_bytes}"
        );
    }
}

#[test]
fn a_level_ground_folded_over_itself_crosses_where_it_overlaps() {
    // Point (6, 6) of a level ground moved one and a half steps along x, past point (7, 6): the
    // triangles round it, of cells (5, 5) to (6, 6), now cover those of cells (6, 5) to (7, 6),
    // on the one plane. Each pair that overlaps is found, as cutting every side's line finds it.
    let n = 13;
    let rows = ground(n, |i, j| {
        let x = if (i, j) == (6, 6) {
            7 * STEP + STEP / 2
        } else {
            i as i64 * STEP
        };
        [x, j as i64 * STEP, 1_000]
    });
    let (faults, _, _) = used(&rows);
    let pairs: [(u32, u32); 26] = [
        (130, 154),
        (130, 155),
        (130, 179),
        (130, 180),
        (131, 154),
        (131, 155),
        (131, 156),
        (131, 179),
        (131, 180),
        (131, 181),
        (132, 154),
        (132, 155),
        (132, 156),
        (132, 179),
        (132, 180),
        (132, 181),
        (154, 155),
        (155, 179),
        (155, 180),
        (156, 157),
        (156, 179),
        (156, 180),
        (156, 181),
        (157, 179),
        (157, 180),
        (157, 181),
    ];
    let expected: Vec<Fault> = pairs
        .iter()
        .map(|&(f, g)| {
            Fault::at(FaultKind::FacesCross, Entity::Face(ix(f))).with(Entity::Face(ix(g)))
        })
        .collect();
    assert_eq!(faults, expected);
}
