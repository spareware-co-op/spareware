//! What the voids of the families on a floor or a ceiling take from it (piece A146's review): each
//! void as it cuts its host ([`Recess`]), and what they take from each of its layers, from each
//! slab edge they cut and from the area of the face it is measured on ([`Taken`]). A page's
//! quantities of a floor are net of these, a recess taken from the layers it reaches, never from
//! the whole floor as a hole through it is.
//!
//! What voids take is the volume of their union, so where two meet (a waste beside another, a step
//! in one void's outline) nothing is taken twice: each layer's band cut at every height where a
//! void starts or ends, and in each piece of it the area that the voids through it cover
//! ([`meet::covered`]) times its height, held exactly and rounded once, to the nearest half cubic
//! step (a half up), as a floor's other volumes are counted in half cubic steps.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "num-bigint's whole numbers cannot overflow, and every height is a grid point of the \
              engine (each void's was made a P3), so a difference of two fits an i64"
)]

use super::meet::{self, Point, Ratio};
use super::{EdgeShape, Units, too_big};
use crate::floor_plan::FloorPlan;
use construct_model::geometry::GeometryError;
use construct_params::{Area, Volume};
use num_bigint::BigInt;
use num_integer::Integer as _;
use serde::Serialize;

/// One prism of a placed family's void as it cuts a floor or a ceiling, in grid steps of its
/// host's frame, as the builder cuts it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Recess {
    /// The family's permanent ID.
    pub key: String,
    /// The void's key and the prism's place among its prisms, `<void>.<n>`.
    pub role: String,
    /// Its outline in plan.
    pub ring: Vec<[i64; 2]>,
    /// The height of its lower face, from its host's top face (below it, under 0).
    pub low: i64,
    /// The height of its upper face.
    pub high: i64,
}

/// What the voids of the families on a floor or a ceiling take from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Taken {
    /// From each layer, top first.
    pub layers: Vec<Volume>,
    /// From each slab edge they cut, by its ID, in the edges' order.
    pub edges: Vec<(String, Volume)>,
    /// From the area of the face its area is measured on: a floor's top face, and a ceiling's
    /// underside, the face it is seen by. What opens that face is a void that reaches it from
    /// inside the slab.
    pub area: Area,
}

/// What `recesses` take from a floor or a ceiling (`ceiling`) of `plan`, as the module header
/// says. A thickened slab edge is passed over: the builder refuses a void that cuts one.
///
/// # Errors
/// `TooBig` for a sum beyond the quantities' range.
pub(crate) fn taken(
    plan: &FloorPlan,
    ceiling: bool,
    recesses: &[Recess],
    units: Units,
) -> Result<Taken, GeometryError> {
    let mut taken = Taken {
        layers: Vec::with_capacity(plan.layers.len()),
        edges: Vec::new(),
        area: Area::ZERO,
    };
    let mut top = 0_i64;
    for layer in &plan.layers {
        let bottom = top.checked_sub(layer.thickness).ok_or_else(too_big)?;
        taken.layers.push(volume(recesses, [bottom, top], None)?);
        top = bottom;
    }
    for edge in &plan.edges {
        let shape = EdgeShape::of(edge, units)?;
        if shape.lofted {
            continue;
        }
        let v = volume(recesses, shape.heights, Some(&shape.plan))?;
        if v != Volume::ZERO {
            taken.edges.push((edge.id.clone(), v));
        }
    }
    // A floor's top face is at 0 with the slab below it; a ceiling's underside at its bottom,
    // `top` now, with the slab above it.
    let opening: Vec<&[Point]> = recesses
        .iter()
        .filter(|r| {
            if ceiling {
                r.low <= top && r.high > top
            } else {
                r.low < 0 && r.high >= 0
            }
        })
        .map(|r| r.ring.as_slice())
        .collect();
    let twice = union(&opening, None);
    taken.area = Area::from_half_square_steps(halves(&twice).ok_or_else(too_big)?);
    Ok(taken)
}

