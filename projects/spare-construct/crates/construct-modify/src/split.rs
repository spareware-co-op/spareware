//! Split (plan job 25.7; construct-standard 08-modify.md, "Split Element" and "Split with Gap"):
//! one straight wall cut into two at a point, with a gap between them, or with a piece cut out.
//!
//! As in the other program (read in it on 7 Dec 2026): the piece on the wall's start side keeps the
//! wall's ID, and the other is a new wall, its ID the one the command names, with the same type,
//! parameters and level; each element hosted on the wall stays on the piece it stands on, at the
//! same place; a plain split leaves the two pieces joined end to end, and a split with a gap
//! leaves joins disallowed at the two ends at the gap.
//!
//! - [`Cut::At`]: one point; the cut is where the point falls square onto the wall's line.
//! - [`Cut::Gap`]: a point and a gap, the gap centred on the point.
//! - [`Cut::Between`]: two points (Delete Inner Segment): the part between the two is cut away.
//!
//! The cut is the nearest grid step to where the point falls square onto the wall's line, worked
//! out as whole numbers and rounded once. A gap's half off the axes is a square root: each of its
//! two numbers is the nearest whole step to its exact value, and the gap's two ends are the cut
//! less and plus that half, so the gap is centred on the cut to the step. An element hosted past
//! the cut has its offset along the new piece's face shortened by the new piece's start's distance
//! from the wall's start, the nearest step to it (as [`crate::ends`] does). Whether a hosted
//! element still fits its piece (one standing across the cut, or in a gap) is the builder's rule:
//! the server's command asks each piece and refuses in its words.
//!
//! A wall's joining (its ends' joins allowed or disallowed, when each came to its joint, and its
//! choices for its joints) is split with it: the wall keeps its start's, the new piece takes its
//! end's, and the two ends at
//! the cut are allowed (a plain split, or a piece cut out) or disallowed (a gap). The new piece
//! has the wall's choices for its joints, the wall's own ID in a choice naming it as the first
//! wall of a joint changed to the new piece's.
//!
//! Refused in words, naming the wall: a record that is not a straight wall (curved walls and
//! lines are a later part of job 25.7: refused, never split wrongly), a cut at or past an end, a
//! gap of no length or as long as the wall, two points of Delete Inner Segment that fall on one
//! place, and a new piece's ID already in the model.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "whole numbers of any size cannot overflow, and every divisor here is above zero"
)]

use crate::align::{big, minus, nearest, nearest_over_root, square, steps};
use crate::ends::{BITS, fixed_length, wall_ends, with_ends};
use crate::error::ModifyError;
use crate::exact::Steps;
use crate::select::{Plan, hosted_on};
use construct_model::element::Element;
use construct_params::{Length, Value};
use construct_regen::hosting::{self, ALONG_KEY, Hosting};
use construct_walls::joining::{JOINING, Joining};
use kit_core::Id;
use num_bigint::BigInt;
use std::collections::{BTreeMap, BTreeSet};

/// Where a wall is cut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cut {
    /// At the point where this point falls onto the wall's line.
    At(Steps),
    /// With a gap this many steps long, centred where this point falls onto the wall's line.
    Gap(Steps, i64),
    /// The part between where these two points fall onto the wall's line cut away.
    Between(Steps, Steps),
}

/// `wall` cut into two (this module's header), the new piece's ID `piece`.
///
/// # Errors
///
/// [`ModifyError::Missing`] for a wall not in the document; [`ModifyError::Taken`] for a `piece`
/// already in it; [`ModifyError::Refused`] for a record that is not a straight wall, a cut at or
/// past an end, a gap of no length or too long, and two points that fall on one place;
/// [`ModifyError::TooLarge`] for a number past what a coordinate holds.
pub fn split(
    document: &BTreeMap<Id, Element>,
    wall: &Id,
    cut: &Cut,
    piece: &Id,
) -> Result<Plan, ModifyError> {
    let record = document
        .get(wall)
        .ok_or_else(|| ModifyError::Missing(wall.clone()))?;
    let refused = |why: &str| ModifyError::Refused {
        element: record.name.clone(),
        why: why.to_owned(),
    };
    let [s, e] = match wall_ends(record)? {
        Some((true, ends)) => ends,
        Some((false, _)) => {
            return Err(refused("it is a curved wall, which split does not cut yet"));
        }
        None => return Err(refused("it is not a wall: split cuts walls")),
    };
    if document.contains_key(piece) {
        return Err(ModifyError::Taken { id: piece.clone() });
    }
    let line = Line::of(s, e);
    let (to, from, gap) = cut_at(&line, cut, &refused)?;

    let joining =
        Joining::from_json(record.recipe.args.get(JOINING)).map_err(|e| ModifyError::Refused {
            element: record.name.clone(),
            why: e.to_string(),
        })?;
    let [start_allowed, end_allowed] = joining.allowed;
    let [start_arrived, end_arrived] = joining.arrived;
    let mut kept = with_ends(record, [s, to])?;
    write_joining(
        &mut kept,
        &Joining {
            allowed: [start_allowed, !gap],
            with: joining.with.clone(),
            // Its start came where it was; its end, new at the cut, is stamped with the split's
            // entry (construct-api's arrivals).
            arrived: [start_arrived, 0],
            // Each piece keeps the displays as it keeps the choices: read where it meets.
            display: joining.display.clone(),
        },
    );
    let mut made = with_ends(record, [from, e])?;
    made.id = piece.clone();
    made.name = piece.to_string();
    let mut with = joining.with;
    for choice in with.values_mut() {
        if choice.first.as_deref() == Some(wall.as_str()) {
            choice.first = Some(piece.to_string());
        }
    }
    write_joining(
        &mut made,
        &Joining {
            allowed: [!gap, end_allowed],
            with,
            // Its end is the wall's own, so it came there when the wall's did; its start, new at
            // the cut, is stamped with the split's entry (construct-api's arrivals).
            arrived: [0, end_arrived],
            display: joining.display,
        },
    );

    // What stands past the cut goes onto the new piece, along it from the new piece's start.
    let into = distance([s, from])?;
    let mut changed: BTreeMap<Id, Element> = BTreeMap::new();
    changed.insert(wall.clone(), kept);
    for (id, on) in document {
        let Ok(Some(Hosting::OnFace { host, along, .. })) = hosting::read(on) else {
            continue;
        };
        if host != *wall || along.steps() < into {
            continue;
        }
        let mut moved = on.clone();
        hosted_on(&mut moved, wall, piece);
        let along = along
            .steps()
            .checked_sub(into)
            .ok_or(ModifyError::TooLarge)?;
        moved.props.insert(
            ALONG_KEY.to_owned(),
            Value::Length(Length::from_steps(along)).stored(),
        );
        changed.insert(id.clone(), moved);
    }
    Ok(Plan {
        changed: changed.into_values().collect(),
        made: vec![made],
        hosts: BTreeSet::from([wall.clone(), piece.clone()]),
    })
}

