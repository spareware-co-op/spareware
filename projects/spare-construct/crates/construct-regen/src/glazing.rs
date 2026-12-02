//! Sloped glazing (CON-A4-F6-P2, piece A124): a roof whose type is a sloped glazing type
//! (construct-curtain's `glazing`) is filled through this one module before it is built, so both
//! builders take it as a roof whose layers are its panels and mullions.
//!
//! What it promises:
//! - A roof's recipe that reads its type's layers (`{"type":"layers"}`), of a sloped glazing type,
//!   is filled in place of layers with its bottom face (construct-roofs' `bottom_shape`: the
//!   planes the roof rises in from its footprint's edges at its base) carrying its type's curtain
//!   grid on every plane (construct-curtain's `lay`). The filled recipe is a roof's in
//!   construct-roofs' builder form ([`crate::roof_plan`]): its `form`, `slopes`, `outline` and
//!   `lines` are the roof's own; its `layers` are each glazed or solid panel and each mullion of
//!   every face, in the faces' order and each face's own, each `{"function","material",
//!   "thickness"}` (`panel.glazed`, `panel.solid` or `mullion`; its thickness or depth square to
//!   the face, in steps) with its `solid` `{"unite":[...],"by":[0,0,h]}`, its flat pieces rising
//!   upright; and `glazing` holds the grid's lines where they cross each face, each
//!   `{"from":[x,y,z],"to":[x,y,z]}` in steps, for the page's plan (no builder reads them). A
//!   filled recipe with `glazing` names its faces as a roof does, but no face between layers.
//! - Each plane is laid in the frame of the footprint edge it rises from (its start at the base,
//!   its run along the edge, the footprint's inside on its left) at that edge's pitch; a flat roof
//!   in plan's x and y. What construct-curtain refuses (an edge off the plan's axes, a plane in
//!   more than one piece or not convex, a door panel, borders with no room) is the build's
//!   failure, `BadGlazing`, in its words.
//! - What a page shows of sloped glazing ([`read_only_view`]): its plan area, its slope area and
//!   its pitch (construct-roofs' IDs), then its panels, their area, its glazed area, its mullions
//!   and their length over every face (construct-curtain's `face_read_only`), worked out each time
//!   it is read and never stored.
//!
//! Depends on construct-model (the recipe), construct-types (the type), construct-roofs (the roof
//! and its bottom face), construct-slabs (the footprint's corners), construct-curtain (the grid on
//! each face) and construct-params (units). Nothing here is interim.

use crate::parameters::ParameterView;
use crate::slabs::shown;
use construct_curtain::{
    CurtainSpec, Face, FaceFrame, FaceGrid, face_quantities, face_read_only, glazing_spec_of,
    is_glazing_type, lay,
};
use construct_model::geometry::{GeometryError, Recipe};
use construct_params::{Definition, Holder, Kind, Units, Value};
use construct_roofs::{LINES_ARG, OUTLINE_ARG, Roof, SLOPES_ARG, bottom_shape, roof_of};
use construct_slabs::Ring;
use construct_types::ElementType;
use kit_core::Id;
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;

/// The filled recipe's argument that holds the grid's lines, and says a roof is glazed.
pub const GLAZING_ARG: &str = "glazing";

fn failure(code: &str, message: String) -> GeometryError {
    GeometryError {
        code: code.to_owned(),
        message,
    }
}

/// Whether `ty` is a sloped glazing type.
#[must_use]
pub fn is_glazing(ty: &ElementType) -> bool {
    is_glazing_type(ty)
}

/// The faces of `roof`'s bottom face, each in the frame of the edge it rises from.
fn faces_of(roof: &Roof) -> Result<Vec<Face>, String> {
    let bare = bottom_shape(roof).map_err(|e| e.to_string())?;
    let corners = roof
        .footprint()
        .corners(Ring::Outer)
        .ok_or_else(|| "its footprint has no outer loop".to_owned())?;
    let mut faces = Vec::with_capacity(bare.planes.len());
    for plane in &bare.planes {
        let piece = match plane.pieces.as_slice() {
            [piece] => piece.clone(),
            _ => {
                return Err(format!(
                    "the slope from edge {} is not one flat face; sloped glazing on a footprint \
                     with an inside corner is laid out later",
                    plane.edge.as_ref().map_or("of the flat roof", Id::as_str)
                ));
            }
        };
        let (name, frame) = match &plane.edge {
            None => {
                let first = piece.first().copied().unwrap_or_default();
                (
                    "flat".to_owned(),
                    FaceFrame::new(first, [1, 0], [0, 1], None).map_err(|e| e.to_string())?,
                )
            }
            Some(edge) => {
                let at = corners
                    .iter()
                    .position(|(id, _)| id == edge)
                    .ok_or_else(|| format!("edge {edge} is not its footprint's"))?;
                let next = at
                    .checked_add(1)
                    .unwrap_or(0)
                    .checked_rem(corners.len())
                    .unwrap_or(0);
                let (Some((_, start)), Some((_, end))) = (corners.get(at), corners.get(next))
                else {
                    return Err(format!("edge {edge} has no end"));
                };
                let run = [
                    end.x
                        .checked_sub(start.x)
                        .ok_or("a corner beyond the grid")?,
                    end.y
                        .checked_sub(start.y)
                        .ok_or("a corner beyond the grid")?,
                ];
                let left = [
                    run[1].checked_neg().ok_or("a corner beyond the grid")?,
                    run[0],
                ];
                let slope = roof
                    .edge(edge)
                    .and_then(|spec| spec.pitch)
                    .map(|pitch| pitch.checked(edge))
                    .transpose()
                    .map_err(|e| e.to_string())?;
                (
                    edge.to_string(),
                    FaceFrame::new([start.x, start.y, 0], run, left, slope)
                        .map_err(|e| format!("the slope from edge {edge}: {e}"))?,
                )
            }
        };
        faces.push(Face {
            name,
            frame,
            outline: piece,
        });
    }
    Ok(faces)
}

