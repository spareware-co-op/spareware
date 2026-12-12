//! A part of an attached wall as the engine is asked for it (piece A238): a prism where its base
//! and its top are each one height, as every part was before; where either slopes (a top attached
//! to a roof's underside, construct-standard 02-walls, read from the other program, 2027, 12 Dec
//! 2026: one sloped face in the roof's underside plane, across the wall's thickness and along its
//! length), one solid of flat faces, the engine's polyhedron, made at once.
//!
//! The faces of a sloped part: each corner at its base's height and at its top's there, each
//! rounded once to the grid (construct-walls' `Part::bases` and `Part::tops`), so two parts that
//! share a corner share its heights. Its top is one face where its corners lie exactly on one
//! plane, else the triangles from one corner (rounding can lift a corner off the plane by less
//! than a step); its underside likewise; and on each side an upright face from the underside to
//! the top, a triangle where the top meets the base at one end, none where it meets it at both
//! (the top and the underside then share that side). Every face is anticlockwise seen from outside.
//!
//! Depends on construct-walls (the part) and the engine's grid points. Nothing here is interim.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "arbitrary-precision whole numbers for the one plane test, which never overflow"
)]

use super::super::fault;
use super::point;
use construct_model::geometry::GeometryError;
use engine_geometry::value::engine::Facet;
use engine_geometry::value::grid::P3;
use num_bigint::BigInt;
use num_traits::Zero;

/// The faces of `part`, a sloped part in the engine's steps (this module's header).
///
/// # Errors
///
/// `AttachedThrough` where its top is below its base at a corner or meets it at every one (no
/// volume), in the other program's words as construct-walls gives them; `BadAttached` for a part
/// whose corners give no triangles with an area from any one of them; a corner beyond the grid.
pub(super) fn facets(part: &construct_walls::Part) -> Result<Vec<Facet>, GeometryError> {
    let beyond = || fault("BadAttached", "a part's corner is beyond the grid");
    let (bases, tops) = (
        part.bases().ok_or_else(beyond)?,
        part.tops().ok_or_else(beyond)?,
    );
    let through = || {
        fault(
            "AttachedThrough",
            construct_walls::WallError::AttachedThrough.to_string(),
        )
    };
    if bases.iter().zip(&tops).any(|(b, t)| t < b) || bases == tops {
        return Err(through());
    }
    let low = part
        .corners
        .iter()
        .zip(&bases)
        .map(|(&xy, &z)| point(xy, z))
        .collect::<Result<Vec<P3>, _>>()?;
    let high = part
        .corners
        .iter()
        .zip(&tops)
        .map(|(&xy, &z)| point(xy, z))
        .collect::<Result<Vec<P3>, _>>()?;
    let apex = part
        .apex()
        .ok_or_else(|| fault("BadAttached", "a part has three corners in line in plan"))?;
    let mut out = Vec::new();
    // Its top, seen from above: its corners' own order.
    out.extend(cap(&high, apex, false));
    // Its underside, seen from below: the other way round.
    out.extend(cap(&low, apex, true));
    let count = part.corners.len();
    for at in 0..count {
        let next = (at + 1) % count;
        let (Some(&a0), Some(&b0), Some(&b1), Some(&a1)) =
            (low.get(at), low.get(next), high.get(next), high.get(at))
        else {
            continue;
        };
        let mut corners = vec![a0, b0];
        if b1 != b0 {
            corners.push(b1);
        }
        if a1 != a0 {
            corners.push(a1);
        }
        if corners.len() >= 3 {
            out.push(Facet { corners });
        }
    }
    Ok(out)
}

/// A cap of a part: one face where `corners` lie on one plane, else the triangles from `apex`
/// (construct-walls' `Part::apex`, as its volume is measured);
/// turned round when `below`, to be anticlockwise seen from beneath.
fn cap(corners: &[P3], apex: usize, below: bool) -> Vec<Facet> {
    let turn = |mut corners: Vec<P3>| {
        if below {
            corners.reverse();
        }
        Facet { corners }
    };
    if flat(corners, apex) {
        return vec![turn(corners.to_vec())];
    }
    let count = corners.len();
    let at = |j: usize| corners.get((apex + j) % count).copied();
    (1..count.saturating_sub(1))
        .filter_map(|i| Some(turn(vec![at(0)?, at(i)?, at(i + 1)?])))
        .collect()
}

