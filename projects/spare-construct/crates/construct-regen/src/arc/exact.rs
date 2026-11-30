//! A curved wall's angles and points in whole numbers: every angle is radians in construct-
//! dimensions' fixed point ([`WORK`] bits after the point, num-bigint), every point the nearest
//! grid step to the true one, worked out by construct-dimensions' `trig` (Euler's arctangent,
//! Machin's pi, Taylor's sine and cosine, with the bound proved there: a coordinate within half a
//! step and 2^-70 of a step of the true one before it is rounded once). Nothing here reads a
//! float, a clock or anything that differs between machines.
//!
//! An arc's end angles are the directions of its record's end points from its centre, so they are
//! exact rationals of whole steps (`direction`, the angle of a vector of whole steps); every other
//! angle is one of those, plus or less a distance along the arc over its radius.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "whole numbers of any size cannot overflow, and every divisor here is above zero"
)]

use construct_dimensions::trig::{self, FULL_TURN, WORK};
use num_bigint::BigInt;
use num_integer::Integer as _;
use std::sync::OnceLock;

/// A full turn, `2 pi`, in the working's fixed point.
pub(crate) fn turn() -> &'static BigInt {
    static TURN: OnceLock<BigInt> = OnceLock::new();
    TURN.get_or_init(|| trig::radians_of(FULL_TURN).unwrap_or_default())
}

/// A quarter turn, `pi / 2`.
pub(crate) fn quarter() -> BigInt {
    turn() >> 2u32
}

/// `theta` taken into `[0, 2 pi)`.
pub(crate) fn normal(theta: &BigInt) -> BigInt {
    let turn = turn();
    ((theta % turn) + turn) % turn
}

/// The direction of a vector of whole steps, in `[0, 2 pi)`; `None` for the zero vector.
pub(crate) fn direction(v: [i64; 2]) -> Option<BigInt> {
    trig::direction_of(v)
}

/// The sweep from `from` to `to`, anticlockwise when `left`, else clockwise, in `[0, 2 pi)`.
pub(crate) fn sweep(from: &BigInt, to: &BigInt, left: bool) -> BigInt {
    if left {
        normal(&(to - from))
    } else {
        normal(&(from - to))
    }
}

/// The angle `by` on from `from`, anticlockwise when `left`, else clockwise, in `[0, 2 pi)`.
pub(crate) fn on(from: &BigInt, by: &BigInt, left: bool) -> BigInt {
    if left {
        normal(&(from + by))
    } else {
        normal(&(from - by))
    }
}

/// The angle a distance of `steps` along a circle of `radius` steps turns through, rounded down
/// (towards minus infinity) for every sign of `steps`: a distance before the start of an arc is a
/// negative angle, and a plain division would round it towards zero, up by one unit of the
/// working's fixed point against the same distance the other way round. `num-integer`'s
/// `div_floor` (MIT OR Apache-2.0) is the floor; a `radius` below one is read as one.
pub(crate) fn of_distance(steps: i64, radius: i64) -> BigInt {
    (BigInt::from(steps) << WORK).div_floor(&BigInt::from(radius.max(1)))
}

/// The distance along a circle of `radius` steps that turns through `theta` (`0 <= theta`), the
/// nearest step, a half up; `None` past 64 bits.
pub(crate) fn distance_of(theta: &BigInt, radius: i64) -> Option<i64> {
    let whole = theta * BigInt::from(radius) + (BigInt::from(1) << (WORK - 1));
    i64::try_from(&(whole >> WORK)).ok()
}

/// Half of `theta`, rounded down.
pub(crate) fn halved(theta: &BigInt) -> BigInt {
    theta >> 1u32
}

/// `theta` times `k / n`, rounded down; `n` above zero.
pub(crate) fn part(theta: &BigInt, k: u64, n: u64) -> BigInt {
    theta * BigInt::from(k) / BigInt::from(n.max(1))
}

/// The point at `theta` on the circle about `centre` of `radius` steps, each coordinate the
/// nearest step; `None` past 64 bits.
pub(crate) fn point(centre: [i64; 2], radius: i64, theta: &BigInt) -> Option<[i64; 2]> {
    trig::point_at_radians(centre, radius, &normal(theta))
}

/// The point at `theta` on the circle about `centre` of `radius` steps, each coordinate the
/// nearest even number of steps to the true one: within a step, and `radius` (1/2 + 2^-70) / 2^40
/// of a step more, the unit direction's bound at 2^40 steps (`trig`) scaled. Every corner
/// a curved wall is built on is one, so a polygon whose other corners lie on whole millimetres
/// (a room's loop against the wall and the straight walls it meets) has an even twice-area: an
/// area of whole square steps. `None` past 64 bits.
pub(crate) fn lattice_point(centre: [i64; 2], radius: i64, theta: &BigInt) -> Option<[i64; 2]> {
    const UNIT: u32 = 40;
    let unit = trig::point_at_radians([0, 0], 1_i64 << UNIT, &normal(theta))?;
    let even = |c: i64, u: i64| -> Option<i64> {
        // The true coordinate in units of 2^-40 of a step, then the nearest multiple of 2 steps.
        let n = (BigInt::from(c) << UNIT) + BigInt::from(radius) * BigInt::from(u);
        i64::try_from(&nearest_even(&n, UNIT)).ok()
    };
    Some([even(centre[0], unit[0])?, even(centre[1], unit[1])?])
}

