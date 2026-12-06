//! A whole straight line through a point along a direction: a tracking line, or a reference plane a
//! view shows without ends. Every point of its line lies on it.

use crate::SnapError;
use crate::exact::Exact;
use crate::shape::{
    Carrier, MOST_DIRECTION, Reader, Shape, Shared, placed_direction, placed_point, point,
    read_json, steps,
};
use construct_grids::Point;
use construct_params::Angle;
use serde::Deserialize;
use std::sync::Arc;

/// A whole straight line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    through: [i64; 2],
    direction: [i64; 2],
}

impl Line {
    /// The line through `through` running along `direction`, a vector of whole steps (only its
    /// way counts).
    ///
    /// # Errors
    ///
    /// [`SnapError::OutOfRange`] for `through` past the kernel's limit or a part of `direction`
    /// past [`MOST_DIRECTION`] in size; [`SnapError::ZeroLength`] for a zero `direction`.
    pub fn new(through: Point, direction: [i64; 2]) -> Result<Self, SnapError> {
        Self::of(steps(through)?, direction)
    }

    /// The line through a point of whole steps within the kernel's limit, as [`Line::new`].
    pub(crate) fn of(through: [i64; 2], direction: [i64; 2]) -> Result<Self, SnapError> {
        if direction == [0, 0] {
            return Err(SnapError::ZeroLength);
        }
        if direction
            .iter()
            .any(|part| part.unsigned_abs() > MOST_DIRECTION.unsigned_abs())
        {
            return Err(SnapError::OutOfRange);
        }
        Ok(Self { through, direction })
    }

    /// The point it runs through.
    #[must_use]
    pub fn through(&self) -> Point {
        point(self.through)
    }

    /// The way it runs.
    #[must_use]
    pub fn direction(&self) -> [i64; 2] {
        self.direction
    }
}

impl Shape for Line {
    fn bounds(&self) -> Option<[i64; 4]> {
        None
    }

    fn carrier(&self) -> Option<Carrier> {
        Some(Carrier::Line {
            through: self.through,
            direction: self.direction,
        })
    }

    fn holds(&self, _: &Exact) -> bool {
        true
    }

    fn placed(&self, turn: Angle, by: [i64; 2]) -> Result<Shared, SnapError> {
        Ok(Arc::new(Self::of(
            placed_point(self.through, turn, by)?,
            placed_direction(self.direction, turn)?,
        )?))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LineJson {
    through: [i64; 2],
    direction: [i64; 2],
}

/// Read from `{"line": {"through": [x, y], "direction": [dx, dy]}}`.
pub(crate) const SHAPE: Reader = Reader { name: "line", read };

fn read(value: serde_json::Value) -> Result<Shared, SnapError> {
    let line: LineJson = read_json(value)?;
    Ok(Arc::new(Line::new(point(line.through), line.direction)?))
}
