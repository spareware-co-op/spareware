//! Snap rounding (job 14.16, piece A135): segments whose ends are grid points, some crossing
//! others, turned into chains of grid points that meet only at their corners, so a sub-division's
//! outline can split the ground's triangles with every new corner on the grid.
//!
//! **The method** is standard snap rounding, from the published papers (J. D. Hobby, "Practical
//! segment intersection with finite precision output", 1999; L. Guibas and D. Marimont,
//! "Rounding arrangements dynamically", 1998); nothing is copied from any program. Every grid
//! point owns a pixel, the half-open unit square round it (`x - 1/2 <= X < x + 1/2`, the same for
//! `y`), so every place in the plane is in exactly one pixel, the one of the grid point it rounds
//! to (a half up). A pixel is hot when it holds an end of a segment or a place where two segments
//! cross. Each segment becomes the chain through the centres of the hot pixels it passes through,
//! in the order it enters them. The papers prove that two such chains never cross: they meet only
//! at hot pixels' centres, or run together between two. A chain whose middle passes over another
//! hot centre is split there too, so the chains meet only at their corners.
//!
//! **Whole numbers only.** A crossing is worked out as a fraction and rounded once; a pixel is
//! tested in doubled coordinates, so its sides are whole numbers. Places are within
//! construct-solver's reach of the origin ([`COORD_LIMIT`], under 2^40), as a site's points are,
//! so every product below is within 2^126. The same segments
//! give the same chains, in any order.
//!
//! Depends on this crate's plan orientation. Nothing here is interim.

use crate::hull::orient;
use construct_solver::COORD_LIMIT;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

/// A segment in plan, its two ends grid points.
pub type Seg = [[i64; 2]; 2];

/// A fraction `n / d`, `d` above zero.
#[derive(Clone, Copy, Debug)]
struct Frac {
    n: i128,
    d: i128,
}

impl Frac {
    fn order(self, other: Self) -> Ordering {
        self.n
            .saturating_mul(other.d)
            .cmp(&other.n.saturating_mul(self.d))
    }
}

/// A bound on a segment's parameter: its value and whether it is reached.
#[derive(Clone, Copy, Debug)]
struct Bound {
    at: Frac,
    closed: bool,
}

/// Where the segment from `start` along `step` (doubled coordinates) enters the pixel of `hot`, if it
/// passes through it at all: the bound below the values `t` in `[0, 1]` whose place is in the
/// pixel, reached (closed) or not.
fn entry(start: [i128; 2], step: [i128; 2], hot: [i64; 2]) -> Option<Bound> {
    let mut lower = Bound {
        at: Frac { n: 0, d: 1 },
        closed: true,
    };
    let mut upper = Bound {
        at: Frac { n: 1, d: 1 },
        closed: true,
    };
    for axis in 0..2 {
        let (a, d) = (*start.get(axis)?, *step.get(axis)?);
        let centre = i128::from(*hot.get(axis)?).checked_mul(2)?;
        let (lo, hi) = (centre.checked_sub(1)?, centre.checked_add(1)?);
        match d.cmp(&0) {
            Ordering::Equal => {
                if a < lo || a >= hi {
                    return None;
                }
            }
            Ordering::Greater => {
                lower = tighter_lower(
                    lower,
                    Bound {
                        at: Frac {
                            n: lo.checked_sub(a)?,
                            d,
                        },
                        closed: true,
                    },
                );
                upper = tighter_upper(
                    upper,
                    Bound {
                        at: Frac {
                            n: hi.checked_sub(a)?,
                            d,
                        },
                        closed: false,
                    },
                );
            }
            Ordering::Less => {
                let e = d.checked_neg()?;
                upper = tighter_upper(
                    upper,
                    Bound {
                        at: Frac {
                            n: a.checked_sub(lo)?,
                            d: e,
                        },
                        closed: true,
                    },
                );
                lower = tighter_lower(
                    lower,
                    Bound {
                        at: Frac {
                            n: a.checked_sub(hi)?,
                            d: e,
                        },
                        closed: false,
                    },
                );
            }
        }
    }
    match lower.at.order(upper.at) {
        Ordering::Less => Some(lower),
        Ordering::Equal if lower.closed && upper.closed => Some(lower),
        _ => None,
    }
}

/// The greater of two lower bounds; at one value, the open one.
fn tighter_lower(a: Bound, b: Bound) -> Bound {
    match a.at.order(b.at) {
        Ordering::Less => b,
        Ordering::Greater => a,
        Ordering::Equal => Bound {
            at: a.at,
            closed: a.closed && b.closed,
        },
    }
}

/// The lesser of two upper bounds; at one value, the open one.
fn tighter_upper(a: Bound, b: Bound) -> Bound {
    match a.at.order(b.at) {
        Ordering::Less => a,
        Ordering::Greater => b,
        Ordering::Equal => Bound {
            at: a.at,
            closed: a.closed && b.closed,
        },
    }
}

