//! The curves a snap looks at, in whole grid steps, and the points found on them, each exact.
//!
//! A [`Curve`] is a point, a segment, a whole straight line (a tracking line), an arc or a circle.
//! What is found on curves is worked out in whole numbers of any size and kept as an [`Exact`]
//! until the snap rounds it once ([`Exact::round`]):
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
//!   tangent (`(T - c).(T - p) = r^2 - (r^2/q) q = 0`); none when `p` is not outside the circle.
//!
//! Whether a point found on a curve's line or circle lies on the curve itself ([`Curve::holds`]) is
//! decided exactly too: on a segment, `0 <= (q - a).D <= D.D`; on an arc, the order of directions
//! anticlockwise from the arc's start, found from the signs of cross and dot products. An arc's
//! start and end are only near its circle (within the model's tolerance, checked where an item is
//! made), so an arc is the part of its circle between the directions of its two ends.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "whole numbers of any size cannot overflow, and every divisor here is above zero"
)]
#![allow(
    clippy::many_single_char_names,
    reason = "the names are those of the formulas in the module's header"
)]

use crate::exact::{Exact, big};
use num_bigint::BigInt;
use std::cmp::Ordering;

/// A point in whole grid steps.
pub(crate) type P = [i64; 2];

/// A curve a snap looks at, in whole grid steps. The item that holds it has checked it
/// ([`crate::Item::new`], [`crate::Track::new`]): every coordinate, and a circle's centre plus or
/// minus its radius, within the kernel's limit; a segment's two points different; a radius above
/// zero; an arc's ends away from its centre and in different directions from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Curve {
    /// A point.
    Point(P),
    /// The segment between two points.
    Segment(P, P),
    /// The whole straight line through a point, along a direction that is not zero.
    Line {
        /// A point of it.
        through: P,
        /// The way it runs.
        direction: P,
    },
    /// The arc of the circle about `centre`, anticlockwise from the direction of `start` to that of
    /// `end`.
    Arc {
        /// The circle's centre.
        centre: P,
        /// The circle's radius.
        radius: i64,
        /// Where it starts.
        start: P,
        /// Where it ends.
        end: P,
    },
    /// A whole circle.
    Circle {
        /// Its centre.
        centre: P,
        /// Its radius.
        radius: i64,
    },
}

fn wide(point: P) -> [BigInt; 2] {
    point.map(big)
}

fn minus(a: P, b: P) -> [BigInt; 2] {
    let [ax, ay] = wide(a);
    let [bx, by] = wide(b);
    [ax - bx, ay - by]
}

fn dot(u: &[BigInt; 2], w: &[BigInt; 2]) -> BigInt {
    let [ux, uy] = u;
    let [wx, wy] = w;
    ux * wx + uy * wy
}

fn cross(u: &[BigInt; 2], w: &[BigInt; 2]) -> BigInt {
    let [ux, uy] = u;
    let [wx, wy] = w;
    ux * wy - uy * wx
}

impl Curve {
    /// Its straight line, if it is one: a point of it and the way it runs.
    fn straight(&self) -> Option<(P, [BigInt; 2])> {
        match *self {
            Self::Segment(a, b) => Some((a, minus(b, a))),
            Self::Line { through, direction } => Some((through, wide(direction))),
            _ => None,
        }
    }

    /// Its circle, if it lies on one: the centre and the radius.
    fn round(&self) -> Option<(P, i64)> {
        match *self {
            Self::Arc { centre, radius, .. } | Self::Circle { centre, radius } => {
                Some((centre, radius))
            }
            _ => None,
        }
    }

    /// The box it lies in, lowest corner then highest; `None` for a whole line. An arc's is its
    /// circle's.
    pub(crate) fn bounds(&self) -> Option<[i64; 4]> {
        match *self {
            Self::Point([x, y]) => Some([x, y, x, y]),
            Self::Segment([ax, ay], [bx, by]) => {
                Some([ax.min(bx), ay.min(by), ax.max(bx), ay.max(by)])
            }
            Self::Line { .. } => None,
            // Checked where the item is made to lie within the kernel's limit, so nothing saturates.
            Self::Arc {
                centre: [x, y],
                radius,
                ..
            }
            | Self::Circle {
                centre: [x, y],
                radius,
            } => Some([
                x.saturating_sub(radius),
                y.saturating_sub(radius),
                x.saturating_add(radius),
                y.saturating_add(radius),
            ]),
        }
    }

    /// Whether `point`, which lies on this curve's line or circle, lies on the curve itself. A
    /// point curve holds nothing.
    pub(crate) fn holds(&self, point: &Exact) -> bool {
        match *self {
            Self::Point(_) => false,
            Self::Line { .. } | Self::Circle { .. } => true,
            Self::Segment(a, b) => {
                // 0 <= (q - a).D <= D.D, with D = b - a.
                let d = minus(b, a);
                let [dx, dy] = &d;
                let at_a = -dot(&d, &wide(a));
                let after_a = point.sign_of(dx, dy, &at_a) != Ordering::Less;
                let before_b = point.sign_of(dx, dy, &(at_a - dot(&d, &d))) != Ordering::Greater;
                after_a && before_b
            }
            Self::Arc {
                centre, start, end, ..
            } => on_arc(centre, start, end, point),
        }
    }
}

