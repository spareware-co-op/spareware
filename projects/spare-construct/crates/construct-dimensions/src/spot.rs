//! One spot (CON-A9-F1-P2, job 14.12): a spot elevation or a spot coordinate in a view, standing
//! on a floor, a roof or a stair (its host) at a point of the plan, written as an element record
//! of the spot dimensions' category and read back strictly (FORMAT.md beside this crate).
//!
//! A spot holds no value. What it reads is worked out each time it is asked ([`Spot::read`]) from
//! its host's top face as it is now ([`Heights::top`]) and, for an elevation, the level it is read
//! from ([`Heights::level`]), or for a coordinate, the document's survey point
//! ([`crate::SurveyPoint`]). So a spot follows its host when the host is raised, sloped or
//! reshaped, its level when the level moves, and the survey point when that moves, and is never
//! out of date. A host that is gone, a point over no part of it or a level that is gone gives a
//! [`Warning`] naming it: an elevation then has no value, never a wrong number; a coordinate keeps
//! its north and east, which its point in plan still gives truly, and carries the warning.
//!
//! - An elevation is the height of the host's top over the point, above the project's zero (the
//!   project datum, the zero every level's elevation is measured from) or above a level, as the
//!   spot says: `+3150 mm`, `-200 mm`, `0 mm`. Its words are the exact height rounded once, to the
//!   places the person's units show, a half to the even one (construct-params' rule for every
//!   shown value), and carry the sign of the number shown: a height that rounds to nothing shows
//!   `0 mm` from either side. Where it stands in a section is the nearest step to the height, a
//!   half up ([`Height`]), and the reading says whether that step is the true height.
//! - A coordinate is the point's north and east from the survey point (`N 1000 mm`, `E 2000 mm`),
//!   and the height of the host's top there, which places it in a section or an elevation. Its
//!   words are each rounded once, as an elevation's, from the value as the survey point works it
//!   out (exactly, or within 2^-72 of a step, [`crate::trig::turned`]).

#![allow(
    clippy::arithmetic_side_effects,
    reason = "big integers and fractions cannot overflow; every conversion back is checked"
)]

use crate::error::DimensionError;
use crate::exact::Frac;
use crate::surface::{Top, nearest};
use crate::survey::{Coordinates, SurveyPoint};
use crate::text::display;
use crate::warning::{OUT_OF_RANGE, Severity, Warning};
use construct_categories::SPOT_DIMENSIONS;
use construct_grids::{LIMIT, Point};
use construct_model::element::{Element, Placement};
use construct_model::geometry::Recipe;
use construct_params::{Kind, Length, Units, Value};
use kit_core::Id;
use num_bigint::BigInt;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::num::NonZeroI128;

/// The `kind` of a spot elevation's record, and its recipe's operation.
pub const ELEVATION_KIND: &str = "spot.elevation";
/// The `kind` of a spot coordinate's record, and its recipe's operation.
pub const COORDINATE_KIND: &str = "spot.coordinate";
/// The view the spot is in, an ID.
pub const SPOT_VIEW_KEY: &str = "@spot.view";
/// The floor, roof or stair it stands on, an ID.
pub const HOST_KEY: &str = "@spot.host";
/// Its point's `x` in plan, a stored length.
pub const SPOT_X_KEY: &str = "@spot.x";
/// Its point's `y` in plan, a stored length.
pub const SPOT_Y_KEY: &str = "@spot.y";
/// On an elevation read from a level: the level's ID. None: read from the project datum.
pub const SPOT_LEVEL_KEY: &str = "@spot.level";

/// The kind of a warning about a host that is not there or cannot be read.
pub const HOST_MISSING: &str = "spot.host_missing";
/// The kind of a warning about a point that is over no part of the host.
pub const OFF_HOST: &str = "spot.off_host";
/// The kind of a warning about a level an elevation is read from that is not there.
pub const LEVEL_MISSING: &str = "spot.level_missing";

const CATEGORY_KEY: &str = "@category";

/// What a spot reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpotKind {
    /// The height of its host's top at its point.
    Elevation,
    /// Its point's north and east from the survey point.
    Coordinate,
}

