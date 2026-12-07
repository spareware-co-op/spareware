//! Trim and extend (plan job 25.7; construct-standard 08-modify.md, "Trim/Extend"): walls made to
//! meet at a corner, or to run to a boundary line, by moving one end of each.
//!
//! As in the other program (read in it on 7 Dec 2026): each wall is picked by a click on the part
//! of it to keep. Where its line crosses the other line (the other wall's, or the boundary's, each
//! taken as a whole line, past its ends), the end on the far side of the crossing from the click
//! goes to the crossing: a wall that stops short is lengthened, and one that runs past is cut
//! back to it, the part clicked kept. So two walls that stop short of a corner both run to it, and
//! two that cross keep the arms clicked.
//!
//! - [`to_corner`]: two walls, each run to where its line crosses the other's.
//! - [`to_line`]: each of one or more walls run to a boundary line (Trim/Extend Single and
//!   Multiple: the page sends the line of the wall, the grid or the plane picked as the boundary).
//!
//! The crossing is worked out as whole numbers and rounded once to the nearest grid step, a half
//! away from zero, so the two walls of a corner land on one point and are joined there (joins are
//! found from where walls meet, construct-regen's `joins`). Each end is moved by [`ends::moved_ends`],
//! so what a moved end carries goes with it: another straight wall that ends on it, and the
//! offsets of what is hosted on a wall whose start moved (kept from the end that stayed). The
//! server's command then asks each wall whether what it hosts still fits it, and refuses in its
//! words a door that would be left off a wall cut back.
//!
//! Refused in words, naming the wall: a record that is not a straight wall (curved walls and
//! lines are a later part of job 25.7: a curved wall is refused, never trimmed wrongly), a wall
//! that runs parallel to the line it is to meet, a wall left with no length, the same wall picked
//! twice, and a trim that changes nothing.
//!
//! Why written here: the rounding is the grid's own (no floating point in what is stored), and
//! num-bigint (MIT OR Apache-2.0) holds the numbers, as for align and offset.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "whole numbers of any size cannot overflow, and every divisor here is above zero"
)]

use crate::align::{Line, big, cross, minus, nearest, square, steps};
use crate::ends::{self, wall_ends};
use crate::error::ModifyError;
use crate::exact::Steps;
use crate::select::Plan;
use construct_model::element::Element;
use kit_core::Id;
use num_bigint::BigInt;
use num_traits::{Signed, Zero};
use std::collections::BTreeMap;

/// A wall to trim or extend, and a point clicked on the part of it to keep.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pick {
    /// The wall.
    pub wall: Id,
    /// A point on the part to keep, in the model's plan.
    pub keep: Steps,
}

/// Two walls run to the corner where their lines cross (Trim/Extend to Corner).
///
/// # Errors
///
/// [`ModifyError::Missing`] for a wall not in the document; [`ModifyError::Refused`] for the same
/// wall twice, a record that is not a straight wall, walls that run parallel, a wall left with no
/// length, and two walls that meet at that corner already; [`ModifyError::PastLimit`] and
/// [`ModifyError::TooLarge`] for a corner past what the model holds.
pub fn to_corner(
    document: &BTreeMap<Id, Element>,
    first: &Pick,
    second: &Pick,
) -> Result<Plan, ModifyError> {
    let one = straight(document, &first.wall)?;
    if first.wall == second.wall {
        return Err(refused(
            one.0,
            "pick two different walls to trim or extend to a corner",
        ));
    }
    let two = straight(document, &second.wall)?;
    let cuts = [
        cut(one.0, one.1, two.1, first.keep)?,
        cut(two.0, two.1, one.1, second.keep)?,
    ];
    let mut work = Work::of(document);
    for (pick, (end, at)) in [first, second].into_iter().zip(cuts) {
        work.run_to(&pick.wall, end, at)?;
    }
    if work.is_empty() {
        return Err(refused(
            one.0,
            &format!("it already meets {} at that corner", two.0.name),
        ));
    }
    Ok(work.plan())
}

