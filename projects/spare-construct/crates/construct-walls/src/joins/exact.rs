//! The exact plan arithmetic of joins at any angle (job 6.1): where two layer faces cross, a face's
//! offset from its wall's line, and a point set back along a wall, each worked exactly in whole
//! numbers of any size (num-bigint) and rounded once to the nearest grid step, a half away from
//! zero. So every corner is within half a step (78.125 nm) of the true point on each axis, and a
//! corner of walls along the plan's axes, or of walls on whole ratios such as 3-4-5 where the
//! true point is a grid point, is exact.
//!
//! - `across`: `R(o)`, the offset of a face `o` steps to the right of a line along `d`: the true
//!   `o * (dy, -dx) / |d|`, each coordinate rounded once. It is construct-regen's
//!   `wall_plan::Plan::across` (the one rounding a layered wall's faces take), the same rounding
//!   of the same true value, so the faces the join rule meets are the faces the builders build; a
//!   test there pins that the two agree.
//! - `back`: the true `t * d / |d|`, `t` steps along a line, each coordinate rounded once: how
//!   far a wrapped end's layers are set back.
//! - `meet`: where two lines cross, the true point rounded once: two layer faces' corner.
//!
//! For a builder cutting a joined wall at an angle across at its openings' jambs (piece A110,
//! construct-regen's layered wall builder), two answers in the same way:
//!
//! - [`along_order`]: where a grid point lies along a wall's line against a whole number of steps
//!   along it, exactly: the true distance along is `(point - start) . d / |d|`, compared by
//!   squaring, with no rounding at all.
//! - [`at_along`]: the point of a line through two grid points (a joint's side of a layer piece)
//!   that lies a whole number of steps along a wall's line, the upright plane square to the wall
//!   there crossing it: the true point, each coordinate rounded once.
//!
//! The sizes: a coordinate is within `2^40` steps (`super::plan::LIMIT`), a direction within
//! `2^41`, so a cross product is under `2^83` and every numerator here under `2^126`; num-bigint
//! holds them without a bound to keep, and every answer is checked back into the grid.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "arbitrary-precision whole numbers, which never overflow; each division checks its               divisor beside it, and every answer is checked back into the grid"
)]
#![allow(
    clippy::many_single_char_names,
    reason = "geometry's own names: points p, q, directions d, e, coordinates x, y"
)]

use super::plan::{LIMIT, P};
use num_bigint::{BigInt, BigUint, Sign};
use num_integer::Integer;
use num_traits::{Signed, ToPrimitive, Zero};
use std::cmp::Ordering;

/// `n / sqrt(dd)` to the nearest whole number, a half away from zero: the largest `m` with
/// `(2m - 1)^2 * dd <= 4 n^2`, found as `floor((isqrt(floor(4 n^2 / dd)) + 1) / 2)`.
fn over_root(n: &BigInt, dd: &BigUint) -> Option<i64> {
    if dd.is_zero() {
        return None;
    }
    let size = n.magnitude();
    let four: BigUint = size * size * 4_u32;
    let v = (four / dd).sqrt();
    let m: BigUint = (v + 1_u32) / 2_u32;
    let m = BigInt::from_biguint(Sign::Plus, m);
    let m = if n.is_negative() { -m } else { m };
    within(&m)
}

/// A whole number back in the grid's range.
fn within(value: &BigInt) -> Option<i64> {
    let v = value.to_i64()?;
    (v.unsigned_abs() <= LIMIT.unsigned_abs()).then_some(v)
}

/// `a / b` to the nearest whole number, a half away from zero.
pub(crate) fn nearest(a: &BigInt, b: &BigInt) -> Option<i64> {
    if b.is_zero() {
        return None;
    }
    let (size_a, size_b) = (a.abs(), b.abs());
    let twice_b: BigInt = &size_b * 2;
    let num: BigInt = size_a * 2 + &size_b;
    let q = num.div_floor(&twice_b);
    let q = if a.is_negative() == b.is_negative() {
        q
    } else {
        -q
    };
    within(&q)
}

fn big(v: i64) -> BigInt {
    BigInt::from(v)
}

/// The square of a direction's length.
fn length_squared([dx, dy]: P) -> BigUint {
    let (x, y) = (big(dx), big(dy));
    (&x * &x + &y * &y).magnitude().clone()
}

/// `R(o)`: the offset of a face `o` steps to the right of a line along `d`, each coordinate the
/// nearest step to the true `o * (dy, -dx) / |d|`, a half away from zero. `None` for a direction
/// with no length or an offset beyond the grid.
#[must_use]
pub(super) fn across(o: i64, d: P) -> Option<P> {
    let [dx, dy] = d;
    let dd = length_squared(d);
    Some([
        over_root(&(big(o) * big(dy)), &dd)?,
        over_root(&(-(big(o) * big(dx))), &dd)?,
    ])
}

