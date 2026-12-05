//! A site's contours (job 14.16, CON-A17-F1-P5): the lines on its ground at every whole multiple of
//! a chosen interval of elevation from the project's zero, each multiple of a chosen count a major
//! contour, for a plan to draw.
//!
//! **Where a contour runs.** The contour at elevation `k` is the edge between the ground below `k`
//! and the ground at or above it: on each face, the segment between the points of its edges where
//! the elevation is `k`, worked exactly as fractions of grid steps. A corner at exactly `k` counts
//! as at or above, so a contour through a corner is drawn once and joined across it; a face that
//! is level at `k` has no contour inside it (its edge with lower ground carries it); a ridge or a
//! single point at exactly `k`, with nothing at or above `k` beside it, has no contour (it bounds
//! no ground), and neither has an edge of the outline at exactly `k` (the site ends there). Each
//! segment runs with the higher ground on its left, and the segments are joined end to end into
//! lines: open ones from the outline to the outline, closed ones round a hill or a hollow, every
//! line's points in order along it.
//!
//! **What a plan is given** ([`Contour`]): each line's elevation, whether it is major, whether it is
//! closed, and its points, each rounded once to the nearest grid step (a half to the even step),
//! with a point that rounds onto the one before it left out. The rounding is for drawing only:
//! nothing reads a contour's points back.
//!
//! **Order.** By elevation, then by each line's first point (its least end for an open line, its
//! least point for a closed one), so the same surface always gives the same contours.
//!
//! **Refused, in words** ([`SiteError`]): an interval below [`LEAST_INTERVAL`] or above
//! [`MOST_INTERVAL`], a major count of zero or above [`MOST_MAJOR`], and an interval that draws
//! more than [`MOST_CONTOURS`] elevations over the site's rise.
//!
//! Method: the plane of each face cut at each level, as a triangulated surface's contours are drawn
//! (for instance in the TU Delft course on terrain, lecture 8 of GEO1015, "Contouring"); no
//! well-used crate contours a triangulated surface (the `contour` crate draws a regular grid's), so
//! this is our own, in whole numbers: every crossing is `x + (k - z) (x' - x) / (z' - z)` with
//! numerators within 2^80 and denominators within 2^38. Nothing here is interim.

#![allow(
    clippy::many_single_char_names,
    reason = "a face's corners and a crossing's parts named as geometry names them: a, b, c, k, t, z"
)]

use crate::error::SiteError;
use crate::surface::Surface;
use construct_params::Length;
use std::collections::{BTreeMap, BTreeSet};

/// The finest contour interval: 1 mm.
pub const LEAST_INTERVAL: Length = Length::from_mm(1);
/// The widest contour interval: 1 km.
pub const MOST_INTERVAL: Length = Length::from_mm(1_000_000);
/// The most contours one major contour may count.
pub const MOST_MAJOR: u32 = 100;
/// The most contour elevations a site may draw.
pub const MOST_CONTOURS: u64 = 1_000;

/// How a site's contours are drawn: every `interval` of elevation from the project's zero, every
/// `major_every`-th of them, counted from the zero, a major contour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContourRule {
    interval: Length,
    major_every: u32,
}

impl ContourRule {
    /// The rule a new site takes: every metre, every fifth a major contour.
    pub const DEFAULT: Self = Self {
        interval: Length::from_mm(1000),
        major_every: 5,
    };

    /// A rule of this interval and count.
    ///
    /// # Errors
    /// [`SiteError::Interval`] and [`SiteError::MajorEvery`] for values out of their ranges.
    pub fn new(interval: Length, major_every: u32) -> Result<Self, SiteError> {
        if interval.steps() < LEAST_INTERVAL.steps() || interval.steps() > MOST_INTERVAL.steps() {
            return Err(SiteError::Interval);
        }
        if major_every == 0 || major_every > MOST_MAJOR {
            return Err(SiteError::MajorEvery);
        }
        Ok(Self {
            interval,
            major_every,
        })
    }

