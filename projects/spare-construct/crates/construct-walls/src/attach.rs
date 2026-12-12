//! A wall attached at its top or its base (job 28.4; construct-standard 02-walls, "Modify wall",
//! read from the other program, 2027, 11 and 12 Dec 2026): what the wall's record keeps, and how
//! each piece of each layer is parted where the elements it is attached to reach over it.
//!
//! What the other program does, and so what this does:
//!
//! - A top attached to an element (a floor, a ceiling, a roof, another wall) is that element's
//!   underside wherever the element's outline covers the wall, whether that is below the wall's
//!   own top (the wall is cut down) or above it (the wall is raised), and the wall's own top
//!   beyond. The parts' sides are the element's own edges stood upright: an edge at an angle
//!   across the wall parts it at that angle.
//! - A base attached is the element's top wherever its outline covers the wall, the wall's own
//!   base beyond.
//! - A top or a base may be attached to several elements. Where two outlines overlap, the top is
//!   the lowest of their undersides (whichever was attached last), and the base, by the same rule
//!   turned over, the highest of their tops.
//! - Where an attached top would be at or below the base, the attachment is refused, in the other
//!   program's words ([`WallError::AttachedThrough`]).
//!
//! What is here:
//!
//! - [`Attached`]: the IDs a wall's top and base are attached to, as its record keeps them (the
//!   layered wall's recipe argument [`ATTACHED`]): one spelling, keys sorted, nothing for none,
//!   and the reader refuses anything else.
//! - [`Reach`]: one attached element as the regenerator fills it in: its outline in the wall's
//!   plan, its holes, and the height it gives the wall there, one height or a plane
//!   ([`Height`]: a flat floor's underside, or a pitched roof's).
//! - [`parts`]: a strictly convex layer piece parted by the reaches' edges into [`Part`]s, each
//!   with its own base and top; a sloped top or base is one plane over its whole part, as the
//!   other program's is (read 12 Dec: one sloped face in the roof's underside plane).
//!
//! How a piece is parted, exactly: every edge of a reach whose segment meets the inside of the
//! piece, and whose line has corners of the piece on both sides, cuts the piece along its whole
//! line, each cell in turn, in one order (the edges by their corners, a line cut once however
//! many edges lie on it). A cut of a convex cell leaves two convex cells, so each cell is wholly
//! inside or wholly outside every reach, and a point inside it says which. Each corner a cut makes
//! is where the cutting line crosses the line the cell's side lies on (a side of the piece, or an
//! earlier cut), the true crossing rounded once to the nearest grid step, a half away from zero,
//! by the join rule's own arithmetic ([`crate::joins::exact`]): so two layers that share a face
//! part it at the same corners, as their joints share theirs, and every corner is within half a
//! step (78.125 nm) of the true point on each axis. Everything else is exact whole numbers.
//!
//! Where two reaches over one cell give heights that are the same along a line inside it (two
//! roofs' undersides that cross, a sloped one and a flat one), the cell is cut along that line too,
//! the line worked exactly and each corner rounded by the same rule, so over each part one height is
//! the lowest top and one the highest base. A top must stand above the base at every corner of
//! every part (both are planes over a convex part, so that is everywhere).
//!
//! Why the parting is written here and not taken from a package: the cuts must be exact and
//! rounded by the grid's one rule, the rule the joins and the builders keep, so the parts meet the
//! walls' other faces exactly; a polygon package works in floats or in its own rounding.
//!
//! Depends on `serde_json` (the stored spelling), the joins' exact plan arithmetic and
//! num-bigint's and num-rational's exact numbers. Nothing here is interim.

#![allow(
    clippy::many_single_char_names,
    reason = "geometry's own names: points p, q, r, t, directions d, coordinates x, y"
)]

mod height;

use crate::error::WallError;
use crate::joins::exact::{meet, nearest};
use crate::joins::plan::{P, cross, less, twice_area};
pub use height::Height;
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{Signed, Zero};
use serde_json::{Map, Value as Json};
use std::collections::BTreeSet;

/// The layered wall's recipe argument that keeps its [`Attached`]; absent when it has none.
pub const ATTACHED: &str = "attached";

/// The end of a wall an element is attached at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum End {
    /// The wall's top: the element's underside there.
    Top,
    /// The wall's base: the element's top there.
    Base,
}

impl End {
    /// Both ends, top first.
    pub const ALL: [Self; 2] = [Self::Top, Self::Base];

    /// The stored and spoken word: `top` or `base`.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Base => "base",
        }
    }

    /// The end a word names.
    #[must_use]
    pub fn of_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|end| end.word() == word)
    }
}

/// The elements a wall's top and base are attached to, by ID.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attached {
    /// The elements the top is attached to.
    pub top: BTreeSet<String>,
    /// The elements the base is attached to.
    pub base: BTreeSet<String>,
}

impl Attached {
    /// Whether nothing is attached.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.top.is_empty() && self.base.is_empty()
    }

    /// The IDs attached at `end`.
    #[must_use]
    pub const fn at(&self, end: End) -> &BTreeSet<String> {
        match end {
            End::Top => &self.top,
            End::Base => &self.base,
        }
    }

    /// The IDs attached at `end`, to change.
    pub const fn at_mut(&mut self, end: End) -> &mut BTreeSet<String> {
        match end {
            End::Top => &mut self.top,
            End::Base => &mut self.base,
        }
    }

    /// The stored spelling: `{"base": [...], "top": [...]}`, each list sorted and written only when
    /// it has an ID; `None` when nothing is attached, so a wall with none keeps no argument.
    #[must_use]
    pub fn to_json(&self) -> Option<Json> {
        if self.is_empty() {
            return None;
        }
        let mut map = Map::new();
        // Base before top: the keys sorted, however the map keeps them.
        for end in [End::Base, End::Top] {
            let ids = self.at(end);
            if !ids.is_empty() {
                map.insert(
                    end.word().to_owned(),
                    Json::Array(ids.iter().cloned().map(Json::String).collect()),
                );
            }
        }
        Some(Json::Object(map))
    }

    /// Reads the stored spelling; nothing stored reads as nothing attached.
    ///
    /// # Errors
    ///
    /// [`WallError::BadAttached`] for anything [`Attached::to_json`] does not write: another key,
    /// a list that is empty, not sorted, holds an ID twice, or holds an empty ID or one that is not
    /// text.
    pub fn of(value: Option<&Json>) -> Result<Self, WallError> {
        let Some(value) = value else {
            return Ok(Self::default());
        };
        let bad = |why: &str| WallError::BadAttached(why.to_owned());
        let map = value
            .as_object()
            .ok_or_else(|| bad("the attachments are not an object"))?;
        if map.is_empty() {
            return Err(bad("an object with no ends is kept as no argument"));
        }
        let mut attached = Self::default();
        for (key, list) in map {
            let end = End::of_word(key)
                .ok_or_else(|| bad(&format!("`{key}` is not an end: top or base")))?;
            let ids = list
                .as_array()
                .ok_or_else(|| bad(&format!("the {key} list is not a list")))?;
            if ids.is_empty() {
                return Err(bad(&format!(
                    "the {key} list is empty: it is kept as no key"
                )));
            }
            let mut last: Option<&str> = None;
            for id in ids {
                let id = id
                    .as_str()
                    .filter(|id| !id.is_empty())
                    .ok_or_else(|| bad(&format!("an ID in the {key} list is not text")))?;
                if last.is_some_and(|last| last >= id) {
                    return Err(bad(&format!(
                        "the {key} list is not sorted, or holds an ID twice"
                    )));
                }
                last = Some(id);
                attached.at_mut(end).insert(id.to_owned());
            }
        }
        Ok(attached)
    }
}

