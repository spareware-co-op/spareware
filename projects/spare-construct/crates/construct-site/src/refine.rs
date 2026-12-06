//! Sub-divisions cut into a site's ground (job 14.16, piece A135): paths, lawns and beds drawn as
//! outlines on the ground, each of its own material, the ground's triangles cut along them so that
//! every face is the site's own or one sub-division's.
//!
//! **What it gives** ([`refine`]): each of the ground's faces cut along the outlines that cross
//! it, every new corner a grid point at a whole grid step of elevation on the ground, and each face
//! after the cut ([`Part`]) the site's own or that of the sub-division whose outline holds it.
//!
//! **How.** The ground's edges and the outlines' edges are snap rounded together
//! ([`crate::snap`]): every crossing becomes a grid point that both pass through, and every edge
//! passing near a corner or a crossing bends through it, so nothing crosses and every corner is on
//! the grid. Each ground face becomes the region its three bent edges bound, holding the pieces of
//! outline inside it; that region is triangulated again, its bent edges and those pieces kept as
//! edges, by the constrained Delaunay triangulation and [`crate::surface`]'s tie rule. A face that
//! no outline comes near is kept as it is.
//!
//! **The same faces in every tile.** A bent edge depends only on the edge and the corners and
//! crossings near it; a region's triangles depend only on its own bent edges and the pieces inside
//! it (its sides are all kept edges, so nothing outside it is seen from inside), and the tie rule
//! on neither order nor place. So two tiles that each hold a face, with every face within two grid
//! steps of it and the whole of every outline, cut it the same way, and the tile cut along the
//! cell's edges ([`mod@crate::tile`]) then meets on both sides.
//!
//! **Elevations.** A new corner takes the ground's elevation at its place, rounded once to the
//! nearest step (a half to the even one): that of the least face (by its corners) whose triangle
//! holds the place, all of which agree there before rounding. Snap rounding moves no corner of the
//! ground and bends an edge by at most half a step, so the ground keeps its shape to a step. An
//! edge along the site's own edge can bend up to half a step outside every face; a corner there
//! takes the elevation of the least face with an edge bent through it, on that face's plane.
//!
//! **Which sub-division.** A face after the cut is inside an outline when a ray from its middle
//! crosses the bent outline an odd number of times (each ring of an outline counted, so a ring
//! inside another is a hole); sub-divisions do not overlap, so at most one holds it.
//!
//! **Refused** ([`SiteError`]): a place beyond the grid's reach; two sub-divisions holding one
//! face, or faces that are not one ground's, which the records of a site never give.
//!
//! Depends on this crate's snap rounding, triangulation and exact fractions. Nothing here is
//! interim.

#![allow(
    clippy::many_single_char_names,
    clippy::similar_names,
    reason = "corners and sides named as geometry names them: a, b, c, p, q, u, v, and each \
              corner's weight by its corner: wb, wc"
)]

use crate::error::SiteError;
use crate::exact::Ratio;
use crate::hull::{orient, plan};
use crate::snap::{Buckets, Seg, snap_round};
use crate::surface::{self, Face};
use std::collections::{BTreeMap, BTreeSet};

/// A sub-division's outline in plan: its rings, each a run of grid points, the last joined back to
/// the first.
pub type Rings = Vec<Vec<[i64; 2]>>;

/// One face of the ground after the cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// Its corners, anticlockwise seen from above, the least (by x, then y) first.
    pub face: Face,
    /// The sub-division holding it, by its place in the list [`refine`] was given; none for the
    /// site's own ground.
    pub region: Option<usize>,
}

/// The segment from `p` to `q` with its lesser end first.
fn sorted(p: [i64; 2], q: [i64; 2]) -> Seg {
    if p <= q { [p, q] } else { [q, p] }
}

/// The box round `face` in plan, as the segment between its least and greatest corners.
fn box_of(face: &Face) -> Seg {
    let [a, b, c] = face.corners.map(plan);
    [
        [a[0].min(b[0]).min(c[0]), a[1].min(b[1]).min(c[1])],
        [a[0].max(b[0]).max(c[0]), a[1].max(b[1]).max(c[1])],
    ]
}