/// The true `t * d / |d|`, `t` steps along a line along `d`, each coordinate the nearest step.
#[must_use]
pub(super) fn back(t: i64, d: P) -> Option<P> {
    let [dx, dy] = d;
    let dd = length_squared(d);
    Some([
        over_root(&(big(t) * big(dx)), &dd)?,
        over_root(&(big(t) * big(dy)), &dd)?,
    ])
}

/// Where the line through `p` along `d` crosses the line through `q` along `e`, the true point's
/// coordinates each the nearest step; `None` for lines that do not cross (parallel) or a crossing
/// beyond the grid.
#[must_use]
pub(crate) fn meet(p: P, d: P, q: P, e: P) -> Option<P> {
    let ([px, py], [dx, dy], [qx, qy], [ex, ey]) = (p, d, q, e);
    let den = big(dx) * big(ey) - big(dy) * big(ex);
    if den.is_zero() {
        return None;
    }
    let (wx, wy) = (big(qx) - big(px), big(qy) - big(py));
    let num = &wx * big(ey) - &wy * big(ex);
    let x = big(px) * &den + big(dx) * &num;
    let y = big(py) * &den + big(dy) * &num;
    Some([nearest(&x, &den)?, nearest(&y, &den)?])
}

/// The sign of `a + b * sqrt(dd)`, `dd` above zero, as an ordering against zero: by the signs
/// alone where they agree, else by comparing `a^2` with `b^2 * dd`.
fn sign_of(a: &BigInt, b: &BigInt, dd: &BigUint) -> Ordering {
    let zero = BigInt::zero();
    match (a.cmp(&zero), b.cmp(&zero)) {
        (sa, Ordering::Equal) => sa,
        (Ordering::Equal, sb) => sb,
        (sa, sb) if sa == sb => sa,
        (sa, sb) => {
            let (aa, bb) = (
                a.magnitude() * a.magnitude(),
                b.magnitude() * b.magnitude() * dd,
            );
            match aa.cmp(&bb) {
                Ordering::Greater => sa,
                Ordering::Less => sb,
                Ordering::Equal => Ordering::Equal,
            }
        }
    }
}

/// The whole part of `b * sqrt(dd)` (rounded down, toward minus infinity).
fn floor_root(b: &BigInt, dd: &BigUint) -> BigInt {
    let square = b.magnitude() * b.magnitude() * dd;
    let root = square.sqrt();
    let whole = &root * &root == square;
    let root = BigInt::from_biguint(Sign::Plus, root);
    if !b.is_negative() {
        root
    } else if whole {
        -root
    } else {
        -root - 1
    }
}

/// `(a + b * sqrt(dd)) / c` to the nearest whole number, a half away from zero; `c` not zero,
/// `dd` above zero. With `c` made positive, a value `v` at or above zero is `floor(v + 1/2)`,
/// which is `floor((2a + c + 2b sqrt(dd)) / 2c)`: the root's own fraction never moves that whole
/// part, so `2b sqrt(dd)` is taken as its whole part ([`floor_root`]). A value below zero is
/// the same of `-v`, negated.
fn nearest_with_root(a: &BigInt, b: &BigInt, c: &BigInt, dd: &BigUint) -> Option<i64> {
    if c.is_zero() || dd.is_zero() {
        return None;
    }
    let (a, b, c) = if c.is_negative() {
        (-a, -b, -c)
    } else {
        (a.clone(), b.clone(), c.clone())
    };
    let twice: BigInt = &c * 2;
    let up = |a: &BigInt, b: &BigInt| -> BigInt {
        let m: BigInt = a * 2 + &c + floor_root(&(b * 2), dd);
        m.div_floor(&twice)
    };
    let n = if sign_of(&a, &b, dd) == Ordering::Less {
        -up(&-&a, &-&b)
    } else {
        up(&a, &b)
    };
    within(&n)
}

/// Where the grid point `point` lies along the line from `start` along `d`, against `at` steps
/// along it: `Less` when its true distance along, `(point - start) . d / |d|`, is short of `at`,
/// `Equal` when it is exactly `at`, `Greater` past it. Exact, nothing rounded. `None` for a
/// direction with no length.
#[must_use]
pub fn along_order(point: [i64; 2], start: [i64; 2], d: [i64; 2], at: i64) -> Option<Ordering> {
    let dd = length_squared(d);
    if dd.is_zero() {
        return None;
    }
    let ([px, py], [sx, sy], [dx, dy]) = (point, start, d);
    let k = (big(px) - big(sx)) * big(dx) + (big(py) - big(sy)) * big(dy);
    // k / |d| against at: the sign of k - at |d|.
    Some(sign_of(&k, &-big(at), &dd))
}

