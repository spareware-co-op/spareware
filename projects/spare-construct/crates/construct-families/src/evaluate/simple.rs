//! Whether a loop of a sketch's points crosses or touches itself (piece A213): a profile, a hole
//! or a void's outline is refused when two of its sides that do not follow each other share any
//! point, or when a side runs back along the one before it. The other program refuses such a
//! sketch, and a loop that crosses itself has no inside a solid or a cut can be made of. Every
//! point is a grid point of the solved sketch, so each test is an orientation of three points,
//! a whole number held exactly in an `i128`.
//!
//! Written here, not taken from elsewhere: the libraries that exist work in floating point, which
//! tells a touch from a miss only within a tolerance. The workspace's exact tests of the kind,
//! construct-slabs' outline check (`boundary.rs`) and construct-regen's floor edges, are private
//! to crates that sit above this one (construct-regen depends on it; construct-slabs on walls and
//! the model), so taking either would make a cycle or pull an element crate under the families.
//! This is the same test as construct-slabs' (orientations of three points, then the box check
//! for a point on a line), on points already bounded: the checker passes on only points within
//! the solver's range (`check.rs`'s `drawn_loop`), and the evaluator's are solved points. A loop
//! of a few dozen sides is taken side against side.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "every point is a sketch point within the geometry engine's range, under 2^41 steps \
              from the origin, so a difference is under 2^42 and a product of two under 2^84, \
              which an i128 holds"
)]

/// What a loop that crosses or touches itself is refused with, by the checker and the evaluator.
pub(crate) const CROSSES: &str = "its loop crosses or touches itself: draw it as one loop whose lines meet only where one ends and the next begins";

/// A point of a sketch's plane, in grid steps.
pub(crate) type Point = [i64; 2];

/// Twice the signed area of the triangle `a`, `b`, `c`: above zero when `c` is left of `a` to `b`.
fn orient([ax, ay]: Point, [bx, by]: Point, [cx, cy]: Point) -> i128 {
    let w = i128::from;
    (w(bx) - w(ax)) * (w(cy) - w(ay)) - (w(by) - w(ay)) * (w(cx) - w(ax))
}

/// Whether `p` lies in the box with opposite corners `a` and `b`.
fn within([px, py]: Point, [ax, ay]: Point, [bx, by]: Point) -> bool {
    px >= ax.min(bx) && px <= ax.max(bx) && py >= ay.min(by) && py <= ay.max(by)
}

/// Whether the segments `a`-`b` and `c`-`d` have any point in common.
fn touch((a, b): (Point, Point), (c, d): (Point, Point)) -> bool {
    let (d1, d2) = (orient(c, d, a), orient(c, d, b));
    let (d3, d4) = (orient(a, b, c), orient(a, b, d));
    if d1.signum() * d2.signum() < 0 && d3.signum() * d4.signum() < 0 {
        return true;
    }
    (d1 == 0 && within(a, c, d))
        || (d2 == 0 && within(b, c, d))
        || (d3 == 0 && within(c, a, b))
        || (d4 == 0 && within(d, a, b))
}