/// Every face of `roof` laid out with `spec`.
fn grids_of(roof: &Roof, spec: &CurtainSpec) -> Result<Vec<FaceGrid>, String> {
    faces_of(roof)?
        .iter()
        .map(|face| lay(face, spec).map_err(|e| e.to_string()))
        .collect()
}

/// Grid points as JSON.
fn points(list: &[[i64; 3]]) -> Json {
    Json::Array(list.iter().map(|p| json!(p)).collect())
}

/// The recipe sloped glazing is built from, as the module header says: `recipe` a roof's, of the
/// sloped glazing type `ty`.
///
/// # Errors
/// `BadRoofType` for a type whose grid and parts do not read; `BadRoof` for a roof construct-roofs
/// refuses; `BadGlazing` for faces construct-curtain refuses, or no panel or mullion with a
/// thickness.
pub fn filled(recipe: &Recipe, ty: &ElementType) -> Result<Recipe, GeometryError> {
    let spec = glazing_spec_of(ty)
        .map_err(|e| failure("BadRoofType", format!("its type {}: {e}", ty.id())))?;
    let roof = roof_of(recipe).map_err(|e| failure("BadRoof", e.to_string()))?;
    let bare = bottom_shape(&roof).map_err(|e| failure("BadRoof", e.to_string()))?;
    let grids = grids_of(&roof, &spec).map_err(|why| failure("BadGlazing", why))?;
    let mut layers = Vec::new();
    let mut lines = Vec::new();
    for grid in &grids {
        let solids = grid
            .solids()
            .map_err(|e| failure("BadGlazing", format!("face {}: {e}", grid.name)))?;
        for solid in solids {
            let pieces: Vec<Json> = solid.pieces.iter().map(|p| points(p)).collect();
            layers.push(json!({
                "function": solid.part.word(),
                "material": solid.material.as_str(),
                "thickness": solid.thickness.steps(),
                "solid": { "unite": pieces, "by": solid.by },
            }));
        }
        for line in &grid.lines {
            let [from, to] = line.ends;
            lines.push(json!({ "from": from, "to": to }));
        }
    }
    if layers.is_empty() {
        return Err(failure(
            "BadGlazing",
            "sloped glazing whose every panel is empty and with no mullion has nothing to build"
                .to_owned(),
        ));
    }
    let outline: Vec<Json> = bare
        .outline
        .iter()
        .map(|(id, at)| json!({ "id": id.as_str(), "at": at }))
        .collect();
    let slopes: Vec<Json> = roof
        .form()
        .eaves()
        .iter()
        .map(|id| json!(id.as_str()))
        .collect();
    let roof_lines: Vec<Json> = bare
        .lines
        .iter()
        .map(|line| json!({ "kind": line.kind.name(), "from": line.from, "to": line.to }))
        .collect();
    let mut out = recipe.clone();
    out.args = BTreeMap::new();
    out.args
        .insert("form".to_owned(), json!(roof.form().name()));
    out.args.insert(SLOPES_ARG.to_owned(), Json::Array(slopes));
    out.args
        .insert(OUTLINE_ARG.to_owned(), Json::Array(outline));
    out.args
        .insert(LINES_ARG.to_owned(), Json::Array(roof_lines));
    out.args
        .insert(construct_roofs::LAYERS_ARG.to_owned(), Json::Array(layers));
    out.args
        .insert(GLAZING_ARG.to_owned(), json!({ "lines": lines }));
    Ok(out)
}

/// A read-only parameter's definition.
fn define(id: &str, name: &str, kind: Kind) -> Option<Definition> {
    let id = Id::parse(id).ok()?;
    Definition::new(id, name, kind, Holder::Instance).ok()
}

/// Sloped glazing's read-only parameters as a page shows them, as the module header says: the
/// roof `recipe` of the glazing type `ty`. One that does not lay out (its built row says why):
/// none.
#[must_use]
pub fn read_only_view(recipe: &Recipe, ty: &ElementType, units: &Units) -> Vec<ParameterView> {
    let rows = (|| {
        let spec = glazing_spec_of(ty).ok()?;
        let roof = roof_of(recipe).ok()?;
        let bare = bottom_shape(&roof).ok()?;
        let grids = grids_of(&roof, &spec).ok()?;
        let q = face_quantities(&grids).ok()?;
        let mut rows = vec![
            (
                define(construct_roofs::AREA, "Area", Kind::Area)?,
                Some(Value::Area(bare.plan_area)),
            ),
            (
                define(construct_roofs::SLOPE_AREA, "Slope area", Kind::Area)?,
                Some(Value::Area(bare.slope_area)),
            ),
        ];
        let pitch = roof
            .edges()
            .iter()
            .find_map(|(_, spec)| spec.pitch)
            .map(construct_roofs::Pitch::value);
        if let Some(pitch) = pitch {
            rows.push((
                define(construct_roofs::PITCH, "Pitch", pitch.kind())?,
                Some(pitch),
            ));
        }
        rows.extend(face_read_only(&q).ok()?);
        Some(rows)
    })();
    rows.map_or_else(Vec::new, |rows| {
        rows.into_iter()
            .map(|(def, value)| shown(&def, value, units))
            .collect()
    })
}
