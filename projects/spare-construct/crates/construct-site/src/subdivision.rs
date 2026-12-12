//! A site's sub-divisions (job 14.16, piece A135): paths, lawns, beds and the like drawn as
//! outlines on a site's ground, each of its own material, the ground under each built of that
//! material ([`mod@crate::refine`]).
//!
//! **A sub-division** ([`Subdivision`]): its site, its material and its outline, one or more rings
//! of grid points in plan, each closed (the last corner joined to the first). The ground inside an
//! odd number of its rings is its own, so a ring inside another is a hole and one inside a hole an
//! island. Each ring has at least three corners, no corner twice and not all on one line; no two
//! of its sides meet but neighbours, at their shared corner; no two rings meet at all. At most
//! [`MOST_CORNERS`] corners in all, each within construct-solver's reach.
//!
//! **A pad** ([`Subdivision::elevation`], piece A136): a sub-division may have an elevation, from
//! the project's zero and within [`crate::ELEVATION_LIMIT`] of it. Its ground is then built flat
//! at that elevation, cut where the site's ground is above it and filled where below
//! ([`crate::volume`]); a tile's bottom under it is its elevation less the site's thickness where
//! that is lower than the site's own bottom.
//!
//! **No two overlap** ([`Subdivision::overlaps`]): two sub-divisions of a site may share sides or
//! corners but no ground. Whether some place is inside both is decided exactly: two sides crossing
//! between their ends is ground in both; otherwise every side is split at each corner of either
//! lying on it, and each piece is looked at from both its sides. A place just beside a piece is
//! inside an outline when a ray from it crosses an odd number of the outline's sides, worked as a
//! ray from the piece's middle nudged towards that side by an amount too small to name (a symbolic
//! nudge: each comparison it could change is settled by the side it is nudged to), so no fraction
//! is needed. Where some piece has ground of both on one side, they overlap.
//!
//! **Its record** ([`subdivision_record`]): kind [`SUBDIVISION_KIND`], no shape (its ground is
//! built in its site's tiles), its own ID and name, op [`SUBDIVISION_OP`] with args
//! [`SITE_ARG`], [`MATERIAL_ARG`] and [`RINGS_ARG`]: each ring `[[x, y], ...]` anticlockwise from
//! its least corner, the rings by their least corners; a pad's also [`ELEVATION_ARG`], in a
//! length's stored spelling. Read strictly ([`subdivision_of`]).
//!
//! **Which tiles read it** ([`index_record`]): each block of 4 by 4 cells that its outline comes
//! within two grid steps of, or that lies inside it, has a record of kind [`INDEX_KIND`], ID
//! `<site>.d.<i>_<j>` ([`crate::cells::index_id`]), listing the sub-divisions there by ID
//! ([`SUBDIVISIONS_ARG`], at most [`MOST_IN_BLOCK`]); a block that lists none has no record. A
//! tile reads the records of the blocks its faces reach and each sub-division they list, so a
//! changed sub-division builds again only the tiles near it. One reaches at most [`MOST_BLOCKS`]
//! blocks. While any block lists one, the site has a listing of those blocks
//! ([`listing_record`]: kind [`LISTING_KIND`], ID `<site>.d`, [`crate::cells::listing_id`]), which
//! a tile reads first when one of its faces is over more than 64 blocks.
//!
//! **Refused, in words** ([`SiteError`]): a ring of fewer than three corners or all on one line,
//! sides or rings that meet, too many corners, a corner too far from the origin, an outline over
//! too many blocks, an overlap, and a pad's elevation too far from the project's zero.
//!
//! Depends on this crate's cells, breaklines' segment walk, records and snap rounding's grid of
//! squares, construct-materials (the material's ID) and kit-core (IDs). Nothing here is interim.

#![allow(
    clippy::many_single_char_names,
    reason = "corners and sides named as geometry names them: a, b, c, d, p, q, u, v, w"
)]

