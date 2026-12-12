//! A ceiling as an element record (construct-model's, unchanged) and its recipe (job A101,
//! CON-A4-F4-P2).
//!
//! A ceiling is a flat layered slab, so it is held as a floor's recipe is and built by the same
//! builders ([`crate::floor`], construct-regen's `floor_plan`): the record's kind and its recipe's
//! operation are [`CEILING_KIND`] and [`CEILING_OP`], its category the ceilings category
//! ([`construct_categories::CEILINGS`]), its recipe version [`crate::OP_VERSION`] with the
//! boundary in its stored form ([`crate::BOUNDARY_ARG`]), the argument that reads its type's
//! layers ([`crate::LAYERS_ARG`]) and, when it has a pattern, [`GRID_ARG`] (the stored
//! [`Grid`]). A ceiling has no slab edges.
//!
//! A ceiling slopes by a slope arrow as a floor does (piece A172, [`with_ceiling_slope`]): its
//! recipe version [`crate::SHAPED_VERSION`] with [`crate::SLOPE_ARG`] beside the boundary, the
//! layers and the grid. The arrow's heights are the exposed face's, from where its tie puts it: the
//! builders lift a sloped ceiling's top by its layers' depth square to the slope (construct-regen's
//! `levels`), so its underside at the tail is its tie's height plus the height at the tail. A slope
//! and shape edits are not held together, as on a floor.
//!
//! A ceiling's top can be shape-edited as a floor's is (piece A121, [`crate::top`]): points with
//! heights and split lines make a sloped or warped ceiling, held as the floor's edits are, its
//! recipe version [`crate::EDITED_VERSION`] with [`crate::TOP_ARG`] beside the boundary, the
//! layers and the grid ([`with_ceiling_top`]); a ceiling whose edits are reset is version 1 again,
//! byte for byte as before. A point's height is how far the ceiling is raised or lowered there
//! from where its tie puts it: every layer follows the top, so the exposed face moves with it
//! (a type's variable layer is a floor's only). The tiles of a grid are counted in plan, as they
//! were.
//!
//! Where it stands differs from a floor's in one way. A floor's tie is its top face; a ceiling's
//! is its exposed face, the underside a person sees from the room: its height is its level's
//! elevation plus its offset, and its layers stand above it, so its upper face is its type's total
//! thickness higher (construct-regen's `levels` places it that way, and a room's volume reads the
//! underside, `construct_regen`'s `rooms`). The layers run from the upper face down, so the last
//! is the finish.

use crate::boundary::Boundary;
use crate::error::SlabError;
use crate::floor::{edited, shape_of, shaped_recipe};
use crate::shape::{Shape, SlopeArrow};
use crate::tiles::Grid;
use crate::top::Edits;
use construct_categories::CEILINGS;
use construct_levels::{Tie, write_base};
use construct_model::element::{Element, Placement};
use construct_model::geometry::Recipe;
use construct_types::{CATEGORY_KEY, TYPE_KEY};
use kit_core::Id;
use std::collections::BTreeMap;

/// A ceiling's element kind.
pub const CEILING_KIND: &str = "ceiling";
/// A ceiling's recipe operation.
pub const CEILING_OP: &str = "ceiling";
/// The recipe argument that holds a ceiling's stored grid pattern.
pub const GRID_ARG: &str = "grid";

/// Whether a record is a ceiling.
#[must_use]
pub fn is_ceiling(record: &Element) -> bool {
    record.kind == CEILING_KIND
}

/// A ceiling's recipe from its boundary and its pattern, if it has one.
#[must_use]
pub fn ceiling_recipe(boundary: &Boundary, grid: Option<&Grid>) -> Recipe {
    ceiling_shaped_recipe(&Shape::flat(boundary.clone()), grid)
}

/// A ceiling's recipe from its whole shape (a flat one or one shape-edited, piece A121) and its
/// pattern, if it has one: [`ceiling_recipe`]'s for a flat shape, and for a shape-edited one
/// version [`crate::EDITED_VERSION`] with its [`crate::TOP_ARG`].
#[must_use]
pub fn ceiling_shaped_recipe(shape: &Shape, grid: Option<&Grid>) -> Recipe {
    let mut recipe = shaped_recipe(shape);
    CEILING_OP.clone_into(&mut recipe.op);
    if let Some(grid) = grid {
        recipe.args.insert(GRID_ARG.to_owned(), grid.to_value());
    }
    recipe
}

/// A new ceiling's element record: of type `ceiling_type`, its exposed face tied to a level by
/// `tie`, with `boundary` and `grid`.
#[must_use]
pub fn ceiling_record(
    id: &Id,
    document: &Id,
    name: &str,
    ceiling_type: &Id,
    tie: &Tie,
    boundary: &Boundary,
    grid: Option<&Grid>,
) -> Element {
    let mut props = BTreeMap::new();
    props.insert(CATEGORY_KEY.to_owned(), CEILINGS.0.to_string());
    props.insert(TYPE_KEY.to_owned(), ceiling_type.to_string());
    write_base(&mut props, Some(tie));
    Element {
        id: id.clone(),
        document: document.clone(),
        kind: CEILING_KIND.to_owned(),
        name: name.to_owned(),
        level: 0,
        placement: Placement { x: 0, y: 0, z: 0 },
        recipe: ceiling_recipe(boundary, grid),
        props,
        references: Vec::new(),
    }
}

fn not_a_ceiling(record: &Element) -> SlabError {
    SlabError::NotACeiling(format!("{} is a {}", record.name, record.kind))
}

