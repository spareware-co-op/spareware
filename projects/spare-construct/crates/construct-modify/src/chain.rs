//! A chain of joined walls offset at once (plan job 25.6, piece A214): what Offset does with Tab,
//! as main read it in the other program (7 Dec). The walls named are put in order along the chain
//! by the ends they share (they must make one chain, open or closed). Each goes square to its own
//! line by the distance, all to the same side of the chain: the side the given point is on of the
//! wall picked first. Where two walls of the chain met, their new lines meet; a free end of an open
//! chain goes straight across.
//!
//! - Moved (Copy off): each wall takes its new ends. What a wall hosts keeps its place along the
//!   wall's line and moves only square to it: its offset along the wall, measured from the wall's
//!   start, changes by how far the start moved along the line (a door on a wall whose start was the
//!   corner keeps its distance from the end that did not move).
//! - Copied (Copy on): each wall is copied with what it hosts, as `modify.copy` copies it, by its
//!   own move; then each copy takes its new ends and what it hosts the same change along it. The
//!   copies are joined at their own corners.
//!
//! Every move is [`crate::align::offset`]'s, the nearest whole step on each axis; each corner is
//! where the two moved lines meet, the nearest whole step to it, so a corner is within a step of
//! the exact one. A wall named twice is the one wall. Refused by name: a record that is not a
//! straight wall (a curved wall is not offset as a concentric arc yet), walls that are not one
//! chain (no point where more than two meet: the chain stops at a T), a side point on the picked
//! wall's line, an offset that turns a wall over (its new ends running the other way), something
//! hosted by its position rather than by an offset along its wall, something hosted that the
//! offset would leave off its wall's end, and what [`crate::align::offset`] and
//! [`crate::select::plan`] refuse.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "whole numbers of any size cannot overflow, and every divisor here is above zero"
)]

use crate::ModifyError;
use crate::align::{big, cross, minus, nearest, nearest_over_root, offset, square, steps};
use crate::ends::{wall_ends, with_ends};
use crate::exact::{Motion, Steps};
use crate::kinds::Sense;
use crate::select::{Copies, Plan, Request, plan};
use construct_model::element::Element;
use construct_params::{Length, Value};
use construct_regen::hosting::{self, ALONG_KEY, Hosting};
use kit_core::Id;
use num_bigint::BigInt;
use num_traits::{Signed, Zero};
use std::collections::BTreeMap;

/// One wall of the chain in the chain's order: its ID, its ends in the model, and whether the chain
/// runs from its end to its start.
struct Link {
    id: Id,
    ends: [Steps; 2],
    reversed: bool,
}

impl Link {
    /// Its ends in the chain's direction of travel.
    fn along(&self) -> [Steps; 2] {
        let [start, end] = self.ends;
        if self.reversed {
            [end, start]
        } else {
            [start, end]
        }
    }
}

/// `walls` in order along the chain they make; whether the chain closes on itself.
fn ordered(
    document: &BTreeMap<Id, Element>,
    walls: &[Id],
) -> Result<(Vec<Link>, bool), ModifyError> {
    let mut left: Vec<(Id, [Steps; 2])> = Vec::with_capacity(walls.len());
    for id in walls {
        let record = document
            .get(id)
            .ok_or_else(|| ModifyError::Missing(id.clone()))?;
        match wall_ends(record)? {
            Some((true, ends)) => left.push((id.clone(), ends)),
            _ => {
                return Err(ModifyError::Refused {
                    element: record.name.clone(),
                    why: "only straight walls are offset as a chain".to_owned(),
                });
            }
        }
    }
    let count = |p: Steps, all: &[(Id, [Steps; 2])]| {
        all.iter()
            .flat_map(|(_, ends)| ends.iter())
            .filter(|&&q| q == p)
            .count()
    };
    // An open chain starts at an end no other wall shares; a closed one anywhere.
    let start = left
        .iter()
        .flat_map(|(_, ends)| ends.iter().copied())
        .find(|&p| count(p, &left) == 1);
    let closed = start.is_none();
    let mut at = match start {
        Some(p) => p,
        None => left
            .first()
            .map(|(_, [s, _])| *s)
            .ok_or(ModifyError::Nothing)?,
    };
    let mut links = Vec::with_capacity(left.len());
    while !left.is_empty() {
        let Some(k) = left.iter().position(|(_, ends)| ends.contains(&at)) else {
            return Err(not_one_chain(document, walls));
        };
        let (id, ends) = left.remove(k);
        let [s, e] = ends;
        let reversed = e == at;
        at = if reversed { s } else { e };
        links.push(Link { id, ends, reversed });
    }
    // The walk took every wall, each from where the one before it ended; a chain still has no point
    // where more than two walls meet (a loop with a tail, or two loops at a corner, walks through).
    let met = |p: &Steps| {
        links
            .iter()
            .flat_map(|l| l.ends.iter())
            .filter(|&q| q == p)
            .count()
    };
    if links.iter().flat_map(|l| l.ends.iter()).any(|p| met(p) > 2) {
        return Err(not_one_chain(document, walls));
    }
    Ok((links, closed))
}

