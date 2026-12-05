//! Snap rounding (src/snap.rs): crossings rounded to the grid, every segment bent through the hot
//! pixels it passes, and no two chains crossing.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_site::{Seg, snap_round};
use construct_solver::COORD_LIMIT;
use std::collections::BTreeSet;

/// Twice the signed area of `a`, `b`, `c`, as the crate's orientation.
fn orient(a: [i64; 2], b: [i64; 2], c: [i64; 2]) -> i128 {
    let (ux, uy) = (i128::from(b[0] - a[0]), i128::from(b[1] - a[1]));
    let (vx, vy) = (i128::from(c[0] - a[0]), i128::from(c[1] - a[1]));
    ux * vy - uy * vx
}

/// Whether the segments `first` and `second` cross at one place inside both.
fn cross_inside(first: Seg, second: Seg) -> bool {
    let ([p, q], [r, u]) = (first, second);
    let (o1, o2) = (orient(p, q, r).signum(), orient(p, q, u).signum());
    let (o3, o4) = (orient(r, u, p).signum(), orient(r, u, q).signum());
    o1 != 0 && o2 != 0 && o3 != 0 && o4 != 0 && o1 != o2 && o3 != o4
}

/// Whether `c` lies on the segment `s`, its ends left out.
fn on_middle(s: Seg, c: [i64; 2]) -> bool {
    let [u, v] = s;
    c != u
        && c != v
        && orient(u, v, c) == 0
        && u[0].min(v[0]) <= c[0]
        && c[0] <= u[0].max(v[0])
        && u[1].min(v[1]) <= c[1]
        && c[1] <= u[1].max(v[1])
}

/// Where two segments cross, rounded to the nearest grid point a half up, worked exactly as a
/// fraction: a float can land just under a half and round it down.
fn rounded_crossing(first: Seg, second: Seg) -> Option<[i64; 2]> {
    if !cross_inside(first, second) {
        return None;
    }
    let ([p, q], [r, u]) = (first, second);
    let along = [i128::from(q[0] - p[0]), i128::from(q[1] - p[1])];
    let other = [i128::from(u[0] - r[0]), i128::from(u[1] - r[1])];
    let between = [i128::from(r[0] - p[0]), i128::from(r[1] - p[1])];
    let (mut num, mut den) = (
        between[0] * other[1] - between[1] * other[0],
        along[0] * other[1] - along[1] * other[0],
    );
    if den < 0 {
        (num, den) = (-num, -den);
    }
    // p + along num / den, a half up: the floor of (2 p den + 2 along num + den) / (2 den).
    let at = |axis: usize| {
        (2 * i128::from(p[axis]) * den + 2 * along[axis] * num + den).div_euclid(2 * den) as i64
    };
    Some([at(0), at(1)])
}

/// Whether the segment `s` meets the closed square of side one round `c`: what passing through
/// `c`'s pixel needs.
fn near(s: Seg, c: [i64; 2]) -> bool {
    // Doubled, the square is from 2c - 1 to 2c + 1; the segment meets it unless all of it is past
    // one side, or the square's corners are all on one side of its line.
    let [p, q] = s.map(|a| [2 * a[0], 2 * a[1]]);
    let (lo, hi) = ([2 * c[0] - 1, 2 * c[1] - 1], [2 * c[0] + 1, 2 * c[1] + 1]);
    if p[0].max(q[0]) < lo[0]
        || p[0].min(q[0]) > hi[0]
        || p[1].max(q[1]) < lo[1]
        || p[1].min(q[1]) > hi[1]
    {
        return false;
    }
    let sides = [
        [lo[0], lo[1]],
        [hi[0], lo[1]],
        [hi[0], hi[1]],
        [lo[0], hi[1]],
    ]
    .map(|k| orient(p, q, k));
    sides.iter().any(|s| *s >= 0) && sides.iter().any(|s| *s <= 0)
}

