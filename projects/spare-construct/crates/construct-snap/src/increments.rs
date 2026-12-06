//! Length and angle increments by zoom: where the pointer lands when no snap is within reach.
//!
//! While a person draws from a point, the pointer is moved to the nearest whole number of a length
//! increment from that point, in the nearest whole number of an angle increment of direction
//! measured from each of the directions angles step from (the view's x axis, and the last
//! segment drawn): the one nearest the pointer's own direction ([`incremented`]). The first point
//! of a drawing is free: it goes where the pointer is. The increments come from ladders
//! ([`Increments`]) by zoom: the coarsest length whose size on screen is under [`SCREEN_MM`]
//! millimetres, a screen pixel being a [`PIXELS_PER_INCH`]th of an inch, and the coarsest angle
//! whose arc at the pointer's distance is; the finest when none is. Zoomed in, the steps are
//! finer. Either ladder may be empty: that increment is off, and the pointer keeps its own
//! distance, or its own direction, to the nearest grid step. Points along walls and tracking
//! lines step by the same length increment from the last point (`crate::Look::stepped`).
//!
//! **Exact.** A length increment is a whole number of grid steps, and the distance from the point
//! to the pointer is a square root: its nearest whole number of increments is found exactly
//! (`crate::exact`). The pointer's direction, and the last segment's, are worked out by
//! construct-dimensions' `trig` to the nearest angle unit (1/9,000,000 of a degree), then the
//! nearest whole increment from each, a half rounding up; the point at that angle and distance is
//! the nearest grid step to the true one, within the bound `trig` proves (half a step and 2^-70 of
//! one), and exactly the true point at every whole quarter turn. Whether an arc is long enough on
//! screen is a comparison of whole numbers in `trig`'s fixed point. No float, nothing that differs
//! between machines.
//!
//! The ladders by default are those an architect's eyes already know: lengths of 5, 20, 100 and
//! 1,000 mm; angles of 1, 5, 15, 45 and 90 degrees. A person may set others, or none (the page's
//! settings).

#![allow(
    clippy::arithmetic_side_effects,
    reason = "whole numbers of any size cannot overflow; fixed-width steps are checked methods"
)]

use crate::SnapError;
use crate::exact::{self, big};
use crate::shape::steps;
use construct_dimensions::trig;
use construct_grids::{LIMIT, Point};
use construct_params::{Angle, Length};
use num_bigint::BigInt;

/// How long on screen, in millimetres, an increment may be and still be used: the coarsest one
/// under this is chosen.
pub const SCREEN_MM: i64 = 2;

/// Screen pixels in an inch: the size a screen pixel is taken to be.
pub const PIXELS_PER_INCH: i64 = 96;

/// An increment `size` long in the model is under [`SCREEN_MM`] on screen, a pixel being `pixel`
/// long, when `size * 254 < pixel * LIMIT_PER_PIXEL` (254 tenths of a millimetre to the inch).
const LIMIT_PER_PIXEL: i64 = SCREEN_MM * 10 * PIXELS_PER_INCH;

/// Tenths of a millimetre in an inch.
const INCH_TENTHS: i64 = 254;

/// The ladders of length and angle increments, each rising.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Increments {
    lengths: Vec<Length>,
    angles: Vec<Angle>,
}

impl Default for Increments {
    fn default() -> Self {
        let mm = |values: &[i32]| values.iter().map(|&v| Length::from_mm(v)).collect();
        let degrees = |values: &[i64]| {
            values
                .iter()
                .filter_map(|&v| {
                    v.checked_mul(Angle::UNITS_PER_DEGREE)
                        .map(Angle::from_units)
                })
                .collect()
        };
        Self {
            lengths: mm(&[5, 20, 100, 1_000]),
            angles: degrees(&[1, 5, 15, 45, 90]),
        }
    }
}

/// Whether `angle` is a usable angle increment: above zero, at most a half turn, and a whole part
/// of a turn, so the directions it gives are the same all the way round.
fn usable_angle(angle: Angle) -> bool {
    let units = angle.units();
    // Zero has no remainder (`checked_rem` gives none), so it is refused with the parts of a turn.
    units.is_positive() && units <= trig::HALF_TURN && trig::FULL_TURN.checked_rem(units) == Some(0)
}

