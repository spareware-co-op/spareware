//! A site on the engine (job 14.16, CON-A17-F1-P1): the ground as one solid, made in one
//! [`Engine::polyhedron`] from its facets: each triangle of its surface ([`SitePlan::faces`]) as it
//! is; the bottom, its outline ([`SitePlan::outline`]) flat at the bottom's elevation
//! ([`SitePlan::bottom`]); and one upright side for each edge of the outline. One operation however
//! many triangles, where a loft of each and a union of the pieces would be as many operations as
//! triangles, each over the whole solid so far. The solid is the engine's, so the kernel's checker
//! has passed it, as the seam's contract says; the facets close up because construct-site's
//! outline is the surface's own edge, and the engine refuses them by name if not.
//!
//! - Names (chapter 20.2), under the recipe's operation: `bottom`, `top`, and `side.<k>` for each
//!   edge of the outline in its order ([`SitePlan::roles`]).
//! - The body's bytes: what the engine was asked (each facet's corners, in the engine's steps).
//! - Displays: levels 0 and 1 the same mesh, in whole millimetres, each coordinate the nearest
//!   millimetre to the engine's grid point, as a floor's; a level that rounded anything strays by
//!   1 mm. One part, of the site's material, function `ground`. The outline is the ground's edge
//!   in plan. Every elevation is from the project's zero, so the shape stands where its points do.
//!
//! Depends on the parent module's units, naming and errors, its child `floor`'s mesh helpers, and
//! [`crate::site_plan`]. Interim: as the parent module's (the engine behind the seam, the body's
//! bytes being the engine's request, names written from the recipe, not read from the body).

use super::floor::{Extent, append};
use super::{Kernel, Units, as_steps, fault, from_engine, name, op_id, too_big};
use crate::floor_plan;
use crate::site_plan::SitePlan;
use construct_model::geometry::{
    Bounds, Built, Display, FaceName, GeometryError, Mesh, Part, Recipe,
};
use engine_geometry::value::engine::{Engine, Facet};
use engine_geometry::value::grid::P3;
use engine_geometry::value::op::OpId;
use serde::Serialize;

/// A site's body bytes: what the engine was asked, each facet's corners.
#[derive(Serialize)]
struct Asked {
    facets: Vec<Vec<[i64; 3]>>,
}

/// The names of a site's faces, sorted by name.
pub(super) fn names(op: OpId, plan: &SitePlan) -> Result<Vec<FaceName>, GeometryError> {
    let mut names = plan
        .roles()
        .iter()
        .map(|role| name(op, role))
        .collect::<Result<Vec<_>, _>>()?;
    names.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(names)
}

/// The facets of a site's solid as grid points of the engine, each anticlockwise seen from
/// outside: each triangle of the ground as it is (anticlockwise seen from above); the bottom, the
/// outline flat at the bottom's elevation, run the other way round; and for each edge of the
/// outline, from corner `a` to the next, `b`, its upright side: `a` and `b` at the bottom, then `b`
/// and `a` on the ground.
fn facets(plan: &SitePlan, units: Units) -> Result<Vec<Facet>, GeometryError> {
    let at = |[x, y, z]: [i64; 3]| -> Result<P3, GeometryError> {
        P3::new(units.from_q0(x)?, units.from_q0(y)?, units.from_q0(z)?).map_err(|_| too_big())
    };
    let low = |[x, y, _]: [i64; 3]| at([x, y, plan.bottom]);
    let mut out = Vec::with_capacity(plan.faces.len().saturating_add(plan.outline.len()));
    for face in &plan.faces {
        out.push(Facet {
            corners: face.iter().map(|&p| at(p)).collect::<Result<_, _>>()?,
        });
    }
    out.push(Facet {
        corners: plan
            .outline
            .iter()
            .rev()
            .map(|&p| low(p))
            .collect::<Result<_, _>>()?,
    });
    let next = plan.outline.iter().cycle().skip(1);
    for (&a, &b) in plan.outline.iter().zip(next) {
        out.push(Facet {
            corners: vec![low(a)?, low(b)?, at(b)?, at(a)?],
        });
    }
    Ok(out)
}

impl<E: Engine> Kernel<E> {
    /// Builds a filled site recipe, as the module header says.
    ///
    /// # Errors
    ///
    /// [`SitePlan::of`]'s refusals; `NotAHost` when anything is hosted on it; `NotOnTheGrid` for a
    /// length that is not whole steps of the engine; and the engine's own.
    pub(super) fn build_site(
        &self,
        recipe: &Recipe,
        hosted: usize,
    ) -> Result<Built, GeometryError> {
        let plan = SitePlan::of(recipe)?;
        if hosted > 0 {
            return Err(fault("NotAHost", "nothing is hosted on a site"));
        }
        let units = self.units;
        let op = op_id(recipe)?;
        let facets = facets(&plan, units)?;
        let asked = Asked {
            facets: facets.iter().map(|f| as_steps(&f.corners)).collect(),
        };
        let mut mesh = Mesh {
            positions: Vec::new(),
            indices: Vec::new(),
        };
        let mut extent: Extent = None;
        let appended = {
            let mut engine = self
                .engine
                .lock()
                .map_err(|_| fault("EngineUnavailable", "an earlier build stopped part way"))?;
            let solid = engine.polyhedron(&facets).map_err(from_engine)?;
            let shown = engine.mesh(&solid).map_err(from_engine)?;
            append(&mut mesh, &shown, units, &mut extent)?
        };
        let (lo, hi) = extent.ok_or_else(|| fault("EmptyShape", "a site with no volume"))?;
        let bounds = Bounds {
            min: lo.map(|s| units.floor_mm(s)),
            max: hi.map(|s| units.ceil_mm(s)),
        };
        let outline: Vec<[i64; 2]> = plan
            .outline
            .iter()
            .map(|&[x, y, _]| [floor_plan::nearest_mm(x).0, floor_plan::nearest_mm(y).0])
            .collect();
        let part = Part {
            material: plan.material.clone(),
            function: "ground".to_owned(),
            triangles: appended.triangles,
            top: Vec::new(),
            outline: outline.clone(),
        };
        let deviation = i64::from(appended.rounded);
        let displays = (0..2)
            .map(|lod| Display {
                lod,
                deviation,
                mesh: mesh.clone(),
                outline: outline.clone(),
                top: Vec::new(),
                parts: vec![part.clone()],
                plan: Vec::new(),
                lines: Vec::new(),
            })
            .collect();
        Ok(Built {
            body: serde_json::to_vec(&asked).unwrap_or_default(),
            bounds,
            names: names(op, &plan)?,
            displays,
        })
    }
}
