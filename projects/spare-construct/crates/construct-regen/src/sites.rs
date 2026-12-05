//! A site's tiles filled for building (job 14.16, CON-A17-F1-P1). A site is one record that holds
//! its settings and outline, records that each hold the points of one cell, and one tile record
//! for each cell its ground reaches into; only the tiles have a shape. A tile is filled from its
//! site's record and the points of its own cell and as many cells round it as its ground needs
//! (construct-site's `fill`, which says which cells to read next until it has enough), read as
//! the document stands `at` that state, so a builder reads no document and a tile's work does not
//! grow with the site.
//!
//! What it promises:
//! - [`filled`]: the tile's recipe as the builder takes it, or `BadSite` in construct-site's
//!   words: a tile whose site is not in the document, a site or points record that does not read
//!   strictly, or a tile its ground does not reach. A cell with no points record holds no point.
//!   Reading ends: construct-site never asks for no cell nor for one read already.
//! - [`read`]: what a tile reads, so that a change to any of it builds the tile again: its site's
//!   record and the points of its own cell and the eight round it whether it was filled or not,
//!   and every points record a filled tile was worked from, missing ones too.
//! - [`is_part`]: a site's own record and its cells' points, whose tiles the regenerator builds
//!   again once the whole entry that changed them is in.
//!
//! Depends on construct-site and the parameters module's reads. Nothing here is interim.

use crate::parameters::{At, read_at};
use construct_model::element::Element;
use construct_model::geometry::{GeometryError, Recipe};
use construct_site::{
    Cell, Fill, POINTS_KIND, Points, SITE_KIND, SiteError, fill, filled_reads, points_of,
    site_of_record, tile_of, tile_reads,
};
use kit_core::Id;
use kit_store::{Reader, StoreError};
use std::collections::BTreeMap;

/// Whether `element` is a site's own record or the points of one of its cells: read by its tiles,
/// which are built again once the entry that changed it is in.
#[must_use]
pub fn is_part(element: &Element) -> bool {
    element.kind == SITE_KIND || element.kind == POINTS_KIND
}

/// Whether `recipe` is a site's tile (any version), filled or not.
#[must_use]
pub fn is_tile(recipe: &Recipe) -> bool {
    construct_site::is_tile_recipe(recipe)
}

/// A refusal, in construct-site's words, under `BadSite`.
fn bad(message: String) -> GeometryError {
    GeometryError {
        code: "BadSite".to_owned(),
        message,
    }
}

/// The tile `recipe` as the builder takes it, as the module header says.
///
/// # Errors
/// A [`StoreError`] when the store fails. The inner error is `BadSite`, as the module header says.
pub async fn filled<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    recipe: &Recipe,
    at: At,
) -> Result<Result<Recipe, GeometryError>, StoreError> {
    let refused = |why: SiteError| bad(why.to_string());
    let site_id = match tile_of(recipe) {
        Ok((site_id, _)) => site_id,
        Err(why) => return Ok(Err(refused(why))),
    };
    let site = match read_at(reader, project, document, SITE_KIND, &site_id, at).await? {
        None => return Ok(Err(bad(format!("site {site_id} is not in this document")))),
        Some(record) => match site_of_record(&record) {
            Ok(site) => site,
            Err(why) => return Ok(Err(refused(why))),
        },
    };
    let width = site.cell().steps();
    let mut loaded: BTreeMap<Cell, Points> = BTreeMap::new();
    loop {
        let cells = match fill(recipe, &site_id, &site, &loaded) {
            Ok(Fill::Built(full)) => return Ok(Ok(full)),
            Ok(Fill::Need(cells)) => cells,
            Err(why) => return Ok(Err(refused(why))),
        };
        for (cell, id) in cells {
            let points = match read_at(reader, project, document, POINTS_KIND, &id, at).await? {
                None => Points::default(),
                Some(record) => match points_of(&record, &site_id, width, cell) {
                    Ok(points) => points,
                    Err(why) => return Ok(Err(refused(why))),
                },
            };
            loaded.insert(cell, points);
        }
    }
}

/// What the tile of `recipe` reads, its filled recipe `filled` when it was filled, as the module
/// header says; nothing for a recipe that is not a tile's.
#[must_use]
pub fn read(recipe: &Recipe, filled: Option<&Recipe>) -> Vec<String> {
    let mut out = tile_reads(recipe);
    if let Some(full) = filled {
        out.extend(filled_reads(full));
    }
    out
}
