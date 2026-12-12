//! A floor as an element record (construct-model's, unchanged), and its recipe: the boundary in
//! its stored form and the argument that reads the floor's type's layers; and the recipe the
//! builder takes once those are filled in.
//!
//! The record: kind [`FLOOR_KIND`], placement at the origin (the boundary's corners are where the
//! floor is; a move changes the placement and rebuilds nothing), `level` 0, no references, and
//! in `props` its category ([`construct_categories::FLOORS`]), its type and its tie to a level
//! (construct-levels' keys). Its recipe: op [`FLOOR_OP`] version [`OP_VERSION`], args
//! [`BOUNDARY_ARG`] (the stored boundary, [`Boundary::to_value`]) and [`LAYERS_ARG`]
//! ([`layers_arg`], `{"type":"layers"}`, which the regenerator fills from the type).
//!
//! A sloped floor, or one with slab edges ([`crate::shape`], job 5.2), is op version
//! [`SHAPED_VERSION`], its args holding [`SLOPE_ARG`] (the stored slope arrow) or [`EDGES_ARG`]
//! (the stored slab edges, in order) beside the two above; a floor with neither stays version
//! [`OP_VERSION`], byte for byte as before, so an older reader refuses a shaped floor by its
//! version rather than building it flat.
//!
//! Filled ([`filled`]), the recipe the builder takes holds [`LOOPS_ARG`] (the profile of
//! [`Boundary::profile`]: the outer loop anticlockwise, then each hole clockwise, each corner as
//! `{"id":<edge ID>,"at":[x,y]}` in grid steps) and [`LAYERS_ARG`] (each layer from the top down
//! as `{"function":<stored name>,"material":<material ID>,"thickness":<grid steps>}`, as a layered
//! wall's filled layers name their function and material); a sloped floor's also [`TOPS_ARG`]
//! (the top face's height at each corner of each loop, in the loops' order, in grid steps), and
//! one with slab edges [`EDGES_ARG`] (each piece as `{"id":<edge ID>,"kind":<kind>,"top":[[x,y,z]
//! x4],"foot":[[x,y,z] x4]}`, its plan at the floor's underside and at its foot, in grid steps).
//! A sloped floor's also holds [`DEPTHS_ARG`] (piece A113: each layer face's depth plumb under
//! every point of the top, measured square to the slope, the top face's 0 first and the bottom
//! face's last, in grid steps, [`crate::square`]). Nothing else of a floor reaches the builder.
//!
//! A shape-edited floor ([`crate::top`], job 14.15) is op version [`EDITED_VERSION`], its args
//! holding [`TOP_ARG`] (the stored points and split lines) beside the boundary and layers and
//! never a slope or slab edges; filled, it also holds [`FACES_ARG`] (each triangle of its top face
//! as `[[x,y,z] x3]`, anticlockwise seen from above, each sharing an edge with one before it, `z`
//! from the top face's tied height, in grid steps) and [`FACE_DEPTHS_ARG`] (piece A113: for each
//! triangle, in the same order, for each of its corners, the depth plumb under that corner of each
//! layer face that follows the top, measured square to it, 0 first, in grid steps), and its type's
//! variable layer, if it has one, carries `"variable":true` in [`LAYERS_ARG`]. A floor whose edits
//! are reset is version [`OP_VERSION`] again, byte for byte as before.

