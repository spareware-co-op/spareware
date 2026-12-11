//! Sketch mode's loose lines made into a floor's loops (piece A244; construct-standard
//! 04-floors-ceilings-roofs, "Sketch mode"). The other program's sketch holds lines in any order,
//! each either way round, drawn, picked from walls or picked from lines; Finish makes them the
//! element's outline or refuses, in its own words (read from its 2027 en-GB string table,
//! 12 Dec 2026): "Sketch is empty.", "Cannot have overlapping lines.", "Lines cannot intersect
//! each other. The highlighted lines currently intersect." and "Lines must be in closed loops. The
//! highlighted lines are open on one end.", the lines it is about highlighted.
//!
//! [`loops`] takes [`SketchLine`]s and gives the outer loop and its holes as [`Corner`]s, each edge
//! named by the line it is, so a line's ID becomes the name of the floor's side face there; the
//! outer loop runs anticlockwise and each hole clockwise. Checks, in this order, each refusal a
//! [`Fault`] naming every line it is about, in the sketch's order:
//! 1. no line at all: [`Fault::Empty`];
//! 2. two lines running over each other for any length: [`Fault::Overlap`];
//! 3. two lines meeting anywhere but at an end of both, or three or more lines ending at one point:
//!    [`Fault::Intersect`];
//! 4. a line with an end no other line meets, or a line of no length: [`Fault::Open`];
//! 5. the loops: one outer loop, every other loop a hole directly inside it. Loops side by side
//!    ([`Fault::Separate`]) and a loop inside a hole ([`Fault::Island`]) are refused in plain
//!    words: in the other program each is a floor of its own piece, and a floor here is one outer
//!    loop with its holes ([`crate::boundary`]).
//!
//! Not read in the other program yet, so chosen here: the order of 2 to 4 when a sketch has more
//! than one fault, which words three lines ending at one point get, and what a line of no length
//! gets. Exact: every test is an orientation or a comparison on the grid, as the boundary's.

use crate::boundary::{Corner, dot, inside, orient, touch, twice_signed_area};
use construct_solver::Point;
use kit_core::Id;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// One line of a sketch: its permanent ID and its two ends, in grid steps, either way round.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SketchLine {
    /// Its permanent ID: the edge it makes is named by it.
    pub id: Id,
    /// One end.
    pub from: Point,
    /// The other end.
    pub to: Point,
}

/// Why a sketch's lines make no outline, with the lines it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// No line at all.
    Empty,
    /// Lines running over each other.
    Overlap(Vec<Id>),
    /// Lines meeting anywhere but at an end of both, or three or more ending at one point.
    Intersect(Vec<Id>),
    /// Lines with an end no other line meets.
    Open(Vec<Id>),
    /// Closed loops side by side, none inside another.
    Separate(Vec<Id>),
    /// A closed loop inside a hole.
    Island(Vec<Id>),
}

impl Fault {
    /// The lines it is about, in the sketch's order: the ones a page highlights.
    #[must_use]
    pub fn lines(&self) -> &[Id] {
        match self {
            Self::Empty => &[],
            Self::Overlap(lines)
            | Self::Intersect(lines)
            | Self::Open(lines)
            | Self::Separate(lines)
            | Self::Island(lines) => lines,
        }
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "Sketch is empty.",
            Self::Overlap(_) => "Cannot have overlapping lines.",
            Self::Intersect(_) => {
                "Lines cannot intersect each other. The highlighted lines currently intersect."
            }
            Self::Open(_) => {
                "Lines must be in closed loops. The highlighted lines are open on one end."
            }
            Self::Separate(_) => {
                "The highlighted loops are side by side: a floor is one outer loop with any holes \
                 in it, so each loop is a floor of its own."
            }
            Self::Island(_) => {
                "The highlighted loop is inside a hole: a floor is one outer loop with any holes \
                 in it, so that loop is a floor of its own."
            }
        })
    }
}

/// How two lines of some length meet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Meet {
    /// Not at all.
    Apart,
    /// At an end of both, and nowhere else.
    AtEnds,
    /// Along a length of both.
    Over,
    /// Anywhere else.
    Across,
}

