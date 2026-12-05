//! What a snap looks at: the items of a view, each one shape, and tracking lines; each checked once,
//! where it is made, so that every snap can trust it.

use crate::SnapError;
use crate::exact::big;
use crate::geom::{Curve, P};
use construct_grids::{LIMIT, Point};
use construct_params::Length;
use num_bigint::{BigInt, Sign};
use serde::{Deserialize, Serialize};

/// How far an arc's start or end may be from its circle: the model's tolerance, 0.01 mm (main's
/// ruling of 22 Nov; construct-solver's `MODEL_TOLERANCE_STEPS`).
pub const END_TOLERANCE: Length = Length::from_steps(64);

/// The largest size of a part of a tracking line's direction: twice [`LIMIT`], the furthest one
/// point within the limit can be from another along either axis.
pub const MOST_DIRECTION: i64 = 2_199_023_255_550;

/// What an item is part of. Each snap says which it looks at: [`Of::Element`] is what the nearest
/// snap finds points on, and each of the other three has a snap of its own, so each can be turned
/// off alone. The ends, middles, centres and crossings of every item are found whatever it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Of {
    /// Part of a model element: a wall's line or face, a floor's edge, a column's centre.
    Element,
    /// A grid line.
    Grid,
    /// A level, as a section or an elevation shows it.
    Level,
    /// A reference plane, as a view shows it.
    ReferencePlane,
}

/// An item's shape, in a view's plane, in grid steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// A point: a column's or a family's insertion point.
    Point(Point),
    /// A straight segment between two different points.
    Segment {
        /// Where it starts.
        from: Point,
        /// Where it ends.
        to: Point,
    },
    /// An arc of a circle, anticlockwise from the direction of `start` to that of `end`, seen from
    /// its centre: never empty and never a whole turn. Its two ends are as the model stores them,
    /// each within [`END_TOLERANCE`] of the circle.
    Arc {
        /// The circle's centre.
        centre: Point,
        /// The circle's radius, above zero.
        radius: Length,
        /// Where it starts.
        start: Point,
        /// Where it ends.
        end: Point,
    },
    /// A whole circle.
    Circle {
        /// Its centre.
        centre: Point,
        /// Its radius, above zero.
        radius: Length,
    },
}

/// One thing a snap can find points on: an item of a view, checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    of: Of,
    shape: Shape,
    curve: Curve,
}

/// A point's two coordinates in steps, when both are within [`LIMIT`].
pub(crate) fn steps(point: Point) -> Result<P, SnapError> {
    if point.in_range() {
        Ok([point.x.steps(), point.y.steps()])
    } else {
        Err(SnapError::OutOfRange)
    }
}

/// A circle's centre and radius in steps: the radius above zero, and the centre plus or minus the
/// radius within [`LIMIT`] along both axes.
fn circle(centre: Point, radius: Length) -> Result<(P, i64), SnapError> {
    let at = steps(centre)?;
    let r = radius.steps();
    if r <= 0 {
        return Err(SnapError::NoRadius);
    }
    let limit = LIMIT.steps();
    for c in at {
        let low = c.checked_sub(r).ok_or(SnapError::OutOfRange)?;
        let high = c.checked_add(r).ok_or(SnapError::OutOfRange)?;
        // `low` is at most the centre and `high` at least it, both within the limit, so each is
        // within it exactly when its size is.
        if low.unsigned_abs() > limit.unsigned_abs() || high.unsigned_abs() > limit.unsigned_abs() {
            return Err(SnapError::OutOfRange);
        }
    }
    Ok((at, r))
}

/// Whether `end` is within [`END_TOLERANCE`] of the circle about `centre` of radius `r` and not at
/// its centre: `(r - t)^2 <= |end - centre|^2 <= (r + t)^2`, exactly.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "whole numbers of any size cannot overflow"
)]
fn near_circle(centre: P, r: i64, end: P) -> bool {
    let [cx, cy] = centre;
    let [ex, ey] = end;
    let (dx, dy) = (big(ex) - big(cx), big(ey) - big(cy));
    let q = &dx * &dx + &dy * &dy;
    let t = big(END_TOLERANCE.steps());
    let low = (big(r) - &t).max(BigInt::ZERO);
    let high = big(r) + &t;
    q != BigInt::ZERO && &low * &low <= q && q <= &high * &high
}