/// The refusal of walls that do not make one chain, naming the first.
fn not_one_chain(document: &BTreeMap<Id, Element>, walls: &[Id]) -> ModifyError {
    let name = walls
        .first()
        .and_then(|id| document.get(id))
        .map_or_else(String::new, |record| record.name.clone());
    ModifyError::Refused {
        element: name,
        why: "the walls named are not one chain, each ending where the next begins".to_owned(),
    }
}

/// Where the line through `a` running along `d` meets the line through `b` running along `e`, the
/// nearest whole step; none where they run the same way.
fn meeting(
    a: Steps,
    d: &[BigInt; 2],
    b: Steps,
    e: &[BigInt; 2],
) -> Result<Option<Steps>, ModifyError> {
    let den = cross(d, e);
    if den.is_zero() {
        return Ok(None);
    }
    // a + t d on the second line: t = (e x (b - a)) / (e x d) = (e x (b - a)) / -den.
    let num = cross(e, &minus(&big(a), &big(b)));
    let (num, den) = if den.is_positive() {
        (-num, den)
    } else {
        (num, -den)
    };
    let [ax, ay] = big(a);
    let [dx, dy] = d;
    steps([
        nearest(&(ax * &den + dx * &num), &den),
        nearest(&(ay * &den + dy * &num), &den),
    ])
    .map(Some)
}

/// Each wall's new ends, in its own start and end order, and its move square to its line.
fn new_ends(
    links: &[Link],
    closed: bool,
    picked: &Id,
    distance: i64,
    toward: Steps,
) -> Result<Vec<([Steps; 2], Steps)>, ModifyError> {
    let first = links
        .iter()
        .find(|l| l.id == *picked)
        .ok_or_else(|| ModifyError::Missing(picked.clone()))?;
    let [from, to] = first.along();
    let travel = minus(&big(from), &big(to));
    let side = cross(&travel, &minus(&big(from), &big(toward)));
    if side.is_zero() {
        return Err(ModifyError::OnTheLine);
    }
    // Each wall's move: to the same side of the chain's travel as `toward` is of the picked wall.
    let mut moves = Vec::with_capacity(links.len());
    for link in links {
        let [a, b] = link.along();
        let [dx, dy] = [b[0].checked_sub(a[0]), b[1].checked_sub(a[1])];
        let (Some(dx), Some(dy)) = (dx, dy) else {
            return Err(ModifyError::TooLarge);
        };
        // A point left of the travel, or right of it, of this wall.
        let (nx, ny) = if side.is_positive() {
            (-dy, dx)
        } else {
            (dy, -dx)
        };
        let point = [
            a[0].checked_add(nx).ok_or(ModifyError::TooLarge)?,
            a[1].checked_add(ny).ok_or(ModifyError::TooLarge)?,
        ];
        moves.push(offset([a, b], distance, point)?);
    }
    let shifted = |p: Steps, v: Steps| -> Result<Steps, ModifyError> {
        Ok([
            p[0].checked_add(v[0]).ok_or(ModifyError::TooLarge)?,
            p[1].checked_add(v[1]).ok_or(ModifyError::TooLarge)?,
        ])
    };
    let count = links.len();
    let mut out = Vec::with_capacity(count);
    for (k, link) in links.iter().enumerate() {
        let [a, b] = link.along();
        let step = *moves.get(k).ok_or(ModifyError::NoDirection)?;
        let direction = minus(&big(a), &big(b));
        // The corner with the wall before and after it, where the chain joins them.
        let corner = |other: usize, at: Steps| -> Result<Steps, ModifyError> {
            let link_o = links.get(other).ok_or(ModifyError::NoDirection)?;
            let [oa, ob] = link_o.along();
            let ov = *moves.get(other).ok_or(ModifyError::NoDirection)?;
            let od = minus(&big(oa), &big(ob));
            match meeting(shifted(a, step)?, &direction, shifted(oa, ov)?, &od)? {
                Some(p) => Ok(p),
                None => shifted(at, step),
            }
        };
        let start = if k == 0 && !closed {
            shifted(a, step)?
        } else {
            corner(if k == 0 { count - 1 } else { k - 1 }, a)?
        };
        let end = if k + 1 == count && !closed {
            shifted(b, step)?
        } else {
            corner(if k + 1 == count { 0 } else { k + 1 }, b)?
        };
        let ends = if link.reversed {
            [end, start]
        } else {
            [start, end]
        };
        out.push((ends, step));
    }
    Ok(out)
}

