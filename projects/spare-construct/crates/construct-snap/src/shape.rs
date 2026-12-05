//! What a kind of snap asks of a shape ([`Shape`]), so that a new shape (an ellipse, a spline) is
//! one file under `shapes/` and no kind changes: its box, the line or circle it lies on
//! ([`Carrier`]), whether a point is on it, its ends, middle, centre and quadrants, its point
//! nearest a point, the feet of perpendiculars and the points of tangents from a point, the rays
//! past its ends, and where it crosses another shape. A shape on a line or a circle answers most of
//! these through its carrier (the trait's own methods); a shape on neither answers them itself.
//!
//! The formulas, each worked out in whole numbers of any size and kept as an [`Exact`] until the
//! snap rounds it once:
//!
//! - where two straight lines `a + tD` and `b + sE` cross: `t = ((b - a) x E) / (D x E)`, a
//!   rational point; none when `D x E = 0` (parallel, or along each other);
//! - where the line `a + tD` meets the circle about `c` of radius `r`: with `W = a - c`,
//!   `t = (-(W.D) +- sqrt(disc)) / (D.D)`, `disc = (W.D)^2 - (D.D)(W.W - r^2)`; none below zero,
//!   one point at zero (the line touches the circle);
//! - where two circles meet: with `E = c2 - c1`, `L = E.E` and `k = r1^2 - r2^2 + L`, the points
//!   `c1 + E k / 2L +- perp(E) sqrt(disc) / 2L`, `disc = 4 r1^2 L - k^2`, `perp(x, y) = (-y, x)`;
//!   none for circles with one centre;
//! - the foot of the perpendicular from `p` to the line `a + tD`: `t = ((p - a).D) / (D.D)`;
//! - the points of a circle on the line through its centre and `p`: `c +- r W / sqrt(q)`, with
//!   `W = p - c` and `q = W.W`; none when `p` is the centre;
//! - the points where a tangent from `p` touches a circle: `c + (r^2/q) W +- (r sqrt(q - r^2)/q)
//!   perp(W)`, which are at the radius (`r^4/q + r^2 (q - r^2)/q = r^2`) and square to the
//!   tangent (`(T - c).(T - p) = r^2 - (r^2/q) q = 0`). None when `p` is not outside the circle by
//!   more than [`TOLERANCE`]: a last point within the model's tolerance of a circle (a stored arc's
//!   end, a nearest point rounded to the grid) is on it, and a point on a circle has no tangent
//!   but the circle's own there.
//!
//! A point turned by a whole number of angle units (a quadrant in a turned frame, an item of a
//! turned linked model) is construct-dimensions' `trig::turned`, rounded once to the nearest step:
//! exact at every whole quarter turn, and otherwise within half a step and 2^-72 of a step.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "whole numbers of any size cannot overflow, and every divisor here is above zero"
)]
#![allow(
    clippy::many_single_char_names,
    reason = "the names are those of the formulas in the module's header"
)]

use crate::SnapError;
use crate::exact::{Exact, big};
use construct_dimensions::trig;
use construct_grids::{LIMIT, Point};
use construct_params::{Angle, Length};
use num_bigint::BigInt;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::fmt;

/// A point in whole grid steps.
pub(crate) type P = [i64; 2];

/// How near a point must be to a curve to be on it: the model's tolerance, 0.01 mm (main's ruling
/// of 22 Nov; construct-solver's `MODEL_TOLERANCE_STEPS`). An arc's stored ends are within it of
/// their circle; a last point within it of a circle has no tangents to it, and a foot of a
/// perpendicular within it of the last point is that point itself.
pub const TOLERANCE: Length = Length::from_steps(64);

/// Angle units in a quarter turn.
pub(crate) const QUARTER: i64 = trig::HALF_TURN / 2;

/// The straight line or the circle a shape lies on, in whole grid steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carrier {
    /// The whole straight line through a point, along a direction that is not zero.
    Line {
        /// A point of it.
        through: [i64; 2],
        /// The way it runs.
        direction: [i64; 2],
    },
    /// The whole circle about a centre.
    Circle {
        /// Its centre.
        centre: [i64; 2],
        /// Its radius, above zero.
        radius: i64,
        /// The turn of its own frame, in angle units anticlockwise from the view's x axis: a
        /// turned family's circle has its own across and up, and its quadrants lie along them.
        frame: i64,
    },
}

