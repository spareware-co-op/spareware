//! A wall type's layers, core and wrapping as text, in one spelling (FORMAT.md beside this crate).
//! The text is kept in the type's system block under the owner tag [`OWNER`]; construct-types
//! stores it untouched and never reads inside it. Version 1 holds the layers and the core; version
//! 2 (job 6.1) adds the wrapping at free ends and at inserts. A type that wraps nothing is written
//! as version 1, so every type made before version 2 keeps its bytes; both are read for ever.

use crate::assembly::{Assembly, Side};
use crate::error::WallError;
use crate::layer::{Extends, Function, Layer};
use crate::length;
use crate::vertical::{self, Edge, Region, Rise, SAMPLE};
use crate::wrap::{AtEnds, AtInserts, Wrapping};
use construct_materials::MaterialId;
use construct_params::Length;
use serde::{Deserialize, Serialize};

/// The owner tag of a wall type's system block.
pub const OWNER: &str = "wall";

/// The newest version of the text this crate writes: 2 for a type that wraps, 1 for one that
/// does not. We may stop writing an old version; we never stop reading it.
pub const FORMAT_VERSION: u32 = 2;

/// The text, field for field, in the order it is written. `wrap` is version 2's only.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    version: u32,
    core: StoredCore,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wrap: Option<StoredWrap>,
    layers: Vec<StoredLayer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    vertical: Option<StoredVertical>,
}

/// A type's vertical structure (job 28.35): its Sample Height where it is not 6000 mm, its
/// cut-off height where it is not half its Sample Height, and its regions where its layers change
/// up its height.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredVertical {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sample: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cutoff: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    regions: Vec<StoredRegion>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredRegion {
    layer: usize,
    across: [String; 2],
    up: [StoredRise; 2],
    #[serde(default, skip_serializing_if = "Extends::is_none")]
    extends: Extends,
}

/// A rise: `{"base":<length>}` up from the wall's base, `{"top":<length>}` down from its top.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum StoredRise {
    Base(String),
    Top(String),
}

impl StoredRise {
    fn of(rise: Rise) -> Self {
        match rise.from {
            Edge::Base => Self::Base(length::write(rise.by)),
            Edge::Top => Self::Top(length::write(rise.by)),
        }
    }

    fn read(&self, what: &str) -> Result<Rise, WallError> {
        let (from, text) = match self {
            Self::Base(text) => (Edge::Base, text),
            Self::Top(text) => (Edge::Top, text),
        };
        let by = length::read(text).ok_or_else(|| {
            WallError::Malformed(format!("{what} {text:?} is not a stored length"))
        })?;
        Ok(Rise { from, by })
    }
}