/// The sides of `face`, anticlockwise.
fn sides(face: &Face) -> [([i64; 2], [i64; 2]); 3] {
    let [a, b, c] = face.corners.map(plan);
    [(a, b), (b, c), (c, a)]
}

/// The sides of each ring of `rings`, each ring closed.
fn ring_sides(rings: &Rings) -> impl Iterator<Item = ([i64; 2], [i64; 2])> + '_ {
    rings.iter().flat_map(|ring| {
        ring.iter()
            .zip(ring.iter().skip(1).chain(ring.first()))
            .map(|(p, q)| (*p, *q))
            .filter(|(p, q)| p != q)
    })
}

/// `p` times `k`, `None` past 64 bits.
fn scaled(p: [i64; 2], k: i64) -> Option<[i64; 2]> {
    Some([p[0].checked_mul(k)?, p[1].checked_mul(k)?])
}

/// Whether the ray from `at` (a place times `k`) towards growing `x` crosses the piece `s`: one
/// end above the ray's line and the other at or below it, and the piece to the ray's side.
fn crosses(s: Seg, at: [i64; 2], k: i64) -> Option<bool> {
    let (u, v) = (scaled(s[0], k)?, scaled(s[1], k)?);
    if (u[1] > at[1]) == (v[1] > at[1]) {
        return Some(false);
    }
    let (low, high) = if u[1] < v[1] { (u, v) } else { (v, u) };
    Some(orient(low, high, at) > 0)
}

/// Whether `at` (a place times `k`) is inside the closed run `ring`, by how many of its sides a ray
/// crosses; never asked for a place on it.
fn inside_ring(ring: &[[i64; 2]], at: [i64; 2], k: i64) -> Option<bool> {
    let mut odd = false;
    for (p, q) in ring.iter().zip(ring.iter().skip(1).chain(ring.first())) {
        if crosses([*p, *q], at, k)? {
            odd = !odd;
        }
    }
    Some(odd)
}

/// The pieces of the bent outlines by the rows of the grid's squares they span, each with its
/// sub-division, for the rays.
struct Rows {
    buckets: Buckets,
    rows: BTreeMap<i64, Vec<(Seg, usize)>>,
}

impl Rows {
    /// The row of squares holding the line at `y`.
    fn row(&self, y: i64) -> i64 {
        let [_, row] = self.buckets.square([0, y]);
        row
    }

    fn add(&mut self, s: Seg, region: usize) {
        let (a, b) = (
            self.row(s[0][1].min(s[1][1])),
            self.row(s[0][1].max(s[1][1])),
        );
        for r in a..=b {
            self.rows.entry(r).or_default().push((s, region));
        }
    }

    /// The sub-division holding `at` (a place times `k`): the one whose pieces a ray from it
    /// crosses an odd number of times.
    fn region(&self, at: [i64; 2], k: i64) -> Result<Option<usize>, SiteError> {
        let reach = || SiteError::Malformed("a place is beyond the grid's reach".to_owned());
        // The row of a place's line is that of the whole number at or below it.
        let row = self.row(at[1].div_euclid(k.max(1)));
        let mut odd: BTreeMap<usize, bool> = BTreeMap::new();
        for (s, region) in self.rows.get(&row).into_iter().flatten() {
            if crosses(*s, at, k).ok_or_else(reach)? {
                let flag = odd.entry(*region).or_insert(false);
                *flag = !*flag;
            }
        }
        let mut holding = odd.into_iter().filter(|(_, odd)| *odd).map(|(r, _)| r);
        let first = holding.next();
        if holding.next().is_some() {
            return Err(SiteError::Triangulation(
                "two sub-divisions hold one face".to_owned(),
            ));
        }
        Ok(first)
    }
}

