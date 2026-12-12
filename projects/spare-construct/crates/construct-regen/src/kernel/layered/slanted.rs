//! A slanted wall's layers (job 28.32), and the layers of every wall joined with one (piece A254):
//! each piece of a layer between its corners at its base and at its top, asked of the engine as a
//! polyhedron, since the engine extrudes only straight up.
//!
//! - [`tops`]: each piece's corners at its top: its joints at its top where it is joined among
//!   slanted walls ([`crate::wall_plan::Joints::top`], each piece's corners in the order of the
//!   same piece's at its base, as the join rule makes them at both heights from the same faces);
//!   else, for a slanted wall, each of its base corners moved by its lean; `None` for an upright
//!   wall joined with no slanted one.
//! - [`between`]: the flat faces of a piece between its corners at its base and at its top: its
//!   top, its base, and a side for each side of its base. Each side is where the same plane
//!   crosses both heights, so its four corners are on one plane but for the rounding of each to
//!   the grid: a side exactly flat is one face, else two triangles. A side farther off one plane
//!   than that rounding is a fault, never a solid: its top's corners would not be its base's.
//!
//! Depends on num-bigint for the exact plane test. Nothing here is interim.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "arbitrary-precision whole numbers for the plane tests, which never overflow"
)]

use super::super::fault;
use crate::wall_plan::Layered;
use construct_model::geometry::GeometryError;
use engine_geometry::value::engine::Facet;
use engine_geometry::value::grid::P3;
use num_bigint::BigInt;
use num_traits::Zero;

/// Layer `at`'s pieces' corners at the top of `wall`, for its `pieces` at its base, in the
/// building grid's steps: see the module header.
///
/// # Errors
///
/// `BadJoins` for joints at its top that do not match its pieces at its base, piece for piece and
/// corner for corner; `TooBig` beyond the grid.
pub(super) fn tops(
    wall: &Layered,
    at: usize,
    pieces: &[Vec<[i64; 2]>],
) -> Result<Option<Vec<Vec<[i64; 2]>>>, GeometryError> {
    if let Some(top) = wall.joined.as_ref().and_then(|j| j.solids().top.as_deref()) {
        let tops = top.layers.get(at).cloned().unwrap_or_default();
        let matched =
            tops.len() == pieces.len() && tops.iter().zip(pieces).all(|(t, p)| t.len() == p.len());
        if !matched {
            return Err(fault(
                "BadJoins",
                format!("layer {at}'s joints at its top do not match its pieces at its base"),
            ));
        }
        return Ok(Some(tops));
    }
    if wall.slant == 0 {
        return Ok(None);
    }
    pieces
        .iter()
        .map(|piece| wall.leaned(piece))
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

fn big(p: &P3) -> [BigInt; 3] {
    [p.x.get().into(), p.y.get().into(), p.z.get().into()]
}

fn minus(a: &[BigInt; 3], b: &[BigInt; 3]) -> [BigInt; 3] {
    [&a[0] - &b[0], &a[1] - &b[1], &a[2] - &b[2]]
}

fn cross(a: &[BigInt; 3], b: &[BigInt; 3]) -> [BigInt; 3] {
    [
        &a[1] * &b[2] - &a[2] * &b[1],
        &a[2] * &b[0] - &a[0] * &b[2],
        &a[0] * &b[1] - &a[1] * &b[0],
    ]
}

fn dot(a: &[BigInt; 3], b: &[BigInt; 3]) -> BigInt {
    &a[0] * &b[0] + &a[1] * &b[1] + &a[2] * &b[2]
}

/// The faces of one side, `a0` to `b0` along the base and `b1` to `a1` along the top: one face
/// when its corners are on one plane, two triangles when rounding has moved `b1` off it by no
/// more than `tol` steps.
fn side(a0: P3, b0: P3, b1: P3, a1: P3, tol: i64) -> Result<Vec<Facet>, GeometryError> {
    let o = big(&a0);
    let n = cross(&minus(&big(&b0), &o), &minus(&big(&a1), &o));
    let off = dot(&n, &minus(&big(&b1), &o));
    if off.is_zero() {
        return Ok(vec![Facet {
            corners: vec![a0, b0, b1, a1],
        }]);
    }
    // Its distance from the plane is |off| / |n|; compare squares.
    let tol = BigInt::from(tol);
    if &off * &off > &tol * &tol * dot(&n, &n) {
        return Err(fault(
            "BadJoins",
            "a piece's corners at its top do not line up with its corners at its base",
        ));
    }
    Ok(vec![
        Facet {
            corners: vec![a0, b0, b1],
        },
        Facet {
            corners: vec![a0, b1, a1],
        },
    ])
}

/// The flat faces of a piece between its corners `low` at its base and `high` at its top, both
/// anticlockwise seen from above and corner for corner, each face anticlockwise seen from outside;
/// `tol` the engine's steps a corner's rounding may move a side off one plane by.
///
/// # Errors
///
/// `BadJoins` for corners that do not pair up or a side off one plane by more than `tol`.
pub(super) fn between(low: &[P3], high: &[P3], tol: i64) -> Result<Vec<Facet>, GeometryError> {
    if low.len() != high.len() || low.len() < 3 {
        return Err(fault(
            "BadJoins",
            "a piece's corners at its top are not as many as at its base",
        ));
    }
    let mut faces = vec![
        Facet {
            corners: high.to_vec(),
        },
        Facet {
            corners: low.iter().rev().copied().collect(),
        },
    ];
    // Each side, from each corner to the next, the last to the first.
    for (at, next) in (0..low.len()).zip((1..low.len()).chain([0])) {
        if let (Some(&a0), Some(&b0), Some(&b1), Some(&a1)) =
            (low.get(at), low.get(next), high.get(next), high.get(at))
        {
            faces.extend(side(a0, b0, b1, a1, tol)?);
        }
    }
    Ok(faces)
}
