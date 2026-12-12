//! A curved wall on the stand-in's edition: one body of its whole outline from its base to its
//! top, in whole millimetres, named as a box is; its displays draw each piece of each layer
//! ([`super::ArcWall::pieces`], the facets and its joints) as a part of its own, the prism on its
//! outline, each corner the nearest whole millimetre, so a view shows the curve, the layers and
//! their materials on either edition. Interim, as every stand-in shape: it cuts no opening, and
//! its solids are the kernel's to build (the interim register's row for the stand-in).

use super::ArcWall;
use crate::wall_plan;
use construct_model::geometry::{Bounds, Built, Display, GeometryError, Mesh, Part, Recipe};
use construct_params::Length;
use serde::Serialize;

/// A curved wall's body, as the stand-in stores it: its outline and its height, in whole
/// millimetres.
#[derive(Serialize)]
struct ArcBody {
    kind: &'static str,
    outline: Vec<[i64; 2]>,
    height: i64,
}

fn too_many() -> GeometryError {
    GeometryError {
        code: "TooBig".to_owned(),
        message: "a curved wall with more pieces than a display can count".to_owned(),
    }
}

fn count(n: usize) -> Result<u32, GeometryError> {
    u32::try_from(n).map_err(|_| too_many())
}

/// The triangles of a prism on a convex ring of `n` corners, counter-clockwise from above: its
/// foot's corners first, then its head's, each face's triangles turning outward.
fn prism_triangles(n: u32) -> Result<Vec<u32>, GeometryError> {
    let mut out = Vec::new();
    let up = |k: u32| n.checked_add(k).ok_or_else(too_many);
    for k in 1..n.saturating_sub(1) {
        let next = k.checked_add(1).ok_or_else(too_many)?;
        out.extend([0, next, k]);
        out.extend([up(0)?, up(k)?, up(next)?]);
    }
    for i in 0..n {
        let j = i.checked_add(1).and_then(|j| j.checked_rem(n)).unwrap_or(0);
        out.extend([i, j, up(j)?]);
        out.extend([i, up(j)?, up(i)?]);
    }
    Ok(out)
}

/// The stand-in's shape of a curved wall's filled recipe (this module's header).
///
/// # Errors
///
/// [`ArcWall::of`]'s and [`ArcWall::pieces`]'s refusals.
pub fn build(recipe: &Recipe) -> Result<Built, GeometryError> {
    let wall = ArcWall::of(recipe)?;
    let joints = wall.pieces()?;
    let mut rounded = false;
    let mut near = |steps: i64| {
        let (mm, exact) = wall_plan::nearest_mm(steps);
        rounded |= !exact;
        mm
    };
    let outline: Vec<[i64; 2]> = joints
        .outline
        .iter()
        .map(|&[x, y]| [near(x), near(y)])
        .collect();
    let height = near(wall.height);
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    let mut parts = Vec::new();
    for (layer, pieces) in wall.layers.iter().zip(&joints.layers) {
        for piece in pieces {
            let shape: Vec<[i64; 2]> = piece.iter().map(|&[x, y]| [near(x), near(y)]).collect();
            let (first, base) = (count(indices.len() / 3)?, count(positions.len() / 3)?);
            for z in [0, height] {
                for &[x, y] in &shape {
                    positions.extend([x, y, z]);
                }
            }
            let triangles = prism_triangles(count(shape.len())?)?;
            let many = count(triangles.len() / 3)?;
            for index in triangles {
                indices.push(base.checked_add(index).ok_or_else(too_many)?);
            }
            parts.push(Part {
                material: layer.material.clone(),
                function: layer.function.clone(),
                triangles: [first, many],
                top: Vec::new(),
                outline: shape,
            });
        }
    }
    let deviation = i64::from(rounded);
    let per = Length::STEPS_PER_MM;
    let floor = |s: i64| s.checked_div_euclid(per).unwrap_or(0);
    let ceil = |s: i64| match s.checked_rem_euclid(per) {
        Some(0) => floor(s),
        _ => floor(s).saturating_add(1),
    };
    let xs = joints.outline.iter().map(|p| p[0]);
    let ys = joints.outline.iter().map(|p| p[1]);
    let (min, max) = (
        [
            floor(xs.clone().min().unwrap_or(0)),
            floor(ys.clone().min().unwrap_or(0)),
            0,
        ],
        [
            ceil(xs.max().unwrap_or(0)),
            ceil(ys.max().unwrap_or(0)),
            ceil(wall.height),
        ],
    );
    let body = ArcBody {
        kind: "wall.arc",
        outline: outline.clone(),
        height,
    };
    let displays = (0..2)
        .map(|lod| Display {
            lod,
            deviation,
            mesh: Mesh {
                positions: positions.clone(),
                indices: indices.clone(),
            },
            outline: outline.clone(),
            top: Vec::new(),
            parts: parts.clone(),
            plan: Vec::new(),
            lines: Vec::new(),
        })
        .collect();
    Ok(Built {
        body: serde_json::to_vec(&body).unwrap_or_default(),
        bounds: Bounds { min, max },
        names: crate::stand_in::box_names(),
        displays,
    })
}