impl SpotKind {
    /// The key it is named by in commands and listings.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Elevation => "elevation",
            Self::Coordinate => "coordinate",
        }
    }

    /// The kind of its records.
    #[must_use]
    pub const fn record_kind(self) -> &'static str {
        match self {
            Self::Elevation => ELEVATION_KIND,
            Self::Coordinate => COORDINATE_KIND,
        }
    }

    /// The name its records carry.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Elevation => "Spot elevation",
            Self::Coordinate => "Spot coordinate",
        }
    }

    /// The kind a record of `kind` is; `None` for any other.
    #[must_use]
    pub fn of_record_kind(kind: &str) -> Option<Self> {
        [Self::Elevation, Self::Coordinate]
            .into_iter()
            .find(|k| k.record_kind() == kind)
    }
}

/// What an elevation is read from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Base {
    /// The project datum: the project's zero, which every level's elevation is measured from.
    Datum,
    /// A level, by ID.
    Level(Id),
}

/// The recipe of a spot's record. It builds no shape.
#[must_use]
pub fn spot_recipe(kind: SpotKind) -> Recipe {
    Recipe::construct(kind.record_kind(), BTreeMap::new())
}

/// Whether a record is a spot's or the survey point's: an annotation of the spot dimensions with
/// no shape.
#[must_use]
pub fn is_spot_record(record: &Element) -> bool {
    SpotKind::of_record_kind(&record.kind).is_some() || record.kind == crate::survey::SURVEY_KIND
}

fn within(length: Length) -> bool {
    length.steps().unsigned_abs() <= LIMIT.steps().unsigned_abs()
}

fn point_in_grid(at: Point) -> Result<Point, DimensionError> {
    if within(at.x) && within(at.y) {
        Ok(at)
    } else {
        Err(DimensionError::OutOfRange(
            "a spot's point is beyond the kernel's grid".to_owned(),
        ))
    }
}

/// What a spot asks of the model, behind a trait of ours: construct-api's `cloud::spots` answers
/// from the document's records, the tests from a table.
pub trait Heights {
    /// The top face of the floor, roof or stair `host`.
    ///
    /// # Errors
    /// A whole sentence saying why there is none: no such element, not a floor, roof or stair, or
    /// one that cannot be read now.
    fn top(&self, host: &Id) -> Result<Top, String>;

    /// The elevation of the level `level`, above the project's zero.
    ///
    /// # Errors
    /// A whole sentence saying why there is none.
    fn level(&self, level: &Id) -> Result<Length, String>;
}

/// A spot: its ID, its view, what it reads, its host and its point.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spot {
    id: Id,
    view: Id,
    kind: SpotKind,
    host: Id,
    at: Point,
    base: Base,
}

impl Spot {
    /// A spot elevation of `host`'s top at `at`, read from `base`.
    ///
    /// # Errors
    /// [`DimensionError::OutOfRange`] for a point beyond the kernel's grid.
    pub fn elevation(
        id: Id,
        view: Id,
        host: Id,
        at: Point,
        base: Base,
    ) -> Result<Self, DimensionError> {
        Ok(Self {
            id,
            view,
            kind: SpotKind::Elevation,
            host,
            at: point_in_grid(at)?,
            base,
        })
    }

    /// A spot coordinate of the point `at` on `host`.
    ///
    /// # Errors
    /// [`DimensionError::OutOfRange`] for a point beyond the kernel's grid.
    pub fn coordinate(id: Id, view: Id, host: Id, at: Point) -> Result<Self, DimensionError> {
        Ok(Self {
            id,
            view,
            kind: SpotKind::Coordinate,
            host,
            at: point_in_grid(at)?,
            base: Base::Datum,
        })
    }

    /// Its permanent ID.
    #[must_use]
    pub fn id(&self) -> &Id {
        &self.id
    }

    /// The view it is in.
    #[must_use]
    pub fn view(&self) -> &Id {
        &self.view
    }

    /// What it reads.
    #[must_use]
    pub fn kind(&self) -> SpotKind {
        self.kind
    }

    /// The floor, roof or stair it stands on.
    #[must_use]
    pub fn host(&self) -> &Id {
        &self.host
    }

