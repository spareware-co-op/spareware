//! A floor on the engine (job 4.3, CON-A4-F4-P1): one solid per layer of a filled `floor` recipe
//! ([`crate::floor_plan`]), each the extrusion of the floor's boundary, holes and all, from the
//! layer's bottom face straight up to its top.
//!
//! What it builds:
//!
//! - A solid for each layer with a thickness, top first: the profile of the outer loop with every
//!   hole in it, on the plane of the layer's bottom face, extruded up by the layer's thickness
//!   through [`Engine::extrude`]. The floor's top face is at `z = 0` and its layers hang below
//!   (the level rule: its built row holds the height its top face stands at). A layer of no
//!   thickness (a membrane) is a face between its neighbours and has no solid. Each solid is the
//!   engine's, so the kernel's checker has passed it, as the seam's contract says.
//! - A sloped floor (job 5.2): the same, each layer's bottom face the floor's loops lifted onto
//!   the sloped plane (every corner at its top's height, [`FloorPlan::top_at`], let down by the
//!   depth of the layer's bottom face, measured square to the slope, piece A113: grid points on
//!   one plane parallel to the top, as construct-slabs' `Shape` and `square` worked out) and lofted
//!   to the same loop moved straight up by the difference of its faces' depths ([`Engine::loft`],
//!   every wall upright and flat), each hole cut through by its own loft ([`Engine::subtract`]); so
//!   each layer is its thickness square to the slope and its side faces upright. The engine answers
//!   an extrusion of a profile that is not level with a curved surface, so a sloped layer is not
//!   asked for as one.
//! - Slab edges (job 5.2): each piece of [`FloorPlan::edges`], a downturn as its foot extruded
//!   straight up to the floor's underside ([`Engine::extrude`]) and a thickened edge as its foot
//!   lofted to its top ([`Engine::loft`]: every wall of it flat), united in order with the lowest
//!   layer's solid ([`Engine::unite`], the engine's flat-faced boolean), so the lowest layer's
//!   part holds them in its material. A union the engine does not answer is the engine's refusal,
//!   never a floor built without its edges.
//! - Names (chapter 20.2), under the recipe's operation as every shape's are, so a rebuilt or
//!   reshaped floor keeps them: `top` and `bottom`, the floor's outer faces; `face.<k>` between
//!   layer `k - 1` and layer `k`, for `k` from 1, as a layered wall's faces between its layers;
//!   `side.<edge ID>` for the side each edge of each loop sweeps, named by the edge's own
//!   permanent ID (construct-slabs' `Segment`), so a boundary drawn again with the same edges keeps
//!   its sides' names; and `edge.<edge ID>` for each slab edge. Each layer's piece of a side
//!   carries the floor's name for it, as a layered wall's pieces of its ends do.
//! - Openings and shafts (job 4.2, CON-A4-F3-P2): each floor opening hosted in it and each shaft
//!   the regenerator hands it (one passing wholly through its thickness) is one more hole in every
//!   layer's profile, so it is cut through every layer by the floor's own extrusion, with no
//!   second cutter. Their outlines are fitted first by construct-openings' `fit_in_floor`, which is
//!   the floor's own boundary checks with them as more holes: each refusal names the opening or the
//!   shaft and says why, before the engine is asked, and [`fits`] asks the same without building.
//!   A shaft beside the floor in plan is passed over. Their sides are named as a tool's faces,
//!   `tool(<key>).side.<i>`, under the floor's operation. A sloped floor or one with slab edges
//!   that an opening or a shaft would cut is refused by name instead (job 5.2: the cutters are
//!   level outlines and the slope's layers and the edges' pieces are not, so a cut through them is
//!   not built until it is built exactly; [`SHAPED_FLOOR_CUT`], the interim register's row).
//! - Placed families (piece A146, job 14.17): each family on the floor's top face or its underside
//!   (construct-regen's `Hosting::AtPoint`) cuts from the layers what its voids reach
//!   (construct-families' `voids`, each an upright prism, turned or seated as the family stands and
//!   put at its point): a void through the whole thickness is a hole, one that ends inside it a
//!   recess (a floor waste's sump, a recessed light's pocket). Each solid a void reaches, a layer
//!   or a downturn slab edge whose shape its outline shares area with (touching it is not reaching
//!   it, the child module `meet`), is cut by [`Engine::subtract`] of its outline extruded from a
//!   grid step under the solid's bottom face (or the void's own lower face where that is inside it)
//!   to a step over its top face (or the void's upper face), so no face of a cutter lies on a level
//!   face of the solid. Voids that meet in a solid, a family's own (an upright void's cells) or two
//!   families', are one cutter there, their extrusions united first ([`Engine::unite`]), so no
//!   cutter's face lies on a face another cut made. The lowest layer is cut before its slab edges
//!   are united with it, each edge cut the same way before it is. A void that misses the floor's
//!   thickness cuts nothing. Its outline is fitted first by construct-openings' `fit_in_floor`,
//!   one void at a time against the floor's boundary and its openings and shafts, so it lies
//!   inside the floor and meets no hole: each refusal names the family. Their faces are named as a
//!   tool's, `tool(<key>).<void>.<n>.side.<i>` (`n` the prism of the void, `i` the side), each where
//!   some of it is left in a solid (a side inside another void's cutter, or against one, is not),
//!   and `.bottom` or `.top` for its own lower or upper face where a cut leaves some of it inside a
//!   layer or a slab edge (a void that ends on a layer's face leaves that face, the layer's). A
//!   sloped or shape-edited floor with a family's void reaching it is refused by name, as an
//!   opening through one is, and so is a void that would cut a thickened slab edge, whose inner
//!   face slopes, so a void ending in it or crossing it would leave corners off the grid
//!   ([`SHAPED_FLOOR_CUT`], the interim register's rows).
//! - The body's bytes: what the engine was asked for each layer (its function, its material, its
//!   outer loop and holes and the vector, in the engine's steps, and the lowest layer's slab
//!   edges, each its extrusion or its loft, and each family's recess or hole in a layer or an
//!   edge: its outline, from where and how far it was extruded), and the keys of what was cut.
//! - Displays: levels 0 and 1 the same mesh, its openings cut, the layers' meshes one
//!   after another, in whole millimetres, each coordinate the nearest millimetre to the engine's
//!   grid point (a corner at 12.5 mm is not on one); a level that rounded anything strays by 1 mm.
//!   Each layer with a thickness is a part ([`Part`]): its material, its function, its triangles
//!   in the mesh and, seen from above, the outer loop, as a layered wall's layers are, so a page
//!   colours each layer by its material. The outline is the outer loop, each corner the nearest
//!   millimetre; holes are not in it nor in a part's outline (a display's outline is one polygon),
//!   so a plan draws a floor's holes from its record. The bounds are rounded outward.
//!
//! - A shape-edited floor (job 14.15): each layer that follows its top face, and its variable
//!   layer, is the top face's triangles lofted and united (the child module `edited`); a layer
//!   below the variable one is extruded flat as on a plain floor. Openings and shafts through such
//!   a floor are refused by name as through a sloped one ([`SHAPED_FLOOR_CUT`]).
//!
//! Depends on the parent module's units, naming and errors, and [`crate::floor_plan`]. Interim: as
//! the parent module's (the engine behind the seam, the body's bytes being the engine's request,
//! names written from the recipe, not read from the body); an arc edge is refused before it gets
//! here (construct-slabs, the interim register's row) until the kernel's exact sweep takes arcs.

mod edited;
mod meet;
pub(super) mod recess;

