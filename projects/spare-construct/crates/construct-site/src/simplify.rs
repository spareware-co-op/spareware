//! Simplify Surface (job 28.31, piece A290): a site's points thinned to a vertical accuracy, so a
//! dense survey becomes a lighter ground that stays as true as a person asks.
//!
//! **What it promises** ([`simplify`]): every point taken away lies within the accuracy, up or
//! down, of the ground the points left make (the surface of [`crate::surface`]), so the ground
//! never strays from a surveyed point by more than the accuracy; the outline's corners are all
//! kept, so the site covers the same ground; and the same points and accuracy give the same points
//! left, in any order. An accuracy of zero takes away only points that lie exactly on the ground
//! their neighbours make (a flat or evenly sloped stretch keeps only its edge).
//!
//! **How.** In passes, until a pass takes nothing away: the ground of the points left is made; then
//! each point not on the outline is looked at in the points' order (by `x`, then `y`), and one
//! whose neighbours were not touched yet in this pass is taken away when the ground its neighbours
//! make over its patch (the triangles round it) holds it and every point already taken away under
//! that patch within the accuracy. A patch's ground without its point is the Delaunay surface of
//! its neighbours over the patch: the patch's sides are edges of the ground and stay so with fewer
//! points, so no triangle of the neighbours' surface crosses them. Each test is exact: a point's
//! place in a triangle by the signs of three cross products, and its height against the triangle's
//! by `|z D - (wa za + wb zb + wc zc)| <= accuracy |D|`, all in 128-bit whole numbers (corners within
//! 2^41 steps and elevations within 2^37: each product under 2^120).
//!
//! **Cost.** Each pass makes the ground once (O(n log n)) and each point's patch from a handful of
//! neighbours; points taken away are found by a grid of buckets about the patch.
//!
//! Depends on this crate's points and surface. Nothing here is interim.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "corners within the grid's reach (2^41 steps) and elevations within 2^37 steps: the \
              cross products and their sums with elevations are under 2^121, held by 128 bits"
)]

use crate::error::SiteError;
use crate::points::{ELEVATION_LIMIT, Points, SitePoint};
use crate::surface::Surface;
use construct_params::Length;
use construct_solver::Point;
use std::collections::{BTreeMap, BTreeSet};

/// The most an accuracy may be: the elevation limit, 20 km.
pub const MOST_ACCURACY: Length = ELEVATION_LIMIT;

/// `(b - a) x (c - a)`, in plan.
fn cross(a: [i64; 3], b: [i64; 3], c: [i64; 3]) -> i128 {
    let (ax, ay) = (i128::from(a[0]), i128::from(a[1]));
    (i128::from(b[0]) - ax) * (i128::from(c[1]) - ay)
        - (i128::from(b[1]) - ay) * (i128::from(c[0]) - ax)
}

/// A triangle's twice-signed area and the three weights of `point` in it: each the cross product
/// with `point` in place of one corner.
fn weights(triangle: &[[i64; 3]; 3], point: [i64; 3]) -> (i128, [i128; 3]) {
    let [first, second, third] = *triangle;
    (
        cross(first, second, third),
        [
            cross(point, second, third),
            cross(first, point, third),
            cross(first, second, point),
        ],
    )
}

/// Whether `point` lies in `triangle` in plan, its sides included.
fn holds(triangle: &[[i64; 3]; 3], point: [i64; 3]) -> bool {
    let (area, weight) = weights(triangle, point);
    if area > 0 {
        weight.iter().all(|w| *w >= 0)
    } else {
        weight.iter().all(|w| *w <= 0)
    }
}

/// Whether `point`'s elevation is within `accuracy` steps of `triangle`'s plane above it.
fn near(triangle: &[[i64; 3]; 3], point: [i64; 3], accuracy: i128) -> bool {
    let (area, weight) = weights(triangle, point);
    let on: i128 = weight
        .iter()
        .zip(triangle)
        .map(|(w, corner)| w * i128::from(corner[2]))
        .sum();
    (i128::from(point[2]) * area - on).abs() <= accuracy * area.abs()
}

/// The points taken away so far, in buckets of a square grid, to find those under a patch.
struct Taken {
    size: i64,
    buckets: BTreeMap<(i64, i64), Vec<[i64; 3]>>,
}

impl Taken {
    fn bucket(&self, x: i64, y: i64) -> (i64, i64) {
        (x.div_euclid(self.size), y.div_euclid(self.size))
    }

    fn add(&mut self, p: [i64; 3]) {
        let key = self.bucket(p[0], p[1]);
        self.buckets.entry(key).or_default().push(p);
    }

