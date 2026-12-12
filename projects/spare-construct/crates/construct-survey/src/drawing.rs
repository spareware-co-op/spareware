//! Drawings: the ground in a DXF or DWG drawing's layers.
//!
//! What it promises: the drawing is read by cadkit into one model for both formats; from its model
//! space, every layer is a group (its name as the drawing gives it, a layer left unnamed being
//! [`DEFAULT_LAYER`]), so a person keeps the layers holding the ground and leaves out the rest. What
//! gives points, each where the drawing has it in the world, its elevation and all:
//! - a point;
//! - a line's two ends, a polyline's vertices (a 2D one at its elevation, a 3D one as drawn), and an
//!   arc's, a circle's, an ellipse's or a spline's points along it ([`crate::curve`], within
//!   [`TOLERANCE_MM`] of it, as a polyline's arc segments are): each the points of a breakline of
//!   its group, closed when it is (a contour round a hill, a kerb round an island);
//! - a 3D face's corners and a mesh's vertices: a ground model drawn as triangles;
//! - a block reference's insertion point, in the group "LAYER: blocks";
//! - a text whose whole text is one number: a point where it is written, at that number in the unit
//!   levels are written in, in the group "LAYER: levels";
//! - a block reference's attribute whose whole text is one number: the same, in a group of its tag,
//!   "LAYER: attribute TAG", so a level is kept and a point's number left out.
//!
//! A point a group already has is not added to it again, so faces sharing a corner give it once.
//! Hatches, dimensions, filled 2D solids and everything else are passed over, as are a drawing's
//! paper spaces and the insides of its blocks. Each coordinate is a double; it is read exactly,
//! from its bits, to the nearest grid step ([`crate::number::of_double`]). The drawing's unit is the
//! one its header names, unless the person names another; a drawing naming none of [`Unit`]'s is
//! refused until the person names one, never guessed at. Where a survey's points are numbered by
//! line, a drawing's are numbered by entity, its place in the model space from 1; an entity with a
//! coordinate that is not a length is skipped, with why.
//!
//! Depends on cadkit (`cadkit-core`, `cadkit-dxf`, `cadkit-dwg`) and construct-params. Nothing here
//! is interim.

use crate::curve;
use crate::error::SurveyError;
use crate::number::{Unit, of_double, read as length};
use crate::survey::{Group, LandPoint, Numbering, Shot, Skipped, Survey, group_named};
use cadkit_core::{Document, Entity, EntityKind, LengthUnit, Point3, ReadOptions, Value};
use construct_params::Length;
use std::collections::{BTreeMap, BTreeSet};

/// What a group of a layer's block references is named: the layer, then this.
pub const BLOCKS: &str = ": blocks";

/// What a group of a layer's levels written as text is named: the layer, then this.
pub const LEVELS: &str = ": levels";

/// What a group of a layer's block attributes of one tag is named: the layer, this, then the tag.
pub const ATTRIBUTE: &str = ": attribute ";

/// The layer an entity with none is on.
pub const DEFAULT_LAYER: &str = "0";

/// How close a curve's points keep to it, in millimetres.
pub const TOLERANCE_MM: u32 = 10;

/// Why an entity with a coordinate that does not read is skipped.
const NOT_A_LENGTH: &str = "a coordinate of it is not a number, or is past what a length holds";

/// Why an entity whose plane has no direction is skipped.
const NO_PLANE: &str = "the plane it is drawn on has no direction";

/// Why a spline with nothing to follow is skipped.
const NO_SPLINE: &str = "it is a spline with neither control points and knots nor fit points";

/// The unit a drawing's header names, if it is one of [`Unit`]'s.
#[must_use]
pub fn unit_of(document: &Document) -> Option<Unit> {
    match document.units.unit {
        LengthUnit::Millimeter => Some(Unit::Millimetre),
        LengthUnit::Centimeter => Some(Unit::Centimetre),
        LengthUnit::Meter => Some(Unit::Metre),
        LengthUnit::Kilometer => Some(Unit::Kilometre),
        LengthUnit::Inch => Some(Unit::Inch),
        LengthUnit::Foot => Some(Unit::Foot),
        LengthUnit::UsSurveyFoot => Some(Unit::SurveyFoot),
        LengthUnit::Mile => Some(Unit::Mile),
        _ => None,
    }
}