    /// The interval.
    #[must_use]
    pub fn interval(&self) -> Length {
        self.interval
    }

    /// How many contours one major contour counts.
    #[must_use]
    pub fn major_every(&self) -> u32 {
        self.major_every
    }
}

/// One contour line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contour {
    /// Its elevation from the project's zero.
    pub elevation: Length,
    /// Whether it is a major contour.
    pub major: bool,
    /// Whether it closes on itself (round a hill or a hollow) rather than running from the outline
    /// to the outline.
    pub closed: bool,
    /// Its points `[x, y]` in grid steps, each the nearest step to the true point, in order along
    /// it; a closed line's first point is not repeated at its end.
    pub points: Vec<[i64; 2]>,
}

/// Where a contour crosses the ground's edges: at a corner exactly at its elevation, or between
/// the two corners of an edge (the lesser index first).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Corner(usize),
    Edge(usize, usize),
}

/// The surface's corners, sorted, and its faces by their corners' places in that list.
fn numbered(surface: &Surface) -> (Vec<[i64; 3]>, Vec<[usize; 3]>) {
    let corners: BTreeSet<[i64; 3]> = surface.faces().iter().flat_map(|f| f.corners).collect();
    let at: Vec<[i64; 3]> = corners.into_iter().collect();
    let faces = surface
        .faces()
        .iter()
        .map(|face| face.corners.map(|c| at.binary_search(&c).unwrap_or(0)))
        .collect();
    (at, faces)
}

/// Where the elevation is `k` on the edge from corner `p` (at or above `k`) to corner `q` (below
/// it), as its key.
fn crossing(p: usize, q: usize, zp: i64, k: i64) -> Key {
    if zp == k {
        Key::Corner(p)
    } else {
        Key::Edge(p.min(q), p.max(q))
    }
}

/// The segment of face `face` at elevation `k`, higher ground on its left, if the face crosses `k`
/// with ground below it; `None` otherwise, and for a segment of no length.
fn segment(at: &[[i64; 3]], face: [usize; 3], k: i64) -> Option<(Key, Key)> {
    let z = |v: usize| at.get(v).map_or(0, |p| p[2]);
    let [a, b, c] = face;
    let up = [z(a) >= k, z(b) >= k, z(c) >= k];
    // Turned so that the lone corner (the one on its side of k) comes first.
    let (lone, next, last) = match up {
        [true, true, true] | [false, false, false] => return None,
        [true, false, false] | [false, true, true] => (a, b, c),
        [false, true, false] | [true, false, true] => (b, c, a),
        [false, false, true] | [true, true, false] => (c, a, b),
    };
    let lone_up = z(lone) >= k;
    // The crossings on the lone corner's two edges. The lone corner and the two crossings are an
    // anticlockwise triangle of the face (each crossing a part of the way along an edge from the
    // lone corner), so the segment from the crossing on lone-next to the one on lone-last has the
    // lone corner on its left: run that way when the lone corner is up, the other way when down.
    let (first, second) = if lone_up {
        (
            crossing(lone, next, z(lone), k),
            crossing(lone, last, z(lone), k),
        )
    } else {
        (
            crossing(last, lone, z(last), k),
            crossing(next, lone, z(next), k),
        )
    };
    (first != second).then_some((first, second))
}

/// The point of `key` at elevation `k`, as `[x, y]` grid steps each rounded once to the nearest
/// (a half to the even).
fn point_of(at: &[[i64; 3]], key: Key, k: i64) -> Option<[i64; 2]> {
    match key {
        Key::Corner(v) => at.get(v).map(|p| [p[0], p[1]]),
        Key::Edge(p, q) => {
            let ([px, py, pz], [qx, qy, qz]) = (*at.get(p)?, *at.get(q)?);
            let den = i128::from(qz).checked_sub(i128::from(pz))?;
            let t = i128::from(k).checked_sub(i128::from(pz))?;
            let along = |from: i64, to: i64| {
                let span = i128::from(to).checked_sub(i128::from(from))?;
                let shift = nearest(t.checked_mul(span)?, den)?;
                i64::try_from(i128::from(from).checked_add(shift)?).ok()
            };
            Some([along(px, qx)?, along(py, qy)?])
        }
    }
}