/// Which half turn anticlockwise from `u` a direction is in, from the signs of `u x v` and
/// `u . v`: 0 from `u` itself up to (not including) the opposite direction, 1 from there round.
fn half(cross: Ordering, dot: Ordering) -> u8 {
    let first =
        cross == Ordering::Greater || (cross == Ordering::Equal && dot == Ordering::Greater);
    u8::from(!first)
}

/// Whether the point `q` of a circle about `centre` lies on its arc anticlockwise from the
/// direction of `start` to that of `end`: whether, measured anticlockwise from `start`, the
/// direction of `q` comes no later than that of `end`. Within one half turn the later of two
/// directions is the one anticlockwise of the other.
fn on_arc(centre: P, start: P, end: P, q: &Exact) -> bool {
    let u = minus(start, centre);
    let w = minus(end, centre);
    let [ux, uy] = &u;
    let [wx, wy] = &w;
    let [cx, cy] = wide(centre);
    // u x (q - c) = -uy x + ux y + (uy cx - ux cy); u . (q - c) = ux x + uy y - (ux cx + uy cy).
    let q_cross = q.sign_of(&-uy, ux, &(uy * &cx - ux * &cy));
    let q_dot = q.sign_of(ux, uy, &-(ux * &cx + uy * &cy));
    let q_half = half(q_cross, q_dot);
    let end_half = half(
        cross(&u, &w).cmp(&BigInt::ZERO),
        dot(&u, &w).cmp(&BigInt::ZERO),
    );
    match q_half.cmp(&end_half) {
        Ordering::Less => true,
        Ordering::Greater => false,
        // (q - c) x w = wy x - wx y + (wx cy - wy cx), not below zero.
        Ordering::Equal => q.sign_of(wy, &-wx, &(wx * &cy - wy * &cx)) != Ordering::Less,
    }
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

/// Every point where two curves meet, each on both; none for a point. Lines that lie along each
/// other, and circles with one centre, meet nowhere in particular and give none.
pub(crate) fn meet(a: &Curve, b: &Curve) -> Vec<Exact> {
    let found = match (a.straight(), b.straight(), a.round(), b.round()) {
        (Some((p, d)), Some((q, e)), _, _) => line_line(p, &d, q, &e).into_iter().collect(),
        (Some((p, d)), None, _, Some((c, r))) | (None, Some((p, d)), Some((c, r)), _) => {
            line_circle(p, &d, c, r)
        }
        (None, None, Some((c1, r1)), Some((c2, r2))) => circle_circle(c1, r1, c2, r2),
        _ => Vec::new(),
    };
    found
        .into_iter()
        .filter(|point| a.holds(point) && b.holds(point))
        .collect()
}

/// The foot of the perpendicular from `p` to the line `a + tD` with its `t` as the fraction
/// `n / (D.D)`: the point and `n`, `D.D`. `None` for a zero `D`.
fn foot_of(p: P, a: P, d: &[BigInt; 2]) -> Option<(Exact, BigInt, BigInt)> {
    let dd = dot(d, d);
    let n = dot(&minus(p, a), d);
    let [ax, ay] = wide(a);
    let [dx, dy] = d;
    let foot = Exact::over(&ax * &dd + dx * &n, &ay * &dd + dy * &n, dd.clone())?;
    Some((foot, n, dd))
}

/// The foot of the perpendicular from `p` to a curve's straight line, wherever it falls on it;
/// `None` for a curve that is not straight.
pub(crate) fn foot(curve: &Curve, p: P) -> Option<Exact> {
    let (a, d) = curve.straight()?;
    foot_of(p, a, &d).map(|(foot, _, _)| foot)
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
/// not outside it.
pub(crate) fn tangents(p: P, c: P, r: i64) -> Vec<Exact> {
    let w = minus(p, c);
    let q = dot(&w, &w);
    let rr = big(r) * big(r);
    if q <= rr {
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

/// The square of the distance between two points, exactly.
pub(crate) fn distance2(a: P, b: P) -> BigInt {
    let d = minus(a, b);
    dot(&d, &d)
}

/// The point of a curve nearest `p`: a segment's foot of the perpendicular, or its nearer end when
/// the foot falls outside it; a line's foot; a circle's point on the line through its centre and
/// `p`; an arc's, when that point is on the arc, otherwise its nearer end (its start when the two
/// are as near). `None` for a point and when `p` is the centre of a circle or an arc, which every
/// point of it is as near to.
pub(crate) fn nearest(curve: &Curve, p: P) -> Option<Exact> {
    match *curve {
        Curve::Point(_) => None,
        Curve::Segment(a, b) => {
            let (foot, n, dd) = foot_of(p, a, &minus(b, a))?;
            Some(if n <= BigInt::ZERO {
                Exact::at(a)
            } else if n >= dd {
                Exact::at(b)
            } else {
                foot
            })
        }
        Curve::Line { through, direction } => {
            foot_of(p, through, &wide(direction)).map(|(foot, _, _)| foot)
        }
        Curve::Circle { centre, radius } => radial(p, centre, radius).map(|[near, _]| near),
        Curve::Arc {
            centre,
            radius,
            start,
            end,
        } => {
            let [near, _] = radial(p, centre, radius)?;
            if curve.holds(&near) {
                Some(near)
            } else if distance2(p, end) < distance2(p, start) {
                Some(Exact::at(end))
            } else {
                Some(Exact::at(start))
            }
        }
    }
}