use crate::boundary::Boundary;
use crate::ceiling::CEILING_OP;
use crate::error::SlabError;
use crate::layers::Layers;
use crate::shape::{Shape, SlabEdge, SlopeArrow};
use crate::square::Depths;
use crate::ties::{TIES_ARG, Ties, kept_on, put_ties, ties_of, ties_value};
use crate::top::Edits;
use construct_categories::FLOORS;
use construct_levels::{Tie, write_base};
use construct_model::element::{Element, Placement};
use construct_model::geometry::Recipe;
use construct_types::{CATEGORY_KEY, TYPE_KEY};
use kit_core::Id;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// A floor's element kind.
pub const FLOOR_KIND: &str = "floor";
/// A floor's recipe operation.
pub const FLOOR_OP: &str = "floor";
/// The version of a floor's recipe this crate writes.
pub const OP_VERSION: u32 = 1;
/// The recipe argument that holds the stored boundary.
pub const BOUNDARY_ARG: &str = "boundary";
/// The recipe argument that reads the type's layers, and, filled, holds their thicknesses.
pub const LAYERS_ARG: &str = "layers";
/// The filled recipe's argument that holds the loops the builder extrudes.
pub const LOOPS_ARG: &str = "loops";
/// The version of a floor's recipe this crate writes for a sloped floor or one with slab edges.
pub const SHAPED_VERSION: u32 = 2;
/// The recipe argument that holds a floor's stored slope arrow.
pub const SLOPE_ARG: &str = "slope";
/// The recipe argument that holds a floor's stored slab edges, and, filled, their pieces.
pub const EDGES_ARG: &str = "edges";
/// The filled recipe's argument that holds a sloped floor's top face height at each corner.
pub const TOPS_ARG: &str = "tops";
/// The version of a floor's recipe this crate writes for a shape-edited floor (job 14.15).
pub const EDITED_VERSION: u32 = 3;
/// The recipe argument that holds a shape-edited floor's stored points and split lines.
pub const TOP_ARG: &str = "top";
/// The filled recipe's argument that holds a shape-edited floor's top face triangles.
pub const FACES_ARG: &str = "faces";
/// The filled recipe's argument that holds a sloped floor's layer faces' depths under its top,
/// measured square to it (piece A113, [`crate::square`]).
pub const DEPTHS_ARG: &str = "depths";
/// The filled recipe's argument that holds a shape-edited floor's following layer faces' depths
/// under each corner of each triangle of its top, measured square to it (piece A113).
pub const FACE_DEPTHS_ARG: &str = "face_depths";

/// The argument a floor's recipe reads its type's layers with: `{"type":"layers"}`.
#[must_use]
pub fn layers_arg() -> Value {
    json!({ "type": "layers" })
}

/// Whether a recipe reads its element's type's layers, so it is built from its type.
#[must_use]
pub fn reads_layers(recipe: &Recipe) -> bool {
    recipe.args.values().any(|arg| *arg == layers_arg())
}

/// A floor's recipe from its boundary.
#[must_use]
pub fn floor_recipe(boundary: &Boundary) -> Recipe {
    let mut args = BTreeMap::new();
    args.insert(BOUNDARY_ARG.to_owned(), boundary.to_value());
    args.insert(LAYERS_ARG.to_owned(), layers_arg());
    let mut recipe = Recipe::construct(FLOOR_OP, args);
    recipe.op_version = OP_VERSION;
    recipe
}

/// A floor's recipe from its whole shape: [`floor_recipe`] for a plain floor, and for a sloped
/// one or one with slab edges version [`SHAPED_VERSION`] with [`SLOPE_ARG`] or [`EDGES_ARG`].
#[must_use]
pub fn shaped_recipe(shape: &Shape) -> Recipe {
    let mut recipe = floor_recipe(shape.boundary());
    if shape.is_plain() {
        return recipe;
    }
    if let Some(edits) = shape.edits() {
        recipe.op_version = EDITED_VERSION;
        recipe.args.insert(TOP_ARG.to_owned(), edits.to_value());
        return recipe;
    }
    recipe.op_version = SHAPED_VERSION;
    if let Some(slope) = shape.slope() {
        recipe.args.insert(SLOPE_ARG.to_owned(), slope.to_value());
    }
    if !shape.edges().is_empty() {
        let edges = shape.edges().iter().map(SlabEdge::to_value).collect();
        recipe
            .args
            .insert(EDGES_ARG.to_owned(), Value::Array(edges));
    }
    recipe
}

