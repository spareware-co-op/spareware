//! Group 3 of chapter 8.3, self-intersection, for primitive bodies: no face crosses itself, and no
//! two faces cross except along shared edges.
//!
//! What it does: [`check`] runs on a body groups 1 and 2 passed, so every face lies on a plane,
//! cylinder, cone, sphere or ring torus and every edge is a line, a circle or an ellipse on its
//! faces.
//!
//! - **A face's surface is embedded by its kind.** Planes, cylinders, spheres and ring tori never
//!   cross themselves; a cone crosses itself only at its apex, and group 2 has certified every
//!   vertex and circle of each face on the side of the apex where the radius is not negative.
//! - **A face's edges meet only at shared vertices.** Every pair of distinct edges of a face, from
//!   all its loops, is tested. Two segments (a line edge, from vertex to vertex) are tested
//!   exactly: segments through a shared vertex meet again only if they run along each other
//!   (their directions' cross product is 0 and their dot product positive); segments that share
//!   no vertex meet only if they are coplanar (`orient3d` is zero) and their projections meet in
//!   each of the three coordinate planes (some projection is one to one on their plane, and none
//!   misses a meeting point). A segment and a circle, and two circles, are separated by certified
//!   closed forms (`crate::curved`); a pair none of these separates, and every pair with an
//!   ellipse, is reported unchecked.
//! - **Two faces meet only along shared edges and at shared vertices.** Every pair of faces is
//!   tested, save on a body of at least 256 faces, every one an outline of grid corners: there the
//!   pairs whose stored boxes do not meet, which lie in their boxes and so are apart, are left out,
//!   found by `geom-bvh`'s box tree (a site's ground, job 14.16). Two faces exactly on integer
//!   planes, or on planes their grid corners fix, are tested exactly by `crate::planar`, whatever
//!   their shape. Two integer planes are compared exactly, in 320-bit integers, and other planes
//!   by certified intervals. Faces on parallel planes cannot
//!   meet when the planes are certainly farther apart than the two faces may stray from them:
//!   nothing for a face whose corners and edges lie on its plane exactly, and the body's bound
//!   for any other, since group 2 held it no nearer. Nearer planes say nothing of where their
//!   faces lie, and such a pair is unchecked. A plane perpendicular to a cylinder's or cone's
//!   axis, or a plane and a sphere, meet in one circle at most, so faces on them that share a
//!   full circle edge meet only along it. A cylinder and a plane exactly along its axis cannot
//!   meet when the plane is certainly farther from the axis than the radius and the two faces'
//!   stray. A flat face that is not an outline, one with a circle among its edges, is apart from
//!   a plain face that reaches its plane only at the vertices and edges the two share, when every
//!   vertex and edge of it lies on that plane exactly and the plane is given by integers
//!   (`crate::planar::rests_on_flat`); and from a plain face whose plane it reaches only along one
//!   edge or at one vertex the two share, its corners decided exactly and its circles certainly
//!   on one side (`crate::planar::keeps_off`): so a wall's face round a round opening and the
//!   sides that cross its plane. Faces on two spheres cannot meet when the spheres, widened by
//!   what the faces may stray, are certainly apart, one outside the other or inside its hollow (a
//!   hollow ball), compared squared and exact on exact data; spheres that touch or cross, one
//!   sphere twice and a gap within the stray are not apart. Any other pair is reported unchecked.
//! - **Edges with a vertex where three planes meet** are tested by `crate::planar` too.
//! - **A wall between two cells is two faces.** In a general body, two faces with the same edges,
//!   each run the opposite way, are the two sides of one wall, each in its own cell's shell
//!   (11.7), and do not cross. No other pair of coincident faces has that excuse, nor two faces
//!   with no edge at all, which share no edge to be a wall along.
//!
//! Guarantees:
//!
//! - **Exact on segments and polygons.** Their tests are integer predicates on the vertices
//!   (`geom_num::predicate::orient3d`, 2D orientations in `i128`, checked, and `crate::planar`'s
//!   signs of planes).
//! - **Certified elsewhere, and fails closed.** A pair no exact or certified test separates is a
//!   [`FaultKind::PairUnchecked`] fault, never a pass (8.3: "certified with bounds, not sampled").
//! - **A segment is its vertices.** A line edge is tested as the segment between its vertices,
//!   which group 2 has certified within the body's bound of the line's ends.
//! - **Each flat face read once.** Every list is walked again where it is needed. A flat face's
//!   outline is read once, and charged, before any pair is tested; what the reading finds settles
//!   most pairs (`crate::planar::look`). The outlines are kept, and reserved on the meter, only
//!   when a test needs them, read again then without a second charge, so a box or a prism keeps
//!   none and allocates nothing here.
//!
//! Method: chapter 8.3's group 3 (`projects/engines/geometry/architecture/08-topology.md`), on
//! J. R. Shewchuk's exact orientation predicates ("Adaptive precision floating-point arithmetic and
//! fast robust geometric predicates", Discrete & Computational Geometry 18 (1997),
//! <https://doi.org/10.1007/PL00009321>) and the segment tests built on them (J. O'Rourke,
//! *Computational Geometry in C*, 2nd ed., Cambridge University Press 1998,
//! <https://doi.org/10.1017/CBO9780511804120>). The pairs of a body of many plain faces come from
//! the kernel's one box tree, `geom-bvh` (chapter 19.9), whose pairs are exactly those whose boxes
//! meet, sorted, so the faults come in the order every pair gives.
//!
//! Cost: one meter unit per face, per pair of a face's edges and per pair of faces tested, and
//! `crate::planar`'s; quadratic in a face's edges, and in the faces except on a body of many plain
//! faces, where it is the tree's build and walk, about n log n, and a unit per pair of boxes that
//! meet. Recursion: none.

