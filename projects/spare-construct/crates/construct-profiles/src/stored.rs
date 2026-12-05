//! A profile as text, in one spelling (FORMAT.md beside this crate): what a profile's record holds
//! and what a member's recipe is handed. Only the shape and its sizes are written, each size under
//! its kind's field name in its kind's order; the outline is worked out again when the text is
//! read, so the two can never disagree. Nothing here names a kind.

use crate::error::ProfileError;
use crate::kind::{Field, Holds, Size};
use crate::kinds;
use crate::shape::{Profile, Shape};
use construct_params::{Length, Value};
use serde::Serialize;
use serde::ser::{SerializeMap, Serializer};
use serde_json::{Map, Value as Json};

/// The version of the text this crate writes. We may stop writing an old version; we never stop
/// reading it.
pub const FORMAT_VERSION: u32 = 1;

/// The text, field for field, in the order it is written.
#[derive(Serialize)]
struct Stored<'a> {
    version: u32,
    profile: Written<'a>,
}

/// A shape as it is written: its word under `shape`, then each size under its field's name, in
/// its kind's order; a length in construct-params' stored spelling, a ring of corners as `[u, v]`
/// pairs of them.
struct Written<'a>(&'a Shape);

impl Serialize for Written<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let sizes: Vec<(&str, &Size)> = self.0.sizes().collect();
        let mut map = serializer.serialize_map(Some(sizes.len().saturating_add(1)))?;
        map.serialize_entry("shape", self.0.word())?;
        for (name, size) in sizes {
            match size {
                Size::Length(length) => map.serialize_entry(name, &write(*length))?,
                Size::Corners(corners) => {
                    let pairs: Vec<[String; 2]> =
                        corners.iter().map(|&[u, v]| [write(u), write(v)]).collect();
                    map.serialize_entry(name, &pairs)?;
                }
            }
        }
        map.end()
    }
}

/// A length in construct-params' stored spelling (`length:<payload>`).
fn write(a: Length) -> String {
    Value::Length(a).stored()
}

/// A stored length, or the refusal naming what it is.
fn read(value: &Json, what: &str) -> Result<Length, ProfileError> {
    match value.as_str().and_then(Value::from_stored) {
        Some(Value::Length(length)) => Ok(length),
        _ => Err(ProfileError::Malformed(format!(
            "the {what} {value} is not a stored length"
        ))),
    }
}

/// One size as written for `field`.
fn read_size(value: &Json, field: &Field) -> Result<Size, ProfileError> {
    match field.holds {
        Holds::Length => Ok(Size::Length(read(value, field.name)?)),
        Holds::Corners => {
            let corners = value.as_array().ok_or_else(|| {
                ProfileError::Malformed(format!("the {} is not a list of corners", field.name))
            })?;
            corners
                .iter()
                .map(|corner| match corner.as_array().map(Vec::as_slice) {
                    Some([u, v]) => Ok([read(u, "corner")?, read(v, "corner")?]),
                    _ => Err(ProfileError::Malformed(format!(
                        "the corner {corner} is not a pair of stored lengths"
                    ))),
                })
                .collect::<Result<_, _>>()
                .map(Size::Corners)
        }
    }
}

/// The shape a written profile holds: its kind by its word, each of the kind's sizes by name.
fn read_shape(profile: &Map<String, Json>) -> Result<Shape, ProfileError> {
    let word = profile
        .get("shape")
        .and_then(Json::as_str)
        .ok_or_else(|| ProfileError::Malformed("the profile has no shape's word".to_owned()))?;
    let fields = kinds::fields(word).ok_or_else(|| ProfileError::UnknownShape(word.to_owned()))?;
    let sizes = fields
        .iter()
        .map(|field| {
            let value = profile.get(field.name).ok_or_else(|| {
                ProfileError::Malformed(format!("the {word} has no {}", field.name))
            })?;
            Ok((field.name, read_size(value, field)?))
        })
        .collect::<Result<Vec<_>, ProfileError>>()?;
    Shape::new(word, sizes)
}

impl Profile {
    /// Its text: compact JSON with the fields in a fixed order, so the same profile always gives
    /// the same bytes.
    ///
    /// # Errors
    /// [`ProfileError::Malformed`] only if the JSON writer fails, which it does not for this data.
    pub fn to_text(&self) -> Result<String, ProfileError> {
        let stored = Stored {
            version: FORMAT_VERSION,
            profile: Written(self.shape()),
        };
        serde_json::to_string(&stored).map_err(|e| ProfileError::Malformed(e.to_string()))
    }

    /// Reads the text [`Profile::to_text`] writes. Anything else is refused, never repaired: other
    /// spacing, field order, a field missing or added, a version this crate does not know, a shape
    /// no kind has, a person's outline not as it is kept, or sizes the checks refuse.
    ///
    /// # Errors
    /// [`ProfileError::Malformed`] for text not in its one spelling;
    /// [`ProfileError::UnknownShape`] for a shape no kind has; any refusal of [`Profile::new`].
    pub fn from_text(text: &str) -> Result<Profile, ProfileError> {
        let value: Json =
            serde_json::from_str(text).map_err(|e| ProfileError::Malformed(e.to_string()))?;
        let version = value
            .get("version")
            .and_then(Json::as_u64)
            .ok_or_else(|| ProfileError::Malformed("the text has no version".to_owned()))?;
        if version != u64::from(FORMAT_VERSION) {
            return Err(ProfileError::Malformed(format!(
                "version {version} is not one this crate reads"
            )));
        }
        let shape = value
            .get("profile")
            .and_then(Json::as_object)
            .ok_or_else(|| ProfileError::Malformed("the text holds no profile".to_owned()))?;
        let profile = Profile::new(read_shape(shape)?)?;
        if profile.to_text()? != text {
            return Err(ProfileError::Malformed(
                "the text is not in its one spelling".to_owned(),
            ));
        }
        Ok(profile)
    }
}
