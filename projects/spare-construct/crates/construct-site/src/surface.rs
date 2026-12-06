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
//! beside those already listed. Each face starts at its least corner, anticlockwise seen from
//! above. The outline runs anticlockwise from its least corner and holds every point on the hull's
//! edges.
//!
//! **With breaklines** ([`Surface::of_breaks`], [`crate::breaks`]): the constrained Delaunay
//! triangulation that keeps each segment as an edge, no point inside a triangle's circle that the
//! triangle can see past the segments; the tie rule above settles the rest and never flips a
//! segment.
//!
//! **Refused, in words** ([`SiteError`]): fewer than three points, or every point on one line.
//!
//! Method: the triangulation is the spade crate's (MIT OR Apache-2.0, pinned in Cargo.toml), whose
//! orientation and circle tests are exact on its double coordinates; a site's grid points are whole
//! numbers within 2^40 in size, which a double holds exactly, so its triangles are the exact
//! Delaunay triangulation of the grid points. The points are handed to it sorted by x, then y. The
//! tie rule above is ours: it is a choice the library does not make, so it cannot be taken from
//! it. Its circle test is the robust crate's (Shewchuk's adaptive predicate, the one spade uses,
//! exact in sign on doubles), and its lifted comparison is worked in 128-bit whole numbers (see
//! `lifted` for the bound). It walks the triangles through their neighbours, as spade numbers
//! them, so it costs in step with the triangles it looks at.
//!
//! Cost: O(n log n) for n points: the library's bulk load, then the tie rule, the order (a heap of
//! the faces beside those listed) and the outline, each in step with the faces save the heap's
//! logarithm.

#![allow(
    clippy::many_single_char_names,
    clippy::similar_names,
    reason = "points and triangles' corners named as geometry names them: a, b, c, d, p, q, and \
              a flip's sides by their corners: n_ad, n_db, ad_fixed, db_fixed"
)]

