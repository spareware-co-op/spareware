//! The surface's promises over any small set of points, checked here by sums of our own rather
//! than by the code under test: the points on a 6 by 6 grid of 1 m squares, so many fours stand
//! on one circle. Run as property tests in `cargo test`, and under libFuzzer with
//! `cargo bolero test <name> --package construct-site`.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::many_single_char_names,
    reason = "test code; the rules are for the crate's own code, and points are named as               geometry names them"
)]

mod common;

use bolero::check;
use common::{orient, points_mm};
use construct_site::{ContourRule, Face, SiteError, Surface, contours};
use std::collections::{BTreeMap, BTreeSet};

/// Above zero when `d` is inside the circle through `a`, `b`, `c` (anticlockwise).
fn in_circle(a: [i64; 3], b: [i64; 3], c: [i64; 3], d: [i64; 3]) -> i128 {
    let row = |p: [i64; 3]| {
        let x = i128::from(p[0] - d[0]);
        let y = i128::from(p[1] - d[1]);
        (x, y, x * x + y * y)
    };
    let (ax, ay, aw) = row(a);
    let (bx, by, bw) = row(b);
    let (cx, cy, cw) = row(c);
    ax * (by * cw - bw * cy) - ay * (bx * cw - bw * cx) + aw * (bx * cy - by * cx)
}

/// Above zero when lifted `d` is above the plane of lifted `a`, `b`, `c` (anticlockwise in
/// plan): the determinant is the plan's twice-area times how far `d` is above the plane.
fn above(a: [i64; 3], b: [i64; 3], c: [i64; 3], d: [i64; 3]) -> i128 {
    let v = |p: [i64; 3]| [p[0] - a[0], p[1] - a[1], p[2] - a[2]].map(i128::from);
    let ([ux, uy, uz], [vx, vy, vz], [wx, wy, wz]) = (v(b), v(c), v(d));
    ux * (vy * wz - vz * wy) - uy * (vx * wz - vz * wx) + uz * (vx * wy - vy * wx)
}

/// The points: each `(x, y, z)` at `x % 6`, `y % 6` metres and `z` tenths of a metre, the first
/// at each place kept, at most 30.
fn place(raw: &[(u8, u8, i8)]) -> Vec<[i64; 3]> {
    let mut seen = BTreeSet::new();
    raw.iter()
        .filter_map(|(x, y, z)| {
            let at = (i64::from(x % 6), i64::from(y % 6));
            seen.insert(at)
                .then_some([at.0 * 1000, at.1 * 1000, i64::from(*z) * 100])
        })
        .take(30)
        .collect()
}

/// Every surface: the same in any order; every point a corner; every face anticlockwise; the
/// faces fill the outline exactly; no point inside any face's circle; where four stand on one
/// circle, the lower diagonal, or on one plane the one through the least; and its contours
/// drawn without a fault, each closed line from its least point.
#[test]
fn surfaces_keep_their_promises() {
    check!().with_type::<Vec<(u8, u8, i8)>>().for_each(|raw| {
        let at = place(raw);
        let surface = Surface::of(&points_mm(&at));
        let steps: Vec<[i64; 3]> = at
            .iter()
            .map(|p| [p[0] * 6400, p[1] * 6400, p[2] * 6400])
            .collect();
        let flat = steps.len() < 3 || steps.iter().all(|p| orient(steps[0], steps[1], *p) == 0);
        let Ok(surface) = surface else {
            let refused = surface.unwrap_err();
            assert!(flat, "{refused}");
            assert!(matches!(
                refused,
                SiteError::TooFew { .. } | SiteError::OnOneLine
            ));
            return;
        };
        assert!(!flat);
        let mut reversed = at.clone();
        reversed.reverse();
        assert_eq!(Surface::of(&points_mm(&reversed)).unwrap(), surface);

        let faces: &[Face] = surface.faces();
        let corners: BTreeSet<[i64; 3]> = faces.iter().flat_map(|f| f.corners).collect();
        assert_eq!(corners, steps.iter().copied().collect());

        let outline = surface.outline();
        let n = outline.len();
        let hull: i128 = (0..n)
            .map(|k| {
                let (p, q) = (outline[k], outline[(k + 1) % n]);
                i128::from(p[0]) * i128::from(q[1]) - i128::from(p[1]) * i128::from(q[0])
            })
            .sum();
        let mut twice = 0;
        let mut edges: BTreeMap<([i64; 3], [i64; 3]), [i64; 3]> = BTreeMap::new();
        for face in faces {
            let [a, b, c] = face.corners;
            assert!(orient(a, b, c) > 0);
            twice += orient(a, b, c);
            for p in &steps {
                assert!(in_circle(a, b, c, *p) <= 0, "{p:?} inside {face:?}");
            }
            for (p, q, r) in [(a, b, c), (b, c, a), (c, a, b)] {
                assert!(edges.insert((p, q), r).is_none());
            }
        }
        assert_eq!(twice, hull);
        for k in 0..n {
            assert!(edges.contains_key(&(outline[k], outline[(k + 1) % n])));
        }
        assert_eq!(outline.iter().min(), Some(&outline[0]));

        for (&(p, q), &r) in &edges {
            let Some(&s) = edges.get(&(q, p)) else {
                continue;
            };
            // The edge p-q between faces (p, q, r) and (q, p, s).
            if in_circle(p, q, r, s) != 0 {
                continue;
            }
            let lift = above(p, q, r, s);
            assert!(lift >= 0, "{p:?}-{q:?} is the higher diagonal");
            if lift == 0 {
                let least = *[p, q, r, s].iter().min().unwrap();
                assert!(least == p || least == q, "{p:?}-{q:?} misses {least:?}");
            }
        }

        let lines = contours(&surface, &ContourRule::new(common::mm(100), 5).unwrap()).unwrap();
        for line in &lines {
            assert!(line.points.len() > 1);
            if line.closed {
                assert_eq!(line.points.iter().min(), Some(&line.points[0]));
            }
        }
    });
}