/// The whole shape a floor's recipe holds: its boundary, and its slope and slab edges when it is
/// of version [`SHAPED_VERSION`].
///
/// # Errors
/// [`SlabError::NotAFloor`] for a recipe of another operation, version or owner, without a
/// boundary, of version [`OP_VERSION`] with a slope or slab edges, or of version
/// [`SHAPED_VERSION`] with neither; [`SlabError::Malformed`] for a slope or slab edges not in
/// their one spelling; any refusal of [`Boundary::from_value`] and [`Shape::new`].
pub fn shape_of(recipe: &Recipe) -> Result<Shape, SlabError> {
    let version = recipe.op_version;
    // A ceiling is the same flat slab (job A101): its recipe is a floor's of version 1, or of version
    // 3 when its top is shape-edited (job A121), under its own operation, so a builder reads both
    // alike. It never slopes by an arrow nor has slab edges, so it is never version 2.
    let slab = recipe.op == FLOOR_OP
        || (recipe.op == CEILING_OP && (version == OP_VERSION || version == EDITED_VERSION));
    if recipe.owner != "construct"
        || !slab
        || !(version == OP_VERSION || version == SHAPED_VERSION || version == EDITED_VERSION)
    {
        return Err(SlabError::NotAFloor(format!(
            "a recipe of {}/{} version {} is not a floor's",
            recipe.owner, recipe.op, recipe.op_version
        )));
    }
    let stored = recipe
        .args
        .get(BOUNDARY_ARG)
        .ok_or_else(|| SlabError::NotAFloor("its recipe holds no boundary".to_owned()))?;
    let boundary = Boundary::from_value(stored)?;
    let slope = recipe.args.get(SLOPE_ARG);
    let edges = recipe.args.get(EDGES_ARG);
    let top = recipe.args.get(TOP_ARG);
    if version == EDITED_VERSION {
        let Some(top) = top.filter(|_| slope.is_none() && edges.is_none()) else {
            return Err(SlabError::NotAFloor(format!(
                "a floor of version {EDITED_VERSION} has a top and no slope or slab edges"
            )));
        };
        let edits = Edits::from_value(top)?;
        if edits.is_empty() {
            return Err(SlabError::Malformed(
                "a shape-edited floor's top holds at least one point".to_owned(),
            ));
        }
        return Shape::flat(boundary).with_edits(Some(edits));
    }
    if top.is_some() {
        return Err(SlabError::NotAFloor(format!(
            "a floor of version {version} has no shape-edited top"
        )));
    }
    if version == OP_VERSION {
        if slope.is_some() || edges.is_some() {
            return Err(SlabError::NotAFloor(format!(
                "a floor of version {OP_VERSION} has no slope and no slab edges"
            )));
        }
        return Ok(Shape::flat(boundary));
    }
    if slope.is_none() && edges.is_none() {
        return Err(SlabError::NotAFloor(format!(
            "a floor of version {SHAPED_VERSION} has a slope or slab edges"
        )));
    }
    let slope = slope.map(SlopeArrow::from_value).transpose()?;
    let edges = match edges {
        Some(list) => list
            .as_array()
            .filter(|list| !list.is_empty())
            .ok_or_else(|| SlabError::Malformed("slab edges are a list of one or more".to_owned()))?
            .iter()
            .map(SlabEdge::from_value)
            .collect::<Result<Vec<_>, _>>()?,
        None => Vec::new(),
    };
    Shape::new(boundary, slope, edges)
}

/// The boundary a floor's recipe holds.
///
/// # Errors
/// Any refusal of [`shape_of`].
pub fn boundary_of(recipe: &Recipe) -> Result<Boundary, SlabError> {
    shape_of(recipe).map(|shape| shape.boundary().clone())
}

/// Grid points `[x, y]` at height `z`, as the builder takes them.
fn lifted(points: &[construct_solver::Point; 4], z: i64) -> Value {
    Value::Array(points.iter().map(|p| json!([p.x, p.y, z])).collect())
}