/// How far a wall's start moved along its own line, from where its move took it to where the
/// chain puts it: the nearest whole step.
fn along_shift(was: [Steps; 2], now_start: Steps, moved: Steps) -> Result<i64, ModifyError> {
    let [s, e] = was;
    let direction = minus(&big(s), &big(e));
    let length = square(&direction);
    if length.is_zero() {
        return Err(ModifyError::NoDirection);
    }
    let from = [
        s[0].checked_add(moved[0]).ok_or(ModifyError::TooLarge)?,
        s[1].checked_add(moved[1]).ok_or(ModifyError::TooLarge)?,
    ];
    let shift = minus(&big(from), &big(now_start));
    let [dx, dy] = &direction;
    let [sx, sy] = shift;
    let dot = sx * dx + sy * dy;
    i64::try_from(nearest_over_root(&dot, &length)).map_err(|_| ModifyError::TooLarge)
}

/// `record`, hosted on a face of a wall at an offset along it, with that offset less `shift`:
/// refused when that would put it off the wall, before its start or past its end at `ends`.
fn shifted_along(record: &Element, shift: i64, ends: [Steps; 2]) -> Result<Element, ModifyError> {
    let Ok(Some(Hosting::OnFace { along, .. })) = hosting::read(record) else {
        return Ok(record.clone());
    };
    let along = along
        .steps()
        .checked_sub(shift)
        .ok_or(ModifyError::TooLarge)?;
    let [start, end] = ends;
    let length = square(&minus(&big(start), &big(end)));
    if along < 0 || BigInt::from(along).pow(2) > length {
        return Err(ModifyError::Refused {
            element: record.name.clone(),
            why: "the offset would leave it off its wall's end: offset the chain by less, or \
                  move it along its wall first"
                .to_owned(),
        });
    }
    let mut out = record.clone();
    out.props.insert(
        ALONG_KEY.to_owned(),
        Value::Length(Length::from_steps(along)).stored(),
    );
    Ok(out)
}

/// Refused when the chain's offset turns a wall over: its new ends run the other way along its
/// line, or meet (an offset past where the walls beside it cross).
fn not_turned(
    links: &[Link],
    ends: &[([Steps; 2], Steps)],
    document: &BTreeMap<Id, Element>,
) -> Result<(), ModifyError> {
    for (link, (now, _)) in links.iter().zip(ends) {
        let [s, e] = link.ends;
        let [ns, ne] = *now;
        let [dx, dy] = minus(&big(s), &big(e));
        let [nx, ny] = minus(&big(ns), &big(ne));
        if (dx * nx + dy * ny).is_positive() {
            continue;
        }
        let name = document
            .get(&link.id)
            .map_or_else(|| link.id.to_string(), |record| record.name.clone());
        return Err(ModifyError::Refused {
            element: name,
            why: "offsetting the chain that far turns this wall over, past where the walls beside \
                  it meet: offset it by less"
                .to_owned(),
        });
    }
    Ok(())
}

