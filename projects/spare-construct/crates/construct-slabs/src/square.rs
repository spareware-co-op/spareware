//! A floor's layer faces measured square to its top (piece A113, job 14.15b, CON-A4-F4): where each
//! face between two layers, and the bottom face, lies under a sloped or shape-edited top.
//!
//! **The rule** (the decision note `notes/CON-A4-F4-layers-square-to-face.md`). A layer's thickness
//! is measured square to the face it lies under, as an architect measures a sloped or folded slab.
//! Each face between layers is held as points plumb under the top face's corners, so every side
//! face stays upright and the floor's plan is its boundary. Under a corner where the top falls by
//! `g` (its rise over its run, along its steepest line), the face that is `T` below the top on a
//! flat floor (the thicknesses of the layers above it added up) is let down by `T sqrt(1 + g^2)`:
//! `T` measured square to a plane of that fall. That depth is worked out exactly and rounded once
//! to the nearest grid step, a half up (main's any-angle rule of 28 Nov), from `T` itself and never
//! from the face above it, so no depth is rounded twice; a layer's thickness at a corner is the
//! difference of its two faces' depths there.
//!
//! - **A sloped floor** (one plane, piece A72): `g` is the plane's everywhere, so every face is a
//!   plane parallel to the top, each layer is its thickness square to the slope to within half a
//!   grid step, and its volume is its plan area times the difference of its faces' depths, exactly.
//! - **A shape-edited floor** (piece A99): its top is flat triangles of different falls. Under a
//!   corner, `g^2` is the mean of the squared falls of the triangles that meet there, each counted
//!   by its plan area: a ratio of whole numbers, so the depth has one square root and is rounded
//!   once exactly (integer square roots in num-bigint's integers). Where every triangle at a corner
//!   falls alike (a run of one slope, a ridge or a valley falling equally both ways) the faces under
//!   it are the thicknesses square to them exactly; where they differ, a depth lies between theirs,
//!   and each layer's volume is still, to the first order in the falls, its thickness times its
//!   top's true area, which a thickness square to each face gives. A layer is its triangles'
//!   pieces, each between two flat triangles plumb under the top's (every side upright and flat);
//!   a piece's volume is its plan area times the mean of its three corners' thicknesses, a sixth of
//!   a whole number of cubic steps, and a layer's volume is their sum: held exactly when it is a
//!   whole number of half cubic steps, which a volume holds (piece A103), and otherwise rounded
//!   once to the nearest cubic step, a half up.
//! - **The variable layer**: the faces down to its top follow the top as above, the faces below it
//!   stay flat at their plain depths, and it fills between; a corner where it would be no
//!   thickness is refused, naming the point there, or the corner when no point is there.
//! - **A flat floor** is as before: every face at its plain depth, and nothing of this module
//!   reaches its filled recipe, so its bytes do not change.
//!
//! Depends on [`crate::shape`] (a slope's stretch and the nearest root), [`crate::top`] (the
//! triangles), [`crate::layers`], [`crate::measure`] (the plan area) and num-bigint (MIT OR
//! Apache-2.0). Nothing here is interim: it is exact by main's rule.

use crate::error::SlabError;
use crate::layers::Layers;
use crate::measure::area;
use crate::shape::{Shape, stretched_root};
use crate::top::{EditError, Face, Top};
use construct_params::{Length, Volume};
use construct_solver::Point;
use num_bigint::BigUint;
use std::collections::BTreeMap;

/// Where a floor's layer faces lie under its top, as the module header says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Depths {
    /// A flat floor, or one with slab edges: every face at its plain depth
    /// ([`Layers::depths`]).
    Plain,
    /// A sloped floor: each face's depth plumb under every point of the top, the top face's (0)
    /// first and the bottom face's last.
    Sloped(Vec<Length>),
    /// A shape-edited floor: for each triangle of its top ([`Top::faces`], in that order), for
    /// each of its three corners, the depth plumb under that corner of each face that follows the
    /// top, the top face's (0) first: every face of a type with no variable layer, or the faces
    /// down to the variable layer's top.
    Edited(Vec<[Vec<Length>; 3]>),
}

/// `depth sqrt(over / under)` to the nearest grid step, a half up: `depth` at least nothing,
/// `under` above zero.
fn stretched(depth: Length, (over, under): (&BigUint, &BigUint)) -> Result<Length, SlabError> {
    let steps = u64::try_from(depth.steps()).map_err(|_| SlabError::OutOfRange)?;
    let (root, _) = stretched_root(&BigUint::from(steps), over, under);
    i64::try_from(root)
        .map(Length::from_steps)
        .map_err(|_| SlabError::OutOfRange)
}

