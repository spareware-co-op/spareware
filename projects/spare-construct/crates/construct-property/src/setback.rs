//! The setback outline of a closed property line: the ground at least each side's setback from
//! that side, where a building may stand, and its area. It is drawn from the setback distances
//! the line keeps, worked out each time, and never stored.
//!
//! **How.** The lot (the line as drawn, its arcs by chords within a millimetre,
//! [`PropertyLine::drawn`]) less the band within each side's setback of that side: the geo crate's
//! `Buffer` gives each side's band (round at its ends, so a reflex corner of the lot keeps a
//! quarter circle of ground clear, drawn by chords within a millimetre of it), its `BooleanOps`
//! take their union from the lot. This is a
//! drawing, not a decision the model keeps: geo works in doubles, here in millimetres, and its
//! answer is rounded once to the grid, so it is within a few thousandths of a millimetre of the
//! true outline and its area within a square millimetre or so, which is all a plan or a
//! schedule shows. The lot's own area stays exact ([`PropertyLine::area`]).
//!
//! **What it answers** ([`Buildable`]): no setbacks (none kept, or every one zero); nothing left
//! to build on, in words ([`Buildable::words`]); or the outline, one or more pieces each an outer
//! ring and its holes, anticlockwise outer rings and clockwise holes, each corner a grid point,
//! and the area they hold.

use crate::{Point, PropertyLine, Side, arc_points};
use construct_params::Area;
use geo::algorithm::buffer::{BufferStyle, LineCap, LineJoin};
use geo::{Area as _, BooleanOps, Buffer, Coord, LineString, MultiPolygon, Polygon};
use num_traits::ToPrimitive;

/// Grid steps in a millimetre.
const STEPS_PER_MM: f64 = 6_400.0;

/// The ground a building may stand on inside a property line's setbacks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Buildable {
    /// The line keeps no setbacks, or every one is zero.
    NoSetbacks,
    /// The setbacks leave no ground.
    Nothing,
    /// The ground left: each piece an outer ring then its holes, each ring its corners (not
    /// repeating the first), and the area of them all.
    Outline {
        /// Each piece: its outer ring first, then its holes.
        pieces: Vec<Vec<Vec<Point>>>,
        /// Their area, to the nearest half square step.
        area: Area,
    },
}

impl Buildable {
    /// What a person reads of it, when there is nothing to draw.
    #[must_use]
    pub const fn words(&self) -> Option<&'static str> {
        match self {
            Self::Nothing => Some(
                "the setbacks leave no ground to build on: each side's setback reaches past the \
                 others",
            ),
            Self::NoSetbacks | Self::Outline { .. } => None,
        }
    }
}

/// A grid point in millimetres.
fn mm(p: Point) -> Coord<f64> {
    // A corner is within the grid's reach (2^40 steps), so it is held exactly by a double.
    Coord {
        x: p.x.to_f64().unwrap_or(0.0) / STEPS_PER_MM,
        y: p.y.to_f64().unwrap_or(0.0) / STEPS_PER_MM,
    }
}

/// A point in millimetres as the nearest grid point, if it is a finite number within reach.
fn step(c: Coord<f64>) -> Option<Point> {
    Some(Point {
        x: (c.x * STEPS_PER_MM).round().to_i64()?,
        y: (c.y * STEPS_PER_MM).round().to_i64()?,
    })
}

/// How far a band's round end or corner, drawn by chords, may stray from its circle: a
/// millimetre, as the lot's own arcs are drawn.
const CHORD_MM: f64 = 1.0;

/// The angle each chord of a round end of a band `width` millimetres wide may turn through, so it
/// strays from its circle by at most [`CHORD_MM`]: `2 acos(1 - CHORD_MM / width)`, and at least a
/// hundredth of a radian, so a band of hundreds of metres is drawn by some hundreds of chords.
/// The buffer draws a round no coarser than its own finest step, so a band a few metres wide is
/// drawn finer than asked: asking finer still changes nothing.
fn chord_angle(width: f64) -> f64 {
    let ratio = (1.0 - CHORD_MM / width).clamp(-1.0, 1.0);
    (2.0 * ratio.acos()).max(0.01)
}

/// A side's points as drawn, from `from` to its end.
fn side_points(from: Point, side: Side) -> Vec<Coord<f64>> {
    let mut points = vec![mm(from)];
    if let Some(arc) = side.arc {
        points.extend(arc_points(from, side.to, arc).into_iter().map(mm));
    }
    points.push(mm(side.to));
    points
}

/// A ring's corners as grid points, not repeating the first (a polygon's ring is closed: its last
/// point is its first).
fn ring(line: &LineString<f64>) -> Option<Vec<Point>> {
    let mut out: Vec<Point> = line.coords().map(|c| step(*c)).collect::<Option<_>>()?;
    if out.first() == out.last() {
        out.pop();
    }
    Some(out)
}

impl PropertyLine {
    /// The ground a building may stand on inside its setbacks, worked out each time.
    #[must_use]
    pub fn buildable(&self) -> Buildable {
        let setbacks = self.setbacks();
        if setbacks.iter().all(|s| s.steps() == 0) || !self.closed() {
            return Buildable::NoSetbacks;
        }
        let lot = Polygon::new(
            LineString::new(self.drawn().into_iter().map(mm).collect()),
            Vec::new(),
        );
        let mut bands = MultiPolygon::<f64>::new(Vec::new());
        let mut from = self.start();
        for (side, setback) in self.sides().iter().zip(setbacks) {
            // A side set back by zero has no band (setbacks are never below zero).
            if setback.steps() != 0 {
                let along = LineString::new(side_points(from, *side));
                let width = setback.steps().to_f64().unwrap_or(0.0) / STEPS_PER_MM;
                let angle = chord_angle(width);
                let style = BufferStyle::new(width)
                    .line_cap(LineCap::Round(angle))
                    .line_join(LineJoin::Round(angle));
                bands = bands.union(&along.buffer_with_style(style));
            }
            from = side.to;
        }
        let left = lot.difference(&bands);
        let area = left.unsigned_area() * STEPS_PER_MM * STEPS_PER_MM * 2.0;
        let pieces: Option<Vec<Vec<Vec<Point>>>> = left
            .iter()
            .map(|piece| {
                std::iter::once(piece.exterior())
                    .chain(piece.interiors())
                    .map(ring)
                    .collect()
            })
            .collect();
        match (pieces, area.round().to_i128()) {
            (Some(pieces), Some(halves)) if !pieces.is_empty() => Buildable::Outline {
                pieces,
                area: Area::from_half_square_steps(halves),
            },
            _ => Buildable::Nothing,
        }
    }
}