/// The nearest even whole number to `n / 2^bits`, a half up at a tie, the same below zero as
/// above: twice the floor of `(n / 2^bits + 1) / 2`, the floor by a right shift, which rounds
/// down below zero too (a division would round towards zero there, and put a coordinate below
/// minus one step up to three steps off).
pub(crate) fn nearest_even(n: &BigInt, bits: u32) -> BigInt {
    ((n + (BigInt::from(1) << bits)) >> (bits + 1)) * 2
}

/// How far round from `from` the direction of `p` from `centre` is, the way `left` says, in
/// `[0, 2 pi)`; `None` at the centre.
pub(crate) fn round_from(
    centre: [i64; 2],
    p: [i64; 2],
    from: &BigInt,
    left: bool,
) -> Option<BigInt> {
    let x = i64::try_from(i128::from(p[0]) - i128::from(centre[0])).ok()?;
    let y = i64::try_from(i128::from(p[1]) - i128::from(centre[1])).ok()?;
    let theta = direction([x, y])?;
    Some(sweep(from, &theta, left))
}

/// `round`, a way round from a wall's start in `[0, 2 pi)`, counted below zero when it is nearer
/// the start from behind than the end from ahead (a point a little before the start).
pub(crate) fn signed_round(round: &BigInt, sweep_of: &BigInt) -> BigInt {
    let gap = (turn() + sweep_of) >> 1u32;
    if round > &gap {
        round - turn()
    } else {
        round.clone()
    }
}

/// Whether the line through `start` the way `d` is a tangent of the circle about `centre` of
/// `radius` steps, to within `slack` steps: its distance from the centre, `|d x (centre - start)|
/// / |d|`, between `radius - slack` and `radius + slack`, asked of the squares.
pub(crate) fn tangent(
    start: [i64; 2],
    d: [i64; 2],
    centre: [i64; 2],
    radius: i64,
    slack: i64,
) -> bool {
    let (dx, dy) = (BigInt::from(d[0]), BigInt::from(d[1]));
    let (cx, cy) = (
        BigInt::from(centre[0]) - start[0],
        BigInt::from(centre[1]) - start[1],
    );
    let cross = &dx * &cy - &dy * &cx;
    let dd = &dx * &dx + &dy * &dy;
    let lo = BigInt::from((radius - slack).max(0));
    let hi = BigInt::from(radius + slack);
    let c2 = &cross * &cross;
    &lo * &lo * &dd <= c2 && c2 <= &hi * &hi * &dd
}

/// Whether `p` is within `slack` steps of the circle about `centre` of `rho` steps.
pub(crate) fn near_circle(centre: [i64; 2], rho: i64, p: [i64; 2], slack: i64) -> bool {
    let (x, y) = (
        BigInt::from(p[0]) - centre[0],
        BigInt::from(p[1]) - centre[1],
    );
    let d = &x * &x + &y * &y;
    let lo = BigInt::from((rho - slack).max(0));
    let hi = BigInt::from(rho + slack);
    &lo * &lo <= d && d <= &hi * &hi
}

/// How many equal facets an arc of `sweep_of` on a circle of `radius` steps needs so that no chord
/// strays from its arc by more than `tolerance` steps: a chord over the angle `phi` strays
/// `radius (1 - cos(phi / 2))`, at most `radius phi^2 / 8`, so `n` facets are enough when
/// `n^2 >= radius sweep^2 / (8 tolerance)`. Each facet also turns through under a quarter turn,
/// and there are at least one and at most `most`.
pub(crate) fn facets(sweep_of: &BigInt, radius: i64, tolerance: i64, most: u64) -> u64 {
    let scale = BigInt::from(1) << (2 * WORK);
    let wanted = BigInt::from(radius.max(1)) * sweep_of * sweep_of;
    let below = scale * BigInt::from(8_i64.saturating_mul(tolerance.max(1)));
    // n^2 at least wanted / below, rounded up.
    let square = (&wanted + &below - BigInt::from(1)) / &below;
    let mut n = square.sqrt();
    if &n * &n < square {
        n += 1;
    }
    // Under a quarter turn each: more than sweep / (pi / 2).
    let quarters = sweep_of / quarter() + 1;
    let n = n.max(quarters).max(BigInt::from(1));
    u64::try_from(&n).unwrap_or(most).min(most)
}