/// One attached element as the regenerator fills it in for one wall: where it covers the wall's
/// plan and the height it gives the wall there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reach {
    /// Its outline in the wall's plan, in grid steps: a simple polygon, either way round.
    pub outer: Vec<P>,
    /// Its holes, each a simple polygon inside the outline, where it does not cover the wall.
    pub holes: Vec<Vec<P>>,
    /// The height it gives the wall, in grid steps up from the wall's base: its underside for a
    /// top, its top for a base; a plane where that slopes.
    pub at: Height,
}

/// A part of a layer piece: where it stands in plan and how high it runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// Its corners in plan, counter-clockwise, in grid steps; convex but for a corner's rounding.
    pub corners: Vec<P>,
    /// Its base, in grid steps up from the wall's own base: one height, or a plane over the part.
    pub base: Height,
    /// Its top, in grid steps up from the wall's own base: one height, or a plane over the part.
    pub top: Height,
}

impl Part {
    /// Its base's height at each of its corners, in their order, each rounded once to the grid
    /// ([`Height::corner`]); `None` beyond the grid.
    #[must_use]
    pub fn bases(&self) -> Option<Vec<i64>> {
        self.corners.iter().map(|&c| self.base.corner(c)).collect()
    }

    /// Its top's height at each of its corners, in their order, each rounded once to the grid;
    /// `None` beyond the grid.
    #[must_use]
    pub fn tops(&self) -> Option<Vec<i64>> {
        self.corners.iter().map(|&c| self.top.corner(c)).collect()
    }

    /// Whether its base and its top are each one height everywhere: a prism.
    #[must_use]
    pub const fn is_flat(&self) -> bool {
        matches!((self.base, self.top), (Height::Flat(_), Height::Flat(_)))
    }

    /// The corner its top and underside are cut into triangles from where their rounded corners
    /// leave one plane: the first from which every triangle to two neighbouring corners has an
    /// area in plan (the first corner, unless rounding has put three corners in line); `None`
    /// when there is none.
    #[must_use]
    pub fn apex(&self) -> Option<usize> {
        let count = self.corners.len();
        (0..count).find(|&k| {
            (1..count.saturating_sub(1)).all(|i| {
                let at = |j: usize| {
                    self.corners
                        .get(k.checked_add(j)?.checked_rem(count)?)
                        .copied()
                };
                match (at(0), at(i), at(i.saturating_add(1))) {
                    (Some(a), Some(b), Some(c)) => twice_area(&[a, b, c]) != Some(0),
                    _ => false,
                }
            })
        })
    }

    /// Its volume six times over, in cubic grid steps, as the solid of its corners' rounded
    /// heights encloses it ([`Part::bases`], [`Part::tops`]): over each triangle from its
    /// [`Part::apex`], twice the triangle's area times the sum of its three corners' rises (a
    /// rise is linear over each triangle, so this is exact, and the same whether a face is one
    /// plane or its triangles). `None` beyond range, or with no apex.
    #[must_use]
    pub fn six_volume(&self) -> Option<i128> {
        let (bases, tops) = (self.bases()?, self.tops()?);
        let rise = |j: usize| -> Option<i128> {
            i128::from(*tops.get(j)?).checked_sub(i128::from(*bases.get(j)?))
        };
        let count = self.corners.len();
        let apex = self.apex()?;
        let mut sum = 0_i128;
        for i in 1..count.saturating_sub(1) {
            let at = |j: usize| apex.checked_add(j)?.checked_rem(count);
            let (a, b, c) = (at(0)?, at(i)?, at(i.saturating_add(1))?);
            let area = twice_area(&[
                *self.corners.get(a)?,
                *self.corners.get(b)?,
                *self.corners.get(c)?,
            ])?;
            let rises = rise(a)?.checked_add(rise(b)?)?.checked_add(rise(c)?)?;
            sum = sum.checked_add(area.checked_mul(rises)?)?;
        }
        Some(sum)
    }
}

/// A line of the plan, as two of its grid points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Line {
    from: P,
    to: P,
}

impl Line {
    fn direction(self) -> Option<P> {
        less(self.to, self.from)
    }

    /// Which side of the line `p` is on: 1 left, -1 right, 0 on it.
    fn side(self, p: P) -> Option<i64> {
        let along = self.direction()?;
        let to_p = less(p, self.from)?;
        Some(match cross(along, to_p).signum() {
            1 => 1,
            -1 => -1,
            _ => 0,
        })
    }

    /// Whether `other` lies on this line.
    fn holds(self, other: Self) -> Option<bool> {
        Some(self.side(other.from)? == 0 && self.side(other.to)? == 0)
    }
}

/// The line a cell's side lies on: a reach's edge or a side of the piece, through two grid
/// points, or where two heights are the same, `a x + b y + c = 0` in whole numbers
/// ([`Height::meeting`]).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Side {
    Grid(Line),
    Exact([BigInt; 3]),
}

#[allow(
    clippy::arithmetic_side_effects,
    reason = "arbitrary-precision whole numbers, which never overflow"
)]
impl Side {
    /// The line's `[a, b, c]`, positive on its left as [`Line::side`] counts it.
    fn coefficients(&self) -> Option<[BigInt; 3]> {
        match self {
            Self::Grid(line) => {
                let [dx, dy] = line.direction()?;
                let [fx, fy] = line.from;
                let (dx, dy, fx, fy) = (
                    BigInt::from(dx),
                    BigInt::from(dy),
                    BigInt::from(fx),
                    BigInt::from(fy),
                );
                let c = &dy * &fx - &dx * &fy;
                Some([-dy, dx, c])
            }
            Self::Exact(abc) => Some(abc.clone()),
        }
    }

    /// Which side of the line `p` is on: 1 left, -1 right, 0 on it.
    fn side(&self, [x, y]: P) -> Option<i64> {
        match self {
            Self::Grid(line) => line.side([x, y]),
            Self::Exact([a, b, c]) => {
                let value = a * BigInt::from(x) + b * BigInt::from(y) + c;
                Some(if value.is_positive() {
                    1
                } else if value.is_negative() {
                    -1
                } else {
                    0
                })
            }
        }
    }
}

