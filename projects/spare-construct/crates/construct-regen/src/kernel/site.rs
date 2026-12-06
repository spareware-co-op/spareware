//! A site on the engine (job 14.16, CON-A17-F1-P1): the ground as one solid, made in one
//! [`Engine::polyhedron`] from its facets: each triangle of its surface ([`SitePlan::faces`]) as it
//! is; the bottom, its outline ([`SitePlan::outline`]) flat at the bottom's elevation
//! ([`SitePlan::bottom`]); and one upright side for each edge of the outline. One operation however
//! many triangles, where a loft of each and a union of the pieces would be as many operations as
//! triangles, each over the whole solid so far. The solid is the engine's, so the kernel's checker
//! has passed it, as the seam's contract says; the facets close up because construct-site's
//! outline is the surface's own edge, and the engine refuses them by name if not.
//!
//! A tile of pieces (a site with a longest side kept, note CON-A17-F1-P4) is its solids
//! ([`SitePlan::pieces`]), each one [`Engine::polyhedron`]: its triangles; its bottom, its one ring
//! flat at the bottom's elevation, or, for a solid with a hole, each of its triangles laid flat
//! there; and an upright side for each edge of each of its rings. A tile with no ground
//! asks the engine nothing and draws nothing; its bounds are its cell's square at the bottom's
//! elevation.
//!
//! - Names (chapter 20.2), under the recipe's operation: `bottom`, `top`, and `side.<k>` for each
//!   edge of the outline in its order, or `side.<r>.<k>` for each edge of each solid's rings
//!   ([`SitePlan::roles`]).
//! - The body's bytes: what the engine was asked (each facet's corners, in the engine's steps,
//!   solid after solid).
//! - Displays: levels 0 and 1 the same mesh, in whole millimetres, each coordinate the nearest
//!   millimetre to the engine's grid point, as a floor's; a level that rounded anything strays by
//!   1 mm. One part for each solid, of its sub-division's material ([`Piece::ground`]) or the
//!   site's, function `ground`, its outline the
//!   ground's edge in plan (a solid's first ring running anticlockwise); the display's outline is
//!   the first part's (a display's outline is one polygon). Every elevation is from the project's zero, so the shape stands where its points do.
//!
//! Depends on the parent module's units, naming and errors, its child `floor`'s mesh helpers, and
//! [`crate::site_plan`]. Interim: as the parent module's (the engine behind the seam, the body's
//! bytes being the engine's request, names written from the recipe, not read from the body).

use super::floor::{Extent, append};
use super::{Kernel, Units, as_steps, fault, from_engine, name, op_id, too_big};
use crate::floor_plan;
use crate::site_plan::{Piece, SitePlan};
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

/// The facets of one solid of a tile of pieces, `piece`, over a flat bottom at `bottom`, each
/// anticlockwise seen from outside: each triangle as it is; the bottom, its one ring flat at the
/// bottom's elevation run the other way round, or, for a solid of more than one ring, each
/// triangle laid flat there the other way round; and for each edge of each ring,
/// from corner `a` to the next, `b`, its upright side: `a` and `b` at the bottom, then `b` and `a`
/// on the ground.
fn piece_facets(piece: &Piece, bottom: i64, units: Units) -> Result<Vec<Facet>, GeometryError> {
    let at = |[x, y, z]: [i64; 3]| -> Result<P3, GeometryError> {
        P3::new(units.from_q0(x)?, units.from_q0(y)?, units.from_q0(z)?).map_err(|_| too_big())
    };
    let low = |[x, y, _]: [i64; 3]| at([x, y, bottom]);
    let mut out = Vec::new();
    for face in &piece.faces {
        out.push(Facet {
            corners: face.iter().map(|&p| at(p)).collect::<Result<_, _>>()?,
        });
    }
    match piece.rings.as_slice() {
        [ring] => out.push(Facet {
            corners: ring
                .iter()
                .rev()
                .map(|&p| low(p))
                .collect::<Result<_, _>>()?,
        }),
        _ => {
            for face in &piece.faces {
                out.push(Facet {
                    corners: face
                        .iter()
                        .rev()
                        .map(|&p| low(p))
                        .collect::<Result<_, _>>()?,
                });
            }
        }
    }
    for ring in &piece.rings {
        let next = ring.iter().cycle().skip(1);
        for (&a, &b) in ring.iter().zip(next) {
            out.push(Facet {
                corners: vec![low(a)?, low(b)?, at(b)?, at(a)?],
            });
        }
    }
    Ok(out)
}