/// `num / den` rounded to the nearest whole number, a half to the even; `None` for a zero `den`.
fn nearest(num: i128, den: i128) -> Option<i128> {
    let (num, den) = if den < 0 {
        (num.checked_neg()?, den.checked_neg()?)
    } else {
        (num, den)
    };
    let floor = num.checked_div_euclid(den)?;
    let rest = num.checked_rem_euclid(den)?;
    let twice = rest.checked_mul(2)?;
    Some(match twice.cmp(&den) {
        std::cmp::Ordering::Less => floor,
        std::cmp::Ordering::Greater => floor.checked_add(1)?,
        std::cmp::Ordering::Equal => {
            if floor.rem_euclid(2) == 0 {
                floor
            } else {
                floor.checked_add(1)?
            }
        }
    })
}

/// The segments at one elevation joined into lines, each as its keys in order and whether it
/// closes, as the module header says.
fn joined(segments: Vec<(Key, Key)>) -> Vec<(Vec<Key>, bool)> {
    // A segment and its reverse together bound no ground: both go.
    let mut count: BTreeMap<(Key, Key), i64> = BTreeMap::new();
    for (from, to) in segments {
        let reverse = count.get(&(to, from)).copied().unwrap_or(0);
        if reverse > 0 {
            count.insert((to, from), reverse.saturating_sub(1));
        } else {
            let own = count.entry((from, to)).or_insert(0);
            *own = own.saturating_add(1);
        }
    }
    let mut out_of: BTreeMap<Key, Vec<Key>> = BTreeMap::new();
    let mut into: BTreeMap<Key, i64> = BTreeMap::new();
    for ((from, to), n) in count {
        for _ in 0..n {
            out_of.entry(from).or_default().push(to);
            let slot = into.entry(to).or_insert(0);
            *slot = slot.saturating_add(1);
        }
    }
    let mut lines = Vec::new();
    // Open lines first, from each key with more segments leaving it than reaching it, least first.
    let starts: Vec<Key> = out_of
        .iter()
        .filter(|(key, out)| {
            i64::try_from(out.len()).unwrap_or(i64::MAX) > into.get(*key).copied().unwrap_or(0)
        })
        .map(|(key, _)| *key)
        .collect();
    for start in starts {
        while let Some(line) = follow(&mut out_of, start) {
            lines.push((line, false));
            let more = out_of.get(&start).is_some_and(|out| !out.is_empty());
            if !more {
                break;
            }
        }
    }
    // What is left closes: from the least key left.
    while let Some(start) = out_of
        .iter()
        .find(|(_, out)| !out.is_empty())
        .map(|(key, _)| *key)
    {
        let Some(mut line) = follow(&mut out_of, start) else {
            break;
        };
        if line.last() == Some(&start) && line.len() > 1 {
            line.pop();
        }
        lines.push((line, true));
    }
    lines
}

/// Follows unused segments from `start`, taking the least next key at each, until none leaves;
/// `None` when none leaves `start`.
fn follow(out_of: &mut BTreeMap<Key, Vec<Key>>, start: Key) -> Option<Vec<Key>> {
    let mut line = vec![start];
    let mut at = start;
    while let Some(out) = out_of.get_mut(&at) {
        let Some((least, _)) = out.iter().enumerate().min_by_key(|(_, to)| **to) else {
            break;
        };
        let to = out.swap_remove(least);
        line.push(to);
        at = to;
    }
    (line.len() > 1).then_some(line)
}