/// Where the lines `one` and `two` cross, rounded once to the grid by the joins' rule (two grid
/// lines by [`meet`] itself); `None` for parallel lines or a crossing beyond the grid.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "arbitrary-precision whole numbers, which never overflow; the divisor is checked beside it"
)]
fn crossing(one: &Side, two: &Side) -> Option<P> {
    if let (Side::Grid(a), Side::Grid(b)) = (one, two) {
        return meet(a.from, a.direction()?, b.from, b.direction()?);
    }
    let ([a1, b1, c1], [a2, b2, c2]) = (one.coefficients()?, two.coefficients()?);
    let den = &a1 * &b2 - &a2 * &b1;
    if den.is_zero() {
        return None;
    }
    let x = &b1 * &c2 - &b2 * &c1;
    let y = &c1 * &a2 - &c2 * &a1;
    Some([nearest(&x, &den)?, nearest(&y, &den)?])
}

/// A cell being parted: its corners counter-clockwise and, for each corner, the line its side to
/// the next corner lies on.
#[derive(Clone, Debug)]
struct Cell {
    corners: Vec<P>,
    sides: Vec<Side>,
}

/// The corner after `at` of a ring of `n` corners.
fn next(at: usize, n: usize) -> usize {
    at.checked_add(1)
        .and_then(|k| k.checked_rem(n))
        .unwrap_or(0)
}

/// The corner before `at` of a ring of `n` corners.
fn prev(at: usize, n: usize) -> usize {
    at.checked_sub(1).unwrap_or_else(|| n.saturating_sub(1))
}

fn too_far() -> WallError {
    WallError::BadAttached("a corner of the parting is beyond the grid".to_owned())
}

/// `piece` (a strictly convex polygon of grid points, counter-clockwise) parted where `tops` and
/// `bases` reach over it, each part with its base and top: the wall's own (0 and `height`) where
/// nothing reaches, the lowest underside of the tops and the highest top of the bases where they
/// do, a part cut again where two of them cross. With no reach at all, the piece whole.
///
/// # Errors
///
/// [`WallError::AttachedThrough`] where a part's top would be at or below its base at any of its
/// corners, and [`WallError::BadAttached`] for a crossing beyond the grid.
pub fn parts(
    piece: &[P],
    height: i64,
    tops: &[Reach],
    bases: &[Reach],
) -> Result<Vec<Part>, WallError> {
    let mut cells = vec![Cell {
        corners: piece.to_vec(),
        sides: piece
            .iter()
            .enumerate()
            .map(|(at, &from)| {
                Side::Grid(Line {
                    from,
                    to: piece.get(next(at, piece.len())).copied().unwrap_or(from),
                })
            })
            .collect(),
    }];
    for line in cutting_lines(piece, tops.iter().chain(bases))? {
        let line = Side::Grid(line);
        let mut next = Vec::with_capacity(cells.len().saturating_mul(2));
        for cell in cells {
            next.extend(cut(&cell, &line)?);
        }
        cells = next;
    }
    // Where two heights over a cell cross inside it, the cell is cut where they meet, its halves in
    // its place, each line once down a cell's line of halves.
    let mut cells: Vec<(Cell, Vec<[BigInt; 3]>)> =
        cells.into_iter().map(|cell| (cell, Vec::new())).collect();
    let mut at = 0;
    while let Some((cell, used)) = cells.get(at) {
        let inside = inner_point(&cell.corners).ok_or_else(too_far)?;
        let line = match meeting_line(cell, &over(tops, inside)?, used)? {
            Some(line) => Some(line),
            None => meeting_line(cell, &over(bases, inside)?, used)?,
        };
        let Some(line) = line else {
            at = at.saturating_add(1);
            continue;
        };
        let mut used = used.clone();
        used.push(line.clone());
        let halves: Vec<(Cell, Vec<[BigInt; 3]>)> = cut(cell, &Side::Exact(line))?
            .into_iter()
            .map(|half| (half, used.clone()))
            .collect();
        cells.splice(at..=at, halves).for_each(drop);
    }
    let mut parts = Vec::with_capacity(cells.len());
    for (cell, _) in cells {
        let inside = inner_point(&cell.corners).ok_or_else(too_far)?;
        let top = extreme(&over(tops, inside)?, inside, true)?.unwrap_or(Height::Flat(height));
        let base = extreme(&over(bases, inside)?, inside, false)?.unwrap_or(Height::Flat(0));
        for &corner in &cell.corners {
            if top.at(corner).ok_or_else(too_far)? <= base.at(corner).ok_or_else(too_far)? {
                return Err(WallError::AttachedThrough);
            }
        }
        parts.push(Part {
            corners: cell.corners,
            base,
            top,
        });
    }
    Ok(parts)
}

/// The heights of the reaches that cover the point `three_p` (three times over), in their order.
fn over(reaches: &[Reach], three_p: [i128; 2]) -> Result<Vec<Height>, WallError> {
    let mut out = Vec::new();
    for reach in reaches {
        if covers(reach, three_p).ok_or_else(too_far)? {
            out.push(reach.at);
        }
    }
    Ok(out)
}

/// The lowest of `heights` at the point `three_p` (three times over) when `lowest`, else the
/// highest; the first of those that tie. None for no heights.
fn extreme(
    heights: &[Height],
    three_p: [i128; 2],
    lowest: bool,
) -> Result<Option<Height>, WallError> {
    let mut best: Option<(Height, BigRational)> = None;
    for &height in heights {
        let here = height.at_times(three_p, 3).ok_or_else(too_far)?;
        let better = best.as_ref().is_none_or(|(_, so_far)| {
            if lowest {
                here < *so_far
            } else {
                here > *so_far
            }
        });
        if better {
            best = Some((height, here));
        }
    }
    Ok(best.map(|(height, _)| height))
}

/// The first line, by the heights' order, where two of `heights` are the same and that has
/// corners of `cell` strictly on both sides, and is not one of `used`; none when the heights do not
/// cross inside it.
fn meeting_line(
    cell: &Cell,
    heights: &[Height],
    used: &[[BigInt; 3]],
) -> Result<Option<[BigInt; 3]>, WallError> {
    for (k, one) in heights.iter().enumerate() {
        for two in heights.iter().skip(k.saturating_add(1)) {
            let Some(line) = one.meeting(two) else {
                continue;
            };
            if used.contains(&line) {
                continue;
            }
            let side = Side::Exact(line.clone());
            let (mut left, mut right) = (false, false);
            for &corner in &cell.corners {
                match side.side(corner).ok_or_else(too_far)? {
                    1 => left = true,
                    -1 => right = true,
                    _ => {}
                }
            }
            if left && right {
                return Ok(Some(line));
            }
        }
    }
    Ok(None)
}

/// The groups `parts` are united in, each in the order its parts are united: from the least part
/// no group has yet, each next the least part that shares part of a side with one already taken
/// (a length of the same line, and heights that overlap), so each union stays one solid. A part
/// none of a group reaches starts the next.
#[must_use]
pub fn groups(parts: &[Part]) -> Vec<Vec<usize>> {
    let mut taken = vec![false; parts.len()];
    let mut out = Vec::new();
    while let Some(first) = taken.iter().position(|t| !t) {
        if let Some(t) = taken.get_mut(first) {
            *t = true;
        }
        let mut group = vec![first];
        loop {
            let next = (0..parts.len()).find(|&k| {
                !taken.get(k).copied().unwrap_or(true)
                    && group.iter().any(|&g| match (parts.get(g), parts.get(k)) {
                        (Some(a), Some(b)) => touch(a, b),
                        _ => false,
                    })
            });
            let Some(k) = next else {
                break;
            };
            if let Some(t) = taken.get_mut(k) {
                *t = true;
            }
            group.push(k);
        }
        out.push(group);
    }
    out
}