/// The promises for `segments`: each chain from its segment's first end to its second, through
/// hot pixels' centres near it; no two pieces of chains crossing, and no corner on the middle of
/// another piece; the same chains in any order. Hot pixels are checked only for `small` places,
/// where this test's whole-number crossings stay well inside an `i128`.
fn keeps(segments: &[Seg], small: bool) {
    let chains = snap_round(segments).unwrap();
    assert_eq!(chains.len(), segments.len());
    let mut hot: BTreeSet<[i64; 2]> = segments.iter().flatten().copied().collect();
    for (k, s) in segments.iter().enumerate() {
        for t in &segments[k + 1..] {
            hot.extend(rounded_crossing(*s, *t));
        }
    }
    let mut pieces: BTreeSet<Seg> = BTreeSet::new();
    let mut corners: BTreeSet<[i64; 2]> = BTreeSet::new();
    for (s, chain) in segments.iter().zip(&chains) {
        assert_eq!(chain.first(), Some(&s[0]), "{s:?} -> {chain:?}");
        assert_eq!(chain.last(), Some(&s[1]), "{s:?} -> {chain:?}");
        for c in chain {
            assert!(
                !small || hot.contains(c),
                "{c:?} of {s:?} is no hot pixel: {chain:?}"
            );
            assert!(near(*s, *c), "{c:?} is not near {s:?}");
            corners.insert(*c);
        }
        for pair in chain.windows(2) {
            assert_ne!(pair[0], pair[1]);
            let piece = if pair[0] < pair[1] {
                [pair[0], pair[1]]
            } else {
                [pair[1], pair[0]]
            };
            pieces.insert(piece);
        }
    }
    let pieces: Vec<Seg> = pieces.into_iter().collect();
    for (k, a) in pieces.iter().enumerate() {
        for b in &pieces[k + 1..] {
            assert!(!cross_inside(*a, *b), "{a:?} crosses {b:?}");
        }
        for c in &corners {
            assert!(!on_middle(*a, *c), "{c:?} stands on the middle of {a:?}");
        }
    }
    let mut turned: Vec<Seg> = segments.to_vec();
    turned.reverse();
    let mut again = snap_round(&turned).unwrap();
    again.reverse();
    assert_eq!(
        again, chains,
        "the same segments in another order give other chains"
    );
}

/// Two segments crossing between grid points meet at the grid point nearest their crossing (a
/// half up), each bent through it.
#[test]
fn a_crossing_is_rounded_and_both_pass_it() {
    let s = [[0, 0], [10, 3]];
    let t = [[0, 3], [10, 0]];
    let chains = snap_round(&[s, t]).unwrap();
    // They cross at 5, 1.5: rounded up to 5, 2.
    assert_eq!(
        chains,
        [vec![[0, 0], [5, 2], [10, 3]], vec![[0, 3], [5, 2], [10, 0]]]
    );
    keeps(&[s, t], true);
}

/// A segment passing through a hot pixel it does not cross in is bent through its centre too,
/// and one that passes outside it is not; segments meeting at an end or along a line add nothing.
#[test]
fn a_segment_through_a_hot_pixel_is_bent_to_it() {
    let s = [[0, 0], [10, 3]];
    let t = [[0, 3], [10, 0]];
    // Through the pixel of 5, 2 (from 4.5, 1.5 to 5.5, 2.5) at 5, 2.2; the other at 5, 3.2.
    let through = [[0, 2], [25, 3]];
    let past = [[0, 3], [25, 4]];
    let chains = snap_round(&[s, t, through, past]).unwrap();
    assert!(chains[2].contains(&[5, 2]), "{:?}", chains[2]);
    assert!(!chains[3].contains(&[5, 2]), "{:?}", chains[3]);
    keeps(&[s, t, through, past], true);
    let touching = [
        [[0, 0], [4, 4]],
        [[4, 4], [8, 0]],
        [[0, 0], [8, 0]],
        [[2, 0], [6, 0]],
    ];
    let chains = snap_round(&touching).unwrap();
    assert_eq!(chains[0], [[0, 0], [4, 4]]);
    assert_eq!(chains[2], [[0, 0], [2, 0], [6, 0], [8, 0]]);
    keeps(&touching, true);
}

/// A segment of no length is its one point; places past construct-solver's reach are not taken.
#[test]
fn a_point_and_a_place_too_far() {
    assert_eq!(snap_round(&[[[3, 4], [3, 4]]]).unwrap(), [vec![[3, 4]]]);
    assert_eq!(snap_round(&[]).unwrap(), Vec::<Vec<[i64; 2]>>::new());
    let far = COORD_LIMIT;
    assert!(snap_round(&[[[0, 0], [far, 0]]]).is_some());
    assert!(snap_round(&[[[0, 0], [far + 1, 0]]]).is_none());
    assert!(snap_round(&[[[0, -far - 1], [0, 0]]]).is_none());
}

/// Crossings worked exactly at the far reach of a site, where floating point could not: two long
/// segments across the whole reach.
#[test]
fn crossings_far_out_are_exact() {
    let far = COORD_LIMIT;
    let s = [[-far, -far], [far, far - 1]];
    let t = [[-far, far], [far, -far + 3]];
    let chains = snap_round(&[s, t]).unwrap();
    assert_eq!(chains[0].len(), 3, "{chains:?}");
    assert_eq!(chains[0][1], chains[1][1]);
    keeps(&[s, t], false);
}

/// Any segments in a small square keep every promise: ends and crossings land on few grid
/// points there, so pixels are often shared and segments often pass near others' crossings.
#[test]
fn any_segments_keep_every_promise() {
    bolero::check!()
        .with_type::<Vec<(i8, i8, i8, i8)>>()
        .for_each(|raw| {
            let segments: Vec<Seg> = raw
                .iter()
                .take(14)
                .map(|(a, b, c, d)| {
                    [
                        [i64::from(*a % 24), i64::from(*b % 24)],
                        [i64::from(*c % 24), i64::from(*d % 24)],
                    ]
                })
                .collect();
            keeps(&segments, true);
        });
}