/// The recipe the builder takes: the boundary's loops and the layers' thicknesses, and a shaped
/// floor's tops, depths and slab edges, as the module header says.
///
/// # Errors
/// Any refusal of [`shape_of`] and of [`Shape::depths`]; [`SlabError::OutOfRange`] for a slab
/// edge's foot beyond the grid; [`SlabError::Malformed`] only if the JSON writer fails, which it
/// does not for this data.
pub fn filled(recipe: &Recipe, layers: &Layers) -> Result<Recipe, SlabError> {
    let shape = shape_of(recipe)?;
    if let Some(edits) = shape.edits() {
        edits.fit_layers(layers)?;
    }
    let boundary = shape.boundary();
    let loops: Vec<Value> = boundary
        .profile()
        .into_iter()
        .map(|ring| {
            Value::Array(
                ring.into_iter()
                    .map(|(id, at)| json!({ "id": id.as_str(), "at": [at.x, at.y] }))
                    .collect(),
            )
        })
        .collect();
    let mut listed = Vec::with_capacity(layers.layers().len());
    for (at, layer) in layers.layers().iter().enumerate() {
        let function = serde_json::to_value(layer.function)
            .map_err(|e| SlabError::Malformed(format!("a layer's function: {e}")))?;
        let mut entry = json!({
            "function": function,
            "material": layer.material.as_str(),
            "thickness": layer.thickness.steps(),
        });
        // Only a shape-edited floor reads which layer is variable, so a plain floor's filled
        // recipe is the same whatever its type says.
        if shape.top().is_some()
            && layers.variable() == Some(at)
            && let Some(object) = entry.as_object_mut()
        {
            object.insert("variable".to_owned(), Value::Bool(true));
        }
        listed.push(entry);
    }
    let mut out = recipe.clone();
    out.args = BTreeMap::new();
    out.args.insert(LOOPS_ARG.to_owned(), Value::Array(loops));
    out.args.insert(LAYERS_ARG.to_owned(), Value::Array(listed));
    if let Some(top) = shape.top() {
        let faces: Vec<Value> = top.faces().iter().map(|f| json!(f.corners)).collect();
        out.args.insert(FACES_ARG.to_owned(), Value::Array(faces));
    }
    if !shape.tops().is_empty() {
        out.args.insert(TOPS_ARG.to_owned(), json!(shape.tops()));
    }
    match shape.depths(layers)? {
        Depths::Plain => {}
        Depths::Sloped(depths) => {
            let steps: Vec<i64> = depths.iter().map(|d| d.steps()).collect();
            out.args.insert(DEPTHS_ARG.to_owned(), json!(steps));
        }
        Depths::Edited(under) => {
            let steps: Vec<Value> = under
                .iter()
                .map(|corners| {
                    json!(
                        corners
                            .each_ref()
                            .map(|d| d.iter().map(|d| d.steps()).collect::<Vec<i64>>())
                    )
                })
                .collect();
            out.args
                .insert(FACE_DEPTHS_ARG.to_owned(), Value::Array(steps));
        }
    }
    if !shape.pieces().is_empty() {
        let under = layers.total().steps().saturating_neg();
        let mut pieces = Vec::with_capacity(shape.pieces().len());
        for piece in shape.pieces() {
            let foot = under
                .checked_sub(piece.profile.depth().steps())
                .ok_or(SlabError::OutOfRange)?;
            pieces.push(json!({
                "id": piece.edge.as_str(),
                "kind": piece.profile.kind(),
                "top": lifted(&piece.top, under),
                "foot": lifted(&piece.foot, foot),
            }));
        }
        out.args.insert(EDGES_ARG.to_owned(), Value::Array(pieces));
    }
    Ok(out)
}

/// Whether a record is a floor.
#[must_use]
pub fn is_floor(record: &Element) -> bool {
    record.kind == FLOOR_KIND
}

/// A new floor's element record: of type `floor_type`, its top tied to a level by `tie`, with
/// `boundary`.
#[must_use]
pub fn floor_record(
    id: &Id,
    document: &Id,
    name: &str,
    floor_type: &Id,
    tie: &Tie,
    boundary: &Boundary,
) -> Element {
    let mut props = BTreeMap::new();
    props.insert(CATEGORY_KEY.to_owned(), FLOORS.0.to_string());
    props.insert(TYPE_KEY.to_owned(), floor_type.to_string());
    write_base(&mut props, Some(tie));
    Element {
        id: id.clone(),
        document: document.clone(),
        kind: FLOOR_KIND.to_owned(),
        name: name.to_owned(),
        level: 0,
        placement: Placement { x: 0, y: 0, z: 0 },
        recipe: floor_recipe(boundary),
        props,
        references: Vec::new(),
    }
}

/// A floor's record with `boundary` in place of its own: its recipe changes, nothing else. Its
/// slope and slab edges are kept, checked again on the new boundary; a record whose recipe does
/// not read is given a plain floor's.
///
/// # Errors
/// [`SlabError::NotAFloor`] for a record that is not a floor's; any refusal of [`Shape::new`] of
/// the new boundary with the slope and slab edges kept, such as a slab edge on an edge the new
/// boundary lacks.
pub fn with_boundary(mut record: Element, boundary: &Boundary) -> Result<Element, SlabError> {
    if !is_floor(&record) {
        return Err(SlabError::NotAFloor(format!(
            "{} is a {}",
            record.name, record.kind
        )));
    }
    let shape = match shape_of(&record.recipe) {
        Ok(old) => Shape::new(boundary.clone(), old.slope().copied(), old.edges().to_vec())?
            .with_edits(old.edits().cloned())?,
        Err(_) => Shape::flat(boundary.clone()),
    };
    // Its wall ties (piece A173) go with their edges.
    let ties = kept_on(&ties_of(&record.recipe.args)?, shape.boundary());
    record.recipe = shaped_recipe(&shape);
    put_ties(&mut record.recipe, ties_value(&ties));
    Ok(record)
}