/// What is hosted on `wall` by its position, not by an offset along it, refused by name as a move
/// refuses it ([`crate::plan`]): the chain cannot keep it on its wall.
fn none_by_position(document: &BTreeMap<Id, Element>, wall: &Id) -> Result<(), ModifyError> {
    for record in document.values() {
        if let Ok(Some(hosting @ Hosting::ByPosition { .. })) = hosting::read(record)
            && hosting.host() == wall
        {
            return Err(ModifyError::ByPosition {
                element: record.name.clone(),
            });
        }
    }
    Ok(())
}

/// The host a record is on a face of, if any.
fn host_of(record: &Element) -> Option<Id> {
    match hosting::read(record) {
        Ok(Some(Hosting::OnFace { host, .. })) => Some(host),
        _ => None,
    }
}

/// The chain of `walls` offset by `distance` steps to the side `toward` is on of `picked` (this
/// module's header), moved, or copied with copies named from `copy`.
///
/// # Errors
///
/// This module's header's refusals.
pub fn offset_chain(
    document: &BTreeMap<Id, Element>,
    sense: &dyn Sense,
    picked: &Id,
    walls: &[Id],
    distance: i64,
    toward: Steps,
    copy: Option<&str>,
) -> Result<Plan, ModifyError> {
    // A wall named twice is the one wall.
    let mut named: Vec<Id> = Vec::with_capacity(walls.len());
    for id in walls {
        if !named.contains(id) {
            named.push(id.clone());
        }
    }
    if named.is_empty() {
        return Err(ModifyError::Nothing);
    }
    let (links, closed) = ordered(document, &named)?;
    let ends = new_ends(&links, closed, picked, distance, toward)?;
    not_turned(&links, &ends, document)?;
    let mut out = Plan::default();
    for (k, (link, (now, moved))) in links.iter().zip(&ends).enumerate() {
        let record = document
            .get(&link.id)
            .ok_or_else(|| ModifyError::Missing(link.id.clone()))?;
        let [now_start, _] = *now;
        let shift = along_shift(link.ends, now_start, *moved)?;
        match copy {
            None => {
                none_by_position(document, &link.id)?;
                out.changed.push(with_ends(record, *now)?);
                // Each thing it hosts is checked against its new ends, and written again only
                // when its offset along it changes.
                for on in document.values() {
                    if host_of(on).as_ref() == Some(&link.id) {
                        let kept = shifted_along(on, shift, *now)?;
                        if shift != 0 {
                            out.changed.push(kept);
                        }
                    }
                }
                out.hosts.insert(link.id.clone());
            }
            Some(key) => {
                let request = Request::Copy(Copies {
                    key: format!("{key}.{}", k.checked_add(1).ok_or(ModifyError::TooLarge)?),
                    motions: vec![Motion::by(*moved)],
                });
                let made = plan(document, std::slice::from_ref(&link.id), &request, sense)?;
                // The wall's copy is the one made from it; what was on it is on the copy now.
                let copy_id = made
                    .made
                    .iter()
                    .find(|m| wall_ends(m).ok().flatten().is_some())
                    .map(|m| m.id.clone())
                    .ok_or(ModifyError::InPlace)?;
                for record in made.made {
                    if record.id == copy_id {
                        out.made.push(with_ends(&record, *now)?);
                    } else if host_of(&record).as_ref() == Some(&copy_id) {
                        out.made.push(shifted_along(&record, shift, *now)?);
                    } else {
                        out.made.push(record);
                    }
                }
                out.hosts.extend(made.hosts);
                out.hosts.insert(copy_id);
            }
        }
    }
    out.changed.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}
