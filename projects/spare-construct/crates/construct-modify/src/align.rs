//! Align and offset (CON-A3-F4-P1, plan job 25.6): the move that takes a line of an element onto
//! a reference line parallel to it, and the move square to a line by a distance, each worked out
//! as whole numbers and rounded once to the nearest grid step, a half away from zero. Each is a
//! plain translation ([`Motion::by`](crate::Motion::by)), so what it moves, and what follows what
//! it moves, is [`plan`](crate::plan)'s, as for a move.
//!
//! - [`aligned`]: the line to move must be parallel to the reference within the model's tolerance
//!   over its length (its two ends lie at distances from the reference line that differ by at most
//!   [`TOLERANCE`]): a wall's face read from a drawing is rounded to the grid at each end, so two
//!   faces drawn parallel at an angle are seldom parallel to the step. Its middle is taken square
//!   onto the reference line.
//! - [`offset`]: square to a line by a distance, to the side a point is on. Off the axes the move's
//!   length is a square root; each of its two numbers is the nearest whole step to its exact value,
//!   found by an integer square root and one comparison, so it is within half a step on each axis.
//!
//! Why written here: the project's rule is no floating point in what is stored, and the rounding
//! is the grid's own; num-bigint (MIT OR Apache-2.0) holds the numbers.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "whole numbers of any size cannot overflow, and every divisor here is above zero"
)]

use crate::ModifyError;
use crate::exact::Steps;
use num_bigint::BigInt;
use num_traits::{Signed, Zero};

/// The model's tolerance, 0.01 mm, in grid steps (6400 to the millimetre).
pub const TOLERANCE: i64 = 64;

/// A line as two points.
pub type Line = [Steps; 2];

/// `[x, y]` as numbers of any size.
pub(crate) fn big([x, y]: Steps) -> [BigInt; 2] {
    [BigInt::from(x), BigInt::from(y)]
}

/// `b - a`.
pub(crate) fn minus(a: &[BigInt; 2], b: &[BigInt; 2]) -> [BigInt; 2] {
    let [ax, ay] = a;
    let [bx, by] = b;
    [bx - ax, by - ay]
}

/// The cross product `u x v`.
pub(crate) fn cross(u: &[BigInt; 2], v: &[BigInt; 2]) -> BigInt {
    let [ux, uy] = u;
    let [vx, vy] = v;
    ux * vy - uy * vx
}

/// `|u|^2`.
pub(crate) fn square(u: &[BigInt; 2]) -> BigInt {
    let [ux, uy] = u;
    ux * ux + uy * uy
}

/// A line's direction, refused when its two points are one.
fn direction([start, end]: Line) -> Result<[BigInt; 2], ModifyError> {
    let d = minus(&big(start), &big(end));
    if square(&d).is_zero() {
        return Err(ModifyError::NoDirection);
    }
    Ok(d)
}

/// The nearest whole number to `numerator / denominator`, a half away from zero; `denominator`
/// above zero.
pub(crate) fn nearest(numerator: &BigInt, denominator: &BigInt) -> BigInt {
    let size = ((numerator.abs() << 1_u32) + denominator) / (denominator << 1_u32);
    if numerator.is_negative() { -size } else { size }
}

/// The nearest whole number to `numerator / root(length)`, a half away from zero; `length` above
/// zero. `m` is the floor of the exact value's size (the integer square root of the floor of its
/// square), and the size rounds up to `m + 1` when the square is at least `(m + 1/2)^2`.
pub(crate) fn nearest_over_root(numerator: &BigInt, length: &BigInt) -> BigInt {
    let top = numerator * numerator;
    let m = (&top / length).sqrt();
    let half_up = (&m * &m + &m) * 4 + 1;
    let size = if top * 4 >= half_up * length {
        m + 1
    } else {
        m
    };
    if numerator.is_negative() { -size } else { size }
}

/// Two numbers as a step, refused past what a coordinate holds.
pub(crate) fn steps([x, y]: [BigInt; 2]) -> Result<Steps, ModifyError> {
    let one = |v: BigInt| i64::try_from(v).map_err(|_| ModifyError::TooLarge);
    Ok([one(x)?, one(y)?])
}

/// The move that takes `line` square onto the line through `reference`: refused when either is
/// one point, when they are not parallel within [`TOLERANCE`] over `line`'s length, and when
/// `line` is on the reference already.
///
/// # Errors
///
/// [`ModifyError::NoDirection`], [`ModifyError::NotParallel`], [`ModifyError::AlreadyThere`],
/// [`ModifyError::TooLarge`].
pub fn aligned(reference: Line, line: Line) -> Result<Steps, ModifyError> {
    let d = direction(reference)?;
    let e = direction(line)?;
    // The two ends' distances from the reference differ by |d x e| / |d|: at most the tolerance.
    let skew = cross(&d, &e);
    if &skew * &skew > square(&d) * BigInt::from(TOLERANCE).pow(2) {
        return Err(ModifyError::NotParallel);
    }
    // Twice the line's middle, less twice the reference's start.
    let [start, end] = line;
    let [sx, sy] = big(start);
    let [ex, ey] = big(end);
    let [reference_start, _] = reference;
    let [rx, ry] = big(reference_start);
    let w = [sx + ex - &rx * 2, sy + ey - &ry * 2];
    let c = cross(&d, &w);
    // The middle's part square to the reference is c / (2 |d|^2) times (-dy, dx); the move is its
    // opposite.
    let two_length = square(&d) * 2;
    let [dx, dy] = d;
    let by = steps([
        nearest(&(&c * dy), &two_length),
        nearest(&(-c * dx), &two_length),
    ])?;
    if by == [0, 0] {
        return Err(ModifyError::AlreadyThere);
    }
    Ok(by)
}