#![allow(
    clippy::many_single_char_names,
    reason = "the names are the predicates': p, q, r and s segment ends, v a shared vertex, a to d 2D points"
)]

use alloc::vec::Vec;

use geom_bvh::{Aabb, BoxTree, Entry};
use geom_curve::{Circle, ParamCurve};
use geom_num::plane::Plane;
use geom_num::predicate::orient3d;
use geom_num::{Coord, Exactness, P3, Sign};
use geom_op::run::reserve;
use geom_run::{Exec, Stopped};
use geom_topo::BodyKind;
use geom_topo::Sense;
use geom_topo::entity::{Edge, Face, Vertex};
use geom_topo::ix::Arena;
use geom_topo::mass::Corner;
use geom_topo::{Arenas, Body, Ix};

use crate::combinatorial::{edge_fins, face_fins, fin_edge, fin_face, rows};
use crate::curved::{self, Pair};
use crate::geometric::{Ends, Surface, corner, limit, surface};
use crate::planar::{self, Look, Outline, Read, Slot};
use crate::report::{Entity, Fault, FaultKind};
use crate::sink::Sink;

/// Group 3 on `body`, recorded `exactness`.
pub(crate) fn check(
    body: &Body,
    exactness: Exactness,
    sink: &mut Sink<'_, '_>,
) -> Result<(), Stopped> {
    let a = body.arenas();
    let exact = matches!(exactness, Exactness::Exact);
    let reach = limit(exactness);
    let faces = a.rows(Arena::Face);
    let mut few = [Read::Bare; FEW];
    let mut many: Vec<Read>;
    let reads: &mut [Read] = if let Some(on_stack) = few.get_mut(..to_usize(faces)) {
        on_stack
    } else {
        many = reserve(sink.meter(), u64::from(faces))?;
        many.resize(to_usize(faces), Read::Bare);
        &mut many
    };
    for (slot, f) in reads.iter_mut().zip(rows::<Face>(faces)) {
        *slot = planar::read(a, f, exact, sink)?;
    }
    let reads: &[Read] = reads;
    let read = |f: Ix<Face>| reads.get(f.to_usize()).copied().unwrap_or(Read::Bare);
    let mut kept: Option<Vec<Slot>> = None;
    for f in rows::<Face>(faces) {
        sink.charge()?;
        let mut implicit = None;
        if matches!(read(f), Read::Kept) {
            implicit = pieces(keep(&mut kept, a, (reads, exact), sink)?, f)
                .first()
                .filter(|o| o.implicit);
        }
        for (i, first) in edges(a, f).enumerate() {
            for second in edges(a, f).skip(i).skip(1) {
                sink.charge()?;
                let found = match implicit {
                    Some(o) => planar::edges_meet(o, first, second, sink)?,
                    None => edges_meet(a, first, second),
                };
                report(sink, found, Entity::Edge(first), Entity::Edge(second));
            }
        }
    }
    let cells = body.kind() == BodyKind::General;
    let mut pair = |f: Ix<Face>, g: Ix<Face>, sink: &mut Sink<'_, '_>| -> Result<(), Stopped> {
        sink.charge()?;
        if cells && back_to_back(a, f, g) {
            return Ok(());
        }
        let found = match (read(f), read(g)) {
            (Read::Bare, Read::Plain(q)) => bare_meets_plain(a, f, (g, &q), (exact, reach), sink)?,
            (Read::Plain(p), Read::Bare) => bare_meets_plain(a, g, (f, &p), (exact, reach), sink)?,
            (Read::Bare, _) | (_, Read::Bare) => other_faces_meet(a, f, g, exact, reach),
            (Read::Plain(p), Read::Plain(q)) => match planar::look(a, (f, &p), (g, &q), sink)? {
                Look::Found(found) => found,
                Look::Left(left) => {
                    let slots = keep(&mut kept, a, (reads, exact), sink)?;
                    planar::finish(left, pieces(slots, f), pieces(slots, g), sink)?
                }
            },
            _ => {
                let slots = keep(&mut kept, a, (reads, exact), sink)?;
                let (first, second) = (pieces(slots, f), pieces(slots, g));
                if first.is_empty() || second.is_empty() {
                    other_faces_meet(a, f, g, exact, reach)
                } else {
                    planar::slots_meet(a, first, second, sink)?
                }
            }
        };
        report(sink, found, Entity::Face(f), Entity::Face(g));
        Ok(())
    };
    walk(a, reads, faces, sink, &mut pair)
}