    /// Its point in plan.
    #[must_use]
    pub fn at(&self) -> Point {
        self.at
    }

    /// What an elevation is read from (a coordinate's is always the datum).
    #[must_use]
    pub fn base(&self) -> &Base {
        &self.base
    }

    /// The spot moved to another point of the plan.
    ///
    /// # Errors
    /// [`DimensionError::OutOfRange`] for a point beyond the kernel's grid.
    pub fn with_point(mut self, at: Point) -> Result<Self, DimensionError> {
        self.at = point_in_grid(at)?;
        Ok(self)
    }

    /// The elevation read from another base.
    ///
    /// # Errors
    /// [`DimensionError::WrongLayout`] for a spot coordinate, which reads no level.
    pub fn with_base(mut self, base: Base) -> Result<Self, DimensionError> {
        if self.kind != SpotKind::Elevation {
            return Err(DimensionError::WrongLayout(
                "A spot coordinate reads north and east, not a height from a level.".to_owned(),
            ));
        }
        self.base = base;
        Ok(self)
    }

    /// What the spot reads now: the height of its host's top at its point and the value its kind
    /// shows, or the warnings that say why there is none.
    #[must_use]
    pub fn read(&self, heights: &dyn Heights, survey: &SurveyPoint) -> Reading {
        let mut reading = Reading {
            height: None,
            value: None,
            warnings: Vec::new(),
        };
        let p = [self.at.x.steps(), self.at.y.steps()];
        let top = match heights.top(&self.host) {
            Ok(top) => {
                let height = top.height_at(p);
                if height.is_none() {
                    reading.warn(
                        OFF_HOST,
                        self,
                        &self.host,
                        format!(
                            "{} {}: its point is over no part of {}.",
                            self.kind.name(),
                            self.id,
                            self.host
                        ),
                    );
                }
                height
            }
            Err(why) => {
                reading.warn(
                    HOST_MISSING,
                    self,
                    &self.host,
                    format!("{} {}: {why}", self.kind.name(), self.id),
                );
                None
            }
        };
        if let Some(height) = &top {
            match Height::of(height) {
                Some(found) => reading.height = Some(found),
                None => reading.out_of_range(self, "its height does not fit a length"),
            }
        }
        match self.kind {
            SpotKind::Elevation => self.read_elevation(heights, top.as_ref(), &mut reading),
            SpotKind::Coordinate => match survey.coordinates(self.at) {
                Ok(found) => reading.value = Some(Shown::Coordinates(found)),
                Err(e) => reading.out_of_range(self, &e.to_string()),
            },
        }
        reading
    }

    fn read_elevation(&self, heights: &dyn Heights, top: Option<&Frac>, reading: &mut Reading) {
        let from = match &self.base {
            Base::Datum => Frac::from_integer(0.into()),
            Base::Level(level) => match heights.level(level) {
                Ok(elevation) => Frac::from_integer(elevation.steps().into()),
                Err(why) => {
                    reading.warn(
                        LEVEL_MISSING,
                        self,
                        level,
                        format!("{} {}: {why}", self.kind.name(), self.id),
                    );
                    return;
                }
            },
        };
        let Some(top) = top else {
            return;
        };
        match Height::of(&(top - from)) {
            Some(found) => reading.value = Some(Shown::Elevation(found)),
            None => reading.out_of_range(self, "its elevation does not fit a length"),
        }
    }

    /// The spot as an element record of `document` (FORMAT.md beside this crate).
    #[must_use]
    pub fn to_record(&self, document: &Id) -> Element {
        let mut props = BTreeMap::new();
        props.insert(CATEGORY_KEY.to_owned(), SPOT_DIMENSIONS.0.to_string());
        props.insert(SPOT_VIEW_KEY.to_owned(), self.view.to_string());
        props.insert(HOST_KEY.to_owned(), self.host.to_string());
        props.insert(SPOT_X_KEY.to_owned(), Value::Length(self.at.x).stored());
        props.insert(SPOT_Y_KEY.to_owned(), Value::Length(self.at.y).stored());
        if let Base::Level(level) = &self.base {
            props.insert(SPOT_LEVEL_KEY.to_owned(), level.to_string());
        }
        Element {
            id: self.id.clone(),
            document: document.clone(),
            kind: self.kind.record_kind().to_owned(),
            name: self.kind.name().to_owned(),
            level: 0,
            placement: Placement { x: 0, y: 0, z: 0 },
            recipe: spot_recipe(self.kind),
            props,
            references: Vec::new(),
        }
    }