use crate::breaks::Breaks;
use crate::error::SiteError;
use crate::points::{Points, SitePoint, place};
use construct_params::Length;
use construct_solver::Point;
use robust::{Coord, incircle};
use spade::handles::FixedUndirectedEdgeHandle;
use spade::{
    ConstrainedDelaunayTriangulation, DelaunayTriangulation, HasPosition, Point2, Triangulation,
};
use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BinaryHeap, VecDeque};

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
pub(crate) struct Vertex {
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

/// Whether `d` lies on the circle through `a`, `b`, `c`, exactly: Shewchuk's adaptive test gives
/// the determinant's exact sign, so it is zero only when the four are on one circle.
fn on_circle(a: [i64; 3], b: [i64; 3], c: [i64; 3], d: [i64; 3]) -> bool {
    let at = |p: [i64; 3]| Coord {
        x: exact(p[0]),
        y: exact(p[1]),
    };
    incircle(at(a), at(b), at(c), at(d)) == 0.0
}

/// Of the two diagonals of the convex four `a`, `d`, `b`, `c` (anticlockwise), how the lifted
/// `a`-`b` stands to the lifted `c`-`d` where the plan diagonals cross: `Less` when `a`-`b` is the
/// lower there.
fn lifted_order(a: [i64; 3], b: [i64; 3], c: [i64; 3], d: [i64; 3]) -> Ordering {
    lifted(a, b, c, d).unwrap_or(Ordering::Equal)
}

/// [`lifted_order`] in 128-bit whole numbers. Nothing overflows for a site's points: a coordinate
/// is within 2^40 in size, so a difference is within 2^41 and a cross product within 2^83; an
/// elevation is within 128e9 < 2^37 steps, so a difference of two is within 2^38; each height times
/// the denominator is then within 2^37 * 2^83 + 2^83 * 2^38 < 2^122, well inside 2^127. `None` only
/// past those bounds, which [`Points::new`] refuses.
fn lifted(a: [i64; 3], b: [i64; 3], c: [i64; 3], d: [i64; 3]) -> Option<Ordering> {
    let [ax, ay, az] = a.map(i128::from);
    let [bx, by, bz] = b.map(i128::from);
    let [cx, cy, cz] = c.map(i128::from);
    let [dx, dy, dz] = d.map(i128::from);
    let cross = |u: (i128, i128), v: (i128, i128)| -> Option<i128> {
        u.0.checked_mul(v.1)?.checked_sub(u.1.checked_mul(v.0)?)
    };
    let ab = (bx.checked_sub(ax)?, by.checked_sub(ay)?);
    let cd = (dx.checked_sub(cx)?, dy.checked_sub(cy)?);
    let ac = (cx.checked_sub(ax)?, cy.checked_sub(ay)?);
    // The crossing is a + t (b - a) = c + s (d - c), with t = tn / den and s = sn / den.
    let den = cross(ab, cd)?;
    let tn = cross(ac, cd)?;
    let sn = cross(ac, ab)?;
    // Both heights there, times den.
    let on_ab = az
        .checked_mul(den)?
        .checked_add(tn.checked_mul(bz.checked_sub(az)?)?)?;
    let on_cd = cz
        .checked_mul(den)?
        .checked_add(sn.checked_mul(dz.checked_sub(cz)?)?)?;
    let order = on_ab.cmp(&on_cd);
    Some(if den < 0 { order.reverse() } else { order })
}

/// The face spade numbers 0: the outside of the hull, which has no corners.
pub(crate) const OUTSIDE: usize = 0;

/// The triangulation as arrays by spade's face number: each face's corners, anticlockwise, as
/// indices into the points it was made from, the face across each of its sides, side `k` running
/// from corner `k` to the next, and whether that side is fixed (a kept edge, which the tie rule
/// never flips). The outside (face 0) keeps zeros and is never one of the faces.
pub(crate) struct Mesh {
    corners: Vec<[usize; 3]>,
    beside: Vec<[usize; 3]>,
    fixed: Vec<[bool; 3]>,
}

/// `three` turned to start at its entry `k`, keeping its order round.
pub(crate) fn turned<T: Copy>(three: [T; 3], k: usize) -> [T; 3] {
    let [p, q, r] = three;
    match k {
        0 => [p, q, r],
        1 => [q, r, p],
        _ => [r, p, q],
    }
}

impl Mesh {
    /// The faces and their neighbours, read from the library's triangulation; a side is fixed
    /// where `fixed` says its edge is.
    fn of<T>(triangulation: &T, fixed: impl Fn(FixedUndirectedEdgeHandle) -> bool) -> Self
    where
        T: Triangulation<Vertex = Vertex>,
    {
        let count = triangulation.num_all_faces();
        let mut corners = vec![[0; 3]; count];
        let mut beside = vec![[OUTSIDE; 3]; count];
        let mut kept = vec![[false; 3]; count];
        for face in triangulation.inner_faces() {
            // Edge k runs from corner k to corner k + 1, anticlockwise (spade's face.vertices()).
            let edges = face.adjacent_edges();
            let at = face.fix().index();
            if let Some(slot) = corners.get_mut(at) {
                *slot = edges.map(|e| e.from().data().index);
            }
            if let Some(slot) = beside.get_mut(at) {
                *slot = edges.map(|e| e.rev().face().fix().index());
            }
            if let Some(slot) = kept.get_mut(at) {
                *slot = edges.map(|e| fixed(e.as_undirected().fix()));
            }
        }
        Self {
            corners,
            beside,
            fixed: kept,
        }
    }

    /// Every face: its number, its corners and the faces across its sides.
    pub(crate) fn faces(&self) -> impl Iterator<Item = (usize, [usize; 3], [usize; 3])> + '_ {
        // The outside is number 0, first in both arrays.
        self.corners
            .iter()
            .zip(&self.beside)
            .enumerate()
            .skip(1)
            .map(|(f, (corners, beside))| (f, *corners, *beside))
    }

