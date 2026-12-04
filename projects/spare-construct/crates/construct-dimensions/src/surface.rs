//! The top face of what a spot stands on (CON-A9-F1-P2): a host's flat pieces, each an outline in
//! plan and the plane it lies in, and the exact height of the face over a point.
//!
//! A floor, a roof or a stair (and the site, job 14.16, when it comes) answers a spot with its top
//! face as [`Patch`]es: a flat floor one patch, a floor sloped by its arrow one tilted patch, a
//! shape-edited floor or roof one patch for each triangle, a roof one for each flat piece of each
//! plane, a stair one for each landing and one for each tread (each face of a run's lofted side
//! that is not upright). Every corner is a point of the kernel's grid and every plane goes through
//! whole steps, so the height over a point of the plan is a fraction of whole numbers, worked out
//! exactly ([`Top::height_at`]); it is rounded once, to the nearest step, a half up, only where a
//! [`Length`] has to be given ([`nearest`]), and the answer says whether that is the true height.
//!
//! Where pieces lie over one another in plan (a stair that passes over itself, a run reaching
//! under its landing), the face a spot reads is the highest over the point: the top as seen from
//! above. Where a spot is put in a section or an elevation, the point it stands on is found along
//! the way the view looks ([`Top::first_along`]): the first point of the grid behind the place
//! clicked that is over the host, exactly.
//!
//! Depends on construct-params (lengths and the exact fraction), construct-grids (the grid's limit)
//! and num-bigint. The same rule of whether a point is over an outline is construct-detailing's
//! (`polygon_covers`); it is not shared because construct-detailing depends on crates above this
//! one. Nothing here is interim.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "big integers and fractions cannot overflow; every conversion back is checked"
)]

use crate::error::DimensionError;
use crate::exact::Frac;
use construct_grids::LIMIT;
use construct_params::Length;
use num_bigint::BigInt;

fn big(value: impl Into<BigInt>) -> BigInt {
    value.into()
}

fn in_grid(value: i64) -> bool {
    value.unsigned_abs() <= LIMIT.steps().unsigned_abs()
}

fn out_of_grid() -> DimensionError {
    DimensionError::OutOfRange("a corner of the face is beyond the kernel's grid".to_owned())
}

/// The way along a grid axis a section or an elevation looks, in plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Heading {
    /// Toward `+x`.
    PlusX,
    /// Toward `-x`.
    MinusX,
    /// Toward `+y`.
    PlusY,
    /// Toward `-y`.
    MinusY,
}

impl Heading {
    /// One step that way.
    #[must_use]
    pub const fn step(self) -> [i64; 2] {
        match self {
            Self::PlusX => [1, 0],
            Self::MinusX => [-1, 0],
            Self::PlusY => [0, 1],
            Self::MinusY => [0, -1],
        }
    }

    /// The heading of a vector along a grid axis; `None` for a zero vector or one off the axes.
    #[must_use]
    pub const fn of(v: [i64; 2]) -> Option<Self> {
        match (v[0].signum(), v[1].signum()) {
            (1, 0) => Some(Self::PlusX),
            (-1, 0) => Some(Self::MinusX),
            (0, 1) => Some(Self::PlusY),
            (0, -1) => Some(Self::MinusY),
            _ => None,
        }
    }
}

/// One flat piece of a host's top face: its outline in plan (any simple polygon, either way
/// round), the holes in it, and the plane it lies in, which is not upright.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Patch {
    outer: Vec<[i64; 2]>,
    holes: Vec<Vec<[i64; 2]>>,
    through: [i64; 3],
    normal: [i128; 3],
}

impl Patch {
    /// A level patch at height `z` (steps above the host's own zero).
    ///
    /// # Errors
    /// [`DimensionError::OutOfRange`] for a corner or a height beyond the kernel's grid, or an
    /// outline of fewer than three corners.
    pub fn level(
        outer: Vec<[i64; 2]>,
        holes: Vec<Vec<[i64; 2]>>,
        z: i64,
    ) -> Result<Self, DimensionError> {
        let at = outer.first().copied().unwrap_or([0, 0]);
        Self::plane(outer, holes, [at[0], at[1], z], [0, 0, 1])
    }

