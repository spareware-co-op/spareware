//! A beam on the engine (job 18.1, CON-A5-F1-P2): one solid, its section stood at its line's start
//! swept along the line ([`crate::beam_plan`], construct-beams' `Sweep`), holes and all: through
//! [`Engine::extrude`] along a level run, and along a run that rises lofted to the same section
//! moved along it, less its holes ([`Engine::loft`], [`Engine::subtract`]). The solid is the
//! engine's, so the kernel's checker has passed it, as the seam's contract says.
//!
//! - Names (chapter 20.2), under the recipe's operation: `base` where the sweep starts, `top` where
//!   it ends, and `side.<k>` round the section's outline and then round each hole
//!   ([`BeamPlan::roles`]), each with the plane its face lies on for a drawing to cut
//!   ([`solids`]).
//! - The body's bytes: what the engine was asked (the section's rings and the run, in the engine's
//!   steps, and `lofted` for a run that rises).
//! - Displays: levels 0 and 1 the same mesh, in whole millimetres, each coordinate the nearest
//!   millimetre to the engine's grid point; a level that rounded anything strays by 1 mm. One part,
//!   of the beam's material and the function `structure`, so a page colours it as a column. The
//!   outline is its footprint in plan.
//!
//! Depends on the parent module's units, naming and errors, its child `floor`'s mesh helpers, the
//! curtain wall's swept faces and [`crate::beam_plan`]. Interim: as the parent module's (the engine
//! behind the seam, the body's bytes being the engine's request, names written from the recipe,
//! not read from the body).

use super::curtain::swept_faces;
use super::floor::{Extent, append, shifted};
use super::{
    Kernel, KernelSolid, LayerSolid, Units, as_steps, fault, from_engine, name, op_id, too_big,
};
use crate::beam_plan::BeamPlan;
use crate::floor_plan;
use construct_model::geometry::{
    Bounds, Built, Display, FaceName, GeometryError, Mesh, Part, Recipe,
};
use engine_geometry::value::engine::{Engine, Profile, Section};
use engine_geometry::value::grid::P3;
use engine_geometry::value::op::OpId;
use serde::Serialize;

/// A beam's body bytes: what the engine was asked.
#[derive(Serialize)]
struct Asked {
    extrude: Vec<[i64; 3]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    holes: Vec<Vec<[i64; 3]>>,
    by: [i64; 3],
    /// Whether the section was lofted along a run that rises rather than extruded ([`swept`]).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    lofted: bool,
}

/// The names of a beam's faces, sorted by name.
pub(super) fn names(op: OpId, plan: &BeamPlan) -> Result<Vec<FaceName>, GeometryError> {
    let mut names = plan
        .roles()
        .iter()
        .map(|role| name(op, role))
        .collect::<Result<Vec<_>, _>>()?;
    names.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(names)
}

/// The section and the run as the engine takes them, in its steps.
fn extrusion(plan: &BeamPlan, units: Units) -> Result<(Profile, [i64; 3]), GeometryError> {
    let point = |[x, y, z]: [i64; 3]| {
        P3::new(units.from_q0(x)?, units.from_q0(y)?, units.from_q0(z)?).map_err(|_| too_big())
    };
    let ring = |r: &[[i64; 3]]| r.iter().map(|&p| point(p)).collect::<Result<Vec<_>, _>>();
    let [bx, by, bz] = plan.sweep.by;
    Ok((
        Profile {
            outer: ring(&plan.sweep.outer)?,
            holes: plan
                .sweep
                .holes
                .iter()
                .map(|h| ring(h))
                .collect::<Result<_, _>>()?,
        },
        [units.from_q0(bx)?, units.from_q0(by)?, units.from_q0(bz)?],
    ))
}

