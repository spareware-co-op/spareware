//! Walls as their solids are joined (job 28.1, piece A259), as the other program joins them (read
//! in its 2027, 12 Dec 2026; construct-standard 02-walls, "Default corner"): its solids, and so
//! its quantities, are plain butts, every layer of a wall ending on one face, while its plan's cut
//! lines are cleaned by layer priority. An L the walls make with no choice of their own is a butt:
//! a 4000 and a 3000 wall of 265 mm give 4132.5 and 2867.5 mm long solids, the one running through
//! whole; a T's leg stops at the face of the wall it meets, which stays whole (8000 and 2867.5).
//! The join rule ([`super::join`]) gives exactly these when every layer has one priority and each
//! corner with no choice is a butt: [`solids`] makes the walls so, and the rule does the rest.
//!
//! Which wall runs through a corner with no choice: the one whose end was there first
//! ([`Joining::arrived`]), as the other program's wall already at the joint runs through, whichever
//! was made first (read in its 2027, 12 Dec 2026); the wall of the lower ID where both came in
//! the same entry or before arrivals were kept.

use super::{Meeting, PlanWall, meeting};
use crate::joining::{Choice, JoinKind, Joining};
use construct_params::Length;

/// The one priority every layer of a wall has in its solids.
const ONE: u8 = 1;

/// `walls` as their solids are joined: every layer with a priority given `ONE`, and each
/// corner (an L) with no choice of its own given a butt, kept by the wall that keeps its choice,
/// the wall whose end was there first running through.
#[must_use]
pub fn solids(walls: &[PlanWall]) -> Vec<PlanWall> {
    let mut out = walls.to_vec();
    for wall in &mut out {
        wall.solid = true;
        for layer in &mut wall.layers {
            if layer.priority.is_some() {
                layer.priority = Some(ONE);
            }
        }
    }
    for (i, a) in walls.iter().enumerate() {
        for (j, b) in walls.iter().enumerate().skip(i.saturating_add(1)) {
            if meeting(walls, i, j) != Some(Meeting::Corner)
                || Joining::choice_of((&a.id, &a.joining), (&b.id, &b.joining)).is_some()
            {
                continue;
            }
            let (keeps, other) = if crate::keeper(&a.id, &b.id) == a.id {
                (i, &b.id)
            } else {
                (j, &a.id)
            };
            let first = match arrivals(a, b) {
                Some((at_a, at_b)) if at_a != at_b => Some(if at_a < at_b { &a.id } else { &b.id }),
                _ => None,
            };
            if let Some(wall) = out.get_mut(keeps) {
                wall.joining.with.insert(
                    other.clone(),
                    Choice {
                        kind: JoinKind::Butt,
                        first: first.cloned(),
                    },
                );
            }
        }
    }
    out
}

/// When the ends of `a` and `b` that meet at their corner came there ([`Joining::arrived`]): each
/// wall's end nearest the other's nearest; `None` for a wall with a point beyond the grid.
pub(super) fn arrivals(a: &PlanWall, b: &PlanWall) -> Option<(u64, u64)> {
    let gap = |p: [Length; 2], q: [Length; 2]| -> Option<i128> {
        let dx = i128::from(p[0].steps()).checked_sub(i128::from(q[0].steps()))?;
        let dy = i128::from(p[1].steps()).checked_sub(i128::from(q[1].steps()))?;
        dx.checked_mul(dx)?.checked_add(dy.checked_mul(dy)?)
    };
    let mut best: Option<(i128, usize, usize)> = None;
    for (i, p) in [a.start, a.end].into_iter().enumerate() {
        for (j, q) in [b.start, b.end].into_iter().enumerate() {
            let d = gap(p, q)?;
            if best.is_none_or(|(least, _, _)| d < least) {
                best = Some((d, i, j));
            }
        }
    }
    let (_, i, j) = best?;
    Some((*a.joining.arrived.get(i)?, *b.joining.arrived.get(j)?))
}

/// Which of walls `a` and `b` of `walls` (as [`solids`] gives them) runs through where they meet:
/// at a T the wall the other stops on; at a corner or a cross, the choice's wall, else the lower
/// ID; `None` where they do not meet, or meet in a mitre.
#[must_use]
pub fn through(walls: &[PlanWall], a: usize, b: usize) -> Option<String> {
    let meets = meeting(walls, a, b)?;
    let (wa, wb) = (walls.get(a)?, walls.get(b)?);
    if let Meeting::Tee { through } = meets {
        return Some(through);
    }
    let choice = Joining::choice_of((&wa.id, &wa.joining), (&wb.id, &wb.joining));
    if choice.is_some_and(|c| c.kind == JoinKind::Mitre) {
        return None;
    }
    Some(
        choice
            .and_then(|c| c.first.clone())
            .unwrap_or_else(|| crate::keeper(&wa.id, &wb.id).to_owned()),
    )
}
