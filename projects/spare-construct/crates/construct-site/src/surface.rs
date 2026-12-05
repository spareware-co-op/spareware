//! A site's ground surface (job 14.16, CON-A17-F1-P1): its points joined into triangles, each flat
//! through its three corners at their elevations, so the surface is exact and nothing is rounded.
//!
//! **What it is** ([`Surface::of`]): the Delaunay triangulation of the points in plan (no point
//! inside any triangle's circle), over their convex hull, which is the site's outline
//! ([`Surface::outline`]). Every corner is a grid point at a whole grid step of elevation, so each
//! triangle ([`Face`]) is an exact plane.
//!
//! **One surface for one set of points.** Where four points lie on one circle (a survey's square
//! grid is made of such fours) the triangulation may take either diagonal, and the two give
//! different ground unless the four are on one plane. The choice is made by a rule that depends on
//! neither the order the points come in nor where they are: of the two, the diagonal whose lifted
//! segment (each end at its elevation) is the lower where the plan diagonals cross, so the ground
//! over the four is the lower of the two it could be, compared exactly (the rule construct-slabs'
//! shape-edited floors use). Repeated over every such four it ends at the lowest surface the points
//! allow under the Delaunay rule (each flip lowers the ground over its four and nothing else). Where
//! the four lifted points are on one plane both diagonals give the same ground, and the diagonal
//! that has the least of the four points (by x, then y) is taken, so even the triangles, not only
//! the ground, are the same for the same points in any order. Each such flip lowers the least ends
//! of the edges, so this ends too.
//!
//! **Order.** The faces come in one order for one set of points, neighbours together, each sharing
//! an edge with one before it: from the face whose corners are least, each next face the least one
//! beside those already listed. Each face starts at its least corner, anticlockwise seen from above. The outline
//! runs anticlockwise from its least corner and holds every point on the hull's edges.
//!
//! **Refused, in words** ([`SiteError`]): fewer than three points, or every point on one line.
//!
//! Method: the triangulation is the spade crate's (MIT OR Apache-2.0, pinned in Cargo.toml), whose
//! orientation and circle tests are exact on its double coordinates; a site's grid points are whole
//! numbers within 2^40 in size, which a double holds exactly, so its triangles are the exact
//! Delaunay triangulation of the grid points. The points are handed to it sorted by x, then y. The
//! tie rule above is ours, worked in whole numbers (num-bigint where the circle test's products
//! pass 128 bits): it is a choice the library does not make, so it cannot be taken from it.

#![allow(
    clippy::many_single_char_names,
    reason = "points and triangles' corners named as geometry names them: a, b, c, d, p, q"
)]

use crate::error::SiteError;
use crate::points::Points;
use num_bigint::BigInt;
use spade::{DelaunayTriangulation, HasPosition, Point2, Triangulation};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// One triangle of the ground: its three corners `[x, y, z]` in grid steps, anticlockwise seen
/// from above, `z` the elevation from the project's zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Face {
    /// Its corners, the least (by x, then y) first.
    pub corners: [[i64; 3]; 3],
}

/// A site's ground surface: its faces and its outline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Surface {
    faces: Vec<Face>,
    outline: Vec<[i64; 3]>,
}

/// A point handed to the triangulation: its place as doubles and its place in the sorted list.
struct Vertex {
    at: Point2<f64>,
    index: usize,
}

impl HasPosition for Vertex {
    type Scalar = f64;

    fn position(&self) -> Point2<f64> {
        self.at
    }
}

/// A grid coordinate as a double, exactly.
#[allow(
    clippy::cast_precision_loss,
    reason = "a site's coordinate is within construct-solver's COORD_LIMIT, 2^40 - 1 in size, \
              which a double (53 bits) holds exactly"
)]
fn exact(steps: i64) -> f64 {
    steps as f64
}

/// Twice the signed area of `a`, `b`, `c` in plan: above zero anticlockwise. Coordinates within
/// 2^40, so each product is within 2^82.
fn orient(a: [i64; 3], b: [i64; 3], c: [i64; 3]) -> i128 {
    let [ax, ay, _] = a.map(i128::from);
    let [bx, by, _] = b.map(i128::from);
    let [cx, cy, _] = c.map(i128::from);
    let (ux, uy) = (bx.saturating_sub(ax), by.saturating_sub(ay));
    let (vx, vy) = (cx.saturating_sub(ax), cy.saturating_sub(ay));
    ux.saturating_mul(vy).saturating_sub(uy.saturating_mul(vx))
}

/// Whether `d` lies on the circle through `a`, `b`, `c` (exactly).
#[allow(
    clippy::arithmetic_side_effects,
    reason = "big integers cannot overflow; nothing is converted back"
)]
fn on_circle(a: [i64; 3], b: [i64; 3], c: [i64; 3], d: [i64; 3]) -> bool {
    let [dx, dy, _] = d.map(BigInt::from);
    let row = |p: [i64; 3]| {
        let [px, py, _] = p.map(BigInt::from);
        let x = px - &dx;
        let y = py - &dy;
        let w = &x * &x + &y * &y;
        (x, y, w)
    };
    let (ax, ay, aw) = row(a);
    let (bx, by, bw) = row(b);
    let (cx, cy, cw) = row(c);
    let det = &ax * (&by * &cw - &bw * &cy) - &ay * (&bx * &cw - &bw * &cx)
        + &aw * (&bx * &cy - &by * &cx);
    det == BigInt::from(0)
}