use crate::blocks::BLOCK_ARG;
use crate::breaks::{cells_of_segment, meet, segment};
use crate::cells::{BLOCK, Block, Cell, index_id, listing_id};
use crate::error::SiteError;
use crate::hull::orient;
use crate::points::{ELEVATION_LIMIT, place};
use crate::refine::Rings;
use crate::site::{
    MATERIAL_ARG, RINGS_ARG, SITE_ARG, arg, bare, cell_of, id_of, kind_is, length_of, length_value,
    of_op, one_spelling, recipe_of,
};
use crate::snap::{Buckets, Seg};
use construct_materials::MaterialId;
use construct_model::element::Element;
use construct_model::geometry::Recipe;
use construct_params::Length;
use construct_solver::{COORD_LIMIT, Point};
use kit_core::Id;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The kind of a sub-division's record.
pub const SUBDIVISION_KIND: &str = "site.subdivision";
/// The op of a sub-division's recipe.
pub const SUBDIVISION_OP: &str = "site.subdivision";
/// The kind of a block's list of sub-divisions.
pub const INDEX_KIND: &str = "site.subdivisions";
/// The op of a block's list of sub-divisions.
pub const INDEX_OP: &str = "site.subdivisions";
/// The argument that holds a pad's elevation.
pub const ELEVATION_ARG: &str = "elevation";
/// The argument that holds a block's sub-divisions, by ID.
pub const SUBDIVISIONS_ARG: &str = "subdivisions";
/// The kind of a site's listing of the blocks that list sub-divisions.
pub const LISTING_KIND: &str = "site.subdivisions.listing";
/// The op of a site's listing of the blocks that list sub-divisions.
pub const LISTING_OP: &str = "site.subdivisions.listing";
/// The argument that holds the listing's blocks.
pub const LISTED_ARG: &str = "listed";
/// The most corners a sub-division's outline has, all its rings together.
pub const MOST_CORNERS: usize = 10_000;
/// The most sub-divisions one block lists.
pub const MOST_IN_BLOCK: usize = 4_096;
/// The most blocks one sub-division reaches: as many as [`crate::MOST_TILES`] cells make.
pub const MOST_BLOCKS: usize = 8_192;

/// A sub-division of a site: its site, its material, its outline and, for a pad, its elevation.
/// Every value of this type has passed the checks of [`Subdivision::new`] and
/// [`Subdivision::with_elevation`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subdivision {
    site: Id,
    material: MaterialId,
    rings: Rings,
    elevation: Option<Length>,
}

impl Subdivision {
    /// A sub-division of `site` of `material` with the outline `rings`, each ring as it is drawn,
    /// kept anticlockwise from its least corner, the rings by their least corners.
    ///
    /// # Errors
    /// [`SiteError::RingShort`], [`SiteError::CornersFull`], [`SiteError::CornerFar`] and
    /// [`SiteError::RingsMeet`], as the module header says.
    pub fn new(site: Id, material: MaterialId, rings: Rings) -> Result<Self, SiteError> {
        Ok(Self {
            site,
            material,
            rings: checked_rings(rings)?,
            elevation: None,
        })
    }

    /// The same sub-division as a pad at `elevation`, or as ground with none.
    ///
    /// # Errors
    /// [`SiteError::PadFar`] for an elevation beyond [`crate::ELEVATION_LIMIT`] above or below
    /// the project's zero.
    pub fn with_elevation(mut self, elevation: Option<Length>) -> Result<Self, SiteError> {
        let limit = ELEVATION_LIMIT.steps().unsigned_abs();
        if elevation.is_some_and(|e| e.steps().unsigned_abs() > limit) {
            return Err(SiteError::PadFar);
        }
        self.elevation = elevation;
        Ok(self)
    }

    /// A pad's elevation; none for a sub-division that is not one.
    #[must_use]
    pub fn elevation(&self) -> Option<Length> {
        self.elevation
    }

    /// Its site.
    #[must_use]
    pub fn site(&self) -> &Id {
        &self.site
    }

