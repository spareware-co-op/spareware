//! A site's points (job 14.16, CON-A17-F1-P1): where each stands in plan and its elevation, the
//! ground's own survey.
//!
//! What it promises: [`Points::new`] holds only points that pass every check that needs no other
//! point's place on the ground: no two points at one place in plan, each in plan within the grid's
//! reach ([`construct_solver::COORD_LIMIT`]) and its elevation within [`ELEVATION_LIMIT`] of the
//! project's zero. A point is known by its place: two points never share one, so the place names
//! it, and a command names the point it changes by where it stands. An elevation is from the
//! project's zero (its datum), never from a level, so moving a level never moves the ground. The
//! points are kept in one order, by `x`, then `y`, whatever order they came in, and the stored form
//! ([`Points::to_value`]) is read back only in its one spelling.
//!
//! Depends on construct-params' lengths and their stored spelling, and construct-solver's points.
//! Nothing here is interim.

use crate::error::SiteError;
use construct_params::{Length, Value as Param};
use construct_solver::{COORD_LIMIT, Point};
use serde_json::{Value, json};

/// How far above or below the project's zero a point may stand: 20 km (20,000,000 mm of 6,400
/// grid steps each), past every place on the ground and under the sea.
pub const ELEVATION_LIMIT: Length = Length::from_steps(128_000_000_000);

/// A point of the site: where it stands in plan (grid steps) and its elevation from the project's
/// zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SitePoint {
    /// Where it stands in plan, in grid steps: no other point of the site stands there.
    pub at: Point,
    /// Its elevation from the project's zero.
    pub elevation: Length,
}

impl SitePoint {
    /// The point as `[x, y, z]` in grid steps.
    #[must_use]
    pub fn corner(&self) -> [i64; 3] {
        [self.at.x, self.at.y, self.elevation.steps()]
    }
}

/// A site's points (or some of them), by `x`, then `y`. Every value of this type has passed the
/// checks in the module header.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Points {
    points: Vec<SitePoint>,
}

/// A length in construct-params' stored spelling.
pub(crate) fn write_length(length: Length) -> String {
    Param::Length(length).stored()
}

/// A length from construct-params' stored spelling; `None` for anything else.
pub(crate) fn read_length(text: &str) -> Option<Length> {
    match Param::from_stored(text)? {
        Param::Length(length) => Some(length),
        _ => None,
    }
}

/// A place in plan as a refusal names it: `x` and `y` in millimetres.
#[must_use]
pub fn place(at: Point) -> String {
    format!(
        "x {}, y {}",
        Length::from_steps(at.x),
        Length::from_steps(at.y)
    )
}

impl Points {
    /// These points, checked, put in their one order.
    ///
    /// # Errors
    /// [`SiteError::PointFar`] and [`SiteError::ElevationFar`], the first met in the points'
    /// order as they came, then [`SiteError::PointsMeet`] for the least place two points share.
    pub fn new(mut points: Vec<SitePoint>) -> Result<Self, SiteError> {
        for point in &points {
            if point.at.x.unsigned_abs() > COORD_LIMIT.unsigned_abs()
                || point.at.y.unsigned_abs() > COORD_LIMIT.unsigned_abs()
            {
                return Err(SiteError::PointFar {
                    at: place(point.at),
                });
            }
            if point.elevation.steps().unsigned_abs() > ELEVATION_LIMIT.steps().unsigned_abs() {
                return Err(SiteError::ElevationFar {
                    at: place(point.at),
                });
            }
        }
        points.sort_unstable_by_key(|p| (p.at.x, p.at.y));
        if let Some(pair) = points.windows(2).find(|pair| match pair {
            [a, b] => a.at == b.at,
            _ => false,
        }) && let Some(first) = pair.first()
        {
            return Err(SiteError::PointsMeet {
                at: place(first.at),
            });
        }
        Ok(Self { points })
    }

    /// The points, by `x`, then `y`.
    #[must_use]
    pub fn points(&self) -> &[SitePoint] {
        &self.points
    }

    /// How many there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.points.len()
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// The point standing at `at`, if there is one.
    #[must_use]
    pub fn at(&self, at: Point) -> Option<&SitePoint> {
        self.points
            .binary_search_by_key(&(at.x, at.y), |p| (p.at.x, p.at.y))
            .ok()
            .and_then(|found| self.points.get(found))
    }

    /// The lowest and highest elevations, `None` with no point.
    #[must_use]
    pub fn range(&self) -> Option<(Length, Length)> {
        let low = self.points.iter().map(|p| p.elevation.steps()).min()?;
        let high = self.points.iter().map(|p| p.elevation.steps()).max()?;
        Some((Length::from_steps(low), Length::from_steps(high)))
    }

    /// Its stored form: `[[x, y, z], ...]` by `x`, then `y`, each a whole number of grid steps, `z`
    /// the elevation (FORMAT.md beside this crate). Whole numbers, not lengths' spelling: a cell's
    /// record holds thousands of points, and this is a third of the size.
    #[must_use]
    pub fn to_value(&self) -> Value {
        Value::Array(self.points.iter().map(|p| json!(p.corner())).collect())
    }

    /// Reads [`Points::to_value`]'s form; anything else is refused, never repaired.
    ///
    /// # Errors
    /// [`SiteError::Malformed`] for a value not in its one spelling; any refusal of
    /// [`Points::new`].
    pub fn from_value(value: &Value) -> Result<Self, SiteError> {
        let bad = || {
            SiteError::Malformed(
                "a site's points are a list of each point's place and elevation, [x, y, z] in grid \
                 steps"
                    .to_owned(),
            )
        };
        let list = value.as_array().ok_or_else(bad)?;
        let mut points = Vec::with_capacity(list.len());
        for entry in list {
            let three = entry.as_array().filter(|l| l.len() == 3).ok_or_else(bad)?;
            let (Some(x), Some(y), Some(z)) = (
                three.first().and_then(Value::as_i64),
                three.get(1).and_then(Value::as_i64),
                three.get(2).and_then(Value::as_i64),
            ) else {
                return Err(bad());
            };
            points.push(SitePoint {
                at: Point { x, y },
                elevation: Length::from_steps(z),
            });
        }
        let read = Self::new(points)?;
        if read.to_value() != *value {
            return Err(SiteError::Malformed(
                "the site's points are not in their one spelling".to_owned(),
            ));
        }
        Ok(read)
    }
}
