//! What a beam type holds, as text in one spelling (FORMAT.md beside this crate): its section and
//! its material. The text is kept in the type's system block under the owner tag [`OWNER`];
//! construct-types stores it untouched and never reads inside it. The pattern is a column type's:
//! compact JSON, fields in a fixed order, lengths in construct-params' stored spelling, read
//! strictly.

use crate::error::BeamError;
use crate::section::BeamSection;
use construct_materials::MaterialId;
use construct_params::{Length, Value};
use kit_core::Id;
use serde::{Deserialize, Serialize};

/// The owner tag of a beam type's system block.
pub const OWNER: &str = "beam";
/// The version of the text this crate writes.
pub const FORMAT_VERSION: u32 = 1;

/// What a beam type holds: the section its beams are swept from, and what they are made of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BeamSpec {
    /// The section.
    pub section: BeamSection,
    /// The material, construct-materials' ID.
    pub material: MaterialId,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    version: u32,
    section: StoredSection,
    material: MaterialId,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "lowercase", deny_unknown_fields)]
enum StoredSection {
    Rectangle { width: String, depth: String },
    Profile { profile: String },
}

fn read_length(text: &str, what: &str) -> Result<Length, BeamError> {
    match Value::from_stored(text) {
        Some(Value::Length(length)) => Ok(length),
        _ => Err(BeamError::Malformed(format!(
            "the {what} {text:?} is not a stored length"
        ))),
    }
}

impl BeamSpec {
    /// The text a type's block holds.
    ///
    /// # Errors
    /// [`BeamError::Malformed`] only if the JSON writer fails, which it does not for this data.
    pub fn to_text(&self) -> Result<String, BeamError> {
        let section = match &self.section {
            BeamSection::Rectangle { width, depth } => StoredSection::Rectangle {
                width: Value::Length(*width).stored(),
                depth: Value::Length(*depth).stored(),
            },
            BeamSection::Profile(id) => StoredSection::Profile {
                profile: id.to_string(),
            },
        };
        let stored = Stored {
            version: FORMAT_VERSION,
            section,
            material: self.material.clone(),
        };
        serde_json::to_string(&stored).map_err(|e| BeamError::Malformed(e.to_string()))
    }

    /// Reads a type's text, strictly: any other spelling of the same data is refused.
    ///
    /// # Errors
    /// [`BeamError::Malformed`] for text that is not as [`BeamSpec::to_text`] writes it, a
    /// version this crate does not read, a length that is not stored text or a profile that is
    /// not an ID; a rectangle's sizes' refusals ([`BeamSection::rectangle`]).
    pub fn from_text(text: &str) -> Result<Self, BeamError> {
        let stored: Stored =
            serde_json::from_str(text).map_err(|e| BeamError::Malformed(e.to_string()))?;
        if stored.version != FORMAT_VERSION {
            return Err(BeamError::Malformed(format!(
                "version {} is not one this crate reads",
                stored.version
            )));
        }
        let section = match stored.section {
            StoredSection::Rectangle { width, depth } => BeamSection::rectangle(
                read_length(&width, "width")?,
                read_length(&depth, "depth")?,
            )?,
            StoredSection::Profile { profile } => {
                BeamSection::Profile(Id::parse(&profile).map_err(|_| {
                    BeamError::Malformed(format!("the profile {profile:?} is not an ID"))
                })?)
            }
        };
        let read = Self {
            section,
            material: stored.material,
        };
        if read.to_text()? != text {
            return Err(BeamError::Malformed(
                "the text is not in its one spelling".to_owned(),
            ));
        }
        Ok(read)
    }
}