    /// Its material.
    #[must_use]
    pub fn material(&self) -> &MaterialId {
        &self.material
    }

    /// Its outline's rings.
    #[must_use]
    pub fn rings(&self) -> &Rings {
        &self.rings
    }

    /// Whether some place is inside both it and `other`, as the module header says.
    #[must_use]
    pub fn overlaps(&self, other: &Self) -> bool {
        overlap(&self.rings, &other.rings)
    }

    /// The blocks of a site whose cells are `size` grid steps across that it reaches, as the
    /// module header says, in order.
    ///
    /// # Errors
    /// [`SiteError::TooManyBlocks`] past [`MOST_BLOCKS`].
    pub fn blocks(&self, size: i64) -> Result<Vec<Block>, SiteError> {
        let across = size.max(1).saturating_mul(BLOCK);
        let block_at = |cell: Cell| Block {
            i: cell.i,
            j: cell.j,
        };
        let mut edge: BTreeSet<Block> = BTreeSet::new();
        for [p, q] in sides(&self.rings) {
            for cell in cells_of_segment(segment([p[0], p[1], 0], [q[0], q[1], 0]), across) {
                let block = block_at(cell);
                // A block beside one the side passes through may be within two steps of it.
                for (di, dj) in NINE {
                    edge.insert(Block {
                        i: block.i.saturating_add(di),
                        j: block.j.saturating_add(dj),
                    });
                }
                if edge.len() > MOST_BLOCKS {
                    return Err(SiteError::TooManyBlocks);
                }
            }
        }
        // A block no side comes near is all inside or all outside: along each row, one block of
        // each run between those the sides reach decides the run.
        let ray = Ray::of(&self.rings);
        let mut rows: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
        for block in &edge {
            rows.entry(block.j).or_default().push(block.i);
        }
        let mut inside: Vec<Block> = Vec::new();
        for (j, columns) in &rows {
            for pair in columns.windows(2) {
                let [a, b] = [pair.first().copied(), pair.get(1).copied()];
                let (Some(a), Some(b)) = (a, b) else {
                    continue;
                };
                let first = a.saturating_add(1);
                if first >= b {
                    continue;
                }
                let corner = [first.saturating_mul(across), j.saturating_mul(across)];
                if ray.holds(corner) {
                    inside.extend((first..b).map(|i| Block { i, j: *j }));
                    if edge.len().saturating_add(inside.len()) > MOST_BLOCKS {
                        return Err(SiteError::TooManyBlocks);
                    }
                }
            }
        }
        edge.extend(inside);
        Ok(edge.into_iter().collect())
    }
}