    /// A patch in the plane through `through` square to `normal`.
    ///
    /// # Errors
    /// [`DimensionError::OutOfRange`] for a corner, the point or a height beyond the kernel's
    /// grid, an outline of fewer than three corners, or a plane that is upright (its normal has
    /// no height), which has no one height over a point.
    pub fn plane(
        outer: Vec<[i64; 2]>,
        holes: Vec<Vec<[i64; 2]>>,
        through: [i64; 3],
        normal: [i128; 3],
    ) -> Result<Self, DimensionError> {
        if outer.len() < 3 || holes.iter().any(|hole| hole.len() < 3) {
            return Err(DimensionError::OutOfRange(
                "a piece of the face has fewer than three corners".to_owned(),
            ));
        }
        let corners_fit = outer
            .iter()
            .chain(holes.iter().flatten())
            .all(|c| in_grid(c[0]) && in_grid(c[1]));
        if !corners_fit || !through.iter().all(|v| in_grid(*v)) {
            return Err(out_of_grid());
        }
        if normal[2] == 0 {
            return Err(DimensionError::OutOfRange(
                "a piece of the face stands upright, so it has no one height over a point"
                    .to_owned(),
            ));
        }
        Ok(Self {
            outer,
            holes,
            through,
            normal,
        })
    }

    /// The patch whose outline is `corners` in plan, in the plane through the first three of them
    /// that are not on one line. `None` when they are all on one line, or that plane is upright
    /// (an upright face of a run, a riser: no point is over it).
    ///
    /// # Errors
    /// [`DimensionError::OutOfRange`] for a corner beyond the kernel's grid.
    pub fn of_corners(corners: &[[i64; 3]]) -> Result<Option<Self>, DimensionError> {
        if !corners.iter().flatten().all(|v| in_grid(*v)) {
            return Err(out_of_grid());
        }
        let Some(&origin) = corners.first() else {
            return Ok(None);
        };
        for (i, along) in corners.iter().enumerate().skip(1) {
            for across in corners.iter().skip(i.saturating_add(1)) {
                let normal = cross(origin, *along, *across);
                if normal == [0, 0, 0] {
                    continue;
                }
                if normal[2] == 0 {
                    return Ok(None);
                }
                let outer = corners.iter().map(|c| [c[0], c[1]]).collect();
                return Self::plane(outer, Vec::new(), origin, normal).map(Some);
            }
        }
        Ok(None)
    }

    /// The patch with `cuts` taken out of it too, each one more hole: what cuts the host through,
    /// such as a floor's openings and the shafts through it. A cut need not lie inside the
    /// outline; a point is over the patch where it is over no cut either.
    ///
    /// # Errors
    /// As [`Patch::plane`]: a cut of fewer than three corners, or a corner beyond the kernel's
    /// grid.
    pub fn cut_by(self, cuts: &[Vec<[i64; 2]>]) -> Result<Self, DimensionError> {
        let mut holes = self.holes;
        holes.extend(cuts.iter().cloned());
        Self::plane(self.outer, holes, self.through, self.normal)
    }

    /// Its outline in plan.
    #[must_use]
    pub fn outer(&self) -> &[[i64; 2]] {
        &self.outer
    }

    /// Whether `p` is over it: on or inside its outline and not strictly inside a hole.
    #[must_use]
    pub fn covers(&self, p: [i64; 2]) -> bool {
        covers(&self.outer, p, true) && !self.holes.iter().any(|hole| covers(hole, p, false))
    }

    /// Its plane's height over `p`, exactly, in steps above the host's own zero.
    #[must_use]
    pub fn height_at(&self, p: [i64; 2]) -> Frac {
        let [tx, ty, tz] = self.through;
        let [nx, ny, nz] = self.normal;
        // The plane: nx (x - tx) + ny (y - ty) + nz (z - tz) = 0.
        let num =
            big(tz) * big(nz) - big(nx) * (big(p[0]) - big(tx)) - big(ny) * (big(p[1]) - big(ty));
        // `nz` is not zero: an upright plane is refused when the patch is made.
        Frac::new(num, big(nz))
    }
}

