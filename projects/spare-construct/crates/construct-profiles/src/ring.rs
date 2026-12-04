//! Rings of grid points, worked exactly on whole numbers: the signed area, which way a ring
//! turns, whether it is convex, whether one is a simple polygon (no edge meets another except its
//! neighbours at their shared corner), and the triangles a simple polygon is cut into.
//!
//! Every decision is the sign of a whole-number determinant in 128 bits (coordinates are within
//! [`crate::MOST_SIZE`] of the origin, under 2^26 steps, so every product is far inside the
//! range); nothing is compared with a tolerance and no point is moved or made.
//!
//! Why the triangles are cut here and not by a library: the project's rule is exact decisions on
//! whole numbers, and the permissively licensed triangulators work in floating point. The
//! kernel's own exact triangulation (geom-mesh's `cdt`, piece G153) is not on the facade
//! programs may use; this is ear cutting (G. H. Meisters, "Polygons have ears", American
//! Mathematical Monthly 82, 1975), whose every test is one sign, until the facade offers it.

use crate::error::ProfileError;

/// A point of a ring, in whole grid steps.
pub(crate) type Steps = [i64; 2];

/// `b - a`, in 128 bits.
fn less(b: Steps, a: Steps) -> [i128; 2] {
    let [bx, by] = b.map(i128::from);
    let [ax, ay] = a.map(i128::from);
    // Each coordinate is under 2^63 in size, so a difference is under 2^64: inside 128 bits.
    [bx.saturating_sub(ax), by.saturating_sub(ay)]
}

/// The cross product of `b - a` and `c - a`: above zero when `a`, `b`, `c` turn anticlockwise,
/// zero when they are on one line.
pub(crate) fn turn(a: Steps, b: Steps, c: Steps) -> i128 {
    let [ux, uy] = less(b, a);
    let [vx, vy] = less(c, a);
    ux.saturating_mul(vy).saturating_sub(uy.saturating_mul(vx))
}

/// The dot product of `b - a` and `c - b`: below zero when the path `a`, `b`, `c` turns back on
/// itself.
fn onward(a: Steps, b: Steps, c: Steps) -> i128 {
    let [ux, uy] = less(b, a);
    let [vx, vy] = less(c, b);
    ux.saturating_mul(vx).saturating_add(uy.saturating_mul(vy))
}

/// The corner after `at` in a ring of `n`, wrapping.
fn next(at: usize, n: usize) -> usize {
    at.checked_add(1)
        .and_then(|k| k.checked_rem(n))
        .unwrap_or(0)
}

/// The corner before `at` in a ring of `n`, wrapping.
fn previous(at: usize, n: usize) -> usize {
    at.checked_sub(1).unwrap_or_else(|| n.saturating_sub(1))
}

/// Twice a ring's signed area in square steps (the shoelace sum): above zero for a ring that
/// turns anticlockwise. `None` past 128 bits.
pub(crate) fn twice_area(ring: &[Steps]) -> Option<i128> {
    let mut sum = 0_i128;
    for (at, &[x0, y0]) in ring.iter().enumerate() {
        let [x1, y1] = *ring.get(next(at, ring.len()))?;
        let part = i128::from(x0)
            .checked_mul(i128::from(y1))?
            .checked_sub(i128::from(x1).checked_mul(i128::from(y0))?)?;
        sum = sum.checked_add(part)?;
    }
    Some(sum)
}

/// Whether a ring of three or more corners is convex and turns anticlockwise: no corner turns
/// clockwise, and its area is above zero.
pub(crate) fn is_convex(ring: &[Steps]) -> bool {
    let n = ring.len();
    if n < 3 || twice_area(ring).is_none_or(|a| a <= 0) {
        return false;
    }
    (0..n).all(|at| {
        let (Some(&a), Some(&b), Some(&c)) = (
            ring.get(previous(at, n)),
            ring.get(at),
            ring.get(next(at, n)),
        ) else {
            return false;
        };
        turn(a, b, c) >= 0
    })
}

/// The ring with every corner on a straight line through its neighbours left out: the same
/// outline, each corner left a real turn. A run of such corners along one edge goes in one pass,
/// since each is judged against its neighbours on that same line. For a ring of some area (a ring
/// all on one line keeps nothing worth keeping, and is refused before it is drawn).
pub(crate) fn without_straight(ring: &[Steps]) -> Vec<Steps> {
    let n = ring.len();
    (0..n)
        .filter_map(|at| {
            let (a, b, c) = (
                *ring.get(previous(at, n))?,
                *ring.get(at)?,
                *ring.get(next(at, n))?,
            );
            (turn(a, b, c) != 0).then_some(b)
        })
        .collect()
}