/// The volume of the union of the voids of `recesses` between the heights `band`, inside the
/// upright prism over the convex `within` when it is given, rounded once as the module header says.
fn volume(
    recesses: &[Recess],
    [low, high]: [i64; 2],
    within: Option<&[Point]>,
) -> Result<Volume, GeometryError> {
    let reaching: Vec<&Recess> = recesses
        .iter()
        .filter(|r| r.low < high && r.high > low)
        .filter(|r| within.is_none_or(|convex| meet::meets(&r.ring, convex)))
        .collect();
    let mut heights = vec![low, high];
    for r in &reaching {
        heights.extend([r.low, r.high].into_iter().filter(|&h| low < h && h < high));
    }
    heights.sort_unstable();
    heights.dedup();
    let mut sum: Ratio = (BigInt::from(0), BigInt::from(1));
    for (&from, &to) in heights.iter().zip(heights.iter().skip(1)) {
        let rings: Vec<&[Point]> = reaching
            .iter()
            .filter(|r| r.low <= from && to <= r.high)
            .map(|r| r.ring.as_slice())
            .collect();
        let (n, d) = union(&rings, within);
        sum = meet::add(&sum, &(n * BigInt::from(to - from), d));
    }
    Ok(Volume::from_half_cubic_steps(
        halves(&sum).ok_or_else(too_big)?,
    ))
}

/// The area that any of `rings` cover, inside `within` when it is given: each group of outlines
/// that meet counted alone, and an outline that meets no other, with nothing to keep it within,
/// by its own area.
fn union(rings: &[&[Point]], within: Option<&[Point]>) -> Ratio {
    let mut group: Vec<usize> = (0..rings.len()).collect();
    for (i, a) in rings.iter().enumerate() {
        for (j, b) in rings.iter().enumerate().skip(i.saturating_add(1)) {
            let (gi, gj) = (group.get(i).copied(), group.get(j).copied());
            if let (Some(gi), Some(gj)) = (gi, gj)
                && gi != gj
                && meet::meets(a, b)
            {
                for g in &mut group {
                    if *g == gj {
                        *g = gi;
                    }
                }
            }
        }
    }
    let mut sum: Ratio = (BigInt::from(0), BigInt::from(1));
    let mut seen = group.clone();
    seen.sort_unstable();
    seen.dedup();
    for g in seen {
        let members: Vec<&[Point]> = rings
            .iter()
            .zip(&group)
            .filter(|&(_, &of)| of == g)
            .map(|(&ring, _)| ring)
            .collect();
        let area = match (members.as_slice(), within) {
            ([ring], None) => meet::area(ring),
            _ => meet::covered(&members, within),
        };
        sum = meet::add(&sum, &area);
    }
    sum
}