/// A ray past one of a shape's ends, along the line the shape runs on there: where it starts (the
/// end) and the way it runs on, away from the shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ray {
    /// The end it starts at.
    pub from: [i64; 2],
    /// The way it runs, away from the shape; not zero.
    pub direction: [i64; 2],
}

/// A shape shared between items: the scene keeps one of each.
pub type Shared = std::sync::Arc<dyn Shape>;

/// How a shape is read from the page's JSON: its name there and the function that reads it. Each
/// file under `shapes/` holds one, `SHAPE`.
pub(crate) struct Reader {
    /// The shape's name in the JSON: `{"<name>": ...}`.
    pub(crate) name: &'static str,
    /// Reads the value under that name.
    pub(crate) read: fn(serde_json::Value) -> Result<Shared, SnapError>,
}

/// What a kind of snap asks of a shape. Every point is in whole grid steps (1/6,400 mm), within
/// the kernel's limit (construct-grids' `LIMIT`), checked where the shape is made.
///
/// A shape that lies on a line or a circle gives its [`Carrier`] and [`Shape::holds`] (whether a
/// point of the carrier is on the shape), and the trait's own methods answer the rest. A shape on
/// neither (a point, an ellipse) answers [`Shape::nearest`], [`Shape::feet`],
/// [`Shape::tangents`] and [`Shape::crossings`] itself.
pub trait Shape: fmt::Debug + Send + Sync {
    /// The box every point of it lies in, its stored ends included: lowest x, lowest y, highest
    /// x, highest y; `None` for a shape without end (a whole line).
    fn bounds(&self) -> Option<[i64; 4]>;

    /// The line or circle it lies on; `None` for a point, or a shape on neither.
    fn carrier(&self) -> Option<Carrier>;

    /// Whether `point`, which lies on its carrier, lies on the shape itself.
    fn holds(&self, point: &Exact) -> bool;

    /// The same shape in a linked model placed by `turn` (anticlockwise about the model's origin)
    /// then moved by `by`, each point the nearest step to the true one (the module's header).
    ///
    /// # Errors
    ///
    /// [`SnapError::OutOfRange`] for a point placed past the kernel's limit; the shape's own
    /// refusal for a shape that, placed, is not one.
    fn placed(&self, turn: Angle, by: [i64; 2]) -> Result<Shared, SnapError>;

    /// The point it is, for a shape that is one point (an insertion point).
    fn point(&self) -> Option<[i64; 2]> {
        None
    }

    /// Its two ends, as stored; none for a shape without ends.
    fn ends(&self) -> Vec<[i64; 2]> {
        Vec::new()
    }

    /// The point half way along it.
    fn middle(&self) -> Option<Exact> {
        None
    }

    /// The rays past its ends, along its line: a straight shape's two; none for others.
    fn extensions(&self) -> Vec<Ray> {
        Vec::new()
    }

    /// Its centre: its circle's, for a shape on one.
    fn centre(&self) -> Option<[i64; 2]> {
        match self.carrier()? {
            Carrier::Circle { centre, .. } => Some(centre),
            Carrier::Line { .. } => None,
        }
    }

    /// Its quadrants: the points of its circle straight across and up from the centre in the
    /// circle's own frame ([`Carrier::Circle`]) and in each frame of `turns` (angle units), those
    /// on the shape, each once.
    fn quadrants(&self, turns: &[i64]) -> Vec<Exact> {
        let Some(Carrier::Circle {
            centre,
            radius,
            frame,
        }) = self.carrier()
        else {
            return Vec::new();
        };
        let mut points: Vec<P> = Vec::new();
        for turn in std::iter::once(frame).chain(turns.iter().copied()) {
            for quarter in 0..4_i64 {
                let Some(at) = quarter
                    .checked_mul(QUARTER)
                    .and_then(|q| q.checked_add(turn))
                else {
                    continue;
                };
                if let Some(point) = turned([radius, 0], at, centre)
                    && !points.contains(&point)
                {
                    points.push(point);
                }
            }
        }
        points
            .into_iter()
            .map(Exact::at)
            .filter(|point| self.holds(point))
            .collect()
    }

