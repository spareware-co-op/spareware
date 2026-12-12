//! The survey point: where the model meets the coordinates of the land it is built on, which a spot
//! coordinate reads its north and east from (CON-A9-F1-P2, job 14.12).
//!
//! It is one record of a document ([`SURVEY_ID`]), of the spot dimensions' category: a point of the
//! model in plan (its place), the north and east coordinates that point has on the land, and the
//! angle from the project's north (the plan's `+y`) to true north, anticlockwise. A document with
//! no such record reads as having [`SurveyPoint::origin`]: at the model's origin, north and east
//! zero, true north along `+y`, so a spot coordinate reads the plan's own `y` and `x` until a
//! person sets the survey point. Moving it (`spot.survey`) changes what every spot coordinate
//! reads, and no spot's record.
//!
//! [`SurveyPoint::coordinates`] works a point's north and east out: the point's offset from the
//! place, turned clockwise by the angle (true north's frame), added to the place's coordinates. A
//! whole number of quarter turns is exact; at any other angle they are worked out to within 2^-72
//! of a step of the true values ([`crate::trig::turned`]) and kept so, unrounded: a spot's words
//! round them once, to the places the person's units show, and [`Coordinates`] also gives the
//! nearest step to each. [`SurveyPoint::place_of`] goes the other way, from a survey's north and
//! east to the nearest point of the plan (job 14.16: a site's points read from a survey file).
//!
//! Not here, with its place kept: the project base point, the coordinate systems of a country
//! (NZTM2000 and others, CON-A2-F3-P3) and the vertical datum (NZVD2016, CON-A2-F3-P4). They are
//! one more key each on this record, read here; the survey point's height on the datum is the
//! piece that ties a spot elevation's project datum to NZVD2016.

use crate::error::DimensionError;
use crate::exact::Frac;
use crate::surface::nearest;
use crate::trig::{FULL_TURN, turned};
use construct_categories::SPOT_DIMENSIONS;
use construct_grids::{LIMIT, Point};
use construct_model::element::{Element, Placement};
use construct_model::geometry::Recipe;
use construct_params::{Angle, Length, Value};
use kit_core::Id;
use std::collections::BTreeMap;

/// The `kind` of the survey point's record, and its recipe's operation.
pub const SURVEY_KIND: &str = "spot.survey";
/// The name its record carries.
pub const SURVEY_NAME: &str = "Survey point";
/// The one ID of a document's survey point.
pub const SURVEY_ID: &str = "survey-point";
/// Its place's `x` in plan, a stored length.
pub const SURVEY_X_KEY: &str = "@survey.x";
/// Its place's `y` in plan, a stored length.
pub const SURVEY_Y_KEY: &str = "@survey.y";
/// The north coordinate of its place, a stored length.
pub const NORTH_KEY: &str = "@survey.north";
/// The east coordinate of its place, a stored length.
pub const EAST_KEY: &str = "@survey.east";
/// The angle from the project's north to true north, anticlockwise, a stored angle from 0 up to a
/// full turn.
pub const ANGLE_KEY: &str = "@survey.angle";

const CATEGORY_KEY: &str = "@category";

/// The recipe of the survey point's record. It builds no shape.
#[must_use]
pub fn survey_recipe() -> Recipe {
    Recipe::construct(SURVEY_KIND, BTreeMap::new())
}

/// The ID of a document's survey point.
///
/// # Errors
/// Never for the fixed ID; checked all the same.
pub fn survey_id() -> Result<Id, DimensionError> {
    Id::parse(SURVEY_ID).map_err(|e| DimensionError::Malformed(e.to_string()))
}

fn within(length: Length) -> bool {
    length.steps().unsigned_abs() <= LIMIT.steps().unsigned_abs()
}

