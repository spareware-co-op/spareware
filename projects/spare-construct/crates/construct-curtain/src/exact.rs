//! The exact arithmetic a face's grid needs (CON-A4-F6-P2, piece A124): whole numbers of any size
//! (num-bigint), fractions of them (num-rational), and the nearest whole number to a square root
//! of a fraction, found from integer square roots with no float.
//!
//! The one rounding here is to the nearest whole number, a half away from zero, as a point at an
//! angle is put on the kernel's grid (note CON-A4-F3-P1-any-angle, decision 2). Each value a face
//! puts on the grid is `± sqrt(num / den)` for whole `num` and `den`, worked by [`root`]:
//! `floor(sqrt(x) + 1/2) = floor((floor(sqrt(floor(4 x))) + 1) / 2)` for `x = num / den` at or
//! above zero, since `floor(sqrt(floor(y))) = floor(sqrt(y))` and `floor((floor(y) + 1) / 2) =
//! floor((y + 1) / 2)` for every real `y` at or above zero.
//!
//! Every function here is private to the crate; [`crate::face`] is its one user.

use num_bigint::{BigInt, Sign};
use num_rational::BigRational;
use num_traits::{Signed, Zero};

/// A whole number of any size.
pub(crate) fn big(v: i64) -> BigInt {
    BigInt::from(v)
}

/// `n` if an `i64` holds it.
pub(crate) fn small(n: &BigInt) -> Option<i64> {
    i64::try_from(n).ok()
}

/// The nearest whole number to `sqrt(num / den)` taken with the sign of `sign`, a half away from
/// zero: `None` for `num` below zero, `den` not above zero, or an answer past an `i64`.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "arbitrary-precision whole numbers, which never overflow; den is checked above zero"
)]
pub(crate) fn root(sign: Sign, num: &BigInt, den: &BigInt) -> Option<i64> {
    if num.is_negative() || !den.is_positive() {
        return None;
    }
    let four: BigInt = num * 4_u32;
    let floor_twice = (four / den).sqrt();
    let size: BigInt = (floor_twice + 1_u32) / 2_u32;
    let signed = if sign == Sign::Minus { -size } else { size };
    small(&signed)
}

/// The nearest whole number to `n / sqrt(d)`, a half away from zero; `d` above zero.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "arbitrary-precision whole numbers, which never overflow"
)]
pub(crate) fn over_root(n: &BigInt, d: &BigInt) -> Option<i64> {
    root(n.sign(), &(n * n), d)
}

/// The nearest whole number to `n * sqrt(s) / r`, a half away from zero; `s` at or above zero and
/// `r` above zero.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "arbitrary-precision whole numbers, which never overflow"
)]
pub(crate) fn times_root(n: &BigInt, s: &BigInt, r: &BigInt) -> Option<i64> {
    root(n.sign(), &(n * n * s), &(r * r))
}

/// A fraction's nearest whole number, a half away from zero.
pub(crate) fn nearest(q: &BigRational) -> Option<i64> {
    small(&q.round().to_integer())
}

/// A whole number as a fraction.
pub(crate) fn frac(v: i64) -> BigRational {
    BigRational::from_integer(big(v))
}

/// Whether a fraction is zero.
pub(crate) fn is_zero(q: &BigRational) -> bool {
    q.is_zero()
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]
mod tests {
    use super::*;

    /// Square roots of fractions, to the nearest whole number, a half away from zero, either
    /// sign, checked against values worked by hand.
    #[test]
    fn a_root_is_the_nearest_whole_number() {
        // sqrt(17) = 4.123..., sqrt(20.25) = 4.5 exactly (a half: away from zero), sqrt(0) = 0.
        assert_eq!(root(Sign::Plus, &big(17), &big(1)), Some(4));
        assert_eq!(root(Sign::Plus, &big(81), &big(4)), Some(5));
        assert_eq!(root(Sign::Minus, &big(81), &big(4)), Some(-5));
        assert_eq!(root(Sign::NoSign, &big(0), &big(9)), Some(0));
        assert_eq!(root(Sign::Plus, &big(-1), &big(1)), None);
        assert_eq!(root(Sign::Plus, &big(1), &big(0)), None);
        // 5 / sqrt(2) = 3.5355... and -5 / sqrt(2).
        assert_eq!(over_root(&big(5), &big(2)), Some(4));
        assert_eq!(over_root(&big(-5), &big(2)), Some(-4));
        // 4 sqrt(25) / 5 = 4 exactly: a 3 in 4 slope's run back from its length.
        assert_eq!(times_root(&big(4), &big(25), &big(5)), Some(4));
        // 960,000 sqrt(17) / 4 = 989,545.35...
        assert_eq!(times_root(&big(960_000), &big(17), &big(4)), Some(989_545));
        assert_eq!(
            times_root(&big(-960_000), &big(17), &big(4)),
            Some(-989_545)
        );
    }

    /// A fraction rounds to its nearest whole number, a half away from zero.
    #[test]
    fn a_fraction_rounds_a_half_away_from_zero() {
        let q = |n: i64, d: i64| BigRational::new(big(n), big(d));
        assert_eq!(nearest(&q(5, 2)), Some(3));
        assert_eq!(nearest(&q(-5, 2)), Some(-3));
        assert_eq!(nearest(&q(7, 3)), Some(2));
        assert_eq!(nearest(&q(-7, 3)), Some(-2));
        assert!(is_zero(&(frac(3) - frac(3))));
    }
}