/// `(along - origin) x (across - origin)`, exactly: each part of a difference is under 2^42, so
/// each product is under 2^84 and the cross product fits 128 bits.
fn cross(origin: [i64; 3], along: [i64; 3], across: [i64; 3]) -> [i128; 3] {
    let gap = |to: [i64; 3], k: usize| -> i128 {
        let at = |v: [i64; 3]| i128::from(v.get(k).copied().unwrap_or(0));
        at(to).saturating_sub(at(origin))
    };
    let part = |i: usize, j: usize| -> i128 {
        gap(along, i)
            .saturating_mul(gap(across, j))
            .saturating_sub(gap(along, j).saturating_mul(gap(across, i)))
    };
    [part(1, 2), part(2, 0), part(0, 1)]
}

/// Whether `p` is over the polygon `corners`, a point on its edge counted when `edge` is true.
/// Exact: coordinates are within 2^41 of each other, so every product is under 2^83.
fn covers(corners: &[[i64; 2]], p: [i64; 2], edge: bool) -> bool {
    let wide = |v: i64| i128::from(v);
    let (px, py) = (wide(p[0]), wide(p[1]));
    let mut inside = false;
    for (i, a) in corners.iter().enumerate() {
        let Some(b) = corners.get(i.saturating_add(1)).or_else(|| corners.first()) else {
            continue;
        };
        let (ax, ay, bx, by) = (wide(a[0]), wide(a[1]), wide(b[0]), wide(b[1]));
        let side = bx
            .saturating_sub(ax)
            .saturating_mul(py.saturating_sub(ay))
            .saturating_sub(by.saturating_sub(ay).saturating_mul(px.saturating_sub(ax)));
        if side == 0 && px >= ax.min(bx) && px <= ax.max(bx) && py >= ay.min(by) && py <= ay.max(by)
        {
            return edge;
        }
        if (ay > py) != (by > py) {
            // The edge crosses the line across the point, so it rises or falls, and the point is
            // off it (a point on it was answered above): `side` is how far the crossing is to the
            // point's right times the rise, so the crossing is to its right when the two have one
            // sign. (Counting those to its left instead gives the same answer: a closed outline
            // crosses the line an even number of times.)
            if by.saturating_sub(ay).signum() == side.signum() {
                inside = !inside;
            }
        }
    }
    inside
}

/// `value` to the nearest whole step, a half up; `None` when it does not fit 64 bits.
#[must_use]
pub fn nearest(value: &Frac) -> Option<i64> {
    let half = Frac::new(big(1), big(2));
    i64::try_from(&(value + half).floor().to_integer()).ok()
}

/// A host's top face: its patches, in the host's own frame, and how high that frame's zero is
/// above the project's zero (its base: its level's elevation and its offset).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Top {
    base: Length,
    patches: Vec<Patch>,
}

impl Top {
    /// The face of `patches`, whose zero is `base` above the project's zero.
    #[must_use]
    pub fn new(base: Length, patches: Vec<Patch>) -> Self {
        Self { base, patches }
    }

    /// How high the host's own zero is above the project's zero.
    #[must_use]
    pub fn base(&self) -> Length {
        self.base
    }

    /// Its patches.
    #[must_use]
    pub fn patches(&self) -> &[Patch] {
        &self.patches
    }

    /// Whether any patch is over `p`.
    #[must_use]
    pub fn covers(&self, p: [i64; 2]) -> bool {
        self.patches.iter().any(|patch| patch.covers(p))
    }

    /// The height above the project's zero of the highest patch over `p`, exactly, in steps;
    /// `None` when no patch is over it.
    #[must_use]
    pub fn height_at(&self, p: [i64; 2]) -> Option<Frac> {
        let highest = self
            .patches
            .iter()
            .filter(|patch| patch.covers(p))
            .map(|patch| patch.height_at(p))
            .max()?;
        Some(highest + Frac::from_integer(big(self.base.steps())))
    }