/// A floor's record with its edges tied to walls by `ties` (piece A173, [`crate::ties`]): its
/// recipe changes, nothing else. A tie of an edge the floor has not is dropped.
///
/// # Errors
/// [`SlabError::NotAFloor`] for a record that is not a floor's; any refusal of [`shape_of`].
pub fn with_floor_ties(mut record: Element, ties: &Ties) -> Result<Element, SlabError> {
    let shape = floor_shape(&record)?;
    put_ties(
        &mut record.recipe,
        ties_value(&kept_on(ties, shape.boundary())),
    );
    Ok(record)
}

/// A floor's record with its top face shape-edited by `edits` (job 14.15), or reset to its plain
/// top with `None`: its recipe changes, nothing else.
///
/// # Errors
/// [`SlabError::NotAFloor`] for a record that is not a floor's; any refusal of [`shape_of`] of
/// its recipe and of [`Shape::with_edits`] (a sloped floor, one with slab edges, and every
/// refusal of the edits on this boundary).
pub fn with_top(mut record: Element, edits: Option<Edits>) -> Result<Element, SlabError> {
    let old = floor_shape(&record)?;
    let ties = record.recipe.args.get(TIES_ARG).cloned();
    record.recipe = shaped_recipe(&edited(&old, edits)?);
    put_ties(&mut record.recipe, ties);
    Ok(record)
}

/// `old` with its top shape-edited by `edits`, or reset with `None`: the one place a slab's edits
/// are put on its shape, so a floor's ([`with_top`]) and a ceiling's
/// ([`crate::ceiling::with_ceiling_top`], piece A121) are checked alike.
///
/// # Errors
/// Any refusal of [`Shape::new`] of `old`'s parts and of [`Shape::with_edits`].
pub(crate) fn edited(old: &Shape, edits: Option<Edits>) -> Result<Shape, SlabError> {
    Shape::new(
        old.boundary().clone(),
        old.slope().copied(),
        old.edges().to_vec(),
    )?
    .with_edits(edits)
}

/// A floor's record with its slope set, or taken away with `None`: its recipe changes, nothing
/// else.
///
/// # Errors
/// [`SlabError::NotAFloor`] for a record that is not a floor's; any refusal of [`shape_of`] of
/// its recipe and of [`Shape::new`] with the slope.
pub fn with_slope(mut record: Element, slope: Option<SlopeArrow>) -> Result<Element, SlabError> {
    let old = floor_shape(&record)?;
    let shape = Shape::new(old.boundary().clone(), slope, old.edges().to_vec())?
        .with_edits(old.edits().cloned())?;
    let ties = record.recipe.args.get(TIES_ARG).cloned();
    record.recipe = shaped_recipe(&shape);
    put_ties(&mut record.recipe, ties);
    Ok(record)
}

/// A floor's record with its slab edges set (none for none): its recipe changes, nothing else.
///
/// # Errors
/// [`SlabError::NotAFloor`] for a record that is not a floor's; any refusal of [`shape_of`] of
/// its recipe and of [`Shape::new`] with the slab edges.
pub fn with_edges(mut record: Element, edges: Vec<SlabEdge>) -> Result<Element, SlabError> {
    let old = floor_shape(&record)?;
    let shape = Shape::new(old.boundary().clone(), old.slope().copied(), edges)?
        .with_edits(old.edits().cloned())?;
    let ties = record.recipe.args.get(TIES_ARG).cloned();
    record.recipe = shaped_recipe(&shape);
    put_ties(&mut record.recipe, ties);
    Ok(record)
}

/// A floor record's shape.
fn floor_shape(record: &Element) -> Result<Shape, SlabError> {
    if !is_floor(record) {
        return Err(SlabError::NotAFloor(format!(
            "{} is a {}",
            record.name, record.kind
        )));
    }
    shape_of(&record.recipe)
}