/// The stretch `1 + g^2` under a corner where `faces` meet, as `(over, under)`, `under` above
/// zero: `g^2` the mean of their squared falls, each counted by its plan area.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "whole numbers of any size cannot overflow, and nothing here divides"
)]
fn corner_stretch(faces: &[&Face]) -> (BigUint, BigUint) {
    // A triangle's fall is (gx, gy) / den, den twice its plan area (`Face::gradient`), so its plan
    // area times its fall squared is (gx^2 + gy^2) / (2 den), and the plan areas add up to half the
    // dens' sum: g^2 is (sum of (gx^2 + gy^2) / den) / (sum of den), held as p / (q s).
    let mut p = BigUint::from(0_u32);
    let mut q = BigUint::from(1_u32);
    let mut s = BigUint::from(0_u32);
    for face in faces {
        let ([gx, gy], den) = face.gradient();
        let den = BigUint::from(den.unsigned_abs());
        let (gx, gy) = (
            BigUint::from(gx.unsigned_abs()),
            BigUint::from(gy.unsigned_abs()),
        );
        let m = &gx * &gx + &gy * &gy;
        p = p * &den + m * &q;
        q *= &den;
        s += den;
    }
    if s == BigUint::from(0_u32) {
        return (BigUint::from(1_u32), BigUint::from(1_u32));
    }
    let under = q * s;
    (&under + p, under)
}

/// A corner of a top face triangle in plan.
fn plan(corner: [i64; 3]) -> (i64, i64) {
    (corner[0], corner[1])
}

impl Shape {
    /// Where the faces of a floor of `layers` lie under its top, as the module header says.
    ///
    /// # Errors
    /// [`EditError::VariableTooThin`] (naming the point) or [`EditError::VariableTooThinAt`]
    /// (naming a corner with no point), each as [`SlabError::Edit`], for a shape-edited floor
    /// whose variable layer would be no thickness under a corner; [`SlabError::OutOfRange`] when a
    /// depth does not fit a length.
    pub fn depths(&self, layers: &Layers) -> Result<Depths, SlabError> {
        if let Some(top) = self.top() {
            return self.edited_depths(top, layers).map(Depths::Edited);
        }
        let Some(slope) = self.slope() else {
            return Ok(Depths::Plain);
        };
        let (over, under) = slope.stretch().ok_or(SlabError::OutOfRange)?;
        let big = |n: i128| {
            u128::try_from(n)
                .map(BigUint::from)
                .map_err(|_| SlabError::OutOfRange)
        };
        let (over, under) = (big(over)?, big(under)?);
        layers
            .depths()
            .iter()
            .map(|depth| stretched(*depth, (&over, &under)))
            .collect::<Result<Vec<_>, _>>()
            .map(Depths::Sloped)
    }

    /// A shape-edited floor's [`Depths::Edited`] for `layers`.
    fn edited_depths(
        &self,
        top: &Top,
        layers: &Layers,
    ) -> Result<Vec<[Vec<Length>; 3]>, SlabError> {
        let plain = layers.depths();
        let follow = layers
            .variable()
            .map_or(plain.len(), |v| v.saturating_add(1));
        let following = plain.get(..follow).ok_or(SlabError::OutOfRange)?;
        let mut meeting: BTreeMap<(i64, i64), Vec<&Face>> = BTreeMap::new();
        for face in top.faces() {
            for corner in face.corners {
                meeting.entry(plan(corner)).or_default().push(face);
            }
        }
        let mut under: BTreeMap<(i64, i64), Vec<Length>> = BTreeMap::new();
        for (corner, faces) in &meeting {
            let (over, below) = corner_stretch(faces);
            let depths = following
                .iter()
                .map(|depth| stretched(*depth, (&over, &below)))
                .collect::<Result<Vec<_>, _>>()?;
            under.insert(*corner, depths);
        }
        if let Some(v) = layers.variable() {
            let bottom = plain
                .get(v.saturating_add(1))
                .ok_or(SlabError::OutOfRange)?;
            for face in top.faces() {
                for corner in face.corners {
                    let at = under
                        .get(&plan(corner))
                        .and_then(|d| d.last())
                        .ok_or(SlabError::OutOfRange)?;
                    // The variable layer runs from its plain bottom up to the face over it there.
                    let thickness = corner[2]
                        .checked_add(bottom.steps())
                        .and_then(|t| t.checked_sub(at.steps()))
                        .ok_or(SlabError::OutOfRange)?;
                    if thickness <= 0 {
                        return Err(self.too_thin(corner, v));
                    }
                }
            }
        }
        top.faces()
            .iter()
            .map(|face| {
                let mut out: [Vec<Length>; 3] = Default::default();
                for (slot, corner) in out.iter_mut().zip(face.corners) {
                    slot.clone_from(under.get(&plan(corner)).ok_or(SlabError::OutOfRange)?);
                }
                Ok(out)
            })
            .collect()
    }

