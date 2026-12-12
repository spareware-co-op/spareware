//! Walls as they stand at one height (job 28.32, piece A254): what the join rule reads to make a
//! slanted wall's joints, and the joints of every wall that meets one, at its base and at its top.
//!
//! The other program's slanted walls stay joined (read in its 2027, 12 Dec 2026): each wall is
//! cut by its neighbour's faces as those faces stand at every height, leaning with their wall, and
//! above a lower neighbour's top by the plane of its face carried on up. Each face of a slanted
//! wall is a plane, so a wall's joints at any one height are the rule's joints of the walls' level
//! sections there; and a layer between its sections at its base and at its top has a flat face
//! for each side, since the same two planes cross at a corner at both heights.
//!
//! A wall's section at a height `z` ([`sections`]): its location line moved across by
//! `(z - about) x tan(angle)` toward its interior for a positive angle (it turns about its level,
//! [`PlanWall::about`]), each of its layers' faces at its offset over the angle's cosine (a
//! thickness square to its faces, measured level across them), each the nearest step; an
//! upright wall's is the wall as it is. An end that met another wall's line in plan is moved along
//! its line to where the two moved lines cross, so the walls meet at that height as they met in
//! plan; an end that met none, or meets a wall it runs alongside, stays where its line was moved.
//! The sections are upright walls: a section's section is itself.
//!
//! Depends on construct-dimensions' trigonometry (`slant`) and this module's exact crossings
//! ([`super::exact`]). Nothing here is interim.

use super::exact::{across, meet};
use super::plan::{P, less, near, plus};
use super::{PlanWall, TOLERANCE, within};
use construct_params::Length;

/// `length` steps of a wall slanted `slant` units from upright: over the angle's cosine, and
/// times its tangent, each the nearest step; both `length` for an upright wall's (and none).
fn slanted(length: i64, slant: i64) -> Option<(i64, i64)> {
    if slant == 0 {
        return Some((length, 0));
    }
    construct_dimensions::trig::slant(length, slant)
}

/// A point of the plan in lengths.
fn lengths([x, y]: P) -> [Length; 2] {
    [Length::from_steps(x), Length::from_steps(y)]
}

/// A wall's line in steps: its start and the run to its end.
fn line(wall: &PlanWall) -> Option<(P, P, P)> {
    let start = [within(wall.start[0])?, within(wall.start[1])?];
    let end = [within(wall.end[0])?, within(wall.end[1])?];
    Some((start, end, less(end, start)?))
}

/// Wall `wall` at `height`, its ends not yet moved: its line moved across by its lean there and
/// its faces widened; `None` for a wall whose line has no length or that leaves the grid.
fn moved(wall: &PlanWall, height: Length) -> Option<(P, P, Vec<super::PlanLayer>)> {
    let (start, end, run) = line(wall)?;
    let rise = height.steps().checked_sub(wall.about.steps())?;
    let (_, lean) = slanted(rise, wall.slant)?;
    // Toward its interior, the left of its line, for a positive angle.
    let shift = across(lean.checked_neg()?, run)?;
    let mut layers = wall.layers.clone();
    for layer in &mut layers {
        let (exterior, _) = slanted(layer.exterior.steps(), wall.slant)?;
        let (interior, _) = slanted(layer.interior.steps(), wall.slant)?;
        layer.exterior = Length::from_steps(exterior);
        layer.interior = Length::from_steps(interior);
    }
    Some((plus(start, shift)?, plus(end, shift)?, layers))
}

/// `walls` as they stand at `height`, in their order, each an upright wall: see the module
/// header. `None` when one of them, slanted, leaves the grid there, or its angle is a quarter turn
/// or more; a wall whose line has no length is given as it is (the rule reads no such wall).
#[must_use]
pub fn sections(walls: &[PlanWall], height: Length) -> Option<Vec<PlanWall>> {
    let lines: Vec<Option<(P, P, P)>> = walls.iter().map(line).collect();
    let mut moves = Vec::with_capacity(walls.len());
    for (wall, at) in walls.iter().zip(&lines) {
        moves.push(match at {
            Some(_) => Some(moved(wall, height)?),
            None => None,
        });
    }
    let tol = TOLERANCE.steps();
    let mut out = Vec::with_capacity(walls.len());
    for (i, wall) in walls.iter().enumerate() {
        let mut section = wall.clone();
        section.slant = 0;
        let (Some(Some((start, end, run))), Some(Some((low, high, layers)))) =
            (lines.get(i), moves.get(i))
        else {
            out.push(section);
            continue;
        };
        let mut ends = [*low, *high];
        for (slot, p) in ends.iter_mut().zip([*start, *end]) {
            // The first other wall, in the order given, whose line this end met in plan.
            let met = lines.iter().enumerate().find_map(|(j, other)| {
                let (q0, q1, e) = (*other)?;
                (j != i && near(p, q0, q1, tol)).then_some((j, e))
            });
            let Some((j, e)) = met else { continue };
            let leans = wall.slant != 0 || walls.get(j).is_some_and(|w| w.slant != 0);
            if let (true, Some(Some((q, _, _)))) = (leans, moves.get(j))
                && let Some(crossing) = meet(*slot, *run, *q, e)
            {
                *slot = crossing;
            }
        }
        section.start = lengths(ends[0]);
        section.end = lengths(ends[1]);
        section.layers.clone_from(layers);
        out.push(section);
    }
    Some(out)
}