/// Whether two parts share part of a side: a side of each on one line that overlap along it by a
/// length, with heights that overlap somewhere along that length.
fn touch(a: &Part, b: &Part) -> bool {
    let sides = |part: &Part| -> Vec<(P, P)> {
        let n = part.corners.len();
        (0..n)
            .filter_map(|at| Some((*part.corners.get(at)?, *part.corners.get(next(at, n))?)))
            .collect()
    };
    sides(a).iter().any(|&(p, q)| {
        sides(b).iter().any(|&(r, t)| {
            overlap((p, q), (r, t))
                .is_some_and(|(u, v)| heights_meet(a, b, (u, v)).unwrap_or(false))
        })
    })
}

/// Where the segments `p q` and `r t` lie on one line and overlap along it by a length, the ends
/// of that length (each an end of one of them); none where they do not (or a place is beyond the
/// grid, where no part is).
fn overlap((p, q): (P, P), (r, t): (P, P)) -> Option<(P, P)> {
    let d = less(q, p)?;
    if cross(d, less(r, p)?) != 0 || cross(d, less(t, p)?) != 0 {
        return None;
    }
    // Places along d, times |d|^2 over |d|: dot products, exact.
    let at = |x: P| -> Option<i128> {
        let v = less(x, p)?;
        let [vx, vy] = v;
        let [dx, dy] = d;
        i128::from(vx)
            .checked_mul(i128::from(dx))?
            .checked_add(i128::from(vy).checked_mul(i128::from(dy))?)
    };
    let (a0, a1, b0, b1) = (0_i128, at(q)?, at(r)?, at(t)?);
    let ends = [(a0, p), (a1, q), (b0, r), (b1, t)];
    let (lo, hi) = (a0.min(a1).max(b0.min(b1)), a0.max(a1).min(b0.max(b1)));
    if lo >= hi {
        return None;
    }
    let point = |place: i128| {
        ends.iter()
            .find(|(here, _)| *here == place)
            .map(|&(_, x)| x)
    };
    Some((point(lo)?, point(hi)?))
}

/// Whether two parts' heights overlap somewhere along the length from `u` to `v` they share: a
/// place where each one's base is below the other's top. Each height is a plane, so each of the
/// two differences is above zero on one stretch of the length, found exactly.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "exact fractions, which never overflow; the divisor is checked beside it"
)]
fn heights_meet(a: &Part, b: &Part, (u, v): (P, P)) -> Option<bool> {
    // The stretch (from, to) of 0..1 along u -> v where `top` stands above `base`.
    let above = |top: Height, base: Height| -> Option<(BigRational, BigRational)> {
        let zero = BigRational::zero();
        let one = BigRational::from_integer(BigInt::from(1));
        let start = top.at(u)? - base.at(u)?;
        let end = top.at(v)? - base.at(v)?;
        let positive = |x: &BigRational| x > &zero;
        Some(match (positive(&start), positive(&end)) {
            (true, true) => (zero, one),
            (false, false) => (zero.clone(), zero),
            (first, _) => {
                let fall = &start - &end;
                if fall.is_zero() {
                    return None;
                }
                let s = start / fall;
                if first { (zero, s) } else { (s, one) }
            }
        })
    };
    let (lo1, hi1) = above(b.top, a.base)?;
    let (lo2, hi2) = above(a.top, b.base)?;
    let (lo, hi) = (lo1.max(lo2), hi1.min(hi2));
    Some(lo < hi)
}

/// The lines that part `piece`: every reach edge whose segment meets the inside of the piece and
/// whose line has corners of the piece on both sides, in the order of their corners, each line
/// once.
fn cutting_lines<'r>(
    piece: &[P],
    reaches: impl Iterator<Item = &'r Reach>,
) -> Result<Vec<Line>, WallError> {
    let mut edges = Vec::new();
    for reach in reaches {
        for ring in std::iter::once(&reach.outer).chain(&reach.holes) {
            for (at, &a) in ring.iter().enumerate() {
                let b = ring.get(next(at, ring.len())).copied().unwrap_or(a);
                if a == b {
                    continue;
                }
                let line = if a < b {
                    Line { from: a, to: b }
                } else {
                    Line { from: b, to: a }
                };
                if parts_piece(piece, line).ok_or_else(too_far)? {
                    edges.push(line);
                }
            }
        }
    }
    edges.sort_unstable_by_key(|line| (line.from, line.to));
    edges.dedup();
    let mut lines: Vec<Line> = Vec::with_capacity(edges.len());
    for edge in edges {
        let mut known = false;
        for line in &lines {
            known |= line.holds(edge).ok_or_else(too_far)?;
        }
        if !known {
            lines.push(edge);
        }
    }
    Ok(lines)
}

/// Whether the segment `line` meets the inside of the convex `piece` and its line has corners of
/// the piece strictly on both sides: no side of the piece has both of the segment's ends on its
/// outer side or on it (the separating sides of a convex polygon and a segment), and the line
/// separates two corners.
fn parts_piece(piece: &[P], line: Line) -> Option<bool> {
    let (mut left, mut right) = (false, false);
    for &corner in piece {
        match line.side(corner)? {
            1 => left = true,
            -1 => right = true,
            _ => {}
        }
    }
    if !(left && right) {
        return Some(false);
    }
    for (at, &from) in piece.iter().enumerate() {
        let to = *piece.get(next(at, piece.len()))?;
        let side = Line { from, to };
        // Inside a counter-clockwise polygon is to the left of each side.
        if side.side(line.from)? <= 0 && side.side(line.to)? <= 0 {
            return Some(false);
        }
    }
    Some(true)
}

/// `cell` cut along `line`: the two cells either side, or the cell itself when the line does not
/// have corners of it strictly on both sides. A corner on the line goes to both; a new corner is
/// where the line crosses the side's own line, rounded once. Cells that rounding leaves with no
/// area are dropped.
fn cut(cell: &Cell, line: &Side) -> Result<Vec<Cell>, WallError> {
    let n = cell.corners.len();
    let mut sides_of = Vec::with_capacity(n);
    for &corner in &cell.corners {
        sides_of.push(line.side(corner).ok_or_else(too_far)?);
    }
    if !(sides_of.contains(&1) && sides_of.contains(&-1)) {
        return Ok(vec![cell.clone()]);
    }
    let mut halves = [
        Cell {
            corners: Vec::new(),
            sides: Vec::new(),
        },
        Cell {
            corners: Vec::new(),
            sides: Vec::new(),
        },
    ];
    for at in 0..n {
        let after = next(at, n);
        let (Some(&p), Some(&s), Some(&t), Some(on)) = (
            cell.corners.get(at),
            sides_of.get(at),
            sides_of.get(after),
            cell.sides.get(at),
        ) else {
            return Err(too_far());
        };
        let crossed = if s != 0 && t != 0 && s != t {
            Some(crossing(on, line).ok_or_else(too_far)?)
        } else {
            None
        };
        for (half, keep) in halves.iter_mut().zip([1, -1]) {
            if s == keep || s == 0 {
                half.corners.push(p);
                // The side from p runs on along the cell's side unless p is on the line and the
                // next corner is on the far side: then the half's side from p is the line itself.
                half.sides.push(if s == 0 && t != 0 && t != keep {
                    line.clone()
                } else {
                    on.clone()
                });
            }
            if let Some(crossing) = crossed {
                if s == keep {
                    // Leaving this half: the side from the crossing runs along the line.
                    half.corners.push(crossing);
                    half.sides.push(line.clone());
                } else {
                    // Entering this half: the side from the crossing runs on along the cell's side.
                    half.corners.push(crossing);
                    half.sides.push(on.clone());
                }
            }
        }
    }
    let mut cells = Vec::with_capacity(2);
    for half in halves {
        if let Some(clean) = cleaned(half)? {
            cells.push(clean);
        }
    }
    Ok(cells)
}