    /// Its point nearest `p`: the foot of the perpendicular on its line, or the point of its
    /// circle towards `p`, when that is on it; otherwise its nearer end (the first when the two are
    /// as near). `None` when `p` is the centre of its circle, which every point is as near to.
    fn nearest(&self, p: [i64; 2]) -> Option<Exact> {
        let on = match self.carrier()? {
            Carrier::Line { through, direction } => foot(p, through, &wide(direction))?,
            Carrier::Circle { centre, radius, .. } => {
                let [near, _] = radial(p, centre, radius)?;
                near
            }
        };
        if self.holds(&on) {
            return Some(on);
        }
        let mut best: Option<(BigInt, P)> = None;
        for end in self.ends() {
            let d = distance2(p, end);
            if best.as_ref().is_none_or(|(least, _)| d < *least) {
                best = Some((d, end));
            }
        }
        best.map(|(_, end)| Exact::at(end))
    }

    /// The points of it where a line from `from` meets it square: the foot of the perpendicular on
    /// its line, or both points of its circle on the line through the centre and `from`, those on
    /// the shape.
    fn feet(&self, from: [i64; 2]) -> Vec<Exact> {
        let found: Vec<Exact> = match self.carrier() {
            Some(Carrier::Line { through, direction }) => {
                foot(from, through, &wide(direction)).into_iter().collect()
            }
            Some(Carrier::Circle { centre, radius, .. }) => {
                radial(from, centre, radius).map_or_else(Vec::new, Vec::from)
            }
            None => Vec::new(),
        };
        found.into_iter().filter(|f| self.holds(f)).collect()
    }

    /// The points of it where a line from `from` touches it: on a circle, those on the shape of
    /// the two points of tangents (none for `from` not outside it by more than [`TOLERANCE`]).
    fn tangents(&self, from: [i64; 2]) -> Vec<Exact> {
        match self.carrier() {
            Some(Carrier::Circle { centre, radius, .. }) => tangents(from, centre, radius)
                .into_iter()
                .filter(|t| self.holds(t))
                .collect(),
            Some(Carrier::Line { .. }) | None => Vec::new(),
        }
    }

    /// Every point where it and `other` cross or touch, each on both: where their carriers meet.
    /// `None` when it cannot tell (either has no carrier), and the other shape is asked instead.
    fn crossings(&self, other: &dyn Shape) -> Option<Vec<Exact>> {
        let (a, b) = (self.carrier()?, other.carrier()?);
        Some(
            meet(&a, &b)
                .into_iter()
                .filter(|point| self.holds(point) && other.holds(point))
                .collect(),
        )
    }
}

/// Where two shapes cross: the first's answer, or the second's when the first cannot tell.
pub(crate) fn crossings(a: &dyn Shape, b: &dyn Shape) -> Vec<Exact> {
    a.crossings(b)
        .or_else(|| b.crossings(a))
        .unwrap_or_default()
}

/// A point's two coordinates in steps, when both are within the kernel's limit.
pub(crate) fn steps(point: Point) -> Result<P, SnapError> {
    if point.in_range() {
        Ok([point.x.steps(), point.y.steps()])
    } else {
        Err(SnapError::OutOfRange)
    }
}

/// Whether a point of whole steps is within the kernel's limit along both axes.
pub(crate) fn in_limit(point: P) -> bool {
    let limit = LIMIT.steps().unsigned_abs();
    point.iter().all(|part| part.unsigned_abs() <= limit)
}

/// `v` turned anticlockwise by `units` angle units and added to `at`, the nearest step to the true
/// point (exact at whole quarter turns; `trig::turned`); `None` past 64 bits.
pub(crate) fn turned(v: P, units: i64, at: P) -> Option<P> {
    let ([x, y], _) = trig::turned(at, v, units)?;
    let point = Exact::over(
        x.numer() * y.denom(),
        y.numer() * x.denom(),
        x.denom() * y.denom(),
    )?;
    point.round()
}

