//! A flat roof whose top face is shape-edited (piece A121, CON-A4-F4): the roof for falls to
//! outlets, where a point or an edge is raised or lowered, a point is added, an edge is split.
//!
//! **What a person edits** is construct-slabs' [`Edits`], the very points and split lines a
//! floor's top has, put on the roof's eaves outline (the footprint with its overhangs): the
//! outline is made a construct-slabs boundary ([`crate::shape`]'s `outline_boundary`, each corner
//! with the footprint edge that starts there), so its own rules judge every point and every line
//! ([`slab_of`]), and its `Top` divides the top face into triangles, exactly. A point's height is
//! from the roof's plain top face (its base plus its type's total thickness): above zero the roof
//! is raised there, below lowered; every layer follows the top, so the structure keeps its
//! thickness and the roof bends (a roof type has no variable layer).
//!
//! **Where each layer is** ([`edited_shape`]): construct-slabs' `Shape::depths` puts every layer
//! face at its depth under each corner of each triangle, measured square to the top as a floor's
//! are (piece A113), so the face `k` stands at `total + height - depth` over a corner, `total` the
//! type's total thickness above the base. Each layer with a thickness is [`Solid::Lofts`]: each
//! triangle's section on its lower face lofted to the same triangle on its upper face, every wall
//! upright and flat, and the lofts united in the order the top lists them. Each layer's volume is
//! construct-slabs' `layer_volumes`: a sixth of a whole number of cubic steps, held exactly when
//! it is a whole number of half cubic steps and otherwise rounded once to the nearest cubic step.
//!
//! **Readings.** The plan area is the outline's, exactly. The slope area is not worked out (the
//! triangles' true areas are not summed, as a floor's are not): the roof reads back its highest
//! and lowest points instead ([`crate::measure`]). The planes hold each triangle as a flat piece;
//! the lines are the outline's edges at their heights (a point put on an edge divides it), each
//! an eave.
//!
//! One or the other: a roof that rises from an edge at a pitch is refused ([`crate::Roof::with_edits`]).

use crate::error::RoofError;
use crate::roof::Roof;
use crate::shape::{
    LayerSolid, Plan, Plane, Shape, Solid, line, outline_boundary, sorted, uprights,
};
use crate::solve::{Line, LineKind};
use construct_params::Length;
use construct_slabs::{Depths, Edits, Layers, Shape as Slab};
use std::collections::BTreeMap;

/// One side of a triangle of the top face: how many triangles have it, and its two ends.
type Side = (u32, [i64; 3], [i64; 3]);

/// `roof`'s eaves outline as a construct-slabs shape with `edits` on it, or flat with `None`:
/// every check of the edits on this outline, in construct-slabs' words.
///
/// # Errors
/// Any refusal of [`Plan::of`], of the outline as a boundary and of `Shape::with_edits`.
pub(crate) fn slab_of(roof: &Roof, edits: Option<&Edits>) -> Result<Slab, RoofError> {
    let plan = Plan::of(roof)?;
    let boundary = outline_boundary(&plan.outline)?;
    Ok(Slab::flat(boundary).with_edits(edits.cloned())?)
}

/// A roof's eaves outline as a construct-slabs shape, its top shape-edited if the roof's is: what
/// a command reads to put a point on the roof or fold its top along a line, and the shape the
/// roof's layers are measured from. A roof that is not edited gives a flat shape.
///
/// # Errors
/// Any refusal of [`slab_of`].
pub fn slab_shape(roof: &Roof) -> Result<Slab, RoofError> {
    slab_of(roof, roof.edits())
}

/// The height of `corner` (above the roof's plain top face) plus `total`, less `depth`: a layer
/// face's height above the base over that corner.
fn face_height(total: i64, corner: &[i64; 3], depth: Length) -> Result<i64, RoofError> {
    total
        .checked_add(corner[2])
        .and_then(|z| z.checked_sub(depth.steps()))
        .ok_or(RoofError::OutOfRange)
}

