//! The project's fill patterns, as a page lists them (job 8.8): each pattern's number, name, kind,
//! whether the project made it, how many families of lines it has, and a swatch of it as it prints.
//!
//! The table is construct-styles' `FillPatternTable`. Interim, as the pens and the line patterns
//! are: a document stores none of its own yet, so every document has the standard set (`default_metric`);
//! the job that stores a project's own through the log replaces that one line in [`Service::fill_patterns`].
//! The swatch is construct-drawing's ([`construct_drawing::swatch`]), written by the same code a
//! drawing is, so a swatch is what the pattern prints.

use crate::service::{Refusal, Service};
use construct_api::cloud::Target;
use construct_drawing::swatch::swatch;
use construct_styles::{Colour, FillPatternTable, LineStyles};
use kit_core::Id;
use kit_store::{FileStore, Kv};
use serde::Serialize;

/// The colour a swatch is drawn in: a mid grey, readable on the page's light and dark grounds.
const SWATCH_COLOUR: Colour = Colour(120, 120, 120);

/// Checks the standard fill patterns as the server starts: every standard file was read, and each
/// pattern's pen is one of the default pens. A server that would draw with a set missing a pattern
/// does not start, and says which file and why, rather than draw without it.
///
/// # Errors
///
/// The refusal of [`FillPatternTable::check`], in words.
pub fn check_standard() -> Result<(), String> {
    FillPatternTable::default_metric()
        .check(&LineStyles::default_metric().model_pens)
        .map_err(|why| why.to_string())
}

/// One fill pattern, as a page lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FillView {
    /// Its permanent number.
    pub id: u32,
    /// Its name: what a material's fill, a filled region and a view's rule name it by.
    pub name: String,
    /// `drafting` (fixed to the paper) or `model` (fixed to the model, in real lengths).
    pub kind: &'static str,
    /// Whether the project made it, as against the standard set.
    pub own: bool,
    /// Whether it is the solid fill: no lines, the whole area in one colour.
    pub solid: bool,
    /// How many families of parallel lines it has.
    pub families: usize,
    /// Its swatch, an SVG document.
    pub swatch: String,
}

/// Every pattern of `fills`, the standard set first, then the project's own, each in order of ID.
///
/// # Errors
///
/// What the swatch refuses, in words, for the first pattern it cannot draw.
pub fn listing(fills: &FillPatternTable, lines: &LineStyles) -> Result<Vec<FillView>, String> {
    fills
        .iter()
        .map(|pattern| {
            Ok(FillView {
                id: pattern.id.0,
                name: pattern.name.clone(),
                kind: pattern.kind().key(),
                own: fills.own().iter().any(|own| own.id == pattern.id),
                solid: pattern.is_solid(),
                families: pattern.family_count(),
                swatch: swatch(pattern, lines, SWATCH_COLOUR)
                    .map_err(|why| format!("fill pattern {:?}: {why}", pattern.name))?,
            })
        })
        .collect()
}

impl<K: Kv, F: FileStore> Service<K, F> {
    /// The fill patterns of a model's project, with their swatches. Read as of the log's head.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when this person may not read the model; [`Refusal::Bad`] when a swatch
    /// cannot be drawn, saying why.
    pub async fn fill_patterns(
        &self,
        person: &Id,
        project: &Id,
        model: &Id,
    ) -> Result<Vec<FillView>, Refusal> {
        self.require(person, "model.read", Target::Model(project, model))
            .await?;
        listing(
            &FillPatternTable::default_metric(),
            &LineStyles::default_metric(),
        )
        .map_err(Refusal::Bad)
    }
}