/// Whether `length` is a usable length increment: above zero and not past the kernel's limit.
fn usable_length(length: Length) -> bool {
    length.steps() > 0 && length.steps() <= LIMIT.steps()
}

impl Increments {
    /// Ladders of increments.
    ///
    /// # Errors
    ///
    /// [`SnapError::Increments`] for a ladder not rising, a length not above zero or past the
    /// kernel's limit, or an angle not above zero, past a half turn or not a whole part of a
    /// turn. An empty ladder is that increment off.
    pub fn new(lengths: Vec<Length>, angles: Vec<Angle>) -> Result<Self, SnapError> {
        if !lengths.iter().copied().all(usable_length) {
            return Err(SnapError::Increments(
                "a length is not above zero or is past 171.8 km",
            ));
        }
        if !angles.iter().copied().all(usable_angle) {
            return Err(SnapError::Increments(
                "an angle is not above zero, is past a half turn or is not a whole part of a turn",
            ));
        }
        if !lengths.windows(2).all(|w| w.first() < w.get(1))
            || !angles.windows(2).all(|w| w.first() < w.get(1))
        {
            return Err(SnapError::Increments("a ladder does not rise"));
        }
        Ok(Self { lengths, angles })
    }

    /// The length increments, rising.
    #[must_use]
    pub fn lengths(&self) -> &[Length] {
        &self.lengths
    }

    /// The angle increments, rising.
    #[must_use]
    pub fn angles(&self) -> &[Angle] {
        &self.angles
    }

    /// The coarsest length increment under [`SCREEN_MM`] long on screen, a pixel being `pixel`
    /// long in the model at the view's zoom; the finest when none is; `None` when the length
    /// increments are off.
    ///
    /// # Errors
    ///
    /// [`SnapError::NoReach`] for a pixel not above zero.
    pub fn length(&self, pixel: Length) -> Result<Option<Length>, SnapError> {
        if pixel.steps() <= 0 {
            return Err(SnapError::NoReach);
        }
        // Each under 2^63 times 2^11: it fits in 128 bits.
        let limit = i128::from(pixel.steps()) * i128::from(LIMIT_PER_PIXEL);
        Ok(self
            .lengths
            .iter()
            .rev()
            .copied()
            .find(|length| i128::from(length.steps()) * i128::from(INCH_TENTHS) < limit)
            .or_else(|| self.lengths.first().copied()))
    }

    /// The coarsest angle increment whose arc at `distance` from the point drawn from is under
    /// [`SCREEN_MM`] long on screen; the finest when none is; the coarsest at no distance; `None`
    /// when the angle increments are off.
    ///
    /// # Errors
    ///
    /// [`SnapError::NoReach`] for a pixel not above zero.
    pub fn angle(&self, pixel: Length, distance: Length) -> Result<Option<Angle>, SnapError> {
        if pixel.steps() <= 0 {
            return Err(SnapError::NoReach);
        }
        if distance.steps() <= 0 {
            return Ok(self.angles.last().copied());
        }
        // The arc, in trig's fixed point: radians (rounded down) times the distance, against the
        // limit shifted to the same point.
        let limit = (big(pixel.steps()) * big(LIMIT_PER_PIXEL)) << trig::WORK;
        Ok(self
            .angles
            .iter()
            .rev()
            .copied()
            .find(|angle| {
                trig::radians_of(angle.units()).is_some_and(|radians| {
                    radians * big(distance.steps()) * big(INCH_TENTHS) < limit
                })
            })
            .or_else(|| self.angles.first().copied()))
    }
}

/// Where the pointer goes by the increments at a zoom: [`Increments::step`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stepped {
    /// The pointer moved by the increments; `None` when it is within half a length increment of
    /// the point drawn from.
    pub point: Option<Point>,
    /// The length increment chosen at this zoom; `None` when the length increments are off.
    pub length: Option<Length>,
    /// The angle increment chosen at this zoom and distance: the coarsest when there is no point
    /// drawn from; `None` when the angle increments are off.
    pub angle: Option<Angle>,
}