/// The DXF or DWG drawing `bytes` as cadkit reads it.
///
/// # Errors
/// [`SurveyError::NotDrawing`] for a file that is neither, [`SurveyError::Drawing`] for one cadkit
/// cannot read, in its words.
pub fn open(bytes: &[u8]) -> Result<Document, SurveyError> {
    let options = ReadOptions::default();
    let read = if cadkit_dwg::sniff(bytes) {
        cadkit_dwg::read(bytes, &options)
    } else if cadkit_dxf::sniff(bytes) {
        cadkit_dxf::read(bytes, &options)
    } else {
        return Err(SurveyError::NotDrawing);
    };
    read.map_err(|why| SurveyError::Drawing {
        why: why.to_string(),
    })
}

/// The points of the drawing `document`, in `unit` if the person names one (else the unit its
/// header names), levels written as text in `levels`.
///
/// # Errors
/// [`SurveyError::NoDrawingUnit`] when neither the person nor the drawing names a unit of
/// [`Unit`]'s, and [`SurveyError::NoPoints`] when no layer gives a point.
pub fn read(document: &Document, unit: Option<Unit>, levels: Unit) -> Result<Survey, SurveyError> {
    let unit = unit
        .or_else(|| unit_of(document))
        .ok_or(SurveyError::NoDrawingUnit)?;
    let mut gathered = Gathered {
        unit,
        levels,
        tolerance: tolerance(unit),
        groups: BTreeMap::new(),
        seen: BTreeMap::new(),
    };
    let mut skipped = Vec::new();
    let entities = document
        .model_space()
        .map_or(&[][..], |model| model.entities.as_slice());
    for (k, entity) in entities.iter().enumerate() {
        let line = k.saturating_add(1);
        if let Err(why) = gathered.entity(entity, line) {
            skipped.push(Skipped {
                line,
                why: why.to_owned(),
            });
        }
    }
    Survey::numbered(gathered.groups, skipped, Numbering::Entities)
}

/// The points along `kind`, and whether it closes, if it is a line or a curve; why not, when it
/// is one that is skipped.
fn curve_of(
    kind: &EntityKind,
    tolerance: f64,
) -> Option<Result<(Vec<Point3>, bool), &'static str>> {
    let curve = match kind {
        EntityKind::Line { start, end } => Some((vec![*start, *end], false)),
        EntityKind::Polyline {
            vertices,
            closed,
            normal,
        } => curve::polyline(vertices, *closed, *normal, tolerance).map(|points| (points, *closed)),
        EntityKind::Arc {
            center,
            radius,
            start_angle,
            end_angle,
            normal,
        } => curve::arc(
            *center,
            *radius,
            (*start_angle, *end_angle),
            *normal,
            tolerance,
        )
        .map(|points| (points, false)),
        EntityKind::Circle {
            center,
            radius,
            normal,
        } => curve::circle(*center, *radius, *normal, tolerance).map(|points| (points, true)),
        EntityKind::Ellipse {
            center,
            major_axis,
            ratio,
            start_param,
            end_param,
            normal,
        } => curve::ellipse(
            *center,
            *major_axis,
            *ratio,
            (*start_param, *end_param),
            *normal,
            tolerance,
        ),
        EntityKind::Spline {
            degree,
            knots,
            control_points,
            weights,
            fit_points,
            ..
        } => {
            let points = curve::spline(
                *degree,
                knots,
                control_points,
                weights,
                fit_points,
                tolerance,
            );
            return Some(points.map(|points| (points, false)).ok_or(NO_SPLINE));
        }
        _ => return None,
    };
    Some(curve.ok_or(NO_PLANE))
}

/// [`TOLERANCE_MM`] in `unit`.
fn tolerance(unit: Unit) -> f64 {
    let millimetres = f64::from(TOLERANCE_MM);
    match unit {
        Unit::Millimetre => millimetres,
        Unit::Centimetre => millimetres / 10.0,
        Unit::Metre => millimetres / 1_000.0,
        Unit::Kilometre => millimetres / 1_000_000.0,
        Unit::Inch => millimetres / 25.4,
        Unit::Foot => millimetres / 304.8,
        Unit::SurveyFoot => millimetres * 3_937.0 / 1_200_000.0,
        Unit::Mile => millimetres / 1_609_344.0,
    }
}

/// The groups being gathered from a drawing, and the points each already has.
struct Gathered {
    unit: Unit,
    levels: Unit,
    tolerance: f64,
    groups: BTreeMap<String, Group>,
    seen: BTreeMap<String, BTreeSet<LandPoint>>,
}

