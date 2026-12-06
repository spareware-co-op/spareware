//! A point: a column's or a family's insertion point, exactly as stored. It lies on no line or
//! circle: the point snap finds it, and nothing else does.

use crate::SnapError;
use crate::exact::Exact;
use crate::shape::{Carrier, Reader, Shape, Shared, placed_point, point, read_json, steps};
use construct_grids::Point;
use construct_params::Angle;
use std::sync::Arc;

/// A point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dot {
    at: [i64; 2],
}

impl Dot {
    /// The point `at`.
    ///
    /// # Errors
    ///
    /// [`SnapError::OutOfRange`] past the kernel's limit.
    pub fn new(at: Point) -> Result<Self, SnapError> {
        Ok(Self { at: steps(at)? })
    }

    /// Where it is.
    #[must_use]
    pub fn at(&self) -> Point {
        point(self.at)
    }
}

impl Shape for Dot {
    fn bounds(&self) -> Option<[i64; 4]> {
        let [x, y] = self.at;
        Some([x, y, x, y])
    }

    fn carrier(&self) -> Option<Carrier> {
        None
    }

    fn holds(&self, _: &Exact) -> bool {
        false
    }

    fn placed(&self, turn: Angle, by: [i64; 2]) -> Result<Shared, SnapError> {
        Ok(Arc::new(Self {
            at: placed_point(self.at, turn, by)?,
        }))
    }

    fn point(&self) -> Option<[i64; 2]> {
        Some(self.at)
    }
}

/// Read from `{"point": [x, y]}`.
pub(crate) const SHAPE: Reader = Reader {
    name: "point",
    read,
};

fn read(value: serde_json::Value) -> Result<Shared, SnapError> {
    let at: [i64; 2] = read_json(value)?;
    Ok(Arc::new(Dot::new(point(at))?))
}
