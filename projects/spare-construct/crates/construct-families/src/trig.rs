//! The half-tangent of an angle, in whole numbers: the nearest whole number to `tan(θ/2)` times
//! 2^[`PRECISION`], for a turn `θ` by any angle. construct-modify's exact `Turn` makes the turn it
//! holds from it: the turn whose cosine and sine are `(1 - t^2) / (1 + t^2)` and `2t / (1 + t^2)`
//! for that half-tangent `t`, fractions whose squares add to exactly one, so what is held is a true
//! rotation, and it differs from the angle asked by less than 2^-159 of a radian (the decision note
//! `notes/CON-A3-F4-P1-modify-tools.md`, decision 2). A family turned by any angle takes the way
//! its [`Seat`](crate::Seat) runs along from the same rotation ([`way_of`], piece A146): it is here,
//! under construct-modify and construct-regen both, so the two turn by one rule.
//!
//! How, all on whole numbers of any size (num-bigint), in fixed point with [`WORK`] bits after the
//! point, every division rounding down:
//! - pi by Machin's formula, `pi = 16 atan(1/5) - 4 atan(1/239)` (J. Machin, 1706), each arctangent
//!   by its series `atan(1/k) = sum of (-1)^n / ((2n + 1) k^(2n + 1))`. Each term is one floor
//!   division of the last power (a floor of a floor by a whole number is the floor of the whole
//!   division) and one more by `2n + 1`, so each is under 2 of the last bits low, and the series
//!   stops when a power is zero, its tail then under one: 41 and 12 terms, so pi is within
//!   16 x 83 + 4 x 25 = 1,428 of the last bits.
//! - the half angle `x`, `|x| <= pi/8`, as pi times a fraction of at most 1/8: within 2^9 of them.
//! - its sine and cosine by their Taylor series, each term from the last, under 3 of the last bits
//!   each over fewer than 20 terms; with `x`'s own error, each within 2^10.
//! - the tangent, sine over cosine (the cosine is above 0.92 here): within 2^11 of the last bits.
//!
//! So the working's tangent is within 2^11 of [`WORK`]'s last bits, under 2^-21 of the last bit of
//! [`PRECISION`], and the half-tangent given is within half a last bit and that: under 2^-160. The
//! turn held, `2 atan(t)`, is within twice that of the angle asked, under 2^-159 of a radian.
//!
//! Why this is written here and not taken from a library: the project's rule is a bound proved in
//! whole numbers (no floating point in anything stored or compared), and no permissively licensed
//! library gives a tangent as an exact fraction with such a bound. num-bigint (MIT OR Apache-2.0)
//! does the arithmetic; the series are the textbook ones.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "whole numbers of any size cannot overflow, and every divisor here is above zero"
)]

use construct_params::Angle;
use num_bigint::BigInt;
use num_traits::{One, Zero};
use std::cmp::Ordering;
use std::sync::OnceLock;

/// A whole turn in construct-params' angle units ([`Angle`]).
const FULL: i64 = 360 * Angle::UNITS_PER_DEGREE;

/// Bits after the point of a half-tangent: `tan(θ/2)` is held as `n / 2^PRECISION`.
pub const PRECISION: u32 = 160;

/// Bits the working carries past [`PRECISION`], so that its own error (under 2^11 of its last
/// bits, the module header) stays under 2^-21 of the last bit given.
const GUARD: u32 = 32;

/// Bits after the point of the working.
pub const WORK: u32 = PRECISION + GUARD;

/// One, in the working's fixed point.
fn one() -> BigInt {
    BigInt::one() << WORK
}

/// `atan(1/k)` in the working's fixed point, by its series.
fn arctan_inverse(k: u32) -> BigInt {
    let k = BigInt::from(k);
    let kk = &k * &k;
    let mut power = one() / &k;
    let mut odd = BigInt::one();
    let mut sum = BigInt::zero();
    let mut add = true;
    while !power.is_zero() {
        let term = &power / &odd;
        if add {
            sum += term;
        } else {
            sum -= term;
        }
        add = !add;
        power /= &kk;
        odd += 2;
    }
    sum
}