/// `cell` with each corner that repeats the one before it, or lies on the line between its
/// neighbours, taken out; `None` when it has no area left.
fn cleaned(mut cell: Cell) -> Result<Option<Cell>, WallError> {
    loop {
        let n = cell.corners.len();
        if n < 3 {
            return Ok(None);
        }
        let mut drop = None;
        for at in 0..n {
            let (Some(&prev), Some(&here), Some(&next)) = (
                cell.corners.get(prev(at, n)),
                cell.corners.get(at),
                cell.corners.get(next(at, n)),
            ) else {
                return Err(too_far());
            };
            let (Some(a), Some(b)) = (less(here, prev), less(next, here)) else {
                return Err(too_far());
            };
            if here == prev || cross(a, b) == 0 {
                drop = Some(at);
                break;
            }
        }
        let Some(at) = drop else {
            break;
        };
        // The side into the dropped corner runs on to the next one.
        cell.corners.remove(at);
        cell.sides.remove(at);
    }
    let area = twice_area(&cell.corners).ok_or_else(too_far)?;
    Ok((area > 0).then_some(cell))
}

/// A point strictly inside a convex polygon of at least three corners with an area, three times
/// over (so it is whole): the sum of its first three corners that turn, whose triangle lies inside
/// it.
fn inner_point(corners: &[P]) -> Option<[i128; 2]> {
    let n = corners.len();
    for at in 0..n {
        let (a, b, c) = (
            *corners.get(at)?,
            *corners.get(next(at, n))?,
            *corners.get(next(next(at, n), n))?,
        );
        if cross(less(b, a)?, less(c, b)?) > 0 {
            let sum = |i: usize| -> Option<i128> {
                [a, b, c].iter().try_fold(0_i128, |total, p| {
                    total.checked_add(i128::from(p.get(i).copied().unwrap_or_default()))
                })
            };
            return Some([sum(0)?, sum(1)?]);
        }
    }
    None
}

/// Whether `reach` covers the point `three_p` (a point three times over): inside its outline and
/// in none of its holes.
fn covers(reach: &Reach, three_p: [i128; 2]) -> Option<bool> {
    if !inside(&reach.outer, three_p)? {
        return Some(false);
    }
    for hole in &reach.holes {
        if inside(hole, three_p)? {
            return Some(false);
        }
    }
    Some(true)
}

/// Whether the ring holds the point `three_p` (three times over), by the crossings of a ray to
/// the right, each side counted from its lower end up to but not its upper. The point is never on
/// a side: every side through the piece cut it.
fn inside(ring: &[P], three_p: [i128; 2]) -> Option<bool> {
    let [px, py] = three_p;
    let three = |v: i64| i128::from(v).checked_mul(3);
    let mut odd = false;
    for (at, &[ax, ay]) in ring.iter().enumerate() {
        let &[bx, by] = ring.get(next(at, ring.len()))?;
        let (ax, ay, bx, by) = (three(ax)?, three(ay)?, three(bx)?, three(by)?);
        if (ay > py) != (by > py) {
            // Where the side crosses the ray's height, against the point: the sign of
            // (x_cross - px) * (by - ay), turned to be positive upward. Each factor is under
            // 2^43, so each product is under 2^86.
            let lhs = bx
                .checked_sub(ax)?
                .checked_mul(py.checked_sub(ay)?)?
                .checked_sub(px.checked_sub(ax)?.checked_mul(by.checked_sub(ay)?)?)?;
            let right_of_point = if by > ay { lhs > 0 } else { lhs < 0 };
            if right_of_point {
                odd = !odd;
            }
        }
    }
    Some(odd)
}

#[cfg(test)]
#[allow(
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "tests, on small known numbers"
)]
mod tests {
    use super::*;
    use serde_json::json;

    const MM: i64 = 6400;

    fn mm(x: i64, y: i64) -> P {
        [x * MM, y * MM]
    }

    fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Vec<P> {
        vec![mm(x0, y0), mm(x1, y0), mm(x1, y1), mm(x0, y1)]
    }

    fn reach(outer: Vec<P>, at_mm: i64) -> Reach {
        Reach {
            outer,
            holes: Vec::new(),
            at: Height::Flat(at_mm * MM),
        }
    }

    fn mm3(x: i64, y: i64, z: i64) -> [i64; 3] {
        [x * MM, y * MM, z * MM]
    }

    /// A flat height in millimetres.
    fn flat_mm(height: Height) -> i64 {
        height.flat().unwrap() / MM
    }

    /// The parts as (lowest x, highest x, base, top) in millimetres, sorted.
    fn spans(parts: &[Part]) -> Vec<(i64, i64, i64, i64)> {
        let mut out: Vec<_> = parts
            .iter()
            .map(|part| {
                let xs = part.corners.iter().map(|p| p[0]);
                (
                    xs.clone().min().unwrap() / MM,
                    xs.max().unwrap() / MM,
                    flat_mm(part.base),
                    flat_mm(part.top),
                )
            })
            .collect();
        out.sort_unstable();
        out
    }

    #[test]
    fn the_stored_spelling() {
        let mut attached = Attached::default();
        assert_eq!(attached.to_json(), None);
        assert_eq!(Attached::of(None).unwrap(), attached);
        attached.top.insert("floor-b".to_owned());
        attached.top.insert("floor-a".to_owned());
        let stored = attached.to_json().unwrap();
        assert_eq!(stored, json!({"top": ["floor-a", "floor-b"]}));
        assert_eq!(Attached::of(Some(&stored)).unwrap(), attached);
        attached.base.insert("slab".to_owned());
        let both = attached.to_json().unwrap();
        assert_eq!(
            serde_json::to_string(&both).unwrap(),
            r#"{"base":["slab"],"top":["floor-a","floor-b"]}"#
        );
        for bad in [
            json!({}),
            json!({"top": []}),
            json!({"side": ["a"]}),
            json!({"top": ["b", "a"]}),
            json!({"top": ["a", "a"]}),
            json!({"top": [""]}),
            json!({"top": [1]}),
            json!({"top": "a"}),
            json!(["a"]),
        ] {
            assert!(
                matches!(Attached::of(Some(&bad)), Err(WallError::BadAttached(_))),
                "{bad} is refused"
            );
        }
    }