/// A stored length named `what`, or the refusal saying so.
fn stored_length(text: &str, what: &str) -> Result<Length, WallError> {
    length::read(text)
        .ok_or_else(|| WallError::Malformed(format!("{what} {text:?} is not a stored length")))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredWrap {
    ends: AtEnds,
    inserts: AtInserts,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredCore {
    exterior: usize,
    interior: usize,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredLayer {
    function: Function,
    /// construct-params' stored spelling of a length: `length:<payload>`.
    thickness: String,
    material: MaterialId,
    wraps: bool,
    /// Written only where it is not the function's, so a record from before it reads and writes
    /// back the same bytes; `0` stands for none (a membrane's, or a layer left with none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    priority: Option<u8>,
    /// Written only when on, so a record from before it reads and writes back the same bytes.
    #[serde(default, skip_serializing_if = "is_off")]
    structural: bool,
    /// Written only when on, as `structural`.
    #[serde(default, skip_serializing_if = "is_off")]
    variable: bool,
    /// Written only where it extends past the wall's top or base (`top`, `bottom`, `both`).
    #[serde(default, skip_serializing_if = "Extends::is_none")]
    extends: Extends,
}

/// Whether a flag is off, and so left out of the text (serde's `skip_serializing_if` takes a
/// reference).
#[allow(clippy::trivially_copy_pass_by_ref)]
const fn is_off(flag: &bool) -> bool {
    !*flag
}

impl Assembly {
    /// Its text: compact JSON with the fields in a fixed order, so the same layers and core
    /// always give the same bytes.
    ///
    /// # Errors
    /// [`WallError::Malformed`] only if the JSON writer fails, which it does not for this data.
    pub fn to_text(&self) -> Result<String, WallError> {
        let wrapping = self.wrap();
        let wrap = (!wrapping.is_none()).then_some(StoredWrap {
            ends: wrapping.ends,
            inserts: wrapping.inserts,
        });
        let stored = Stored {
            version: if wrap.is_some() { FORMAT_VERSION } else { 1 },
            core: StoredCore {
                exterior: self.boundary(Side::Exterior),
                interior: self.boundary(Side::Interior),
            },
            wrap,
            layers: self
                .layers()
                .iter()
                .map(|layer| StoredLayer {
                    function: layer.function,
                    thickness: length::write(layer.thickness),
                    material: layer.material.clone(),
                    wraps: layer.wraps,
                    priority: (layer.priority != layer.function.priority())
                        .then_some(layer.priority.unwrap_or(0)),
                    structural: layer.structural,
                    variable: layer.variable,
                    extends: layer.extends,
                })
                .collect(),
            vertical: (self.sample() != SAMPLE
                || self.cutoff() != vertical::half(self.sample())
                || !self.regions().is_empty())
            .then(|| StoredVertical {
                sample: (self.sample() != SAMPLE).then(|| length::write(self.sample())),
                cutoff: (self.cutoff() != vertical::half(self.sample()))
                    .then(|| length::write(self.cutoff())),
                regions: self
                    .regions()
                    .iter()
                    .map(|region| StoredRegion {
                        layer: region.layer,
                        across: region.across.map(length::write),
                        up: region.up.map(StoredRise::of),
                        extends: region.extends,
                    })
                    .collect(),
            }),
        };
        serde_json::to_string(&stored).map_err(|error| WallError::Malformed(error.to_string()))
    }

    /// Reads the text [`Assembly::to_text`] writes. Anything else is refused, never repaired:
    /// other spacing, field order, a field missing or added, a version this crate does not
    /// know, or layers and a core that [`Assembly::new`] refuses.
    ///
    /// # Errors
    /// [`WallError::Malformed`] for text that is not this form in its one spelling; any refusal
    /// of [`Assembly::new`] for a form that is well spelt but not a valid wall type.
    pub fn from_text(text: &str) -> Result<Self, WallError> {
        let stored: Stored =
            serde_json::from_str(text).map_err(|error| WallError::Malformed(error.to_string()))?;
        let wrapping = match (stored.version, &stored.wrap) {
            (1, None) => Wrapping::default(),
            (2, Some(wrap)) => Wrapping {
                ends: wrap.ends,
                inserts: wrap.inserts,
            },
            (1, Some(_)) => {
                return Err(WallError::Malformed(
                    "version 1 holds no wrap: a type that wraps is version 2".to_owned(),
                ));
            }
            (2, None) => {
                return Err(WallError::Malformed(
                    "version 2 holds a wrap, and it has none".to_owned(),
                ));
            }
            (version, _) => {
                return Err(WallError::Malformed(format!(
                    "version {version} is not one this crate reads"
                )));
            }
        };
        let mut layers = Vec::with_capacity(stored.layers.len());
        for (at, layer) in stored.layers.into_iter().enumerate() {
            let thickness = length::read(&layer.thickness).ok_or_else(|| {
                WallError::Malformed(format!(
                    "layer {at}'s thickness {:?} is not a stored length",
                    layer.thickness
                ))
            })?;
            layers.push(
                Layer::new(layer.function, thickness, layer.material, layer.wraps)
                    .with_priority(match layer.priority {
                        None => layer.function.priority(),
                        Some(0) => None,
                        Some(own) => Some(own),
                    })
                    .with_structural(layer.structural)
                    .with_variable(layer.variable)
                    .with_extends(layer.extends),
            );
        }
        let mut assembly =
            Self::new(layers, stored.core.exterior, stored.core.interior)?.with_wrapping(wrapping);
        if let Some(vertical) = &stored.vertical {
            if let Some(sample) = &vertical.sample {
                assembly = assembly.with_sample(stored_length(sample, "the Sample Height")?)?;
            }
            let cutoff = match &vertical.cutoff {
                Some(cutoff) => stored_length(cutoff, "the cut-off height")?,
                None => vertical::half(assembly.sample()),
            };
            assembly = assembly.with_cutoff(cutoff)?;
            let mut regions = Vec::with_capacity(vertical.regions.len());
            for (at, region) in vertical.regions.iter().enumerate() {
                let what = format!("region {at}'s");
                let [near, far] = &region.across;
                let [bottom, top] = &region.up;
                regions.push(Region {
                    layer: region.layer,
                    across: [
                        stored_length(near, &format!("{what} depth"))?,
                        stored_length(far, &format!("{what} depth"))?,
                    ],
                    up: [
                        bottom.read(&format!("{what} bottom"))?,
                        top.read(&format!("{what} top"))?,
                    ],
                    extends: region.extends,
                });
            }
            assembly = assembly.with_regions(regions)?;
        }
        if assembly.to_text()? != text {
            return Err(WallError::Malformed(
                "the text is not in its one spelling".to_owned(),
            ));
        }
        Ok(assembly)
    }
}