/// Of the two diagonals of the convex four `a`, `d`, `b`, `c` (anticlockwise), how the lifted
/// `a`-`b` stands to the lifted `c`-`d` where the plan diagonals cross: `Less` when `a`-`b` is the
/// lower there.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "big integers cannot overflow; nothing is converted back"
)]
fn lifted_order(a: [i64; 3], b: [i64; 3], c: [i64; 3], d: [i64; 3]) -> Ordering {
    let [a, b, c, d] = [a, b, c, d].map(|p| p.map(BigInt::from));
    let [ax, ay, az] = a;
    let [bx, by, bz] = b;
    let [cx, cy, cz] = c;
    let [dx, dy, dz] = d;
    let cross = |u: (&BigInt, &BigInt), v: (&BigInt, &BigInt)| u.0 * v.1 - u.1 * v.0;
    let ab = (&bx - &ax, &by - &ay);
    let cd = (&dx - &cx, &dy - &cy);
    let ac = (&cx - &ax, &cy - &ay);
    // The crossing is a + t (b - a) = c + s (d - c), with t = tn / den and s = sn / den.
    let den = cross((&ab.0, &ab.1), (&cd.0, &cd.1));
    let tn = cross((&ac.0, &ac.1), (&cd.0, &cd.1));
    let sn = cross((&ac.0, &ac.1), (&ab.0, &ab.1));
    // Both heights there, times den.
    let on_ab = &az * &den + &tn * (&bz - &az);
    let on_cd = &cz * &den + &sn * (&dz - &cz);
    let order = on_ab.cmp(&on_cd);
    if den < BigInt::from(0) {
        order.reverse()
    } else {
        order
    }
}

/// The triangles, as indices into the sorted points, each anticlockwise.
type Triangles = Vec<[usize; 3]>;

/// A triangle's three edges, each from a corner to the next, in its order round.
fn sides(tri: [usize; 3]) -> [(usize, usize); 3] {
    let [a, b, c] = tri;
    [(a, b), (b, c), (c, a)]
}

/// Every directed edge's triangle: edge `(p, q)` is in triangle `t` with `q` after `p` in it.
fn edges_of(triangles: &Triangles) -> BTreeMap<(usize, usize), usize> {
    let mut edges = BTreeMap::new();
    for (t, tri) in triangles.iter().enumerate() {
        for side in sides(*tri) {
            edges.insert(side, t);
        }
    }
    edges
}

/// The corner of triangle `tri` that is neither `p` nor `q`.
fn third(tri: [usize; 3], p: usize, q: usize) -> usize {
    tri.into_iter().find(|v| *v != p && *v != q).unwrap_or(p)
}

/// Settles every diagonal of four points on one circle by the module header's rule, flipping in
/// place. Each flip either lowers the ground over its four, or keeps it and gives the four's least
/// point to the diagonal, so it ends.
fn settle_ties(at: &[[i64; 3]], triangles: &mut Triangles) {
    let mut edges = edges_of(triangles);
    let mut queue: VecDeque<(usize, usize)> = VecDeque::new();
    let mut queued: BTreeSet<(usize, usize)> = BTreeSet::new();
    for &(p, q) in edges.keys() {
        if p < q && edges.contains_key(&(q, p)) && queued.insert((p, q)) {
            queue.push_back((p, q));
        }
    }
    let point = |v: usize| at.get(v).copied().unwrap_or([0, 0, 0]);
    while let Some((p, q)) = queue.pop_front() {
        queued.remove(&(p, q));
        // The edge a-b with a < b, in triangle (a, b, c) and its twin (b, a, d).
        let (a, b) = (p, q);
        let (Some(&t1), Some(&t2)) = (edges.get(&(a, b)), edges.get(&(b, a))) else {
            continue;
        };
        let (Some(&tri1), Some(&tri2)) = (triangles.get(t1), triangles.get(t2)) else {
            continue;
        };
        let (c, d) = (third(tri1, a, b), third(tri2, a, b));
        let (pa, pb, pc, pd) = (point(a), point(b), point(c), point(d));
        if !on_circle(pa, pb, pc, pd) {
            continue;
        }
        let flip = match lifted_order(pa, pb, pc, pd) {
            Ordering::Less => false,
            Ordering::Greater => true,
            // One plane: the diagonal with the least of the four points.
            Ordering::Equal => c.min(d) < a.min(b),
        };
        if !flip {
            continue;
        }
        // (a, b, c) and (b, a, d) become (a, d, c) and (d, b, c): the four anticlockwise are
        // a, d, b, c, and the diagonal c-d.
        for side in sides(tri1).into_iter().chain(sides(tri2)) {
            edges.remove(&side);
        }
        let (new1, new2) = ([a, d, c], [d, b, c]);
        if let Some(slot) = triangles.get_mut(t1) {
            *slot = new1;
        }
        if let Some(slot) = triangles.get_mut(t2) {
            *slot = new2;
        }
        for (t, tri) in [(t1, new1), (t2, new2)] {
            for side in sides(tri) {
                edges.insert(side, t);
            }
        }
        // The four outer edges may now stand on a circle with a new neighbour.
        for (u, v) in [(a, d), (d, b), (b, c), (c, a)] {
            let key = (u.min(v), u.max(v));
            if edges.contains_key(&(v, u)) && queued.insert(key) {
                queue.push_back(key);
            }
        }
    }
}