/// Tests each pair of `faces` faces with `pair`, in row order: every pair, or on a body of many
/// faces, all plain, the pairs whose stored boxes meet ([`near`]). The pairs left out are the ones
/// [`planar::look`] would find apart first, so nothing they would report is lost, and the faults
/// come in the same order.
fn walk(
    a: &Arenas,
    reads: &[Read],
    faces: u32,
    sink: &mut Sink<'_, '_>,
    pair: &mut impl FnMut(Ix<Face>, Ix<Face>, &mut Sink<'_, '_>) -> Result<(), Stopped>,
) -> Result<(), Stopped> {
    let Some(near) = near(a, reads, faces, sink)? else {
        for (i, f) in rows::<Face>(faces).enumerate() {
            for g in rows::<Face>(faces).skip(i).skip(1) {
                pair(f, g, sink)?;
            }
        }
        return Ok(());
    };
    for (f, g) in near {
        let row = |key: u64| u32::try_from(key).ok().and_then(Ix::new);
        if let (Some(f), Some(g)) = (row(f), row(g)) {
            pair(f, g, sink)?;
        }
    }
    Ok(())
}

/// The fewest faces a body has for [`near`] to find its pairs by box tree; a body of fewer walks
/// every pair. Below it, walking every pair costs about what building the tree and walking it
/// does: 256 faces make 32,640 pairs.
const TREE_FROM: usize = 256;

/// The logical size of a box tree entry: its key and its two corners.
const ENTRY_BYTES: u64 = 56;

/// The logical size of a pair the tree gives: two keys.
const PAIR_BYTES: u64 = 16;