impl Increments {
    /// Where the pointer goes by the increments at a zoom where a screen pixel is `pixel` long in
    /// the model: with a point drawn from, [`incremented`] by the length and angle increments
    /// chosen for the pointer's distance from it ([`Increments::length`], [`Increments::angle`]),
    /// the angle stepped from each of `bases` (none is the view's x axis), either kept as the
    /// pointer has it when its increments are off; without one, or with both off, the pointer
    /// itself, free.
    ///
    /// # Errors
    ///
    /// [`SnapError::OutOfRange`] for a point past the kernel's limit; otherwise as
    /// [`Increments::length`] and [`incremented`].
    pub fn step(
        &self,
        from: Option<Point>,
        pointer: Point,
        pixel: Length,
        bases: &[Angle],
    ) -> Result<Stepped, SnapError> {
        let length = self.length(pixel)?;
        let Some(from) = from else {
            steps(pointer)?;
            return Ok(Stepped {
                point: Some(pointer),
                length,
                angle: self.angle(pixel, Length::from_steps(0))?,
            });
        };
        let [fx, fy] = steps(from)?;
        let [px, py] = steps(pointer)?;
        // Both within the limit: the floor of the distance is under 2^42 steps.
        let [dx, dy] = [big(px) - big(fx), big(py) - big(fy)];
        let floor = (&dx * &dx + &dy * &dy).magnitude().sqrt();
        let distance = i64::try_from(&floor).map_err(|_| SnapError::OutOfRange)?;
        let angle = self.angle(pixel, Length::from_steps(distance))?;
        let point = if length.is_none() && angle.is_none() {
            Some(pointer)
        } else {
            moved(from, pointer, length, angle, bases)?
        };
        Ok(Stepped {
            point,
            length,
            angle,
        })
    }
}

/// The nearest whole number of `step` to `value`, a half rounding up; `None` past 64 bits.
fn nearest_multiple(value: i64, step: i64) -> Option<i64> {
    let count = exact::nearest(&big(value), &BigInt::ZERO, &BigInt::ZERO, &big(step))?;
    count.checked_mul(step)
}

/// How far apart two directions are, either way round, in angle units: both within a turn.
fn apart(a: i64, b: i64) -> i64 {
    let d = a.saturating_sub(b).rem_euclid(trig::FULL_TURN);
    d.min(trig::FULL_TURN.saturating_sub(d))
}

/// The direction of the segment from `before` to `from`, in angle units from the view's x axis,
/// the nearest unit: a base for [`incremented`], so that angles also step from the last segment
/// drawn. `None` for two points that are one.
///
/// # Errors
///
/// [`SnapError::OutOfRange`] for a point past the kernel's limit.
pub fn direction(before: Point, from: Point) -> Result<Option<Angle>, SnapError> {
    let [bx, by] = steps(before)?;
    let [fx, fy] = steps(from)?;
    // Both within the limit, so the differences fit.
    let d = [fx.saturating_sub(bx), fy.saturating_sub(by)];
    Ok(trig::direction_of(d)
        .and_then(|theta| trig::units_of(&theta))
        .map(|units| Angle::from_units(units.rem_euclid(trig::FULL_TURN))))
}

/// The pointer moved, from the point drawn from, to the nearest whole number of `length` away in
/// the nearest whole number of `angle` of direction from one of `bases` (none is the view's x
/// axis alone): from each base, the nearest whole number of increments to the pointer's
/// direction, and of those the nearest the pointer's direction (the first base on a tie). `None`
/// when that is no distance at all (the pointer within half an increment of the point drawn
/// from).
///
/// # Errors
///
/// [`SnapError::OutOfRange`] for a point past the kernel's limit, or an answer past it;
/// [`SnapError::Increments`] for a length or an angle that is not a usable increment.
pub fn incremented(
    from: Point,
    pointer: Point,
    length: Length,
    angle: Angle,
    bases: &[Angle],
) -> Result<Option<Point>, SnapError> {
    moved(from, pointer, Some(length), Some(angle), bases)
}

