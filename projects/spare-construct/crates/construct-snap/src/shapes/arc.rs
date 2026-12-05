//! An arc of a circle, from its start to its end anticlockwise or clockwise ([`Sweep`]): never
//! empty and never a whole turn. Its two ends are as the model stores them, each within the
//! model's tolerance of the circle, so the arc is the part of its circle between the directions of
//! its two ends; whether a point of the circle lies on it is decided exactly, from the signs of
//! cross and dot products (the order of directions anticlockwise from the arc's first end).
//!
//! Its middle is on its circle half way round from the direction of its start to that of its end:
//! each direction is worked out in radians by construct-dimensions' `trig` (whole numbers of any
//! size, 128 bits after the point, within 2^-115 of a radian), and the point at the middle
//! direction with its proved sine and cosine, each coordinate the nearest step: within half a step
//! and 2^-60 of a step of the true middle for any arc within the kernel's limit (a radius under
//! 2^41 steps turns an angle's error of 2^-115 into 2^-74 of a step). An arc's middle is never
//! claimed to be exact.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "whole numbers of any size cannot overflow"
)]

use crate::SnapError;
use crate::exact::Exact;
use crate::shape::{
    Carrier, Reader, Shape, Shared, Sweep, circle_in_limit, cross, dot, in_limit, minus,
    near_circle, placed_point, point, read_json, steps, wide,
};
use construct_dimensions::trig;
use construct_grids::Point;
use construct_params::{Angle, Length};
use num_bigint::{BigInt, Sign};
use serde::Deserialize;
use std::cmp::Ordering;

/// An arc of a circle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arc {
    centre: [i64; 2],
    radius: i64,
    start: [i64; 2],
    end: [i64; 2],
    sweep: Sweep,
    frame: i64,
}

/// Whether `start` and `end` lie in one direction from `centre`: a zero cross product and a dot
/// product above zero.
fn one_direction(centre: [i64; 2], start: [i64; 2], end: [i64; 2]) -> bool {
    let u = minus(start, centre);
    let w = minus(end, centre);
    cross(&u, &w) == BigInt::ZERO && dot(&u, &w).sign() == Sign::Plus
}

impl Arc {
    /// The arc of the circle about `centre` of `radius` from `start` to `end`, running `sweep`,
    /// its frame the view's.
    ///
    /// # Errors
    ///
    /// [`SnapError::OutOfRange`] for a point, or the centre plus or minus the radius, past the
    /// kernel's limit; [`SnapError::NoRadius`] for a radius not above zero;
    /// [`SnapError::OffCircle`] for an end further than [`crate::TOLERANCE`] from the circle, or
    /// at its centre; [`SnapError::EmptyArc`] for two ends in one direction from the centre.
    pub fn new(
        centre: Point,
        radius: Length,
        start: Point,
        end: Point,
        sweep: Sweep,
    ) -> Result<Self, SnapError> {
        let (centre, radius) = (steps(centre)?, radius.steps());
        circle_in_limit(centre, radius)?;
        let (start, end) = (steps(start)?, steps(end)?);
        if !near_circle(centre, radius, start) || !near_circle(centre, radius, end) {
            return Err(SnapError::OffCircle);
        }
        if one_direction(centre, start, end) {
            return Err(SnapError::EmptyArc);
        }
        Ok(Self {
            centre,
            radius,
            start,
            end,
            sweep,
            frame: 0,
        })
    }

    /// The same arc with its own frame turned by `frame` from the view's x axis: its quadrants lie
    /// along that frame's axes as well as the view's.
    #[must_use]
    pub fn in_frame(self, frame: Angle) -> Self {
        Self {
            frame: frame.units().rem_euclid(trig::FULL_TURN),
            ..self
        }
    }

    /// Its centre.
    #[must_use]
    pub fn centre(&self) -> Point {
        point(self.centre)
    }

    /// Its radius.
    #[must_use]
    pub fn radius(&self) -> Length {
        Length::from_steps(self.radius)
    }

    /// Where it starts.
    #[must_use]
    pub fn start(&self) -> Point {
        point(self.start)
    }

    /// Where it ends.
    #[must_use]
    pub fn end(&self) -> Point {
        point(self.end)
    }

    /// The way it runs.
    #[must_use]
    pub fn sweep(&self) -> Sweep {
        self.sweep
    }

    /// Its ends in the order anticlockwise: the first the one the arc leaves anticlockwise.
    fn anticlockwise(&self) -> ([i64; 2], [i64; 2]) {
        match self.sweep {
            Sweep::Anticlockwise => (self.start, self.end),
            Sweep::Clockwise => (self.end, self.start),
        }
    }
}

/// Which half turn anticlockwise from `u` a direction is in, from the signs of `u x v` and
/// `u . v`: 0 from `u` itself up to (not including) the opposite direction, 1 from there round.
fn half(cross: Ordering, dot: Ordering) -> u8 {
    let first =
        cross == Ordering::Greater || (cross == Ordering::Equal && dot == Ordering::Greater);
    u8::from(!first)
}

