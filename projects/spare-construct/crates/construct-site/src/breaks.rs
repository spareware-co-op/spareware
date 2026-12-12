//! A site's breaklines (job 14.16, note CON-A17-F1-P4): lines the ground's triangles must follow,
//! such as kerbs, walls and the tops and bottoms of banks, each a run of segments from one point of
//! the site to another.
//!
//! **What it is** ([`Breaks`]): segments, each from one point of the site to another, its ends
//! `[x, y, z]` in grid steps, the lesser end (by `x`, then `y`) first, the segments in order, none
//! twice. The ground keeps each as an edge of its triangles ([`crate::surface`], [`mod@crate::tile`]),
//! so between its two points it runs straight, and no triangle lies across it.
//!
//! **Where they are kept** ([`cells_of_segment`]): in the record of every cell the segment's line
//! meets, its sides included, so a tile that reads the cells under a triangle's circle reads every
//! segment that could cross the triangle or hide a point from it.
//!
//! **Refused, in words** ([`SiteError`]): a segment of no length; a segment that is there already;
//! two segments meeting other than at an end they share; a segment passing over a point of the site
//! that is not one of its ends ([`check_breaks`]). Each is decided by the sign of a whole number.
//!
//! Depends on construct-solver's points and this crate's cells and places. Nothing here is interim.

use crate::cells::Cell;
use crate::error::SiteError;
use crate::hull::{orient, plan};
use crate::points::place;
use construct_solver::Point;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// One segment of a breakline: its two ends `[x, y, z]` in grid steps, the lesser (by `x`, then
/// `y`) first.
pub type Segment = [[i64; 3]; 2];

/// A site's breaklines (or some of them), as segments in order. Every value of this type has
/// passed the checks of [`Breaks::new`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Breaks {
    segments: Vec<Segment>,
}

/// The segment from `p` to `q` with its lesser end first.
#[must_use]
pub fn segment(p: [i64; 3], q: [i64; 3]) -> Segment {
    if plan(q) < plan(p) { [q, p] } else { [p, q] }
}

/// A segment as a refusal names it: `from x .. mm, y .. mm to x .. mm, y .. mm`.
#[must_use]
pub fn line(s: Segment) -> String {
    let [p, q] = s.map(|c| Point { x: c[0], y: c[1] });
    format!("from {} to {}", place(p), place(q))
}

impl Breaks {
    /// These segments, each with its lesser end first, in order, a repeated one kept once.
    ///
    /// # Errors
    /// [`SiteError::BreakShort`] for a segment whose ends stand at one place in plan.
    pub fn new(segments: Vec<Segment>) -> Result<Self, SiteError> {
        let mut out = Vec::with_capacity(segments.len());
        for [p, q] in segments {
            if plan(p) == plan(q) {
                return Err(SiteError::BreakShort {
                    at: place(Point { x: p[0], y: p[1] }),
                });
            }
            out.push(segment(p, q));
        }
        out.sort_unstable();
        out.dedup();
        Ok(Self { segments: out })
    }

    /// The segments, in order.
    #[must_use]
    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    /// How many there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.segments.len()
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    /// Its stored form: `[[[x, y, z], [x, y, z]], ...]` in order, each a whole number of grid
    /// steps, as a cell's points are written (FORMAT.md beside this crate).
    #[must_use]
    pub fn to_value(&self) -> Value {
        Value::Array(self.segments.iter().map(|s| json!(s)).collect())
    }

    /// Reads [`Breaks::to_value`]'s form; anything else is refused, never repaired.
    ///
    /// # Errors
    /// [`SiteError::Malformed`] for a value not in its one spelling; any refusal of
    /// [`Breaks::new`].
    pub fn from_value(value: &Value) -> Result<Self, SiteError> {
        let bad = || {
            SiteError::Malformed(
                "a site's breaklines are a list of segments, each its two ends [x, y, z] in grid \
                 steps"
                    .to_owned(),
            )
        };
        let corner = |entry: &Value| -> Option<[i64; 3]> {
            let three = entry.as_array().filter(|l| l.len() == 3)?;
            Some([
                three.first()?.as_i64()?,
                three.get(1)?.as_i64()?,
                three.get(2)?.as_i64()?,
            ])
        };
        let list = value.as_array().ok_or_else(bad)?;
        let mut segments = Vec::with_capacity(list.len());
        for entry in list {
            let two = entry.as_array().filter(|l| l.len() == 2).ok_or_else(bad)?;
            let (Some(p), Some(q)) = (two.first().and_then(corner), two.get(1).and_then(corner))
            else {
                return Err(bad());
            };
            segments.push([p, q]);
        }
        let read = Self::new(segments)?;
        if read.to_value() != *value {
            return Err(SiteError::Malformed(
                "the site's breaklines are not in their one spelling".to_owned(),
            ));
        }
        Ok(read)
    }
}

