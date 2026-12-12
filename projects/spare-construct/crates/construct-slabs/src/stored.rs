//! A floor type's layers as text, in one spelling (FORMAT.md beside this crate). The text is kept
//! in the type's system block under the owner tag [`OWNER`]; construct-types stores it untouched
//! and never reads inside it. The pattern is a wall type's (construct-walls' FORMAT.md): compact
//! JSON, fields in a fixed order, lengths in construct-params' stored spelling, read strictly.
//!
//! A type with a variable layer (job 14.15, [`Layers::with_variable`]) is written as version
//! [`VARIABLE_VERSION`], that layer carrying `"variable":true` after its material; a type without
//! one is written as version [`FORMAT_VERSION`], byte for byte as before, so an older reader
//! refuses a variable layer by its version rather than building it as a plain one.

use crate::error::SlabError;
use crate::layers::{FloorLayer, Function, Layers};
use construct_materials::MaterialId;
use construct_params::{Length, Value};
use serde::{Deserialize, Serialize};

/// The owner tag of a floor type's system block.
pub const OWNER: &str = "floor";

/// The version of the text this crate writes for a type without a variable layer. We may stop
/// writing an old version; we never stop reading it.
pub const FORMAT_VERSION: u32 = 1;

/// The version of the text this crate writes for a type with a variable layer (job 14.15).
pub const VARIABLE_VERSION: u32 = 2;

/// The version of the text this crate writes for a type whose core is not the one it has unless
/// it says otherwise ([`Layers::core_is_structural`]): `"core":[top,bottom]` after the version,
/// with a variable layer or none. Older text has the structural core.
pub const CORE_VERSION: u32 = 3;

/// The version of the text this crate writes for a type whose layer flags are not the ones it
/// has unless it says otherwise (piece A300): a layer that wraps, or a structural material layer
/// that is not the core's first structure layer, or none. Every layer then says its flags
/// (`"wraps":true`, `"structural":true` where on), with an own core or not, a variable layer or
/// none. Older text has no layer that wraps and the structural layer the core gives.
pub const FLAGS_VERSION: u32 = 4;

/// The text, field for field, in the order it is written.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    version: u32,
    /// Written only in [`CORE_VERSION`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    core: Option<[usize; 2]>,
    layers: Vec<StoredLayer>,
}