/// The boundary a ceiling's recipe holds.
///
/// # Errors
/// [`SlabError::NotACeiling`] for a recipe of another operation or version; any refusal of
/// [`Boundary::from_value`].
pub fn ceiling_boundary(recipe: &Recipe) -> Result<Boundary, SlabError> {
    ceiling_shape_of(recipe).map(|shape| shape.boundary().clone())
}

/// The whole shape a ceiling's recipe holds: its boundary, and its shape edits when it is of
/// version [`crate::EDITED_VERSION`] (piece A121).
///
/// # Errors
/// [`SlabError::NotACeiling`] for a recipe of another operation or version; any refusal of
/// [`crate::shape_of`].
pub fn ceiling_shape_of(recipe: &Recipe) -> Result<Shape, SlabError> {
    if recipe.op != CEILING_OP {
        return Err(SlabError::NotACeiling(format!(
            "a recipe of {}/{} version {} is not a ceiling's",
            recipe.owner, recipe.op, recipe.op_version
        )));
    }
    shape_of(recipe).map_err(|error| match error {
        SlabError::NotAFloor(why) => SlabError::NotACeiling(why),
        other => other,
    })
}

/// The grid pattern a ceiling's recipe holds, if it has one.
///
/// # Errors
/// [`SlabError::NotACeiling`] for a recipe of another operation; any refusal of
/// [`Grid::from_value`].
pub fn grid_of(recipe: &Recipe) -> Result<Option<Grid>, SlabError> {
    if recipe.op != CEILING_OP || recipe.owner != "construct" {
        return Err(SlabError::NotACeiling(format!(
            "a recipe of {}/{} is not a ceiling's",
            recipe.owner, recipe.op
        )));
    }
    recipe.args.get(GRID_ARG).map(Grid::from_value).transpose()
}

/// A ceiling's record with `boundary` in place of its own: its recipe changes, nothing else. Its
/// grid is kept as it is, its slope arrow (piece A172) is kept, checked again on the new
/// boundary, and its shape edits (piece A121) are kept, checked again on the new boundary.
///
/// # Errors
/// [`SlabError::NotACeiling`] for a record that is not a ceiling's; any refusal of [`grid_of`];
/// any refusal of [`Shape::new`] with the kept slope on the new boundary (a corner off the grid on
/// the sloped plane) and of [`Shape::with_edits`] of the kept edits on it, such as a point the new
/// boundary leaves outside.
pub fn with_ceiling_boundary(
    mut record: Element,
    boundary: &Boundary,
) -> Result<Element, SlabError> {
    if !is_ceiling(&record) {
        return Err(not_a_ceiling(&record));
    }
    let grid = grid_of(&record.recipe)?;
    let old = ceiling_shape_of(&record.recipe).ok();
    let slope = old.as_ref().and_then(|shape| shape.slope().copied());
    let kept = old.and_then(|shape| shape.edits().cloned());
    let shape = Shape::new(boundary.clone(), slope, Vec::new())?.with_edits(kept)?;
    record.recipe = ceiling_shaped_recipe(&shape, grid.as_ref());
    Ok(record)
}

/// A ceiling's record with its grid set, or taken away with `None`: its recipe changes, nothing
/// else (its shape edits are kept).
///
/// # Errors
/// [`SlabError::NotACeiling`] for a record that is not a ceiling's; any refusal of
/// [`ceiling_shape_of`].
pub fn with_grid(mut record: Element, grid: Option<&Grid>) -> Result<Element, SlabError> {
    if !is_ceiling(&record) {
        return Err(not_a_ceiling(&record));
    }
    let shape = ceiling_shape_of(&record.recipe)?;
    record.recipe = ceiling_shaped_recipe(&shape, grid);
    Ok(record)
}

/// A ceiling's record with its slope arrow set, or taken away with `None` (piece A172): its recipe
/// changes, nothing else (its grid is kept).
///
/// # Errors
/// [`SlabError::NotACeiling`] for a record that is not a ceiling's; any refusal of
/// [`ceiling_shape_of`] of its recipe and of [`grid_of`]; every refusal of [`Shape::new`] with the
/// slope (no direction, a corner off the grid on the sloped plane, a gradient on an arrow whose
/// length is not whole) and of [`Shape::with_edits`] of the ceiling's shape edits with it (a slope
/// and shape edits are not held together).
pub fn with_ceiling_slope(
    mut record: Element,
    slope: Option<SlopeArrow>,
) -> Result<Element, SlabError> {
    if !is_ceiling(&record) {
        return Err(not_a_ceiling(&record));
    }
    let old = ceiling_shape_of(&record.recipe)?;
    let grid = grid_of(&record.recipe)?;
    let shape = Shape::new(old.boundary().clone(), slope, Vec::new())?
        .with_edits(old.edits().cloned())?;
    record.recipe = ceiling_shaped_recipe(&shape, grid.as_ref());
    Ok(record)
}

/// A ceiling's record with its top shape-edited by `edits` (piece A121), or reset to its plain
/// top with `None`: its recipe changes, nothing else (its grid is kept).
///
/// # Errors
/// [`SlabError::NotACeiling`] for a record that is not a ceiling's; any refusal of
/// [`ceiling_shape_of`] of its recipe and of [`grid_of`]; every refusal of the edits on this
/// boundary ([`Shape::with_edits`]).
pub fn with_ceiling_top(mut record: Element, edits: Option<Edits>) -> Result<Element, SlabError> {
    if !is_ceiling(&record) {
        return Err(not_a_ceiling(&record));
    }
    let old = ceiling_shape_of(&record.recipe)?;
    let grid = grid_of(&record.recipe)?;
    record.recipe = ceiling_shaped_recipe(&edited(&old, edits)?, grid.as_ref());
    Ok(record)
}