/// The pairs of a body of at least [`TREE_FROM`] faces, every one plain ([`Read::Plain`]): their
/// stored boxes put in `geom-bvh`'s box tree, and the pairs whose boxes meet read from it, as
/// (smaller row, larger row), ascending. `None` for any other body, whose pairs are all walked.
///
/// Why the pairs left out are apart. Group 2 has held each face's vertices to its stored box, and
/// a plain face is the polygon of its grid corners, so it lies in its box: two whose boxes do not
/// meet do not meet, and [`planar::look`] answers so before anything else. A body with any face
/// that is not plain is walked whole: such a face's carrier is not held to its box. A site's ground
/// is one body of this kind: thousands of triangles, each meeting a few neighbours (job 14.16).
///
/// Why the tree. Its pairs are exactly the pairs whose boxes meet, sorted, whatever its shape
/// (`geom_bvh::query`), so the faults come in the order walking every pair gives. A tree that
/// cannot be built or walked (the meter stopped it, memory was refused, or, as cannot happen, it
/// refused its entries, whose keys are distinct rows and whose boxes are a body's) leaves every
/// pair to be walked, which needs no more memory, and whose first charge stops a stopped meter.
fn near(
    a: &Arenas,
    reads: &[Read],
    faces: u32,
    sink: &mut Sink<'_, '_>,
) -> Result<Option<Vec<(u64, u64)>>, Stopped> {
    let count = to_usize(faces);
    if count < TREE_FROM {
        return Ok(None);
    }
    let logical = u64::from(faces).saturating_mul(ENTRY_BYTES);
    sink.meter().reserve(logical)?;
    let mut entries: Vec<Entry<3>> = Vec::new();
    if entries.try_reserve_exact(count).is_err() {
        return Err(sink.out_of_memory());
    }
    for f in rows::<Face>(faces) {
        let plain = matches!(reads.get(f.to_usize()), Some(Read::Plain(_)));
        let Some(&bound) = a.faces.bound.get(f).filter(|_| plain) else {
            return Ok(None);
        };
        entries.push(Entry {
            key: u64::from(f.row()),
            bbox: Aabb::from(bound),
        });
    }
    let tree = BoxTree::build(&entries, &Exec::serial(), sink.meter());
    let Ok(pairs) = tree.and_then(|tree| tree.pairs(sink.meter())) else {
        return Ok(None);
    };
    let held = u64::try_from(pairs.len()).unwrap_or(u64::MAX);
    sink.meter().reserve(held.saturating_mul(PAIR_BYTES))?;
    Ok(Some(pairs))
}

/// How many faces' reads ([`Read`]) a check holds on the stack; a body of more reserves a list
/// for them. A box has six faces, and a prism on a polygon of n corners n + 2.
const FEW: usize = 16;

/// A count of rows as a length.
fn to_usize(rows: u32) -> usize {
    usize::try_from(rows).unwrap_or(usize::MAX)
}

/// The outlines of every face, kept the first time a test needs them: a body whose pairs its
/// faces' reads settle ([`planar::look`]) keeps none.
fn keep<'k>(
    kept: &'k mut Option<Vec<Slot>>,
    a: &Arenas,
    (reads, exact): (&[Read], bool),
    sink: &mut Sink<'_, '_>,
) -> Result<&'k [Slot], Stopped> {
    if kept.is_none() {
        *kept = Some(planar::outlines(a, reads, exact, sink)?);
    }
    Ok(kept.as_deref().unwrap_or(&[]))
}

/// The outlines face `f` is made of, in `slots`, one slot per face.
fn pieces(slots: &[Slot], f: Ix<Face>) -> &[Outline] {
    slots
        .get(f.to_usize())
        .map_or(&[], |slot| slot.0.as_slice())
}

/// The edges of `f`, each with the way its fin runs, sorted.
fn runs(a: &Arenas, f: Ix<Face>) -> Vec<(u32, bool)> {
    let mut out = Vec::new();
    // By the walk every other check of a face's fins takes: a ring walked by hand here ran for
    // ever, filling this list, under one changed comparison.
    for fin in face_fins(a, f).filter_map(|n| a.fins.get(n)) {
        out.push((fin.edge.row(), fin.sense == Sense::Forward));
    }
    out.sort_unstable();
    out
}

/// Whether `f` and `g` are the two sides of one wall: the same edges, each run the opposite way,
/// and at least one of them. Two faces with no edge (two whole spheres) have no edge to be one
/// wall along, so they are tested as any other pair: two such balls in a general body were once
/// passed as one wall, crossing or not.
fn back_to_back(a: &Arenas, f: Ix<Face>, g: Ix<Face>) -> bool {
    let own = runs(a, f);
    let turned: Vec<(u32, bool)> = runs(a, g).into_iter().map(|(e, way)| (e, !way)).collect();
    !own.is_empty() && own == turned
}

/// How face `bare`, which is not an outline, meets plain face `plain` (given with the plane its
/// outline is on), for a body recorded `exact` with the bound `reach`: apart if `bare` lies on an
/// integer plane exactly and `plain` reaches that plane only where the two share a vertex or an
/// edge (`crate::planar::rests_on_flat`), or if `bare` is flat and reaches `plain`'s plane only
/// along one edge or at one vertex the two share (`crate::planar::keeps_off`); so a flat face
/// holding a circle against a side that crosses its plane, as a wall's face round a round
/// opening. Otherwise as their carriers say.
fn bare_meets_plain(
    a: &Arenas,
    bare: Ix<Face>,
    plain: (Ix<Face>, &Plane),
    (exact, reach): (bool, f64),
    sink: &mut Sink<'_, '_>,
) -> Result<Meet, Stopped> {
    let (face, _) = plain;
    Ok(
        if planar::rests_on_flat(a, face, bare, exact, sink)?
            || planar::keeps_off(a, bare, plain, exact, sink)?
        {
            Meet::Apart
        } else {
            other_faces_meet(a, bare, face, exact, reach)
        },
    )
}