use super::opening::{Hosted, tool_names};
use super::{Kernel, Units, as_steps, fault, from_engine, name, op_id, too_big};
use crate::families::{self, FamilySource};
use crate::floor_plan::{self, FloorPlan, PlanCorner};
use construct_model::geometry::{
    Bounds, Built, Display, FaceName, GeometryError, Mesh, Part, Recipe,
};
use construct_openings::{Cutter, Named, OpeningError, fit_in_floor, is_floor_opening, is_shaft};
use edited::Stand;
use engine_geometry::value::engine::{DisplayMesh, Engine, Profile, Section};
use engine_geometry::value::grid::P3;
use engine_geometry::value::op::OpId;
use recess::Recess;
use serde::Serialize;
use std::collections::BTreeSet;

/// A floor's body bytes: what the engine was asked for each layer, and the keys of the openings and
/// shafts cut through it, in order. A floor with none writes no `cut`, so its bytes are as they
/// were before floors had openings.
#[derive(Serialize)]
struct Asked {
    layers: Vec<AskedLayer>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    cut: Vec<String>,
}

/// An outline cut through every layer of a floor: the opening's or shaft's key, what a refusal
/// calls it, its operation, and its corners in the engine's steps in the floor's frame, clockwise
/// seen from above as a hole's are.
struct FloorCut {
    key: String,
    who: String,
    op: OpId,
    ring: Vec<[i64; 2]>,
}

/// A void of a placed family cut from the layers it reaches: the family's key, what a refusal
/// calls it, its operation, the role its faces are named under (`<void>.<n>`), its corners in the
/// engine's steps in the floor's frame, anticlockwise seen from above, and the heights of its lower
/// and upper faces in that frame.
struct FamilyCut {
    key: String,
    who: String,
    op: OpId,
    role: String,
    ring: Vec<[i64; 2]>,
    low: i64,
    high: i64,
}

/// What a cut left of each void's own faces in a solid of the floor (a layer or a slab edge): the
/// voids, by index, whose lower or upper face some of is left inside one (a recess's floor, a
/// pocket's top; a void that ends on a face of a layer leaves that face, which is the layer's, not
/// the void's), and each void's sides, by index, some of which is left in one.
#[derive(Default)]
struct Inside {
    bottoms: Vec<usize>,
    tops: Vec<usize>,
    sides: BTreeSet<(usize, usize)>,
}

/// What cuts a floor: the outlines cut through every layer, and the families' voids.
struct Cuts {
    through: Vec<FloorCut>,
    families: Vec<FamilyCut>,
}

/// One family's recess or hole in one layer as the engine was asked for it: its outline where the
/// extrusion starts and how far it goes.
#[derive(Serialize)]
struct AskedRecess {
    key: String,
    extrude: Vec<[i64; 3]>,
    by: [i64; 3],
    /// United with the cutter before it, which it meets (written only when it is).
    #[serde(skip_serializing_if = "Option::is_none")]
    united: Option<bool>,
}

/// The code of the refusal of an opening or a shaft that would cut a sloped floor or one with slab
/// edges, and of a family's void that would cut a sloped or shape-edited floor or a thickened slab
/// edge (the interim register's rows); construct-regen's `hosting` refuses a family put on such a
/// floor with it too.
pub const SHAPED_FLOOR_CUT: &str = "ShapedFloorCut";

/// What the floor's refusals call it: the builder is handed its recipe, not its record.
const THIS_FLOOR: &str = "its floor";

fn refusal(error: &OpeningError) -> GeometryError {
    fault(error.code(), error.to_string())
}

/// A loop's corners in the engine's steps.
fn engine_ring(corners: &[PlanCorner], units: Units) -> Result<Vec<[i64; 2]>, GeometryError> {
    corners
        .iter()
        .map(|c| {
            let [x, y] = c.at;
            Ok([units.from_q0(x)?, units.from_q0(y)?])
        })
        .collect()
}

/// Twice the signed area of a ring of engine steps: above 0 anticlockwise.
fn twice_area(ring: &[[i64; 2]]) -> i128 {
    let mut twice = 0_i128;
    for (at, &[x0, y0]) in ring.iter().enumerate() {
        let [x1, y1] = ring
            .get(at.saturating_add(1))
            .or_else(|| ring.first())
            .copied()
            .unwrap_or([x0, y0]);
        twice = twice.saturating_add(
            i128::from(x0)
                .saturating_mul(i128::from(y1))
                .saturating_sub(i128::from(x1).saturating_mul(i128::from(y0))),
        );
    }
    twice
}