/// Where `cut` leaves the wall of `line`: the kept part's new end, the new piece's start, and
/// whether there is a gap between them.
fn cut_at(
    line: &Line,
    cut: &Cut,
    refused: &dyn Fn(&str) -> ModifyError,
) -> Result<(Steps, Steps, bool), ModifyError> {
    Ok(match *cut {
        Cut::At(point) => {
            let at = line.inside(point).ok_or_else(|| refused(AT_AN_END))?;
            (at, at, false)
        }
        Cut::Gap(point, length) => {
            if length <= 0 {
                return Err(refused("a gap is a length above zero"));
            }
            line.inside(point).ok_or_else(|| refused(AT_AN_END))?;
            let [before, after] = line.gap(point, length)?;
            if !line.within(before) || !line.within(after) {
                return Err(refused("the gap would reach past an end of it"));
            }
            (before, after, true)
        }
        Cut::Between(one, two) => {
            let one = line.inside(one).ok_or_else(|| refused(AT_AN_END))?;
            let two = line.inside(two).ok_or_else(|| refused(AT_AN_END))?;
            if one == two {
                return Err(refused(
                    "the two points fall on one place: pick two places to cut the part between",
                ));
            }
            if line.before(one, two) {
                (one, two, false)
            } else {
                (two, one, false)
            }
        }
    })
}

const AT_AN_END: &str = "the cut is at or past an end of it: cut it between its ends";

/// `record`'s recipe with `joining` (none written for the default).
fn write_joining(record: &mut Element, joining: &Joining) {
    match joining.to_json() {
        Some(value) => {
            record.recipe.args.insert(JOINING.to_owned(), value);
        }
        None => {
            record.recipe.args.remove(JOINING);
        }
    }
}

/// The nearest grid step to the length from `a` to `b`.
fn distance(line: [Steps; 2]) -> Result<i64, ModifyError> {
    let half = 1_u128 << (BITS - 1);
    let steps = (fixed_length(line)? + half) >> BITS;
    i64::try_from(steps).map_err(|_| ModifyError::TooLarge)
}

/// A wall's line from `s` to `e`, as whole numbers.
struct Line {
    s: [BigInt; 2],
    d: [BigInt; 2],
    length: BigInt,
}

impl Line {
    fn of(s: Steps, e: Steps) -> Self {
        let d = minus(&big(s), &big(e));
        let length = square(&d);
        Self {
            s: big(s),
            d,
            length,
        }
    }

    /// How far along the line `point` falls, times `|d|^2`.
    fn along(&self, point: Steps) -> BigInt {
        let [ux, uy] = minus(&self.s, &big(point));
        let [dx, dy] = &self.d;
        ux * dx + uy * dy
    }

    /// The nearest grid step to where `point` falls square onto the line, when that is strictly
    /// between the ends and is not an end once rounded; else none.
    fn inside(&self, point: Steps) -> Option<Steps> {
        let t = self.along(point);
        if t <= BigInt::ZERO || t >= self.length {
            return None;
        }
        let at = self.at(&t).ok()?;
        self.within(at).then_some(at)
    }

    /// The nearest grid step to `s + d t / |d|^2`.
    fn at(&self, t: &BigInt) -> Result<Steps, ModifyError> {
        let [sx, sy] = &self.s;
        let [dx, dy] = &self.d;
        steps([
            sx + nearest(&(t * dx), &self.length),
            sy + nearest(&(t * dy), &self.length),
        ])
    }

    /// Whether `point` falls strictly between the ends.
    fn within(&self, point: Steps) -> bool {
        let t = self.along(point);
        t > BigInt::ZERO && t < self.length
    }

    /// Whether `a` falls before `b` along the line.
    fn before(&self, a: Steps, b: Steps) -> bool {
        self.along(a) < self.along(b)
    }

    /// The two ends of a gap `length` steps long centred where `point` falls on the line.
    fn gap(&self, point: Steps, length: i64) -> Result<[Steps; 2], ModifyError> {
        let centre = self.at(&self.along(point))?;
        let [dx, dy] = &self.d;
        // Half the gap along d: length d / (2 |d|), each number the nearest step.
        let four = &self.length * 4;
        let half = [
            nearest_over_root(&(BigInt::from(length) * dx), &four),
            nearest_over_root(&(BigInt::from(length) * dy), &four),
        ];
        let [cx, cy] = big(centre);
        let [hx, hy] = half;
        Ok([steps([&cx - &hx, &cy - &hy])?, steps([cx + hx, cy + hy])?])
    }
}
