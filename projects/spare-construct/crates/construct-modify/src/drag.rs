//! A straight wall dragged by its body (plan job 25.5, piece A240): what the page does when a
//! selected wall is pressed away from its handles and pulled. As the other program does
//! (construct-standard 02-walls, "Once it is placed", read in its 2027 on 12 Dec 2026), the wall
//! moves square to its own line only: of the pull, only the part across the line counts, so its two
//! ends move by the same amount and it keeps its length and its direction. The walls joined to it
//! go with it:
//!
//! - every other straight wall with an end on one of its ends has that end moved with it, as an end
//!   handle moves them ([`crate::ends`]), so a corner stays a corner;
//! - every other straight wall with an end on its line between its ends (one abutting it at a T)
//!   has that end moved along its own line to where that line meets the wall's new line, so it
//!   still abuts it; the other end of each stays.
//!
//! What each hosts keeps its distance from the end of its wall that did not move, as with an end
//! handle; the dragged wall's own hosted elements keep their places along it, as it keeps its
//! length. What is written is a [`Plan`], every wall rewritten a host whose hosted elements must
//! still fit it.
//!
//! Exact: the part of the pull across the line is worked out in whole numbers and rounded once,
//! each axis to the nearest grid step (a half away from none), and the same rounded amount moves
//! both ends, so the wall keeps its direction exactly; where an abutting wall's line meets the new
//! line is rounded once the same way. On the plan's axes both are exact. Refused in words: a record
//! that is not a straight wall, a pull along its line (which moves nothing), a curved wall joined
//! to it, a wall left with no length, and a point past the model's limit.

use crate::ends::{planned, wall_ends, walls_moved};
use crate::error::ModifyError;
use crate::exact::{LIMIT, Steps};
use crate::select::Plan;
use construct_model::element::Element;
use kit_core::Id;
use std::collections::BTreeMap;

/// `wall` dragged by `by` (a pull, in grid steps, of which only the part square to its line
/// counts), with every straight wall joined to it at its ends or abutting it, and what they host
/// (this module's header).
///
/// # Errors
///
/// [`ModifyError::Missing`] for a wall not in the document; [`ModifyError::Refused`] for a record
/// that is not a straight wall, a pull along its line, a curved wall joined to it and a wall left
/// with no length; [`ModifyError::PastLimit`] for a point past the model's limit;
/// [`ModifyError::TooLarge`] for a number past what a coordinate holds.
pub fn dragged(
    document: &BTreeMap<Id, Element>,
    wall: &Id,
    by: Steps,
) -> Result<Plan, ModifyError> {
    let record = document
        .get(wall)
        .ok_or_else(|| ModifyError::Missing(wall.clone()))?;
    let refused = |record: &Element, why: &str| ModifyError::Refused {
        element: record.name.clone(),
        why: why.to_owned(),
    };
    let Some((true, was)) = wall_ends(record)? else {
        return Err(refused(
            record,
            "it is not a straight wall, which is what a drag of a wall moves",
        ));
    };
    let off = square_part(was, by)?;
    if off == [0, 0] {
        return Err(refused(
            record,
            "the pull is along its line, and a wall dragged moves only square to its line",
        ));
    }
    let now = was.map(|[x, y]| {
        Some([x.checked_add(off[0])?, y.checked_add(off[1])?]).filter(|p| {
            p.iter()
                .all(|v| v.checked_abs().is_some_and(|v| v <= LIMIT))
        })
    });
    let [Some(start), Some(end)] = now else {
        return Err(ModifyError::PastLimit {
            element: record.name.clone(),
        });
    };
    let now = [start, end];
    let mut walls = walls_moved(document, record, [was, now])?;
    for (id, other) in document {
        if walls.contains_key(id) {
            continue;
        }
        let Ok(Some((straight, its))) = wall_ends(other) else {
            continue;
        };
        let Some(on) = its.iter().position(|&p| between(was, p)) else {
            continue;
        };
        if !straight {
            return Err(refused(
                record,
                &format!(
                    "the curved wall {} abuts it, and a drag does not move a curved wall's ends yet",
                    other.name
                ),
            ));
        }
        let kept = its
            .get(1_usize.wrapping_sub(on))
            .copied()
            .ok_or(ModifyError::TooLarge)?;
        // A wall along the line (its end on it, its line the same) is not abutting it.
        let Some(meets) = meeting(
            now,
            [kept, its.get(on).copied().ok_or(ModifyError::TooLarge)?],
        )?
        else {
            continue;
        };
        let mut after = its;
        if let Some(slot) = after.get_mut(on) {
            *slot = meets;
        }
        walls.insert(id.clone(), (its, after));
    }
    planned(document, walls)
}