    /// The points taken away within the box `[x0, y0, x1, y1]`.
    fn within(&self, b: [i64; 4]) -> Vec<[i64; 3]> {
        let (i0, j0) = self.bucket(b[0], b[1]);
        let (i1, j1) = self.bucket(b[2], b[3]);
        let mut out = Vec::new();
        for (_, held) in self.buckets.range((i0, i64::MIN)..=(i1, i64::MAX)) {
            for p in held {
                let (_, j) = self.bucket(p[0], p[1]);
                if (j0..=j1).contains(&j)
                    && (b[0]..=b[2]).contains(&p[0])
                    && (b[1]..=b[3]).contains(&p[1])
                {
                    out.push(*p);
                }
            }
        }
        out
    }
}

/// The neighbours of the point `corner` when it can be taken away: the ground its neighbours make
/// over its patch (`patch`, its triangles) holds it and every point already taken away under the
/// patch within `tolerance` steps; `None` when it cannot.
fn removable(
    corner: [i64; 3],
    patch: &[[[i64; 3]; 3]],
    taken: &Taken,
    tolerance: i128,
) -> Option<BTreeMap<[i64; 2], i64>> {
    let at = [corner[0], corner[1]];
    let mut neighbours: BTreeMap<[i64; 2], i64> = BTreeMap::new();
    for triangle in patch {
        for c in triangle {
            if [c[0], c[1]] != at {
                neighbours.insert([c[0], c[1]], c[2]);
            }
        }
    }
    let star: Vec<SitePoint> = neighbours
        .iter()
        .map(|(xy, z)| SitePoint {
            at: Point { x: xy[0], y: xy[1] },
            elevation: Length::from_steps(*z),
        })
        .collect();
    let ground = Surface::of(&Points::new(star).ok()?).ok()?;
    let mut bounds = [i64::MAX, i64::MAX, i64::MIN, i64::MIN];
    for xy in neighbours.keys() {
        bounds = [
            bounds[0].min(xy[0]),
            bounds[1].min(xy[1]),
            bounds[2].max(xy[0]),
            bounds[3].max(xy[1]),
        ];
    }
    let mut under = taken.within(bounds);
    under.retain(|q| patch.iter().any(|t| holds(t, *q)));
    under.push(corner);
    under
        .iter()
        .all(|q| {
            ground
                .faces()
                .iter()
                .find(|f| holds(&f.corners, *q))
                .is_some_and(|f| near(&f.corners, *q, tolerance))
        })
        .then_some(neighbours)
}

/// The points `points` thinned to within `accuracy` of the ground the points left make, the
/// outline's corners kept.
///
/// # Errors
/// [`SiteError::Accuracy`] for an accuracy below zero or above [`MOST_ACCURACY`]; any refusal of
/// [`Surface::of`] for points that make no ground.
pub fn simplify(points: &Points, accuracy: Length) -> Result<Points, SiteError> {
    if accuracy.steps() < 0 || accuracy > MOST_ACCURACY {
        return Err(SiteError::Accuracy);
    }
    let tolerance = i128::from(accuracy.steps());
    let mut left: Vec<SitePoint> = points.points().to_vec();
    // Buckets about as wide as the points are apart, from the points' box and their count.
    let (mut x0, mut y0, mut x1, mut y1) = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
    for p in &left {
        x0 = x0.min(p.at.x);
        y0 = y0.min(p.at.y);
        x1 = x1.max(p.at.x);
        y1 = y1.max(p.at.y);
    }
    let span = (x1.saturating_sub(x0)).max(y1.saturating_sub(y0)).max(1);
    let across = i64::try_from(left.len().isqrt().max(1)).unwrap_or(1);
    let mut taken = Taken {
        size: (span / across).max(1),
        buckets: BTreeMap::new(),
    };
    loop {
        let current = Points::new(left.clone())?;
        let surface = Surface::of(&current)?;
        let outline: BTreeSet<[i64; 2]> = surface.outline().iter().map(|c| [c[0], c[1]]).collect();
        // Each point's triangles, by its place.
        let mut round: BTreeMap<[i64; 2], Vec<[[i64; 3]; 3]>> = BTreeMap::new();
        for face in surface.faces() {
            for corner in face.corners {
                round
                    .entry([corner[0], corner[1]])
                    .or_default()
                    .push(face.corners);
            }
        }
        let mut touched: BTreeSet<[i64; 2]> = BTreeSet::new();
        let mut gone: BTreeSet<[i64; 2]> = BTreeSet::new();
        for p in current.points() {
            let at = [p.at.x, p.at.y];
            if outline.contains(&at) || touched.contains(&at) {
                continue;
            }
            let Some(patch) = round.get(&at) else {
                continue;
            };
            let Some(neighbours) = removable(p.corner(), patch, &taken, tolerance) else {
                continue;
            };
            gone.insert(at);
            touched.insert(at);
            touched.extend(neighbours.keys().copied());
        }
        if gone.is_empty() {
            return Ok(current);
        }
        for p in &left {
            if gone.contains(&[p.at.x, p.at.y]) {
                taken.add(p.corner());
            }
        }
        left.retain(|p| !gone.contains(&[p.at.x, p.at.y]));
    }
}