/// A point's coordinates on the land.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coordinates {
    /// How far north of the land's origin it is, the nearest step to it (a half up).
    pub north: Length,
    /// How far east, the nearest step to it (a half up).
    pub east: Length,
    /// Whether both are whole steps, so `north` and `east` are the true values.
    pub exact: bool,
    /// North and east in steps as worked out, before any rounding: exactly, or within 2^-72 of a
    /// step ([`crate::trig::turned`]). What a spot's words are rounded from, once.
    pub(crate) worked: [Frac; 2],
}

/// Where the model meets the land's coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SurveyPoint {
    at: Point,
    north: Length,
    east: Length,
    angle: Angle,
}

impl SurveyPoint {
    /// The survey point a document has until a person sets one: at the model's origin, north and
    /// east zero, true north along the plan's `+y`.
    #[must_use]
    pub const fn origin() -> Self {
        Self {
            at: Point::new(Length::from_steps(0), Length::from_steps(0)),
            north: Length::from_steps(0),
            east: Length::from_steps(0),
            angle: Angle::from_units(0),
        }
    }

    /// The survey point at `at` in plan, whose coordinates there are `north` and `east`, with true
    /// north `angle` anticlockwise from the plan's `+y` (any angle; it is kept within one turn).
    ///
    /// # Errors
    /// [`DimensionError::OutOfRange`] for a place beyond the kernel's grid. North and east may be
    /// as large as a [`Length`] holds: a country's coordinates are millions of metres.
    pub fn new(
        at: Point,
        north: Length,
        east: Length,
        angle: Angle,
    ) -> Result<Self, DimensionError> {
        if !within(at.x) || !within(at.y) {
            return Err(DimensionError::OutOfRange(
                "the survey point's place is beyond the kernel's grid".to_owned(),
            ));
        }
        Ok(Self {
            at,
            north,
            east,
            angle: Angle::from_units(angle.units().rem_euclid(FULL_TURN)),
        })
    }

    /// Its place in plan.
    #[must_use]
    pub fn at(&self) -> Point {
        self.at
    }

    /// The north coordinate of its place.
    #[must_use]
    pub fn north(&self) -> Length {
        self.north
    }

    /// The east coordinate of its place.
    #[must_use]
    pub fn east(&self) -> Length {
        self.east
    }

    /// The angle from the plan's `+y` to true north, anticlockwise, within one turn.
    #[must_use]
    pub fn angle(&self) -> Angle {
        self.angle
    }

    /// The coordinates of the point `p` of the plan.
    ///
    /// # Errors
    /// [`DimensionError::OutOfRange`] for a point beyond the kernel's grid, or coordinates past
    /// what a [`Length`] holds.
    pub fn coordinates(&self, p: Point) -> Result<Coordinates, DimensionError> {
        let too_far = || {
            DimensionError::OutOfRange(
                "the point's coordinates are past what a length holds".to_owned(),
            )
        };
        if !within(p.x) || !within(p.y) {
            return Err(DimensionError::OutOfRange(
                "the point is beyond the kernel's grid".to_owned(),
            ));
        }
        let offset = [
            p.x.steps()
                .checked_sub(self.at.x.steps())
                .ok_or_else(too_far)?,
            p.y.steps()
                .checked_sub(self.at.y.steps())
                .ok_or_else(too_far)?,
        ];
        // True north is the plan's `+y` turned anticlockwise by the angle, so the offset in true
        // north's frame is the offset turned clockwise by it.
        let back = FULL_TURN
            .checked_sub(self.angle.units())
            .ok_or_else(too_far)?;
        let base = [self.east.steps(), self.north.steps()];
        let ([east, north], exact) = turned(base, offset, back).ok_or_else(too_far)?;
        let step = |value: &Frac| nearest(value).map(Length::from_steps).ok_or_else(too_far);
        Ok(Coordinates {
            north: step(&north)?,
            east: step(&east)?,
            exact,
            worked: [north, east],
        })
    }

