//! The lines a joined wall's plan strokes (job 28.1, piece A259), as the other program draws them
//! at a joint (read in its 2027, 12 Dec 2026, construct-standard 02-walls "Default corner"): no
//! line between two walls, and none between two walls' layers of the same function and material,
//! so a material running from one wall into the next reads as one (an L's layers turn the corner
//! as nested L's; a T's leg runs into the through wall's layer of its own kind). Every other edge
//! of every piece is drawn.
//!
//! An edge is less what lies on an edge of another wall's piece of the same function and
//! material (or, for the whole outline, of another wall's outline): exactly where the two lie on
//! one line, which the rule's corners make them, each the true crossing rounded once to a step
//! ([`super::exact`]); [`ON`] takes up that rounding and nothing more.

use super::{Joined, Outline, PlanWall};
use construct_params::Length;

/// One line the plan strokes, from one point to the other.
pub type Stroke = [[Length; 2]; 2];

/// For each layer of a wall, each of its pieces' strokes.
pub type LayerLines = Vec<Vec<Vec<Stroke>>>;

/// How far a point may lie off an edge and still be on its line: two grid steps, the rounding of
/// two crossings found apart (each within half a step on each axis), far under a millimetre.
const ON: i128 = 2;

/// The lines of wall `me` of `walls`, each wall's plan joints in `joined` in `walls`' order: for
/// each layer, each piece's strokes, and the whole outline's; `None` where `me`'s joints changed
/// nothing (the plan strokes its strips whole).
#[must_use]
pub fn plan_lines(
    walls: &[PlanWall],
    joined: &[Joined],
    me: usize,
) -> Option<(LayerLines, Vec<Stroke>)> {
    let (wall, mine) = (walls.get(me)?, joined.get(me)?);
    if mine.layers.is_empty() {
        return None;
    }
    let others: Vec<(&PlanWall, &Joined)> = walls
        .iter()
        .zip(joined)
        .enumerate()
        .filter(|&(k, (_, j))| k != me && !j.layers.is_empty())
        .map(|(_, pair)| pair)
        .collect();
    let mut layers = Vec::with_capacity(mine.layers.len());
    for (at, pieces) in mine.layers.iter().enumerate() {
        let layer = wall.layers.get(at)?;
        let same: Vec<&Outline> = others
            .iter()
            .flat_map(|(w, j)| {
                w.layers
                    .iter()
                    .zip(&j.layers)
                    .filter(|(l, _)| l.function == layer.function && l.material == layer.material)
                    .flat_map(|(_, p)| p.iter())
            })
            .collect();
        layers.push(pieces.iter().map(|piece| strokes(piece, &same)).collect());
    }
    let outlines: Vec<&Outline> = others.iter().map(|(_, j)| &j.outline).collect();
    Some((layers, strokes(&mine.outline, &outlines)))
}

/// Edge `k` of `shape`: from its corner `k` to the next, round to the first.
fn edge(shape: &Outline, k: usize) -> Option<([Length; 2], [Length; 2])> {
    let next = k.checked_add(1)?.checked_rem(shape.len())?;
    Some((*shape.get(k)?, *shape.get(next)?))
}

/// `shape`'s edges less what lies on an edge of any of `covers`.
fn strokes(shape: &Outline, covers: &[&Outline]) -> Vec<Stroke> {
    let mut out = Vec::new();
    for k in 0..shape.len() {
        let Some((from, to)) = edge(shape, k) else {
            continue;
        };
        let lies = covers
            .iter()
            .flat_map(|c| (0..c.len()).filter_map(|n| edge(c, n)));
        out.extend(less(from, to, lies));
    }
    out
}

fn xy(p: [Length; 2]) -> [i128; 2] {
    [i128::from(p[0].steps()), i128::from(p[1].steps())]
}

/// `p` less `q`, each axis: grid steps (under 2^63) are far inside `i128`.
fn minus(p: [i128; 2], q: [i128; 2]) -> Option<[i128; 2]> {
    Some([p[0].checked_sub(q[0])?, p[1].checked_sub(q[1])?])
}

/// The dot and the cross of `u` with `v`.
fn dot_cross(u: [i128; 2], v: [i128; 2]) -> Option<(i128, i128)> {
    let dot = u[0]
        .checked_mul(v[0])?
        .checked_add(u[1].checked_mul(v[1])?)?;
    let cross = u[0]
        .checked_mul(v[1])?
        .checked_sub(u[1].checked_mul(v[0])?)?;
    Some((dot, cross))
}

/// Edge `start`-`end` less every one of `lies` on its line, as the strokes left; whole where its
/// sums would leave `i128`.
fn less(
    start: [Length; 2],
    end: [Length; 2],
    lies: impl Iterator<Item = ([Length; 2], [Length; 2])>,
) -> Vec<Stroke> {
    let origin = xy(start);
    let Some(run) = minus(xy(end), origin) else {
        return vec![[start, end]];
    };
    let Some((span, _)) = dot_cross(run, run) else {
        return vec![[start, end]];
    };
    if span == 0 {
        return Vec::new();
    }
    // How far along a point on the line lies (its dot with the edge), when within ON of it.
    let along = |point: [Length; 2]| -> Option<i128> {
        let (dot, off) = dot_cross(run, minus(xy(point), origin)?)?;
        let near = off.checked_mul(off)? <= ON.checked_mul(ON)?.checked_mul(span)?;
        near.then_some(dot)
    };
    let mut cut: Vec<(i128, [Length; 2], i128, [Length; 2])> = Vec::new();
    for (one, two) in lies {
        let (Some(t1), Some(t2)) = (along(one), along(two)) else {
            continue;
        };
        let ((lo, low), (hi, high)) = if t1 <= t2 {
            ((t1, one), (t2, two))
        } else {
            ((t2, two), (t1, one))
        };
        if hi <= 0 || lo >= span {
            continue;
        }
        let (lo, low) = if lo <= 0 { (0, start) } else { (lo, low) };
        let (hi, high) = if hi >= span { (span, end) } else { (hi, high) };
        cut.push((lo, low, hi, high));
    }
    cut.sort_by_key(|&(lo, _, hi, _)| (lo, hi));
    let mut out = Vec::new();
    let (mut at, mut from) = (0_i128, start);
    for (lo, low, hi, high) in cut {
        if lo > at {
            out.push([from, low]);
        }
        if hi > at {
            (at, from) = (hi, high);
        }
    }
    if at < span {
        out.push([from, end]);
    }
    out
}