/// A plan vector `to - from`, wide, and the exact products this module takes of two.
type Wide = [i128; 2];

/// `to - from`, wide.
fn run(from: Steps, to: Steps) -> Result<Wide, ModifyError> {
    let axis = |k: usize| -> Option<i128> {
        i128::from(*to.get(k)?).checked_sub(i128::from(*from.get(k)?))
    };
    Ok([
        axis(0).ok_or(ModifyError::TooLarge)?,
        axis(1).ok_or(ModifyError::TooLarge)?,
    ])
}

/// `u . v`, exactly.
fn dot(u: Wide, v: Wide) -> Result<i128, ModifyError> {
    u[0].checked_mul(v[0])
        .zip(u[1].checked_mul(v[1]))
        .and_then(|(first, second)| first.checked_add(second))
        .ok_or(ModifyError::TooLarge)
}

/// `u x v` (the plan's cross product), exactly.
fn cross(u: Wide, v: Wide) -> Result<i128, ModifyError> {
    u[0].checked_mul(v[1])
        .zip(u[1].checked_mul(v[0]))
        .and_then(|(first, second)| first.checked_sub(second))
        .ok_or(ModifyError::TooLarge)
}

/// The part of `by` square to the line `[start, end]`, rounded once to the grid:
/// `n (n . by) / |n|^2` with `n` square to the line.
fn square_part([start, end]: [Steps; 2], by: Steps) -> Result<Steps, ModifyError> {
    let along = run(start, end)?;
    let normal = [
        along[1].checked_neg().ok_or(ModifyError::TooLarge)?,
        along[0],
    ];
    let pull = dot(normal, [i128::from(by[0]), i128::from(by[1])])?;
    let whole = dot(along, along)?;
    if whole <= 0 {
        return Err(ModifyError::TooLarge);
    }
    let axis = |part: i128| {
        part.checked_mul(pull)
            .and_then(|num| nearest(num, whole))
            .ok_or(ModifyError::TooLarge)
    };
    Ok([axis(normal[0])?, axis(normal[1])?])
}

/// Whether `point` lies on the line `[start, end]` strictly between its ends, exactly.
fn between([start, end]: [Steps; 2], point: Steps) -> bool {
    let (Ok(along), Ok(to)) = (run(start, end), run(start, point)) else {
        return false;
    };
    match (cross(along, to), dot(along, to), dot(along, along)) {
        (Ok(off), Ok(on), Ok(whole)) => off == 0 && on > 0 && on < whole,
        _ => false,
    }
}

/// Where the line from `kept` through `moving` meets the line `[start, end]`, rounded once to the
/// grid; none where the two lines run the same way.
fn meeting(
    [start, end]: [Steps; 2],
    [kept, moving]: [Steps; 2],
) -> Result<Option<Steps>, ModifyError> {
    let line = run(start, end)?;
    let its = run(kept, moving)?;
    let den = cross(line, its)?;
    if den == 0 {
        return Ok(None);
    }
    let num = cross(line, run(kept, start)?)?;
    let axis = |from: i64, step: i128| -> Option<i64> {
        from.checked_add(nearest(step.checked_mul(num)?, den)?)
            .filter(|v| v.checked_abs().is_some_and(|v| v <= LIMIT))
    };
    match [axis(kept[0], its[0]), axis(kept[1], its[1])] {
        [Some(x), Some(y)] => Ok(Some([x, y])),
        _ => Err(ModifyError::TooLarge),
    }
}

