//! A fill pattern: an ID, a name, a pen and its line families, of one of two kinds.
//!
//! - **Drafting** ([`FillKind::Drafting`]): fixed to the paper. Its lengths are printed
//!   micrometres ([`PaperLength`]), the same size on the sheet at every view scale: a hatch is as
//!   dense at 1:20 as at 1:200. For cut faces and filled regions. A drafting pattern with no
//!   family is the *solid fill*: the whole area in one colour.
//! - **Model** ([`FillKind::Model`]): fixed to the model. Its lengths are real lengths
//!   ([`ModelLength`], grid steps), laid on the face they cover, so a course of brick is 75 mm high
//!   at every scale, and the pattern moves and turns with the element it covers. For surfaces. A
//!   model pattern has at least one family.
//!
//! The pattern's `pen` is the model pen (a number in the project's pens) its lines print with.

use crate::error::StyleError;
use crate::fills::family::LineFamily;
use crate::fills::unit::{ModelLength, PaperLength};
use crate::units::check_name;
use serde::{Deserialize, Serialize};

/// The most families one pattern may have.
pub const MOST_FAMILIES: usize = 16;

/// A fill pattern's permanent number.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(transparent)]
pub struct FillId(pub u32);

/// Which kind of fill pattern: see the module header.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FillKind {
    /// Fixed to the paper, in printed micrometres.
    Drafting,
    /// Fixed to the model, in real lengths.
    Model,
}

impl FillKind {
    /// The key a kind is stored under, and spelt in commands and answers.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Drafting => "drafting",
            Self::Model => "model",
        }
    }

    /// The kind a key names.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "drafting" => Some(Self::Drafting),
            "model" => Some(Self::Model),
            _ => None,
        }
    }
}

/// A pattern's line families, in the unit of its kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FillBody {
    /// A drafting pattern's families (none: a solid fill).
    Drafting(Vec<LineFamily<PaperLength>>),
    /// A model pattern's families (at least one).
    Model(Vec<LineFamily<ModelLength>>),
}

/// A fill pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FillPattern {
    /// Its permanent number.
    pub id: FillId,
    /// The name people see, and the name a material's fill, a filled region and a view's rule
    /// refer to it by.
    pub name: String,
    /// The model pen its lines print with, by number.
    pub pen: u16,
    /// Its families.
    pub body: FillBody,
}

impl FillPattern {
    /// Its kind.
    #[must_use]
    pub fn kind(&self) -> FillKind {
        match self.body {
            FillBody::Drafting(_) => FillKind::Drafting,
            FillBody::Model(_) => FillKind::Model,
        }
    }

    /// Whether it is the solid fill: a drafting pattern of no line.
    #[must_use]
    pub fn is_solid(&self) -> bool {
        matches!(&self.body, FillBody::Drafting(families) if families.is_empty())
    }

    /// How many families it has.
    #[must_use]
    pub fn family_count(&self) -> usize {
        match &self.body {
            FillBody::Drafting(families) => families.len(),
            FillBody::Model(families) => families.len(),
        }
    }

    /// Checks the name, the pen number, the number of families and every family.
    ///
    /// # Errors
    /// A [`StyleError`] naming what is wrong.
    pub fn check(&self) -> Result<(), StyleError> {
        check_name(&self.name)?;
        if self.pen == 0 {
            return Err(StyleError::NoSuchPen { pen: 0 });
        }
        if self.family_count() > MOST_FAMILIES {
            return Err(StyleError::BadFillFamily(
                "too many families in a pattern".to_owned(),
            ));
        }
        match &self.body {
            FillBody::Drafting(families) => families.iter().try_for_each(LineFamily::check),
            FillBody::Model(families) => {
                if families.is_empty() {
                    return Err(StyleError::BadFillFamily(
                        "a model pattern needs at least one family of lines".to_owned(),
                    ));
                }
                families.iter().try_for_each(LineFamily::check)
            }
        }
    }
}

/// The stored spelling of a pattern: the key `drafting` or `model` holds its families.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    id: FillId,
    name: String,
    pen: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    drafting: Option<Vec<LineFamily<PaperLength>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<Vec<LineFamily<ModelLength>>>,
}

impl Serialize for FillPattern {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let (drafting, model) = match &self.body {
            FillBody::Drafting(families) => (Some(families.clone()), None),
            FillBody::Model(families) => (None, Some(families.clone())),
        };
        Raw {
            id: self.id,
            name: self.name.clone(),
            pen: self.pen,
            drafting,
            model,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for FillPattern {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = Raw::deserialize(deserializer)?;
        let body = match (raw.drafting, raw.model) {
            (Some(families), None) => FillBody::Drafting(families),
            (None, Some(families)) => FillBody::Model(families),
            _ => {
                return Err(serde::de::Error::custom(
                    "a fill pattern has its families under exactly one of `drafting` and `model`",
                ));
            }
        };
        let pattern = Self {
            id: raw.id,
            name: raw.name,
            pen: raw.pen,
            body,
        };
        pattern.check().map_err(serde::de::Error::custom)?;
        Ok(pattern)
    }
}