/// Whether `start` and `end` lie in one direction from `centre`: a zero cross product and a dot
/// product above zero.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "whole numbers of any size cannot overflow"
)]
fn one_direction(centre: P, start: P, end: P) -> bool {
    let [cx, cy] = centre.map(big);
    let [sx, sy] = start.map(big);
    let [ex, ey] = end.map(big);
    let (ux, uy) = (sx - &cx, sy - &cy);
    let (wx, wy) = (ex - &cx, ey - &cy);
    let cross = &ux * &wy - &uy * &wx;
    let dot = ux * wx + uy * wy;
    cross == BigInt::ZERO && dot.sign() == Sign::Plus
}

impl Item {
    /// An item of a view.
    ///
    /// # Errors
    ///
    /// [`SnapError::OutOfRange`] for a coordinate, or a circle's centre plus or minus its radius,
    /// past [`LIMIT`]; [`SnapError::ZeroLength`] for a segment whose two points are one;
    /// [`SnapError::NoRadius`] for a radius not above zero; [`SnapError::OffCircle`] for an arc's
    /// end further than [`END_TOLERANCE`] from its circle, or at its centre;
    /// [`SnapError::EmptyArc`] for an arc whose two ends lie in one direction from its centre.
    pub fn new(of: Of, shape: Shape) -> Result<Self, SnapError> {
        let curve = match shape {
            Shape::Point(point) => Curve::Point(steps(point)?),
            Shape::Segment { from, to } => {
                let (a, b) = (steps(from)?, steps(to)?);
                if a == b {
                    return Err(SnapError::ZeroLength);
                }
                Curve::Segment(a, b)
            }
            Shape::Circle { centre, radius } => {
                let (centre, radius) = circle(centre, radius)?;
                Curve::Circle { centre, radius }
            }
            Shape::Arc {
                centre,
                radius,
                start,
                end,
            } => {
                let (centre, radius) = circle(centre, radius)?;
                let (start, end) = (steps(start)?, steps(end)?);
                if !near_circle(centre, radius, start) || !near_circle(centre, radius, end) {
                    return Err(SnapError::OffCircle);
                }
                if one_direction(centre, start, end) {
                    return Err(SnapError::EmptyArc);
                }
                Curve::Arc {
                    centre,
                    radius,
                    start,
                    end,
                }
            }
        };
        Ok(Self { of, shape, curve })
    }

    /// What it is part of.
    #[must_use]
    pub fn of(&self) -> Of {
        self.of
    }

    /// Its shape.
    #[must_use]
    pub fn shape(&self) -> Shape {
        self.shape
    }

    /// Its curve, in steps.
    pub(crate) fn curve(&self) -> &Curve {
        &self.curve
    }
}

/// A tracking line: the whole straight line through a point, along a direction. The page draws one
/// through each point a person has paused on (across and up the view) and along each line they
/// have paused on, and the tracking snap finds points on them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Track {
    through: Point,
    direction: [i64; 2],
    curve: Curve,
}

impl Track {
    /// The tracking line through `through` running along `direction`, a vector of whole steps (only
    /// its direction counts).
    ///
    /// # Errors
    ///
    /// [`SnapError::OutOfRange`] for `through` past [`LIMIT`] or a part of `direction` past
    /// [`MOST_DIRECTION`] in size; [`SnapError::ZeroLength`] for a zero `direction`.
    pub fn new(through: Point, direction: [i64; 2]) -> Result<Self, SnapError> {
        let at = steps(through)?;
        if direction == [0, 0] {
            return Err(SnapError::ZeroLength);
        }
        if direction
            .iter()
            .any(|part| part.unsigned_abs() > MOST_DIRECTION.unsigned_abs())
        {
            return Err(SnapError::OutOfRange);
        }
        Ok(Self {
            through,
            direction,
            curve: Curve::Line {
                through: at,
                direction,
            },
        })
    }

    /// The tracking line across the view through `through`.
    ///
    /// # Errors
    ///
    /// As [`Track::new`].
    pub fn across(through: Point) -> Result<Self, SnapError> {
        Self::new(through, [1, 0])
    }

    /// The tracking line up the view through `through`.
    ///
    /// # Errors
    ///
    /// As [`Track::new`].
    pub fn up(through: Point) -> Result<Self, SnapError> {
        Self::new(through, [0, 1])
    }

    /// The point it runs through.
    #[must_use]
    pub fn through(&self) -> Point {
        self.through
    }

    /// The way it runs.
    #[must_use]
    pub fn direction(&self) -> [i64; 2] {
        self.direction
    }

    /// Its curve, in steps.
    pub(crate) fn curve(&self) -> &Curve {
        &self.curve
    }
}
