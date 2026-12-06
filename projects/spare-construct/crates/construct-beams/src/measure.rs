//! What a beam reads back, worked out each time from its line as cut back, its section and its
//! type's material, and never stored: length, area, volume and mass, and the same as read-only
//! parameters a page shows and a schedule lists.
//!
//! - **Length**: end to end once cut back (the length the beam is cut to), to the nearest grid
//!   step ([`crate::Line::length`]).
//! - **Area**: the section's, exactly (construct-profiles' outline area); a round profile's is its
//!   polygon's, construct-profiles' interim.
//! - **Volume**: the area times the length ([`Area::checked_mul`]), exact in cubic steps for that
//!   length: a sloping beam's section square to it is the profile's, so its volume is the same.
//! - **Mass**: construct-materials' one function ([`Materials::mass_grams`]) on the volume of
//!   the type's material; known only when the library has the material.
//! - **Read-only parameters** ([`read_only`]): the same four as parameter definitions with fixed
//!   IDs ([`LENGTH`], [`AREA`], [`VOLUME`], [`MASS`]), held by the instance and never stored.
//!   Mass is a number of kilograms (three places, so exact to the gram), as a column's is.

use crate::error::BeamError;
use crate::sweep::Line;
use construct_materials::{MaterialId, Materials};
use construct_params::{Area, Decimal, Definition, Holder, Kind, Length, Value, Volume};
use construct_profiles::Profile;
use kit_core::Id;

/// The read-only parameter that holds a beam's length, once cut back.
pub const LENGTH: &str = "beam.length";
/// The read-only parameter that holds a beam's section area.
pub const AREA: &str = "beam.area";
/// The read-only parameter that holds a beam's volume.
pub const VOLUME: &str = "beam.volume";
/// The read-only parameter that holds a beam's mass, in kilograms.
pub const MASS: &str = "beam.mass";

/// What a beam measures.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quantities {
    /// End to end, once cut back.
    pub length: Length,
    /// Its section's area.
    pub area: Area,
    /// Its volume.
    pub volume: Volume,
    /// Its mass in grams, when its material is in the library.
    pub mass_grams: Option<u64>,
}

/// A beam's quantities, from its `line` as cut back, its section's `profile`, its `material` and
/// the material `library`.
///
/// # Errors
/// The line's refusals ([`Line::check`]); [`BeamError::Profile`] for an area past what one holds;
/// [`BeamError::OutOfRange`] for a product that does not fit; the library's refusal of a mass.
pub fn quantities(
    line: &Line,
    profile: &Profile,
    material: &MaterialId,
    library: &Materials,
) -> Result<Quantities, BeamError> {
    line.check()?;
    let length = line.length()?;
    let area = profile.outline().area()?;
    let volume = area.checked_mul(length).ok_or(BeamError::OutOfRange)?;
    let mass_grams = match library.get(material) {
        Some(_) => Some(library.mass_grams(material, volume)?),
        None => None,
    };
    Ok(Quantities {
        length,
        area,
        volume,
        mass_grams,
    })
}

fn fixed(text: &str) -> Result<Id, BeamError> {
    Id::parse(text).map_err(|_| BeamError::Malformed(format!("{text:?} is not an ID")))
}

/// The four read-only parameters of a beam: its length, section area, volume and mass (a number
/// of kilograms; none when the material is not in the library).
///
/// # Errors
/// [`BeamError::Malformed`] only if a fixed ID is refused, which it is not.
pub fn read_only(q: &Quantities) -> Result<Vec<(Definition, Option<Value>)>, BeamError> {
    let define = |id: &str, name: &str, kind: Kind| {
        Definition::new(fixed(id)?, name, kind, Holder::Instance)
            .map_err(|e| BeamError::Malformed(e.to_string()))
    };
    let kilograms = match q.mass_grams {
        Some(grams) => Some(Value::number(Decimal::new(
            i64::try_from(grams).map_err(|_| BeamError::OutOfRange)?,
            3,
        ))),
        None => None,
    };
    Ok(vec![
        (
            define(LENGTH, "Cut length", Kind::Length)?,
            Some(Value::Length(q.length)),
        ),
        (
            define(AREA, "Section area", Kind::Area)?,
            Some(Value::Area(q.area)),
        ),
        (
            define(VOLUME, "Volume", Kind::Volume)?,
            Some(Value::Volume(q.volume)),
        ),
        (define(MASS, "Mass (kg)", Kind::Number)?, kilograms),
    ])
}
