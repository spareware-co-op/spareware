//! Exact plan tests between a family's voids and what they cut (piece A146's review): whether two
//! outlines share any point ([`meets`]), whether an outline shares any area with a convex one
//! ([`shares_area`]), whether some of a void's side, or of its lower or upper face, is left in a
//! solid by the voids it is cut with ([`side_left`], [`face_left`]), the area that any of several
//! outlines cover ([`covered`]), and the convex hull of a set of points ([`hull`]). Every corner is
//! a grid point of the engine, so an orientation is a whole number, held exactly; a point where two
//! sides cross, or halfway between two such, is a fraction, held as num-bigint's whole numbers over
//! a whole denominator. So a void that only touches a slab edge is told exactly from one that cuts
//! it, a face is named only where some of it is left, and what voids that meet take from a floor is
//! counted once, exactly. These are written here, not taken from a geometry library: the ones that
//! exist work in floating point, which tells a touch from a cut only within a tolerance.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "every corner is a grid point of the engine, under 2^41 steps from the origin (each was \
              made a P3 first), so a difference is under 2^42 and a product of two under 2^84, \
              which an i128 holds; num-bigint's whole numbers cannot overflow"
)]

use num_bigint::{BigInt, Sign};
use num_integer::Integer as _;

/// A grid point in plan, in the engine's steps.
pub(super) type Point = [i64; 2];

/// A point of a clipped outline, `[x, y, w]`: the point `(x / w, y / w)`, `w` above zero.
type Fraction = [BigInt; 3];

/// Twice the signed area of the triangle `a`, `b`, `c`: above zero when `c` is left of `a` to `b`.
fn orient([ax, ay]: Point, [bx, by]: Point, [cx, cy]: Point) -> i128 {
    let w = i128::from;
    (w(bx) - w(ax)) * (w(cy) - w(ay)) - (w(by) - w(ay)) * (w(cx) - w(ax))
}

/// The sides of the loop through `ring`, each from a corner to the next.
fn sides<T: Copy>(ring: &[T]) -> impl Iterator<Item = (T, T)> + '_ {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(&a, &b)| (a, b))
}