/// Whether every corner lies exactly on the plane of the three from `apex` (their plan points are
/// not in line, so that plane is not upright).
fn flat(corners: &[P3], apex: usize) -> bool {
    let big = |p: P3| {
        [
            BigInt::from(p.x.get()),
            BigInt::from(p.y.get()),
            BigInt::from(p.z.get()),
        ]
    };
    let less = |p: &[BigInt; 3], q: &[BigInt; 3]| [&p[0] - &q[0], &p[1] - &q[1], &p[2] - &q[2]];
    let count = corners.len().max(1);
    let at = |j: usize| corners.get((apex + j) % count).copied();
    let (Some(origin), Some(first), Some(second)) = (at(0), at(1), at(2)) else {
        return true;
    };
    let origin = big(origin);
    let (along, across) = (less(&big(first), &origin), less(&big(second), &origin));
    let normal = [
        &along[1] * &across[2] - &along[2] * &across[1],
        &along[2] * &across[0] - &along[0] * &across[2],
        &along[0] * &across[1] - &along[1] * &across[0],
    ];
    corners.iter().all(|&corner| {
        let off = less(&big(corner), &origin);
        (&normal[0] * &off[0] + &normal[1] * &off[1] + &normal[2] * &off[2]).is_zero()
    })
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "tests, on small known numbers"
)]
mod tests {
    use super::*;
    use construct_walls::{Height, Part};

    fn heights(facet: &Facet) -> Vec<[i64; 3]> {
        facet
            .corners
            .iter()
            .map(|p| [p.x.get(), p.y.get(), p.z.get()])
            .collect()
    }

    /// The signed volume the faces enclose, six times over (each face fanned from its first
    /// corner, against the origin): above zero when every face is anticlockwise from outside.
    fn six_volume(faces: &[Facet]) -> i128 {
        let mut sum = 0_i128;
        for face in faces {
            let c = heights(face);
            for i in 1..c.len() - 1 {
                let (a, b, d) = (
                    c[0].map(i128::from),
                    c[i].map(i128::from),
                    c[i + 1].map(i128::from),
                );
                sum += a[0] * (b[1] * d[2] - b[2] * d[1]) - a[1] * (b[0] * d[2] - b[2] * d[0])
                    + a[2] * (b[0] * d[1] - b[1] * d[0]);
            }
        }
        sum
    }

    /// Every side of every face is the side of exactly one other, run the other way.
    fn closed(faces: &[Facet]) -> bool {
        let mut sides = Vec::new();
        for face in faces {
            let c = heights(face);
            for i in 0..c.len() {
                sides.push((c[i], c[(i + 1) % c.len()]));
            }
        }
        sides.iter().all(|&(a, b)| {
            sides.iter().filter(|&&s| s == (b, a)).count() == 1
                && sides.iter().filter(|&&s| s == (a, b)).count() == 1
        })
    }

    #[test]
    fn a_part_under_a_plane_is_one_top_one_underside_and_an_upright_side_each() {
        // z = 20 + x over a 10 by 4 rectangle, from a flat base at 3.
        let part = Part {
            corners: vec![[0, 0], [10, 0], [10, 4], [0, 4]],
            base: Height::Flat(3),
            top: Height::plane([[0, 0, 20], [10, 0, 30], [0, 10, 20]]).unwrap(),
        };
        let faces = facets(&part).unwrap();
        assert_eq!(faces.len(), 6);
        assert_eq!(
            heights(&faces[0]),
            vec![[0, 0, 20], [10, 0, 30], [10, 4, 30], [0, 4, 20]]
        );
        assert_eq!(
            heights(&faces[1]),
            vec![[0, 4, 3], [10, 4, 3], [10, 0, 3], [0, 0, 3]]
        );
        assert_eq!(
            heights(&faces[2]),
            vec![[0, 0, 3], [10, 0, 3], [10, 0, 30], [0, 0, 20]]
        );
        assert!(closed(&faces));
        // Its volume: 40 of plan times 22 on average, six times over.
        assert_eq!(six_volume(&faces), 6 * 40 * 22);
    }