/// The point of the line through the grid points `p` and `q` that lies `at` steps along the line
/// from `start` along `d` (where the upright plane square to that line, `at` steps along it,
/// crosses the line through `p` and `q`): the true point `p + (q - p) t`, `t` such that its
/// distance along is `at`, each coordinate the nearest step, a half away from zero. `None` for a
/// line through `p` and `q` square to `d` (every point of it is as far along), a direction with
/// no length, or a point beyond the grid.
#[must_use]
pub fn at_along(
    p: [i64; 2],
    q: [i64; 2],
    start: [i64; 2],
    d: [i64; 2],
    at: i64,
) -> Option<[i64; 2]> {
    let dd = length_squared(d);
    let ([px, py], [qx, qy], [sx, sy], [dx, dy]) = (p, q, start, d);
    let (wx, wy) = (big(qx) - big(px), big(qy) - big(py));
    // How far along the line moves per unit of t, times |d|, and where p lies, times |d|.
    let c = &wx * big(dx) + &wy * big(dy);
    let k = (big(px) - big(sx)) * big(dx) + (big(py) - big(sy)) * big(dy);
    // t = (at |d| - k) / c, so each coordinate is (p c - w k + w at |d|) / c.
    let coordinate = |p: i64, w: &BigInt| {
        let a = big(p) * &c - w * &k;
        nearest_with_root(&a, &(w * big(at)), &c, &dd)
    };
    Some([coordinate(px, &wx)?, coordinate(py, &wy)?])
}

#[cfg(test)]
#[allow(
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    reason = "tests"
)]
mod tests {
    use super::*;

    /// On whole ratios the answers are exact; along an axis an offset is itself.
    #[test]
    fn whole_ratios_and_axes_are_exact() {
        assert_eq!(across(500, [3000, 4000]), Some([400, -300]));
        assert_eq!(across(-500, [3000, 4000]), Some([-400, 300]));
        assert_eq!(across(80_000, [10_000, 0]), Some([0, -80_000]));
        assert_eq!(across(3, [0, -7]), Some([-3, 0]));
        assert_eq!(back(10, [6, 8]), Some([6, 8]));
        assert_eq!(meet([0, 0], [1, 0], [5, -3], [0, 1]), Some([5, 0]));
        assert_eq!(meet([0, 0], [3, 4], [0, 50], [4, -3]), Some([24, 32]));
        // (4.8, 6.4) to the nearest step.
        assert_eq!(meet([0, 0], [3, 4], [0, 10], [4, -3]), Some([5, 6]));
        assert_eq!(meet([0, 0], [1, 0], [0, 5], [2, 0]), None);
    }

    /// A half rounds away from zero; every answer is within half a step of the true value.
    #[test]
    fn each_coordinate_is_the_nearest_step() {
        // (1, 1) at offset 1: (0.7071, -0.7071) -> (1, -1).
        assert_eq!(across(1, [1, 1]), Some([1, -1]));
        // On (6, 8), R(1) is (0.8, -0.6): (1, -1).
        assert_eq!(across(1, [6, 8]), Some([1, -1]));
        // 5 / 2 = 2.5 -> 3, -5 / 2 -> -3.
        assert_eq!(nearest(&big(5), &big(2)), Some(3));
        assert_eq!(nearest(&big(-5), &big(2)), Some(-3));
        assert_eq!(nearest(&big(5), &big(-2)), Some(-3));
        for d in [[7, 3], [-5, 11], [123_456_789, 98_765], [1, -1_000_000_000]] {
            let length = ((d[0] as f64).powi(2) + (d[1] as f64).powi(2)).sqrt();
            for t in [1_i64, 3, 80_000, -737_280, 64_000_000] {
                let [x, y] = back(t, d).unwrap();
                assert!((x as f64 - t as f64 * d[0] as f64 / length).abs() <= 0.5 + 1e-6);
                assert!((y as f64 - t as f64 * d[1] as f64 / length).abs() <= 0.5 + 1e-6);
            }
        }
        // Two lines at an angle off every whole ratio: within half a step of the true crossing.
        let (p, d, q, e) = ([0, 0], [7, 3], [1000, -50], [-2, 9]);
        let [x, y] = meet(p, d, q, e).unwrap();
        let den = (d[0] * e[1] - d[1] * e[0]) as f64;
        let s = ((q[0] - p[0]) * e[1] - (q[1] - p[1]) * e[0]) as f64 / den;
        assert!((x as f64 - s * d[0] as f64).abs() <= 0.5);
        assert!((y as f64 - s * d[1] as f64).abs() <= 0.5);
    }