/// The shape of `roof` (a flat roof with `edits`) for `layers`, as the module header says.
///
/// # Errors
/// Any refusal of [`slab_of`]; [`RoofError::OutOfRange`] for a height beyond the grid.
pub(crate) fn edited_shape(
    roof: &Roof,
    plan: Plan,
    layers: &Layers,
    edits: &Edits,
) -> Result<Shape, RoofError> {
    let slab = Slab::flat(outline_boundary(&plan.outline)?).with_edits(Some(edits.clone()))?;
    let top = slab.top().ok_or(RoofError::OutOfRange)?;
    let Depths::Edited(under) = slab.depths(layers)? else {
        return Err(RoofError::OutOfRange);
    };
    let volumes = slab.layer_volumes(layers)?.ok_or(RoofError::OutOfRange)?;
    let total = layers.total().steps();
    let mut solids = Vec::with_capacity(layers.layers().len());
    for (at, layer) in layers.layers().iter().enumerate() {
        if layer.thickness.steps() <= 0 {
            continue;
        }
        let mut pieces = Vec::with_capacity(top.faces().len());
        for (face, corners) in top.faces().iter().zip(&under) {
            let (mut lower, mut upper) = (Vec::with_capacity(3), Vec::with_capacity(3));
            for (corner, depths) in face.corners.iter().zip(corners) {
                for (section, k) in [(&mut lower, at.saturating_add(1)), (&mut upper, at)] {
                    let depth = *depths.get(k).ok_or(RoofError::OutOfRange)?;
                    let z = face_height(total, corner, depth)?;
                    section.push([corner[0], corner[1], z]);
                }
            }
            pieces.push([lower, upper]);
        }
        solids.push(LayerSolid {
            layer: at,
            solid: Solid::Lofts { pieces },
            volume: *volumes.get(at).ok_or(RoofError::OutOfRange)?,
        });
    }
    // The top face: each triangle lifted onto the roof's frame (its base at 0), a flat piece of a
    // plane, and each edge of the outline, at its heights, an eave.
    let mut triangles = Vec::with_capacity(top.faces().len());
    let mut planes_pieces = Vec::with_capacity(top.faces().len());
    let mut sides: BTreeMap<[(i64, i64); 2], Side> = BTreeMap::new();
    let mut highest = i64::MIN;
    for face in top.faces() {
        let mut lifted = [[0_i64; 3]; 3];
        for (slot, corner) in lifted.iter_mut().zip(&face.corners) {
            let z = total.checked_add(corner[2]).ok_or(RoofError::OutOfRange)?;
            *slot = [corner[0], corner[1], z];
            highest = highest.max(z);
        }
        for (a, b) in lifted.iter().zip(lifted.iter().cycle().skip(1)) {
            let key = {
                let ends = [(a[0], a[1]), (b[0], b[1])];
                if ends[0] <= ends[1] {
                    ends
                } else {
                    [ends[1], ends[0]]
                }
            };
            let entry = sides.entry(key).or_insert((0, *a, *b));
            entry.0 = entry.0.saturating_add(1);
        }
        planes_pieces.push(lifted.to_vec());
        triangles.push(lifted);
    }
    let lines: Vec<Line> = sides
        .values()
        .filter(|(count, _, _)| *count == 1)
        .map(|(_, a, b)| line(LineKind::Eave, *a, *b))
        .collect();
    Ok(Shape {
        form: roof.form().clone(),
        outline: plan.outline,
        faces: uprights(layers, None)?,
        solids,
        ridge: None,
        plan_area: plan.area,
        slope_area: plan.area,
        planes: vec![Plane {
            edge: None,
            pieces: planes_pieces,
            plan_area: plan.area,
            slope_area: plan.area,
        }],
        lines: sorted(lines),
        height: Length::from_steps(highest),
        triangles,
    })
}