/// Whether the point `q` of a circle about `centre` lies on its arc anticlockwise from the
/// direction of `start` to that of `end`: whether, measured anticlockwise from `start`, the
/// direction of `q` comes no later than that of `end`. Within one half turn the later of two
/// directions is the one anticlockwise of the other.
fn on_arc(centre: [i64; 2], start: [i64; 2], end: [i64; 2], q: &Exact) -> bool {
    let u = minus(start, centre);
    let w = minus(end, centre);
    let [ux, uy] = &u;
    let [wx, wy] = &w;
    let [cx, cy] = wide(centre);
    // u x (q - c) = -uy x + ux y + (uy cx - ux cy); u . (q - c) = ux x + uy y - (ux cx + uy cy).
    let q_cross = q.sign_of(&-uy, ux, &(uy * &cx - ux * &cy));
    let q_dot = q.sign_of(ux, uy, &-(ux * &cx + uy * &cy));
    let q_half = half(q_cross, q_dot);
    let end_half = half(
        cross(&u, &w).cmp(&BigInt::ZERO),
        dot(&u, &w).cmp(&BigInt::ZERO),
    );
    match q_half.cmp(&end_half) {
        Ordering::Less => true,
        Ordering::Greater => false,
        // (q - c) x w = wy x - wx y + (wx cy - wy cx), not below zero.
        Ordering::Equal => q.sign_of(wy, &-wx, &(wx * &cy - wy * &cx)) != Ordering::Less,
    }
}

/// The middle of the arc about `centre` of `radius` steps anticlockwise from the direction of
/// `start` to that of `end`; `None` past 64 bits.
fn middle(centre: [i64; 2], radius: i64, start: [i64; 2], end: [i64; 2]) -> Option<[i64; 2]> {
    let [cx, cy] = centre;
    let [sx, sy] = start;
    let [ex, ey] = end;
    let from = trig::direction_of([sx.checked_sub(cx)?, sy.checked_sub(cy)?])?;
    let mut to = trig::direction_of([ex.checked_sub(cx)?, ey.checked_sub(cy)?])?;
    if to <= from {
        to += trig::radians_of(trig::FULL_TURN)?;
    }
    trig::point_at_radians(centre, radius, &((from + to) >> 1u32))
}

impl Shape for Arc {
    fn bounds(&self) -> Option<[i64; 4]> {
        let [x, y] = self.centre;
        // The circle's box, checked where the arc was made to lie within the kernel's limit, so
        // nothing saturates; and the stored ends, each within the tolerance of the circle and so
        // perhaps just outside its box.
        let mut bounds = [
            x.saturating_sub(self.radius),
            y.saturating_sub(self.radius),
            x.saturating_add(self.radius),
            y.saturating_add(self.radius),
        ];
        for [ex, ey] in [self.start, self.end] {
            let [x0, y0, x1, y1] = bounds;
            bounds = [x0.min(ex), y0.min(ey), x1.max(ex), y1.max(ey)];
        }
        Some(bounds)
    }

    fn carrier(&self) -> Option<Carrier> {
        Some(Carrier::Circle {
            centre: self.centre,
            radius: self.radius,
        })
    }

    fn holds(&self, point: &Exact) -> bool {
        let (first, last) = self.anticlockwise();
        on_arc(self.centre, first, last, point)
    }

    /// Placed, each end is the nearest step to its true place, so it is within the tolerance and
    /// a step of the placed circle: it is not checked against the tolerance again, which a stored
    /// end at its edge could fail by that step.
    fn placed(&self, turn: Angle, by: [i64; 2]) -> Result<Shared, SnapError> {
        let centre = placed_point(self.centre, turn, by)?;
        circle_in_limit(centre, self.radius)?;
        let start = placed_point(self.start, turn, by)?;
        let end = placed_point(self.end, turn, by)?;
        if !in_limit(start) || !in_limit(end) {
            return Err(SnapError::OutOfRange);
        }
        if centre == start || centre == end {
            return Err(SnapError::OffCircle);
        }
        if one_direction(centre, start, end) {
            return Err(SnapError::EmptyArc);
        }
        // Both are within a turn, so the sum fits.
        let frame = self
            .frame
            .saturating_add(turn.units().rem_euclid(trig::FULL_TURN))
            .rem_euclid(trig::FULL_TURN);
        Ok(std::sync::Arc::new(Self {
            centre,
            radius: self.radius,
            start,
            end,
            sweep: self.sweep,
            frame,
        }))
    }

    fn ends(&self) -> Vec<[i64; 2]> {
        vec![self.start, self.end]
    }

    fn middle(&self) -> Option<Exact> {
        let (first, last) = self.anticlockwise();
        middle(self.centre, self.radius, first, last).map(Exact::at)
    }

    fn frame(&self) -> i64 {
        self.frame
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ArcJson {
    centre: [i64; 2],
    radius: i64,
    start: [i64; 2],
    end: [i64; 2],
    #[serde(default)]
    sweep: Sweep,
    #[serde(default)]
    frame: i64,
}

/// Read from `{"arc": {"centre": [x, y], "radius": r, "start": [x, y], "end": [x, y], "sweep":
/// "anticlockwise" | "clockwise" (optional, anticlockwise), "frame": units (optional)}}`.
pub(crate) const SHAPE: Reader = Reader { name: "arc", read };

fn read(value: serde_json::Value) -> Result<Shared, SnapError> {
    let arc: ArcJson = read_json(value)?;
    Ok(std::sync::Arc::new(
        Arc::new(
            point(arc.centre),
            Length::from_steps(arc.radius),
            point(arc.start),
            point(arc.end),
            arc.sweep,
        )?
        .in_frame(Angle::from_units(arc.frame)),
    ))
}