/// `num / den` to the nearest whole number, a half away from none; none past an `i64`.
fn nearest(num: i128, den: i128) -> Option<i64> {
    let (num, den) = if den < 0 {
        (num.checked_neg()?, den.checked_neg()?)
    } else {
        (num, den)
    };
    let twice = num.checked_mul(2)?;
    let biased = if twice < 0 {
        twice.checked_sub(den)?
    } else {
        twice.checked_add(den)?
    };
    i64::try_from(biased.checked_div(den.checked_mul(2)?)?).ok()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::*;

    #[test]
    fn only_the_part_of_the_pull_square_to_the_line_counts() {
        // Along x: only y counts.
        assert_eq!(square_part([[0, 0], [10, 0]], [3, 7]).unwrap(), [0, 7]);
        // Along y: only x counts.
        assert_eq!(square_part([[0, 0], [0, 10]], [-4, 9]).unwrap(), [-4, 0]);
        // At 3-4-5: (10, 0) across the line from (0, 0) to (3, 4) is (6.4, -4.8), 6 and -5 to the nearest.
        assert_eq!(square_part([[0, 0], [3, 4]], [10, 0]).unwrap(), [6, -5]);
        // A pull along the line is none.
        assert_eq!(square_part([[0, 0], [3, 4]], [30, 40]).unwrap(), [0, 0]);
    }

    #[test]
    fn halves_go_away_from_none() {
        assert_eq!(nearest(5, 2), Some(3));
        assert_eq!(nearest(-5, 2), Some(-3));
        assert_eq!(nearest(5, -2), Some(-3));
        assert_eq!(nearest(4, 3), Some(1));
        assert_eq!(nearest(-4, 3), Some(-1));
    }

    #[test]
    fn an_abutting_line_meets_the_new_line_where_it_crosses_it() {
        // From (5, 10) down through (5, 0) to the line y = 3: (5, 3).
        assert_eq!(
            meeting([[0, 3], [10, 3]], [[5, 10], [5, 0]]).unwrap(),
            Some([5, 3])
        );
        // At an angle: from (0, 10) through (10, 0) to y = 4: x = 6.
        assert_eq!(
            meeting([[0, 4], [20, 4]], [[0, 10], [10, 0]]).unwrap(),
            Some([6, 4])
        );
        // Rounded once: from (0, 0) through (3, 1) to y = 1 is (3, 1); to y = 2 is (6, 2).
        assert_eq!(
            meeting([[0, 2], [20, 2]], [[0, 0], [3, 1]]).unwrap(),
            Some([6, 2])
        );
        // From (0, 0) through (2, 3) to y = 1: x = 2/3, 1 to the nearest.
        assert_eq!(
            meeting([[0, 1], [20, 1]], [[0, 0], [2, 3]]).unwrap(),
            Some([1, 1])
        );
        // Lines that run the same way do not meet.
        assert_eq!(meeting([[0, 1], [20, 1]], [[0, 0], [5, 0]]).unwrap(), None);
    }

    #[test]
    fn a_point_between_is_on_the_line_and_inside_its_ends() {
        assert!(between([[0, 0], [10, 0]], [4, 0]));
        assert!(!between([[0, 0], [10, 0]], [0, 0]));
        assert!(!between([[0, 0], [10, 0]], [10, 0]));
        assert!(!between([[0, 0], [10, 0]], [11, 0]));
        assert!(!between([[0, 0], [10, 0]], [4, 1]));
        assert!(between([[0, 0], [6, 8]], [3, 4]));
    }
}