/// The outlines of `hosted` that cut a floor of `plan`, in the order of their keys, each where its
/// place in the floor's frame puts it (a floor opening's is drawn in that frame, at no offset; a
/// shaft's is moved by its place), checked by construct-openings' [`fit_in_floor`], which also
/// passes over a shaft beside the floor in plan.
///
/// A placed family's voids are found in `families` ([`family_cuts`]) and fitted one at a time.
///
/// # Errors
/// `NotAnOpening` for anything hosted on a floor that is none of these; construct-openings'
/// refusals of an outline and of its fit, each naming the element and why; [`family_cuts`]'s.
fn floor_cuts(
    plan: &FloorPlan,
    hosted: &[Hosted<'_>],
    units: Units,
    families: &dyn FamilySource,
) -> Result<Cuts, GeometryError> {
    let mut cutters = Vec::with_capacity(hosted.len());
    let mut voids = Vec::new();
    for h in hosted {
        if families::is_instance(h.recipe) {
            voids.extend(family_cuts(plan, h, units, families)?);
            continue;
        }
        if !is_floor_opening(h.recipe) && !is_shaft(h.recipe) {
            return Err(fault(
                "NotAnOpening",
                format!(
                    "{}: a {} is not cut through a floor; only an opening.floor, a shaft or a \
                     placed family is",
                    super::opening::who(h.recipe, h.key),
                    h.recipe.op
                ),
            ));
        }
        let element = construct_openings::named(h.key, h.recipe);
        let outline = construct_openings::outline_of(h.key, h.recipe).map_err(|e| refusal(&e))?;
        let mut corners = Vec::with_capacity(outline.corners().len());
        for [x, y] in outline.corners() {
            corners.push([
                units
                    .from_q0(x.steps())?
                    .checked_add(h.at.x.get())
                    .ok_or_else(too_big)?,
                units
                    .from_q0(y.steps())?
                    .checked_add(h.at.y.get())
                    .ok_or_else(too_big)?,
            ]);
        }
        cutters.push(Cutter { element, corners });
    }
    if cutters.is_empty() && voids.is_empty() {
        return Ok(Cuts {
            through: Vec::new(),
            families: Vec::new(),
        });
    }
    let outer = engine_ring(plan.outer(), units)?;
    let holes = plan
        .holes()
        .iter()
        .map(|hole| engine_ring(hole, units))
        .collect::<Result<Vec<_>, _>>()?;
    let cutting = fit_in_floor(THIS_FLOOR, &outer, &holes, &cutters).map_err(|e| refusal(&e))?;
    let families = fit_voids(plan, units, (&outer, &holes), (&cutters, &cutting), voids)?;
    // Job 5.2: a cutter is a level outline cut straight through every layer, and a sloped floor's
    // layers and a slab edge's piece are not level: a cut through either is refused by name, never
    // built wrongly, until it is built exactly.
    if let Some(at) = cutting.first() {
        let shaped = if !plan.tops.is_empty() {
            Some(("a slope", "the slope"))
        } else if !plan.edges.is_empty() {
            Some(("slab edges", "the slab edges"))
        } else if !plan.faces.is_empty() {
            Some(("an edited shape", "the shape edits (reset its shape)"))
        } else {
            None
        };
        if let (Some((shaped, away)), Some(cutter)) = (shaped, cutters.get(*at)) {
            return Err(fault(
                SHAPED_FLOOR_CUT,
                format!(
                    "{}: it would be cut through a floor with {shaped}, and a floor with {shaped} is not cut by openings and shafts yet: take {away} away, or put the opening or shaft elsewhere",
                    cutter.element,
                ),
            ));
        }
    }
    let mut cuts = Vec::with_capacity(cutting.len());
    for at in cutting {
        let (Some(h), Some(cutter)) = (hosted.get(at), cutters.get(at)) else {
            continue;
        };
        let mut ring = cutter.corners.clone();
        if twice_area(&ring) > 0 {
            ring.reverse();
        }
        cuts.push(FloorCut {
            key: h.key.to_owned(),
            who: cutter.element.to_string(),
            op: op_id(h.recipe)?,
            ring,
        });
    }
    Ok(Cuts {
        through: cuts,
        families,
    })
}

/// The voids of the placed family `h` that reach a floor of `plan`, each an upright prism of
/// construct-families' `voids` turned (or seated) as the family stands and put at its place in
/// the floor's frame, in the engine's steps. A prism that misses the floor's thickness, wholly
/// above its top face or below its bottom (its lowest slab edge's foot where that is under its
/// underside), is passed over.
///
/// # Errors
/// [`families::Instance::of`]'s and [`families::resolve`]'s refusals; `FamilyRefused` for voids
/// that do not solve or a void that is not cut as upright prisms, naming the family and the void;
/// `TooBig` beyond the engine's range.
fn family_cuts(
    plan: &FloorPlan,
    h: &Hosted<'_>,
    units: Units,
    families: &dyn FamilySource,
) -> Result<Vec<FamilyCut>, GeometryError> {
    let instance = families::Instance::of(h.recipe)?;
    let resolved = families::resolve(families, &instance)?;
    let solved = construct_families::voids(&resolved.recipe, &resolved.values)
        .map_err(|e| families::evaluation_refused(&resolved.recipe, &e))?;
    let underside = units
        .from_q0(plan.total().ok_or_else(too_big)?)?
        .checked_neg()
        .ok_or_else(too_big)?;
    // The floor reaches down to its lowest slab edge's foot where that is under its underside: a
    // void wholly under the underside still cuts a downturn edge it reaches into.
    let mut bottom = underside;
    for edge in &plan.edges {
        bottom = bottom.min(EdgeShape::of(edge, units)?.heights[0]);
    }
    let at = |c: i64, by: i64| c.checked_add(by).ok_or_else(too_big);
    let mut cuts = Vec::new();
    for void in &solved.voids {
        let refused = |why: construct_families::Reason| {
            fault(
                "FamilyRefused",
                format!("family {}: void {}: {why}", resolved.recipe.name, void.key),
            )
        };
        for (n, prism) in void.upright().iter().enumerate() {
            let put = match &instance.seat {
                Some(seat) => prism.seated(seat),
                None => prism.turned(instance.turn),
            }
            .map_err(refused)?;
            let low = at(units.from_q0(put.low.steps())?, h.at.z.get())?;
            let high = at(units.from_q0(put.high.steps())?, h.at.z.get())?;
            if high <= bottom || low >= 0 {
                continue;
            }
            let mut ring = Vec::with_capacity(put.plan.len());
            for [x, y] in &put.plan {
                let (x, y) = (
                    at(units.from_q0(x.steps())?, h.at.x.get())?,
                    at(units.from_q0(y.steps())?, h.at.y.get())?,
                );
                // Every corner is a grid point of the engine, as the plan tests take it.
                P3::new(x, y, low)
                    .and_then(|_| P3::new(x, y, high))
                    .map_err(|_| too_big())?;
                ring.push([x, y]);
            }
            cuts.push(FamilyCut {
                key: h.key.to_owned(),
                who: Named::family(h.key).to_string(),
                op: op_id(h.recipe)?,
                role: format!("{}.{n}", void.key),
                ring,
                low,
                high,
            });
        }
    }
    Ok(cuts)
}

/// `voids`, each fitted in a floor of `plan` (loops `outer` and `holes`, engine steps) with the
/// openings and shafts that cut it (`cutting` of `cutters`) by construct-openings' `fit_in_floor`:
/// one void at a time, so a family's voids may meet each other and another family's, never the
/// floor's edge, its holes or its openings. A sloped or shape-edited floor is refused by name, and
/// so is a void that would cut a thickened slab edge (one that shares area with its shape, a
/// height with it).
///
/// # Errors
/// construct-openings' refusals, each naming the family; [`SHAPED_FLOOR_CUT`].
fn fit_voids(
    plan: &FloorPlan,
    units: Units,
    (outer, holes): (&[[i64; 2]], &[Vec<[i64; 2]>]),
    (cutters, cutting): (&[Cutter], &[usize]),
    mut voids: Vec<FamilyCut>,
) -> Result<Vec<FamilyCut>, GeometryError> {
    // In the order of their families' keys, as openings are cut, each family's in its own order.
    voids.sort_by(|a, b| a.key.cmp(&b.key));
    if let Some(first) = voids.first()
        && (!plan.tops.is_empty() || !plan.faces.is_empty())
    {
        return Err(fault(
            SHAPED_FLOOR_CUT,
            format!(
                "{}: its voids would cut a sloped or shape-edited floor, and such a floor is not \
                 cut by a family yet: put the family on a flat floor",
                first.who
            ),
        ));
    }
    let mut with: Vec<Cutter> = cutting
        .iter()
        .filter_map(|&at| cutters.get(at))
        .map(|c| Cutter {
            element: c.element.clone(),
            corners: c.corners.clone(),
        })
        .collect();
    for void in &voids {
        with.push(Cutter {
            element: Named::family(&void.key),
            corners: void.ring.clone(),
        });
        fit_in_floor(THIS_FLOOR, outer, holes, &with).map_err(|e| refusal(&e))?;
        with.pop();
    }
    // Job 5.2's interim, for a family: a thickened edge's inner face slopes, so a void ending in
    // it or crossing it would leave corners off the grid.
    for edge in &plan.edges {
        let shape = EdgeShape::of(edge, units)?;
        if !shape.lofted {
            continue;
        }
        let [low, high] = shape.heights;
        let meeting = voids.iter().find(|void| {
            void.low < high && void.high > low && meet::shares_area(&void.ring, &shape.plan)
        });
        if let Some(void) = meeting {
            return Err(fault(
                SHAPED_FLOOR_CUT,
                format!(
                    "{}: its voids would cut slab edge {}, a thickened edge whose inner face \
                     slopes, and such an edge is not cut by a family yet: put the family clear of \
                     the edge, or make it a downturn",
                    void.who, edge.id
                ),
            ));
        }
    }
    Ok(voids)
}

/// A slab edge's shape, in the engine's steps: its plan (its foot's, which is its top's for a
/// downturn; the convex hull round both for a thickened edge, whose sides are flat), the heights of
/// its lowest and highest corners, and whether it is lofted (thickened).
struct EdgeShape {
    plan: Vec<meet::Point>,
    heights: [i64; 2],
    lofted: bool,
}

impl EdgeShape {
    fn of(edge: &floor_plan::PlanEdge, units: Units) -> Result<EdgeShape, GeometryError> {
        let (top, foot) = (corners(&edge.top, units)?, corners(&edge.foot, units)?);
        let all = as_steps(&top).into_iter().chain(as_steps(&foot));
        let mut heights = [i64::MAX, i64::MIN];
        let mut points = Vec::with_capacity(8);
        for [x, y, z] in all {
            heights = [heights[0].min(z), heights[1].max(z)];
            points.push([x, y]);
        }
        let lofted = edge.top.map(|p| [p[0], p[1]]) != edge.foot.map(|p| [p[0], p[1]]);
        let plan = if lofted {
            meet::hull(&points)
        } else {
            as_steps(&foot)
                .into_iter()
                .map(|[x, y, _]| [x, y])
                .collect()
        };
        Ok(EdgeShape {
            plan,
            heights,
            lofted,
        })
    }
}

/// Whether the openings, shafts and placed families `hosted` cut a floor of `recipe` by this
/// builder's rules (a placed family's recipe found in `families`),
/// asked without the engine: what [`Kernel::build_hosting`] would refuse, in its words.
///
/// # Errors
/// [`FloorPlan::of`]'s refusals and those of [`floor_cuts`].
pub(super) fn fits(
    recipe: &Recipe,
    hosted: &[Hosted<'_>],
    units: Units,
    families: &dyn FamilySource,
) -> Result<(), GeometryError> {
    floor_cuts(&FloorPlan::of(recipe)?, hosted, units, families).map(|_| ())
}

/// The voids of the placed families among `hosted` as a floor of `recipe` is cut by them (piece
/// A146's review), each fitted as [`fit_voids`] fits it, in the order they are cut.
///
/// # Errors
/// [`FloorPlan::of`]'s refusals and those of [`floor_cuts`].
pub(super) fn recesses(
    recipe: &Recipe,
    hosted: &[Hosted<'_>],
    units: Units,
    families: &dyn FamilySource,
) -> Result<Vec<Recess>, GeometryError> {
    let cuts = floor_cuts(&FloorPlan::of(recipe)?, hosted, units, families)?;
    Ok(cuts
        .families
        .into_iter()
        .map(|cut| Recess {
            key: cut.key,
            role: cut.role,
            ring: cut.ring,
            low: cut.low,
            high: cut.high,
        })
        .collect())
}

/// One layer as the engine was asked for it. A floor without holes writes no `holes`.
#[derive(Serialize)]
struct AskedLayer {
    function: String,
    material: String,
    /// None on a layer of a shape-edited floor made of its triangles' lofts.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    extrude: Vec<[i64; 3]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    holes: Vec<Vec<[i64; 3]>>,
    by: [i64; 3],
    /// A sloped layer's: its outer loop lofted from its bottom face to its top (`extrude` to it
    /// moved by `by`), each hole cut through as its loop lofted from a step under the bottom face
    /// to a step over the top.
    #[serde(skip_serializing_if = "Option::is_none")]
    lofted: Option<bool>,
    /// The slab edges united with the lowest layer; none on any other.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    edges: Vec<AskedEdge>,
    /// A shape-edited floor's layer that follows its top or fills to its flat bottom: each
    /// triangle's loft, its lower and upper sections, united in order (job 14.15).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    faces: Vec<[Vec<[i64; 3]>; 2]>,
    /// Each family's void that reaches the layer, subtracted from it in order (piece A146).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    recesses: Vec<AskedRecess>,
}

/// The low and high grid points a mesh reaches, in the engine's steps.
pub(super) type Extent = Option<([i64; 3], [i64; 3])>;

/// The roles of a floor's faces, in order: `top`, `bottom`, the faces between its layers and the
/// side of each edge of each loop.
fn roles(plan: &FloorPlan) -> Vec<String> {
    let mut roles = vec!["top".to_owned(), "bottom".to_owned()];
    for k in 1..plan.layers.len() {
        roles.push(format!("face.{k}"));
    }
    for corner in plan.loops.iter().flatten() {
        roles.push(format!("side.{}", corner.id));
    }
    for edge in &plan.edges {
        roles.push(format!("edge.{}", edge.id));
    }
    roles
}

/// The names of a floor's faces, sorted by name.
pub(super) fn names(op: OpId, plan: &FloorPlan) -> Result<Vec<FaceName>, GeometryError> {
    let mut names = roles(plan)
        .iter()
        .map(|role| name(op, role))
        .collect::<Result<Vec<_>, _>>()?;
    names.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(names)
}

/// A count of a mesh's items, of three numbers each, as a display's triangle numbers are.
fn thirds(len: usize) -> Result<u32, GeometryError> {
    u32::try_from(len.checked_div(3).unwrap_or(0))
        .map_err(|_| fault("TooBig", "a mesh with too many points or triangles"))
}

/// What [`append`] put in a mesh: its first triangle and how many, and whether any point was
/// rounded.
pub(super) struct Appended {
    pub(super) triangles: [u32; 2],
    pub(super) rounded: bool,
}

/// The engine's mesh in whole millimetres, each coordinate the nearest millimetre, put after what
/// `into` holds; the lowest and highest steps it reaches widen `extent`. A roof's layers are put
/// together the same way ([`super::roof`]).
pub(super) fn append(
    into: &mut Mesh,
    mesh: &DisplayMesh,
    units: Units,
    extent: &mut Extent,
) -> Result<Appended, GeometryError> {
    let many = || fault("TooBig", "a mesh with too many points");
    let base = thirds(into.positions.len())?;
    let first = thirds(into.indices.len())?;
    let mut rounded = false;
    for point in &mesh.positions {
        let mut steps = [0_i64; 3];
        for (slot, &c) in steps.iter_mut().zip(point) {
            *slot = Units::whole_steps(c)?;
        }
        for &s in &steps {
            let (mm, exact) = units.nearest_mm(s);
            rounded |= !exact;
            into.positions.push(mm);
        }
        *extent = Some(match *extent {
            None => (steps, steps),
            Some((mut lo, mut hi)) => {
                for ((l, h), &s) in lo.iter_mut().zip(hi.iter_mut()).zip(&steps) {
                    *l = (*l).min(s);
                    *h = (*h).max(s);
                }
                (lo, hi)
            }
        });
    }
    let count = mesh.positions.len();
    for &index in mesh.triangles.iter().flatten() {
        if !usize::try_from(index).is_ok_and(|i| i < count) {
            return Err(fault("EngineRefused", "mesh: a triangle past its points"));
        }
        into.indices.push(index.checked_add(base).ok_or_else(many)?);
    }
    let count = thirds(into.indices.len())?.saturating_sub(first);
    Ok(Appended {
        triangles: [first, count],
        rounded,
    })
}

/// One loop's corners as grid points of the engine at height `z` (engine steps).
pub(super) fn ring(corners: &[PlanCorner], units: Units, z: i64) -> Result<Vec<P3>, GeometryError> {
    corners
        .iter()
        .map(|corner| {
            let [x, y] = corner.at;
            P3::new(units.from_q0(x)?, units.from_q0(y)?, z).map_err(|_| too_big())
        })
        .collect()
}

/// Loop `at` of the plan as grid points of the engine, each corner `depth` (grid steps, at or
/// below zero) under the top face there: on a flat floor all at `depth`, on a sloped one on the
/// plane through the corners' tops let down by `depth`, a plane still.
fn lifted_ring(
    plan: &FloorPlan,
    at: usize,
    corners: &[PlanCorner],
    units: Units,
    depth: i64,
) -> Result<Vec<P3>, GeometryError> {
    corners
        .iter()
        .enumerate()
        .map(|(k, corner)| {
            let [x, y] = corner.at;
            let z = plan.top_at(at, k).checked_add(depth).ok_or_else(too_big)?;
            P3::new(units.from_q0(x)?, units.from_q0(y)?, units.from_q0(z)?).map_err(|_| too_big())
        })
        .collect()
}

/// `points` each moved by `by` (engine steps).
fn shifted(points: &[P3], by: [i64; 3]) -> Result<Vec<P3>, GeometryError> {
    points
        .iter()
        .map(|p| {
            let at = |c: i64, d: i64| c.checked_add(d).ok_or_else(too_big);
            P3::new(
                at(p.x.get(), by[0])?,
                at(p.y.get(), by[1])?,
                at(p.z.get(), by[2])?,
            )
            .map_err(|_| too_big())
        })
        .collect()
}

/// A sloped layer: its outer loop on its sloped bottom face lofted to the same loop moved up by
/// `by` ([`Engine::loft`]: every wall upright and flat, both caps on the sloped planes), less each
/// hole lofted the same way from one grid step under the bottom face to one over the top
/// ([`Engine::subtract`]), so no face of a cutter lies on a face of the layer. An extrusion of a
/// profile that is not level is not used: the engine answers it with a curved surface.
fn sloped_layer<E: Engine>(
    engine: &mut E,
    outer: &[P3],
    holes: &[Vec<P3>],
    by: [i64; 3],
) -> Result<E::Solid, GeometryError> {
    let up = |points: &[P3], d: [i64; 3]| shifted(points, d).map(|corners| Section { corners });
    let mut solid = engine
        .loft(&[up(outer, [0, 0, 0])?, up(outer, by)?])
        .map_err(from_engine)?;
    for hole in holes {
        let over = by[2].checked_add(1).ok_or_else(too_big)?;
        let cutter = engine
            .loft(&[up(hole, [0, 0, -1])?, up(hole, [0, 0, over])?])
            .map_err(from_engine)?;
        solid = engine.subtract(&solid, &cutter).map_err(from_engine)?;
    }
    Ok(solid)
}

/// Four corners of a slab edge's plan as grid points of the engine.
fn corners(plan: &[[i64; 3]; 4], units: Units) -> Result<Vec<P3>, GeometryError> {
    plan.iter()
        .map(|&[x, y, z]| {
            P3::new(units.from_q0(x)?, units.from_q0(y)?, units.from_q0(z)?).map_err(|_| too_big())
        })
        .collect()
}

/// A slab edge as the engine was asked for it: a downturn's foot extruded up (`extrude`, `by`),
/// a thickened edge's foot lofted to its top (`loft`), and what the families' voids cut from it
/// (`recesses`, written only when one does, so an edge's bytes are as they were).
#[derive(Serialize)]
struct AskedEdge {
    id: String,
    kind: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    extrude: Vec<[i64; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    by: Option<[i64; 3]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    loft: Vec<Vec<[i64; 3]>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    recesses: Vec<AskedRecess>,
}

/// Each slab edge of `plan` as a solid united with `layer` (the lowest layer's solid), in order,
/// each asked as `asked` records: first less what each of `voids` that goes on under the floor's
/// underside cuts from it ([`less_voids`], between its foot and its top, where its plan meets
/// the edge's), the faces it leaves inside an edge added to `inside`.
fn with_edges<E: Engine>(
    engine: &mut E,
    plan: &FloorPlan,
    units: Units,
    mut layer: E::Solid,
    voids: &[FamilyCut],
    asked: &mut Vec<AskedEdge>,
    inside: &mut Inside,
) -> Result<E::Solid, GeometryError> {
    for edge in &plan.edges {
        let (top, foot) = (corners(&edge.top, units)?, corners(&edge.foot, units)?);
        let mut entry = AskedEdge {
            id: edge.id.clone(),
            kind: edge.kind.clone(),
            extrude: Vec::new(),
            by: None,
            loft: Vec::new(),
            recesses: Vec::new(),
        };
        let shape = EdgeShape::of(edge, units)?;
        let piece = if shape.lofted {
            let sections = [Section { corners: foot }, Section { corners: top }];
            entry.loft = sections.iter().map(|s| as_steps(&s.corners)).collect();
            engine.loft(&sections).map_err(from_engine)?
        } else {
            let rise = edge.top[0][2]
                .checked_sub(edge.foot[0][2])
                .ok_or_else(too_big)?;
            let by = [0, 0, units.from_q0(rise)?];
            entry.extrude = as_steps(&foot);
            entry.by = Some(by);
            let profile = Profile {
                outer: foot,
                holes: Vec::new(),
            };
            engine.extrude(&profile, by).map_err(from_engine)?
        };
        let reach = Reach {
            heights: shape.heights,
            plan: Some(shape.plan),
        };
        let piece = less_voids(engine, piece, voids, &reach, &mut entry.recesses, inside)?;
        asked.push(entry);
        layer = engine.unite(&layer, &piece).map_err(from_engine)?;
    }
    Ok(layer)
}

/// What a solid holds, for [`less_voids`]: the heights of its lowest and highest level faces, and
/// its shape in plan where it is not the whole floor's (a slab edge's, [`EdgeShape`]).
struct Reach {
    heights: [i64; 2],
    plan: Option<Vec<meet::Point>>,
}

/// One void that reaches a solid ([`less_voids`]): its index, the void, and the heights its cutter
/// is extruded from and to.
struct Cutting<'a> {
    at: usize,
    void: &'a FamilyCut,
    from: i64,
    to: i64,
}

/// `cutting` in groups that meet (the module header): two cutters meet when their heights share
/// any height and their outlines any point, and a group holds every cutter that meets one in it.
/// Each group is its cutters' places in `cutting`, in order, the groups in the order of their
/// first cutters.
fn meeting(cutting: &[Cutting<'_>]) -> Vec<Vec<usize>> {
    let mut group: Vec<usize> = (0..cutting.len()).collect();
    for (i, a) in cutting.iter().enumerate() {
        for (j, b) in cutting.iter().enumerate().skip(i.saturating_add(1)) {
            let meet = a.from <= b.to && b.from <= a.to && meet::meets(&a.void.ring, &b.void.ring);
            let (Some(&gi), Some(&gj)) = (group.get(i), group.get(j)) else {
                continue;
            };
            if meet && gi != gj {
                let (keep, gone) = (gi.min(gj), gi.max(gj));
                for g in &mut group {
                    if *g == gone {
                        *g = keep;
                    }
                }
            }
        }
    }
    let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
    for (k, &g) in group.iter().enumerate() {
        match groups.iter_mut().find(|(label, _)| *label == g) {
            Some((_, members)) => members.push(k),
            None => groups.push((g, vec![k])),
        }
    }
    groups.into_iter().map(|(_, members)| members).collect()
}

/// `solid` less each of `voids` that reaches it ([`Reach`]): its outline extruded from a grid step
/// under the solid's bottom face where the void passes it (or the void's own lower face where that
/// lies above it) to a step over its top face (or the void's upper face), so no face of a cutter
/// lies on a level face of the solid, each asked of the engine as `asked` records. A void whose
/// outline shares no area with the solid's shape, touching it or not, is passed over. Voids that
/// meet ([`meeting`]) are united into one cutter before it is subtracted. What is left of each
/// void's own faces in the solid (a side inside or against another void's cutter is not; nor a
/// lower or upper face inside one) is added to `inside`.
fn less_voids<E: Engine>(
    engine: &mut E,
    mut solid: E::Solid,
    voids: &[FamilyCut],
    reach: &Reach,
    asked: &mut Vec<AskedRecess>,
    inside: &mut Inside,
) -> Result<E::Solid, GeometryError> {
    let [bottom, top] = reach.heights;
    let mut cutting = Vec::new();
    for (at, void) in voids.iter().enumerate() {
        if void.low >= top || void.high <= bottom {
            continue;
        }
        if reach
            .plan
            .as_ref()
            .is_some_and(|shape| !meet::shares_area(&void.ring, shape))
        {
            continue;
        }
        let from = if void.low <= bottom {
            bottom.checked_sub(1).ok_or_else(too_big)?
        } else {
            void.low
        };
        let to = if void.high >= top {
            top.checked_add(1).ok_or_else(too_big)?
        } else {
            void.high
        };
        cutting.push(Cutting { at, void, from, to });
    }
    for group in meeting(&cutting) {
        let members: Vec<&Cutting<'_>> = group.iter().filter_map(|&k| cutting.get(k)).collect();
        let mut cutter: Option<E::Solid> = None;
        for (k, one) in members.iter().enumerate() {
            let others: Vec<&Cutting<'_>> = members
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != k)
                .map(|(_, other)| *other)
                .collect();
            left_of(one, &others, [bottom, top], inside);
            let void = one.void;
            let mut outer = Vec::with_capacity(void.ring.len());
            for &[x, y] in &void.ring {
                outer.push(P3::new(x, y, one.from).map_err(|_| too_big())?);
            }
            let by = [0, 0, one.to.checked_sub(one.from).ok_or_else(too_big)?];
            asked.push(AskedRecess {
                key: void.key.clone(),
                extrude: as_steps(&outer),
                by,
                united: cutter.is_some().then_some(true),
            });
            let profile = Profile {
                outer,
                holes: Vec::new(),
            };
            let piece = engine.extrude(&profile, by).map_err(from_engine)?;
            cutter = Some(match cutter {
                None => piece,
                Some(so_far) => engine.unite(&so_far, &piece).map_err(from_engine)?,
            });
        }
        if let Some(cutter) = cutter {
            solid = engine.subtract(&solid, &cutter).map_err(from_engine)?;
        }
    }
    Ok(solid)
}

/// What a cut leaves of `one`'s own faces in a solid from `bottom` to `top`, among the cutters
/// `others` it is united with, added to `inside`, exactly (the child module `meet`): each side some
/// of which, inside the solid, is inside none of the others' cutters and against none of their
/// sides running the other way; its lower face where that is inside the solid and some of it is
/// over none of the others' cutters that run on under it, and its upper face the same.
fn left_of(
    one: &Cutting<'_>,
    others: &[&Cutting<'_>],
    [bottom, top]: [i64; 2],
    inside: &mut Inside,
) {
    let void = one.void;
    let ring = void.ring.as_slice();
    let walls: Vec<(&[meet::Point], [i64; 2])> = others
        .iter()
        .map(|other| (other.void.ring.as_slice(), [other.from, other.to]))
        .collect();
    let band = [one.from.max(bottom), one.to.min(top)];
    let after = ring.iter().cycle().skip(1);
    for (i, (&a, &b)) in ring.iter().zip(after).enumerate() {
        if meet::side_left((a, b), band, &walls) {
            inside.sides.insert((one.at, i));
        }
    }
    // The others' outlines whose cutters run on past `height`, under it or over it.
    let past = |height: i64, under: bool| -> Vec<&[meet::Point]> {
        others
            .iter()
            .filter(|other| {
                if under {
                    other.from < height && height <= other.to
                } else {
                    other.from <= height && height < other.to
                }
            })
            .map(|other| other.void.ring.as_slice())
            .collect()
    };
    if void.low > bottom && meet::face_left(ring, &past(void.low, true)) {
        inside.bottoms.push(one.at);
    }
    if void.high < top && meet::face_left(ring, &past(void.high, false)) {
        inside.tops.push(one.at);
    }
}

impl<E: Engine> Kernel<E> {
    /// Builds a filled floor recipe with the openings and shafts `hosted` cut through every layer,
    /// and what the placed families `hosted` on it cut from the layers they reach, as the module
    /// header says.
    ///
    /// # Errors
    ///
    /// [`FloorPlan::of`]'s refusals; those of [`floor_cuts`] for what is hosted, each naming it;
    /// `NotOnTheGrid` for a length that is not whole steps of the engine; and the engine's own,
    /// naming what was cut through the floor.
    #[allow(
        clippy::too_many_lines,
        reason = "one floor's cuts, layers, meshes and names, in the order the record lists them"
    )]
    pub(super) fn build_floor(
        &self,
        recipe: &Recipe,
        hosted: &[Hosted<'_>],
    ) -> Result<Built, GeometryError> {
        let plan = FloorPlan::of(recipe)?;
        let units = self.units;
        let Cuts {
            through: cuts,
            families: recesses,
        } = floor_cuts(&plan, hosted, units, &*self.families)?;
        let op = op_id(recipe)?;
        let mut cut: Vec<String> = cuts.iter().map(|c| c.key.clone()).collect();
        let mut through: Vec<&str> = cuts.iter().map(|c| c.who.as_str()).collect();
        for recess in &recesses {
            if !cut.contains(&recess.key) {
                cut.push(recess.key.clone());
                through.push(&recess.who);
            }
        }
        let mut asked = Asked {
            layers: Vec::new(),
            cut,
        };
        let named = |error: GeometryError| {
            if through.is_empty() {
                return error;
            }
            fault(
                &error.code,
                format!(
                    "with {} cut through it: {}",
                    through.join(", "),
                    error.message
                ),
            )
        };
        let mut mesh = Mesh {
            positions: Vec::new(),
            indices: Vec::new(),
        };
        let mut extent: Extent = None;
        let mut rounded = false;
        let outline: Vec<[i64; 2]> = plan
            .outer()
            .iter()
            .map(|corner| {
                let [x, y] = corner.at;
                [floor_plan::nearest_mm(x).0, floor_plan::nearest_mm(y).0]
            })
            .collect();
        let mut parts = Vec::new();
        let mut inside = Inside::default();
        {
            let mut engine = self
                .engine
                .lock()
                .map_err(|_| fault("EngineUnavailable", "an earlier build stopped part way"))?;
            let slabs = plan.slabs();
            let last = slabs.len().saturating_sub(1);
            let sloped = plan.tops.iter().flatten().any(|&z| z != 0);
            for (n, (at, layer, bottom, top)) in slabs.into_iter().enumerate() {
                let up = units.from_q0(top.saturating_sub(bottom))?;
                let z = units.from_q0(bottom)?;
                let stand = edited::stand(&plan, at);
                if stand != Stand::Flat {
                    let mut entry = AskedLayer {
                        function: layer.function.clone(),
                        material: layer.material.clone(),
                        extrude: Vec::new(),
                        holes: Vec::new(),
                        by: [0, 0, up],
                        lofted: Some(true),
                        edges: Vec::new(),
                        faces: Vec::new(),
                        recesses: Vec::new(),
                    };
                    let solid = edited::layer(
                        &mut *engine,
                        &plan,
                        units,
                        (at, bottom),
                        stand,
                        &mut entry.faces,
                    )?;
                    asked.layers.push(entry);
                    let shown = engine.mesh(&solid).map_err(from_engine)?;
                    let appended = append(&mut mesh, &shown, units, &mut extent)?;
                    rounded |= appended.rounded;
                    parts.push(Part {
                        material: layer.material.clone(),
                        function: layer.function.clone(),
                        triangles: appended.triangles,
                        outline: outline.clone(),
                    });
                    continue;
                }
                let outer = lifted_ring(&plan, 0, plan.outer(), units, bottom)?;
                let mut holes = plan
                    .holes()
                    .iter()
                    .enumerate()
                    .map(|(k, hole)| lifted_ring(&plan, k.saturating_add(1), hole, units, bottom))
                    .collect::<Result<Vec<_>, _>>()?;
                for cut in &cuts {
                    let mut hole = Vec::with_capacity(cut.ring.len());
                    for &[x, y] in &cut.ring {
                        hole.push(P3::new(x, y, z).map_err(|_| too_big())?);
                    }
                    holes.push(hole);
                }
                let by = [0, 0, up];
                let mut entry = AskedLayer {
                    function: layer.function.clone(),
                    material: layer.material.clone(),
                    extrude: as_steps(&outer),
                    holes: holes.iter().map(|h| as_steps(h)).collect(),
                    by,
                    lofted: sloped.then_some(true),
                    edges: Vec::new(),
                    faces: Vec::new(),
                    recesses: Vec::new(),
                };
                let mut solid = if sloped {
                    sloped_layer(&mut *engine, &outer, &holes, by)?
                } else {
                    let profile = Profile { outer, holes };
                    engine
                        .extrude(&profile, by)
                        .map_err(|e| named(from_engine(e)))?
                };
                let reach = Reach {
                    heights: [z, z.checked_add(up).ok_or_else(too_big)?],
                    plan: None,
                };
                solid = less_voids(
                    &mut *engine,
                    solid,
                    &recesses,
                    &reach,
                    &mut entry.recesses,
                    &mut inside,
                )
                .map_err(named)?;
                if n == last {
                    solid = with_edges(
                        &mut *engine,
                        &plan,
                        units,
                        solid,
                        &recesses,
                        &mut entry.edges,
                        &mut inside,
                    )
                    .map_err(named)?;
                }
                asked.layers.push(entry);
                let shown = engine.mesh(&solid).map_err(|e| named(from_engine(e)))?;
                let appended = append(&mut mesh, &shown, units, &mut extent)?;
                rounded |= appended.rounded;
                parts.push(Part {
                    material: layer.material.clone(),
                    function: layer.function.clone(),
                    triangles: appended.triangles,
                    outline: outline.clone(),
                });
            }
        }
        let (lo, hi) =
            extent.ok_or_else(|| fault("EmptyShape", "a floor with no layer of any thickness"))?;
        let bounds = Bounds {
            min: lo.map(|s| units.floor_mm(s)),
            max: hi.map(|s| units.ceil_mm(s)),
        };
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
        let mut faces = names(op, &plan)?;
        for cut in &cuts {
            let roles = (0..cut.ring.len()).map(|i| format!("side.{i}"));
            faces.extend(tool_names(&cut.who, &cut.key, cut.op, op, roles)?);
        }
        for (at, recess) in recesses.iter().enumerate() {
            let mut roles: Vec<String> = (0..recess.ring.len())
                .filter(|&i| inside.sides.contains(&(at, i)))
                .map(|i| format!("{}.side.{i}", recess.role))
                .collect();
            if inside.bottoms.contains(&at) {
                roles.push(format!("{}.bottom", recess.role));
            }
            if inside.tops.contains(&at) {
                roles.push(format!("{}.top", recess.role));
            }
            faces.extend(tool_names(
                &recess.who,
                &recess.key,
                recess.op,
                op,
                roles.iter(),
            )?);
        }
        faces.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(Built {
            body: serde_json::to_vec(&asked).unwrap_or_default(),
            bounds,
            names: faces,
            displays,
        })
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "tests"
)]
mod tests {
    use super::*;
    use crate::floor_plan::{PlanEdge, PlanLayer};
    use engine_geometry::value::engine::{
        Cut, Edition as EngineEdition, EngineError, Facet, GridPlane, Volume,
    };
    use engine_geometry::value::grid::GridStep;

    /// Steps in a millimetre on the kernel's grid.
    const MM: i64 = 6400;

    /// A square with its corner at `(x, y)`, anticlockwise.
    fn square(x: i64, y: i64, side: i64) -> Vec<[i64; 2]> {
        vec![[x, y], [x + side, y], [x + side, y + side], [x, y + side]]
    }

    /// The void `cut.0` of the family `key`, its outline `ring`, from `low` to `high`.
    fn void(key: &str, ring: Vec<[i64; 2]>, low: i64, high: i64) -> FamilyCut {
        FamilyCut {
            key: key.to_owned(),
            who: Named::family(key).to_string(),
            op: OpId::from_bytes([0; 16]),
            role: "cut.0".to_owned(),
            ring,
            low,
            high,
        }
    }

    /// [`meeting`]'s groups of `list`, each a void and the heights its cutter runs between.
    fn groups(list: &[(&FamilyCut, i64, i64)]) -> Vec<Vec<usize>> {
        let all: Vec<Cutting<'_>> = list
            .iter()
            .enumerate()
            .map(|(at, &(void, from, to))| Cutting { at, void, from, to })
            .collect();
        meeting(&all)
    }

    /// Cutters meet when their heights share any height (one ending where the other starts
    /// among them) and their outlines any point: two that overlap are one group, one apart in
    /// height or in plan is a group of its own, and a group takes in every cutter that meets one
    /// in it, the groups in the order of their first cutters.
    #[test]
    fn cutters_that_meet_are_one_group() {
        let a = void("A", square(0, 0, 10), -10, 0);
        let b = void("B", square(5, 0, 10), -10, 0);
        let far = void("C", square(100, 100, 10), -10, 0);
        assert_eq!(groups(&[(&a, -11, 1), (&b, -11, 1)]), [vec![0, 1]]);
        assert_eq!(
            groups(&[(&a, -11, -5), (&b, -5, 1)]),
            [vec![0, 1]],
            "one ends where the other starts"
        );
        assert_eq!(
            groups(&[(&a, -11, -6), (&b, -5, 1)]),
            [vec![0], vec![1]],
            "apart in height"
        );
        assert_eq!(
            groups(&[(&b, -5, 1), (&a, -11, -6)]),
            [vec![0], vec![1]],
            "apart in height, the other way"
        );
        assert_eq!(
            groups(&[(&a, -11, 1), (&far, -11, 1)]),
            [vec![0], vec![1]],
            "apart in plan"
        );
        assert_eq!(
            groups(&[(&a, -11, 1), (&far, -11, 1), (&b, -11, 1)]),
            [vec![0, 2], vec![1]]
        );
    }

    /// The voids, by index, whose lower and upper faces [`left_of`] leaves in a solid from 100 steps
    /// under the top face to the top face, of `one` among the cutters `others`.
    fn faces_left(one: &Cutting<'_>, others: &[&Cutting<'_>]) -> (Vec<usize>, Vec<usize>) {
        let mut inside = Inside::default();
        left_of(one, others, [-100, 0], &mut inside);
        (inside.bottoms, inside.tops)
    }

    /// A void's lower face inside the solid is left unless another cutter round it runs on under
    /// it (starting below it and reaching it); its upper face unless another runs on over it
    /// (starting at or below it and going on above it). A cutter that stops at the face, or starts
    /// at the lower one, takes none of it.
    #[test]
    fn a_face_is_left_unless_another_cutter_runs_on_past_it() {
        let round = void("B", square(-1, -1, 12), -200, 100);
        let other = |from: i64, to: i64| Cutting {
            at: 1,
            void: &round,
            from,
            to,
        };
        // A recess from 50 steps down to the top face: its lower face is inside the solid.
        let recess = void("A", square(0, 0, 10), -50, 0);
        let one = Cutting {
            at: 3,
            void: &recess,
            from: -50,
            to: 1,
        };
        assert_eq!(
            faces_left(&one, &[&other(-101, -50)]),
            (vec![], vec![]),
            "under it, to its face"
        );
        assert_eq!(
            faces_left(&one, &[&other(-50, 1)]),
            (vec![3], vec![]),
            "starting at its face"
        );
        assert_eq!(
            faces_left(&one, &[&other(-101, -60)]),
            (vec![3], vec![]),
            "stopping short of it"
        );
        // A pocket up from under the solid to 50 steps under the top: its upper face is inside.
        let pocket = void("A", square(0, 0, 10), -150, -50);
        let one = Cutting {
            at: 3,
            void: &pocket,
            from: -101,
            to: -50,
        };
        assert_eq!(
            faces_left(&one, &[&other(-50, 1)]),
            (vec![], vec![]),
            "over it, from its face"
        );
        assert_eq!(
            faces_left(&one, &[&other(-101, -50)]),
            (vec![], vec![3]),
            "stopping at its face"
        );
    }

    /// A solid the engine is asked for and never builds: what the builder asks of [`Asks`].
    #[derive(Clone, Copy, Debug)]
    struct Nothing;

    /// A test engine that answers every extrusion, union and subtraction with [`Nothing`]: a test
    /// here reads what the builder asks of it, not a shape.
    struct Asks;

    fn unsupported(operation: &'static str) -> EngineError {
        EngineError::Unsupported {
            operation,
            what: "anything: this engine only takes requests".to_owned(),
        }
    }

    impl Engine for Asks {
        type Solid = Nothing;

        fn edition(&self) -> EngineEdition {
            EngineEdition {
                engine: "test.asks".to_owned(),
                version: "this module".to_owned(),
                step: GridStep::Q0,
                tolerances: Vec::new(),
                answers: Vec::new(),
            }
        }

        fn extrude(&mut self, _: &Profile, _: [i64; 3]) -> Result<Nothing, EngineError> {
            Ok(Nothing)
        }

        fn polyhedron(&mut self, _: &[Facet]) -> Result<Nothing, EngineError> {
            Ok(Nothing)
        }

        fn subtract(&mut self, _: &Nothing, _: &Nothing) -> Result<Nothing, EngineError> {
            Ok(Nothing)
        }

        fn subtract_pieces(
            &mut self,
            _: &Nothing,
            _: &Nothing,
        ) -> Result<Vec<Nothing>, EngineError> {
            Ok(vec![Nothing])
        }

        fn loft(&mut self, _: &[Section]) -> Result<Nothing, EngineError> {
            Ok(Nothing)
        }

        fn unite(&mut self, _: &Nothing, _: &Nothing) -> Result<Nothing, EngineError> {
            Ok(Nothing)
        }

        fn volume(&mut self, _: &Nothing) -> Result<Volume, EngineError> {
            Err(unsupported("volume"))
        }

        fn mesh(&mut self, _: &Nothing) -> Result<DisplayMesh, EngineError> {
            Ok(DisplayMesh::default())
        }

        fn section(&mut self, _: &Nothing, _: &GridPlane) -> Result<Cut, EngineError> {
            Err(unsupported("section"))
        }
    }

    /// A slab edge's piece (its shape in plan given) is cut only by a void whose outline shares
    /// area with its shape, from a step under its bottom to a step over its top where the void
    /// passes both; a void beside it is not asked of it.
    #[test]
    fn a_void_cuts_a_slab_edge_only_where_it_shares_area_with_it() {
        let over = void("A", square(10, 10, 10), -200, 0);
        let beside = void("B", square(200, 200, 10), -200, 0);
        let reach = Reach {
            heights: [-100, 0],
            plan: Some(square(0, 0, 100)),
        };
        let (mut asked, mut inside) = (Vec::new(), Inside::default());
        less_voids(
            &mut Asks,
            Nothing,
            &[over, beside],
            &reach,
            &mut asked,
            &mut inside,
        )
        .unwrap();
        let keys: Vec<&str> = asked.iter().map(|r| r.key.as_str()).collect();
        assert_eq!(keys, ["A"]);
        assert_eq!(
            asked[0].extrude,
            [
                [10, 10, -101],
                [20, 10, -101],
                [20, 20, -101],
                [10, 20, -101]
            ]
        );
        assert_eq!(asked[0].by, [0, 0, 102]);
    }

    /// Two voids that meet are one cutter, the second united with the first, and each side's face
    /// is judged against the other void, never against itself: the side of each that lies inside
    /// the other is not left, and the sides clear of the other are.
    #[test]
    fn voids_that_meet_are_judged_against_each_other() {
        let a = void("A", square(0, 0, 10), -200, 0);
        let b = void("B", square(5, 0, 10), -200, 0);
        let reach = Reach {
            heights: [-100, 0],
            plan: None,
        };
        let (mut asked, mut inside) = (Vec::new(), Inside::default());
        less_voids(&mut Asks, Nothing, &[a, b], &reach, &mut asked, &mut inside).unwrap();
        let united: Vec<(&str, Option<bool>)> =
            asked.iter().map(|r| (r.key.as_str(), r.united)).collect();
        assert_eq!(united, [("A", None), ("B", Some(true))]);
        assert!(!inside.sides.contains(&(0, 1)), "A's east side lies in B");
        assert!(!inside.sides.contains(&(1, 3)), "B's west side lies in A");
        assert!(
            inside.sides.contains(&(0, 0)),
            "A's south side, half clear of B"
        );
        assert!(inside.sides.contains(&(1, 1)), "B's east side, clear of A");
        assert!(inside.bottoms.is_empty() && inside.tops.is_empty());
    }

    /// A thickened edge `e0` along `y = 0`, 400 mm wide at the floor's underside 200 mm down and
    /// 200 mm wide at its foot 500 mm down, mitred at each end: its plan is the hull of both, the
    /// quadrilateral (0, 0), (4000, 0), (3600, 400), (400, 400) mm.
    fn haunch() -> PlanEdge {
        let at = |[x, y]: [i64; 2], z: i64| [x * MM, y * MM, z * MM];
        PlanEdge {
            id: "e0".to_owned(),
            kind: "thickened".to_owned(),
            top: [
                at([0, 0], -200),
                at([4000, 0], -200),
                at([3600, 400], -200),
                at([400, 400], -200),
            ],
            foot: [
                at([0, 0], -500),
                at([4000, 0], -500),
                at([3800, 200], -500),
                at([200, 200], -500),
            ],
        }
    }

    /// A flat floor 200 mm thick with the slab edge [`haunch`].
    fn haunched() -> FloorPlan {
        FloorPlan {
            loops: Vec::new(),
            layers: vec![PlanLayer {
                function: "structure".to_owned(),
                material: "concrete-regular".to_owned(),
                thickness: 200 * MM,
            }],
            tops: Vec::new(),
            edges: vec![haunch()],
            faces: Vec::new(),
            variable: None,
            depths: Vec::new(),
            face_depths: Vec::new(),
        }
    }

    /// A 100 mm floor waste's void about `(x, y)` mm, from `low` to `high` mm.
    fn waste(x: i64, y: i64, [low, high]: [i64; 2]) -> FamilyCut {
        void(
            "F-1",
            square((x - 50) * MM, (y - 50) * MM, 100 * MM),
            low * MM,
            high * MM,
        )
    }

    /// How many of `voids` [`fit_voids`] keeps in [`haunched`], 4 m by 3 m with no hole and no
    /// opening, or its refusal.
    fn fitted(voids: Vec<FamilyCut>) -> Result<usize, GeometryError> {
        let units = Units::on(crate::kernel::STEP).unwrap();
        let outer = vec![
            [0, 0],
            [4000 * MM, 0],
            [4000 * MM, 3000 * MM],
            [0, 3000 * MM],
        ];
        let holes: Vec<Vec<[i64; 2]>> = Vec::new();
        let (cutters, cutting): (Vec<Cutter>, Vec<usize>) = (Vec::new(), Vec::new());
        fit_voids(
            &haunched(),
            units,
            (outer.as_slice(), holes.as_slice()),
            (cutters.as_slice(), cutting.as_slice()),
            voids,
        )
        .map(|kept| kept.len())
    }

    /// A void is refused for a thickened edge only where it shares area with the edge's plan and a
    /// height with it, each strictly: one over the edge 400 mm deep is refused; over it but ending
    /// at or above the floor's underside (the edge's top), beside its mitre though deep, or ending
    /// on its foot, it is kept.
    #[test]
    fn a_void_is_refused_for_a_thickened_edge_only_where_it_cuts_it() {
        let refused = fitted(vec![waste(2000, 300, [-400, 0])]).unwrap_err();
        assert_eq!(refused.code, SHAPED_FLOOR_CUT);
        assert_eq!(
            fitted(vec![waste(2000, 300, [-100, 0])]),
            Ok(1),
            "over it, above the underside"
        );
        assert_eq!(
            fitted(vec![waste(2000, 300, [-200, 0])]),
            Ok(1),
            "over it, to the underside"
        );
        assert_eq!(
            fitted(vec![waste(150, 350, [-400, 0])]),
            Ok(1),
            "beside the mitre"
        );
        assert_eq!(
            fitted(vec![waste(2000, 300, [-600, -500])]),
            Ok(1),
            "under it, to its foot"
        );
    }
}