/// A beam's solid on the engine: its section extruded along a level run ([`Engine::extrude`]).
/// Along a run that rises, the section lofted to the same section moved along the run
/// ([`Engine::loft`]: every wall flat, joining each corner to the same corner moved), less each
/// hole lofted the same way from a whole run before the start to a whole run past the end
/// ([`Engine::subtract`]: the cutter's walls are the hole's, and none of its faces lies on a
/// cap): an extrusion along a vector that rises is not every engine's (the server's answers one
/// with a surface the kernel has no kind for), as a sloped rail's and a sloped floor layer's are
/// built.
fn swept<E: Engine>(
    engine: &mut E,
    profile: &Profile,
    by: [i64; 3],
) -> Result<E::Solid, GeometryError> {
    if by[2] == 0 {
        return engine.extrude(profile, by).map_err(from_engine);
    }
    let section = |ring: &[P3], d: [i64; 3]| shifted(ring, d).map(|corners| Section { corners });
    let mut solid = engine
        .loft(&[
            section(&profile.outer, [0, 0, 0])?,
            section(&profile.outer, by)?,
        ])
        .map_err(from_engine)?;
    let times = |k: i64| {
        let at = |c: i64| c.checked_mul(k).ok_or_else(too_big);
        Ok::<_, GeometryError>([at(by[0])?, at(by[1])?, at(by[2])?])
    };
    let (behind, past) = (times(-1)?, times(2)?);
    for hole in &profile.holes {
        let cutter = engine
            .loft(&[section(hole, behind)?, section(hole, past)?])
            .map_err(from_engine)?;
        solid = engine.subtract(&solid, &cutter).map_err(from_engine)?;
    }
    Ok(solid)
}

/// The solid of a beam for a drawing to cut: one, of its material and the function `structure`,
/// with the plane of each named face.
///
/// # Errors
///
/// [`BeamPlan::of`]'s refusals and the engine's own.
pub(super) fn solids<E: Engine>(
    engine: &mut E,
    recipe: &Recipe,
    units: Units,
) -> Result<Vec<LayerSolid<E::Solid>>, GeometryError> {
    let plan = BeamPlan::of(recipe)?;
    let op = op_id(recipe)?;
    let (profile, by) = extrusion(&plan, units)?;
    let solid = swept(engine, &profile, by)?;
    let named = |role: &str| name(op, role);
    Ok(vec![LayerSolid {
        function: "structure".to_owned(),
        material: Some(plan.material.clone()),
        solid: KernelSolid {
            solid,
            faces: swept_faces(&profile, by, &named)?,
        },
    }])
}

impl<E: Engine> Kernel<E> {
    /// Builds a filled beam recipe, as the module header says.
    ///
    /// # Errors
    ///
    /// [`BeamPlan::of`]'s refusals; `NotAHost` when anything is hosted on it; `NotOnTheGrid` for a
    /// length that is not whole steps of the engine; and the engine's own.
    pub(super) fn build_beam(
        &self,
        recipe: &Recipe,
        hosted: usize,
    ) -> Result<Built, GeometryError> {
        let plan = BeamPlan::of(recipe)?;
        if hosted > 0 {
            return Err(fault("NotAHost", "nothing is hosted on a beam"));
        }
        let units = self.units;
        let op = op_id(recipe)?;
        let (profile, by) = extrusion(&plan, units)?;
        let asked = Asked {
            extrude: as_steps(&profile.outer),
            holes: profile.holes.iter().map(|h| as_steps(h)).collect(),
            by,
            lofted: by[2] != 0,
        };
        let mut mesh = Mesh {
            positions: Vec::new(),
            indices: Vec::new(),
        };
        let mut extent: Extent = None;
        let (rounded, triangles) = {
            let mut engine = self
                .engine
                .lock()
                .map_err(|_| fault("EngineUnavailable", "an earlier build stopped part way"))?;
            let solid = swept(&mut *engine, &profile, by)?;
            let shown = engine.mesh(&solid).map_err(from_engine)?;
            let appended = append(&mut mesh, &shown, units, &mut extent)?;
            (appended.rounded, appended.triangles)
        };
        let (lo, hi) = extent.ok_or_else(|| fault("EmptyShape", "a beam with no volume"))?;
        let bounds = Bounds {
            min: lo.map(|s| units.floor_mm(s)),
            max: hi.map(|s| units.ceil_mm(s)),
        };
        let outline: Vec<[i64; 2]> = plan
            .sweep
            .footprint
            .iter()
            .map(|&[x, y]| [floor_plan::nearest_mm(x).0, floor_plan::nearest_mm(y).0])
            .collect();
        let deviation = i64::from(rounded);
        let part = Part {
            material: plan.material.clone(),
            function: "structure".to_owned(),
            triangles,
            outline: outline.clone(),
        };
        let displays = (0..2)
            .map(|lod| Display {
                lod,
                deviation,
                mesh: mesh.clone(),
                outline: outline.clone(),
                parts: vec![part.clone()],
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
