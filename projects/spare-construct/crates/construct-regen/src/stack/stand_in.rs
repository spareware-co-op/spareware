//! A stacked wall on the stand-in ([`crate::stand_in`]): each part built as the layered wall it is
//! ([`super::StackedPart::recipe`]) by the stand-in's own layered wall, then stood in its band,
//! every height the nearest whole millimetre, so a view shows each part's layers and materials
//! one above another as the kernel's displays do. Its body is the parts' outlines and bands; its
//! faces are named as a box's are; its displays' deviation is the largest of its parts' (see
//! `near` below). Interim, as every stand-in shape: its solids are the kernel's to build (the
//! interim register's row for the stand-in).

use super::Stacked;
use crate::stand_in::{Boxes, box_names};
use crate::wall_plan;
use construct_model::geometry::{Bounds, Built, Display, Geometry, GeometryError, Mesh, Recipe};
use construct_params::Length;
use serde::Serialize;

/// One part as the stand-in's body stores it: its outline, and its base and top, in whole
/// millimetres.
#[derive(Serialize)]
struct PartBody {
    outline: Vec<[i64; 2]>,
    base: i64,
    top: i64,
}

/// A stacked wall's body, as the stand-in stores it.
#[derive(Serialize)]
struct StackBody {
    kind: &'static str,
    parts: Vec<PartBody>,
}

fn too_many() -> GeometryError {
    GeometryError {
        code: "TooBig".to_owned(),
        message: "a stacked wall with more parts than a display can count".to_owned(),
    }
}

fn count(n: usize) -> Result<u32, GeometryError> {
    u32::try_from(n).map_err(|_| too_many())
}

/// The nearest whole millimetre to `steps`. The stack keeps no count of what it rounds: a band is
/// off the millimetre only where a part's height is (every fixed height starts from the base, and
/// the part that takes the rest ends at the wall's top), and a corner of the outline is a corner
/// of the part whose face it is, so the layered wall that builds each part says so for each, and
/// the displays take the largest of their parts' deviations.
fn near(steps: i64) -> i64 {
    wall_plan::nearest_mm(steps).0
}

/// The whole millimetres at or above `steps`.
fn up_to_mm(steps: i64) -> i64 {
    let per = Length::STEPS_PER_MM;
    let floor = steps.checked_div_euclid(per).unwrap_or(0);
    match steps.checked_rem_euclid(per) {
        Some(0) => floor,
        _ => floor.saturating_add(1),
    }
}

/// A stacked wall on the stand-in, as the module header says.
///
/// # Errors
/// [`Stacked::of`]'s refusals, and a part's as the stand-in's layered wall refuses it.
pub fn build(recipe: &Recipe) -> Result<Built, GeometryError> {
    let wall = Stacked::of(recipe)?;
    let mut bodies = Vec::with_capacity(wall.parts.len());
    let mut displays: Vec<Display> = Vec::new();
    let (mut min, mut max) = ([i64::MAX; 3], [i64::MIN; 3]);
    for part in &wall.parts {
        let built = Boxes.build(&part.recipe)?;
        let (base, top) = (near(part.base), near(part.top()));
        // The part's body holds the outline its layered wall's display gives (the same at every
        // level of detail) and its band.
        bodies.push(PartBody {
            outline: built
                .displays
                .first()
                .map(|display| display.outline.clone())
                .unwrap_or_default(),
            base,
            top,
        });
        // The layered wall's displays stand from 0 to its height: its foot goes to the band's
        // base and its head to the band's top.
        for (lod, display) in built.displays.into_iter().enumerate() {
            if displays.len() <= lod {
                displays.push(Display {
                    lod: display.lod,
                    deviation: 0,
                    mesh: Mesh {
                        positions: Vec::new(),
                        indices: Vec::new(),
                    },
                    outline: Vec::new(),
                    top: Vec::new(),
                    parts: Vec::new(),
                    plan: Vec::new(),
                    lines: Vec::new(),
                });
            }
            let Some(into) = displays.get_mut(lod) else {
                continue;
            };
            let first = count(into.mesh.indices.len() / 3)?;
            let corner = count(into.mesh.positions.len() / 3)?;
            for point in display.mesh.positions.chunks(3) {
                if let [x, y, z] = *point {
                    into.mesh
                        .positions
                        .extend([x, y, if z == 0 { base } else { top }]);
                }
            }
            for index in display.mesh.indices {
                into.mesh
                    .indices
                    .push(index.checked_add(corner).ok_or_else(too_many)?);
            }
            for mut drawn in display.parts {
                drawn.triangles[0] = drawn.triangles[0].checked_add(first).ok_or_else(too_many)?;
                into.parts.push(drawn);
            }
            into.deviation = into.deviation.max(display.deviation);
        }
        for axis in 0..2 {
            if let (Some(lo), Some(hi), Some(m), Some(n)) = (
                built.bounds.min.get(axis),
                built.bounds.max.get(axis),
                min.get_mut(axis),
                max.get_mut(axis),
            ) {
                *m = (*m).min(*lo);
                *n = (*n).max(*hi);
            }
        }
    }
    // Every part's outline is the strip of its own thickness on one line: the wall's is the
    // strip from the farthest exterior face to the farthest interior face.
    let (exterior, interior) = wall.outer();
    let (corners, _) = wall.plan.strip(exterior, interior)?;
    let outline: Vec<[i64; 2]> = corners.iter().map(|&[x, y]| [near(x), near(y)]).collect();
    for display in &mut displays {
        display.outline.clone_from(&outline);
    }
    // The parts' bounds are rounded outward already; the wall stands from its base to its top.
    min[2] = 0;
    max[2] = up_to_mm(wall.height);
    let body = StackBody {
        kind: "stacked",
        parts: bodies,
    };
    Ok(Built {
        body: serde_json::to_vec(&body).unwrap_or_default(),
        bounds: Bounds { min, max },
        names: box_names(),
        displays,
    })
}