/// `n / d` rounded to the nearest whole number, a half up; `d` above zero.
fn round_div(n: i128, d: i128) -> Option<i128> {
    n.checked_mul(2)?
        .checked_add(d)?
        .checked_div_euclid(d.checked_mul(2)?)
}

/// The grid point nearest where `s` and `t` cross, when they cross at one place inside both;
/// `None` when they do not, or meet only at an end of one (a grid point already) or along a line.
fn crossing(first: Seg, second: Seg) -> Option<[i64; 2]> {
    let ([p, q], [r, u]) = (first, second);
    let (o1, o2) = (orient(p, q, r).signum(), orient(p, q, u).signum());
    let (o3, o4) = (orient(r, u, p).signum(), orient(r, u, q).signum());
    if o1 == 0 || o2 == 0 || o3 == 0 || o4 == 0 || o1 == o2 || o3 == o4 {
        return None;
    }
    let gap = |from: [i64; 2], to: [i64; 2]| -> Option<[i128; 2]> {
        Some([
            i128::from(to[0]).checked_sub(i128::from(from[0]))?,
            i128::from(to[1]).checked_sub(i128::from(from[1]))?,
        ])
    };
    let cross = |one: [i128; 2], two: [i128; 2]| -> Option<i128> {
        one[0]
            .checked_mul(two[1])?
            .checked_sub(one[1].checked_mul(two[0])?)
    };
    let (along, other, between) = (gap(p, q)?, gap(r, u)?, gap(p, r)?);
    let (mut num, mut den) = (cross(between, other)?, cross(along, other)?);
    if den < 0 {
        (num, den) = (num.checked_neg()?, den.checked_neg()?);
    }
    let east = i128::from(p[0]).checked_add(round_div(along[0].checked_mul(num)?, den)?)?;
    let north = i128::from(p[1]).checked_add(round_div(along[1].checked_mul(num)?, den)?)?;
    Some([i64::try_from(east).ok()?, i64::try_from(north).ok()?])
}

/// Segments and places kept by the squares of a uniform grid they meet, for finding what is near.
pub(crate) struct Buckets {
    origin: [i64; 2],
    size: i64,
}

impl Buckets {
    /// Squares for `segments`, about as many as there are segments.
    pub(crate) fn for_segments(segments: &[Seg]) -> Self {
        let mut lo = [i64::MAX, i64::MAX];
        let mut hi = [i64::MIN, i64::MIN];
        for s in segments {
            for p in s {
                lo = [lo[0].min(p[0]), lo[1].min(p[1])];
                hi = [hi[0].max(p[0]), hi[1].max(p[1])];
            }
        }
        if segments.is_empty() {
            return Self {
                origin: [0, 0],
                size: 1,
            };
        }
        let span = hi[0].saturating_sub(lo[0]).max(hi[1].saturating_sub(lo[1]));
        let across = i64::try_from(segments.len().isqrt())
            .unwrap_or(i64::MAX)
            .max(1);
        Self {
            origin: lo,
            size: span.checked_div(across).unwrap_or(1).max(1),
        }
    }

    /// The square holding `p`.
    pub(crate) fn square(&self, p: [i64; 2]) -> [i64; 2] {
        [
            p[0].saturating_sub(self.origin[0]).div_euclid(self.size),
            p[1].saturating_sub(self.origin[1]).div_euclid(self.size),
        ]
    }

    /// The squares the box round `s`, grown by `grow` on every side, meets.
    pub(crate) fn squares(&self, segment: Seg, grow: i64) -> impl Iterator<Item = [i64; 2]> {
        let [p, q] = segment;
        let low = self.square([
            p[0].min(q[0]).saturating_sub(grow),
            p[1].min(q[1]).saturating_sub(grow),
        ]);
        let high = self.square([
            p[0].max(q[0]).saturating_add(grow),
            p[1].max(q[1]).saturating_add(grow),
        ]);
        (low[0]..=high[0]).flat_map(move |i| (low[1]..=high[1]).map(move |j| [i, j]))
    }
}