    /// Reads a spot from its record; anything [`Spot::to_record`] would not write is refused,
    /// never repaired.
    ///
    /// # Errors
    /// [`DimensionError::Malformed`], naming the record.
    pub fn from_record(record: &Element) -> Result<Self, DimensionError> {
        let malformed =
            |why: &str| DimensionError::Malformed(format!("The spot record {} {why}.", record.id));
        let kind = SpotKind::of_record_kind(&record.kind)
            .ok_or_else(|| malformed("is not of a spot's kind"))?;
        let id_of = |key: &str| -> Result<Id, DimensionError> {
            record
                .props
                .get(key)
                .and_then(|text| Id::parse(text).ok())
                .ok_or_else(|| malformed(&format!("holds no {key} ID")))
        };
        let length = |key: &str| -> Result<Length, DimensionError> {
            match record
                .props
                .get(key)
                .and_then(|text| Value::from_stored(text))
            {
                Some(Value::Length(length)) => Ok(length),
                _ => Err(malformed(&format!("holds no {key} length"))),
            }
        };
        let at = Point::new(length(SPOT_X_KEY)?, length(SPOT_Y_KEY)?);
        let (view, host) = (id_of(SPOT_VIEW_KEY)?, id_of(HOST_KEY)?);
        let made = match kind {
            SpotKind::Elevation => {
                let base = match record.props.get(SPOT_LEVEL_KEY) {
                    None => Base::Datum,
                    Some(_) => Base::Level(id_of(SPOT_LEVEL_KEY)?),
                };
                Self::elevation(record.id.clone(), view, host, at, base)
            }
            SpotKind::Coordinate => Self::coordinate(record.id.clone(), view, host, at),
        };
        let spot = made.map_err(|e| malformed(&e.to_string()))?;
        if spot.to_record(&record.document) != *record {
            return Err(malformed("is not as a spot record is written"));
        }
        Ok(spot)
    }
}

/// A height read off a face: the nearest step to it, whether that is the true height, and the true
/// height itself, which an elevation's words are rounded from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Height {
    /// The nearest step to it, a half up.
    pub length: Length,
    /// Whether it is that step exactly.
    pub exact: bool,
    value: Frac,
}

impl Height {
    fn of(value: &Frac) -> Option<Self> {
        Some(Self {
            length: Length::from_steps(nearest(value)?),
            exact: value.is_integer(),
            value: value.clone(),
        })
    }
}

/// The length the words of `value` (in steps) show in `units`: the value rounded once, from itself,
/// to the places the units show a length to, a half to the even one (construct-params' rule for
/// every shown value). Every value a unit shows at its places is a whole number of steps
/// (construct-params' `Unit::max_places`), so [`display`] shows this length as it is and rounds
/// nothing again, and its sign is the sign of the words. `what` names the value in a refusal.
///
/// # Errors
/// [`DimensionError::Unshowable`] for units that show no length, or a value that does not fit.
fn shown_in(value: &Frac, units: &Units, what: &str) -> Result<Length, DimensionError> {
    let unshowable =
        |why: &str| DimensionError::Unshowable(format!("{what} cannot be shown: {why}."));
    let format = units
        .format(Kind::Length)
        .ok_or_else(|| unshowable("the units show no length"))?;
    let (per, over) = format
        .unit
        .factor()
        .ok_or_else(|| unshowable("its unit is not a length's"))?;
    // One unit is `per / over` steps, neither of them zero for a length's unit (a zero is refused
    // here, never divided by; a sign would not change the rounding, which is the same either way
    // from zero); one place of the number shown is a tenth of that for each place.
    let (Some(per), Some(over)) = (NonZeroI128::new(per), NonZeroI128::new(over)) else {
        return Err(unshowable("its unit is not a length's"));
    };
    let (per, over) = (BigInt::from(per.get()), BigInt::from(over.get()));
    let place = Frac::new(per, over * BigInt::from(10).pow(u32::from(format.places)));
    let steps = Frac::from_integer(nearest_even(&(value / &place))) * place;
    if !steps.is_integer() {
        return Err(unshowable("its unit's places are finer than a step"));
    }
    i64::try_from(&steps.to_integer())
        .map(Length::from_steps)
        .map_err(|_| unshowable("it does not fit a length"))
}