/// Whether a flag is off, so it is not written.
#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if hands the field by reference"
)]
fn off(flag: &bool) -> bool {
    !*flag
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredLayer {
    function: Function,
    /// construct-params' stored spelling of a length: `length:<payload>`.
    thickness: String,
    material: MaterialId,
    /// Written only on the variable layer, as `true`.
    #[serde(default, skip_serializing_if = "off")]
    variable: bool,
    /// Written only in [`FLAGS_VERSION`], on a layer that wraps, as `true`.
    #[serde(default, skip_serializing_if = "off")]
    wraps: bool,
    /// Written only in [`FLAGS_VERSION`], on the layer giving the structural material, as `true`.
    #[serde(default, skip_serializing_if = "off")]
    structural: bool,
}

/// A length in construct-params' stored spelling.
pub(crate) fn write_length(length: Length) -> String {
    Value::Length(length).stored()
}

/// A length from construct-params' stored spelling; `None` for anything else.
pub(crate) fn read_length(text: &str) -> Option<Length> {
    match Value::from_stored(text)? {
        Value::Length(length) => Some(length),
        _ => None,
    }
}

impl Layers {
    /// Its text: compact JSON with the fields in a fixed order, so the same layers always give
    /// the same bytes.
    ///
    /// # Errors
    /// [`SlabError::Malformed`] only if the JSON writer fails, which it does not for this data.
    pub fn to_text(&self) -> Result<String, SlabError> {
        let own_core = !self.core_is_structural();
        let flags = !self.structural_is_default() || self.layers().iter().any(|layer| layer.wraps);
        let stored = Stored {
            version: if flags {
                FLAGS_VERSION
            } else if own_core {
                CORE_VERSION
            } else if self.variable().is_some() {
                VARIABLE_VERSION
            } else {
                FORMAT_VERSION
            },
            core: own_core.then(|| self.core()),
            layers: self
                .layers()
                .iter()
                .enumerate()
                .map(|(at, layer)| StoredLayer {
                    function: layer.function,
                    thickness: write_length(layer.thickness),
                    material: layer.material.clone(),
                    variable: self.variable() == Some(at),
                    wraps: layer.wraps,
                    structural: flags && self.structural() == Some(at),
                })
                .collect(),
        };
        serde_json::to_string(&stored).map_err(|error| SlabError::Malformed(error.to_string()))
    }

    /// Reads the text [`Layers::to_text`] writes. Anything else is refused, never repaired: other
    /// spacing, field order, a field missing or added, a version this crate does not know, a
    /// variable layer in version 1, none or two in version 2, two in version 3, a core in versions
    /// 1 and 2 or none in 3, or layers that [`Layers::new`], [`Layers::with_variable`] or
    /// [`Layers::with_core`] refuses.
    ///
    /// # Errors
    /// [`SlabError::Malformed`] for text that is not this form in its one spelling; any refusal
    /// of [`Layers::new`] and [`Layers::with_variable`] for a form that is well spelt but not a
    /// valid floor type.
    pub fn from_text(text: &str) -> Result<Self, SlabError> {
        let stored: Stored =
            serde_json::from_str(text).map_err(|error| SlabError::Malformed(error.to_string()))?;
        if ![FORMAT_VERSION, VARIABLE_VERSION, CORE_VERSION, FLAGS_VERSION].contains(&stored.version) {
            return Err(SlabError::Malformed(format!(
                "version {} is not one this crate reads",
                stored.version
            )));
        }
        let flagged: Vec<usize> = stored
            .layers
            .iter()
            .enumerate()
            .filter(|(_, layer)| layer.variable)
            .map(|(at, _)| at)
            .collect();
        let variable = match (stored.version, flagged.as_slice()) {
            (FORMAT_VERSION | CORE_VERSION | FLAGS_VERSION, []) => None,
            (VARIABLE_VERSION | CORE_VERSION | FLAGS_VERSION, [one]) => Some(*one),
            _ => {
                return Err(SlabError::Malformed(format!(
                    "version {} has {} variable layers: version {FORMAT_VERSION} has none, \
                     version {VARIABLE_VERSION} one and versions {CORE_VERSION} and {FLAGS_VERSION} at most one",
                    stored.version,
                    flagged.len()
                )));
            }
        };
        let core = match (stored.version, stored.core) {
            (CORE_VERSION, Some(core)) => Some(core),
            (FLAGS_VERSION, core) => core,
            (FORMAT_VERSION | VARIABLE_VERSION, None) => None,
            _ => {
                return Err(SlabError::Malformed(format!(
                    "version {} {} a core: only versions {CORE_VERSION} and {FLAGS_VERSION} have one",
                    stored.version,
                    if stored.core.is_some() {
                        "has"
                    } else {
                        "lacks"
                    }
                )));
            }
        };
        let structural: Vec<usize> = stored
            .layers
            .iter()
            .enumerate()
            .filter(|(_, layer)| layer.structural)
            .map(|(at, _)| at)
            .collect();
        let structural = match structural.as_slice() {
            [] => None,
            [one] => Some(*one),
            _ => {
                return Err(SlabError::Malformed(format!(
                    "{} layers give the structural material; one at most may",
                    structural.len()
                )));
            }
        };
        let mut layers = Vec::with_capacity(stored.layers.len());
        for (at, layer) in stored.layers.into_iter().enumerate() {
            let thickness = read_length(&layer.thickness).ok_or_else(|| {
                SlabError::Malformed(format!(
                    "layer {at}'s thickness {:?} is not a stored length",
                    layer.thickness
                ))
            })?;
            layers.push(FloorLayer::new(layer.function, thickness, layer.material).with_wraps(layer.wraps));
        }
        let mut read = Self::new(layers)?.with_variable(variable)?;
        if let Some([top, bottom]) = core {
            read = read.with_core(top, bottom)?;
        }
        // Version 4 names its structural layer, or none; older text has the one the core gives
        // (a flag there is refused below, as not in its one spelling).
        if stored.version == FLAGS_VERSION {
            read = read.with_structural(structural)?;
        }
        if read.to_text()? != text {
            return Err(SlabError::Malformed(
                "the text is not in its one spelling".to_owned(),
            ));
        }
        Ok(read)
    }
}