impl Gathered {
    /// What `entity`, the `line`th, gives; why not, when it is skipped, having given nothing.
    fn entity(&mut self, entity: &Entity, line: usize) -> Result<(), &'static str> {
        let layer = entity.layer.as_deref().unwrap_or(DEFAULT_LAYER);
        if let Some(curve) = curve_of(&entity.kind, self.tolerance) {
            let (points, closed) = curve?;
            return self.through(layer, &points, closed, line);
        }
        match &entity.kind {
            EntityKind::Point { position } => {
                let at = self.land(position)?;
                self.point(layer, at, line);
            }
            EntityKind::Face {
                points,
                filled: false,
            } => self.each(layer, points, line)?,
            EntityKind::Mesh { vertices, .. } => self.each(layer, vertices, line)?,
            EntityKind::Insert { position, .. } => {
                let at = self.land(position)?;
                let written = entity
                    .attributes
                    .iter()
                    .filter_map(|attribute| {
                        let Value::Text(text) = &attribute.value else {
                            return None;
                        };
                        let elevation = length(text, self.levels)?;
                        let place = attribute.position.as_ref().unwrap_or(position);
                        let name = format!("{layer}{ATTRIBUTE}{}", attribute.tag);
                        Some(self.level(place, elevation).map(|at| (name, at)))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                self.point(&format!("{layer}{BLOCKS}"), at, line);
                for (name, at) in written {
                    self.point(&name, at, line);
                }
            }
            EntityKind::Text {
                position, value, ..
            } => self.written(layer, value, position, line)?,
            EntityKind::MText {
                position, plain, ..
            } => self.written(layer, plain, position, line)?,
            _ => {}
        }
        Ok(())
    }

    /// A point of the drawing on the land, if each of its coordinates is a length.
    fn land(&self, at: &Point3) -> Result<LandPoint, &'static str> {
        let read = |value: f64| of_double(value, self.unit).ok_or(NOT_A_LENGTH);
        Ok(LandPoint {
            east: read(at.x)?,
            north: read(at.y)?,
            elevation: read(at.z)?,
        })
    }

    /// A level `elevation` high written at `place`.
    fn level(&self, place: &Point3, elevation: Length) -> Result<LandPoint, &'static str> {
        Ok(LandPoint {
            elevation,
            ..self.land(place)?
        })
    }

    /// `at` into the group `name`, from entity `line`, unless the group has it already.
    fn point(&mut self, name: &str, at: LandPoint, line: usize) {
        let fresh = if let Some(seen) = self.seen.get_mut(name) {
            seen.insert(at)
        } else {
            self.seen.insert(name.to_owned(), BTreeSet::from([at]));
            true
        };
        if fresh {
            group_named(&mut self.groups, name)
                .points
                .push(Shot { at, line });
        }
    }

    /// Each of `points` into the group `layer`, none of them a line.
    fn each(&mut self, layer: &str, points: &[Point3], line: usize) -> Result<(), &'static str> {
        let land = points
            .iter()
            .map(|at| self.land(at))
            .collect::<Result<Vec<_>, _>>()?;
        for at in land {
            self.point(layer, at, line);
        }
        Ok(())
    }

    /// `points` into the group `layer`, and the line through them, a point that repeats the one
    /// before it left out, back to its first point when `closed`, its breakline when two or more
    /// are left.
    fn through(
        &mut self,
        layer: &str,
        points: &[Point3],
        closed: bool,
        line: usize,
    ) -> Result<(), &'static str> {
        let mut land = points
            .iter()
            .map(|at| self.land(at))
            .collect::<Result<Vec<_>, _>>()?;
        land.dedup();
        for at in &land {
            self.point(layer, *at, line);
        }
        if closed && land.len() >= 3 && land.first() != land.last() {
            land.extend(land.first().copied());
        }
        if land.len() >= 2 {
            group_named(&mut self.groups, layer).lines.push(land);
        }
        Ok(())
    }

    /// A level written as `text` at `place`, if its whole text is one number, into the group of
    /// `layer`'s levels.
    fn written(
        &mut self,
        layer: &str,
        text: &str,
        place: &Point3,
        line: usize,
    ) -> Result<(), &'static str> {
        if let Some(elevation) = length(text, self.levels) {
            let at = self.level(place, elevation)?;
            self.point(&format!("{layer}{LEVELS}"), at, line);
        }
        Ok(())
    }
}
