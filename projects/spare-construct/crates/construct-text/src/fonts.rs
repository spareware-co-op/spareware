//! Font metrics from real font files: [`Fonts`] answers [`FontMetrics`] over the families it is
//! given, using the shared text engine (`engine-text`) to read them. A style's font name picks the
//! family (ASCII case aside), its bold and italic the face. The numbers are the engine's: whole
//! thousandths of the size, advances with pair kerning, rounded up.
//!
//! Which files exist is the caller's (the server bundles Roboto); nothing here holds a font.
//! Simple Latin text only for now: the engine's own header says what shaping is still to come.

use crate::error::TextError;
use crate::metrics::{Face, FontMetrics};
use engine_text::Family;

/// The families a caller has, measuring text in them.
#[derive(Clone, Debug, Default)]
pub struct Fonts<'a> {
    families: Vec<Family<'a>>,
}

impl<'a> Fonts<'a> {
    /// These families, in the order the caller offers them.
    #[must_use]
    pub fn new(families: Vec<Family<'a>>) -> Self {
        Self { families }
    }

    fn face(&self, face: &Face<'_>) -> Result<&engine_text::Font<'a>, TextError> {
        self.families
            .iter()
            .find(|family| family.name().eq_ignore_ascii_case(face.font))
            .map(|family| family.face(face.bold, face.italic))
            .ok_or_else(|| {
                TextError::Metrics(format!(
                    "The font {} isn't one this server has: it has {}.",
                    face.font,
                    self.names().join(", ")
                ))
            })
    }
}

impl FontMetrics for Fonts<'_> {
    fn advance(&self, face: &Face<'_>, text: &str) -> Result<u64, TextError> {
        self.face(face)?
            .advance_thousandths(text)
            .map_err(|e| TextError::Metrics(e.to_string()))
    }

    fn line_height(&self, face: &Face<'_>) -> Result<u64, TextError> {
        self.face(face)?
            .line_height_thousandths()
            .map_err(|e| TextError::Metrics(e.to_string()))
    }

    fn names(&self) -> Vec<String> {
        self.families
            .iter()
            .map(|family| family.name().to_owned())
            .collect()
    }
}
