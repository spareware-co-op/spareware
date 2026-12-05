//! A site's points (job 14.16, CON-A17-F1-P1): where each stands in plan and its elevation, the
//! ground's own survey.
//!
//! What it promises: [`Points::new`] holds only points that pass every check that needs no other
//! point's place on the ground: each ID once, no two points at one place in plan, each in plan
//! within the grid's reach ([`construct_solver::COORD_LIMIT`]) and its elevation within
//! [`ELEVATION_LIMIT`] of the project's zero, and at most [`MOST`] of them. An elevation is from
//! the project's zero (its datum), never from a level, so moving a level never moves the ground.
//! The stored form ([`Points::to_value`]) is read back only in its one spelling.
//!
//! Depends on construct-params' lengths and their stored spelling, and construct-solver's points.
//! Nothing here is interim.

use crate::error::SiteError;
use construct_params::{Length, Value as Param};
use construct_solver::{COORD_LIMIT, Point};
use kit_core::Id;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// The most points one site holds.
pub const MOST: usize = 2_000;

/// How far above or below the project's zero a point may stand: 20 km (20,000,000 mm of 6,400
/// grid steps each), past every place on the ground and under the sea.
pub const ELEVATION_LIMIT: Length = Length::from_steps(128_000_000_000);

/// A point of the site: its ID, where it stands in plan (grid steps) and its elevation from the
/// project's zero.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SitePoint {
    /// Its permanent ID, unique among the site's points.
    pub id: Id,
    /// Where it stands in plan, in grid steps.
    pub at: Point,
    /// Its elevation from the project's zero.
    pub elevation: Length,
}

/// A site's points, in the order they were made. Every value of this type has passed the checks
/// in the module header.
#[derive(Clone, Debug, PartialEq, Eq)]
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

impl Points {
    /// These points, checked.
    ///
    /// # Errors
    /// [`SiteError::TooMany`], [`SiteError::IdTwice`], [`SiteError::PointsMeet`],
    /// [`SiteError::PointFar`] and [`SiteError::ElevationFar`], the first met in the points' order.
    pub fn new(points: Vec<SitePoint>) -> Result<Self, SiteError> {
        if points.len() > MOST {
            return Err(SiteError::TooMany {
                count: points.len(),
            });
        }
        let mut ids = BTreeSet::new();
        let mut places: BTreeMap<(i64, i64), &Id> = BTreeMap::new();
        for point in &points {
            if !ids.insert(&point.id) {
                return Err(SiteError::IdTwice {
                    id: point.id.clone(),
                });
            }
            if point.at.x.unsigned_abs() > COORD_LIMIT.unsigned_abs()
                || point.at.y.unsigned_abs() > COORD_LIMIT.unsigned_abs()
            {
                return Err(SiteError::PointFar {
                    point: point.id.clone(),
                });
            }
            if point.elevation.steps().unsigned_abs() > ELEVATION_LIMIT.steps().unsigned_abs() {
                return Err(SiteError::ElevationFar {
                    point: point.id.clone(),
                });
            }
            if let Some(first) = places.insert((point.at.x, point.at.y), &point.id) {
                return Err(SiteError::PointsMeet {
                    first: first.clone(),
                    second: point.id.clone(),
                });
            }
        }
        Ok(Self { points })
    }

    /// The points, in the order they were made.
    #[must_use]
    pub fn points(&self) -> &[SitePoint] {
        &self.points
    }

    /// The point of this ID, if there is one.
    #[must_use]
    pub fn point(&self, id: &Id) -> Option<&SitePoint> {
        self.points.iter().find(|p| p.id == *id)
    }

    /// The lowest and highest elevations, `None` with no point.
    #[must_use]
    pub fn range(&self) -> Option<(Length, Length)> {
        let low = self.points.iter().map(|p| p.elevation.steps()).min()?;
        let high = self.points.iter().map(|p| p.elevation.steps()).max()?;
        Some((Length::from_steps(low), Length::from_steps(high)))
    }

    /// Its stored form: `[{"at":[x,y],"elevation":<length>,"id":<ID>}, ...]` in the points' order
    /// (FORMAT.md beside this crate).
    #[must_use]
    pub fn to_value(&self) -> Value {
        Value::Array(
            self.points
                .iter()
                .map(|p| {
                    let mut entry = Map::new();
                    entry.insert("at".to_owned(), json!([p.at.x, p.at.y]));
                    entry.insert(
                        "elevation".to_owned(),
                        Value::String(write_length(p.elevation)),
                    );
                    entry.insert("id".to_owned(), Value::String(p.id.as_str().to_owned()));
                    Value::Object(entry)
                })
                .collect(),
        )
    }

    /// Reads [`Points::to_value`]'s form; anything else is refused, never repaired.
    ///
    /// # Errors
    /// [`SiteError::Malformed`] for a value not in its one spelling; any refusal of
    /// [`Points::new`].
    pub fn from_value(value: &Value) -> Result<Self, SiteError> {
        let bad = || {
            SiteError::Malformed(
                "a site's points are a list of each point's place, elevation and ID".to_owned(),
            )
        };
        let list = value.as_array().ok_or_else(bad)?;
        let mut points = Vec::with_capacity(list.len());
        for entry in list {
            let at = entry.get("at").and_then(Value::as_array).ok_or_else(bad)?;
            let (Some(x), Some(y), 2) = (
                at.first().and_then(Value::as_i64),
                at.get(1).and_then(Value::as_i64),
                at.len(),
            ) else {
                return Err(bad());
            };
            let elevation = entry
                .get("elevation")
                .and_then(Value::as_str)
                .and_then(read_length)
                .ok_or_else(bad)?;
            let id = entry
                .get("id")
                .and_then(Value::as_str)
                .and_then(|text| Id::parse(text).ok())
                .ok_or_else(bad)?;
            points.push(SitePoint {
                id,
                at: Point { x, y },
                elevation,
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