/// Pi in the working's fixed point, by Machin's formula; worked out once.
fn pi() -> &'static BigInt {
    static PI: OnceLock<BigInt> = OnceLock::new();
    PI.get_or_init(|| arctan_inverse(5) * 16 - arctan_inverse(239) * 4)
}

/// The sine and cosine of `x` given in the working's fixed point, `0 <= x <= pi/8`, by their
/// series.
fn sin_cos(x: &BigInt) -> (BigInt, BigInt) {
    let x2 = (x * x) >> WORK;
    let series = |first: BigInt, mut k: BigInt| {
        let mut sum = first.clone();
        let mut term = first;
        let mut add = false;
        loop {
            // The next term is the last times x^2 over the next two whole numbers.
            let divisor = &k * (&k + 1);
            term = ((&term * &x2) >> WORK) / divisor;
            if term.is_zero() {
                return sum;
            }
            if add {
                sum += &term;
            } else {
                sum -= &term;
            }
            add = !add;
            k += 2;
        }
    };
    // sin x = x - x^3/3! + x^5/5! ...; cos x = 1 - x^2/2! + x^4/4! ...
    (
        series(x.clone(), BigInt::from(2)),
        series(one(), BigInt::one()),
    )
}

/// `value / 2^bits` to the nearest whole number, a half rounding up, for a `value` not below zero.
fn nearest_shift(value: &BigInt, bits: u32) -> BigInt {
    (value + (BigInt::one() << (bits - 1))) >> bits
}

/// The nearest whole number to `tan(x) 2^PRECISION` for the half angle `x = pi r / (den FULL)`,
/// `r` angle units over `den`, `0 <= r / den <=` an eighth of a turn's units, so `0 <= x <= pi/8`.
#[must_use]
pub fn half_tangent(r: u128, den: u128) -> BigInt {
    let parts = BigInt::from(den) * BigInt::from(FULL);
    let x = (pi() * BigInt::from(r)) / parts;
    let (sin, cos) = sin_cos(&x);
    let tangent = (sin << WORK) / cos;
    nearest_shift(&tangent, GUARD)
}

/// The nearest whole number to `|cross| / (root + dot) 2^PRECISION`, `root` the square root of
/// `product`, for `dot >= 0` and `product >= 1`: the half-tangent of the turn between two
/// directions whose dot and cross products are `dot` and `cross` and whose lengths multiply to
/// `root`. The root is the floor of its value in the working's fixed point (`BigInt::sqrt`), so the
/// denominator is within one of its last bits, under 2^-192 of itself, and the half-tangent, at most
/// one, within 2 of the working's last bits.
#[must_use]
pub fn half_tangent_between(cross: &BigInt, dot: &BigInt, product: &BigInt) -> BigInt {
    let root = (product << (2 * WORK)).sqrt();
    let denominator = root + (dot << WORK);
    let magnitude = num_traits::Signed::abs(cross);
    let tangent = (magnitude << (2 * WORK)) / denominator;
    nearest_shift(&tangent, GUARD)
}

/// Bits of a family's way ([`way_of`]): its length is about 2^52, under 2^53, so each of its two
/// numbers is a whole number a page's JSON reader holds exactly.
pub const WAY_BITS: u32 = 52;

/// The way a family turned by `units` construct-params angle units anticlockwise runs along (its
/// [`Seat`](crate::Seat)'s way): for a whole number of quarter turns the unit vector its `x` axis
/// is turned to, `[1, 0]`, `[0, 1]`, `[-1, 0]` or `[0, -1]`, exactly; for any other turn the nearest
/// whole numbers to 2^[`WAY_BITS`] times the cosine and the sine of the true rotation held for it
/// (the nearest quarter turn and the half-tangent of the rest, [`half_tangent`], within 2^-159 of a
/// radian of the angle), so the way points within 2^-52 of a radian of the angle, and a point a
/// seat turns along it lands within half a step and 2^-11 of a step of the exact turn's place
/// anywhere on the kernel's grid (2^41 steps from the origin at most).
#[must_use]
pub fn way_of(units: i64) -> [i64; 2] {
    let (quarters, rest) = nearest_quarter(units);
    let mut way = match rest.cmp(&0) {
        Ordering::Equal => [1, 0],
        Ordering::Less => way_by(&-half_tangent(rest.unsigned_abs(), 1)),
        Ordering::Greater => way_by(&half_tangent(rest.unsigned_abs(), 1)),
    };
    for _ in 0..quarters.rem_euclid(4) {
        way = [-way[1], way[0]];
    }
    way
}