/// How two faces meet that are not both outlines, as far as their carriers say of two faces that
/// may stray from them. A face whose vertices and edges lie on its surface exactly cannot; any
/// other may by `reach`, the body's bound, which is all group 2 held it to. The distance between
/// two written planes must clear what both faces may stray before it keeps them apart: a face
/// bent within its bound, written under a plane a step above a face it ran through, was once
/// passed as apart from it (issue #783). In a body recorded Exact the bound is nothing, so
/// neither face can stray, whatever the answer.
///
/// The carriers are first asked for the most the two faces may stray, twice `reach`. Only two
/// parallel planes, a cylinder and a plane along its axis, and two spheres read it, and carriers
/// that clear the most clear what the faces do stray, which is no more; every other answer but
/// unknown does not depend on it. So the faces are asked whether they hold to their surfaces, a
/// certified test of each of their edges, only where the most leaves the pair unknown, and the
/// answer is the one their own stray gives.
fn other_faces_meet(a: &Arenas, f: Ix<Face>, g: Ix<Face>, exact: bool, reach: f64) -> Meet {
    let stray = |on: &Surface, face| {
        if on.holds_face(a, face) { 0.0 } else { reach }
    };
    let lie = surface(a, f, exact)
        .zip(surface(a, g, exact))
        .map(|(p, q)| match p.lies_with(&q, reach + reach) {
            Pair::Unknown => p.lies_with(&q, stray(&p, f) + stray(&q, g)),
            settled => settled,
        });
    match lie {
        Some(Pair::Apart) => Meet::Apart,
        Some(Pair::Circle) if shares_full_circle(a, f, g) => Meet::Apart,
        _ => Meet::Unknown,
    }
}

/// What a test of two edges or two faces found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Meet {
    /// They meet only where they share an edge or a vertex.
    Apart,
    /// They meet elsewhere.
    Cross,
    /// No test here separates them.
    Unknown,
}

impl Meet {
    /// What two tests together found: a crossing over anything, an unknown over apart.
    pub(crate) const fn or(self, other: Meet) -> Meet {
        match (self, other) {
            (Meet::Cross, _) | (_, Meet::Cross) => Meet::Cross,
            (Meet::Unknown, _) | (_, Meet::Unknown) => Meet::Unknown,
            (Meet::Apart, Meet::Apart) => Meet::Apart,
        }
    }
}

/// Reports what a test of `at` and `with` found: nothing if they are apart.
fn report(sink: &mut Sink<'_, '_>, found: Meet, at: Entity, with: Entity) {
    let kind = match (found, at) {
        (Meet::Apart, _) => return,
        (Meet::Cross, Entity::Edge(_)) => FaultKind::EdgesCross,
        (Meet::Cross, _) => FaultKind::FacesCross,
        (Meet::Unknown, _) => FaultKind::PairUnchecked,
    };
    sink.push(Fault::at(kind, at).with(with));
}

/// The distinct edges of face `f`, in the order its loops first use them.
fn edges(a: &Arenas, f: Ix<Face>) -> impl Iterator<Item = Ix<Edge>> + '_ {
    face_fins(a, f)
        .enumerate()
        .filter(move |&(i, n)| {
            !face_fins(a, f)
                .take(i)
                .any(|m| fin_edge(a, m) == fin_edge(a, n))
        })
        .filter_map(move |(_, n)| fin_edge(a, n))
}

/// A vertex and its point.
#[derive(Clone, Copy)]
struct End {
    vertex: Ix<Vertex>,
    at: P3,
}

/// An edge as group 3 tests it.
enum Shape<'c> {
    /// A line edge: the segment between its two vertices, at distinct points.
    Segment(End, End),
    /// A circle edge, and its vertex if it has one.
    Circle(&'c Circle<3>, Option<Ix<Vertex>>),
}