/// [`incremented`], either increment off (`None`): the pointer's own distance from the point
/// drawn from, to the nearest grid step, at the stepped angle; or its own direction at the
/// stepped distance, each coordinate the nearest grid step.
fn moved(
    from: Point,
    pointer: Point,
    length: Option<Length>,
    angle: Option<Angle>,
    bases: &[Angle],
) -> Result<Option<Point>, SnapError> {
    if length.is_some_and(|length| !usable_length(length)) {
        return Err(SnapError::Increments(
            "a length is not above zero or is past 171.8 km",
        ));
    }
    if angle.is_some_and(|angle| !usable_angle(angle)) {
        return Err(SnapError::Increments(
            "an angle is not above zero, is past a half turn or is not a whole part of a turn",
        ));
    }
    let start = steps(from)?;
    let [px, py] = steps(pointer)?;
    let [fx, fy] = start;
    // Both within the limit, so the differences fit.
    let d = [px.saturating_sub(fx), py.saturating_sub(fy)];
    let [dx, dy] = d;
    if d == [0, 0] {
        return Ok(None);
    }
    let q = big(dx) * big(dx) + big(dy) * big(dy);
    let distance = match length {
        Some(length) => {
            // The nearest whole number of increments to sqrt(q): the floor of
            // (inc + 2 sqrt(q)) / 2 inc. `inc` is above zero (checked above), so it is found.
            let inc = big(length.steps());
            let count = exact::floor(&inc, &big(2), &q, &(&inc * big(2))).ok_or(
                SnapError::Increments("a length is not above zero or is past 171.8 km"),
            )?;
            if count == BigInt::ZERO {
                return Ok(None);
            }
            i64::try_from(count * inc).map_err(|_| SnapError::OutOfRange)?
        }
        // The pointer's own distance, to the nearest step: q is above zero, so it is at least 1.
        None => exact::nearest(&BigInt::ZERO, &big(1), &q, &big(1)).ok_or(SnapError::OutOfRange)?,
    };
    let Some(angle) = angle else {
        // The pointer's own direction at that distance: each coordinate of from + d distance /
        // sqrt(q), which is (d distance sqrt(q)) / q, the nearest step.
        let along = |part: i64, at: i64| {
            exact::nearest(&BigInt::ZERO, &(big(part) * big(distance)), &q, &q)
                .and_then(|moved| at.checked_add(moved))
                .ok_or(SnapError::OutOfRange)
        };
        let point = Point::new(
            Length::from_steps(along(dx, fx)?),
            Length::from_steps(along(dy, fy)?),
        );
        steps(point)?;
        return Ok(Some(point));
    };
    let direction = trig::direction_of(d).and_then(|theta| trig::units_of(&theta));
    let units = direction.ok_or(SnapError::OutOfRange)?;
    let x_axis = [Angle::from_units(0)];
    let bases = if bases.is_empty() { &x_axis[..] } else { bases };
    let mut best: Option<(i64, i64)> = None;
    for base in bases {
        let base = base.units().rem_euclid(trig::FULL_TURN);
        // Both within a turn, so neither step saturates.
        let turn = nearest_multiple(
            units.saturating_sub(base).rem_euclid(trig::FULL_TURN),
            angle.units(),
        )
        .map(|whole| whole.saturating_add(base).rem_euclid(trig::FULL_TURN))
        .ok_or(SnapError::OutOfRange)?;
        let off = apart(turn, units);
        if best.is_none_or(|(least, _)| off < least) {
            best = Some((off, turn));
        }
    }
    let (_, turn) = best.ok_or(SnapError::OutOfRange)?;
    let [x, y] = trig::point_at(start, distance, turn).ok_or(SnapError::OutOfRange)?;
    let point = Point::new(Length::from_steps(x), Length::from_steps(y));
    steps(point)?;
    Ok(Some(point))
}
