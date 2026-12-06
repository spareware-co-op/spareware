//! Exact points whose coordinates share one square root, and the one place a snap's point is
//! rounded.
//!
//! Every point a snap finds is one of three sorts: a point of the model, in whole steps; a rational
//! point (where two straight lines cross, the foot of a perpendicular, a segment's middle); or a
//! point whose two coordinates share one square root (where a line meets a circle, where two
//! circles meet, the point of a circle nearest a point, a tangent's point). All three are an
//! [`Exact`]: `x = (xa + xb sqrt(d)) / c` and `y = (ya + yb sqrt(d)) / c`, with `c > 0` and
//! `d >= 0`, in whole numbers of any size.
//!
//! **Signs and floors, exactly.** The sign of `a + b sqrt(d)` ([`sign`]) is a comparison of `a^2`
//! with `b^2 d` when the two terms have opposite signs. The floor of `(a + b sqrt(d)) / c`
//! ([`floor`]) needs only `s`, the floor of `|b| sqrt(d)`, which is the floor of the square root of
//! the whole number `b^2 d` (`BigUint::sqrt`): when `s^2 = b^2 d` the root is `s` and the number is
//! rational; otherwise the root lies strictly between `s` and `s + 1`, and the proof beside
//! [`floor`] shows the floor is then one floor division. Nothing here is a float, nothing is
//! approximated, and the same input gives the same answer on every machine.
//!
//! **Rounding.** [`Exact::round`] gives the nearest whole step to each coordinate, a half rounding
//! up (towards +x and +y), as construct-grids' nearest point and construct-dimensions' centres
//! round: the floor of the value plus a half, so a whole-step translation of a drawing moves its
//! snaps by the same steps. A tie can only be met by a rational coordinate.
//!
//! Why this is written here and not taken from a library: num-bigint (MIT OR Apache-2.0) does the
//! arithmetic and gives the floor of a square root, and num-integer (MIT OR Apache-2.0) the floor
//! division; the field of one square root, its sign and the rounding to the grid are the snap's own
//! rule, a few lines, each proved where it is written.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "whole numbers of any size cannot overflow, and every divisor here is above zero"
)]
#![allow(
    clippy::many_single_char_names,
    reason = "the names are those of the formulas in the module's header: a, b, c, d, s"
)]

use num_bigint::{BigInt, Sign};
use num_integer::Integer;
use std::cmp::Ordering;

/// A whole number of any size.
pub(crate) fn big(value: i64) -> BigInt {
    BigInt::from(value)
}

/// The sign of `a + b sqrt(d)`, for `d >= 0`.
pub(crate) fn sign(a: &BigInt, b: &BigInt, d: &BigInt) -> Ordering {
    let zero = BigInt::ZERO;
    if *b == zero || *d == zero {
        return a.cmp(&zero);
    }
    // `b sqrt(d)` is not zero and has b's sign.
    let root = b.cmp(&zero);
    let plain = a.cmp(&zero);
    if plain == Ordering::Equal || plain == root {
        return root;
    }
    // Opposite signs: the larger in size decides, and their sizes compare as their squares do.
    match (a * a).cmp(&(b * b * d)) {
        Ordering::Greater => plain,
        Ordering::Less => root,
        Ordering::Equal => Ordering::Equal,
    }
}