/// A block and the eight round it, as steps from it.
const NINE: [(i64, i64); 9] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (0, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

/// The sides of every ring of `rings`, each ring closed.
fn sides(rings: &Rings) -> Vec<Seg> {
    rings
        .iter()
        .flat_map(|ring| {
            ring.iter()
                .zip(ring.iter().skip(1).chain(ring.first()))
                .map(|(p, q)| [*p, *q])
        })
        .collect()
}

/// Twice the signed area `ring` holds: above zero anticlockwise. At most [`MOST_CORNERS`] terms
/// each within 2^83, so the sum is within 2^97.
fn twice_area(ring: &[[i64; 2]]) -> i128 {
    let Some(first) = ring.first() else {
        return 0;
    };
    ring.windows(2).fold(0_i128, |sum, pair| match pair {
        [p, q] => sum.saturating_add(orient(*first, *p, *q)),
        _ => sum,
    })
}

/// `ring` anticlockwise from its least corner.
fn in_order(mut ring: Vec<[i64; 2]>) -> Vec<[i64; 2]> {
    if twice_area(&ring) < 0 {
        ring.reverse();
    }
    let least = ring
        .iter()
        .enumerate()
        .min_by_key(|(_, p)| **p)
        .map_or(0, |(k, _)| k);
    ring.rotate_left(least);
    ring
}

/// `rings` checked as the module header says, each anticlockwise from its least corner, by their
/// least corners.
fn checked_rings(rings: Rings) -> Result<Rings, SiteError> {
    let count = rings
        .iter()
        .fold(0_usize, |n, ring| n.saturating_add(ring.len()));
    if count > MOST_CORNERS {
        return Err(SiteError::CornersFull);
    }
    if rings.is_empty() {
        return Err(SiteError::RingShort);
    }
    let limit = COORD_LIMIT.unsigned_abs();
    for p in rings.iter().flatten() {
        if p[0].unsigned_abs() > limit || p[1].unsigned_abs() > limit {
            return Err(SiteError::CornerFar {
                at: place(Point { x: p[0], y: p[1] }),
            });
        }
    }
    let mut out: Rings = Vec::with_capacity(rings.len());
    for ring in rings {
        let distinct: BTreeSet<[i64; 2]> = ring.iter().copied().collect();
        if ring.len() < 3 || distinct.len() != ring.len() || twice_area(&ring) == 0 {
            return Err(SiteError::RingShort);
        }
        out.push(in_order(ring));
    }
    out.sort_by_key(|ring| ring.first().copied());
    // Sides by the grid's squares: each pair sharing a square looked at once.
    let mut all: Vec<(usize, usize, Seg)> = Vec::new();
    for (r, ring) in out.iter().enumerate() {
        for (k, (p, q)) in ring
            .iter()
            .zip(ring.iter().skip(1).chain(ring.first()))
            .enumerate()
        {
            all.push((r, k, [*p, *q]));
        }
    }
    let segs: Vec<Seg> = all.iter().map(|(_, _, s)| *s).collect();
    let buckets = Buckets::for_segments(&segs);
    let mut by_square: BTreeMap<[i64; 2], Vec<usize>> = BTreeMap::new();
    for (n, s) in segs.iter().enumerate() {
        for sq in buckets.squares(*s, 0) {
            by_square.entry(sq).or_default().push(n);
        }
    }
    let mut looked: BTreeSet<(usize, usize)> = BTreeSet::new();
    for list in by_square.values() {
        for (x, &a) in list.iter().enumerate() {
            for &b in list.iter().skip(x.saturating_add(1)) {
                if !looked.insert((a.min(b), a.max(b))) {
                    continue;
                }
                let (Some(sa), Some(sb)) = (all.get(a), all.get(b)) else {
                    continue;
                };
                if sides_meet(*sa, *sb, &out) {
                    let [p, _] = sa.2;
                    return Err(SiteError::RingsMeet {
                        at: place(Point { x: p[0], y: p[1] }),
                    });
                }
            }
        }
    }
    Ok(out)
}

/// Whether two sides (each its ring, its place in the ring and its ends) meet where they may not:
/// neighbours in a ring only along each other, any others anywhere.
fn sides_meet(a: (usize, usize, Seg), b: (usize, usize, Seg), rings: &Rings) -> bool {
    let (ra, ka, sa) = a;
    let (rb, kb, sb) = b;
    let flat = |s: Seg| segment([s[0][0], s[0][1], 0], [s[1][0], s[1][1], 0]);
    let len = rings.get(ra).map_or(0, Vec::len);
    let next = |k: usize| k.saturating_add(1).checked_rem(len).unwrap_or(0);
    if ra == rb && (next(ka) == kb || next(kb) == ka) {
        return meet(flat(sa), flat(sb));
    }
    let [p, q] = sa;
    let [u, v] = sb;
    p == u || p == v || q == u || q == v || meet(flat(sa), flat(sb))
}

/// Whether the sides `s` and `t` cross at one place inside both.
fn cross(s: Seg, t: Seg) -> bool {
    let ([p, q], [u, v]) = (s, t);
    let (a, b) = (orient(p, q, u).signum(), orient(p, q, v).signum());
    let (c, d) = (orient(u, v, p).signum(), orient(u, v, q).signum());
    a != 0 && b != 0 && c != 0 && d != 0 && a != b && c != d
}

/// Whether `c` lies on the segment `s`, its ends left out.
fn strictly_on(s: Seg, c: [i64; 2]) -> bool {
    let [u, v] = s;
    c != u
        && c != v
        && orient(u, v, c) == 0
        && u[0].min(v[0]) <= c[0]
        && c[0] <= u[0].max(v[0])
        && u[1].min(v[1]) <= c[1]
        && c[1] <= u[1].max(v[1])
}

/// `p` doubled.
fn doubled(p: [i64; 2]) -> [i64; 2] {
    [p[0].saturating_mul(2), p[1].saturating_mul(2)]
}

/// An outline's sides by the rows of a grid of squares they span, for rays.
struct Ray {
    buckets: Buckets,
    rows: BTreeMap<i64, Vec<Seg>>,
}

impl Ray {
    /// The rays of the outline `rings`, its sides doubled.
    fn of(rings: &Rings) -> Self {
        let sides: Vec<Seg> = sides(rings)
            .into_iter()
            .map(|[p, q]| [doubled(p), doubled(q)])
            .collect();
        let buckets = Buckets::for_segments(&sides);
        let mut rows: BTreeMap<i64, Vec<Seg>> = BTreeMap::new();
        for s in &sides {
            let [_, low] = buckets.square([0, s[0][1].min(s[1][1])]);
            let [_, high] = buckets.square([0, s[0][1].max(s[1][1])]);
            for row in low..=high {
                rows.entry(row).or_default().push(*s);
            }
        }
        Self { buckets, rows }
    }

    /// Whether the grid point `at`, on no side, is inside the outline.
    fn holds(&self, at: [i64; 2]) -> bool {
        self.beside(doubled(at), None, 0)
    }

    /// Whether the place `at` (doubled) is inside the outline, nudged towards `nudge`'s `y` sign
    /// when one is given; `on`, the piece through `at` that lies along a side, counted as the
    /// nudged ray crosses it.
    fn beside(&self, at: [i64; 2], on: Option<(Seg, bool)>, nudge: i128) -> bool {
        let above = |w: [i64; 2]| w[1] > at[1] || (w[1] == at[1] && nudge < 0);
        let [_, row] = self.buckets.square(at);
        let mut odd = false;
        for s in self.rows.get(&row).into_iter().flatten() {
            let [u, v] = *s;
            let crossed = match on {
                Some((piece, crosses)) if covers(*s, piece) => crosses,
                _ => {
                    if above(u) == above(v) {
                        false
                    } else {
                        let (low, high) = if above(v) { (u, v) } else { (v, u) };
                        orient(low, high, at) > 0
                    }
                }
            };
            if crossed {
                odd = !odd;
            }
        }
        odd
    }
}

/// Whether the side `s` holds the whole of the piece `piece` (both doubled).
fn covers(s: Seg, piece: Seg) -> bool {
    let [a, b] = piece;
    let within = |c: [i64; 2]| {
        orient(s[0], s[1], c) == 0
            && s[0][0].min(s[1][0]) <= c[0]
            && c[0] <= s[0][0].max(s[1][0])
            && s[0][1].min(s[1][1]) <= c[1]
            && c[1] <= s[0][1].max(s[1][1])
    };
    within(a) && within(b)
}

/// Whether some place is inside both outlines `a` and `b`, as the module header says.
fn overlap(a: &Rings, b: &Rings) -> bool {
    let (sides_a, sides_b) = (sides(a), sides(b));
    let all: Vec<Seg> = sides_a.iter().chain(&sides_b).copied().collect();
    let buckets = Buckets::for_segments(&all);
    let mut by_square: BTreeMap<[i64; 2], (Vec<Seg>, Vec<Seg>)> = BTreeMap::new();
    for s in &sides_a {
        for sq in buckets.squares(*s, 0) {
            by_square.entry(sq).or_default().0.push(*s);
        }
    }
    for s in &sides_b {
        for sq in buckets.squares(*s, 0) {
            by_square.entry(sq).or_default().1.push(*s);
        }
    }
    if by_square
        .values()
        .any(|(x, y)| x.iter().any(|s| y.iter().any(|t| cross(*s, *t))))
    {
        return true;
    }
    let corners: Vec<[i64; 2]> = a.iter().chain(b).flatten().copied().collect();
    let mut corner_by_square: BTreeMap<[i64; 2], Vec<[i64; 2]>> = BTreeMap::new();
    for c in &corners {
        corner_by_square
            .entry(buckets.square(*c))
            .or_default()
            .push(*c);
    }
    let mut pieces: BTreeSet<Seg> = BTreeSet::new();
    for s in &all {
        let [p, q] = *s;
        let mut on: Vec<[i64; 2]> = buckets
            .squares(*s, 0)
            .flat_map(|sq| corner_by_square.get(&sq).into_iter().flatten().copied())
            .filter(|c| strictly_on(*s, *c))
            .collect();
        on.push(p);
        on.push(q);
        on.sort_unstable();
        on.dedup();
        for pair in on.windows(2) {
            if let [u, v] = *pair {
                pieces.insert([u, v]);
            }
        }
    }
    let (ray_a, ray_b) = (Ray::of(a), Ray::of(b));
    pieces.iter().any(|[p, q]| {
        let d = [
            i128::from(q[0]).saturating_sub(i128::from(p[0])),
            i128::from(q[1]).saturating_sub(i128::from(p[1])),
        ];
        let middle = [p[0].saturating_add(q[0]), p[1].saturating_add(q[1])];
        let piece = [doubled(*p), doubled(*q)];
        // The left side's nudge is along (-dy, dx), the right's along (dy, -dx); a ray from just
        // to the left crosses the piece when it runs up, from just to the right when it runs down.
        [(d[0], d[1] > 0), (d[0].saturating_neg(), d[1] < 0)]
            .into_iter()
            .any(|(nudge, crosses)| {
                ray_a.beside(middle, Some((piece, crosses)), nudge)
                    && ray_b.beside(middle, Some((piece, crosses)), nudge)
            })
    })
}

/// A sub-division's recipe.
fn subdivision_recipe(sub: &Subdivision) -> Recipe {
    let mut args = BTreeMap::new();
    args.insert(
        SITE_ARG.to_owned(),
        Value::String(sub.site.as_str().to_owned()),
    );
    args.insert(
        MATERIAL_ARG.to_owned(),
        Value::String(sub.material.as_str().to_owned()),
    );
    args.insert(RINGS_ARG.to_owned(), rings_value(&sub.rings));
    if let Some(elevation) = sub.elevation {
        args.insert(ELEVATION_ARG.to_owned(), length_value(elevation));
    }
    recipe_of(SUBDIVISION_OP, args)
}

/// `rings` as `[[[x, y], ...], ...]`.
fn rings_value(rings: &Rings) -> Value {
    Value::Array(
        rings
            .iter()
            .map(|ring| {
                Value::Array(
                    ring.iter()
                        .map(|p| Value::Array(vec![p[0].into(), p[1].into()]))
                        .collect(),
                )
            })
            .collect(),
    )
}

/// A sub-division's record: `id`, named `name`, in `document`.
#[must_use]
pub fn subdivision_record(id: &Id, document: &Id, name: &str, sub: &Subdivision) -> Element {
    bare(
        id,
        document,
        SUBDIVISION_KIND,
        name,
        subdivision_recipe(sub),
    )
}

/// Whether a record is a sub-division, a block's list of them or the site's listing of those
/// blocks: records only the sub-division commands write.
#[must_use]
pub fn is_subdivision_part(record: &Element) -> bool {
    record.kind == SUBDIVISION_KIND || record.kind == INDEX_KIND || record.kind == LISTING_KIND
}

/// A sub-division's record read strictly: exactly as [`subdivision_record`] writes it.
///
/// # Errors
/// [`SiteError::NotASite`] for a record of another kind; [`SiteError::Malformed`] for one not in
/// its one spelling; any refusal of [`Subdivision::new`] and [`Subdivision::with_elevation`].
pub fn subdivision_of(record: &Element) -> Result<Subdivision, SiteError> {
    if record.kind != SUBDIVISION_KIND {
        return Err(SiteError::NotASite(format!(
            "{} is a {}",
            record.name, record.kind
        )));
    }
    let recipe = &record.recipe;
    of_op(recipe, SUBDIVISION_OP)?;
    let site = id_of(arg(recipe, SITE_ARG)?)?;
    let material = arg(recipe, MATERIAL_ARG)?
        .as_str()
        .and_then(|text| MaterialId::parse(text).ok())
        .ok_or_else(|| SiteError::Malformed("its material is not a material's ID".to_owned()))?;
    let bad = || SiteError::Malformed("its rings are not [[[x, y], ...], ...]".to_owned());
    let rings: Rings = arg(recipe, RINGS_ARG)?
        .as_array()
        .ok_or_else(bad)?
        .iter()
        .map(|ring| {
            ring.as_array()
                .ok_or_else(bad)?
                .iter()
                .map(|p| {
                    let pair = p.as_array().filter(|l| l.len() == 2).ok_or_else(bad)?;
                    match (
                        pair.first().and_then(Value::as_i64),
                        pair.get(1).and_then(Value::as_i64),
                    ) {
                        (Some(x), Some(y)) => Ok([x, y]),
                        _ => Err(bad()),
                    }
                })
                .collect::<Result<Vec<_>, SiteError>>()
        })
        .collect::<Result<_, SiteError>>()?;
    let elevation = match recipe.args.get(ELEVATION_ARG) {
        None => None,
        Some(value) => Some(length_of(value, "pad's elevation")?),
    };
    let sub = Subdivision::new(site, material, rings)?.with_elevation(elevation)?;
    one_spelling(&subdivision_recipe(&sub), recipe, "sub-division")?;
    Ok(sub)
}

/// The record listing the sub-divisions `ids` of site `site` that reach `block`, named after the
/// site's own record, `name`.
///
/// # Errors
/// [`SiteError::IdLong`] for a site ID longer than [`crate::MOST_SITE_ID`]; [`SiteError::TooFew`]
/// for none; [`SiteError::BlockFull`] past [`MOST_IN_BLOCK`].
pub fn index_record(
    site: &Id,
    document: &Id,
    name: &str,
    block: Block,
    ids: &BTreeSet<Id>,
) -> Result<Element, SiteError> {
    let id = index_id(site, block).ok_or(SiteError::IdLong)?;
    if ids.is_empty() {
        return Err(SiteError::TooFew { count: 0 });
    }
    if ids.len() > MOST_IN_BLOCK {
        return Err(SiteError::BlockFull);
    }
    let mut args = BTreeMap::new();
    args.insert(SITE_ARG.to_owned(), Value::String(site.as_str().to_owned()));
    args.insert(
        BLOCK_ARG.to_owned(),
        Value::Array(vec![block.i.into(), block.j.into()]),
    );
    args.insert(
        SUBDIVISIONS_ARG.to_owned(),
        Value::Array(
            ids.iter()
                .map(|id| Value::String(id.as_str().to_owned()))
                .collect(),
        ),
    );
    Ok(bare(
        &id,
        document,
        INDEX_KIND,
        name,
        recipe_of(INDEX_OP, args),
    ))
}

/// The sub-divisions a block's record lists, read strictly: of site `site` and block `block`,
/// exactly as [`index_record`] writes it.
///
/// # Errors
/// [`SiteError::NotASite`] for a record of another kind; [`SiteError::Malformed`] for one of
/// another site or block, or not in its one spelling; any refusal of [`index_record`].
pub fn index_of(record: &Element, site: &Id, block: Block) -> Result<BTreeSet<Id>, SiteError> {
    if record.kind != INDEX_KIND {
        return Err(SiteError::NotASite(format!(
            "{} is a {}",
            record.name, record.kind
        )));
    }
    let recipe = &record.recipe;
    of_op(recipe, INDEX_OP)?;
    if id_of(arg(recipe, SITE_ARG)?)? != *site {
        return Err(SiteError::Malformed(
            "a block's sub-divisions of another site".to_owned(),
        ));
    }
    let bad = || SiteError::Malformed("its sub-divisions are not a list of IDs".to_owned());
    let ids: BTreeSet<Id> = arg(recipe, SUBDIVISIONS_ARG)?
        .as_array()
        .ok_or_else(bad)?
        .iter()
        .map(|v| {
            v.as_str()
                .and_then(|text| Id::parse(text).ok())
                .ok_or_else(bad)
        })
        .collect::<Result<_, SiteError>>()?;
    let again = index_record(site, &record.document, &record.name, block, &ids)?;
    if again.id != record.id {
        return Err(SiteError::Malformed(
            "a block's sub-divisions of another block".to_owned(),
        ));
    }
    one_spelling(&again.recipe, recipe, "block's sub-divisions")?;
    Ok(ids)
}

/// The record listing the blocks of site `site` that list sub-divisions, `blocks`, named after the
/// site's own record, `name`: each block `[i, j]`, in order.
///
/// # Errors
/// [`SiteError::IdLong`] for a site ID longer than [`crate::MOST_SITE_ID`]; [`SiteError::TooFew`]
/// for none.
pub fn listing_record(
    site: &Id,
    document: &Id,
    name: &str,
    blocks: &BTreeSet<Block>,
) -> Result<Element, SiteError> {
    let id = listing_id(site).ok_or(SiteError::IdLong)?;
    if blocks.is_empty() {
        return Err(SiteError::TooFew { count: 0 });
    }
    let mut args = BTreeMap::new();
    args.insert(SITE_ARG.to_owned(), Value::String(site.as_str().to_owned()));
    args.insert(
        LISTED_ARG.to_owned(),
        Value::Array(
            blocks
                .iter()
                .map(|b| Value::Array(vec![b.i.into(), b.j.into()]))
                .collect(),
        ),
    );
    Ok(bare(
        &id,
        document,
        LISTING_KIND,
        name,
        recipe_of(LISTING_OP, args),
    ))
}

/// The blocks a site's listing names, read strictly: of site `site`, exactly as
/// [`listing_record`] writes it.
///
/// # Errors
/// [`SiteError::NotASite`] for a record of another kind; [`SiteError::Malformed`] for one of
/// another site or not in its one spelling; any refusal of [`listing_record`].
pub fn listing_of(record: &Element, site: &Id) -> Result<BTreeSet<Block>, SiteError> {
    kind_is(record, LISTING_KIND)?;
    let recipe = &record.recipe;
    of_op(recipe, LISTING_OP)?;
    if id_of(arg(recipe, SITE_ARG)?)? != *site {
        return Err(SiteError::Malformed(
            "a listing of another site's blocks".to_owned(),
        ));
    }
    let blocks = arg(recipe, LISTED_ARG)?
        .as_array()
        .ok_or_else(|| SiteError::Malformed("its blocks are not a list".to_owned()))?
        .iter()
        .map(|v| cell_of(v).map(|c| Block { i: c.i, j: c.j }))
        .collect::<Result<BTreeSet<Block>, SiteError>>()?;
    let again = listing_record(site, &record.document, &record.name, &blocks)?;
    if again.id != record.id {
        return Err(SiteError::Malformed(
            "a listing under another site's ID".to_owned(),
        ));
    }
    one_spelling(&again.recipe, recipe, "listing of blocks")?;
    Ok(blocks)
}
