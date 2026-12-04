//! How a curtain wall's recipe is filled with its corners with the curtain walls that meet it (job
//! 14.1c, piece A126; construct-curtain's `corner` module). The regenerator fills a curtain wall's
//! recipe through [`fill`] before building it, among the curtain walls of its level its pass
//! holds, and the server's `/filled` reads it through [`crate::joins::recipe_at`], among the
//! document's curtain walls as they stand, so what a page builds and what the server builds cannot
//! differ.
//!
//! What it promises:
//! - The curtain walls a curtain wall meets are the free curtain walls on its base level whose
//!   stored line ends exactly where its own does; each is filled as it would be built (its type's
//!   grid and parts, its height, the profiles it names: [`levels::recipe_at`]) and read with the
//!   height its base stands at, and construct-curtain's rule (`with_corners`) is handed them: the
//!   corner member at each end and its owner, or the corner refused in words.
//! - [`fill`] also gives the IDs of every curtain wall that ends where it ends: the regenerator
//!   lists them as joined, so a change to either wall builds the other again, and a wall moved
//!   away or deleted builds its old neighbour again from the row it leaves.
//!
//! Depends on construct-curtain (the rule), construct-model (records) and this crate's levels
//! reader. Nothing here is interim.

use crate::levels;
use crate::parameters::At;
use construct_curtain::{Meeting, is_embedded, is_system, line_of, with_corners};
use construct_model::element::Element;
use construct_model::geometry::Recipe;
use construct_params::Length;
use kit_core::Id;
use kit_store::{Reader, StoreError};
use std::collections::BTreeSet;

/// A free curtain wall's line as its record holds it; none for any other record.
fn ends_of(recipe: &Recipe) -> Option<[[Length; 2]; 2]> {
    if is_embedded(recipe) || is_system(recipe) {
        return None;
    }
    line_of(recipe).ok()
}

/// Where the walls are read: a document of a project, as it is `at` that state.
#[derive(Clone, Copy, Debug)]
pub struct Reading<'a> {
    /// The project.
    pub project: &'a Id,
    /// The document.
    pub document: &'a Id,
    /// The state.
    pub at: At,
}

/// `recipe`, the filled recipe of the curtain wall `element` (its base at `elevation`), with its
/// corners among `walls` (the curtain wall records on its base level, it among them or not) as
/// `reading` reads the document; and the IDs of the curtain walls that end where it ends. A
/// recipe that is not a free curtain wall's is returned as it is, with none.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn fill<R: Reader>(
    reader: &mut R,
    reading: Reading<'_>,
    element: &Element,
    recipe: Recipe,
    elevation: Option<Length>,
    walls: &[Element],
) -> Result<(Recipe, BTreeSet<String>), StoreError> {
    let Reading {
        project,
        document,
        at,
    } = reading;
    let Some(mine) = ends_of(&recipe) else {
        return Ok((recipe, BTreeSet::new()));
    };
    let mut met = Vec::new();
    for wall in walls {
        if wall.id == element.id {
            continue;
        }
        let Some(line) = ends_of(&wall.recipe) else {
            continue;
        };
        if !line.iter().any(|end| mine.contains(end)) {
            continue;
        }
        let filled = levels::recipe_at(reader, project, document, wall, at).await?;
        let base = match levels::placed(reader, project, document, wall, at).await? {
            Ok(placed) => placed.elevation,
            Err(_) => None,
        };
        met.push((wall.id.to_string(), filled, base));
    }
    let zero = Length::from_steps(0);
    let me = Meeting {
        id: element.id.as_str(),
        recipe: &recipe,
        base: elevation.unwrap_or(zero),
    };
    let mut read: BTreeSet<String> = met.iter().map(|(id, _, _)| id.clone()).collect();
    let others: Vec<Meeting<'_>> = met
        .iter()
        .filter_map(|(id, filled, base)| {
            filled.as_ref().ok().map(|recipe| Meeting {
                id,
                recipe,
                base: base.unwrap_or(zero),
            })
        })
        .collect();
    match with_corners(&me, &others) {
        Ok((cornered, ids)) => {
            read.extend(ids);
            Ok((cornered, read))
        }
        // A corner that does not write is no corner: the wall is built as it stands.
        Err(_) => Ok((recipe, read)),
    }
}