/// What the cut works from: the ground's faces by the grid's squares, each corner's elevation,
/// and the faces with an edge bent through each place.
struct Ground<'a> {
    faces: &'a [Face],
    buckets: &'a Buckets,
    by_square: BTreeMap<[i64; 2], Vec<usize>>,
    corners: BTreeMap<[i64; 2], i64>,
    bent: BTreeMap<[i64; 2], BTreeSet<usize>>,
}

impl Ground<'_> {
    /// The elevation at `at` on the plane of `face`, rounded to the nearest step.
    fn on_plane(face: &Face, at: [i64; 2]) -> Option<i64> {
        let [a, b, c] = face.corners;
        let (pa, pb, pc) = (plan(a), plan(b), plan(c));
        let whole = orient(pa, pb, pc);
        let wb = orient(pa, at, pc);
        let wc = orient(pa, pb, at);
        let rise = |p: [i64; 3]| i128::from(p[2]).checked_sub(i128::from(a[2]));
        let n = i128::from(a[2])
            .checked_mul(whole)?
            .checked_add(rise(b)?.checked_mul(wb)?)?
            .checked_add(rise(c)?.checked_mul(wc)?)?;
        Ratio::new(n, whole)?.nearest()
    }

    /// Whether the triangle of `face` holds `at`, its sides included.
    fn holds(face: &Face, at: [i64; 2]) -> bool {
        sides(face).iter().all(|(p, q)| orient(*p, *q, at) >= 0)
    }

    /// The ground's elevation at the corner `at`, as the module header says.
    fn elevation(&self, at: [i64; 2]) -> Result<i64, SiteError> {
        if let Some(z) = self.corners.get(&at) {
            return Ok(*z);
        }
        let least = |list: &mut dyn Iterator<Item = usize>| {
            list.filter_map(|f| self.faces.get(f))
                .min_by_key(|face| face.corners)
                .copied()
        };
        let mut holding = self
            .by_square
            .get(&self.buckets.square(at))
            .into_iter()
            .flatten()
            .copied()
            .filter(|f| self.faces.get(*f).is_some_and(|face| Self::holds(face, at)));
        let face = match least(&mut holding) {
            Some(face) => face,
            None => {
                least(&mut self.bent.get(&at).into_iter().flatten().copied()).ok_or_else(|| {
                    SiteError::Triangulation("a corner of the cut stands off the ground".to_owned())
                })?
            }
        };
        Self::on_plane(&face, at).ok_or_else(|| {
            SiteError::Malformed("an elevation is beyond the grid's reach".to_owned())
        })
    }
}

/// The ground's `faces` cut along the outlines of `regions`, as the module header says, with the
/// faces `around` them (every face within two grid steps of them) bending their edges where they
/// must but not given: each face of `faces` in turn, its parts in the triangulation's order.
///
/// # Errors
/// As [`refine_with`]'s.
pub fn refine(faces: &[Face], around: &[Face], regions: &[Rings]) -> Result<Vec<Part>, SiteError> {
    refine_with(faces, around, regions).map(|refined| refined.parts)
}

/// The cut of the ground as a tile needs it ([`refine_with`]): the parts, every piece of the bent
/// outlines, each ground edge as it is bent, and which sub-division holds a place.
pub struct Refined {
    /// The faces after the cut, as [`refine`] gives them.
    pub parts: Vec<Part>,
    /// For each part, the face it is cut from, by its place in the faces given.
    pub from: Vec<usize>,
    /// Every piece of the bent outlines, its lesser end first.
    pub pieces: BTreeSet<Seg>,
    /// Each edge of the faces given and those round them, its lesser end first, as it is bent:
    /// its chain from that end.
    pub bent: BTreeMap<Seg, Vec<[i64; 2]>>,
    rows: Rows,
}