/// Twice `r`, to the nearest whole number, a half up: `r` counted in halves.
fn halves((n, d): &Ratio) -> Option<i128> {
    let two_d = BigInt::from(2) * d;
    let rounded = (BigInt::from(4) * n + d).div_floor(&two_d);
    i128::try_from(&rounded).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::floor_plan::{PlanEdge, PlanLayer};

    fn recess(ring: Vec<[i64; 2]>, low: i64, high: i64) -> Recess {
        Recess {
            key: "P-1".to_owned(),
            role: "cut.0".to_owned(),
            ring,
            low,
            high,
        }
    }

    fn square(x: i64, y: i64, side: i64) -> Vec<[i64; 2]> {
        vec![[x, y], [x + side, y], [x + side, y + side], [x, y + side]]
    }

    /// A void's volume is its area times its height inside the band; two that overlap are counted
    /// once where both reach; a void outside the band takes nothing; and the sum is rounded once.
    #[test]
    fn the_union_of_voids_is_counted_once() {
        let one = recess(square(0, 0, 10), -30, 0);
        assert_eq!(
            volume(std::slice::from_ref(&one), [-100, 0], None),
            Ok(Volume::from_half_cubic_steps(6000))
        );
        assert_eq!(
            volume(std::slice::from_ref(&one), [-20, -10], None),
            Ok(Volume::from_half_cubic_steps(2000))
        );
        assert_eq!(
            volume(std::slice::from_ref(&one), [-100, -30], None),
            Ok(Volume::ZERO)
        );
        // Overlapping by half its width, but only over the upper 10 of its 30.
        let other = recess(square(5, 0, 10), -10, 0);
        let both = 2 * (100 * 30 + 50 * 10);
        assert_eq!(
            volume(&[one.clone(), other], [-100, 0], None),
            Ok(Volume::from_half_cubic_steps(both))
        );
        // Two triangles whose union is 13/8, one step deep: 13/4 halves, to the nearest is 3.
        let (t1, t2) = (
            recess(vec![[0, 0], [1, 0], [0, 1]], -1, 0),
            recess(vec![[0, 0], [3, 1], [0, 1]], -1, 0),
        );
        assert_eq!(
            volume(&[t1, t2], [-1, 0], None),
            Ok(Volume::from_half_cubic_steps(3))
        );
        // Inside a convex outline, only what is inside it.
        let within: Vec<[i64; 2]> = square(0, 0, 4);
        assert_eq!(
            volume(&[one], [-100, 0], Some(&within)),
            Ok(Volume::from_half_cubic_steps(2 * 16 * 30))
        );
    }

    fn plan(layers: &[i64], edges: Vec<PlanEdge>) -> FloorPlan {
        FloorPlan {
            loops: Vec::new(),
            layers: layers
                .iter()
                .map(|&thickness| PlanLayer {
                    function: "structure".to_owned(),
                    material: "concrete-regular".to_owned(),
                    thickness,
                })
                .collect(),
            tops: Vec::new(),
            edges,
            faces: Vec::new(),
            variable: None,
            depths: Vec::new(),
            face_depths: Vec::new(),
        }
    }

    fn edge(
        id: &str,
        kind: &str,
        [x0, y0, x1, y1]: [i64; 4],
        inset: i64,
        [foot, top]: [i64; 2],
    ) -> PlanEdge {
        PlanEdge {
            id: id.to_owned(),
            kind: kind.to_owned(),
            top: [[x0, y0, top], [x1, y0, top], [x1, y1, top], [x0, y1, top]],
            foot: [
                [x0, y0 + inset, foot],
                [x1, y0 + inset, foot],
                [x1, y1 - inset, foot],
                [x0, y1 - inset, foot],
            ],
        }
    }

    /// What voids take from a floor: from each layer the part of each that lies in it; from a
    /// downturn the part inside its shape, none from a thickened edge (a void that meets one is
    /// refused before); from the area, the outlines of those that reach the top from inside it.
    /// From a ceiling, the area is its underside's.
    #[test]
    fn what_voids_take_from_each_layer_edge_and_face() {
        let units = Units::on(crate::kernel::STEP).unwrap();
        let edges = vec![
            edge("e0", "downturn", [0, 0, 400, 10], 0, [-600, -200]),
            edge("e1", "thickened", [0, 100, 400, 110], 2, [-400, -200]),
        ];
        let floor = plan(&[50, 150], edges);
        let voids = [
            // Half over the downturn, down to 100 under the underside.
            recess(square(0, 5, 10), -300, 0),
            // Over the thickened edge.
            recess(square(100, 100, 10), -300, 0),
            // Wholly above the top: it opens nothing.
            recess(square(200, 200, 10), 0, 50),
        ];
        let floor_taken = taken(&floor, false, &voids, units).unwrap();
        assert_eq!(
            floor_taken.layers,
            vec![
                Volume::from_half_cubic_steps(2 * 2 * 100 * 50),
                Volume::from_half_cubic_steps(2 * 2 * 100 * 150),
            ]
        );
        assert_eq!(
            floor_taken.edges,
            vec![("e0".to_owned(), Volume::from_half_cubic_steps(2 * 50 * 100))]
        );
        assert_eq!(floor_taken.area, Area::from_half_square_steps(2 * 200));

        let lights = [
            // From the underside up 50.
            recess(square(0, 50, 10), -200, -150),
            // Wholly under the underside.
            recess(square(300, 300, 10), -260, -200),
        ];
        let slab = plan(&[50, 150], Vec::new());
        let ceiling = taken(&slab, true, &lights, units).unwrap();
        assert_eq!(ceiling.area, Area::from_half_square_steps(2 * 100));
        assert_eq!(
            ceiling.layers,
            vec![Volume::ZERO, Volume::from_half_cubic_steps(2 * 100 * 50)]
        );
        assert_eq!(
            taken(&slab, false, &lights, units).unwrap().area,
            Area::ZERO
        );
    }

    /// A ceiling's underside is opened only by a void reaching up into the slab from it, not by
    /// one that ends at it from below.
    #[test]
    fn a_ceiling_is_opened_only_by_a_void_reaching_into_it() {
        let units = Units::on(crate::kernel::STEP).unwrap();
        let slab = plan(&[50, 150], Vec::new());
        let lights = [
            recess(square(0, 50, 10), -200, -150),
            recess(square(300, 300, 20), -260, -200),
        ];
        assert_eq!(
            taken(&slab, true, &lights, units).unwrap().area,
            Area::from_half_square_steps(2 * 100)
        );
    }

    /// Halves are rounded to the nearest, a half up, below zero as above.
    #[test]
    fn halves_round_to_the_nearest() {
        let r = |n: i64, d: i64| (BigInt::from(n), BigInt::from(d));
        assert_eq!(halves(&r(13, 8)), Some(3), "3.25");
        assert_eq!(halves(&r(7, 4)), Some(4), "3.5, a half up");
        assert_eq!(halves(&r(5, 8)), Some(1), "1.25");
        assert_eq!(halves(&r(-7, 4)), Some(-3), "-3.5, a half up");
        assert_eq!(halves(&r(0, 1)), Some(0));
    }
}