/// Whether `p` lies on the closed segment `a`..`b`, given that the three are on one line.
fn within(a: Steps, b: Steps, p: Steps) -> bool {
    let between = |s: i64, t: i64, v: i64| s.min(t) <= v && v <= s.max(t);
    between(a[0], b[0], p[0]) && between(a[1], b[1], p[1])
}

/// Whether the closed segments `a`..`b` and `c`..`d` share any point.
fn meet(a: Steps, b: Steps, c: Steps, d: Steps) -> bool {
    let (d1, d2) = (turn(c, d, a).signum(), turn(c, d, b).signum());
    let (d3, d4) = (turn(a, b, c).signum(), turn(a, b, d).signum());
    if d1 != d2 && d3 != d4 && d1 != 0 && d2 != 0 && d3 != 0 && d4 != 0 {
        return true;
    }
    (d1 == 0 && within(c, d, a))
        || (d2 == 0 && within(c, d, b))
        || (d3 == 0 && within(a, b, c))
        || (d4 == 0 && within(a, b, d))
}

/// Why a ring is not a simple polygon, or nothing when it is one: every edge has a length, no
/// edge turns straight back along the one before it, and no two edges share a point except
/// neighbours at their shared corner.
pub(crate) fn not_simple(ring: &[Steps]) -> Option<String> {
    let count = ring.len();
    let edge = |k: usize| Some((*ring.get(k)?, *ring.get(next(k, count))?));
    for k in 0..count {
        let (a, b) = edge(k)?;
        if a == b {
            return Some(format!(
                "corner {} is the same point as the one after it",
                k.saturating_add(1)
            ));
        }
    }
    for k in 0..count {
        let (a, b) = edge(k)?;
        let after = *ring.get(next(next(k, count), count))?;
        if turn(a, b, after) == 0 && onward(a, b, after) < 0 {
            return Some(format!(
                "the outline turns straight back on itself at corner {}",
                next(k, count).saturating_add(1)
            ));
        }
    }
    for i in 0..count {
        for j in i.saturating_add(1)..count {
            // Neighbouring edges share their corner, which is not a crossing.
            if j == next(i, count) || i == next(j, count) {
                continue;
            }
            let (first, last) = edge(i)?;
            let (from, to) = edge(j)?;
            if meet(first, last, from, to) {
                return Some(format!(
                    "the edge from corner {} meets the edge from corner {}",
                    i.saturating_add(1),
                    j.saturating_add(1)
                ));
            }
        }
    }
    None
}

/// A simple polygon that turns anticlockwise cut into triangles, each anticlockwise, which
/// together cover it exactly: ear cutting, every test one sign. Corners on a straight line through
/// are left out first (they change nothing), and again whenever cutting an ear leaves one.
///
/// # Errors
/// [`ProfileError::BadOutline`] for a ring that is not such a polygon, where no ear is found.
pub(crate) fn triangles(ring: &[Steps]) -> Result<Vec<[Steps; 3]>, ProfileError> {
    let stuck = || ProfileError::BadOutline("it cannot be cut into triangles".to_owned());
    let mut left: Vec<Steps> = ring.to_vec();
    let mut out = Vec::with_capacity(ring.len());
    // Each pass either drops a corner on a straight line, cuts an ear, or ends.
    let mut passes = ring.len().saturating_mul(ring.len()).saturating_add(4);
    loop {
        passes = passes.checked_sub(1).ok_or_else(stuck)?;
        let count = left.len();
        if count < 3 {
            return Ok(out);
        }
        let corner = |k: usize| -> Option<(Steps, Steps, Steps)> {
            Some((
                *left.get(previous(k, count))?,
                *left.get(k)?,
                *left.get(next(k, count))?,
            ))
        };
        if let Some(straight) =
            (0..count).find(|&k| corner(k).is_some_and(|(a, b, c)| turn(a, b, c) == 0))
        {
            left.remove(straight);
            continue;
        }
        let ear = (0..count).find(|&k| {
            let Some((a, b, c)) = corner(k) else {
                return false;
            };
            if turn(a, b, c) <= 0 {
                return false;
            }
            // No other corner may lie inside the triangle or on its edges.
            left.iter().all(|&p| {
                p == a
                    || p == b
                    || p == c
                    || !(turn(a, b, p) >= 0 && turn(b, c, p) >= 0 && turn(c, a, p) >= 0)
            })
        });
        let Some(k) = ear else {
            return Err(stuck());
        };
        let (a, b, c) = corner(k).ok_or_else(stuck)?;
        out.push([a, b, c]);
        left.remove(k);
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, reason = "test code")]
mod tests {
    use super::*;