/// Edge `e` as a shape: `None` for a line edge without two grid vertices at distinct points, and
/// for an ellipse.
fn shape(a: &Arenas, e: Ix<Edge>) -> Option<Shape<'_>> {
    let start = a.edges.start.get(e).copied().flatten();
    let end = a.edges.end.get(e).copied().flatten();
    let end_at = |v: Ix<Vertex>| match corner(a, v)? {
        Corner::Grid(at) => Some(End { vertex: v, at }),
        _ => None,
    };
    match Ends::of(a.edges.curve.get(e).and_then(|c| a.curves.get(*c)))? {
        Ends::Line(_) => {
            let (s, t) = start.zip(end)?;
            let (s, t) = (end_at(s)?, end_at(t)?);
            (s.at != t.at).then_some(Shape::Segment(s, t))
        }
        Ends::Circle(circle) => Some(Shape::Circle(circle, start)),
        // No test of group 3 separates an ellipse from another edge yet: its pairs are unchecked.
        Ends::Ellipse(_) => None,
    }
}

/// How two distinct edges of one face meet.
fn edges_meet(a: &Arenas, first: Ix<Edge>, second: Ix<Edge>) -> Meet {
    match (shape(a, first), shape(a, second)) {
        (Some(Shape::Segment(p, q)), Some(Shape::Segment(r, s))) => segments_meet([p, q], [r, s]),
        (Some(Shape::Segment(p, q)), Some(Shape::Circle(c, v)))
        | (Some(Shape::Circle(c, v)), Some(Shape::Segment(p, q))) => {
            // The shared end, if any, first.
            let (from, to) = if Some(q.vertex) == v { (q, p) } else { (p, q) };
            apart(curved::segment_apart(
                from.at,
                to.at,
                Some(from.vertex) == v,
                c,
            ))
        }
        (Some(Shape::Circle(c, v)), Some(Shape::Circle(d, w))) => {
            apart(curved::circles_apart(c, d, v.is_some() && v == w))
        }
        _ => Meet::Unknown,
    }
}

/// `Apart` if a certified test separated a pair, `Unknown` if not.
fn apart(separated: bool) -> Meet {
    if separated {
        Meet::Apart
    } else {
        Meet::Unknown
    }
}

/// How two segments of one face meet, exactly.
fn segments_meet(first: [End; 2], second: [End; 2]) -> Meet {
    let [p, q] = first;
    let [r, s] = second;
    let shared = [(p, q, r, s), (p, q, s, r), (q, p, r, s), (q, p, s, r)]
        .into_iter()
        .find(|(v, _, w, _)| v.vertex == w.vertex);
    // Two edges between the same two vertices have their other ends at one point too, so they
    // run along each other: `fold_back` says so.
    match shared {
        Some((v, x, _, y)) => fold_back(v.at, x.at, y.at),
        None => cross_3d([p.at, q.at], [r.at, s.at]),
    }
}

/// Whether segments from `v` to `x` and from `v` to `y` run along each other: `Cross` if their
/// directions are parallel and point the same way. (Both are segments of positive length, so
/// parallel directions have a dot product that is not zero.)
fn fold_back(v: P3, x: P3, y: P3) -> Meet {
    let found = || {
        let (u, w) = (diff(x, v)?, diff(y, v)?);
        let turn = cross(u, w)?;
        let along = dot(u, w)?;
        Some(turn == [0; 3] && along.is_positive())
    };
    found().map_or(Meet::Unknown, cross_if)
}

/// `Cross` if a pair meets, `Apart` if not.
fn cross_if(meets: bool) -> Meet {
    if meets { Meet::Cross } else { Meet::Apart }
}

/// How two segments that share no vertex meet: not at all unless coplanar, and then exactly when
/// their projections meet in all three coordinate planes (module documentation).
fn cross_3d(first: [P3; 2], second: [P3; 2]) -> Meet {
    let [p, q] = first;
    let [r, s] = second;
    let coplanar = |side: Sign| {
        [0, 1, 2]
            .into_iter()
            .try_fold(side == Sign::Zero, |all, k| {
                Some(all && meet_2d(drop(p, k), drop(q, k), drop(r, k), drop(s, k))?)
            })
    };
    orient3d(p, q, r, s)
        .ok()
        .and_then(coplanar)
        .map_or(Meet::Unknown, cross_if)
}

