//! A straight wall's ends moved (plan job 25.5, CON-A3-F4-P2, piece A153): what the page's end
//! handles do when one is dragged. One end, or both, of a layered or a stacked wall (a stacked
//! wall's parts all stand on its line) is put at a given point of the model. Every other straight
//! wall whose end lies on a moved end has that end moved with it, so a corner or a chain stays
//! joined (joins are found from where walls meet, construct-regen's `joins`, and are never
//! stored).
//!
//! Each element hosted on a face of a wall at an offset keeps its distance from the end of its
//! wall that did not move: one on a wall whose start moved has its offset along the wall changed by
//! what the wall's length changed. A length off the axes is a square root, so that change is the
//! nearest grid step to the difference of the two lengths, each worked out with 20 bits after the
//! point (within 2^-19 of a step of the exact difference before it is rounded, once). So a door
//! stays where it was when the far end is dragged, and when the near end is dragged along the
//! wall's line.
//!
//! What is written is a [`Plan`]: the walls and the hosted elements rewritten, in the order of
//! their IDs, and every wall rewritten as a host whose hosted elements must still fit it (the
//! server's command asks the builder's rules, and refuses in its words a door left off its wall).
//!
//! Refused in words: a record that is not a straight wall, and a curved wall that ends on a moved
//! end (a curved wall's end handles are a later part of job 25.5, so one is never left behind);
//! ends that do not move; a wall left with no length; a point past the model's limit.

use crate::error::ModifyError;
use crate::exact::{LIMIT, Steps};
use crate::kinds::{origin, stored_point, write_point};
use crate::select::Plan;
use construct_model::element::Element;
use construct_params::{Length, Value};
use construct_regen::hosting::{self, ALONG_KEY, Hosting};
use construct_regen::{arc, stack, wall_plan};
use kit_core::Id;
use std::collections::BTreeMap;

/// The ends of a wall as its recipe names them, start first.
pub const ENDS: [&str; 2] = ["start", "end"];

/// Bits after the point a length is worked out with.
pub(crate) const BITS: u32 = 20;

/// Each wall rewritten, by ID, with its ends before and after, points of the model.
pub(crate) type Moves = BTreeMap<Id, ([Steps; 2], [Steps; 2])>;

/// `wall`'s ends moved to the points of the model given (`[start, end]`, each left as it is where
/// none is given), with every straight wall that ends on a moved end, and what they host (this
/// module's header).
///
/// # Errors
///
/// [`ModifyError::Missing`] for a wall not in the document; [`ModifyError::Refused`] for a record
/// that is not a straight wall or whose ends do not read, a curved wall that ends on a moved end,
/// ends that do not move and a wall left with no length; [`ModifyError::PastLimit`] for a point
/// past the model's limit; [`ModifyError::TooLarge`] for a number past what a coordinate holds.
pub fn moved_ends(
    document: &BTreeMap<Id, Element>,
    wall: &Id,
    to: [Option<Steps>; 2],
) -> Result<Plan, ModifyError> {
    let record = document
        .get(wall)
        .ok_or_else(|| ModifyError::Missing(wall.clone()))?;
    let refused = |record: &Element, why: &str| ModifyError::Refused {
        element: record.name.clone(),
        why: why.to_owned(),
    };
    let was = match wall_ends(record)? {
        Some((true, was)) => was,
        Some((false, _)) => {
            return Err(refused(
                record,
                "it is a curved wall, whose end handles are not built yet",
            ));
        }
        None => {
            return Err(refused(
                record,
                "it is not a straight wall, whose ends are what end handles move",
            ));
        }
    };
    let mut now = was;
    for (slot, given) in now.iter_mut().zip(to) {
        if let Some(point) = given {
            if point
                .iter()
                .any(|v| v.checked_abs().is_none_or(|v| v > LIMIT))
            {
                return Err(ModifyError::PastLimit {
                    element: record.name.clone(),
                });
            }
            *slot = point;
        }
    }
    if now == was {
        return Err(refused(record, "it already ends there"));
    }
    let walls = walls_moved(document, record, [was, now])?;
    planned(document, walls)
}