/// Whether the loop through `ring` (each point to the next, the last back to the first) crosses
/// or touches itself: two sides that do not follow each other share a point. A side running back
/// along the one before it is one of these: the side after it starts on the first, or the side
/// before the first ends on it. A loop whose corners all lie on one line encloses nothing, and is
/// left to the refusal that says so (`NoArea`): it is not said to cross itself.
pub(crate) fn crosses_itself(ring: &[Point]) -> bool {
    let n = ring.len();
    if let Some((&first, rest)) = ring.split_first() {
        let far = rest.iter().copied().find(|&p| p != first);
        if far.is_none_or(|far| rest.iter().all(|&p| orient(first, far, p) == 0)) {
            return false;
        }
    }
    let side =
        |k: usize| -> Option<(Point, Point)> { Some((*ring.get(k % n)?, *ring.get((k + 1) % n)?)) };
    for i in 0..n {
        let Some((u, v)) = side(i) else { return true };
        // Every later side that does not follow this one, or end where it begins.
        for j in (i + 2)..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            match side(j) {
                Some(other) if touch((u, v), other) => return true,
                Some(_) => {}
                None => return true,
            }
        }
    }
    false
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::*;

    /// A square, a triangle and an L, either way round, do not cross themselves.
    #[test]
    fn a_plain_loop_does_not_cross_itself() {
        let square = [[0, 0], [10, 0], [10, 10], [0, 10]];
        assert!(!crosses_itself(&square));
        let mut back = square;
        back.reverse();
        assert!(!crosses_itself(&back));
        assert!(!crosses_itself(&[[0, 0], [10, 0], [0, 10]]));
        assert!(!crosses_itself(&[
            [0, 0],
            [20, 0],
            [20, 10],
            [10, 10],
            [10, 20],
            [0, 20]
        ]));
    }

    /// A bow tie crosses itself where its two middle sides cross.
    #[test]
    fn a_bow_tie_crosses_itself() {
        assert!(crosses_itself(&[[0, 0], [10, 10], [10, 0], [0, 10]]));
        assert!(crosses_itself(&[
            [-10, -10],
            [10, 10],
            [10, -10],
            [-10, 10]
        ]));
    }

    /// A loop that touches itself at a corner on another side, or runs a side back along the one
    /// before it, is refused; a corner on the line of its neighbour that carries on is not.
    #[test]
    fn a_loop_that_touches_itself_is_refused() {
        // The fifth corner lies on the first side.
        assert!(crosses_itself(&[
            [0, 0],
            [20, 0],
            [20, 10],
            [10, 10],
            [10, 0],
            [0, 10]
        ]));
        // Out to 10 along x and back to 5: the third side runs back along the second.
        assert!(crosses_itself(&[[0, 5], [0, 0], [10, 0], [5, 0], [5, 5]]));
        // Three corners on one line, carrying on: a corner that turns nothing.
        assert!(!crosses_itself(&[
            [0, 0],
            [5, 0],
            [10, 0],
            [10, 10],
            [0, 10]
        ]));
        // Two corners at one point: a side of no length touches the sides about it.
        assert!(crosses_itself(&[
            [0, 0],
            [10, 0],
            [10, 0],
            [10, 10],
            [0, 10]
        ]));
    }

    /// A loop whose corners all lie on one line, or on one point, encloses nothing: it is left to
    /// the refusal that says so, not said to cross itself.
    #[test]
    fn a_loop_on_one_line_is_left_to_the_no_area_refusal() {
        assert!(!crosses_itself(&[[0, 0], [10, 0]]));
        assert!(!crosses_itself(&[[0, 0], [10, 0], [5, 0], [20, 0]]));
        assert!(!crosses_itself(&[[0, 0], [10, 10], [-5, -5]]));
        assert!(!crosses_itself(&[[3, 3], [3, 3], [3, 3]]));
        assert!(!crosses_itself(&[]));
        // One corner off the line is enough for the loop to be asked.
        assert!(crosses_itself(&[[0, 0], [10, 0], [5, 0], [20, 0], [20, 1]]));
    }

    /// The same loops anywhere in the plan are judged the same: away from the origin every
    /// coordinate counts, at an angle as along the axes.
    #[test]
    fn a_loop_away_from_the_origin_is_judged_the_same() {
        let loops: [(Vec<Point>, bool); 7] = [
            (vec![[0, 0], [10, 0], [10, 10], [0, 10]], false),
            (vec![[0, 0], [10, 10], [10, 0], [0, 10]], true),
            (
                vec![[0, 0], [20, 0], [20, 10], [10, 10], [10, 0], [0, 10]],
                true,
            ),
            (vec![[0, 0], [5, 0], [10, 0], [10, 10], [0, 10]], false),
            (vec![[0, 5], [0, 0], [10, 0], [5, 0], [5, 5]], true),
            (vec![[0, 0], [30, 10], [20, 40], [-10, 30]], false),
            (vec![[0, 0], [30, 10], [-10, 30], [20, 40]], true),
        ];
        for (dx, dy) in [(0, 0), (-7, 13), (1000, -2000), (-3001, -4002)] {
            for (ring, crosses) in &loops {
                let moved: Vec<Point> = ring.iter().map(|[x, y]| [x + dx, y + dy]).collect();
                assert_eq!(crosses_itself(&moved), *crosses, "{moved:?}");
            }
        }
    }

    /// Two segments touch where an end of one lies on the other: each of the four ends on its own.
    /// An end inside the other's box but off its line, beside a slanting side, is not on it.
    #[test]
    fn segments_touch_only_where_an_end_lies_on_the_other() {
        let up = ([5, -5], [5, 5]);
        assert!(touch(([5, 0], [10, 0]), up)); // the first end on the other
        assert!(touch(([0, 0], [5, 0]), up)); // the second end on the other
        assert!(touch(up, ([5, 0], [10, 0]))); // the other's first end on this one
        assert!(touch(up, ([10, 0], [5, 0]))); // the other's second end on this one
        assert!(!touch(([0, 0], [4, 0]), up));
        let slant = ([0, 0], [10, 10]);
        assert!(!touch(([2, 8], [2, 9]), slant));
        assert!(!touch(slant, ([2, 8], [2, 9])));
        assert!(!touch(([2, 9], [2, 8]), slant));
        assert!(!touch(slant, ([2, 9], [2, 8])));
    }
}