/// A point of a linked model placed in the host: turned by `turn` about the origin, then moved by
/// `by`, the nearest step (the module's header).
///
/// # Errors
///
/// [`SnapError::OutOfRange`] for a point placed past the kernel's limit.
pub fn placed_point(point: [i64; 2], turn: Angle, by: [i64; 2]) -> Result<[i64; 2], SnapError> {
    turned(point, turn.units(), by)
        .filter(|&p| in_limit(p))
        .ok_or(SnapError::OutOfRange)
}

/// The size the larger part of a direction is brought to before it is turned: 2^39 steps, so the
/// turned direction is within 2^-38 of a radian of the true one and each part under 2^40, within
/// [`MOST_DIRECTION`].
const DIRECTION_SIZE_BITS: u32 = 39;

/// A direction of a linked model placed in the host: turned by `turn`. Only its way counts, so it
/// is first brought to a size of about 2^39 steps (doubled, or halved), then turned and rounded:
/// within 2^-38 of a radian of the true direction, exact at whole quarter turns of a direction
/// already that size or smaller.
///
/// # Errors
///
/// [`SnapError::ZeroLength`] for a zero direction.
pub fn placed_direction(direction: [i64; 2], turn: Angle) -> Result<[i64; 2], SnapError> {
    let largest = direction
        .iter()
        .map(|part| part.unsigned_abs())
        .max()
        .unwrap_or(0);
    if largest == 0 {
        return Err(SnapError::ZeroLength);
    }
    // `largest` is below 2^64, so its leading zeros are at most 63 and the bit length at least 1.
    let bits = u64::BITS.saturating_sub(largest.leading_zeros());
    let target = DIRECTION_SIZE_BITS.saturating_add(1);
    let sized = if bits <= target {
        let up = 1_i64
            .checked_shl(target.saturating_sub(bits))
            .ok_or(SnapError::OutOfRange)?;
        // Each part is under 2^bits, so times 2^(target - bits) it is under 2^40.
        let [x, y] = direction;
        [
            x.checked_mul(up).ok_or(SnapError::OutOfRange)?,
            y.checked_mul(up).ok_or(SnapError::OutOfRange)?,
        ]
    } else {
        let down = bits.saturating_sub(target);
        direction.map(|part| part.checked_shr(down).unwrap_or(0))
    };
    turned(sized, turn.units(), [0, 0])
        .filter(|&d| d != [0, 0])
        .ok_or(SnapError::OutOfRange)
}

/// The largest size of a part of a straight line's direction: twice the kernel's limit, the
/// furthest one point within the limit can be from another along either axis.
pub const MOST_DIRECTION: i64 = 2_199_023_255_550;

/// The way an arc runs from its start to its end, seen from its centre.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Sweep {
    /// Anticlockwise, as angles rise.
    #[default]
    Anticlockwise,
    /// Clockwise.
    Clockwise,
}

/// A circle's centre and radius in steps: the radius above zero, and the centre plus or minus the
/// radius within the kernel's limit along both axes.
pub(crate) fn circle_in_limit(centre: P, r: i64) -> Result<(), SnapError> {
    if r <= 0 {
        return Err(SnapError::NoRadius);
    }
    let limit = LIMIT.steps().unsigned_abs();
    for c in centre {
        let low = c.checked_sub(r).ok_or(SnapError::OutOfRange)?;
        let high = c.checked_add(r).ok_or(SnapError::OutOfRange)?;
        if low.unsigned_abs() > limit || high.unsigned_abs() > limit {
            return Err(SnapError::OutOfRange);
        }
    }
    Ok(())
}

/// A point of whole steps.
pub(crate) fn point(at: P) -> Point {
    let [x, y] = at;
    Point::new(Length::from_steps(x), Length::from_steps(y))
}

/// A shape's value in the page's JSON, read strictly into `T`.
pub(crate) fn read_json<T: DeserializeOwned>(value: serde_json::Value) -> Result<T, SnapError> {
    serde_json::from_value(value).map_err(|e| SnapError::BadQuestion(e.to_string()))
}

pub(crate) fn wide(point: P) -> [BigInt; 2] {
    point.map(big)
}

pub(crate) fn minus(a: P, b: P) -> [BigInt; 2] {
    let [ax, ay] = wide(a);
    let [bx, by] = wide(b);
    [ax - bx, ay - by]
}