/// The edge `ring` draws in plan, each corner the nearest millimetre.
fn plan_mm(ring: &[[i64; 3]]) -> Vec<[i64; 2]> {
    ring.iter()
        .map(|&[x, y, _]| [floor_plan::nearest_mm(x).0, floor_plan::nearest_mm(y).0])
        .collect()
}

/// Twice the area `ring` encloses in plan, above zero anticlockwise. Corners within 2^40, so each
/// product is within 2^82 and the sum of fewer than 2^40 of them within 2^122.
fn twice_area(ring: &[[i64; 3]]) -> i128 {
    let next = ring.iter().cycle().skip(1);
    ring.iter().zip(next).fold(0_i128, |sum, (p, q)| {
        let cross = i128::from(p[0])
            .saturating_mul(i128::from(q[1]))
            .saturating_sub(i128::from(q[0]).saturating_mul(i128::from(p[1])));
        sum.saturating_add(cross)
    })
}

/// A solid to ask the engine for: its facets, the edge its part draws, and its material.
type Solid = (Vec<Facet>, Vec<[i64; 2]>, String);

/// Each solid of `plan` to ask the engine for: the site's one, or each piece's, of its ground's
/// material.
fn solids_of(plan: &SitePlan, units: Units) -> Result<Vec<Solid>, GeometryError> {
    Ok(match &plan.pieces {
        None => vec![(
            facets(plan, units)?,
            plan_mm(&plan.outline),
            plan.material.clone(),
        )],
        Some((pieces, _)) => pieces
            .iter()
            .map(|piece| {
                let outer = piece
                    .rings
                    .iter()
                    .find(|ring| twice_area(ring) > 0)
                    .map_or_else(Vec::new, |ring| plan_mm(ring));
                let material = piece
                    .ground
                    .and_then(|g| plan.grounds.get(g))
                    .map_or_else(|| plan.material.clone(), |g| g.material.clone());
                Ok((piece_facets(piece, plan.bottom, units)?, outer, material))
            })
            .collect::<Result<_, GeometryError>>()?,
    })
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
        let solids = solids_of(&plan, units)?;
        let asked = Asked {
            facets: solids
                .iter()
                .flat_map(|(facets, _, _)| facets)
                .map(|f| as_steps(&f.corners))
                .collect(),
        };
        let mut mesh = Mesh {
            positions: Vec::new(),
            indices: Vec::new(),
        };
        let mut extent: Extent = None;
        let mut parts = Vec::with_capacity(solids.len());
        let mut rounded = false;
        {
            let mut engine = self
                .engine
                .lock()
                .map_err(|_| fault("EngineUnavailable", "an earlier build stopped part way"))?;
            for (facets, outline, material) in solids {
                let solid = engine.polyhedron(&facets).map_err(from_engine)?;
                let shown = engine.mesh(&solid).map_err(from_engine)?;
                let appended = append(&mut mesh, &shown, units, &mut extent)?;
                rounded |= appended.rounded;
                parts.push(Part {
                    material,
                    function: "ground".to_owned(),
                    triangles: appended.triangles,
                    outline,
                });
            }
        }
        let bounds = match (extent, &plan.pieces) {
            (Some((lo, hi)), _) => Bounds {
                min: lo.map(|s| units.floor_mm(s)),
                max: hi.map(|s| units.ceil_mm(s)),
            },
            // A tile with no ground stands at its cell, at the bottom's elevation.
            (None, Some((pieces, [x0, y0, x1, y1]))) if pieces.is_empty() => {
                let z = units.from_q0(plan.bottom)?;
                Bounds {
                    min: [
                        units.floor_mm(units.from_q0(*x0)?),
                        units.floor_mm(units.from_q0(*y0)?),
                        units.floor_mm(z),
                    ],
                    max: [
                        units.ceil_mm(units.from_q0(*x1)?),
                        units.ceil_mm(units.from_q0(*y1)?),
                        units.ceil_mm(z),
                    ],
                }
            }
            (None, _) => return Err(fault("EmptyShape", "a site with no volume")),
        };
        let outline = parts
            .first()
            .map(|part| part.outline.clone())
            .unwrap_or_default();
        let deviation = i64::from(rounded);
        let displays = (0..2)
            .map(|lod| Display {
                lod,
                deviation,
                mesh: mesh.clone(),
                outline: outline.clone(),
                parts: parts.clone(),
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