/// How lines `one` and `other`, each of some length, meet.
fn meeting(one: &SketchLine, other: &SketchLine) -> Meet {
    let (start, end) = (one.from, one.to);
    if !touch((start, end), (other.from, other.to)) {
        return Meet::Apart;
    }
    if orient(start, end, other.from) == 0 && orient(start, end, other.to) == 0 {
        // One line: where `other`'s ends fall along `one`, measured as dot products with `one`
        // itself, and whether the two stretches share more than a point.
        let (near, far) = (dot(start, end, other.from), dot(start, end, other.to));
        return if near.min(far).max(0) < near.max(far).min(dot(start, end, end)) {
            Meet::Over
        } else {
            Meet::AtEnds
        };
    }
    // Two lines that are not one meet at one point at most.
    if [start, end]
        .iter()
        .any(|at| *at == other.from || *at == other.to)
    {
        Meet::AtEnds
    } else {
        Meet::Across
    }
}

/// The IDs of the lines at `at`, in the sketch's order.
fn named(lines: &[SketchLine], at: &BTreeSet<usize>) -> Vec<Id> {
    at.iter()
        .filter_map(|&k| lines.get(k))
        .map(|line| line.id.clone())
        .collect()
}

/// The lines meeting nowhere they may not: overlapping, crossing, or three at one end.
fn check_meetings(
    lines: &[SketchLine],
    ends: &BTreeMap<(i64, i64), Vec<usize>>,
) -> Result<(), Fault> {
    let mut over = BTreeSet::new();
    let mut across = BTreeSet::new();
    for (i, a) in lines.iter().enumerate() {
        if a.from == a.to {
            continue;
        }
        for (j, b) in lines.iter().enumerate().skip(i.saturating_add(1)) {
            if b.from == b.to {
                continue;
            }
            match meeting(a, b) {
                Meet::Apart | Meet::AtEnds => {}
                Meet::Over => {
                    over.extend([i, j]);
                }
                Meet::Across => {
                    across.extend([i, j]);
                }
            }
        }
    }
    if !over.is_empty() {
        return Err(Fault::Overlap(named(lines, &over)));
    }
    for here in ends.values().filter(|here| here.len() > 2) {
        across.extend(here.iter().copied());
    }
    if across.is_empty() {
        Ok(())
    } else {
        Err(Fault::Intersect(named(lines, &across)))
    }
}

/// A loop: each edge's line and the corner it starts at, in order.
type Ring = Vec<(usize, Point)>;

/// The closed loops the lines make, every end met by exactly one other line.
fn walk(lines: &[SketchLine], ends: &BTreeMap<(i64, i64), Vec<usize>>) -> Vec<Ring> {
    let mut used = vec![false; lines.len()];
    let mut rings = Vec::new();
    for start in 0..lines.len() {
        if used.get(start).copied().unwrap_or(true) {
            continue;
        }
        let mut ring = Vec::new();
        let (mut now, mut from) = (
            start,
            lines.get(start).map_or(Point { x: 0, y: 0 }, |l| l.from),
        );
        while let Some(line) = lines.get(now) {
            if let Some(seen) = used.get_mut(now) {
                *seen = true;
            }
            ring.push((now, from));
            let to = if line.from == from {
                line.to
            } else {
                line.from
            };
            let next = ends
                .get(&(to.x, to.y))
                .and_then(|here| here.iter().copied().find(|&k| k != now));
            match next {
                Some(k) if !used.get(k).copied().unwrap_or(true) => {
                    now = k;
                    from = to;
                }
                _ => break,
            }
        }
        rings.push(ring);
    }
    rings
}

/// `ring`'s corners as a command gives them, running anticlockwise when `anticlockwise`, else
/// clockwise, from the edge of its line drawn first.
fn corners(lines: &[SketchLine], ring: &Ring, anticlockwise: bool) -> Vec<Corner> {
    let points: Vec<Point> = ring.iter().map(|&(_, at)| at).collect();
    let turns = twice_signed_area(&points) > 0;
    let mut edges: Vec<(usize, Point)> = ring.clone();
    if turns != anticlockwise {
        // The same edges walked the other way: each starts where it ended.
        edges = ring
            .iter()
            .rev()
            .map(|&(line, at)| {
                let end = lines
                    .get(line)
                    .map_or(at, |l| if l.from == at { l.to } else { l.from });
                (line, end)
            })
            .collect();
    }
    // Each loop starts at the edge of its line drawn first, whichever way it is walked.
    let first = edges
        .iter()
        .enumerate()
        .min_by_key(|&(_, &(line, _))| line)
        .map_or(0, |(at, _)| at);
    edges.rotate_left(first);
    edges
        .into_iter()
        .filter_map(|(line, at)| {
            lines.get(line).map(|l| Corner {
                id: Some(l.id.clone()),
                at,
            })
        })
        .collect()
}

