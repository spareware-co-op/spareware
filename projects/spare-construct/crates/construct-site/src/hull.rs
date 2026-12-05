//! A site's outline (job 14.16): the convex hull of its points, every point on its edges kept, and
//! the exact questions the tiles ask of it (which cells it reaches, where it crosses a cell's
//! edge).
//!
//! What it promises: [`hull`] is the outline [`crate::Surface::of`] gives the same points,
//! anticlockwise from the least point (by `x`, then `y`), every point on an edge kept, worked
//! without a triangulation, so a command keeps it in step with a site's points cheaply. Every
//! answer is a sign or a fraction of whole numbers ([`crate::exact`]), never a float.
//!
//! Method: Andrew's monotone chain, keeping the points on an edge (a turn is dropped only when it
//! is clockwise); the textbook way to a hull in O(n log n). A square meets a convex outline unless
//! one of their edges separates them (the separating axis test, with the square's own edges as the
//! bounding box test).
//!
//! Depends on this crate's exact fractions. Nothing here is interim.

use crate::exact::Ratio;
use std::cmp::Ordering;

/// Twice the signed area of `a`, `b`, `c` in plan: above zero anticlockwise. Coordinates within
/// 2^40, so each product is within 2^82.
pub(crate) fn orient(a: [i64; 2], b: [i64; 2], c: [i64; 2]) -> i128 {
    let [ax, ay] = a.map(i128::from);
    let [bx, by] = b.map(i128::from);
    let [cx, cy] = c.map(i128::from);
    let (ux, uy) = (bx.saturating_sub(ax), by.saturating_sub(ay));
    let (vx, vy) = (cx.saturating_sub(ax), cy.saturating_sub(ay));
    ux.saturating_mul(vy).saturating_sub(uy.saturating_mul(vx))
}

/// A point's place in plan.
pub(crate) fn plan(p: [i64; 3]) -> [i64; 2] {
    [p[0], p[1]]
}

/// The convex hull of `points` (each at its own place), anticlockwise from the least, with every
/// point on its edges; the points themselves, by `x` then `y`, when they are fewer than three or
/// all on one line (no hull with ground inside).
#[must_use]
pub fn hull(points: &[[i64; 3]]) -> Vec<[i64; 3]> {
    let mut sorted = points.to_vec();
    sorted.sort_unstable();
    let chain = |list: &mut dyn Iterator<Item = &[i64; 3]>| {
        let mut out: Vec<[i64; 3]> = Vec::new();
        for p in list {
            while let [.., a, b] = out.as_slice()
                && orient(plan(*a), plan(*b), plan(*p)) < 0
            {
                out.pop();
            }
            out.push(*p);
        }
        out
    };
    let mut lower = chain(&mut sorted.iter());
    let mut upper = chain(&mut sorted.iter().rev());
    if lower.len() == sorted.len() && upper.len() == sorted.len() {
        // Every point on one line: both chains hold them all.
        return sorted;
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

/// Twice the area `ring` encloses, above zero for an anticlockwise ring.
pub(crate) fn area(ring: &[[i64; 3]]) -> i128 {
    let Some(first) = ring.first() else {
        return 0;
    };
    ring.iter()
        .zip(ring.iter().skip(1))
        .map(|(a, b)| orient(plan(*first), plan(*a), plan(*b)))
        .fold(0_i128, i128::saturating_add)
}

/// The ring's edges: from each corner to the next, the last back to the first.
pub(crate) fn edges(ring: &[[i64; 3]]) -> impl Iterator<Item = (usize, [i64; 3], [i64; 3])> + '_ {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .enumerate()
        .map(|(k, (u, v))| (k, *u, *v))
}

/// Whether `p` is inside the anticlockwise convex `ring` or on its edge.
pub(crate) fn contains(ring: &[[i64; 3]], p: [i64; 2]) -> bool {
    edges(ring).all(|(_, u, v)| orient(plan(u), plan(v), p) >= 0)
}

/// Whether the square `[x0, y0, x1, y1]` meets the anticlockwise convex `ring` (an outline with
/// ground inside): in ground of both when `inside`, else at a point at least.
pub(crate) fn meets(ring: &[[i64; 3]], square: [i64; 4], inside: bool) -> bool {
    let [x0, y0, x1, y1] = square;
    let xs = ring.iter().map(|p| p[0]);
    let ys = ring.iter().map(|p| p[1]);
    let (Some(hx0), Some(hx1), Some(hy0), Some(hy1)) =
        (xs.clone().min(), xs.max(), ys.clone().min(), ys.max())
    else {
        return false;
    };
    let apart = |lo: i64, hi: i64| if inside { lo >= hi } else { lo > hi };
    if apart(x0, hx1) || apart(hx0, x1) || apart(y0, hy1) || apart(hy0, y1) {
        return false;
    }
    let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    edges(ring).all(|(_, u, v)| {
        let most = corners
            .iter()
            .map(|c| orient(plan(u), plan(v), *c))
            .max()
            .unwrap_or(0);
        if inside { most > 0 } else { most >= 0 }
    })
}

/// Which way a line of the cell grid runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Axis {
    /// `x` is fixed; places along it are `y`.
    Upright,
    /// `y` is fixed; places along it are `x`.
    Level,
}

impl Axis {
    /// `p`'s coordinate across the line (the fixed one) and along it.
    pub(crate) fn split(self, p: [i64; 3]) -> (i64, i64) {
        match self {
            Self::Upright => (p[0], p[1]),
            Self::Level => (p[1], p[0]),
        }
    }

