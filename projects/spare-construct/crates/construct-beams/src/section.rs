//! A beam type's section: a solid rectangle of its own sizes, or one of the document's profiles
//! named by its ID (construct-profiles, job 14.1c), as a curtain wall type's mullion slot is. A
//! rectangle is checked as construct-profiles checks its rectangle (each size at least 1 mm, at
//! most 2 m, and an even number of grid steps, so the section centres on the grid), and is built
//! as that profile: every section reaches the builders as a construct-profiles [`Profile`].

use crate::error::BeamError;
use construct_model::geometry::Recipe;
use construct_params::{Length, Value};
use construct_profiles::{Profile, Shape, profile_in};
use kit_core::Id;
use serde_json::{Value as Json, json};

/// The rectangle's word in construct-profiles.
const RECTANGLE: &str = "rectangle";
/// The word a section names a document's profile by.
const PROFILE: &str = "profile";

/// What a beam type's section is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BeamSection {
    /// A solid rectangle, `width` across the beam and `depth` up.
    Rectangle {
        /// Across the beam.
        width: Length,
        /// Up the beam's section.
        depth: Length,
    },
    /// One of the document's profiles, by its ID: its `u` across the beam, its `v` up.
    Profile(Id),
}

fn stored_length(length: Length) -> String {
    Value::Length(length).stored()
}

/// A stored length in its one spelling.
pub(crate) fn read_length(text: &Json) -> Option<Length> {
    let text = text.as_str()?;
    match Value::from_stored(text)? {
        Value::Length(length) if Value::Length(length).stored() == text => Some(length),
        _ => None,
    }
}

impl BeamSection {
    /// A rectangle, checked as construct-profiles checks one.
    ///
    /// # Errors
    /// [`BeamError::Profile`] for a size construct-profiles refuses.
    pub fn rectangle(width: Length, depth: Length) -> Result<Self, BeamError> {
        rectangle_profile(width, depth)?;
        Ok(Self::Rectangle { width, depth })
    }

    /// The section as a type's text holds it: `{"shape":"rectangle","width":..,"depth":..}` or
    /// `{"shape":"profile","profile":<id>}`.
    #[must_use]
    pub fn to_value(&self) -> Json {
        match self {
            Self::Rectangle { width, depth } => json!({
                "shape": RECTANGLE,
                "width": stored_length(*width),
                "depth": stored_length(*depth),
            }),
            Self::Profile(id) => json!({ "shape": PROFILE, "profile": id.as_str() }),
        }
    }

    /// The section a type's text holds, strictly.
    ///
    /// # Errors
    /// [`BeamError::Malformed`] for anything [`BeamSection::to_value`] does not write; a
    /// rectangle's sizes' refusals.
    pub fn from_value(value: &Json) -> Result<Self, BeamError> {
        let bad = |why: &str| BeamError::Malformed(format!("the section {why}"));
        let object = value.as_object().ok_or_else(|| bad("is not an object"))?;
        let section = match object.get("shape").and_then(Json::as_str) {
            Some(RECTANGLE) => {
                let length = |key: &str| {
                    object
                        .get(key)
                        .and_then(read_length)
                        .ok_or_else(|| bad(&format!("has no stored {key}")))
                };
                Self::rectangle(length("width")?, length("depth")?)?
            }
            Some(PROFILE) => {
                let id = object
                    .get(PROFILE)
                    .and_then(Json::as_str)
                    .and_then(|text| Id::parse(text).ok())
                    .ok_or_else(|| bad("names no profile ID"))?;
                Self::Profile(id)
            }
            _ => return Err(bad("is neither a rectangle nor a profile")),
        };
        if section.to_value() != *value {
            return Err(bad("is not in its one spelling"));
        }
        Ok(section)
    }

    /// The profile it names, if it names one: what a beam's recipe reads from the document.
    #[must_use]
    pub fn named(&self) -> Option<&Id> {
        match self {
            Self::Rectangle { .. } => None,
            Self::Profile(id) => Some(id),
        }
    }

    /// The section as a profile: a rectangle's own, or the named one as `recipe` was handed it
    /// (construct-profiles' [`profile_in`]).
    ///
    /// # Errors
    /// [`BeamError::Profile`] for a profile the recipe was not handed (the document lacks it) or
    /// whose text does not read.
    pub fn profile(&self, recipe: &Recipe) -> Result<Profile, BeamError> {
        match self {
            Self::Rectangle { width, depth } => rectangle_profile(*width, *depth),
            Self::Profile(id) => Ok(profile_in(recipe, id)?),
        }
    }
}

/// A solid rectangle `width` by `depth` as construct-profiles draws it.
///
/// # Errors
/// [`BeamError::Profile`] for a size construct-profiles refuses.
pub fn rectangle_profile(width: Length, depth: Length) -> Result<Profile, BeamError> {
    let shape = Shape::of_lengths(RECTANGLE, &[("width", width), ("depth", depth)])?;
    Ok(Profile::new(shape)?)
}