/// `value` to the nearest whole number, a half to the even one.
fn nearest_even(value: &Frac) -> BigInt {
    let down = value.floor().to_integer();
    let rest = value - Frac::from_integer(down.clone());
    let up = match rest.cmp(&Frac::new(BigInt::from(1), BigInt::from(2))) {
        Ordering::Less => false,
        Ordering::Greater => true,
        Ordering::Equal => &down % BigInt::from(2) != BigInt::from(0),
    };
    if up { down + 1 } else { down }
}

/// What a spot shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    /// An elevation: the height above its base.
    Elevation(Height),
    /// A coordinate: north and east.
    Coordinates(Coordinates),
}

/// What a spot reads now ([`Spot::read`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    /// The height of its host's top over its point, above the project's zero: where it sits in a
    /// section or an elevation. `None` when there is no host there to read.
    pub height: Option<Height>,
    /// What it shows; `None` when something it needs is not there (the warnings say what). A
    /// coordinate needs only its point and the survey point, so it keeps its north and east when
    /// its host is gone or no longer under it.
    pub value: Option<Shown>,
    /// What it cannot read, each naming the spot and what is missing (its elements: the spot, then
    /// the host or the level): an elevation then has no value; a coordinate keeps its north and
    /// east and carries the warning.
    pub warnings: Vec<Warning>,
}

impl Reading {
    fn warn(&mut self, kind: &'static str, spot: &Spot, about: &Id, words: String) {
        self.warnings.push(Warning {
            kind,
            severity: Severity::Warning,
            elements: vec![spot.id.clone(), about.clone()],
            words,
        });
    }

    fn out_of_range(&mut self, spot: &Spot, why: &str) {
        self.warnings.push(Warning {
            kind: OUT_OF_RANGE,
            severity: Severity::Warning,
            elements: vec![spot.id.clone()],
            words: format!("{} {}: {why}.", spot.kind.name(), spot.id),
        });
    }

    /// The words it shows, in the person's units, each its value rounded once to the units'
    /// places: an elevation as `+3150 mm`, with a sign before every number shown but zero (so a
    /// height that rounds to nothing shows `0 mm` from either side); a coordinate as `N 1000 mm`
    /// and `E 2000 mm`. Empty when it has no value.
    ///
    /// # Errors
    /// [`DimensionError::Unshowable`] for a value the units cannot show.
    pub fn text(&self, units: &Units) -> Result<Vec<String>, DimensionError> {
        Ok(match &self.value {
            None => Vec::new(),
            Some(Shown::Elevation(height)) => {
                let shown = shown_in(&height.value, units, "A height")?;
                let words = display(shown, units)?;
                vec![if shown.steps() > 0 {
                    format!("+{words}")
                } else {
                    words
                }]
            }
            Some(Shown::Coordinates(found)) => {
                let [north, east] = &found.worked;
                let part = |value: &Frac| display(shown_in(value, units, "A coordinate")?, units);
                vec![format!("N {}", part(north)?), format!("E {}", part(east)?)]
            }
        })
    }

    /// Whether the value it shows is a whole number of steps, so an elevation's height, or a
    /// coordinate's north and east, are that value; else they are the nearest step to it (a
    /// coordinate's, to it as worked out, within 2^-72 of a step). Its words are rounded once from
    /// the value either way.
    #[must_use]
    pub fn exact(&self) -> bool {
        match &self.value {
            None => false,
            Some(Shown::Elevation(height)) => height.exact,
            Some(Shown::Coordinates(found)) => found.exact,
        }
    }
}