/// The outer loop and its holes that `lines` make, or the fault that stops them.
///
/// # Errors
/// A [`Fault`], checked in the order the module's header gives.
pub fn loops(lines: &[SketchLine]) -> Result<(Vec<Corner>, Vec<Vec<Corner>>), Fault> {
    if lines.is_empty() {
        return Err(Fault::Empty);
    }
    let mut ends: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
    let mut open = BTreeSet::new();
    for (k, line) in lines.iter().enumerate() {
        if line.from == line.to {
            open.insert(k);
            continue;
        }
        for end in [line.from, line.to] {
            ends.entry((end.x, end.y)).or_default().push(k);
        }
    }
    check_meetings(lines, &ends)?;
    for here in ends.values().filter(|here| here.len() == 1) {
        open.extend(here.iter().copied());
    }
    if !open.is_empty() {
        return Err(Fault::Open(named(lines, &open)));
    }
    let rings = walk(lines, &ends);
    // How many other loops each loop lies inside: loops share no point, so any corner tells.
    let shapes: Vec<Vec<Point>> = rings
        .iter()
        .map(|ring| ring.iter().map(|&(_, at)| at).collect())
        .collect();
    let depth: Vec<usize> = shapes
        .iter()
        .enumerate()
        .map(|(i, shape)| {
            let corner = shape.first().copied().unwrap_or(Point { x: 0, y: 0 });
            shapes
                .iter()
                .enumerate()
                .filter(|&(j, other)| j != i && inside(corner, other))
                .count()
        })
        .collect();
    let lines_of = |which: &dyn Fn(usize) -> bool| -> BTreeSet<usize> {
        rings
            .iter()
            .zip(&depth)
            .filter(|&(_, &d)| which(d))
            .flat_map(|(ring, _)| ring.iter().map(|&(line, _)| line))
            .collect()
    };
    if depth.iter().filter(|&&d| d == 0).count() > 1 {
        return Err(Fault::Separate(named(lines, &lines_of(&|d| d == 0))));
    }
    if depth.iter().any(|&d| d > 1) {
        return Err(Fault::Island(named(lines, &lines_of(&|d| d > 1))));
    }
    let mut outer = Vec::new();
    let mut holes = Vec::new();
    for (ring, &d) in rings.iter().zip(&depth) {
        if d == 0 {
            outer = corners(lines, ring, true);
        } else {
            holes.push(corners(lines, ring, false));
        }
    }
    Ok((outer, holes))
}

/// Where the lines through `one` and `other`, each a line's two ends, cross, to the nearest grid
/// step (a half away from zero): `None` when they are parallel, or when the point lies beyond the
/// grid. Sketch mode trims and extends picked lines to meet here (construct-standard 04, C: the
/// lines from picked walls "are trimmed and extended to meet at the corners as they are picked").
/// Exact: the crossing is `one.0 + d1 * n / m` with `n` and `m` cross products of grid vectors,
/// each in 128 bits (a coordinate within 2^41 steps keeps every product below 2^127).
#[must_use]
pub fn crossing(one: (Point, Point), other: (Point, Point)) -> Option<Point> {
    let wide = |p: Point| (i128::from(p.x), i128::from(p.y));
    let (start, end) = (wide(one.0), wide(one.1));
    let (from, to) = (wide(other.0), wide(other.1));
    let d1 = (end.0.checked_sub(start.0)?, end.1.checked_sub(start.1)?);
    let d2 = (to.0.checked_sub(from.0)?, to.1.checked_sub(from.1)?);
    let gap = (from.0.checked_sub(start.0)?, from.1.checked_sub(start.1)?);
    let across =
        |a: (i128, i128), b: (i128, i128)| a.0.checked_mul(b.1)?.checked_sub(a.1.checked_mul(b.0)?);
    let m = across(d1, d2)?;
    if m == 0 {
        return None;
    }
    let n = across(gap, d2)?;
    let at = |base: i128, d: i128| -> Option<i64> {
        let shift = nearest(d.checked_mul(n)?, m)?;
        i64::try_from(base.checked_add(shift)?).ok()
    };
    Some(Point {
        x: at(start.0, d1.0)?,
        y: at(start.1, d1.1)?,
    })
}

/// `top / bottom` to the nearest whole number, a half away from zero; `bottom` is not 0.
fn nearest(top: i128, bottom: i128) -> Option<i128> {
    let (top, bottom) = if bottom < 0 {
        (top.checked_neg()?, bottom.checked_neg()?)
    } else {
        (top, bottom)
    };
    let twice = top.checked_mul(2)?;
    let half_up = if twice >= 0 {
        twice.checked_add(bottom)?
    } else {
        twice.checked_sub(bottom)?
    };
    half_up.checked_div(bottom.checked_mul(2)?)
}