/// The contours of `surface` by `rule`, as the module header says.
///
/// # Errors
/// [`SiteError::TooManyContours`] when the rule draws more than [`MOST_CONTOURS`] elevations
/// between the lowest corner and the highest.
pub fn contours(surface: &Surface, rule: &ContourRule) -> Result<Vec<Contour>, SiteError> {
    let (at, faces) = numbered(surface);
    let step = rule.interval.steps();
    let low = at.iter().map(|p| p[2]).min().unwrap_or(0);
    let high = at.iter().map(|p| p[2]).max().unwrap_or(0);
    // The multiples of the interval from the least at or above the lowest corner to the greatest
    // at or below the highest.
    let first = ceil_div(low, step).ok_or(SiteError::Interval)?;
    let last = high.checked_div_euclid(step).ok_or(SiteError::Interval)?;
    let count = last
        .checked_sub(first)
        .and_then(|n| n.checked_add(1))
        .map_or(0, |n| u64::try_from(n).unwrap_or(0));
    if count > MOST_CONTOURS {
        return Err(SiteError::TooManyContours { count });
    }
    // The outline's edges, each by its corners' numbers, the lesser first: no contour runs along
    // one.
    let number = |p: &[i64; 3]| at.binary_search(p).ok();
    let ring: Vec<Option<usize>> = surface.outline().iter().map(number).collect();
    let rim: BTreeSet<(usize, usize)> = ring
        .iter()
        .zip(ring.iter().cycle().skip(1))
        .filter_map(|(p, q)| Some(((*p)?.min((*q)?), (*p)?.max((*q)?))))
        .collect();
    let along_rim = |seg: &(Key, Key)| match *seg {
        (Key::Corner(p), Key::Corner(q)) => rim.contains(&(p.min(q), p.max(q))),
        _ => false,
    };
    let mut by_level: BTreeMap<i64, Vec<(Key, Key)>> = BTreeMap::new();
    for face in &faces {
        let z = |v: usize| at.get(v).map_or(0, |p| p[2]);
        let lo = face.iter().map(|v| z(*v)).min().unwrap_or(0);
        let hi = face.iter().map(|v| z(*v)).max().unwrap_or(0);
        let (Some(from), Some(to)) = (ceil_div(lo, step), hi.checked_div_euclid(step)) else {
            continue;
        };
        for n in from..=to {
            if let Some(k) = n.checked_mul(step)
                && let Some(seg) = segment(&at, *face, k)
                && !along_rim(&seg)
            {
                by_level.entry(n).or_default().push(seg);
            }
        }
    }
    let every = i64::from(rule.major_every);
    let mut out = Vec::new();
    for (n, segments) in by_level {
        let Some(k) = n.checked_mul(step) else {
            continue;
        };
        let major = n.checked_rem_euclid(every) == Some(0);
        let mut lines: Vec<Contour> = joined(segments)
            .into_iter()
            .filter_map(|(keys, closed)| {
                let mut points: Vec<[i64; 2]> = Vec::with_capacity(keys.len());
                for key in keys {
                    let p = point_of(&at, key, k)?;
                    if points.last() != Some(&p) {
                        points.push(p);
                    }
                }
                if closed && points.len() > 1 && points.first() == points.last() {
                    points.pop();
                }
                (points.len() > 1).then_some(Contour {
                    elevation: Length::from_steps(k),
                    major,
                    closed,
                    points,
                })
            })
            .collect();
        for line in &mut lines {
            if line.closed {
                // A closed line starts at its least point, keeping its way round.
                if let Some((least, _)) = line.points.iter().enumerate().min_by_key(|(_, p)| **p) {
                    line.points.rotate_left(least);
                }
            }
        }
        lines.sort_by(|a, b| a.points.cmp(&b.points));
        out.extend(lines);
    }
    Ok(out)
}

/// `n / d` rounded up, for `d` above zero; `None` for `d` at or below zero.
fn ceil_div(n: i64, d: i64) -> Option<i64> {
    if d <= 0 {
        return None;
    }
    let floor = n.checked_div_euclid(d)?;
    if n.checked_rem_euclid(d)? == 0 {
        Some(floor)
    } else {
        floor.checked_add(1)
    }
}