    // The other program's cases, read 12 Dec 2026: a 100 mm wall from x 0 to 6000 (its faces at
    // y -50 and 50), 4000 high, under floors 1000 to 4000 along it.

    #[test]
    fn a_top_attached_under_a_floor_is_cut_down_there_and_raised_where_the_floor_is_higher() {
        let wall = rect(0, -50, 6000, 50);
        let floor = rect(1000, -1000, 4000, 1000);
        let down = parts(&wall, 4000 * MM, &[reach(floor.clone(), 2850)], &[]).unwrap();
        assert_eq!(
            spans(&down),
            [
                (0, 1000, 0, 4000),
                (1000, 4000, 0, 2850),
                (4000, 6000, 0, 4000)
            ]
        );
        let up = parts(&wall, 4000 * MM, &[reach(floor, 4850)], &[]).unwrap();
        assert_eq!(
            spans(&up),
            [
                (0, 1000, 0, 4000),
                (1000, 4000, 0, 4850),
                (4000, 6000, 0, 4000)
            ]
        );
    }

    #[test]
    fn an_edge_at_an_angle_parts_the_wall_at_that_angle() {
        // The floor's edge from (4000, -1000) to (3000, 1000) crosses the face y = 50 at x = 3475
        // and the face y = -50 at x = 3525, as the other program's notch stands.
        let wall = rect(0, -50, 6000, 50);
        let floor = vec![
            mm(1000, -1000),
            mm(4000, -1000),
            mm(3000, 1000),
            mm(1000, 1000),
        ];
        let got = parts(&wall, 4000 * MM, &[reach(floor, 2850)], &[]).unwrap();
        let notch = got
            .iter()
            .find(|part| part.top == Height::Flat(2850 * MM))
            .unwrap();
        assert!(notch.corners.contains(&mm(3475, 50)), "{:?}", notch.corners);
        assert!(
            notch.corners.contains(&mm(3525, -50)),
            "{:?}",
            notch.corners
        );
        let beyond: Vec<_> = got
            .iter()
            .filter(|part| part.top == Height::Flat(4000 * MM))
            .collect();
        assert!(
            beyond
                .iter()
                .any(|part| part.corners.contains(&mm(3475, 50)))
        );
        let total: i128 = got
            .iter()
            .map(|part| twice_area(&part.corners).unwrap())
            .sum();
        assert_eq!(
            total,
            twice_area(&wall).unwrap(),
            "the parts tile the piece"
        );
    }

    #[test]
    fn overlapping_tops_take_the_lowest_underside_and_bases_the_highest_top() {
        let wall = rect(0, -50, 6000, 50);
        let first = reach(rect(1000, -1000, 4000, 1000), 2850);
        let lower = reach(rect(2500, -1000, 5000, 1000), 2350);
        let got = parts(&wall, 4000 * MM, &[first.clone(), lower], &[]).unwrap();
        assert_eq!(
            spans(&got),
            [
                (0, 1000, 0, 4000),
                (1000, 2500, 0, 2850),
                (2500, 4000, 0, 2350),
                (4000, 5000, 0, 2350),
                (5000, 6000, 0, 4000)
            ]
        );
        let higher = reach(rect(2500, -1000, 5000, 1000), 3350);
        let got = parts(&wall, 4000 * MM, &[first, higher], &[]).unwrap();
        assert!(spans(&got).contains(&(2500, 4000, 0, 2850)));
        assert!(spans(&got).contains(&(4000, 5000, 0, 3350)));
        let slab = reach(rect(1000, -1000, 4000, 1000), 500);
        let deeper = reach(rect(2500, -1000, 5000, 1000), 300);
        let got = parts(&wall, 4000 * MM, &[], &[slab, deeper]).unwrap();
        assert!(spans(&got).contains(&(2500, 4000, 500, 4000)));
        assert!(spans(&got).contains(&(4000, 5000, 300, 4000)));
    }

    #[test]
    fn a_base_attached_rises_to_the_floors_top() {
        let wall = rect(0, -50, 6000, 50);
        let got = parts(
            &wall,
            4000 * MM,
            &[],
            &[reach(rect(1000, -1000, 4000, 1000), 500)],
        )
        .unwrap();
        assert_eq!(
            spans(&got),
            [
                (0, 1000, 0, 4000),
                (1000, 4000, 500, 4000),
                (4000, 6000, 0, 4000)
            ]
        );
    }

    #[test]
    fn a_floor_edge_along_the_wall_inside_its_thickness_parts_it_lengthwise() {
        // A floor drawn to the middle of the wall: the half under it is attached, the other not.
        let wall = rect(0, -50, 6000, 50);
        let floor = rect(-1000, 0, 7000, 2000);
        let got = parts(&wall, 4000 * MM, &[reach(floor, 2850)], &[]).unwrap();
        let mut halves: Vec<_> = got
            .iter()
            .map(|part| {
                let ys = part.corners.iter().map(|p| p[1]);
                (
                    ys.clone().min().unwrap() / MM,
                    ys.max().unwrap() / MM,
                    flat_mm(part.top),
                )
            })
            .collect();
        halves.sort_unstable();
        assert_eq!(halves, [(-50, 0, 4000), (0, 50, 2850)]);
    }

    #[test]
    fn a_hole_in_the_floor_leaves_the_wall_its_own_top_there() {
        let wall = rect(0, -50, 6000, 50);
        let mut floor = reach(rect(1000, -1000, 5000, 1000), 2850);
        floor.holes.push(rect(2000, -500, 3000, 500));
        let got = parts(&wall, 4000 * MM, &[floor], &[]).unwrap();
        assert_eq!(
            spans(&got),
            [
                (0, 1000, 0, 4000),
                (1000, 2000, 0, 2850),
                (2000, 3000, 0, 4000),
                (3000, 5000, 0, 2850),
                (5000, 6000, 0, 4000)
            ]
        );
    }

    #[test]
    fn a_floor_that_only_touches_or_misses_the_wall_does_not_part_it() {
        let wall = rect(0, -50, 6000, 50);
        let touching = reach(rect(1000, 50, 4000, 1000), 2850);
        let away = reach(rect(1000, 500, 4000, 1000), 2850);
        for floor in [touching, away] {
            let got = parts(&wall, 4000 * MM, &[floor], &[]).unwrap();
            assert_eq!(spans(&got), [(0, 6000, 0, 4000)]);
            assert_eq!(got[0].corners, wall);
        }
        let whole = parts(
            &wall,
            4000 * MM,
            &[reach(rect(-10, -100, 7000, 100), 2850)],
            &[],
        )
        .unwrap();
        assert_eq!(spans(&whole), [(0, 6000, 0, 2850)]);
    }