    /// The refusal of a variable layer `layer` of no thickness under `corner`: naming the point
    /// there, or the corner.
    fn too_thin(&self, corner: [i64; 3], layer: usize) -> SlabError {
        let at = Point {
            x: corner[0],
            y: corner[1],
        };
        let point = self
            .edits()
            .and_then(|edits| edits.points().iter().find(|p| p.at == at));
        SlabError::Edit(match point {
            Some(point) => EditError::VariableTooThin {
                point: point.id.clone(),
                layer,
            },
            None => EditError::VariableTooThinAt { at, layer },
        })
    }

    /// Each layer's volume, top first, as the module header says; `None` for a flat floor, whose
    /// layers each hold the plan area times their thickness.
    ///
    /// # Errors
    /// Those of [`Shape::depths`]; [`SlabError::OutOfRange`] when a sum does not fit 128 bits.
    pub fn layer_volumes(&self, layers: &Layers) -> Result<Option<Vec<Volume>>, SlabError> {
        let plan_area = area(self.boundary())?;
        match self.depths(layers)? {
            Depths::Plain => Ok(None),
            Depths::Sloped(depths) => depths
                .windows(2)
                .map(|pair| match pair {
                    [above, below] => below
                        .checked_sub(*above)
                        .and_then(|t| plan_area.checked_mul(t))
                        .ok_or(SlabError::OutOfRange),
                    _ => Err(SlabError::OutOfRange),
                })
                .collect::<Result<Vec<_>, _>>()
                .map(Some),
            Depths::Edited(under) => {
                let top = self.top().ok_or(SlabError::OutOfRange)?;
                edited_volumes(top, &under, layers, plan_area).map(Some)
            }
        }
    }
}

/// A shape-edited floor's layers' volumes: a layer that follows the top, the sum over its
/// triangles of twice the plan area times its three corners' thicknesses, sixfold; the variable
/// one, the same from its plain bottom up to the face over it; a layer below it, the plan area
/// times its thickness. Each sixfold sum is held exactly when it is a whole number of half cubic
/// steps and otherwise rounded once to the nearest cubic step, a half up.
fn edited_volumes(
    top: &Top,
    under: &[[Vec<Length>; 3]],
    layers: &Layers,
    plan_area: construct_params::Area,
) -> Result<Vec<Volume>, SlabError> {
    let plain = layers.depths();
    let mut out = Vec::with_capacity(layers.layers().len());
    for (at, layer) in layers.layers().iter().enumerate() {
        let next = at.saturating_add(1);
        let variable = layers.variable();
        let below_variable = variable.is_some_and(|v| at > v);
        if below_variable {
            out.push(
                plan_area
                    .checked_mul(layer.thickness)
                    .ok_or(SlabError::OutOfRange)?,
            );
            continue;
        }
        let bottom = plain.get(next).ok_or(SlabError::OutOfRange)?;
        let mut six = 0_i128;
        for (face, corners) in top.faces().iter().zip(under) {
            let mut thick = 0_i128;
            for (corner, depths) in face.corners.iter().zip(corners) {
                let upper = depths.get(at).ok_or(SlabError::OutOfRange)?;
                let t = if variable == Some(at) {
                    // From the plain bottom, flat, up to the face over the variable layer.
                    corner[2]
                        .checked_add(bottom.steps())
                        .and_then(|z| z.checked_sub(upper.steps()))
                } else {
                    depths
                        .get(next)
                        .and_then(|lower| lower.steps().checked_sub(upper.steps()))
                }
                .ok_or(SlabError::OutOfRange)?;
                thick = thick
                    .checked_add(i128::from(t))
                    .ok_or(SlabError::OutOfRange)?;
            }
            six = face
                .twice_area()
                .checked_mul(thick)
                .and_then(|v| six.checked_add(v))
                .ok_or(SlabError::OutOfRange)?;
        }
        // six / 6 cubic steps is six / 3 half cubic steps: exact when 3 divides it (piece A103);
        // otherwise the nearest whole number to six / 6, a half up: floor((six + 3) / 6).
        let volume = if six.checked_rem(3) == Some(0) {
            Volume::from_half_cubic_steps(six.checked_div(3).ok_or(SlabError::OutOfRange)?)
        } else {
            let whole = six
                .checked_add(3)
                .and_then(|n| n.checked_div_euclid(6))
                .ok_or(SlabError::OutOfRange)?;
            Volume::checked_from_cubic_steps(whole).ok_or(SlabError::OutOfRange)?
        };
        out.push(volume);
    }
    Ok(out)
}