    #[test]
    fn a_top_whose_rounded_corners_leave_its_plane_is_triangles_from_one_corner() {
        // z = 30 + x / 3 + y / 3: its corners 30, 33⅓, 34⅔ and 31⅓ round to 30, 33, 35 and 31,
        // which lie on no one plane (30 + 35 is not 33 + 31).
        let part = Part {
            corners: vec![[0, 0], [10, 0], [10, 4], [0, 4]],
            base: Height::Flat(0),
            top: Height::plane([[0, 0, 30], [3, 0, 31], [0, 3, 31]]).unwrap(),
        };
        let faces = facets(&part).unwrap();
        assert_eq!(
            heights(&faces[0]),
            vec![[0, 0, 30], [10, 0, 33], [10, 4, 35]]
        );
        assert_eq!(
            heights(&faces[1]),
            vec![[0, 0, 30], [10, 4, 35], [0, 4, 31]]
        );
        assert_eq!(
            heights(&faces[2]),
            vec![[0, 4, 0], [10, 4, 0], [10, 0, 0], [0, 0, 0]]
        );
        assert_eq!(faces.len(), 2 + 1 + 4);
        assert!(closed(&faces));
        assert!(six_volume(&faces) > 0);
    }

    #[test]
    fn a_top_meeting_the_base_at_one_end_leaves_a_triangle_and_at_both_no_side() {
        // A wedge: z = x over x 0..10, from a flat base at 0, so the top meets the base along
        // x = 0, both its ends.
        let part = Part {
            corners: vec![[0, 0], [10, 0], [10, 4], [0, 4]],
            base: Height::Flat(0),
            top: Height::plane([[0, 0, 0], [10, 0, 10], [0, 10, 0]]).unwrap(),
        };
        let faces = facets(&part).unwrap();
        // Top, underside, two triangles along y and the end at x = 10; none at x = 0.
        assert_eq!(faces.len(), 5);
        assert_eq!(heights(&faces[2]), vec![[0, 0, 0], [10, 0, 0], [10, 0, 10]]);
        assert_eq!(
            heights(&faces[3]),
            vec![[10, 0, 0], [10, 4, 0], [10, 4, 10], [10, 0, 10]]
        );
        assert!(closed(&faces));
        assert_eq!(six_volume(&faces), 6 * 40 * 5);
    }

    #[test]
    fn a_top_below_its_base_or_on_it_everywhere_is_refused() {
        let corners = vec![[0, 0], [10, 0], [10, 4], [0, 4]];
        let below = Part {
            corners: corners.clone(),
            base: Height::Flat(5),
            top: Height::plane([[0, 0, 0], [10, 0, 10], [0, 10, 0]]).unwrap(),
        };
        assert_eq!(facets(&below).unwrap_err().code, "AttachedThrough");
        let on = Part {
            corners,
            base: Height::plane([[0, 0, 0], [10, 0, 10], [0, 10, 0]]).unwrap(),
            top: Height::plane([[0, 0, 0], [10, 0, 10], [0, 10, 0]]).unwrap(),
        };
        assert_eq!(facets(&on).unwrap_err().code, "AttachedThrough");
    }

    #[test]
    fn the_faces_enclose_the_volume_construct_walls_measures() {
        let part = Part {
            corners: vec![[0, 0], [10, 0], [10, 4], [0, 4]],
            base: Height::Flat(0),
            top: Height::plane([[0, 0, 30], [3, 0, 31], [0, 3, 31]]).unwrap(),
        };
        assert_eq!(Some(six_volume(&facets(&part).unwrap())), part.six_volume());
    }
}