    /// The corners of face `f`.
    pub(crate) fn corners(&self, f: usize) -> [usize; 3] {
        self.corners.get(f).copied().unwrap_or([0; 3])
    }

    /// The faces across the sides of face `f`.
    pub(crate) fn beside(&self, f: usize) -> [usize; 3] {
        self.beside.get(f).copied().unwrap_or([OUTSIDE; 3])
    }

    /// Which sides of face `f` are fixed.
    pub(crate) fn fixed(&self, f: usize) -> [bool; 3] {
        self.fixed.get(f).copied().unwrap_or([false; 3])
    }

    /// How many face numbers there are, the outside's among them.
    pub(crate) fn count(&self) -> usize {
        self.corners.len()
    }

    /// Makes face `f` the triangle `corners` with `beside` across its sides, fixed as `fixed`.
    fn set(&mut self, f: usize, corners: [usize; 3], beside: [usize; 3], fixed: [bool; 3]) {
        if let Some(slot) = self.corners.get_mut(f) {
            *slot = corners;
        }
        if let Some(slot) = self.beside.get_mut(f) {
            *slot = beside;
        }
        if let Some(slot) = self.fixed.get_mut(f) {
            *slot = fixed;
        }
    }

    /// Points the side of face `f` that faced `from` at `to`. Two faces share at most one side.
    fn repoint(&mut self, f: usize, from: usize, to: usize) {
        if let Some(sides) = self.beside.get_mut(f) {
            for side in sides.iter_mut().filter(|side| **side == from) {
                *side = to;
            }
        }
    }
}