/// The nearest quarter turn to a turn of `units` angle units anticlockwise, a half rounding down:
/// how many quarter turns (0 to 4), and what is left in angle units, more than minus an eighth of a
/// turn and at most an eighth, so its half angle is in [`half_tangent`]'s range.
fn nearest_quarter(units: i64) -> (i128, i128) {
    let full = i128::from(FULL);
    let quarter = full / 4;
    let turned = i128::from(units).rem_euclid(full);
    let (quarters, rest) = (turned / quarter, turned % quarter);
    if rest > quarter / 2 {
        (quarters + 1, rest - quarter)
    } else {
        (quarters, rest)
    }
}

/// 2^[`WAY_BITS`] times the cosine and the sine of the turn whose half-tangent is `n` /
/// 2^[`PRECISION`], each the nearest whole number.
fn way_by(n: &BigInt) -> [i64; 2] {
    let scale = BigInt::one() << PRECISION;
    let square = &scale * &scale;
    let nn = n * n;
    let whole = &square + &nn;
    let cosine = nearest_ratio(&((&square - &nn) << WAY_BITS), &whole);
    let sine = nearest_ratio(&((n * &scale) << (WAY_BITS + 1)), &whole);
    // Each is at most 2^52 in size, so it is held.
    [
        i64::try_from(&cosine).unwrap_or(0),
        i64::try_from(&sine).unwrap_or(0),
    ]
}

