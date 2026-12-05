//! A site's recipe filled for building (job 14.16, CON-A17-F1-P1): its ground, outline, bottom and
//! contour lines worked out from its own points by construct-site's `filled`, which reads no other
//! record, so a site's `reads` row lists nothing of it. A refusal keeps construct-site's words
//! under the code `BadSite`.
//!
//! Depends on construct-site and construct-model. Nothing here is interim.

use construct_model::geometry::{GeometryError, Recipe};

/// Whether `recipe` is a site's (any version).
#[must_use]
pub fn is_site(recipe: &Recipe) -> bool {
    construct_site::is_site_recipe(recipe)
}

/// A site's recipe as the builder takes it (construct-site's `filled`).
///
/// # Errors
/// `BadSite`, in construct-site's words, for a recipe it refuses.
pub fn filled(recipe: &Recipe) -> Result<Recipe, GeometryError> {
    construct_site::filled(recipe).map_err(|why| GeometryError {
        code: "BadSite".to_owned(),
        message: why.to_string(),
    })
}