/// Settles every diagonal of four points on one circle by the module header's rule, flipping in
/// place. Each flip either lowers the ground over its four, or keeps it and gives the four's least
/// point to the diagonal, so it ends. A queued side is face and side number; a face a flip
/// rewrote may hold another edge there by the time it is looked at, which is looked at then as it
/// stands, and each flip queues the four sides round it, so no edge it changed goes unlooked at.
fn settle_ties(at: &[[i64; 3]], mesh: &mut Mesh) {
    let mut queue: VecDeque<(usize, usize)> = VecDeque::new();
    let mut queued = vec![[false; 3]; mesh.corners.len()];
    // Each inner edge that is not fixed once, from the lower numbered of its two faces (the
    // outside is 0, never above a face, so the hull's edges are left out).
    for (f, _, beside) in mesh.faces() {
        for ((k, g), fixed) in beside.into_iter().enumerate().zip(mesh.fixed(f)) {
            if f < g && !fixed {
                queue.push_back((f, k));
                if let Some(flag) = queued.get_mut(f).and_then(|sides| sides.get_mut(k)) {
                    *flag = true;
                }
            }
        }
    }
    let point = |v: usize| at.get(v).copied().unwrap_or([0, 0, 0]);
    while let Some((t, i)) = queue.pop_front() {
        if let Some(flag) = queued.get_mut(t).and_then(|sides| sides.get_mut(i)) {
            *flag = false;
        }
        // The edge a-b in face t = (a, b, c) and its twin u = (b, a, d). A side on the hull finds
        // no twin: the outside has no corners. A fixed side is never flipped.
        let [a, b, c] = turned(mesh.corners(t), i);
        let [u, n_bc, n_ca] = turned(mesh.beside(t), i);
        let [ab_fixed, bc_fixed, ca_fixed] = turned(mesh.fixed(t), i);
        if ab_fixed {
            continue;
        }
        let Some(j) = (0..3).find(|&j| {
            let [p, q, _] = turned(mesh.corners(u), j);
            [p, q] == [b, a]
        }) else {
            continue;
        };
        let [_, _, d] = turned(mesh.corners(u), j);
        let [_, n_ad, n_db] = turned(mesh.beside(u), j);
        let [_, ad_fixed, db_fixed] = turned(mesh.fixed(u), j);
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
        // a, d, b, c, and the diagonal c-d. The faces across a-d and b-c change sides.
        mesh.set(t, [a, d, c], [n_ad, u, n_ca], [ad_fixed, false, ca_fixed]);
        mesh.set(u, [d, b, c], [n_db, n_bc, t], [db_fixed, bc_fixed, false]);
        mesh.repoint(n_ad, u, t);
        mesh.repoint(n_bc, t, u);
        // The four outer edges, a-d, d-b, b-c and c-a, may now stand on a circle with a new
        // neighbour.
        for (f, k) in [(t, 0), (u, 0), (u, 1), (t, 2)] {
            if let Some(flag) = queued.get_mut(f).and_then(|sides| sides.get_mut(k))
                && !*flag
            {
                *flag = true;
                queue.push_back((f, k));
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

/// The faces in the module header's order, each from its least corner: from the least, each next
/// the least beside those listed.
fn in_order(mesh: &Mesh) -> Vec<[usize; 3]> {
    in_order_of(mesh, |_| true)
}

/// The faces `keep` keeps in the module header's order, each from its least corner: from the
/// least, each next the least kept face beside those listed; where the kept faces are more than one
/// piece, each piece in turn from the least face not listed yet.
pub(crate) fn in_order_of(mesh: &Mesh, keep: impl Fn(usize) -> bool) -> Vec<[usize; 3]> {
    let turned: Vec<[usize; 3]> = mesh.corners.iter().map(|t| from_least(*t)).collect();
    let mut listed: Vec<bool> = (0..turned.len()).map(|f| !keep(f)).collect();
    // The outside is never listed.
    if let Some(outside) = listed.get_mut(OUTSIDE) {
        *outside = true;
    }
    let mut waiting: BinaryHeap<Reverse<([usize; 3], usize)>> = BinaryHeap::new();
    let mut out = Vec::with_capacity(turned.len());
    while let Some(first) = mesh
        .faces()
        .filter(|(f, _, _)| listed.get(*f) == Some(&false))
        .filter_map(|(f, _, _)| turned.get(f).map(|least| (*least, f)))
        .min()
    {
        waiting.push(Reverse(first));
        out.extend(piece_of(mesh, &turned, &mut listed, &mut waiting));
    }
    out
}

/// The faces of the piece the faces `waiting` start, in order, each listed once.
fn piece_of(
    mesh: &Mesh,
    turned: &[[usize; 3]],
    listed: &mut [bool],
    waiting: &mut BinaryHeap<Reverse<([usize; 3], usize)>>,
) -> Vec<[usize; 3]> {
    let mut out = Vec::new();
    while let Some(Reverse((next, f))) = waiting.pop() {
        let Some(seen) = listed.get_mut(f) else {
            continue;
        };
        if *seen {
            continue;
        }
        *seen = true;
        out.push(next);
        for g in mesh.beside(f) {
            if let (Some(false), Some(least)) = (listed.get(g), turned.get(g)) {
                waiting.push(Reverse((*least, g)));
            }
        }
    }
    out
}

/// The outline: the hull's edges (those with the outside across), anticlockwise from the least
/// point. The hull is one ring, so it has as many points as edges.
fn outline_of(mesh: &Mesh) -> Vec<usize> {
    let mut next: BTreeMap<usize, usize> = BTreeMap::new();
    for (_, corners, beside) in mesh.faces() {
        for k in 0..3 {
            let [p, q, _] = turned(corners, k);
            let [across, _, _] = turned(beside, k);
            if across == OUTSIDE {
                next.insert(p, q);
            }
        }
    }
    let Some((&start, _)) = next.first_key_value() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(next.len());
    let mut at = start;
    for _ in 0..next.len() {
        out.push(at);
        at = next.get(&at).copied().unwrap_or(start);
    }
    out
}

/// The points handed to the library, each knowing its place in `at`.
fn vertices(at: &[[i64; 3]]) -> Vec<Vertex> {
    at.iter()
        .enumerate()
        .map(|(index, p)| Vertex {
            at: Point2::new(exact(p[0]), exact(p[1])),
            index,
        })
        .collect()
}

/// Whether every face of `mesh` runs anticlockwise through `at`, as spade gives them; held to it,
/// as the tie rule's flips assume it.
fn anticlockwise(at: &[[i64; 3]], mesh: &Mesh) -> Result<(), SiteError> {
    let point = |v: usize| at.get(v).copied().unwrap_or([0, 0, 0]);
    if mesh
        .faces()
        .any(|(_, [p, q, r], _)| orient(point(p), point(q), point(r)) <= 0)
    {
        return Err(SiteError::Triangulation(
            "a triangle that does not run anticlockwise".to_owned(),
        ));
    }
    Ok(())
}

/// The Delaunay triangulation of `at` (each at its own place), its ties settled by the module
/// header's rule; no face when they are fewer than three or all on one line.
///
/// # Errors
/// [`SiteError::Triangulation`] if the library refuses a coordinate, which it does not for points
/// within the grid's reach.
pub(crate) fn delaunay(at: &[[i64; 3]]) -> Result<Mesh, SiteError> {
    let triangulation = DelaunayTriangulation::<Vertex>::bulk_load(vertices(at))
        .map_err(|e| SiteError::Triangulation(format!("{e:?}")))?;
    let mut mesh = Mesh::of(&triangulation, |_| false);
    drop(triangulation);
    anticlockwise(at, &mesh)?;
    settle_ties(at, &mut mesh);
    Ok(mesh)
}

/// The constrained Delaunay triangulation of `at` (each at its own place) that keeps every edge of
/// `edges` (pairs of indices into `at`, none crossing another), its other ties settled by the
/// module header's rule.
///
/// # Errors
/// [`SiteError::Triangulation`] if the library refuses a coordinate, two points share a place or
/// two kept edges cross.
pub(crate) fn constrained(at: &[[i64; 3]], edges: Vec<[usize; 2]>) -> Result<Mesh, SiteError> {
    let mut crossed = false;
    let triangulation =
        ConstrainedDelaunayTriangulation::<Vertex>::try_bulk_load_cdt(vertices(at), edges, |_| {
            crossed = true;
        })
        .map_err(|e| SiteError::Triangulation(format!("{e:?}")))?;
    if crossed || triangulation.num_vertices() != at.len() {
        return Err(SiteError::Triangulation(
            "two kept edges cross, or two points share a place".to_owned(),
        ));
    }
    let mut mesh = Mesh::of(&triangulation, |edge| {
        triangulation.is_constraint_edge(edge)
    });
    drop(triangulation);
    anticlockwise(at, &mesh)?;
    settle_ties(at, &mut mesh);
    Ok(mesh)
}

impl Surface {
    /// The ground through `points`, as the module header says.
    ///
    /// # Errors
    /// [`SiteError::TooFew`] for fewer than three points, [`SiteError::OnOneLine`] when every point
    /// is on one line; [`SiteError::Triangulation`] if the library refuses a coordinate, which it
    /// does not for points that pass [`Points::new`].
    pub fn of(points: &Points) -> Result<Self, SiteError> {
        Self::of_breaks(points, &Breaks::default())
    }

    /// The ground through `points` keeping each segment of `breaks` as an edge of its triangles,
    /// each end one of the points, as the module header says; with none, [`Surface::of`]'s.
    ///
    /// # Errors
    /// [`Surface::of`]'s; [`SiteError::NoPoint`] for a segment's end that is not one of the points
    /// (by place and elevation); [`SiteError::Triangulation`] for two segments that cross.
    pub fn of_breaks(points: &Points, breaks: &Breaks) -> Result<Self, SiteError> {
        let count = points.points().len();
        if count < 3 {
            return Err(SiteError::TooFew { count });
        }
        let mut at: Vec<[i64; 3]> = points.points().iter().map(SitePoint::corner).collect();
        at.sort_unstable();
        let mesh = if breaks.is_empty() {
            delaunay(&at)?
        } else {
            let mut edges = Vec::with_capacity(breaks.len());
            for s in breaks.segments() {
                let mut ends = [0; 2];
                for (slot, end) in ends.iter_mut().zip(s) {
                    *slot = at.binary_search(end).map_err(|_| SiteError::NoPoint {
                        at: place(Point {
                            x: end[0],
                            y: end[1],
                        }),
                    })?;
                }
                edges.push(ends);
            }
            constrained(&at, edges)?
        };
        if mesh.faces().next().is_none() {
            return Err(SiteError::OnOneLine);
        }
        let point = |v: usize| at.get(v).copied().unwrap_or([0, 0, 0]);
        let faces = in_order(&mesh)
            .into_iter()
            .map(|t| Face {
                corners: t.map(point),
            })
            .collect();
        let outline = outline_of(&mesh).into_iter().map(point).collect();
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

/// The edge of the ground through `points` keeping the breaklines `breaks`, with no side longer
/// than `longest` kept (note CON-A17-F1-P4), for a preview before the site is made: each side of a
/// kept triangle with no kept triangle across it, from its start to its end in plan, the ground on
/// its left, in order. It is the edge the site's tiles have, as they are cut from the same
/// triangles.
///
/// # Errors
/// [`SiteError::Longest`] for a longest side out of its range; [`Surface::of_breaks`]' refusals.
pub fn kept_edge(
    points: &Points,
    breaks: &Breaks,
    longest: Length,
) -> Result<Vec<[[i64; 2]; 2]>, SiteError> {
    if longest.steps() < crate::LEAST_LONGEST.steps()
        || longest.steps() > crate::MOST_LONGEST.steps()
    {
        return Err(SiteError::Longest);
    }
    let ground = Surface::of_breaks(points, breaks)?;
    let mut sides: std::collections::BTreeSet<([i64; 2], [i64; 2])> =
        std::collections::BTreeSet::new();
    for face in ground.faces() {
        if !crate::tile::short_enough(face.corners, longest) {
            continue;
        }
        let [a, b, c] = face.corners.map(|[x, y, _]| [x, y]);
        sides.extend([(a, b), (b, c), (c, a)]);
    }
    Ok(sides
        .iter()
        .filter(|(p, q)| !sides.contains(&(*q, *p)))
        .map(|(p, q)| [*p, *q])
        .collect())
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]
mod tests {
    use super::*;

    /// Kept edges that cross are refused.
    #[test]
    fn crossing_kept_edges_are_refused() {
        let at = [[0, 0, 0], [0, 10, 0], [10, 0, 0], [10, 10, 0]];
        assert_eq!(
            constrained(&at, vec![[0, 3], [1, 2]]).map(|_| ()),
            Err(SiteError::Triangulation(
                "two kept edges cross, or two points share a place".to_owned()
            ))
        );
        assert!(constrained(&at, vec![[0, 3]]).is_ok());
    }

    /// A mesh read against its points turned over runs clockwise, and is refused.
    #[test]
    fn faces_running_clockwise_are_refused() {
        let at = [[0, 0, 0], [0, 10, 0], [10, 0, 0], [10, 10, 0]];
        let mesh = delaunay(&at).unwrap();
        assert_eq!(anticlockwise(&at, &mesh), Ok(()));
        let turned_over = at.map(|[x, y, z]| [-x, y, z]);
        assert_eq!(
            anticlockwise(&turned_over, &mesh),
            Err(SiteError::Triangulation(
                "a triangle that does not run anticlockwise".to_owned()
            ))
        );
    }
}