/// `tri` turned to start at its least corner, keeping its order round.
fn from_least(tri: [usize; 3]) -> [usize; 3] {
    let [a, b, c] = tri;
    if a <= b && a <= c {
        [a, b, c]
    } else if b <= a && b <= c {
        [b, c, a]
    } else {
        [c, a, b]
    }
}

/// The triangles in the module header's order: from the least, each next the least beside those
/// listed.
fn in_order(triangles: &Triangles) -> Triangles {
    let turned: Triangles = triangles.iter().map(|t| from_least(*t)).collect();
    let edges = edges_of(&turned);
    let mut waiting: BTreeSet<[usize; 3]> = BTreeSet::new();
    let mut listed: BTreeSet<[usize; 3]> = BTreeSet::new();
    let mut out = Vec::with_capacity(turned.len());
    if let Some(first) = turned.iter().min() {
        waiting.insert(*first);
    }
    while let Some(next) = waiting.pop_first() {
        if !listed.insert(next) {
            continue;
        }
        out.push(next);
        for (p, q) in sides(next) {
            if let Some(beside) = edges.get(&(q, p)).and_then(|t| turned.get(*t))
                && !listed.contains(beside)
            {
                waiting.insert(*beside);
            }
        }
    }
    out
}

/// The outline: the hull's edges (those of one triangle only), anticlockwise from the least point.
fn outline_of(triangles: &Triangles) -> Vec<usize> {
    let edges = edges_of(triangles);
    let next: BTreeMap<usize, usize> = edges
        .keys()
        .filter(|(p, q)| !edges.contains_key(&(*q, *p)))
        .map(|(p, q)| (*p, *q))
        .collect();
    let Some((&start, _)) = next.first_key_value() else {
        return Vec::new();
    };
    let mut out = vec![start];
    let mut at = start;
    while let Some(&to) = next.get(&at) {
        if to == start || out.len() > next.len() {
            break;
        }
        out.push(to);
        at = to;
    }
    out
}

impl Surface {
    /// The ground through `points`, as the module header says.
    ///
    /// # Errors
    /// [`SiteError::TooFew`] for fewer than three points, [`SiteError::OnOneLine`] when every point
    /// is on one line; [`SiteError::Triangulation`] if the library refuses a coordinate, which it
    /// does not for points that pass [`Points::new`].
    pub fn of(points: &Points) -> Result<Self, SiteError> {
        let count = points.points().len();
        if count < 3 {
            return Err(SiteError::TooFew { count });
        }
        let mut at: Vec<[i64; 3]> = points
            .points()
            .iter()
            .map(|p| [p.at.x, p.at.y, p.elevation.steps()])
            .collect();
        at.sort_unstable();
        let vertices: Vec<Vertex> = at
            .iter()
            .enumerate()
            .map(|(index, p)| Vertex {
                at: Point2::new(exact(p[0]), exact(p[1])),
                index,
            })
            .collect();
        let triangulation = DelaunayTriangulation::<Vertex>::bulk_load(vertices)
            .map_err(|e| SiteError::Triangulation(format!("{e:?}")))?;
        let mut triangles: Triangles = triangulation
            .inner_faces()
            .map(|face| face.vertices().map(|v| v.data().index))
            .collect();
        if triangles.is_empty() {
            return Err(SiteError::OnOneLine);
        }
        // spade gives each face anticlockwise; held to it, as the tie rule's flips assume it.
        let point = |v: usize| at.get(v).copied().unwrap_or([0, 0, 0]);
        if triangles
            .iter()
            .any(|t| orient(point(t[0]), point(t[1]), point(t[2])) <= 0)
        {
            return Err(SiteError::Triangulation(
                "a triangle that does not run anticlockwise".to_owned(),
            ));
        }
        settle_ties(&at, &mut triangles);
        let faces = in_order(&triangles)
            .into_iter()
            .map(|t| Face {
                corners: t.map(point),
            })
            .collect();
        let outline = outline_of(&triangles).into_iter().map(point).collect();
        Ok(Self { faces, outline })
    }

    /// Its faces, in the order the module header gives.
    #[must_use]
    pub fn faces(&self) -> &[Face] {
        &self.faces
    }

    /// Its outline: the points on its convex hull, anticlockwise from the least, each `[x, y, z]`.
    #[must_use]
    pub fn outline(&self) -> &[[i64; 3]] {
        &self.outline
    }
}