/// The move square to `line` by `distance` steps, to the side of it that `toward` is on: refused
/// when the line is one point, the distance is not above zero, or `toward` is on the line.
///
/// # Errors
///
/// [`ModifyError::NoDirection`], [`ModifyError::NoDistance`], [`ModifyError::OnTheLine`],
/// [`ModifyError::TooLarge`].
pub fn offset(line: Line, distance: i64, toward: Steps) -> Result<Steps, ModifyError> {
    let d = direction(line)?;
    if distance <= 0 {
        return Err(ModifyError::NoDistance);
    }
    let [start, _] = line;
    let side = cross(&d, &minus(&big(start), &big(toward)));
    if side.is_zero() {
        return Err(ModifyError::OnTheLine);
    }
    // To the left of the line's direction, (-dy, dx), when `toward` is on its left; else the right.
    let signed = if side.is_positive() {
        BigInt::from(distance)
    } else {
        -BigInt::from(distance)
    };
    let length = square(&d);
    let [dx, dy] = d;
    steps([
        nearest_over_root(&(-&signed * dy), &length),
        nearest_over_root(&(signed * dx), &length),
    ])
}

/// Where the end `wall[which]` of a wall from `wall[0]` to `wall[1]` goes when its end face is
/// aligned onto `reference` (piece A212): along the wall's own line to where that line meets the
/// reference, the nearest whole step on each axis, so only that end moves and the wall grows or
/// shrinks. The end face, square to the wall at that end, must be parallel to the reference within
/// [`TOLERANCE`] over a face as long as the wall, as [`aligned`] asks, and is refused as it
/// refuses (already on the reference, not parallel).
///
/// # Errors
///
/// [`ModifyError::NoDirection`], [`ModifyError::NotParallel`], [`ModifyError::AlreadyThere`],
/// [`ModifyError::TooLarge`].
pub fn end_onto(reference: Line, wall: Line, which: usize) -> Result<Steps, ModifyError> {
    let axis = direction(wall)?;
    let at = *wall.get(which).ok_or(ModifyError::NoDirection)?;
    // The end face: square to the wall, through the end, as long as the wall.
    let [ax, ay] = &axis;
    let face_end = [BigInt::from(at[0]) - ay, BigInt::from(at[1]) + ax];
    let face = [at, steps(face_end)?];
    aligned(reference, face)?;
    // The wall's line meets the reference's at `at + t axis`, t = (d x (r - at)) / (d x axis).
    let d = direction(reference)?;
    let [reference_start, _] = reference;
    let tn = cross(&d, &minus(&big(at), &big(reference_start)));
    let td = cross(&d, &axis);
    // `nearest` wants its denominator above zero.
    let (tn, td) = if td.is_negative() {
        (-tn, -td)
    } else {
        (tn, td)
    };
    let [px, py] = big(at);
    let [ax, ay] = axis;
    steps([
        nearest(&(px * &td + ax * &tn), &td),
        nearest(&(py * &td + ay * &tn), &td),
    ])
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "tests"
)]
mod tests {
    use super::*;

    /// The nearest whole number to a ratio, a half away from zero either way round.
    #[test]
    fn a_ratio_is_rounded_to_the_nearest() {
        for (n, d, want) in [
            (5, 2, 3),
            (-5, 2, -3),
            (4, 3, 1),
            (5, 3, 2),
            (-4, 3, -1),
            (0, 7, 0),
        ] {
            assert_eq!(
                nearest(&BigInt::from(n), &BigInt::from(d)),
                BigInt::from(want),
                "{n}/{d}"
            );
        }
    }

    /// The nearest whole number to `n / root(l)`, a half away from zero: exact roots, and values
    /// just under and just over a half.
    #[test]
    fn a_ratio_over_a_root_is_rounded_to_the_nearest() {
        for (n, l, want) in [
            (6, 4, 3),   // 3
            (-6, 4, -3), // -3
            (5, 4, 3),   // 2.5, a half: away from zero
            (-5, 4, -3), // -2.5
            (7, 2, 5),   // 4.95
            (10, 2, 7),  // 7.07
            (3, 2, 2),   // 2.12
            (1, 5, 0),   // 0.447
            (1, 3, 1),   // 0.577
            (0, 9, 0),
        ] {
            assert_eq!(
                nearest_over_root(&BigInt::from(n), &BigInt::from(l)),
                BigInt::from(want),
                "{n}/root {l}"
            );
        }
    }
}