/// Whether the segment from `p` to `q` meets the closed `square` `[x0, y0, x1, y1]`.
pub(crate) fn meets_square(p: [i64; 2], q: [i64; 2], square: [i64; 4]) -> bool {
    let [x0, y0, x1, y1] = square;
    if p[0].min(q[0]) > x1 || p[0].max(q[0]) < x0 || p[1].min(q[1]) > y1 || p[1].max(q[1]) < y0 {
        return false;
    }
    let sides = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].map(|c| orient(p, q, c));
    sides.iter().any(|s| *s >= 0) && sides.iter().any(|s| *s <= 0)
}

/// The cells whose closed squares the segment `s` meets (cells `size` grid steps across), in
/// order: column by column, the rows the segment spans over the column, each checked exactly.
/// Places are within 2^41 in size, so every product below is within 2^127.
#[must_use]
pub fn cells_of_segment(s: Segment, size: i64) -> Vec<Cell> {
    let size = size.max(1);
    let [p, q] = s.map(plan);
    let wide = i128::from(size);
    let mut out = Vec::new();
    let (i0, i1) = (p[0].div_euclid(size), q[0].div_euclid(size));
    // A row as a fraction of whole numbers `n / d`, d above zero: the row it lies in.
    let row = |n: i128, d: i128| -> Option<i64> {
        let below = d.checked_mul(wide)?;
        i64::try_from(n.div_euclid(below)).ok()
    };
    let dx = i128::from(q[0]).saturating_sub(i128::from(p[0]));
    let dy = i128::from(q[1]).saturating_sub(i128::from(p[1]));
    // The segment's `y` at `x`, times dx: p.y dx + (x - p.x) dy.
    let at = |x: i64| -> Option<i128> {
        i128::from(p[1]).checked_mul(dx)?.checked_add(
            i128::from(x)
                .checked_sub(i128::from(p[0]))?
                .checked_mul(dy)?,
        )
    };
    for i in i0.saturating_sub(1)..=i1 {
        let (lo_x, hi_x) = (
            i.saturating_mul(size).max(p[0]),
            i.saturating_add(1).saturating_mul(size).min(q[0]),
        );
        if lo_x > hi_x {
            continue;
        }
        let rows = if dx == 0 {
            Some((
                p[1].min(q[1]).div_euclid(size),
                p[1].max(q[1]).div_euclid(size),
            ))
        } else {
            at(lo_x)
                .zip(at(hi_x))
                .and_then(|(a, b)| row(a, dx).zip(row(b, dx)))
                .map(|(a, b)| (a.min(b), a.max(b)))
        };
        let Some((j0, j1)) = rows else {
            continue;
        };
        for j in j0.saturating_sub(1)..=j1.saturating_add(1) {
            let cell = Cell { i, j };
            if cell.square(size).is_some_and(|sq| meets_square(p, q, sq)) {
                out.push(cell);
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Whether `r` lies on the segment from `p` to `q`, its ends left out.
fn strictly_on(p: [i64; 2], q: [i64; 2], r: [i64; 2]) -> bool {
    r != p
        && r != q
        && orient(p, q, r) == 0
        && p[0].min(q[0]) <= r[0]
        && r[0] <= p[0].max(q[0])
        && p[1].min(q[1]) <= r[1]
        && r[1] <= p[1].max(q[1])
}

/// Whether the segments `a` and `b` meet other than at an end they share: crossing, one's end on
/// the other's middle, or lying along each other.
#[must_use]
#[allow(
    clippy::many_single_char_names,
    reason = "the segments and their ends named as geometry names them"
)]
pub fn meet(a: Segment, b: Segment) -> bool {
    let ([p, q], [r, s]) = (a.map(plan), b.map(plan));
    if [p, q] == [r, s] {
        return true;
    }
    if strictly_on(p, q, r) || strictly_on(p, q, s) || strictly_on(r, s, p) || strictly_on(r, s, q)
    {
        return true;
    }
    let (d1, d2) = (orient(p, q, r).signum(), orient(p, q, s).signum());
    let (d3, d4) = (orient(r, s, p).signum(), orient(r, s, q).signum());
    d1 != 0 && d2 != 0 && d3 != 0 && d4 != 0 && d1 != d2 && d3 != d4
}

/// Segments and points by the cells they meet, for checking new segments one at a time
/// ([`Checker::add`]): what [`check_breaks`] does, for a reader that leaves a refused segment out
/// and goes on.
#[derive(Clone, Debug)]
pub struct Checker {
    size: i64,
    by_cell: BTreeMap<Cell, Vec<Segment>>,
    at: BTreeMap<Cell, Vec<[i64; 2]>>,
}

impl Checker {
    /// For the segments `near` (taken as they are, unchecked) and the points `points`, in cells
    /// `size` grid steps across.
    #[must_use]
    pub fn new(near: &[Segment], points: &[[i64; 3]], size: i64) -> Self {
        let size = size.max(1);
        let mut at: BTreeMap<Cell, Vec<[i64; 2]>> = BTreeMap::new();
        for p in points {
            at.entry(Cell::of(Point { x: p[0], y: p[1] }, size))
                .or_default()
                .push(plan(*p));
        }
        let mut checker = Self {
            size,
            by_cell: BTreeMap::new(),
            at,
        };
        for s in near {
            checker.keep(*s, cells_of_segment(*s, size));
        }
        checker
    }

    /// Keeps `s` in `cells`.
    fn keep(&mut self, s: Segment, cells: Vec<Cell>) {
        for cell in cells {
            self.by_cell.entry(cell).or_default().push(s);
        }
    }

    /// Refuses `s` where it is kept already, meets a kept segment other than at an end they share,
    /// or passes over one of the points that is not one of its ends; else keeps it.
    ///
    /// # Errors
    /// [`SiteError::BreakTwice`], [`SiteError::BreaksCross`] and [`SiteError::BreakOverPoint`].
    pub fn add(&mut self, s: Segment) -> Result<(), SiteError> {
        let cells = cells_of_segment(s, self.size);
        let [p, q] = s.map(plan);
        for cell in &cells {
            for other in self.by_cell.get(cell).into_iter().flatten() {
                if other.map(plan) == [p, q] {
                    return Err(SiteError::BreakTwice { line: line(s) });
                }
                if meet(s, *other) {
                    return Err(SiteError::BreaksCross {
                        line: line(s),
                        other: line(*other),
                    });
                }
            }
            if let Some(r) = self
                .at
                .get(cell)
                .into_iter()
                .flatten()
                .find(|r| strictly_on(p, q, **r))
            {
                return Err(SiteError::BreakOverPoint {
                    line: line(s),
                    at: place(Point { x: r[0], y: r[1] }),
                });
            }
        }
        self.keep(s, cells);
        Ok(())
    }
}

/// Refuses the segments `new` where one is among `near` already, meets one of `near` or one before
/// it in `new` other than at an end they share, or passes over one of `points` that is not one of
/// its ends; the first such in `new`'s order. `near` and `points` must hold every segment and point
/// of the site in the cells (`size` grid steps across) the new segments meet; each new segment is
/// checked against those in its own cells alone.
///
/// # Errors
/// [`SiteError::BreakTwice`], [`SiteError::BreaksCross`] and [`SiteError::BreakOverPoint`].
pub fn check_breaks(
    new: &[Segment],
    near: &[Segment],
    points: &[[i64; 3]],
    size: i64,
) -> Result<(), SiteError> {
    let mut checker = Checker::new(near, points, size);
    for s in new {
        checker.add(*s)?;
    }
    Ok(())
}

/// Refuses a point at `at` that would stand on the middle of one of `near` (every segment of the
/// site in the point's cell).
///
/// # Errors
/// [`SiteError::BreakOverPoint`] for the first such segment in `near`'s order.
pub fn check_point(at: [i64; 2], near: &[Segment]) -> Result<(), SiteError> {
    match near
        .iter()
        .find(|s| strictly_on(plan(s[0]), plan(s[1]), at))
    {
        Some(s) => Err(SiteError::BreakOverPoint {
            line: line(*s),
            at: place(Point { x: at[0], y: at[1] }),
        }),
        None => Ok(()),
    }
}