/// The plan that writes each wall of `walls` with its ends after, and moves what each hosts so it
/// keeps its distance from that wall's end that did not move (this module's header): what an end
/// handle and a drag of a wall ([`crate::drag`]) both write.
///
/// # Errors
///
/// [`ModifyError::Refused`] for a wall left with no length; [`ModifyError::Missing`] and
/// [`ModifyError::TooLarge`] as [`moved_ends`].
pub(crate) fn planned(document: &BTreeMap<Id, Element>, walls: Moves) -> Result<Plan, ModifyError> {
    let refused = |record: &Element, why: &str| ModifyError::Refused {
        element: record.name.clone(),
        why: why.to_owned(),
    };
    let mut changed: BTreeMap<Id, Element> = BTreeMap::new();
    for (id, (before, after)) in &walls {
        let record = document
            .get(id)
            .ok_or_else(|| ModifyError::Missing(id.clone()))?;
        if after[0] == after[1] {
            return Err(refused(record, "it would have no length"));
        }
        changed.insert(id.clone(), with_ends(record, *after)?);
        // What it hosts keeps its distance from the end that did not move.
        if before[0] == after[0] {
            continue;
        }
        let grew = length_change(*before, *after)?;
        if grew == 0 {
            continue;
        }
        for (on_id, on) in document {
            if let Ok(Some(Hosting::OnFace { host, along, .. })) = hosting::read(on)
                && host == *id
            {
                let along = along
                    .steps()
                    .checked_add(grew)
                    .ok_or(ModifyError::TooLarge)?;
                let mut kept = on.clone();
                kept.props.insert(
                    ALONG_KEY.to_owned(),
                    Value::Length(Length::from_steps(along)).stored(),
                );
                changed.insert(on_id.clone(), kept);
            }
        }
    }
    Ok(Plan {
        hosts: walls.into_keys().collect(),
        changed: changed.into_values().collect(),
        made: Vec::new(),
    })
}

/// `wall`'s end `end` (0 its start, 1 its end) aligned onto `reference` on its own (plan job 25.6,
/// piece A212): moved along the wall's line until its end face lies on the reference
/// ([`crate::align::end_onto`]), then as [`moved_ends`] moves it, with the walls joined there.
///
/// # Errors
///
/// [`ModifyError::Missing`]; [`ModifyError::Refused`] for a record that is not a straight wall;
/// [`crate::align::end_onto`]'s refusals; [`moved_ends`]'.
pub fn end_aligned(
    document: &BTreeMap<Id, Element>,
    wall: &Id,
    end: usize,
    reference: [Steps; 2],
) -> Result<Plan, ModifyError> {
    let record = document
        .get(wall)
        .ok_or_else(|| ModifyError::Missing(wall.clone()))?;
    let Some((true, ends)) = wall_ends(record)? else {
        return Err(ModifyError::Refused {
            element: record.name.clone(),
            why: "only a straight wall's end is aligned on its own".to_owned(),
        });
    };
    let to = crate::align::end_onto(reference, ends, end)?;
    let mut given = [None, None];
    *given.get_mut(end).ok_or(ModifyError::NoDirection)? = Some(to);
    moved_ends(document, wall, given)
}

/// Each wall rewritten when `record`'s ends go from `was` to `now`, by ID, each with its ends
/// before and after: `record` itself, and every other wall with an end where a moved end was, that
/// end moved with it (an end that stays, stays).
///
/// # Errors
///
/// [`ModifyError::Refused`], naming `record`, for a curved wall that ends on a moved end.
pub(crate) fn walls_moved(
    document: &BTreeMap<Id, Element>,
    record: &Element,
    [was, now]: [[Steps; 2]; 2],
) -> Result<Moves, ModifyError> {
    let mut walls = BTreeMap::new();
    walls.insert(record.id.clone(), (was, now));
    for (id, other) in document {
        if *id == record.id {
            continue;
        }
        // A wall whose ends do not read meets nothing (its builder refuses it).
        let Ok(Some((straight, its))) = wall_ends(other) else {
            continue;
        };
        let moved = its.map(|point| {
            was.iter()
                .zip(&now)
                .find(|(from, _)| **from == point)
                .map_or(point, |(_, onto)| *onto)
        });
        if moved == its {
            continue;
        }
        if !straight {
            return Err(ModifyError::Refused {
                element: record.name.clone(),
                why: format!(
                    "the curved wall {} ends on the end moved, and handles do not move a curved \
                     wall's ends yet",
                    other.name
                ),
            });
        }
        walls.insert(id.clone(), (its, moved));
    }
    Ok(walls)
}

/// A wall's ends in the model, in grid steps, and whether it is straight: a layered or a stacked
/// wall's line, or a curved wall's two ends; none for any other record.
pub(crate) fn wall_ends(record: &Element) -> Result<Option<(bool, [Steps; 2])>, ModifyError> {
    let recipe = &record.recipe;
    let straight = wall_plan::is_layered(recipe) || stack::is_stacked(recipe);
    if !straight && !arc::is_arc(recipe) {
        return Ok(None);
    }
    let [Some(start), Some(end)] = ENDS.map(|end| stored_point(recipe.args.get(end))) else {
        return Err(ModifyError::Refused {
            element: record.name.clone(),
            why: "its ends are not two stored points".to_owned(),
        });
    };
    let [ox, oy] = origin(record)?;
    let at = |[x, y]: Steps| -> Result<Steps, ModifyError> {
        Ok([
            x.checked_add(ox).ok_or(ModifyError::TooLarge)?,
            y.checked_add(oy).ok_or(ModifyError::TooLarge)?,
        ])
    };
    Ok(Some((straight, [at(start)?, at(end)?])))
}