    #[test]
    fn a_top_at_or_below_the_base_is_refused() {
        let wall = rect(0, -50, 6000, 50);
        for at in [0, -650] {
            assert_eq!(
                parts(
                    &wall,
                    4000 * MM,
                    &[reach(rect(1000, -1000, 4000, 1000), at)],
                    &[]
                ),
                Err(WallError::AttachedThrough)
            );
        }
        let base = reach(rect(1000, -1000, 4000, 1000), 4000);
        assert_eq!(
            parts(&wall, 4000 * MM, &[], &[base]),
            Err(WallError::AttachedThrough)
        );
    }

    #[test]
    fn two_layers_that_share_a_face_part_it_at_the_same_corners() {
        // A wall at an angle, its two layers sharing the face through (0, 0) and (5000, 3000),
        // under a floor edge at another angle: each layer's corner on the shared face is the same
        // rounded crossing.
        let outer = vec![mm(0, 0), mm(5000, 3000), mm(4970, 3050), mm(-30, 50)];
        let inner = vec![mm(30, -50), mm(5030, 2950), mm(5000, 3000), mm(0, 0)];
        let floor = reach(
            vec![
                mm(2000, -500),
                mm(9000, -500),
                mm(9000, 9000),
                mm(2600, 9000),
            ],
            2850,
        );
        let a = parts(&outer, 4000 * MM, std::slice::from_ref(&floor), &[]).unwrap();
        let b = parts(&inner, 4000 * MM, &[floor], &[]).unwrap();
        let on_face = |parts: &[Part]| -> BTreeSet<P> {
            let face = Line {
                from: mm(0, 0),
                to: mm(5000, 3000),
            };
            parts
                .iter()
                .flat_map(|part| part.corners.clone())
                .filter(|&p| {
                    face.side(p) == Some(0)
                        || (p != mm(0, 0) && p != mm(5000, 3000) && near_face(p))
                })
                .collect()
        };
        let shared_a = on_face(&a);
        let shared_b = on_face(&b);
        assert!(!shared_a.is_empty());
        assert_eq!(shared_a, shared_b);
    }

    #[test]
    fn parts_are_united_in_groups_that_share_a_side() {
        let wall = rect(0, -50, 6000, 50);
        let got = parts(
            &wall,
            4000 * MM,
            &[reach(rect(1000, -1000, 4000, 1000), 2850)],
            &[],
        )
        .unwrap();
        let all = groups(&got);
        assert_eq!(
            all.len(),
            1,
            "the three parts of a notched wall are one group"
        );
        let group = &all[0];
        assert_eq!(group.len(), 3);
        for (at, &k) in group.iter().enumerate().skip(1) {
            assert!(
                group[..at].iter().any(|&g| touch(&got[g], &got[k])),
                "part {k} touches one before it"
            );
        }
        let flat = |base: i64, top: i64| (Height::Flat(base), Height::Flat(top));
        let part = |corners: Vec<P>, (base, top): (Height, Height)| Part { corners, base, top };
        let apart = vec![
            part(rect(0, -50, 1000, 50), flat(0, 4000)),
            part(rect(2000, -50, 3000, 50), flat(0, 4000)),
            part(rect(1000, -50, 2000, 50), flat(4000, 5000)),
        ];
        assert_eq!(groups(&apart), [vec![0], vec![1], vec![2]]);
        // Sloped parts side by side, sharing the side at x 1000: the left one's base and top fall
        // across the wall (from 1500 and 2000 at y -50 to -500 and 0 at y 50), the right one is
        // 1000 to 1500; they overlap across the middle of the shared side only.
        let rising =
            Height::plane([mm3(0, -50, 2000), mm3(100, -50, 2000), mm3(0, 50, 0)]).unwrap();
        let low =
            Height::plane([mm3(0, -50, 1500), mm3(100, -50, 1500), mm3(0, 50, -500)]).unwrap();
        let crossing = vec![
            part(rect(0, -50, 1000, 50), (low, rising)),
            part(rect(1000, -50, 2000, 50), flat(1000 * MM, 1500 * MM)),
        ];
        assert_eq!(groups(&crossing), [vec![0, 1]]);
        // The same, its heights wholly below the other's base along the shared side: apart.
        let under = Height::plane([mm3(0, -50, 900), mm3(100, -50, 900), mm3(0, 50, 100)]).unwrap();
        let beneath = Height::plane([mm3(0, -50, 0), mm3(100, -50, 0), mm3(0, 50, -800)]).unwrap();
        let below = vec![
            part(rect(0, -50, 1000, 50), (beneath, under)),
            part(rect(1000, -50, 2000, 50), flat(1000 * MM, 1500 * MM)),
        ];
        assert_eq!(groups(&below), [vec![0], vec![1]]);
    }

    // The other program's case, read 12 Dec 2026, with a slope of 1 in 2 in place of its 30
    // degrees (so the test's heights are whole): a roof's underside rising from z 3000 at y -7000.
    fn roof() -> Height {
        Height::plane([
            mm3(0, -7000, 3000),
            mm3(6000, -7000, 3000),
            mm3(0, -5000, 4000),
        ])
        .unwrap()
    }

    fn roof_reach(outer: Vec<P>) -> Reach {
        Reach {
            outer,
            holes: Vec::new(),
            at: roof(),
        }
    }

    #[test]
    fn three_corners_in_line_move_the_triangles_to_another_corner() {
        // Corners 0, 1 and 2 are in line along y = 0, so one triangle from corner 0 has no area;
        // every one from corner 1 has.
        let part = |corners: Vec<P>| Part {
            corners,
            base: Height::Flat(0),
            top: Height::Flat(1),
        };
        assert_eq!(part(vec![[0, 0], [10, 0], [10, 4], [0, 4]]).apex(), Some(0));
        assert_eq!(
            part(vec![[0, 0], [5, 0], [10, 0], [10, 4], [0, 4]]).apex(),
            Some(1)
        );
        assert_eq!(part(vec![[0, 0], [5, 0], [10, 0]]).apex(), None);
    }

    #[test]
    fn a_parts_volume_is_its_rounded_corners_solid_six_times_over() {
        let corners = vec![[0, 0], [10, 0], [10, 4], [0, 4]];
        // A box 10 by 4 by 7, from 3 to 10.
        let flat = Part {
            corners: corners.clone(),
            base: Height::Flat(3),
            top: Height::Flat(10),
        };
        assert_eq!(flat.six_volume(), Some(6 * 40 * 7));
        // z = 20 + x over it, from 3: rises 17 to 27, 22 on average.
        let sloped = Part {
            corners: corners.clone(),
            base: Height::Flat(3),
            top: Height::plane([[0, 0, 20], [10, 0, 30], [0, 10, 20]]).unwrap(),
        };
        assert_eq!(sloped.six_volume(), Some(6 * 40 * 22));
        // z = 30 + x / 3 + y / 3 rounds to 30, 33, 35 and 31 at its corners, off one plane: the
        // triangles from corner 0 hold 20 × (30 + 33 + 35) and 20 × (30 + 35 + 31), twice over.
        let off = Part {
            corners,
            base: Height::Flat(0),
            top: Height::plane([[0, 0, 30], [3, 0, 31], [0, 3, 31]]).unwrap(),
        };
        assert_eq!(
            off.six_volume(),
            Some(40 * (30 + 33 + 35) + 40 * (30 + 35 + 31))
        );
    }