impl Refined {
    /// The sub-division holding the place `at` divided by `k` (a face's middle as its corners
    /// summed, `k` 3), on no piece of the bent outlines.
    ///
    /// # Errors
    /// [`SiteError::Malformed`] for a place beyond the grid's reach; [`SiteError::Triangulation`]
    /// for two sub-divisions holding it.
    pub fn region(&self, at: [i64; 2], k: i64) -> Result<Option<usize>, SiteError> {
        self.rows.region(at, k)
    }
}

/// [`refine`], with what a tile needs besides the parts ([`Refined`]).
///
/// # Errors
/// [`SiteError::Malformed`] for a place beyond the grid's reach; [`SiteError::Triangulation`] for
/// two sub-divisions holding one face, or faces that are not one ground's.
pub fn refine_with(
    faces: &[Face],
    around: &[Face],
    regions: &[Rings],
) -> Result<Refined, SiteError> {
    let reach = || SiteError::Malformed("a place is beyond the grid's reach".to_owned());
    let ground: Vec<Face> = faces.iter().chain(around).copied().collect();
    let mut segments: BTreeSet<Seg> = ground
        .iter()
        .flat_map(sides)
        .map(|(p, q)| sorted(p, q))
        .collect();
    segments.extend(
        regions
            .iter()
            .flat_map(ring_sides)
            .map(|(p, q)| sorted(p, q)),
    );
    let list: Vec<Seg> = segments.into_iter().collect();
    let chains = snap_round(&list).ok_or_else(reach)?;
    let chain_of: BTreeMap<Seg, &Vec<[i64; 2]>> = list.iter().copied().zip(&chains).collect();
    let run = |p: [i64; 2], q: [i64; 2]| -> Vec<[i64; 2]> {
        let chain = chain_of
            .get(&sorted(p, q))
            .map_or_else(|| vec![p, q], |c| (*c).clone());
        if p <= q {
            chain
        } else {
            chain.into_iter().rev().collect()
        }
    };
    let buckets = Buckets::for_segments(&list);
    let mut by_square: BTreeMap<[i64; 2], Vec<usize>> = BTreeMap::new();
    let mut corners: BTreeMap<[i64; 2], i64> = BTreeMap::new();
    let mut bent: BTreeMap<[i64; 2], BTreeSet<usize>> = BTreeMap::new();
    for (f, face) in ground.iter().enumerate() {
        for sq in buckets.squares(box_of(face), 0) {
            by_square.entry(sq).or_default().push(f);
        }
        for p in face.corners {
            corners.insert(plan(p), p[2]);
        }
        for (p, q) in sides(face) {
            for v in run(p, q) {
                bent.entry(v).or_default().insert(f);
            }
        }
    }
    let ground_at = Ground {
        faces: &ground,
        buckets: &buckets,
        by_square,
        corners,
        bent,
    };
    // The bent outlines: by the grid's squares for the pieces inside each face, by rows for rays.
    let mut outline_by_square: BTreeMap<[i64; 2], BTreeSet<Seg>> = BTreeMap::new();
    let mut rows = Rows {
        buckets: Buckets::for_segments(&list),
        rows: BTreeMap::new(),
    };
    let mut pieces: BTreeSet<Seg> = BTreeSet::new();
    for (region, rings) in regions.iter().enumerate() {
        for (p, q) in ring_sides(rings) {
            let chain = run(p, q);
            for pair in chain.windows(2) {
                if let [u, v] = *pair {
                    let piece = sorted(u, v);
                    rows.add(piece, region);
                    pieces.insert(piece);
                    for sq in buckets.squares(piece, 0) {
                        outline_by_square.entry(sq).or_default().insert(piece);
                    }
                }
            }
        }
    }
    let mut out = Vec::with_capacity(faces.len());
    let mut from = Vec::with_capacity(faces.len());
    for (f, face) in faces.iter().enumerate() {
        let parts = cut_face(face, &run, &ground_at, &buckets, &outline_by_square, &rows)?;
        from.extend(std::iter::repeat_n(f, parts.len()));
        out.extend(parts);
    }
    let bent = ground
        .iter()
        .flat_map(sides)
        .map(|(p, q)| {
            let s = sorted(p, q);
            (s, run(s[0], s[1]))
        })
        .collect();
    Ok(Refined {
        parts: out,
        from,
        pieces,
        bent,
        rows,
    })
}

