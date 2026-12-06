//! A straight segment between two different points: a wall's line or face, a floor's edge, a
//! grid line. On a segment, a point of its line lies on it when `0 <= (q - a).D <= D.D`, with
//! `D = b - a`, decided exactly; its middle is `(a + b) / 2`, exact.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "whole numbers of any size cannot overflow; fixed-width steps are checked methods"
)]

use crate::SnapError;
use crate::exact::{Exact, big};
use crate::shape::{
    Carrier, Ray, Reader, Shape, Shared, dot, minus, placed_point, point, read_json, steps, wide,
};
use construct_grids::Point;
use construct_params::Angle;
use std::cmp::Ordering;
use std::sync::Arc;

/// A straight segment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment {
    from: [i64; 2],
    to: [i64; 2],
}

impl Segment {
    /// The segment from `from` to `to`.
    ///
    /// # Errors
    ///
    /// [`SnapError::OutOfRange`] for a point past the kernel's limit; [`SnapError::ZeroLength`]
    /// for two points that are one.
    pub fn new(from: Point, to: Point) -> Result<Self, SnapError> {
        Self::of(steps(from)?, steps(to)?)
    }

    fn of(from: [i64; 2], to: [i64; 2]) -> Result<Self, SnapError> {
        if from == to {
            return Err(SnapError::ZeroLength);
        }
        Ok(Self { from, to })
    }

    /// Where it starts.
    #[must_use]
    pub fn from(&self) -> Point {
        point(self.from)
    }

    /// Where it ends.
    #[must_use]
    pub fn to(&self) -> Point {
        point(self.to)
    }

    /// The way it runs: both points are within the kernel's limit, so the difference fits.
    fn direction(&self) -> [i64; 2] {
        let [ax, ay] = self.from;
        let [bx, by] = self.to;
        [bx.saturating_sub(ax), by.saturating_sub(ay)]
    }
}

impl Shape for Segment {
    fn bounds(&self) -> Option<[i64; 4]> {
        let [ax, ay] = self.from;
        let [bx, by] = self.to;
        Some([ax.min(bx), ay.min(by), ax.max(bx), ay.max(by)])
    }

    fn carrier(&self) -> Option<Carrier> {
        Some(Carrier::Line {
            through: self.from,
            direction: self.direction(),
        })
    }

    fn holds(&self, point: &Exact) -> bool {
        // 0 <= (q - a).D <= D.D, with D = b - a.
        let d = minus(self.to, self.from);
        let [dx, dy] = &d;
        let at_a = -dot(&d, &wide(self.from));
        let after_a = point.sign_of(dx, dy, &at_a) != Ordering::Less;
        let before_b = point.sign_of(dx, dy, &(at_a - dot(&d, &d))) != Ordering::Greater;
        after_a && before_b
    }

    fn placed(&self, turn: Angle, by: [i64; 2]) -> Result<Shared, SnapError> {
        Ok(Arc::new(Self::of(
            placed_point(self.from, turn, by)?,
            placed_point(self.to, turn, by)?,
        )?))
    }

    fn ends(&self) -> Vec<[i64; 2]> {
        vec![self.from, self.to]
    }

    fn middle(&self) -> Option<Exact> {
        let [ax, ay] = self.from;
        let [bx, by] = self.to;
        Exact::over(big(ax) + big(bx), big(ay) + big(by), big(2))
    }

    fn extensions(&self) -> Vec<Ray> {
        let [dx, dy] = self.direction();
        vec![
            Ray {
                from: self.from,
                direction: [dx.saturating_neg(), dy.saturating_neg()],
            },
            Ray {
                from: self.to,
                direction: [dx, dy],
            },
        ]
    }
}

/// Read from `{"segment": [[x, y], [x, y]]}`.
pub(crate) const SHAPE: Reader = Reader {
    name: "segment",
    read,
};

fn read(value: serde_json::Value) -> Result<Shared, SnapError> {
    let [from, to]: [[i64; 2]; 2] = read_json(value)?;
    Ok(Arc::new(Segment::new(point(from), point(to))?))
}