/// Each wall picked run to the boundary `line` (Trim/Extend Single, and Multiple with more than
/// one): a wall that ends on it already is left as it is.
///
/// # Errors
///
/// [`ModifyError::Nothing`] for no wall; [`ModifyError::Missing`] for a wall not in the document;
/// [`ModifyError::NoDirection`] for a boundary of one point; [`ModifyError::Refused`] for a wall
/// picked twice, a record that is not a straight wall, one parallel to the boundary, one left
/// with no length, and walls that all end on the boundary already; [`ModifyError::PastLimit`] and
/// [`ModifyError::TooLarge`] for a point past what the model holds.
pub fn to_line(
    document: &BTreeMap<Id, Element>,
    line: Line,
    picks: &[Pick],
) -> Result<Plan, ModifyError> {
    let [a, b] = line;
    if a == b {
        return Err(ModifyError::NoDirection);
    }
    let Some(first) = picks.first() else {
        return Err(ModifyError::Nothing);
    };
    let mut work = Work::of(document);
    let mut seen = Vec::new();
    for pick in picks {
        if seen.contains(&&pick.wall) {
            let (record, _) = straight(document, &pick.wall)?;
            return Err(refused(record, "it is picked twice"));
        }
        seen.push(&pick.wall);
        // Each wall is read as the walls trimmed before it left it.
        let (record, ends) = straight(&work.document, &pick.wall)?;
        let (end, at) = cut(record, ends, line, pick.keep)?;
        work.run_to(&pick.wall, end, at)?;
    }
    if work.is_empty() {
        let (record, _) = straight(document, &first.wall)?;
        return Err(refused(record, "it already ends on that line"));
    }
    Ok(work.plan())
}

/// The record of `wall` and its two ends in the model, refused unless it is a straight wall.
fn straight<'a>(
    document: &'a BTreeMap<Id, Element>,
    wall: &Id,
) -> Result<(&'a Element, [Steps; 2]), ModifyError> {
    let record = document
        .get(wall)
        .ok_or_else(|| ModifyError::Missing(wall.clone()))?;
    match wall_ends(record)? {
        Some((true, ends)) => Ok((record, ends)),
        Some((false, _)) => Err(refused(
            record,
            "it is a curved wall, which trim and extend do not change yet",
        )),
        None => Err(refused(
            record,
            "it is not a wall: trim and extend change walls",
        )),
    }
}

fn refused(record: &Element, why: &str) -> ModifyError {
    ModifyError::Refused {
        element: record.name.clone(),
        why: why.to_owned(),
    }
}

/// Which end of the wall from `start` to `end` goes where its line crosses `line`, and that point,
/// the nearest grid step to it: the end on the far side of the crossing from `keep`.
fn cut(
    record: &Element,
    [start, end]: [Steps; 2],
    line: Line,
    keep: Steps,
) -> Result<(usize, Steps), ModifyError> {
    let run = minus(&big(start), &big(end));
    let [on, to] = line;
    let other = minus(&big(on), &big(to));
    // The crossing is start + run * part / whole, where part = (on - start) x other and
    // whole = run x other.
    let mut whole = cross(&run, &other);
    if whole.is_zero() {
        return Err(refused(
            record,
            "it runs parallel to the line it is to meet, so it never reaches it",
        ));
    }
    let mut part = cross(&minus(&big(start), &big(on)), &other);
    if whole.is_negative() {
        whole = -whole;
        part = -part;
    }
    let [sx, sy] = big(start);
    let [dx, dy] = &run;
    let at = steps([
        sx + nearest(&(&part * dx), &whole),
        sy + nearest(&(&part * dy), &whole),
    ])?;
    // How far along the wall `keep` is, kept / |run|^2, against the crossing's part / whole: the
    // kept part is the start's side when it is before the crossing, so the end goes there; else
    // the start does.
    let kept = dot(&minus(&big(start), &big(keep)), &run);
    Ok((usize::from(kept * &whole < &part * square(&run)), at))
}

/// `u . v`.
fn dot(u: &[BigInt; 2], v: &[BigInt; 2]) -> BigInt {
    let [ux, uy] = u;
    let [vx, vy] = v;
    ux * vx + uy * vy
}

/// The walls moved so far, one after another, each read as the ones before left it.
struct Work {
    document: BTreeMap<Id, Element>,
    changed: BTreeMap<Id, Element>,
    hosts: std::collections::BTreeSet<Id>,
}

impl Work {
    fn of(document: &BTreeMap<Id, Element>) -> Self {
        Self {
            document: document.clone(),
            changed: BTreeMap::new(),
            hosts: std::collections::BTreeSet::new(),
        }
    }

    /// `wall`'s end `end` moved to `at`, unless it is there already.
    fn run_to(&mut self, wall: &Id, end: usize, at: Steps) -> Result<(), ModifyError> {
        let (_, now) = straight(&self.document, wall)?;
        if now.get(end) == Some(&at) {
            return Ok(());
        }
        let mut to = [None, None];
        if let Some(slot) = to.get_mut(end) {
            *slot = Some(at);
        }
        let plan = ends::moved_ends(&self.document, wall, to)?;
        self.hosts.extend(plan.hosts);
        for record in plan.changed {
            self.document.insert(record.id.clone(), record.clone());
            self.changed.insert(record.id.clone(), record);
        }
        Ok(())
    }

    fn is_empty(&self) -> bool {
        self.changed.is_empty()
    }

    fn plan(self) -> Plan {
        Plan {
            changed: self.changed.into_values().collect(),
            made: Vec::new(),
            hosts: self.hosts,
        }
    }
}