/// The nearest whole number to `numerator / denominator`, a half away from zero, for a
/// `denominator` above zero.
fn nearest_ratio(numerator: &BigInt, denominator: &BigInt) -> BigInt {
    let size =
        ((num_traits::Signed::abs(numerator) << 1_u32) + denominator) / (denominator << 1_u32);
    if num_traits::Signed::is_negative(numerator) {
        -size
    } else {
        size
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::*;

    /// Degrees in angle units.
    fn degrees(d: i64) -> i64 {
        d * Angle::UNITS_PER_DEGREE
    }

    /// `m` is the nearest whole number to `root(square) / 2`: `(2m - 1)^2 <= square <= (2m + 1)^2`.
    fn nearest_half_root(m: i64, square: i128) -> bool {
        let m = i128::from(m);
        (2 * m - 1).pow(2) <= square && square <= (2 * m + 1).pow(2)
    }

    /// A whole number of quarter turns is the axis it takes `x` to, exactly, however many whole
    /// turns are in it and whichever way round.
    #[test]
    fn a_quarter_turn_is_an_axis_exactly() {
        for (d, way) in [
            (0, [1, 0]),
            (90, [0, 1]),
            (180, [-1, 0]),
            (270, [0, -1]),
            (-90, [0, -1]),
            (450, [0, 1]),
            (-720, [1, 0]),
        ] {
            assert_eq!(way_of(degrees(d)), way, "{d} degrees");
        }
    }

    /// A turn is taken to its nearest quarter turn, a half rounding down, so what is left is more
    /// than minus an eighth of a turn and at most an eighth, whichever way round and however many
    /// whole turns are in it.
    #[test]
    fn a_turn_is_taken_to_its_nearest_quarter() {
        for (d, quarters, rest) in [
            (0, 0, 0),
            (30, 0, 30),
            (45, 0, 45),
            (60, 1, -30),
            (135, 1, 45),
            (315, 3, 45),
            (330, 4, -30),
            (-30, 4, -30),
            (-45, 3, 45),
            (400, 0, 40),
        ] {
            assert_eq!(
                nearest_quarter(degrees(d)),
                (quarters, i128::from(degrees(rest))),
                "{d} degrees"
            );
        }
    }

    /// The nearest whole number to a ratio, a half away from zero either way round.
    #[test]
    fn a_ratio_is_rounded_a_half_away_from_zero() {
        for (numerator, rounded) in [(0, 0), (5, 3), (-5, -3), (4, 2), (-4, -2), (-3, -2), (3, 2)] {
            let got = nearest_ratio(&BigInt::from(numerator), &BigInt::from(2));
            assert_eq!(got, BigInt::from(rounded), "{numerator} / 2");
        }
    }

    /// A shift to the nearest whole number rounds a half up and anything under a half down.
    #[test]
    fn a_shift_is_to_the_nearest_whole_number() {
        for (value, bits, nearest) in [
            (5, 1, 3),
            (6, 2, 2),
            (5, 2, 1),
            (7, 3, 1),
            (3, 3, 0),
            (12, 2, 3),
        ] {
            let got = nearest_shift(&BigInt::from(value), bits);
            assert_eq!(got, BigInt::from(nearest), "{value} / 2^{bits}");
        }
    }

    /// The half-tangent between two directions, where it is a whole fraction: a quarter turn,
    /// `(1, 0)` to `(0, 1)`, is `tan 45 = 1`; `(1, 0)` to `(3, 4)` is `4 / (5 + 3) = 1/2`, and the
    /// opposite turn the same (the cross product's size is taken); no turn is zero.
    #[test]
    fn a_half_tangent_between_two_directions_is_exact_where_it_is_whole() {
        let at = |cross: i64, dot: i64, product: i64| {
            half_tangent_between(
                &BigInt::from(cross),
                &BigInt::from(dot),
                &BigInt::from(product),
            )
        };
        assert_eq!(at(1, 0, 1), BigInt::one() << PRECISION);
        assert_eq!(at(4, 3, 25), BigInt::one() << (PRECISION - 1));
        assert_eq!(at(-4, 3, 25), BigInt::one() << (PRECISION - 1));
        assert_eq!(at(0, 2, 4), BigInt::zero());
        // An eighth of a turn, (1, 0) to (1, 1): the same half-tangent as the angle's own, to
        // within one of the last bits (each is the nearest to a value within 2^-21 of the truth).
        let eighth = half_tangent(u128::try_from(degrees(45)).unwrap(), 1);
        assert!(num_traits::Signed::abs(&(at(1, 1, 2) - eighth)) <= BigInt::one());
    }

    /// Any other turn is 2^52 times its cosine and its sine, each the nearest whole number: at 30
    /// degrees `(2^51 root 3, 2^51)`, at 45 `(2^51 root 2, 2^51 root 2)`, checked on whole numbers by
    /// squaring; a quarter turn more turns the way a quarter, and the opposite turn mirrors it.
    #[test]
    fn any_other_turn_is_its_cosine_and_sine_to_the_nearest_whole_number() {
        let half = 1_i64 << 51;
        let [x, y] = way_of(degrees(30));
        assert_eq!(y, half);
        assert!(nearest_half_root(x, 3 << 104), "{x}");
        assert_eq!(way_of(degrees(120)), [-half, x]);
        assert_eq!(way_of(degrees(-30)), [x, -half]);
        assert_eq!(way_of(degrees(330)), [x, -half]);
        let [x, y] = way_of(degrees(45));
        assert_eq!(x, y);
        assert!(nearest_half_root(x, 1 << 105), "{x}");
        let [x, y] = way_of(degrees(60));
        assert_eq!(x, half);
        assert!(nearest_half_root(y, 3 << 104), "{y}");
        // One angle unit off a quarter turn is still a way of length 2^52.
        let [x, y] = way_of(degrees(90) + 1);
        assert_eq!(x.signum(), -1);
        assert_eq!(y, 1 << 52);
        let length = i128::from(x).pow(2) + i128::from(y).pow(2);
        assert!((length - (1 << 104)).abs() < 1 << 54, "{length}");
    }
}