/// Each of `segments` as its chain of grid points, from its first end to its second, as the module
/// says; a segment of no length is its one point. `None` for a place past [`COORD_LIMIT`] from
/// the origin.
#[must_use]
pub fn snap_round(segments: &[Seg]) -> Option<Vec<Vec<[i64; 2]>>> {
    if segments
        .iter()
        .flatten()
        .flatten()
        .any(|c| c.unsigned_abs() > COORD_LIMIT.unsigned_abs())
    {
        return None;
    }
    let buckets = Buckets::for_segments(segments);
    let mut by_square: BTreeMap<[i64; 2], Vec<usize>> = BTreeMap::new();
    for (k, s) in segments.iter().enumerate() {
        for sq in buckets.squares(*s, 0) {
            by_square.entry(sq).or_default().push(k);
        }
    }
    // The hot pixels: every end, and every crossing rounded.
    let mut hot: BTreeSet<[i64; 2]> = segments.iter().flatten().copied().collect();
    for list in by_square.values() {
        for (n, &first) in list.iter().enumerate() {
            for &second in list.iter().skip(n.saturating_add(1)) {
                let (Some(one), Some(two)) = (segments.get(first), segments.get(second)) else {
                    continue;
                };
                if let Some(at) = crossing(*one, *two) {
                    hot.insert(at);
                }
            }
        }
    }
    let mut hot_by_square: BTreeMap<[i64; 2], Vec<[i64; 2]>> = BTreeMap::new();
    for h in &hot {
        hot_by_square
            .entry(buckets.square(*h))
            .or_default()
            .push(*h);
    }
    // Each segment through the hot pixels it passes, in the order it enters them.
    let mut chains = Vec::with_capacity(segments.len());
    for segment in segments {
        let [p, q] = *segment;
        let start = [
            i128::from(p[0]).checked_mul(2)?,
            i128::from(p[1]).checked_mul(2)?,
        ];
        let step = [
            i128::from(q[0])
                .checked_sub(i128::from(p[0]))?
                .checked_mul(2)?,
            i128::from(q[1])
                .checked_sub(i128::from(p[1]))?
                .checked_mul(2)?,
        ];
        let mut met: Vec<(Bound, [i64; 2])> = Vec::new();
        let mut seen = BTreeSet::new();
        for sq in buckets.squares(*segment, 1) {
            for centre in hot_by_square.get(&sq).into_iter().flatten() {
                if seen.insert(*centre)
                    && let Some(bound) = entry(start, step, *centre)
                {
                    met.push((bound, *centre));
                }
            }
        }
        // Pixels are apart, so no two share where they are entered: at one value, the one holding
        // the place there (closed) is entered first.
        met.sort_by(|one, two| {
            one.0
                .at
                .order(two.0.at)
                .then(two.0.closed.cmp(&one.0.closed))
        });
        let mut chain: Vec<[i64; 2]> = Vec::with_capacity(met.len());
        for (_, centre) in met {
            if chain.last() != Some(&centre) {
                chain.push(centre);
            }
        }
        chains.push(chain);
    }
    Some(split_at_corners(chains, &hot_by_square, &buckets))
}

/// Each chain with a corner added wherever its middle passes over a hot centre.
fn split_at_corners(
    chains: Vec<Vec<[i64; 2]>>,
    hot_by_square: &BTreeMap<[i64; 2], Vec<[i64; 2]>>,
    buckets: &Buckets,
) -> Vec<Vec<[i64; 2]>> {
    chains
        .into_iter()
        .map(|chain| {
            let mut out: Vec<[i64; 2]> = Vec::with_capacity(chain.len());
            for pair in chain.windows(2) {
                let [u, v] = [pair.first().copied(), pair.get(1).copied()];
                let (Some(u), Some(v)) = (u, v) else {
                    continue;
                };
                if out.last() != Some(&u) {
                    out.push(u);
                }
                let mut on: Vec<[i64; 2]> = buckets
                    .squares([u, v], 0)
                    .flat_map(|sq| hot_by_square.get(&sq).into_iter().flatten().copied())
                    .filter(|c| strictly_between(u, v, *c))
                    .collect();
                on.sort_unstable_by_key(|c| along(u, v, *c));
                on.dedup();
                out.extend(on);
                out.push(v);
            }
            if out.is_empty() {
                out = chain;
            }
            out
        })
        .collect()
}

/// Whether `c` lies on the segment from `u` to `v`, its ends left out.
fn strictly_between(u: [i64; 2], v: [i64; 2], c: [i64; 2]) -> bool {
    c != u
        && c != v
        && orient(u, v, c) == 0
        && u[0].min(v[0]) <= c[0]
        && c[0] <= u[0].max(v[0])
        && u[1].min(v[1]) <= c[1]
        && c[1] <= u[1].max(v[1])
}

/// How far along the segment from `u` to `v` the place `c` on it is, as a whole number that orders
/// places on it.
fn along(u: [i64; 2], v: [i64; 2], c: [i64; 2]) -> i128 {
    let way = [
        i128::from(v[0]).saturating_sub(i128::from(u[0])),
        i128::from(v[1]).saturating_sub(i128::from(u[1])),
    ];
    let gone = [
        i128::from(c[0]).saturating_sub(i128::from(u[0])),
        i128::from(c[1]).saturating_sub(i128::from(u[1])),
    ];
    way[0]
        .saturating_mul(gone[0])
        .saturating_add(way[1].saturating_mul(gone[1]))
}