/// `record` with its ends at `ends`, points of the model, written in its own frame.
pub(crate) fn with_ends(record: &Element, ends: [Steps; 2]) -> Result<Element, ModifyError> {
    let [ox, oy] = origin(record)?;
    let mut out = record.clone();
    for (name, [x, y]) in ENDS.into_iter().zip(ends) {
        let local = [
            x.checked_sub(ox).ok_or(ModifyError::TooLarge)?,
            y.checked_sub(oy).ok_or(ModifyError::TooLarge)?,
        ];
        out.recipe.args.insert(name.to_owned(), write_point(local));
    }
    Ok(out)
}

/// How much longer the line `after` is than `before`, the nearest grid step to it (this module's
/// header); less than none for a shorter one.
fn length_change(before: [Steps; 2], after: [Steps; 2]) -> Result<i64, ModifyError> {
    let grew = i128::try_from(fixed_length(after)?)
        .ok()
        .zip(i128::try_from(fixed_length(before)?).ok())
        .and_then(|(after, before)| after.checked_sub(before))
        .ok_or(ModifyError::TooLarge)?;
    // The nearest whole step, a half away from none.
    let half = 1_u128.checked_shl(BITS.saturating_sub(1)).unwrap_or(0);
    let size = grew
        .unsigned_abs()
        .checked_add(half)
        .map(|v| v.wrapping_shr(BITS))
        .ok_or(ModifyError::TooLarge)?;
    let size = i64::try_from(size).map_err(|_| ModifyError::TooLarge)?;
    Ok(if grew.is_negative() {
        size.saturating_neg()
    } else {
        size
    })
}

/// The length of the line from `a` to `b` times 2^[`BITS`], rounded down: the whole square root of
/// its square shifted up twice as far. Every point is within the model's limit, 2^40 steps, so the
/// square is under 2^83 and shifted under 2^123; a longer line is refused.
pub(crate) fn fixed_length([a, b]: [Steps; 2]) -> Result<u128, ModifyError> {
    let side = |p: i64, q: i64| -> Option<u128> {
        let d = q.checked_sub(p)?.unsigned_abs();
        u128::from(d).checked_mul(u128::from(d))
    };
    let square = side(a[0], b[0])
        .zip(side(a[1], b[1]))
        .and_then(|(x, y)| x.checked_add(y))
        .filter(|s| s.leading_zeros() >= BITS.saturating_mul(2))
        .and_then(|s| s.checked_shl(BITS.saturating_mul(2)))
        .ok_or(ModifyError::TooLarge)?;
    Ok(square.isqrt())
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "tests"
)]
mod tests {
    use super::*;

    /// A length change is exact on the axes and the nearest step off them: a 3-4-5 wall grown to
    /// 6-8-10 is 5 steps longer, and a wall from the origin to (1, 1) grown to (2, 2) is root 2
    /// longer, 1 step to the nearest.
    #[test]
    fn a_length_change_is_the_nearest_step() {
        assert_eq!(
            length_change([[0, 0], [3, 4]], [[0, 0], [6, 8]]).unwrap(),
            5
        );
        assert_eq!(
            length_change([[0, 0], [6, 8]], [[0, 0], [3, 4]]).unwrap(),
            -5
        );
        assert_eq!(
            length_change([[0, 0], [1, 1]], [[0, 0], [2, 2]]).unwrap(),
            1
        );
        // 1000 steps along a diagonal from none: 1000 root 2 = 1414.21..., 1414 to the nearest.
        assert_eq!(
            length_change([[5, 5], [5, 5]], [[5, 5], [1005, 1005]]).unwrap(),
            1414
        );
        // 1 root 2 less 1, 0.414..., is none to the nearest; 3 root 2 less 2 root 2 is 1.
        assert_eq!(
            length_change([[0, 0], [1, 0]], [[0, 0], [1, 1]]).unwrap(),
            0
        );
        assert_eq!(
            length_change([[0, 0], [2, 2]], [[0, 0], [3, 3]]).unwrap(),
            1
        );
        // 2 root 2, 2.83..., is 3 to the nearest, longer or shorter.
        assert_eq!(
            length_change([[5, 5], [5, 5]], [[5, 5], [7, 7]]).unwrap(),
            3
        );
        assert_eq!(
            length_change([[5, 5], [7, 7]], [[5, 5], [5, 5]]).unwrap(),
            -3
        );
        assert_eq!(fixed_length([[0, 0], [0, 7]]).unwrap(), 7 << BITS);
        // A line 2^44 steps long is past what a length is worked out in; one 3 times 2^42, whose
        // square takes 88 bits, is the longest kind that is not.
        assert!(fixed_length([[-(1 << 43), 0], [1 << 43, 0]]).is_err());
        assert_eq!(fixed_length([[0, 0], [3 << 42, 0]]).unwrap(), 3 << 62);
        assert_eq!(
            fixed_length([[-(1 << 41), 0], [1 << 41, 0]]).unwrap(),
            1 << 62
        );
    }
}