    /// The first point of the grid on the way from `from` toward `heading`, at most `far` steps on
    /// (`from` itself first), that some patch is over; `None` when there is none.
    ///
    /// Exact: along the ray a patch's outline is crossed at fractions of whole numbers; between two
    /// crossings the ray is over the face all the way or not at all, so the first point of the grid
    /// over it is `from` or the first whole step at or past a crossing, and only those are tried.
    #[must_use]
    pub fn first_along(&self, from: [i64; 2], heading: Heading, far: i64) -> Option<[i64; 2]> {
        let [sx, sy] = heading.step();
        let point = |d: i64| -> Option<[i64; 2]> {
            Some([
                from[0].checked_add(sx.checked_mul(d)?)?,
                from[1].checked_add(sy.checked_mul(d)?)?,
            ])
        };
        let mut tries = vec![0_i64];
        for patch in &self.patches {
            for ring in std::iter::once(&patch.outer).chain(patch.holes.iter()) {
                for (i, a) in ring.iter().enumerate() {
                    let Some(b) = ring.get(i.saturating_add(1)).or_else(|| ring.first()) else {
                        continue;
                    };
                    tries.extend(crossings(from, heading, *a, *b));
                }
            }
        }
        tries.retain(|d| (0..=far).contains(d));
        tries.sort_unstable();
        tries.dedup();
        tries
            .into_iter()
            .filter_map(point)
            .find(|p| self.covers(*p))
    }
}

/// Where the ray from `from` toward `heading` meets the edge from `start` to `end`, as the whole
/// steps along it at or just past each meeting: both ends of an edge that lies along the ray's
/// line, the one crossing of an edge that crosses it, none of one that misses it.
fn crossings(from: [i64; 2], heading: Heading, start: [i64; 2], end: [i64; 2]) -> Vec<i64> {
    // Along the ray: `run` is the coordinate it runs along, `keep` the one it keeps, and `back`
    // whether it runs toward less.
    let (run, keep, back) = match heading {
        Heading::PlusX => (0, 1, false),
        Heading::MinusX => (0, 1, true),
        Heading::PlusY => (1, 0, false),
        Heading::MinusY => (1, 0, true),
    };
    let at = |point: [i64; 2], k: usize| big(point.get(k).copied().unwrap_or(0));
    let line = at(from, keep);
    let (start_off, end_off) = (at(start, keep) - &line, at(end, keep) - &line);
    let along = |coordinate: Frac| -> Option<i64> {
        let ahead = coordinate - Frac::from_integer(at(from, run));
        let ahead = if back { -ahead } else { ahead };
        i64::try_from(&ahead.ceil().to_integer()).ok()
    };
    let zero = big(0);
    if start_off == zero && end_off == zero {
        return [start, end]
            .into_iter()
            .filter_map(|point| along(Frac::from_integer(at(point, run))))
            .collect();
    }
    if (start_off > zero && end_off > zero) || (start_off < zero && end_off < zero) {
        return Vec::new();
    }
    // The edge meets the line where its `keep` is the line's: a fraction along it of
    // `-start_off / (end_off - start_off)`.
    let share = Frac::new(-start_off.clone(), &end_off - &start_off);
    let meets = Frac::from_integer(at(start, run))
        + share * Frac::from_integer(at(end, run) - at(start, run));
    along(meets).into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An edge with one end on the ray's line meets it at that end, once, whichever side its other
    /// end is on and whichever way round it runs: the ray from (0, 0) toward `+x`, and the one from
    /// (10, 0) toward `-x`, meet each of these edges at their end (5, 0), 5 steps along.
    #[test]
    fn an_edge_with_one_end_on_the_line_meets_it_there_once() {
        for (start, end) in [
            ([5, 0], [8, 3]),
            ([8, 3], [5, 0]),
            ([5, 0], [8, -3]),
            ([8, -3], [5, 0]),
        ] {
            assert_eq!(
                crossings([0, 0], Heading::PlusX, start, end),
                vec![5],
                "{start:?} to {end:?}"
            );
            assert_eq!(
                crossings([10, 0], Heading::MinusX, start, end),
                vec![5],
                "{start:?} to {end:?}, back"
            );
        }
    }
}