pub(crate) fn dot(u: &[BigInt; 2], w: &[BigInt; 2]) -> BigInt {
    let [ux, uy] = u;
    let [wx, wy] = w;
    ux * wx + uy * wy
}

pub(crate) fn cross(u: &[BigInt; 2], w: &[BigInt; 2]) -> BigInt {
    let [ux, uy] = u;
    let [wx, wy] = w;
    ux * wy - uy * wx
}

/// The square of the distance between two points, exactly.
pub(crate) fn distance2(a: P, b: P) -> BigInt {
    let d = minus(a, b);
    dot(&d, &d)
}

/// Whether the whole line through `through` along `direction` passes within `reach` of `p` and one
/// step more: `((p - a) x D)^2 <= (reach + 1)^2 (D.D)`. A point of a line rounds to a step at most
/// half a step away each way, under one step, so a line whose rounded point is within reach
/// passes within this; whether that point is within reach is decided on the point itself.
pub(crate) fn line_near(through: P, direction: P, p: P, reach: i64) -> bool {
    let d = wide(direction);
    let c = cross(&minus(p, through), &d);
    let r = big(reach) + 1;
    &c * &c <= &r * &r * dot(&d, &d)
}

/// Where the lines `a + tD` and `b + sE` cross; `None` when they are parallel.
fn line_line(a: P, d: &[BigInt; 2], b: P, e: &[BigInt; 2]) -> Option<Exact> {
    let den = cross(d, e);
    if den == BigInt::ZERO {
        return None;
    }
    let n = cross(&minus(b, a), e);
    let [ax, ay] = wide(a);
    let [dx, dy] = d;
    Exact::over(&ax * &den + dx * &n, &ay * &den + dy * &n, den)
}

/// Where the line `a + tD` meets the circle about `c` of radius `r`.
fn line_circle(a: P, d: &[BigInt; 2], c: P, r: i64) -> Vec<Exact> {
    let w = minus(a, c);
    let dd = dot(d, d);
    let wd = dot(&w, d);
    let rr = big(r) * big(r);
    let disc = &wd * &wd - &dd * (dot(&w, &w) - rr);
    let [ax, ay] = wide(a);
    let [dx, dy] = d;
    let xa = &ax * &dd - dx * &wd;
    let ya = &ay * &dd - dy * &wd;
    match disc.cmp(&BigInt::ZERO) {
        Ordering::Less => Vec::new(),
        Ordering::Equal => Exact::over(xa, ya, dd).into_iter().collect(),
        Ordering::Greater => [
            Exact::with_root(
                [xa.clone(), dx.clone()],
                [ya.clone(), dy.clone()],
                disc.clone(),
                dd.clone(),
            ),
            Exact::with_root([xa, -dx], [ya, -dy], disc, dd),
        ]
        .into_iter()
        .flatten()
        .collect(),
    }
}

/// Where the circles about `c1` of radius `r1` and about `c2` of radius `r2` meet.
fn circle_circle(c1: P, r1: i64, c2: P, r2: i64) -> Vec<Exact> {
    let e = minus(c2, c1);
    let l = dot(&e, &e);
    if l == BigInt::ZERO {
        return Vec::new();
    }
    let r1r1 = big(r1) * big(r1);
    let k = &r1r1 - big(r2) * big(r2) + &l;
    let disc = big(4) * &r1r1 * &l - &k * &k;
    let [cx, cy] = wide(c1);
    let [ex, ey] = &e;
    let two_l = &l * big(2);
    let xa = &cx * &two_l + ex * &k;
    let ya = &cy * &two_l + ey * &k;
    match disc.cmp(&BigInt::ZERO) {
        Ordering::Less => Vec::new(),
        Ordering::Equal => Exact::over(xa, ya, two_l).into_iter().collect(),
        Ordering::Greater => [
            Exact::with_root(
                [xa.clone(), -ey],
                [ya.clone(), ex.clone()],
                disc.clone(),
                two_l.clone(),
            ),
            Exact::with_root([xa, ey.clone()], [ya, -ex], disc, two_l),
        ]
        .into_iter()
        .flatten()
        .collect(),
    }
}

