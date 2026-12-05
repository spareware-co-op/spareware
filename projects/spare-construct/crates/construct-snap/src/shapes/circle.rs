//! A whole circle: a round column's outline, a circle drawn. Its quadrants lie along its own frame
//! (a turned family's) and the view's.

use crate::SnapError;
use crate::exact::Exact;
use crate::shape::{
    Carrier, Reader, Shape, Shared, circle_in_limit, placed_point, point, read_json, steps,
};
use construct_dimensions::trig;
use construct_grids::Point;
use construct_params::{Angle, Length};
use serde::Deserialize;
use std::sync::Arc;

/// A whole circle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Circle {
    centre: [i64; 2],
    radius: i64,
    frame: i64,
}

impl Circle {
    /// The circle about `centre` of `radius`, its frame the view's.
    ///
    /// # Errors
    ///
    /// [`SnapError::NoRadius`] for a radius not above zero; [`SnapError::OutOfRange`] for the
    /// centre, or the centre plus or minus the radius along either axis, past the kernel's limit.
    pub fn new(centre: Point, radius: Length) -> Result<Self, SnapError> {
        Self::of(steps(centre)?, radius.steps())
    }

    /// The circle about a point of whole steps, as [`Circle::new`].
    pub(crate) fn of(centre: [i64; 2], radius: i64) -> Result<Self, SnapError> {
        circle_in_limit(centre, radius)?;
        Ok(Self {
            centre,
            radius,
            frame: 0,
        })
    }

    /// The same circle with its own frame turned by `frame` from the view's x axis: its quadrants
    /// lie along that frame's axes as well as the view's.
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
}

impl Shape for Circle {
    fn bounds(&self) -> Option<[i64; 4]> {
        let [x, y] = self.centre;
        // Checked where it was made to lie within the kernel's limit, so nothing saturates.
        Some([
            x.saturating_sub(self.radius),
            y.saturating_sub(self.radius),
            x.saturating_add(self.radius),
            y.saturating_add(self.radius),
        ])
    }

    fn carrier(&self) -> Option<Carrier> {
        Some(Carrier::Circle {
            centre: self.centre,
            radius: self.radius,
        })
    }

    fn holds(&self, _: &Exact) -> bool {
        true
    }

    fn placed(&self, turn: Angle, by: [i64; 2]) -> Result<Shared, SnapError> {
        let placed = Self::of(placed_point(self.centre, turn, by)?, self.radius)?;
        Ok(Arc::new(Self {
            frame: self
                .frame
                .rem_euclid(trig::FULL_TURN)
                .saturating_add(turn.units().rem_euclid(trig::FULL_TURN))
                .rem_euclid(trig::FULL_TURN),
            ..placed
        }))
    }

    fn frame(&self) -> i64 {
        self.frame
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CircleJson {
    centre: [i64; 2],
    radius: i64,
    #[serde(default)]
    frame: i64,
}

/// Read from `{"circle": {"centre": [x, y], "radius": r, "frame": units (optional)}}`.
pub(crate) const SHAPE: Reader = Reader {
    name: "circle",
    read,
};

fn read(value: serde_json::Value) -> Result<Shared, SnapError> {
    let circle: CircleJson = read_json(value)?;
    Ok(Arc::new(
        Circle::new(point(circle.centre), Length::from_steps(circle.radius))?
            .in_frame(Angle::from_units(circle.frame)),
    ))
}