/// The parts of `face`: as it is when no outline comes near it, otherwise its bent region
/// triangulated again with the pieces of outline inside it.
fn cut_face(
    face: &Face,
    run: &dyn Fn([i64; 2], [i64; 2]) -> Vec<[i64; 2]>,
    ground: &Ground<'_>,
    buckets: &Buckets,
    outline_by_square: &BTreeMap<[i64; 2], BTreeSet<Seg>>,
    rows: &Rows,
) -> Result<Vec<Part>, SiteError> {
    let reach = || SiteError::Malformed("a place is beyond the grid's reach".to_owned());
    let mut ring: Vec<[i64; 2]> = Vec::new();
    for (p, q) in sides(face) {
        for v in run(p, q) {
            if ring.last() != Some(&v) {
                ring.push(v);
            }
        }
    }
    if ring.len() > 1 && ring.first() == ring.last() {
        ring.pop();
    }
    let boundary: BTreeSet<Seg> = ring
        .iter()
        .zip(ring.iter().skip(1).chain(ring.first()))
        .map(|(p, q)| sorted(*p, *q))
        .collect();
    let mut inner: BTreeSet<Seg> = BTreeSet::new();
    for sq in buckets.squares(box_of(face), 1) {
        for piece in outline_by_square.get(&sq).into_iter().flatten() {
            if boundary.contains(piece) || inner.contains(piece) {
                continue;
            }
            let middle = [
                piece[0][0].checked_add(piece[1][0]).ok_or_else(reach)?,
                piece[0][1].checked_add(piece[1][1]).ok_or_else(reach)?,
            ];
            if inside_ring(&ring, middle, 2).ok_or_else(reach)? {
                inner.insert(*piece);
            }
        }
    }
    let middle_of = |corners: [[i64; 2]; 3]| -> Option<[i64; 2]> {
        let [a, b, c] = corners;
        Some([
            a[0].checked_add(b[0])?.checked_add(c[0])?,
            a[1].checked_add(b[1])?.checked_add(c[1])?,
        ])
    };
    if inner.is_empty() && ring.len() == 3 {
        let middle = middle_of(face.corners.map(plan)).ok_or_else(reach)?;
        return Ok(vec![Part {
            face: *face,
            region: rows.region(middle, 3)?,
        }]);
    }
    let places: Vec<[i64; 2]> = ring
        .iter()
        .chain(inner.iter().flatten())
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let index: BTreeMap<[i64; 2], usize> =
        places.iter().enumerate().map(|(k, p)| (*p, k)).collect();
    let at: Vec<[i64; 3]> = places
        .iter()
        .map(|p| Ok([p[0], p[1], ground.elevation(*p)?]))
        .collect::<Result<_, SiteError>>()?;
    let edges: Vec<[usize; 2]> = boundary
        .iter()
        .chain(&inner)
        .filter_map(|[p, q]| Some([*index.get(p)?, *index.get(q)?]))
        .collect();
    let mesh = surface::constrained(&at, edges)?;
    let point = |v: usize| places.get(v).copied().unwrap_or([0, 0]);
    let keep = |f: usize| {
        let [i, j, k] = mesh.corners(f);
        middle_of([point(i), point(j), point(k)])
            .and_then(|middle| inside_ring(&ring, middle, 3))
            .unwrap_or(false)
    };
    let mut parts = Vec::new();
    for [i, j, k] in surface::in_order_of(&mesh, keep) {
        let corner = |v: usize| at.get(v).copied().ok_or_else(reach);
        let corners = [corner(i)?, corner(j)?, corner(k)?];
        let middle = middle_of(corners.map(plan)).ok_or_else(reach)?;
        parts.push(Part {
            face: Face { corners },
            region: rows.region(middle, 3)?,
        });
    }
    Ok(parts)
}