    #[test]
    fn a_parts_corners_take_its_heights_there_and_it_is_a_prism_only_when_both_are_flat() {
        // A top rising 1 in 1 toward +x: z = 20 + x.
        let slope = Height::plane([[0, 0, 20], [10, 0, 30], [0, 10, 20]]).unwrap();
        let part = Part {
            corners: vec![[0, 0], [10, 0], [10, 4]],
            base: Height::Flat(3),
            top: slope,
        };
        assert_eq!(part.bases(), Some(vec![3, 3, 3]));
        assert_eq!(part.tops(), Some(vec![20, 30, 30]));
        assert!(!part.is_flat());
        assert!(
            Part {
                top: Height::Flat(20),
                ..part.clone()
            }
            .is_flat()
        );
        assert!(
            !Part {
                base: slope,
                top: Height::Flat(40),
                ..part
            }
            .is_flat()
        );
    }

    #[test]
    fn a_top_under_a_sloped_roof_is_one_plane_across_the_wall_and_along_it() {
        // Along the eave: its top slopes across its thickness, 3587.5 on its outer face and
        // 3637.5 on its inner face.
        let along = rect(0, -5825, 6000, -5725);
        let got = parts(
            &along,
            4000 * MM,
            &[roof_reach(rect(-500, -7000, 8000, -4500))],
            &[],
        )
        .unwrap();
        assert_eq!(got.len(), 1);
        let top = got[0].top;
        assert_eq!(top, roof());
        assert_eq!(got[0].base, Height::Flat(0));
        for (x, y, z) in [
            (0, -5825, 3587),
            (6000, -5825, 3587),
            (6000, -5725, 3637),
            (0, -5725, 3637),
        ] {
            assert_eq!(top.corner(mm(x, y)), Some(z * MM + MM / 2), "at {x}, {y}");
        }
        // Across the eave: its top slopes along its length, 3100 to 4150.
        let across = rect(7450, -6800, 7550, -4700);
        let got = parts(
            &across,
            4000 * MM,
            &[roof_reach(rect(-500, -7000, 8000, -4500))],
            &[],
        )
        .unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].top.corner(mm(7450, -6800)), Some(3100 * MM));
        assert_eq!(got[0].top.corner(mm(7550, -4700)), Some(4150 * MM));
    }

    #[test]
    fn a_roof_over_part_of_a_wall_parts_it_at_its_edge() {
        let wall = rect(0, -5825, 6000, -5725);
        let got = parts(
            &wall,
            4000 * MM,
            &[roof_reach(rect(1000, -7000, 4000, -4500))],
            &[],
        )
        .unwrap();
        assert_eq!(got.len(), 3);
        let under: Vec<_> = got.iter().filter(|part| part.top == roof()).collect();
        assert_eq!(under.len(), 1);
        assert!(
            under[0].corners.contains(&mm(1000, -5825))
                && under[0].corners.contains(&mm(4000, -5725))
        );
        assert_eq!(
            got.iter()
                .filter(|part| part.top == Height::Flat(4000 * MM))
                .count(),
            2
        );
        assert_eq!(groups(&got).len(), 1, "the parts stay one solid");
    }

    #[test]
    fn two_sloped_tops_that_cross_take_the_lower_each_side_of_where_they_meet() {
        // A wall along y from 0 to 6000 under two roofs over all of it: one rising from 1000 at
        // y 0, one falling from 4000; they meet at y 3000, z 2500.
        let wall = rect(-50, 0, 50, 6000);
        let up = Height::plane([mm3(0, 0, 1000), mm3(100, 0, 1000), mm3(0, 6000, 4000)]).unwrap();
        let down = Height::plane([mm3(0, 0, 4000), mm3(100, 0, 4000), mm3(0, 6000, 1000)]).unwrap();
        let cover = |at: Height| Reach {
            outer: rect(-1000, -1000, 1000, 7000),
            holes: Vec::new(),
            at,
        };
        let got = parts(&wall, 4000 * MM, &[cover(up), cover(down)], &[]).unwrap();
        assert_eq!(got.len(), 2);
        let first = got.iter().find(|part| part.top == up).unwrap();
        let second = got.iter().find(|part| part.top == down).unwrap();
        assert!(first.corners.iter().all(|p| p[1] <= 3000 * MM));
        assert!(second.corners.iter().all(|p| p[1] >= 3000 * MM));
        assert!(first.corners.contains(&mm(50, 3000)) && second.corners.contains(&mm(-50, 3000)));
        assert_eq!(first.top.corner(mm(50, 3000)), Some(2500 * MM));
        // A flat floor's underside at 2000 under the same rising roof: the roof up to y 2000.
        let floor = cover(Height::Flat(2000 * MM));
        let got = parts(&wall, 4000 * MM, &[cover(up), floor], &[]).unwrap();
        assert_eq!(got.len(), 2);
        let sloped = got.iter().find(|part| part.top == up).unwrap();
        assert!(sloped.corners.iter().all(|p| p[1] <= 2000 * MM));
        // Two bases the same way: the higher each side.
        let got = parts(&wall, 9000 * MM, &[], &[cover(up), cover(down)]).unwrap();
        let low = got.iter().find(|part| part.base == down).unwrap();
        assert!(low.corners.iter().all(|p| p[1] <= 3000 * MM));
    }

    #[test]
    fn a_sloped_top_that_meets_the_base_anywhere_is_refused() {
        // From -1000 at y 0 to 5000 at y 6000: below the base for the first 1000.
        let wall = rect(-50, 0, 50, 6000);
        let steep =
            Height::plane([mm3(0, 0, -1000), mm3(100, 0, -1000), mm3(0, 6000, 5000)]).unwrap();
        let cover = Reach {
            outer: rect(-1000, -1000, 1000, 7000),
            holes: Vec::new(),
            at: steep,
        };
        assert_eq!(
            parts(&wall, 4000 * MM, &[cover], &[]),
            Err(WallError::AttachedThrough)
        );
        // A sloped base over the wall's own top anywhere is refused too.
        let rising = Height::plane([mm3(0, 0, 0), mm3(100, 0, 0), mm3(0, 6000, 4500)]).unwrap();
        let slab = Reach {
            outer: rect(-1000, -1000, 1000, 7000),
            holes: Vec::new(),
            at: rising,
        };
        assert_eq!(
            parts(&wall, 4000 * MM, &[], &[slab]),
            Err(WallError::AttachedThrough)
        );
    }

    /// Within a step or two of the face through (0, 0) and (5000, 3000) mm, and between its ends.
    fn near_face(p: P) -> bool {
        let d = mm(5000, 3000);
        let c = cross(d, p).abs();
        // |cross| / |d| under 2 steps: c^2 < 4 * |d|^2.
        let dd = i128::from(d[0]) * i128::from(d[0]) + i128::from(d[1]) * i128::from(d[1]);
        c.checked_mul(c).is_some_and(|cc| cc < 4 * dd) && p[0] > 0 && p[0] < d[0]
    }
}
