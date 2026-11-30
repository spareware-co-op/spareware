//! A shape-edited floor's layers on the engine (job 14.15, CON-A4-F4): the layers whose faces
//! follow the top face's triangles ([`FloorPlan::faces`], construct-slabs' `Top`).
//!
//! What it builds, for one layer of the floor's type:
//!
//! - **Follows** ([`Stand::Follows`]: every layer of a type with no variable layer, and the layers
//!   above the variable one): each triangle of the top face, each corner let down by the depth of
//!   the layer's bottom face under it, lofted straight up to the same triangle let down by the
//!   depths of its top face ([`FloorPlan::face_depths`], piece A113: measured square to the
//!   triangles round each corner, construct-slabs' `square`), two flat sections, every wall
//!   upright and flat, so the layer keeps its thickness square to the top under every point.
//! - **Fills** ([`Stand::Fills`]: the variable layer): each triangle flat at the layer's plain
//!   bottom lofted up to the triangle let down by the depths of its top face, so the layer is
//!   thicker where the top is raised and thinner where it is lowered, and everything below it
//!   stays flat. construct-slabs' check that the variable layer keeps a thickness above zero under
//!   every corner is what keeps each loft's top wholly above its bottom, as a loft needs.
//! - **Flat** ([`Stand::Flat`]: the layers below the variable one): left to the floor's own
//!   extrusion, as on a plain floor.
//!
//! The triangles' pieces are united in the order the top face lists them ([`Engine::unite`]), each
//! sharing a whole upright side with one before it, so the union stays one solid, as a solved
//! roof's flat pieces are (the engine answers an extrusion of a profile that is not level with a
//! curved surface, so no layer is asked for as one). Holes in the floor are where no triangle is.
//!
//! Depends on the floor builder's units and errors and [`crate::floor_plan`]. Interim: as the
//! parent module's (the engine behind the seam; the interim register's row for floor layers).

use super::super::{Units, as_steps, from_engine, too_big};
use crate::floor_plan::FloorPlan;
use construct_model::geometry::GeometryError;
use engine_geometry::value::engine::{Engine, Section};
use engine_geometry::value::grid::P3;

/// How one layer of a shape-edited floor stands under its top face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stand {
    /// It keeps its thickness and follows the top face.
    Follows,
    /// It is the variable layer: it fills from its flat bottom up to the layers that follow.
    Fills,
    /// It is below the variable layer: flat, where it is on a plain floor.
    Flat,
}

/// How layer `at` (its index from the top) of a shape-edited `plan` stands; every layer of any
/// other floor is [`Stand::Flat`].
pub(super) fn stand(plan: &FloorPlan, at: usize) -> Stand {
    if plan.faces.is_empty() {
        return Stand::Flat;
    }
    match plan.variable {
        None => Stand::Follows,
        Some(v) if at < v => Stand::Follows,
        Some(v) if at == v => Stand::Fills,
        Some(_) => Stand::Flat,
    }
}

/// One triangle's corners as grid points of the engine, each at `z(height, k)` (grid steps) for
/// its height on the top face and its index `k` among the triangle's corners.
fn corners(
    face: &[[i64; 3]; 3],
    units: Units,
    z: impl Fn(i64, usize) -> Option<i64>,
) -> Result<Vec<P3>, GeometryError> {
    face.iter()
        .enumerate()
        .map(|(k, &[x, y, height])| {
            let up = z(height, k).ok_or_else(too_big)?;
            P3::new(units.from_q0(x)?, units.from_q0(y)?, units.from_q0(up)?).map_err(|_| too_big())
        })
        .collect()
}

/// Layer `at` (its index from the top), which follows or fills, as the module header says:
/// `bottom` is its bottom face's plain height (grid steps, below zero), where a filling layer
/// stands; a face that follows the top lies at its depths under each corner
/// ([`FloorPlan::face_depths`]). Each loft as the engine was asked for it is pushed to `asked`,
/// its two sections in engine steps.
pub(super) fn layer<E: Engine>(
    engine: &mut E,
    plan: &FloorPlan,
    units: Units,
    (at, bottom): (usize, i64),
    stand: Stand,
    asked: &mut Vec<[Vec<[i64; 3]>; 2]>,
) -> Result<E::Solid, GeometryError> {
    let mut solid: Option<E::Solid> = None;
    for (face, under) in plan.faces.iter().zip(&plan.face_depths) {
        // The height of layer face `k` under corner `c`: its top height less its depth there.
        let let_down = |k: usize| {
            move |h: i64, c: usize| {
                let depth = under.get(c).and_then(|depths| depths.get(k))?;
                h.checked_sub(*depth)
            }
        };
        let lower = match stand {
            Stand::Fills => corners(face, units, |_, _| Some(bottom))?,
            _ => corners(face, units, let_down(at.saturating_add(1)))?,
        };
        let upper = corners(face, units, let_down(at))?;
        asked.push([as_steps(&lower), as_steps(&upper)]);
        let piece = engine
            .loft(&[Section { corners: lower }, Section { corners: upper }])
            .map_err(from_engine)?;
        solid = Some(match solid {
            None => piece,
            Some(so_far) => engine.unite(&so_far, &piece).map_err(from_engine)?,
        });
    }
    solid.ok_or_else(|| super::super::fault("EmptyShape", "a shape-edited floor with no faces"))
}