/// Whether 2D segments a–b and c–d meet (touching counts); `None` if a step overflows.
fn meet_2d(a: [i128; 2], b: [i128; 2], c: [i128; 2], d: [i128; 2]) -> Option<bool> {
    let sides = [
        orient(c, d, a)?,
        orient(c, d, b)?,
        orient(a, b, c)?,
        orient(a, b, d)?,
    ];
    let [ca, cb, ac, ad] = sides;
    // Each pair's ends strictly on opposite sides of the other's line.
    let proper = opposite(ca, cb) && opposite(ac, ad);
    // An end on the other's line, within its box.
    let touching = [(c, d, a, ca), (c, d, b, cb), (a, b, c, ac), (a, b, d, ad)]
        .into_iter()
        .try_fold(false, |any, (x, y, z, side)| {
            Some(any || side == 0 && within(x, y, z)?)
        })?;
    Some(proper || touching)
}

/// Whether `x` and `y` are certainly of opposite signs, neither zero.
fn opposite(x: i128, y: i128) -> bool {
    x.signum().checked_mul(y.signum()) == Some(-1)
}

/// Whether `z`, on the line through `x` and `y`, lies between them: in their box.
fn within(x: [i128; 2], y: [i128; 2], z: [i128; 2]) -> Option<bool> {
    let [x0, x1] = x;
    let [y0, y1] = y;
    let [z0, z1] = z;
    let first = z0.checked_sub(x0)?.checked_mul(z0.checked_sub(y0)?)?;
    let second = z1.checked_sub(x1)?.checked_mul(z1.checked_sub(y1)?)?;
    Some(first.max(second) <= 0)
}

/// The orientation of `a`, `b`, `c`: (b − a) × (c − a), exactly; `None` if a step overflows.
fn orient(a: [i128; 2], b: [i128; 2], c: [i128; 2]) -> Option<i128> {
    let [a0, a1] = a;
    let [b0, b1] = b;
    let [c0, c1] = c;
    b0.checked_sub(a0)?
        .checked_mul(c1.checked_sub(a1)?)?
        .checked_sub(b1.checked_sub(a1)?.checked_mul(c0.checked_sub(a0)?)?)
}

/// `p` with coordinate `k` dropped.
fn drop(p: P3, k: usize) -> [i128; 2] {
    let [x, y, z] = [p.x, p.y, p.z].map(|c| i128::from(c.get()));
    match k {
        0 => [y, z],
        1 => [x, z],
        _ => [x, y],
    }
}

/// `p − q`, exactly.
pub(crate) fn diff(p: P3, q: P3) -> Option<[i128; 3]> {
    let d = |a: Coord, b: Coord| i128::from(a.get()).checked_sub(i128::from(b.get()));
    Some([d(p.x, q.x)?, d(p.y, q.y)?, d(p.z, q.z)?])
}

/// `u × w`, exactly.
pub(crate) fn cross(u: [i128; 3], w: [i128; 3]) -> Option<[i128; 3]> {
    let [u0, u1, u2] = u;
    let [w0, w1, w2] = w;
    let term =
        |a: i128, b: i128, c: i128, d: i128| a.checked_mul(b)?.checked_sub(c.checked_mul(d)?);
    Some([
        term(u1, w2, u2, w1)?,
        term(u2, w0, u0, w2)?,
        term(u0, w1, u1, w0)?,
    ])
}

/// `u · w`, exactly.
pub(crate) fn dot(u: [i128; 3], w: [i128; 3]) -> Option<i128> {
    let [u0, u1, u2] = u;
    let [w0, w1, w2] = w;
    u0.checked_mul(w0)?
        .checked_add(u1.checked_mul(w1)?)?
        .checked_add(u2.checked_mul(w2)?)
}

/// Whether faces `f` and `g` share an edge that is a full circle: its domain exactly two
/// half-turns, decided by an error-free sum. A domain whose difference only rounds to 2 is an arc
/// short of a turn.
fn shares_full_circle(a: &Arenas, f: Ix<Face>, g: Ix<Face>) -> bool {
    edges(a, f).any(|e| {
        let full = matches!(
            shape(a, e),
            Some(Shape::Circle(circle, _)) if {
                let (lo, hi) = circle.domain();
                geom_num::eft::two_sum(hi, -lo) == (2.0, 0.0)
            }
        );
        full && edge_fins(a, e).any(|n| fin_face(a, n) == Some(g))
    })
}