    /// The point of the plan whose coordinates on the land are `north` and `east`: their offset
    /// from the place's coordinates, turned anticlockwise by the angle (from true north's frame
    /// back to the plan's), added to the place, each part the nearest step (a half up), with
    /// whether both are whole steps, so the point is the true one. It undoes
    /// [`SurveyPoint::coordinates`]: a whole number of quarter turns is exact, and at any other
    /// angle the point is the nearest step to one worked out within 2^-72 of a step of the true
    /// one ([`crate::trig::turned`]).
    ///
    /// # Errors
    /// [`DimensionError::OutOfRange`] when that point is beyond the kernel's grid.
    pub fn place_of(&self, north: Length, east: Length) -> Result<(Point, bool), DimensionError> {
        let beyond = || {
            DimensionError::OutOfRange(
                "the coordinates' point is beyond the kernel's grid".to_owned(),
            )
        };
        let offset = [
            east.steps()
                .checked_sub(self.east.steps())
                .ok_or_else(beyond)?,
            north
                .steps()
                .checked_sub(self.north.steps())
                .ok_or_else(beyond)?,
        ];
        let from = [self.at.x.steps(), self.at.y.steps()];
        let ([x, y], exact) = turned(from, offset, self.angle.units()).ok_or_else(beyond)?;
        let step = |value: &Frac| {
            nearest(value)
                .map(Length::from_steps)
                .filter(|length| within(*length))
                .ok_or_else(beyond)
        };
        Ok((Point::new(step(&x)?, step(&y)?), exact))
    }

    /// The survey point as the element record of `document` (FORMAT.md beside this crate).
    #[must_use]
    pub fn to_record(&self, id: &Id, document: &Id) -> Element {
        let mut props = BTreeMap::new();
        props.insert(CATEGORY_KEY.to_owned(), SPOT_DIMENSIONS.0.to_string());
        for (key, length) in [
            (SURVEY_X_KEY, self.at.x),
            (SURVEY_Y_KEY, self.at.y),
            (NORTH_KEY, self.north),
            (EAST_KEY, self.east),
        ] {
            props.insert(key.to_owned(), Value::Length(length).stored());
        }
        props.insert(ANGLE_KEY.to_owned(), Value::Angle(self.angle).stored());
        Element {
            id: id.clone(),
            document: document.clone(),
            kind: SURVEY_KIND.to_owned(),
            name: SURVEY_NAME.to_owned(),
            level: 0,
            placement: Placement { x: 0, y: 0, z: 0 },
            recipe: survey_recipe(),
            props,
            references: Vec::new(),
        }
    }

    /// Reads the survey point from its record; anything [`SurveyPoint::to_record`] would not write
    /// is refused, never repaired.
    ///
    /// # Errors
    /// [`DimensionError::Malformed`], naming the record.
    pub fn from_record(record: &Element) -> Result<Self, DimensionError> {
        let malformed = |why: &str| {
            DimensionError::Malformed(format!("The survey point record {} {why}.", record.id))
        };
        if record.id.as_str() != SURVEY_ID {
            return Err(malformed("is not the document's one survey point"));
        }
        let value = |key: &str| -> Result<Value, DimensionError> {
            record
                .props
                .get(key)
                .and_then(|text| Value::from_stored(text))
                .ok_or_else(|| malformed(&format!("holds no {key}")))
        };
        let length = |key: &str| -> Result<Length, DimensionError> {
            match value(key)? {
                Value::Length(length) => Ok(length),
                _ => Err(malformed(&format!("holds {key} that is not a length"))),
            }
        };
        let Value::Angle(angle) = value(ANGLE_KEY)? else {
            return Err(malformed(&format!(
                "holds {ANGLE_KEY} that is not an angle"
            )));
        };
        let survey = Self::new(
            Point::new(length(SURVEY_X_KEY)?, length(SURVEY_Y_KEY)?),
            length(NORTH_KEY)?,
            length(EAST_KEY)?,
            angle,
        )
        .map_err(|e| malformed(&e.to_string()))?;
        if survey.to_record(&record.id, &record.document) != *record {
            return Err(malformed("is not as a survey point record is written"));
        }
        Ok(survey)
    }
}