/// The floor of `(a + b sqrt(d)) / c`; `None` unless `c > 0` and `d >= 0`, so that no divisor is
/// ever zero and no root is of a number below zero.
///
/// Let `s` be the floor of `|b| sqrt(d)`. If `s^2 = b^2 d`, the number is the rational
/// `(a +- s) / c`. Otherwise `|b| sqrt(d)` lies strictly between `s` and `s + 1`:
/// - for `b > 0` the number lies strictly between `(a + s) / c` and `(a + s + 1) / c`. A whole
///   number `k` above the first and not above the second would have `kc` strictly above `a + s` and
///   not above `a + s + 1`, so `kc = a + s + 1` and the number is below `k`: the floor is that of
///   `(a + s) / c`;
/// - for `b < 0` the number lies strictly between `(a - s - 1) / c` and `(a - s) / c`. Let `m` be
///   the floor of the first: `a - s - 1 < (m + 1) c`, so `a - s <= (m + 1) c` and the number is
///   below `m + 1`: the floor is `m`.
pub(crate) fn floor(a: &BigInt, b: &BigInt, d: &BigInt, c: &BigInt) -> Option<BigInt> {
    if c.sign() != Sign::Plus || d.sign() == Sign::Minus {
        return None;
    }
    // With `b` or `d` zero, `s` is zero and the number is the rational `a / c`.
    let square = b * b * d;
    let s = BigInt::from(square.magnitude().sqrt());
    let negative = b.sign() == Sign::Minus;
    if &s * &s == square {
        let root = if negative { -s } else { s };
        return Some((a + root).div_floor(c));
    }
    if negative {
        Some((a - s - BigInt::from(1)).div_floor(c))
    } else {
        Some((a + s).div_floor(c))
    }
}

/// The nearest whole number to `(a + b sqrt(d)) / c`, a half rounding up: the floor of
/// `(2a + c + 2b sqrt(d)) / 2c`. `None` past 64 bits, or unless `c > 0` and `d >= 0`.
pub(crate) fn nearest(a: &BigInt, b: &BigInt, d: &BigInt, c: &BigInt) -> Option<i64> {
    let two = big(2);
    let rounded = floor(&(a * &two + c), &(b * &two), d, &(c * &two))?;
    i64::try_from(&rounded).ok()
}

/// A point found by a snap, exactly, before it is rounded once to the grid ([`Exact::round`]): a
/// point of whole steps, a rational point, or a point whose two coordinates share one square root
/// (the module's header). A kind is handed these by the shapes it asks and hands them on to
/// [`crate::Found`]; it can make one of whole steps itself ([`Exact::at`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exact {
    x: [BigInt; 2],
    y: [BigInt; 2],
    d: BigInt,
    c: BigInt,
}

impl Exact {
    /// A point of whole steps.
    #[must_use]
    pub fn at(point: [i64; 2]) -> Self {
        let [x, y] = point;
        Self {
            x: [big(x), BigInt::ZERO],
            y: [big(y), BigInt::ZERO],
            d: BigInt::ZERO,
            c: BigInt::from(1),
        }
    }

    /// The rational point `(x / c, y / c)`; `None` when `c` is zero.
    pub(crate) fn over(x: BigInt, y: BigInt, c: BigInt) -> Option<Self> {
        Self::with_root([x, BigInt::ZERO], [y, BigInt::ZERO], BigInt::ZERO, c)
    }

    /// The point `((x[0] + x[1] sqrt(d)) / c, (y[0] + y[1] sqrt(d)) / c)`; `None` when `c` is zero
    /// or `d` is below zero. A `c` below zero is turned round with the numerators.
    pub(crate) fn with_root(x: [BigInt; 2], y: [BigInt; 2], d: BigInt, c: BigInt) -> Option<Self> {
        if d < BigInt::ZERO {
            return None;
        }
        match c.sign() {
            Sign::NoSign => None,
            Sign::Plus => Some(Self { x, y, d, c }),
            Sign::Minus => {
                let [xa, xb] = x;
                let [ya, yb] = y;
                Some(Self {
                    x: [-xa, -xb],
                    y: [-ya, -yb],
                    d,
                    c: -c,
                })
            }
        }
    }

    /// The sign of `kx x + ky y + k` at this point.
    pub(crate) fn sign_of(&self, kx: &BigInt, ky: &BigInt, k: &BigInt) -> Ordering {
        let [xa, xb] = &self.x;
        let [ya, yb] = &self.y;
        // Times c, which is above zero: (kx xa + ky ya + k c) + (kx xb + ky yb) sqrt(d).
        let a = kx * xa + ky * ya + k * &self.c;
        let b = kx * xb + ky * yb;
        sign(&a, &b, &self.d)
    }