    /// The place `along` the line fixed at `across`, as `[x, y]`.
    pub(crate) fn join(self, across: i64, along: i64) -> [i64; 2] {
        match self {
            Self::Upright => [across, along],
            Self::Level => [along, across],
        }
    }
}

/// Where an outline meets a grid line: the place along it, and where that is on the outline
/// (edge `edge`, from corner `edge` to the next; at that corner itself when `corner`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct End {
    /// The place along the line.
    pub(crate) at: Ratio,
    /// The outline's edge it is on.
    pub(crate) edge: usize,
    /// Whether it is that edge's first corner.
    pub(crate) corner: bool,
    /// How far along the edge it is, from its first corner (0) to the next (1).
    pub(crate) part: Ratio,
}

impl End {
    /// Its place round the outline, counting each corner and each edge between: corner `k` is
    /// `2k`, the inside of edge `k` is `2k + 1`.
    pub(crate) fn round(self) -> usize {
        self.edge
            .saturating_mul(2)
            .saturating_add(usize::from(!self.corner))
    }
}

/// Where `ring` crosses the line `axis` fixed at `across`: the least and the greatest places along
/// it, `None` where it does not reach the line. Each place is `n / d` with `d` the edge's run across
/// (within 2^41) and `n` within 2^83.
pub(crate) fn meet_line(ring: &[[i64; 3]], axis: Axis, across: i64) -> Option<(End, End)> {
    let mut least: Option<End> = None;
    let mut most: Option<End> = None;
    for (k, u, v) in edges(ring) {
        let (ua, ul) = axis.split(u);
        let (va, _) = axis.split(v);
        let end = if ua == across {
            Some(End {
                at: Ratio::whole(ul),
                edge: k,
                corner: true,
                part: Ratio::whole(0),
            })
        } else if matches!(
            (ua.cmp(&across), va.cmp(&across)),
            (Ordering::Less, Ordering::Greater) | (Ordering::Greater, Ordering::Less)
        ) {
            crossing(axis, u, v, across).and_then(|at| {
                Some(End {
                    at,
                    edge: k,
                    corner: false,
                    part: Ratio::new(
                        i128::from(across).checked_sub(i128::from(ua))?,
                        i128::from(va).checked_sub(i128::from(ua))?,
                    )?,
                })
            })
        } else {
            None
        };
        let Some(end) = end else {
            continue;
        };
        if least.is_none_or(|l| end.at.order(l.at) == Some(Ordering::Less)) {
            least = Some(end);
        }
        if most.is_none_or(|m| end.at.order(m.at) == Some(Ordering::Greater)) {
            most = Some(end);
        }
    }
    Some((least?, most?))
}

/// Where the edge from `u` to `v` crosses the line `axis` fixed at `across`, as a place along it:
/// `n / d`, `d` the edge's run across.
pub(crate) fn crossing(axis: Axis, u: [i64; 3], v: [i64; 3], across: i64) -> Option<Ratio> {
    let (ua, ul) = axis.split(u);
    let (va, vl) = axis.split(v);
    let d = i128::from(va).checked_sub(i128::from(ua))?;
    let n = i128::from(ul).checked_mul(d)?.checked_add(
        i128::from(across)
            .checked_sub(i128::from(ua))?
            .checked_mul(i128::from(vl).checked_sub(i128::from(ul))?)?,
    )?;
    Ratio::new(n, d)
}

/// The elevation where the edge from `u` to `v` crosses the line `axis` fixed at `across`,
/// rounded to the nearest step, a half to the even one.
pub(crate) fn height_across(axis: Axis, u: [i64; 3], v: [i64; 3], across: i64) -> Option<i64> {
    let (ua, _) = axis.split(u);
    let (va, _) = axis.split(v);
    let d = i128::from(va).checked_sub(i128::from(ua))?;
    let n = i128::from(u[2]).checked_mul(d)?.checked_add(
        i128::from(across)
            .checked_sub(i128::from(ua))?
            .checked_mul(i128::from(v[2]).checked_sub(i128::from(u[2]))?)?,
    )?;
    Ratio::new(n, d)?.nearest()
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]
mod tests {
    use super::*;

    /// A square touching a triangle's long edge at one corner shares no ground with it, though
    /// it meets it at a point.
    #[test]
    fn a_square_touching_an_edge_at_a_corner_meets_it_only_at_a_point() {
        let triangle = [[0, 0, 0], [20, 0, 0], [0, 20, 0]];
        assert!(!meets(&triangle, [10, 10, 20, 20], true));
        assert!(meets(&triangle, [10, 10, 20, 20], false));
        assert!(meets(&triangle, [9, 9, 20, 20], true));
    }

    /// Where a ring's corner stands on the line, that corner is the end, found on its own edge (the
    /// one leaving it), not as the far end of the edge reaching it: the line through a diamond's
    /// left and right corners ends at those corners, on edges 3 and 1.
    #[test]
    fn a_corner_on_the_line_is_the_end_on_its_own_edge() {
        let diamond = [[0, -10, 0], [10, 0, 0], [0, 10, 0], [-10, 0, 0]];
        let (least, most) = meet_line(&diamond, Axis::Level, 0).unwrap();
        let at = |end: End| (end.edge, end.corner, end.at.order(Ratio::whole(0)));
        assert_eq!(at(least), (3, true, Some(Ordering::Less)));
        assert_eq!(least.at.order(Ratio::whole(-10)), Some(Ordering::Equal));
        assert_eq!(at(most), (1, true, Some(Ordering::Greater)));
        assert_eq!(most.at.order(Ratio::whole(10)), Some(Ordering::Equal));
    }
}