    /// A point's place along a line is compared exactly: on a 3:4:5 line, on a line at 45
    /// degrees (where every place is a multiple of the root of two), behind the start and square
    /// to the line.
    #[test]
    fn a_place_along_a_line_is_compared_exactly() {
        let order = |p: P, s: P, d: P, at: i64| along_order(p, s, d, at).unwrap();
        assert_eq!(order([3, 4], [0, 0], [3, 4], 5), Ordering::Equal);
        assert_eq!(order([3, 4], [0, 0], [3, 4], 4), Ordering::Greater);
        assert_eq!(order([3, 4], [0, 0], [3, 4], 6), Ordering::Less);
        assert_eq!(order([4, -3], [0, 0], [3, 4], 0), Ordering::Equal);
        assert_eq!(order([103, 104], [100, 100], [6, 8], 5), Ordering::Equal);
        // (1, 0) is 0.7071 along (1, 1); (-2, -2) is -2.828.
        assert_eq!(order([1, 0], [0, 0], [1, 1], 0), Ordering::Greater);
        assert_eq!(order([1, 0], [0, 0], [1, 1], 1), Ordering::Less);
        assert_eq!(order([-2, -2], [0, 0], [1, 1], -3), Ordering::Greater);
        assert_eq!(order([-2, -2], [0, 0], [1, 1], -2), Ordering::Less);
        // 1000 steps along (1, 1) is 707.1 on each axis: (707, 707) falls short, (708, 708) passes.
        assert_eq!(order([707, 707], [0, 0], [1, 1], 1000), Ordering::Less);
        assert_eq!(order([708, 708], [0, 0], [1, 1], 1000), Ordering::Greater);
        assert_eq!(along_order([1, 1], [0, 0], [0, 0], 1), None);
    }

    /// The point of a side at a place along a wall: exact along an axis and on a 3:4:5 line where
    /// the true point is a grid point, a half away from zero, the nearest step otherwise, and
    /// none for a side square to the wall.
    #[test]
    fn a_side_at_a_place_along_a_line_is_the_nearest_step() {
        assert_eq!(at_along([0, -5], [10, 5], [0, 0], [1, 0], 4), Some([4, -1]));
        assert_eq!(at_along([0, 0], [2, 1], [0, 0], [1, 0], 1), Some([1, 1]));
        assert_eq!(at_along([0, 0], [2, -1], [0, 0], [1, 0], 1), Some([1, -1]));
        assert_eq!(at_along([0, 0], [-2, 1], [0, 0], [1, 0], -1), Some([-1, 1]));
        // Along (3, 4) from the origin, 10 steps along is the line 3x + 4y = 50: on y = 10 it is
        // x = 10 / 3, so 3; on y = 20 it is x = -10, a grid point.
        assert_eq!(
            at_along([0, 10], [10, 10], [0, 0], [3, 4], 10),
            Some([3, 10])
        );
        assert_eq!(
            at_along([0, 20], [10, 20], [0, 0], [3, 4], 10),
            Some([-10, 20])
        );
        // Either way round, the same point.
        assert_eq!(
            at_along([10, 20], [0, 20], [0, 0], [3, 4], 10),
            Some([-10, 20])
        );
        assert_eq!(at_along([5, 0], [5, 7], [0, 0], [1, 0], 5), None);
        assert_eq!(at_along([0, 0], [1, 1], [0, 0], [0, 0], 5), None);
        // Off every whole ratio: within half a step of the true point on each axis.
        for (p, q, s, d) in [
            ([0, 0], [7_000, -3_000], [-50, 20], [7, 3]),
            ([1_000, 2_000], [-4_000, 9_000], [0, 0], [-5, 11]),
            (
                [123_456, -98_765],
                [-1_000, 400_000],
                [17, -4],
                [123_456_789, 98_765],
            ),
            ([0, 0], [2_500_000, 4_330_000], [0, 0], [4_330, 2_500]),
        ] {
            let length = ((d[0] as f64).powi(2) + (d[1] as f64).powi(2)).sqrt();
            let along = |x: f64, y: f64| {
                ((x - s[0] as f64) * d[0] as f64 + (y - s[1] as f64) * d[1] as f64) / length
            };
            let (from, to) = (
                along(p[0] as f64, p[1] as f64),
                along(q[0] as f64, q[1] as f64),
            );
            for at in [1_i64, 3, 999, 80_000, -737] {
                let t = (at as f64 - from) / (to - from);
                let [x, y] = at_along(p, q, s, d, at).unwrap();
                assert!((x as f64 - (p[0] as f64 + t * (q[0] - p[0]) as f64)).abs() <= 0.5 + 1e-6);
                assert!((y as f64 - (p[1] as f64 + t * (q[1] - p[1]) as f64)).abs() <= 0.5 + 1e-6);
            }
        }
    }
}