/// Twice the signed area of the loop through `ring`: above zero anticlockwise.
fn twice_area(ring: &[Point]) -> i128 {
    sides(ring)
        .map(|([ax, ay], [bx, by])| {
            i128::from(ax) * i128::from(by) - i128::from(bx) * i128::from(ay)
        })
        .sum()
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

/// Whether `p`, on no side of `ring`, is inside it: its winding number is not zero.
fn inside(p: Point, ring: &[Point]) -> bool {
    let mut winding = 0_i64;
    for (a, b) in sides(ring) {
        if a[1] <= p[1] {
            if b[1] > p[1] && orient(a, b, p) > 0 {
                winding += 1;
            }
        } else if b[1] <= p[1] && orient(a, b, p) < 0 {
            winding -= 1;
        }
    }
    winding != 0
}

/// Whether the outlines `p` and `q` share any point: a side of one touches a side of the other, or
/// one lies inside the other.
pub(super) fn meets(p: &[Point], q: &[Point]) -> bool {
    sides(p).any(|s| sides(q).any(|t| touch(s, t)))
        || p.first().is_some_and(|&c| inside(c, q))
        || q.first().is_some_and(|&c| inside(c, p))
}

/// Whether the outline `ring` shares any area with the convex outline `convex` (touching it is
/// not sharing): `ring` clipped by each side of `convex` in turn (I. Sutherland and G. Hodgman,
/// 1974, which a convex clip takes exactly), what is left of it has an area above zero.
pub(super) fn shares_area(ring: &[Point], convex: &[Point]) -> bool {
    let mut clip = convex.to_vec();
    if twice_area(&clip) < 0 {
        clip.reverse();
    }
    let mut kept: Vec<Fraction> = ring
        .iter()
        .map(|&[x, y]| [BigInt::from(x), BigInt::from(y), BigInt::from(1)])
        .collect();
    if twice_area(ring) < 0 {
        kept.reverse();
    }
    for ([ax, ay], [bx, by]) in sides(&clip) {
        let (dx, dy) = (BigInt::from(bx - ax), BigInt::from(by - ay));
        let (ax, ay) = (BigInt::from(ax), BigInt::from(ay));
        let left = |[x, y, w]: &Fraction| &dx * (y - &ay * w) - &dy * (x - &ax * w);
        let mut next = Vec::with_capacity(kept.len().saturating_add(1));
        for (s, e) in kept.iter().zip(kept.iter().cycle().skip(1)) {
            let (fs, fe) = (left(s), left(e));
            let (s_in, e_in) = (fs.sign() != Sign::Minus, fe.sign() != Sign::Minus);
            if s_in != e_in {
                next.push(crossing(s, e, &fs, &fe));
            }
            if e_in {
                next.push(e.clone());
            }
        }
        kept = next;
    }
    area_above_zero(&kept)
}

/// Where the side `s`-`e` meets the line that `fs` and `fe` measure them from (each how far left
/// of it, times the same number above zero), its ends being on either side of it.
fn crossing(s: &Fraction, e: &Fraction, fs: &BigInt, fe: &BigInt) -> Fraction {
    let [sx, sy, sw] = s;
    let [ex, ey, ew] = e;
    let at = [fe * sx - fs * ex, fe * sy - fs * ey, fe * sw - fs * ew];
    if at[2].sign() == Sign::Minus {
        at.map(|c| -c)
    } else {
        at
    }
}

/// Whether the loop through `kept` has an area above zero.
fn area_above_zero(kept: &[Fraction]) -> bool {
    let (mut over, mut under) = (BigInt::from(0), BigInt::from(1));
    for ([px, py, pw], [qx, qy, qw]) in kept.iter().zip(kept.iter().cycle().skip(1)) {
        let top = px * qy - qx * py;
        let bottom = pw * qw;
        over = over * &bottom + top * &under;
        under *= bottom;
    }
    over.sign() == Sign::Plus
}

/// `orient` of a fraction: above zero when `p` is left of `a` to `b`, times `p`'s denominator.
fn orient_at([ax, ay]: Point, [bx, by]: Point, [x, y, w]: &Fraction) -> BigInt {
    BigInt::from(bx - ax) * (y - BigInt::from(ay) * w)
        - BigInt::from(by - ay) * (x - BigInt::from(ax) * w)
}

/// Whether the point `p`, on no side of `ring`, is inside it: its winding number is not zero.
fn inside_at(p: &Fraction, ring: &[Point]) -> bool {
    let [_, y, w] = p;
    let mut winding = 0_i64;
    for (a, b) in sides(ring) {
        let (a_under, b_under) = (BigInt::from(a[1]) * w <= *y, BigInt::from(b[1]) * w <= *y);
        if a_under && !b_under && orient_at(a, b, p).sign() == Sign::Plus {
            winding += 1;
        } else if !a_under && b_under && orient_at(a, b, p).sign() == Sign::Minus {
            winding -= 1;
        }
    }
    winding != 0
}

/// A number along a side or across the plan, `n / d`, `d` above zero.
pub(super) type Ratio = (BigInt, BigInt);

/// `a + b`, its whole numbers kept small by their greatest common divisor.
pub(super) fn add((n1, d1): &Ratio, (n2, d2): &Ratio) -> Ratio {
    let (n, d) = (n1 * d2 + n2 * d1, d1 * d2);
    let common = n.gcd(&d);
    if common > BigInt::from(1) {
        (n / &common, d / common)
    } else {
        (n, d)
    }
}

/// The area inside the loop through `ring`, either way round.
pub(super) fn area(ring: &[Point]) -> Ratio {
    (BigInt::from(twice_area(ring).abs()), BigInt::from(2))
}

/// `ratios` in order, each once.
fn in_order(ratios: &mut Vec<Ratio>) {
    ratios.sort_by(|(n1, d1), (n2, d2)| (n1 * d2).cmp(&(n2 * d1)));
    ratios.dedup_by(|(n1, d1), (n2, d2)| &*n1 * &*d2 == &*n2 * &*d1);
}

/// Halfway between `a` and `b`.
fn halfway((n1, d1): &Ratio, (n2, d2): &Ratio) -> Ratio {
    (n1 * d2 + n2 * d1, BigInt::from(2) * d1 * d2)
}

/// Where the sides `p`-`q` and `r`-`s` cross, as how far along `p`-`q`, when they cross at one
/// point inside both.
fn crossing_along((p, q): (Point, Point), (r, s): (Point, Point)) -> Option<Ratio> {
    let (d1, d2) = (orient(r, s, p), orient(r, s, q));
    let (d3, d4) = (orient(p, q, r), orient(p, q, s));
    (d1.signum() * d2.signum() < 0 && d3.signum() * d4.signum() < 0).then(|| {
        if d1 > d2 {
            (BigInt::from(d1), BigInt::from(d1 - d2))
        } else {
            (BigInt::from(-d1), BigInt::from(d2 - d1))
        }
    })
}

/// Whether some of the upright face over the side `a`-`b` of a void's outline (anticlockwise),
/// between the heights `band`, is left in a solid by the cutters it is united with, `others` (each
/// another void's outline, anticlockwise, and the heights its cutter runs between): some of it
/// inside none of them, nor against a side of one running the other way (two voids side by side,
/// whose union has no face there). Against a side running the same way it is left: both voids are
/// on the same side of it.
pub(super) fn side_left(
    (a, b): (Point, Point),
    [low, high]: [i64; 2],
    others: &[(&[Point], [i64; 2])],
) -> bool {
    if low >= high || a == b {
        return false;
    }
    let near: Vec<(&[Point], [i64; 2])> = others
        .iter()
        .copied()
        .filter(|&(ring, _)| sides(ring).any(|s| touch(s, (a, b))) || inside(a, ring))
        .collect();
    let mut heights = vec![low, high];
    for (_, reach) in &near {
        heights.extend(reach.iter().copied().filter(|&h| low < h && h < high));
    }
    heights.sort_unstable();
    heights.dedup();
    heights
        .iter()
        .zip(heights.iter().skip(1))
        .any(|(&from, &to)| {
            let over: Vec<&[Point]> = near
                .iter()
                .filter(|(_, [l, h])| *l <= from && to <= *h)
                .map(|(ring, _)| *ring)
                .collect();
            along_left((a, b), &over)
        })
}

/// Whether some of the side `a`-`b` lies inside none of `others` and against none of their sides
/// running the other way: the side cut where each of their corners lies on it and each of their
/// sides crosses it, and the middle of each piece asked.
fn along_left((a, b): (Point, Point), others: &[&[Point]]) -> bool {
    if others.is_empty() {
        return true;
    }
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = i128::from(dx) * i128::from(dx) + i128::from(dy) * i128::from(dy);
    let mut cuts: Vec<Ratio> = vec![
        (BigInt::from(0), BigInt::from(1)),
        (BigInt::from(1), BigInt::from(1)),
    ];
    for ring in others {
        for &v in *ring {
            if orient(a, b, v) == 0 && within(v, a, b) {
                let dot = i128::from(v[0] - a[0]) * i128::from(dx)
                    + i128::from(v[1] - a[1]) * i128::from(dy);
                cuts.push((BigInt::from(dot), BigInt::from(length)));
            }
        }
        cuts.extend(sides(ring).filter_map(|s| crossing_along((a, b), s)));
    }
    in_order(&mut cuts);
    cuts.iter().zip(cuts.iter().skip(1)).any(|(t1, t2)| {
        let (num, den) = halfway(t1, t2);
        let middle = [
            BigInt::from(a[0]) * &den + BigInt::from(dx) * &num,
            BigInt::from(a[1]) * &den + BigInt::from(dy) * &num,
            den,
        ];
        !others.iter().any(|&ring| {
            let on = sides(ring).find(|&(from, to)| {
                orient_at(from, to, &middle).sign() == Sign::NoSign && {
                    let [mx, my, weight] = &middle;
                    let between = |one: i64, other: i64, at: &BigInt| {
                        BigInt::from(one.min(other)) * weight <= *at
                            && *at <= BigInt::from(one.max(other)) * weight
                    };
                    between(from[0], to[0], mx) && between(from[1], to[1], my)
                }
            });
            match on {
                Some((from, to)) => {
                    i128::from(dx) * i128::from(to[0] - from[0])
                        + i128::from(dy) * i128::from(to[1] - from[1])
                        < 0
                }
                None => inside_at(&middle, ring),
            }
        })
    })
}

/// Whether some of the area inside `ring` lies inside none of `others`: the plan cut at every
/// corner's and every crossing's `x`, and each strip at every side across it, and the middle of
/// each piece asked, which lies on no side.
pub(super) fn face_left(ring: &[Point], others: &[&[Point]]) -> bool {
    let near: Vec<&[Point]> = others.iter().copied().filter(|o| meets(ring, o)).collect();
    let all: Vec<(Point, Point)> = std::iter::once(ring)
        .chain(near.iter().copied())
        .flat_map(sides)
        .collect();
    let xs = columns(&all);
    xs.iter().zip(xs.iter().skip(1)).any(|(x1, x2)| {
        let (x, w) = halfway(x1, x2);
        let ys = across(&all, &x, &w);
        ys.iter().zip(ys.iter().skip(1)).any(|(y1, y2)| {
            let (y, v) = halfway(y1, y2);
            let middle = [&x * &v, y * &w, &w * &v];
            inside_at(&middle, ring) && !near.iter().any(|o| inside_at(&middle, o))
        })
    })
}

/// The `x` of every corner of `all`'s sides and of every point where two of them cross, in order,
/// each once: no two sides cross between two of them.
fn columns(all: &[(Point, Point)]) -> Vec<Ratio> {
    let mut xs: Vec<Ratio> = all
        .iter()
        .map(|&(p, _)| (BigInt::from(p[0]), BigInt::from(1)))
        .collect();
    for (k, &(p, q)) in all.iter().enumerate() {
        for &other in all.iter().skip(k + 1) {
            if let Some((n, d)) = crossing_along((p, q), other) {
                xs.push((BigInt::from(p[0]) * &d + BigInt::from(q[0] - p[0]) * n, d));
            }
        }
    }
    in_order(&mut xs);
    xs
}

/// The `y` at `x / w` of each of `all`'s sides across it (from one side of it to the other), in
/// order, each once.
fn across(all: &[(Point, Point)], x: &BigInt, w: &BigInt) -> Vec<Ratio> {
    let mut ys: Vec<Ratio> = all
        .iter()
        .filter(|(p, q)| {
            let (lo, hi) = (p[0].min(q[0]), p[0].max(q[0]));
            BigInt::from(lo) * w < *x && *x < BigInt::from(hi) * w
        })
        .map(|&(p, q)| {
            let run = BigInt::from(q[0] - p[0]);
            let n = BigInt::from(p[1]) * &run * w
                + BigInt::from(q[1] - p[1]) * (x - BigInt::from(p[0]) * w);
            let d = run * w;
            if d.sign() == Sign::Minus {
                (-n, -d)
            } else {
                (n, d)
            }
        })
        .collect();
    in_order(&mut ys);
    ys
}

/// The area inside any of `rings` (each either way round), and inside `within` when it is given (a
/// convex loop): the plan cut at every corner's and every crossing's `x` into strips, inside which
/// no two sides cross, each strip cut by the sides across it into trapezoids, and each trapezoid
/// whose middle is inside some ring (and `within`) counted once, as its width times its height
/// halfway across. So where outlines overlap their area is counted once.
pub(super) fn covered(rings: &[&[Point]], within: Option<&[Point]>) -> Ratio {
    let all: Vec<(Point, Point)> = rings
        .iter()
        .copied()
        .chain(within)
        .flat_map(sides)
        .collect();
    let xs = columns(&all);
    let mut sum: Ratio = (BigInt::from(0), BigInt::from(1));
    for (x1, x2) in xs.iter().zip(xs.iter().skip(1)) {
        let (x, w) = halfway(x1, x2);
        let width = (&x2.0 * &x1.1 - &x1.0 * &x2.1, &x1.1 * &x2.1);
        let ys = across(&all, &x, &w);
        for (y1, y2) in ys.iter().zip(ys.iter().skip(1)) {
            let (y, v) = halfway(y1, y2);
            let middle = [&x * &v, y * &w, &w * &v];
            let counted = rings.iter().any(|ring| inside_at(&middle, ring))
                && within.is_none_or(|convex| inside_at(&middle, convex));
            if counted {
                let height = (&y2.0 * &y1.1 - &y1.0 * &y2.1, &y1.1 * &y2.1);
                sum = add(&sum, &(&width.0 * height.0, &width.1 * height.1));
            }
        }
    }
    sum
}

/// The convex hull of `points`, anticlockwise, no corner on a side (A. M. Andrew, 1979).
pub(super) fn hull(points: &[Point]) -> Vec<Point> {
    let mut sorted = points.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    if sorted.len() < 3 {
        return sorted;
    }
    let mut lower = chain(sorted.iter().copied());
    lower.extend(chain(sorted.iter().rev().copied()));
    lower
}

/// One chain of [`hull`]: `points` in order, each corner kept only where the chain turns left
/// there, the last left off (it starts the other chain).
fn chain(points: impl Iterator<Item = Point>) -> Vec<Point> {
    let mut made: Vec<Point> = Vec::new();
    for p in points {
        while made.len() >= 2 {
            let n = made.len();
            let (Some(&a), Some(&b)) = (made.get(n - 2), made.get(n - 1)) else {
                break;
            };
            if orient(a, b, p) > 0 {
                break;
            }
            made.pop();
        }
        made.push(p);
    }
    made.pop();
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: i64, y: i64, side: i64) -> Vec<Point> {
        vec![[x, y], [x + side, y], [x + side, y + side], [x, y + side]]
    }

    /// Two segments touch where an end of one lies on the other and nothing else does: the second
    /// end of the first on the second, and the first end of the second on the first.
    #[test]
    fn a_segment_touches_where_one_end_lies_on_the_other() {
        assert!(touch(([0, 0], [5, 0]), ([5, -5], [5, 5])));
        assert!(touch(([5, -5], [5, 5]), ([5, 0], [10, 0])));
        assert!(!touch(([0, 0], [4, 0]), ([5, -5], [5, 5])));
    }

    /// Two outlines meet when they share any point, a corner, a side or an area, or one holds the
    /// other; apart, they do not. An outline drawn either way round is the same outline.
    #[test]
    fn two_outlines_meet_when_they_share_any_point() {
        let a = square(0, 0, 10);
        for (x, y) in [(10, 0), (10, 10), (5, 5), (-5, -5), (2, 2), (-10, 3)] {
            assert!(meets(&a, &square(x, y, 10)), "at {x}, {y}");
            assert!(meets(&square(x, y, 10), &a), "at {x}, {y}, the other way");
        }
        assert!(meets(&square(-10, -10, 30), &a), "round it");
        let mut backwards = square(5, 5, 2);
        backwards.reverse();
        assert!(meets(&a, &backwards), "inside, drawn clockwise");
        for (x, y) in [(11, 0), (0, 11), (-11, -11), (20, 20)] {
            assert!(!meets(&a, &square(x, y, 10)), "apart at {x}, {y}");
        }
    }

    /// An outline shares area with a convex one only where they overlap: touching along a side or
    /// at a corner shares none, nor does lying in a notch beside it; overlapping by one step does,
    /// as does lying inside it or holding it, and a concave outline crossing it.
    #[test]
    fn an_outline_shares_area_only_where_it_overlaps() {
        // A slab edge's piece: a trapezoid with mitred ends, as e0 along y = 0.
        let piece = vec![[0, 0], [4000, 0], [3600, 400], [400, 400]];
        assert!(
            !shares_area(&square(100, 300, 100), &piece),
            "beside the mitre"
        );
        assert!(
            !shares_area(&square(1950, 400, 100), &piece),
            "touching its inner side"
        );
        assert!(
            !shares_area(&square(1950, -100, 100), &piece),
            "touching its outer side"
        );
        assert!(
            !shares_area(&square(4000, -50, 10), &piece),
            "touching a corner"
        );
        assert!(
            shares_area(&square(1950, 399, 100), &piece),
            "a step over its inner side"
        );
        assert!(shares_area(&square(1950, 150, 100), &piece), "inside it");
        assert!(shares_area(&square(-100, -100, 5000), &piece), "round it");
        assert!(
            shares_area(&square(150, 100, 100), &piece),
            "across the mitre"
        );
        let mut backwards = piece.clone();
        backwards.reverse();
        assert!(
            shares_area(&square(1950, 150, 100), &backwards),
            "the piece drawn clockwise"
        );
        // An L whose notch holds a corner of the square and whose arms do not reach it.
        let l = vec![[0, 0], [30, 0], [30, 10], [10, 10], [10, 30], [0, 30]];
        assert!(!shares_area(&l, &square(10, 10, 20)), "in the notch");
        assert!(shares_area(&l, &square(9, 9, 20)), "a step into each arm");
    }

    /// A side is left in a solid where some of it is inside no other void united with it, nor
    /// against another's side running the other way, over some of its heights: beside another
    /// void running down its side it is not, unless that void is lower or shorter; on another's
    /// side running the same way, or crossing out of it, it is; inside another, or inside an L's
    /// arm, it is not, but across the L's notch it is.
    #[test]
    fn a_side_is_left_where_no_other_void_takes_it() {
        let a = square(0, 0, 10);
        let all = [0, 10];
        // The other void's left side runs down a's right side, which runs up.
        let beside = square(10, 0, 10);
        assert!(
            !side_left(([10, 0], [10, 10]), all, &[(&beside, all)]),
            "beside"
        );
        assert!(
            side_left(([10, 0], [10, 10]), all, &[(&beside, [0, 5])]),
            "beside, lower"
        );
        assert!(
            side_left(([10, 0], [10, 10]), all, &[(&square(10, 2, 10), all)]),
            "shorter"
        );
        assert!(
            !side_left(
                ([10, 0], [10, 10]),
                all,
                &[(&beside, [0, 5]), (&beside, [5, 10])]
            ),
            "two heights"
        );
        assert!(!side_left(([10, 0], [10, 10]), [3, 3], &[]), "no height");
        assert!(side_left(([10, 0], [10, 10]), all, &[]), "alone");
        // On a's bottom side, running the same way.
        assert!(
            side_left(([0, 0], [5, 0]), all, &[(&a, all)]),
            "the same way"
        );
        assert!(!side_left(([2, 5], [8, 5]), all, &[(&a, all)]), "inside");
        assert!(
            side_left(([5, 5], [15, 5]), all, &[(&a, all)]),
            "crossing out"
        );
        let l: Vec<Point> = vec![[0, 0], [30, 0], [30, 10], [10, 10], [10, 30], [0, 30]];
        assert!(
            !side_left(([2, 5], [28, 5]), all, &[(&l, all)]),
            "in an arm"
        );
        assert!(
            side_left(([5, 25], [25, 5]), all, &[(&l, all)]),
            "across the notch"
        );
        assert!(
            !side_left(
                ([5, 25], [25, 5]),
                all,
                &[(&l, all), (&square(10, 10, 20), all)]
            ),
            "the notch filled"
        );
    }

    /// A void's lower or upper face is left where some of its area is over none of the voids
    /// that take the heights past it: none inside one void, nor inside two side by side; some
    /// past the edge of one, and in an L's notch.
    #[test]
    fn a_face_is_left_where_no_other_void_takes_it() {
        let a = square(0, 0, 10);
        assert!(face_left(&a, &[]), "alone");
        assert!(!face_left(&a, &[&square(-1, -1, 12)]), "inside one");
        assert!(!face_left(&a, &[&a]), "the same");
        let (left, right): (Vec<Point>, Vec<Point>) = (
            vec![[-1, -1], [5, -1], [5, 11], [-1, 11]],
            vec![[5, -1], [11, -1], [11, 11], [5, 11]],
        );
        assert!(!face_left(&a, &[&left, &right]), "inside two side by side");
        assert!(face_left(&a, &[&left]), "half of it");
        assert!(face_left(&a, &[&square(1, 0, 10)]), "a step past one");
        let l: Vec<Point> = vec![[0, 0], [30, 0], [30, 10], [10, 10], [10, 30], [0, 30]];
        assert!(face_left(&square(5, 5, 10), &[&l]), "in the notch");
        assert!(
            !face_left(&square(0, 0, 10), &[&l]),
            "in the corner of the L"
        );
        let mut backwards = square(5, 5, 10);
        backwards.reverse();
        assert!(face_left(&backwards, &[&l]), "drawn clockwise");
    }

    fn ratio(n: i64, d: i64) -> Ratio {
        (BigInt::from(n), BigInt::from(d))
    }

    /// The area any of several outlines cover is counted once where they overlap, exactly: two
    /// squares overlapping, side by side, one inside the other, an L with its notch filled, either
    /// way round; where two sides cross at a fraction of a step, the fraction; and inside a convex
    /// outline, only what is inside it.
    #[test]
    fn what_outlines_cover_is_counted_once() {
        let a = square(0, 0, 10);
        assert_eq!(covered(&[&a], None), ratio(100, 1));
        assert_eq!(
            covered(&[&a, &square(5, 0, 10)], None),
            ratio(150, 1),
            "overlapping"
        );
        assert_eq!(
            covered(&[&a, &square(10, 0, 10)], None),
            ratio(200, 1),
            "side by side"
        );
        assert_eq!(
            covered(&[&a, &square(2, 2, 4)], None),
            ratio(100, 1),
            "one inside"
        );
        assert_eq!(covered(&[&a, &a], None), ratio(100, 1), "the same twice");
        let l: Vec<Point> = vec![[0, 0], [30, 0], [30, 10], [10, 10], [10, 30], [0, 30]];
        assert_eq!(covered(&[&l], None), ratio(500, 1), "an L");
        assert_eq!(
            covered(&[&l, &square(10, 10, 20)], None),
            ratio(900, 1),
            "its notch filled"
        );
        let mut backwards = l.clone();
        backwards.reverse();
        assert_eq!(
            covered(&[&backwards, &square(10, 10, 20)], None),
            ratio(900, 1),
            "clockwise"
        );
        // Two triangles whose sides cross at (3/4, 1/4): 1/2 + 3/2, less 3/8 counted twice.
        let (t1, t2): (Vec<Point>, Vec<Point>) =
            (vec![[0, 0], [1, 0], [0, 1]], vec![[0, 0], [3, 1], [0, 1]]);
        assert_eq!(
            covered(&[&t1, &t2], None),
            ratio(13, 8),
            "crossing at a fraction"
        );
        let inside: Vec<Point> = vec![[0, 0], [4, 0], [4, 4], [0, 4]];
        assert_eq!(covered(&[&a], Some(&inside)), ratio(16, 1), "within");
        assert_eq!(
            covered(&[&square(2, 2, 10), &square(-5, -5, 8)], Some(&inside)),
            ratio(12, 1),
            "two, within"
        );
        assert_eq!(
            covered(&[&square(20, 20, 5)], Some(&inside)),
            ratio(0, 1),
            "outside it"
        );
        assert_eq!(covered(&[], None), ratio(0, 1), "none");
    }

    /// A sum of fractions is kept in its lowest terms, and an outline's area is the same either
    /// way round.
    #[test]
    fn fractions_add_in_lowest_terms() {
        assert_eq!(add(&ratio(1, 2), &ratio(1, 3)), ratio(5, 6));
        assert_eq!(add(&ratio(1, 4), &ratio(1, 4)), ratio(1, 2));
        assert_eq!(add(&ratio(3, 4), &ratio(-3, 4)), ratio(0, 1));
        let mut ring = square(0, 0, 3);
        assert_eq!(area(&ring), ratio(18, 2));
        ring.reverse();
        assert_eq!(area(&ring), ratio(18, 2));
    }

    /// The hull of a slab edge's top and foot is the convex outline round both, anticlockwise,
    /// with no corner on a side.
    #[test]
    fn the_hull_is_the_convex_outline_round_every_point() {
        let points = [
            [0, 0],
            [4000, 0],
            [3600, 400],
            [400, 400],
            [0, 0],
            [4000, 0],
            [3800, 200],
            [200, 200],
            [2000, 0],
        ];
        assert_eq!(
            hull(&points),
            vec![[0, 0], [4000, 0], [3600, 400], [400, 400]]
        );
        assert_eq!(hull(&[[0, 0], [1, 1]]), vec![[0, 0], [1, 1]]);
        let wider = [[0, 0], [10, 0], [10, 5], [0, 5], [5, 9]];
        assert_eq!(hull(&wider), vec![[0, 0], [10, 0], [10, 5], [5, 9], [0, 5]]);
    }

    /// Three points are a hull of their own, anticlockwise from the leftmost; three in a line are
    /// a hull of their two ends.
    #[test]
    fn three_points_make_a_hull_anticlockwise() {
        assert_eq!(
            hull(&[[0, 0], [0, 10], [10, 0]]),
            vec![[0, 0], [10, 0], [0, 10]]
        );
        assert_eq!(hull(&[[0, 0], [5, 0], [10, 0]]), vec![[0, 0], [10, 0]]);
    }

    /// A corner of one outline on the middle of another's side is a meeting, whichever outline is
    /// named first: the corner ends one of its sides and starts the next, and lies on the other's
    /// side without crossing it.
    #[test]
    fn a_corner_on_another_side_meets_it() {
        let a = square(0, 0, 10);
        let below: Vec<Point> = vec![[4, -5], [6, -5], [5, 0]];
        assert!(meets(&a, &below), "the side named first");
        assert!(meets(&below, &a), "the corner named first");
    }

    /// Outlines apart do not meet, though a corner of each lies in the box of the other's
    /// slanting side: a corner off a side's line is not on it.
    #[test]
    fn a_corner_beside_a_slanting_side_is_not_on_it() {
        let triangle: Vec<Point> = vec![[0, 0], [10, 0], [0, 10]];
        // Its slanting sides, and the corner between them, on x + y = 12.
        let beyond: Vec<Point> = vec![[6, 6], [14, -2], [14, 14], [-2, 14]];
        assert!(!meets(&triangle, &beyond));
        assert!(!meets(&beyond, &triangle));
    }

    /// An outline outside another, its first corner level with the other's corner, does not meet
    /// it: a side that ends level with the point does not pass it.
    #[test]
    fn a_point_level_with_a_corner_outside_is_outside() {
        let arrow: Vec<Point> = vec![[0, 0], [10, 5], [0, 10]];
        assert!(!meets(&square(-5, 5, 1), &arrow));
    }

    /// An outline drawn clockwise shares area with a convex one just as drawn anticlockwise.
    #[test]
    fn an_outline_drawn_clockwise_shares_area() {
        let piece = vec![[0, 0], [4000, 0], [3600, 400], [400, 400]];
        let mut ring = square(1950, 150, 100);
        ring.reverse();
        assert!(shares_area(&ring, &piece));
    }

    /// A slanting side that starts off the axis bounds what it encloses: the triangle (0, 2),
    /// (4, 2), (0, 6) covers 8.
    #[test]
    fn a_slanting_side_off_the_axis_bounds_what_is_covered() {
        let triangle: Vec<Point> = vec![[0, 2], [4, 2], [0, 6]];
        assert_eq!(covered(&[&triangle], None), ratio(8, 1));
    }

    /// Two triangles away from the origin whose sides cross at (7/2, 1/2): they cover 2 and 6,
    /// with 3/2 of it shared, 13/2 in all.
    #[test]
    fn a_crossing_away_from_the_origin_is_counted_exactly() {
        let (t1, t2): (Vec<Point>, Vec<Point>) =
            (vec![[2, 0], [4, 0], [2, 2]], vec![[2, 0], [8, 2], [2, 2]]);
        assert_eq!(covered(&[&t1, &t2], None), ratio(13, 2));
    }

    /// A side with its heights the wrong way up, or one of no length, is left nowhere.
    #[test]
    fn a_side_upside_down_or_of_no_length_is_not_left() {
        assert!(!side_left(([10, 0], [10, 10]), [5, 3], &[]), "upside down");
        assert!(!side_left(([1, 1], [1, 1]), [0, 10], &[]), "no length");
    }

    /// A void only above the side's heights takes no part: beside a void over all of them, the
    /// side is not left, though another void beside it runs from 20 to 30.
    #[test]
    fn a_void_above_the_heights_does_not_cut_them() {
        let beside = square(10, 0, 10);
        assert!(!side_left(
            ([10, 0], [10, 10]),
            [0, 10],
            &[(&beside, [0, 10]), (&beside, [20, 30])]
        ));
    }

    /// A side inside one prong of a U is not left, though its line runs on across the notch and
    /// through the other prong: only sides crossing the side itself cut it.
    #[test]
    fn a_side_in_one_prong_of_a_u_is_not_left() {
        let u: Vec<Point> = vec![
            [0, 0],
            [30, 0],
            [30, 20],
            [20, 20],
            [20, 10],
            [10, 10],
            [10, 20],
            [0, 20],
        ];
        assert!(!side_left(([2, 15], [4, 15]), [0, 10], &[(&u, [0, 10])]));
    }

    /// A side against a void whose corner lies on the side's line beyond its end, past a notch, is
    /// not left: only corners on the side itself cut it.
    #[test]
    fn a_corner_on_the_line_beyond_a_side_does_not_cut_it() {
        let notched: Vec<Point> = vec![[0, -10], [20, -10], [20, 0], [15, -5], [10, 0], [0, 0]];
        assert!(!side_left(
            ([0, 0], [10, 0]),
            [0, 10],
            &[(&notched, [0, 10])]
        ));
    }

    /// A side against two voids end to end, each with a side running the other way along half of
    /// it, is not left: along x, with the voids below it, and up y, with them to its right.
    #[test]
    fn a_side_against_two_voids_end_to_end_is_not_left() {
        let all = [0, 10];
        let (first, second) = (square(0, -5, 5), square(5, -5, 5));
        assert!(
            !side_left(([0, 0], [10, 0]), all, &[(&first, all), (&second, all)]),
            "along x"
        );
        let (lower, upper) = (square(0, 0, 5), square(0, 5, 5));
        assert!(
            !side_left(([0, 0], [0, 10]), all, &[(&lower, all), (&upper, all)]),
            "up y"
        );
    }

    /// A side one step long, away from the origin, against a void's side running the other way
    /// is not left, along x or along y.
    #[test]
    fn a_short_side_away_from_the_origin_against_a_void_is_not_left() {
        let all = [0, 10];
        let below = square(10, -1, 1);
        assert!(
            !side_left(([10, 0], [11, 0]), all, &[(&below, all)]),
            "along x"
        );
        let right = square(0, 10, 1);
        assert!(
            !side_left(([0, 10], [0, 11]), all, &[(&right, all)]),
            "along y"
        );
    }
}
