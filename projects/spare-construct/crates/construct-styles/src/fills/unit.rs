//! The two exact lengths a fill pattern is made of: a printed length on paper, and a real length
//! in the model.
//!
//! A drafting pattern's lengths are printed lengths, whole micrometres that may be below zero (an
//! origin or a shift can lie either side of nothing): the same size on paper at every view scale.
//! A model pattern's lengths are construct-params' [`Length`], whole grid steps of the kernel:
//! real lengths, laid on the face they cover. Both are stored as plain whole numbers in the one
//! unit their pattern's kind names (the stored form's key says which, see `FORMAT.md`), and each is
//! range-checked on the way in. No float is held or compared.

use crate::error::StyleError;
use construct_params::Length;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fmt::Debug;

/// The most a printed length may be, either way: one metre, as [`crate::Micrometres`].
pub const MOST_PAPER_MICROMETRES: i64 = 1_000_000;

/// The most a model length may be, either way: one kilometre, in grid steps.
pub const MOST_MODEL_STEPS: i64 = 1_000 * 1_000 * Length::STEPS_PER_MM;

/// A length a pattern is made of: one of the two kinds above.
pub trait FillLength: Copy + Debug + Eq + Serialize + DeserializeOwned {
    /// The length in its own whole units (micrometres, or grid steps).
    fn units(self) -> i64;

    /// A length of `units`, refused when it is more than the most either way.
    ///
    /// # Errors
    /// [`StyleError::BadFillLength`] outside the range.
    fn from_units(units: i64) -> Result<Self, StyleError>;
}

/// A printed length in whole micrometres, between minus one metre and one metre.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(try_from = "i64", into = "i64")]
pub struct PaperLength(i64);

impl FillLength for PaperLength {
    fn units(self) -> i64 {
        self.0
    }

    fn from_units(units: i64) -> Result<Self, StyleError> {
        if units.unsigned_abs() > MOST_PAPER_MICROMETRES.unsigned_abs() {
            return Err(StyleError::BadFillLength { units });
        }
        Ok(Self(units))
    }
}

impl TryFrom<i64> for PaperLength {
    type Error = StyleError;

    fn try_from(units: i64) -> Result<Self, StyleError> {
        Self::from_units(units)
    }
}

impl From<PaperLength> for i64 {
    fn from(length: PaperLength) -> i64 {
        length.0
    }
}

/// A real length in the model, between minus one kilometre and one kilometre.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(try_from = "i64", into = "i64")]
pub struct ModelLength(Length);

impl ModelLength {
    /// The length as construct-params holds it.
    #[must_use]
    pub fn length(self) -> Length {
        self.0
    }
}

impl FillLength for ModelLength {
    fn units(self) -> i64 {
        self.0.steps()
    }

    fn from_units(units: i64) -> Result<Self, StyleError> {
        if units.unsigned_abs() > MOST_MODEL_STEPS.unsigned_abs() {
            return Err(StyleError::BadFillLength { units });
        }
        Ok(Self(Length::from_steps(units)))
    }
}

impl TryFrom<i64> for ModelLength {
    type Error = StyleError;

    fn try_from(units: i64) -> Result<Self, StyleError> {
        Self::from_units(units)
    }
}

impl From<ModelLength> for i64 {
    fn from(length: ModelLength) -> i64 {
        length.0.steps()
    }
}