/// Every point where two carriers meet: lines that lie along each other, and circles with one
/// centre, meet nowhere in particular and give none.
pub(crate) fn meet(a: &Carrier, b: &Carrier) -> Vec<Exact> {
    match (*a, *b) {
        (
            Carrier::Line {
                through: p,
                direction: d,
            },
            Carrier::Line {
                through: q,
                direction: e,
            },
        ) => line_line(p, &wide(d), q, &wide(e)).into_iter().collect(),
        (Carrier::Line { through, direction }, Carrier::Circle { centre, radius, .. })
        | (Carrier::Circle { centre, radius, .. }, Carrier::Line { through, direction }) => {
            line_circle(through, &wide(direction), centre, radius)
        }
        (
            Carrier::Circle {
                centre: c1,
                radius: r1,
                ..
            },
            Carrier::Circle {
                centre: c2,
                radius: r2,
                ..
            },
        ) => circle_circle(c1, r1, c2, r2),
    }
}

/// The foot of the perpendicular from `p` to the line `a + tD`; `None` for a zero `D`.
pub(crate) fn foot(p: P, a: P, d: &[BigInt; 2]) -> Option<Exact> {
    foot_at(p, a, d).map(|(foot, _)| foot)
}

/// The foot of the perpendicular from `p` to the line `a + tD`, and whether it lies past `a` in
/// the direction `D` (`t > 0`); `None` for a zero `D`.
pub(crate) fn foot_at(p: P, a: P, d: &[BigInt; 2]) -> Option<(Exact, bool)> {
    let dd = dot(d, d);
    let n = dot(&minus(p, a), d);
    let [ax, ay] = wide(a);
    let [dx, dy] = d;
    let foot = Exact::over(&ax * &dd + dx * &n, &ay * &dd + dy * &n, dd)?;
    Some((foot, n > BigInt::ZERO))
}

/// The two points of the circle about `c` of radius `r` on the line through `c` and `p`: the
/// nearer to `p`, then the further. `None` when `p` is the centre.
pub(crate) fn radial(p: P, c: P, r: i64) -> Option<[Exact; 2]> {
    let w = minus(p, c);
    let q = dot(&w, &w);
    if q == BigInt::ZERO {
        return None;
    }
    let [cx, cy] = wide(c);
    let [wx, wy] = &w;
    let rb = big(r);
    let xa = &cx * &q;
    let ya = &cy * &q;
    let near = Exact::with_root(
        [xa.clone(), &rb * wx],
        [ya.clone(), &rb * wy],
        q.clone(),
        q.clone(),
    )?;
    let far = Exact::with_root([xa, -(&rb * wx)], [ya, -(&rb * wy)], q.clone(), q)?;
    Some([near, far])
}

/// The points where tangents from `p` touch the circle about `c` of radius `r`: none when `p` is
/// not outside it by more than [`TOLERANCE`], `q <= (r + t)^2`.
pub(crate) fn tangents(p: P, c: P, r: i64) -> Vec<Exact> {
    let w = minus(p, c);
    let q = dot(&w, &w);
    let rr = big(r) * big(r);
    let reach = big(r) + big(TOLERANCE.steps());
    if q <= &reach * &reach {
        return Vec::new();
    }
    let t = &q - &rr;
    let [cx, cy] = wide(c);
    let [wx, wy] = &w;
    let rb = big(r);
    let xa = &cx * &q + &rr * wx;
    let ya = &cy * &q + &rr * wy;
    [
        Exact::with_root(
            [xa.clone(), -(&rb * wy)],
            [ya.clone(), &rb * wx],
            t.clone(),
            q.clone(),
        ),
        Exact::with_root([xa, &rb * wy], [ya, -(&rb * wx)], t, q),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Whether `end` is within [`TOLERANCE`] of the circle about `centre` of radius `r` and not at
/// its centre: `(r - t)^2 <= |end - centre|^2 <= (r + t)^2`, exactly.
pub(crate) fn near_circle(centre: P, r: i64, end: P) -> bool {
    let q = distance2(end, centre);
    let t = big(TOLERANCE.steps());
    let low = (big(r) - &t).max(BigInt::ZERO);
    let high = big(r) + &t;
    q != BigInt::ZERO && &low * &low <= q && q <= &high * &high
}