    /// A unit square's sums, both ways round.
    #[test]
    fn a_squares_area_and_turn() {
        let square = [[0, 0], [2, 0], [2, 2], [0, 2]];
        assert_eq!(twice_area(&square), Some(8));
        let mut back = square;
        back.reverse();
        assert_eq!(twice_area(&back), Some(-8));
        assert!(is_convex(&square));
        assert!(!is_convex(&back));
        assert!(turn([0, 0], [1, 0], [1, 1]) > 0);
        assert_eq!(turn([0, 0], [1, 0], [2, 0]), 0);
        assert!(turn([0, 0], [1, 0], [1, -1]) < 0);
    }

    /// Two segments that cross, touch at an end, run along each other, or miss.
    #[test]
    fn segments_meet_only_where_they_share_a_point() {
        assert!(meet([0, 0], [4, 4], [0, 4], [4, 0]));
        assert!(meet([0, 0], [4, 0], [4, 0], [4, 4]));
        assert!(meet([0, 0], [4, 0], [2, 0], [6, 0]));
        assert!(meet([0, 0], [4, 0], [2, 0], [2, 3]));
        assert!(!meet([0, 0], [4, 0], [5, 0], [9, 0]));
        assert!(!meet([0, 0], [4, 0], [0, 1], [4, 1]));
        assert!(!meet([0, 0], [4, 4], [3, 0], [9, 2]));
        assert!(!within([0, 0], [4, 0], [5, 0]));
        assert!(within([0, 0], [4, 0], [4, 0]));
    }

    /// Each segment's end lying on the other, in turn: the first's start, the first's end, the
    /// second's start, the second's end.
    #[test]
    fn an_end_on_the_other_segment_meets_it() {
        let (along, across) = (([0, 0], [4, 0]), ([2, 0], [2, 3]));
        assert!(meet(across.0, across.1, along.0, along.1));
        assert!(meet(across.1, across.0, along.0, along.1));
        assert!(meet(along.0, along.1, across.0, across.1));
        assert!(meet(along.0, along.1, across.1, across.0));
        // Off its end, on the same line, it does not.
        assert!(!meet([5, 0], [5, 3], [0, 0], [4, 0]));
        assert!(!meet([0, 0], [4, 0], [5, 3], [5, 0]));
    }

    /// A triangle is convex; three corners on one line, of no area, are not, nor are fewer than
    /// three.
    #[test]
    fn a_triangle_is_convex_and_a_flat_ring_is_not() {
        assert!(is_convex(&[[0, 0], [4, 0], [0, 4]]));
        assert!(!is_convex(&[[0, 0], [2, 0], [4, 0]]));
        assert!(!is_convex(&[[0, 0], [4, 0]]));
    }

    /// A non-convex outline (an L) is cut into triangles that cover it exactly.
    #[test]
    fn an_l_is_cut_into_triangles_covering_it() {
        let l = [[0, 0], [6, 0], [6, 2], [2, 2], [2, 6], [0, 6]];
        let cut = triangles(&l).unwrap();
        assert_eq!(cut.len(), 4);
        let sum: i128 = cut.iter().map(|t| twice_area(t).unwrap()).sum();
        assert_eq!(sum, twice_area(&l).unwrap());
        assert!(cut.iter().all(|t| twice_area(t).unwrap() > 0));
    }

    /// A corner on a straight line adds nothing, and a ring that turns back is no outline.
    #[test]
    fn straight_corners_drop_out_and_a_fold_is_named() {
        let with_straight = [[0, 0], [2, 0], [4, 0], [4, 4], [0, 4]];
        let cut = triangles(&with_straight).unwrap();
        assert_eq!(cut.len(), 2);
        assert_eq!(not_simple(&with_straight), None);
        let square = vec![[0, 0], [4, 0], [4, 4], [0, 4]];
        assert_eq!(without_straight(&with_straight), square);
        // A run of them along one edge, one first in the ring and one last.
        assert_eq!(
            without_straight(&[[0, 0], [1, 0], [3, 0], [4, 0], [4, 4], [0, 4]]),
            square
        );
        assert_eq!(
            without_straight(&[[2, 0], [4, 0], [4, 4], [0, 4], [0, 0]]),
            [[4, 0], [4, 4], [0, 4], [0, 0]]
        );
        assert_eq!(
            without_straight(&[[0, 0], [4, 0], [4, 4], [0, 4], [0, 2]]),
            square
        );
        let fold = [[0, 0], [4, 0], [2, 0], [2, 3]];
        assert!(not_simple(&fold).unwrap().contains("straight back"));
        let bow = [[0, 0], [4, 4], [4, 0], [0, 4]];
        assert!(not_simple(&bow).unwrap().contains("meets"));
        let repeat = [[0, 0], [0, 0], [4, 0], [0, 4]];
        assert!(not_simple(&repeat).unwrap().contains("same point"));
    }
}