    /// Whether this point is no further than `reach` steps from `p`: `|q - p|^2 <= reach^2`,
    /// exactly. With `q - p = ((xa - px c) + xb sqrt(d), (ya - py c) + yb sqrt(d)) / c`, the
    /// square of the distance times `c^2` is `P + Q sqrt(d)`, `P = (xa - px c)^2 + xb^2 d +
    /// (ya - py c)^2 + yb^2 d` and `Q = 2 ((xa - px c) xb + (ya - py c) yb)`; the point is within
    /// reach when `P - reach^2 c^2 + Q sqrt(d)` is not above zero.
    pub(crate) fn within(&self, p: [i64; 2], reach: i64) -> bool {
        let [xa, xb] = &self.x;
        let [ya, yb] = &self.y;
        let [px, py] = p;
        let u = xa - big(px) * &self.c;
        let v = ya - big(py) * &self.c;
        let rc = big(reach) * &self.c;
        let plain = &u * &u + xb * xb * &self.d + &v * &v + yb * yb * &self.d - &rc * &rc;
        let root = (u * xb + v * yb) * big(2);
        sign(&plain, &root, &self.d) != Ordering::Greater
    }

    /// The nearest grid step to each coordinate, a half rounding up; `None` past 64 bits.
    #[must_use]
    pub fn round(&self) -> Option<[i64; 2]> {
        let [xa, xb] = &self.x;
        let [ya, yb] = &self.y;
        Some([
            nearest(xa, xb, &self.d, &self.c)?,
            nearest(ya, yb, &self.d, &self.c)?,
        ])
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "test code; the rules are for the crate's own code"
    )]

    use super::*;

    fn b(v: i64) -> BigInt {
        big(v)
    }

    #[test]
    fn signs_of_numbers_with_a_root() {
        // 3 - 2 sqrt(2) > 0: 9 > 8.
        assert_eq!(sign(&b(3), &b(-2), &b(2)), Ordering::Greater);
        // 2 - 3 sqrt(2) < 0.
        assert_eq!(sign(&b(2), &b(-3), &b(2)), Ordering::Less);
        // -3 + 2 sqrt(2) < 0; -2 + 3 sqrt(2) > 0.
        assert_eq!(sign(&b(-3), &b(2), &b(2)), Ordering::Less);
        assert_eq!(sign(&b(-2), &b(3), &b(2)), Ordering::Greater);
        // 4 - 2 sqrt(4) = 0.
        assert_eq!(sign(&b(4), &b(-2), &b(4)), Ordering::Equal);
        // Same signs, and a zero term.
        assert_eq!(sign(&b(1), &b(1), &b(2)), Ordering::Greater);
        assert_eq!(sign(&b(-1), &b(-1), &b(2)), Ordering::Less);
        assert_eq!(sign(&b(0), &b(-1), &b(2)), Ordering::Less);
        assert_eq!(sign(&b(0), &b(1), &b(2)), Ordering::Greater);
        assert_eq!(sign(&b(-5), &b(7), &b(0)), Ordering::Less);
        assert_eq!(sign(&b(5), &b(0), &b(3)), Ordering::Greater);
        assert_eq!(sign(&b(0), &b(0), &b(3)), Ordering::Equal);
        // A root of zero leaves the plain term: zero is zero whatever b is.
        assert_eq!(sign(&b(0), &b(5), &b(0)), Ordering::Equal);
        assert_eq!(sign(&b(0), &b(-5), &b(0)), Ordering::Equal);
        // Same signs whose sizes are equal: 2 + sqrt(4) and -2 - sqrt(4).
        assert_eq!(sign(&b(2), &b(1), &b(4)), Ordering::Greater);
        assert_eq!(sign(&b(-2), &b(-1), &b(4)), Ordering::Less);
    }

    #[test]
    fn floors_against_the_square_root_worked_out_by_hand() {
        // sqrt(2) = 1.41421356...
        assert_eq!(floor(&b(0), &b(1), &b(2), &b(1)), Some(b(1)));
        assert_eq!(floor(&b(0), &b(-1), &b(2), &b(1)), Some(b(-2)));
        // (10 + 3 sqrt(2)) / 4 = 3.56...; (10 - 3 sqrt(2)) / 4 = 1.43...
        assert_eq!(floor(&b(10), &b(3), &b(2), &b(4)), Some(b(3)));
        assert_eq!(floor(&b(10), &b(-3), &b(2), &b(4)), Some(b(1)));
        // (-10 + 3 sqrt(2)) / 4 = -1.43...; (-10 - 3 sqrt(2)) / 4 = -3.56...
        assert_eq!(floor(&b(-10), &b(3), &b(2), &b(4)), Some(b(-2)));
        assert_eq!(floor(&b(-10), &b(-3), &b(2), &b(4)), Some(b(-4)));
        // A whole root: (1 + 2 sqrt(9)) / 7 = 1 exactly; (1 - 2 sqrt(9)) / 5 = -1 exactly.
        assert_eq!(floor(&b(1), &b(2), &b(9), &b(7)), Some(b(1)));
        assert_eq!(floor(&b(1), &b(-2), &b(9), &b(5)), Some(b(-1)));
        // (7 + sqrt(2)) / 2 = 4.207..., 3 - sqrt(2) = 1.585..., 2 + sqrt(3) = 3.732...
        assert_eq!(floor(&b(7), &b(1), &b(2), &b(2)), Some(b(4)));
        assert_eq!(floor(&b(3), &b(-1), &b(2), &b(1)), Some(b(1)));
        assert_eq!(floor(&b(2), &b(1), &b(3), &b(1)), Some(b(3)));
        // Rational.
        assert_eq!(floor(&b(-7), &b(0), &b(2), &b(2)), Some(b(-4)));
        assert_eq!(floor(&b(7), &b(5), &b(0), &b(2)), Some(b(3)));
    }

    #[test]
    fn a_floor_or_a_nearest_with_no_divisor_or_a_root_below_zero_is_none() {
        assert_eq!(floor(&b(3), &b(1), &b(2), &b(0)), None);
        assert_eq!(floor(&b(3), &b(0), &b(0), &b(0)), None);
        assert_eq!(floor(&b(3), &b(1), &b(2), &b(-1)), None);
        assert_eq!(floor(&b(3), &b(1), &b(-2), &b(1)), None);
        assert_eq!(floor(&b(3), &b(0), &b(-2), &b(1)), None);
        assert_eq!(nearest(&b(3), &b(0), &b(0), &b(0)), None);
        assert_eq!(nearest(&b(3), &b(1), &b(-2), &b(1)), None);
    }

    #[test]
    fn a_floor_agrees_with_floats_where_floats_are_good() {
        for a in -40..40_i64 {
            for bb in -6..6_i64 {
                for d in [2_i64, 3, 5, 7, 10, 11] {
                    for c in 1..6_i64 {
                        let value = (a as f64 + bb as f64 * (d as f64).sqrt()) / c as f64;
                        let want = value.floor() as i64;
                        // Far from a whole number, a float's floor is right.
                        if (value - value.round()).abs() > 1e-9 {
                            assert_eq!(
                                floor(&b(a), &b(bb), &b(d), &b(c)),
                                Some(b(want)),
                                "{a} {bb} {d} {c}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn nearest_rounds_a_half_up() {
        assert_eq!(nearest(&b(5), &b(0), &b(0), &b(2)), Some(3));
        assert_eq!(nearest(&b(-5), &b(0), &b(0), &b(2)), Some(-2));
        assert_eq!(nearest(&b(7), &b(0), &b(0), &b(4)), Some(2));
        assert_eq!(nearest(&b(-7), &b(0), &b(0), &b(4)), Some(-2));
        // sqrt(2) / 2 = 0.707 -> 1; -sqrt(2) / 2 -> -1; sqrt(2) / 4 = 0.354 -> 0.
        assert_eq!(nearest(&b(0), &b(1), &b(2), &b(2)), Some(1));
        assert_eq!(nearest(&b(0), &b(-1), &b(2), &b(2)), Some(-1));
        assert_eq!(nearest(&b(0), &b(1), &b(2), &b(4)), Some(0));
        // Past 64 bits.
        assert_eq!(nearest(&(b(i64::MAX) * 4), &b(0), &b(0), &b(1)), None);
    }

    #[test]
    fn a_point_with_a_root_rounds_each_coordinate() {
        let point = Exact::with_root([b(10), b(3)], [b(10), b(-3)], b(2), b(4)).unwrap();
        // 3.56 and 1.43.
        assert_eq!(point.round(), Some([4, 1]));
        // A denominator below zero turns round with its numerators.
        let turned = Exact::with_root([b(-10), b(-3)], [b(-10), b(3)], b(2), b(-4)).unwrap();
        assert_eq!(turned, point);
        assert_eq!(
            Exact::with_root([b(1), b(0)], [b(1), b(0)], b(-1), b(1)),
            None
        );
        assert_eq!(Exact::over(b(1), b(1), b(0)), None);
        assert_eq!(
            Exact::over(b(-3), b(5), b(-2)).unwrap().round(),
            Some([2, -2])
        );
        assert_eq!(Exact::at([7, -9]).round(), Some([7, -9]));
    }

    #[test]
    fn a_point_is_within_a_reach_of_another_exactly() {
        // (3, 4) is 5 from the origin: within 5, not within 4.
        assert!(Exact::at([3, 4]).within([0, 0], 5));
        assert!(!Exact::at([3, 4]).within([0, 0], 4));
        assert!(Exact::over(b(7), b(9), b(1)).unwrap().within([4, 5], 5));
        assert!(!Exact::over(b(7), b(9), b(1)).unwrap().within([4, 5], 4));
        // (sqrt(2), sqrt(2)) is 2 from the origin, 2.0000001 squared is past it.
        let root = Exact::with_root([b(0), b(1)], [b(0), b(1)], b(2), b(1)).unwrap();
        assert!(root.within([0, 0], 2));
        assert!(!root.within([0, 0], 1));
        // From (1, 0): sqrt((sqrt 2 - 1)^2 + 2) = sqrt(5 - 2 sqrt 2) = 1.47..., within 2, not 1.
        assert!(root.within([1, 0], 2));
        assert!(!root.within([1, 0], 1));
        // From (3, 3): (3 - sqrt 2) sqrt 2 = 2.24...; and from (-1, -1) it is 3.41...
        assert!(root.within([3, 3], 3));
        assert!(!root.within([3, 3], 2));
        assert!(root.within([-1, -1], 4));
        assert!(!root.within([-1, -1], 3));
        // A point over a divisor: (5/2, 0) is 2.5 from the origin.
        let half = Exact::over(b(5), b(0), b(2)).unwrap();
        assert!(half.within([0, 0], 3));
        assert!(!half.within([0, 0], 2));
        assert!(half.within([5, 0], 3));
        assert!(!half.within([0, 1], 2));
    }

    #[test]
    fn the_sign_of_a_line_through_a_point_with_a_root() {
        // The point (sqrt(2), sqrt(2)) / 1 against x + y - 2.8 (times 10: 10x + 10y - 28).
        let point = Exact::with_root([b(0), b(1)], [b(0), b(1)], b(2), b(1)).unwrap();
        assert_eq!(point.sign_of(&b(10), &b(10), &b(-28)), Ordering::Greater);
        assert_eq!(point.sign_of(&b(10), &b(10), &b(-29)), Ordering::Less);
        assert_eq!(point.sign_of(&b(1), &b(-1), &b(0)), Ordering::Equal);
    }
}
