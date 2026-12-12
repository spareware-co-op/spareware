//! A drawing's curves as points along them: arcs, circles, ellipses, splines, and a polyline's arc
//! segments.
//!
//! What it promises: each curve becomes the points of straight segments that keep within the
//! tolerance asked for of it, its first and last points where the curve's are (a polyline's vertices
//! exactly as drawn). An arc, circle or ellipse has at least one segment a quarter turn and at most
//! [`MOST_SEGMENTS`], so one past about 30 km across keeps less close than 10 mm; a spline's every
//! span is halved until it keeps within the tolerance, at most [`MOST_SPAN_SEGMENTS`] segments a
//! span. Sines, cosines, arctangents and square roots come from libm, a pure Rust port of musl's, so
//! every machine gives the same bits; the doubles are only then read to grid steps.
//!
//! Depends on cadkit-core's points and libm. Nothing here is interim.

use cadkit_core::{Point3, Vec3, Vertex};
use core::f64::consts::{FRAC_PI_2, TAU};

/// The most segments an arc, circle or ellipse is made of.
pub const MOST_SEGMENTS: u32 = 4_096;

/// The most segments one span of a spline is made of.
pub const MOST_SPAN_SEGMENTS: u32 = 1_024;

/// The fewest segments a spline's span starts with, before it is halved.
const FIRST_SPAN_SEGMENTS: u32 = 4;

/// A point or a direction, as three doubles.
type Triple = [f64; 3];

fn triple(point: Point3) -> Triple {
    [point.x, point.y, point.z]
}

fn point(at: Triple) -> Point3 {
    let [x, y, z] = at;
    Point3::new(x, y, z)
}

fn plus(a: Triple, b: Triple) -> Triple {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn minus(a: Triple, b: Triple) -> Triple {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn times(a: Triple, by: f64) -> Triple {
    [a[0] * by, a[1] * by, a[2] * by]
}

fn dot(a: Triple, b: Triple) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Triple, b: Triple) -> Triple {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// `a` made one long; `None` for no direction at all.
fn unit(a: Triple) -> Option<Triple> {
    let length = libm::sqrt(dot(a, a));
    (length > 0.0 && length.is_finite()).then(|| times(a, 1.0 / length))
}

/// The plane of a curve: the drawing format's axes for its normal (the arbitrary axis rule of the
/// published DXF reference), so angles and arc segments turn as the drawing has them.
#[derive(Clone, Copy)]
struct Frame {
    x: Triple,
    y: Triple,
    normal: Triple,
}

impl Frame {
    /// The plane whose normal is `normal`; `None` for a normal of no direction.
    fn of(normal: Vec3) -> Option<Self> {
        let normal = unit([normal.x, normal.y, normal.z])?;
        let near_z = normal[0].abs() < 1.0 / 64.0 && normal[1].abs() < 1.0 / 64.0;
        let axis = if near_z {
            [0.0, 1.0, 0.0]
        } else {
            [0.0, 0.0, 1.0]
        };
        let x = unit(cross(axis, normal))?;
        Some(Self {
            x,
            y: cross(normal, x),
            normal,
        })
    }

    /// The point `along` its x, `across` its y, from `centre`.
    fn at(self, centre: Triple, along: f64, across: f64) -> Triple {
        plus(centre, plus(times(self.x, along), times(self.y, across)))
    }

    /// A world point in the plane's own axes: x, y, and how far along its normal.
    fn local(self, at: Triple) -> Triple {
        [dot(at, self.x), dot(at, self.y), dot(at, self.normal)]
    }

    /// A point in the plane's own axes back in the world.
    fn world(self, local: Triple) -> Triple {
        plus(
            times(self.x, local[0]),
            plus(times(self.y, local[1]), times(self.normal, local[2])),
        )
    }
}

/// The fewest whole segments, at least `needed` and at least one, at most `most`.
fn count(needed: f64, most: u32) -> u32 {
    let (mut low, mut high) = (1_u32, most);
    while low < high {
        let middle = low.saturating_add(high.saturating_sub(low) / 2);
        if f64::from(middle) >= needed {
            high = middle;
        } else {
            low = middle.saturating_add(1);
        }
    }
    low
}

/// How many segments a curve turning through `sweep` radians needs to keep within `tolerance` of
/// it, when no point of it bends further from its centre than `reach`: a segment through `step`
/// radians of it keeps within `reach * step² / 8`; and one a quarter turn at the least.
fn segments(sweep: f64, reach: f64, tolerance: f64) -> u32 {
    let sweep = sweep.abs();
    let by_tolerance = sweep * libm::sqrt(reach / (8.0 * tolerance));
    let by_quarter = sweep / FRAC_PI_2;
    count(by_tolerance.max(by_quarter), MOST_SEGMENTS)
}

/// The fraction `k / n`.
fn fraction(k: u32, n: u32) -> f64 {
    f64::from(k) / f64::from(n)
}

/// An arc from `start` radians anticlockwise to `end` about `normal`, `radius` from `centre`, as
/// points from its start to its end; `None` for a normal of no direction.
#[must_use]
pub fn arc(
    centre: Point3,
    radius: f64,
    (start, end): (f64, f64),
    normal: Vec3,
    tolerance: f64,
) -> Option<Vec<Point3>> {
    let frame = Frame::of(normal)?;
    let mut sweep = end - start;
    if sweep <= 0.0 {
        sweep += TAU;
    }
    let n = segments(sweep, radius, tolerance);
    let centre = triple(centre);
    Some(
        (0..=n)
            .map(|k| {
                let angle = start + sweep * fraction(k, n);
                point(frame.at(centre, radius * libm::cos(angle), radius * libm::sin(angle)))
            })
            .collect(),
    )
}

/// A circle about `normal`, as points round it from its plane's x axis, the first not repeated.
#[must_use]
pub fn circle(centre: Point3, radius: f64, normal: Vec3, tolerance: f64) -> Option<Vec<Point3>> {
    let mut points = arc(centre, radius, (0.0, TAU), normal, tolerance)?;
    points.pop();
    Some(points)
}

/// An ellipse or elliptical arc: `major` from `centre` to its major axis's end, its minor axis
/// `ratio` of that, from parameter `start` anticlockwise to `end`; its points, and whether it is
/// whole (the first then not repeated).
#[must_use]
pub fn ellipse(
    centre: Point3,
    major: Vec3,
    ratio: f64,
    (start, end): (f64, f64),
    normal: Vec3,
    tolerance: f64,
) -> Option<(Vec<Point3>, bool)> {
    let frame = Frame::of(normal)?;
    let major = [major.x, major.y, major.z];
    let minor = times(cross(frame.normal, major), ratio);
    let mut sweep = end - start;
    if sweep <= 0.0 {
        sweep += TAU;
    }
    let whole = sweep >= TAU;
    let n = segments(sweep, libm::sqrt(dot(major, major)), tolerance);
    let centre = triple(centre);
    let mut points: Vec<Point3> = (0..=n)
        .map(|k| {
            let t = start + sweep * fraction(k, n);
            point(plus(
                centre,
                plus(times(major, libm::cos(t)), times(minor, libm::sin(t))),
            ))
        })
        .collect();
    if whole {
        points.pop();
    }
    Some((points, whole))
}

/// A polyline's points: each vertex as drawn, and along each arc segment (a vertex's bulge, the
/// tangent of a quarter of the angle it turns through, anticlockwise about `normal`) the points
/// between; a closed polyline's last segment back to its first vertex too, the first vertex not
/// repeated.
#[must_use]
pub fn polyline(
    vertices: &[Vertex],
    closed: bool,
    normal: Vec3,
    tolerance: f64,
) -> Option<Vec<Point3>> {
    let frame = Frame::of(normal)?;
    let mut points = Vec::with_capacity(vertices.len());
    let ends = vertices.iter().zip(vertices.iter().skip(1));
    let closing = vertices.last().zip(vertices.first()).filter(|_| closed);
    for (from, to) in ends.chain(closing) {
        points.push(from.position);
        if from.bulge.abs() > 0.0 {
            between(frame, from, to.position, tolerance, &mut points);
        }
    }
    if !closed && let Some(last) = vertices.last() {
        points.push(last.position);
    }
    Some(points)
}

/// The points strictly between `from` and `to` along `from`'s arc segment, into `points`.
fn between(frame: Frame, from: &Vertex, to: Point3, tolerance: f64, points: &mut Vec<Point3>) {
    let [u0, v0, w0] = frame.local(triple(from.position));
    let [u1, v1, w1] = frame.local(triple(to));
    let (du, dv) = (u1 - u0, v1 - v0);
    let chord = libm::sqrt(du * du + dv * dv);
    if !chord.is_finite() || chord <= 0.0 {
        return;
    }
    let bulge = from.bulge;
    let sweep = 4.0 * libm::atan(bulge);
    let radius = chord * (1.0 + bulge * bulge) / (4.0 * bulge.abs());
    // The centre is off the chord's middle, to its left, by (1 - b²) / 4b of the chord's normal.
    let off = (1.0 - bulge * bulge) / (4.0 * bulge);
    let (cu, cv) = (u0 + du / 2.0 - dv * off, v0 + dv / 2.0 + du * off);
    let start = libm::atan2(v0 - cv, u0 - cu);
    let n = segments(sweep, radius, tolerance);
    for k in 1..n {
        let part = fraction(k, n);
        let angle = start + sweep * part;
        let local = [
            cu + radius * libm::cos(angle),
            cv + radius * libm::sin(angle),
            w0 + (w1 - w0) * part,
        ];
        points.push(point(frame.world(local)));
    }
}

/// A spline: `degree`, its `knots`, `control` points and their `weights` (none for every weight
/// one), as points along it from its start to its end; one stored by its `fit` points alone is
/// taken straight through them. `None` for a spline with neither.
#[must_use]
pub fn spline(
    degree: u32,
    knots: &[f64],
    control: &[Point3],
    weights: &[f64],
    fit: &[Point3],
    tolerance: f64,
) -> Option<Vec<Point3>> {
    let Some(curve) = Nurbs::of(degree, knots, control, weights) else {
        return (fit.len() >= 2).then(|| fit.to_vec());
    };
    let mut points = Vec::new();
    for (start, end) in curve.spans() {
        let n = curve.span_segments(start, end, tolerance);
        // A span starts where the one before it ends.
        let from = u32::from(!points.is_empty());
        for k in from..=n {
            points.push(point(curve.at(start + (end - start) * fraction(k, n))?));
        }
    }
    Some(points)
}

/// A spline's definition, checked: knots one more than control points and degree together, never
/// falling, and weights all above zero.
struct Nurbs<'a> {
    degree: usize,
    knots: &'a [f64],
    /// Each control point times its weight, then the weight.
    control: Vec<[f64; 4]>,
}

impl<'a> Nurbs<'a> {
    fn of(degree: u32, knots: &'a [f64], control: &[Point3], weights: &[f64]) -> Option<Self> {
        let degree = usize::try_from(degree).ok().filter(|degree| *degree >= 1)?;
        let enough = control.len() > degree;
        let matched = knots.len() == control.len().checked_add(degree)?.checked_add(1)?;
        let rising = knots.windows(2).all(|pair| pair.first() <= pair.get(1));
        let weighted = weights.is_empty() || weights.len() == control.len();
        if !(enough && matched && rising && weighted) {
            return None;
        }
        let control = control
            .iter()
            .enumerate()
            .map(|(k, at)| {
                let weight = weights.get(k).copied().unwrap_or(1.0);
                (weight > 0.0 && weight.is_finite()).then_some([
                    at.x * weight,
                    at.y * weight,
                    at.z * weight,
                    weight,
                ])
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            degree,
            knots,
            control,
        })
    }

    /// Its spans that are not empty, each its first and last knot.
    fn spans(&self) -> impl Iterator<Item = (f64, f64)> + '_ {
        let last = self.control.len();
        self.knots
            .iter()
            .zip(self.knots.iter().skip(1))
            .enumerate()
            .filter(move |(k, (start, end))| *k >= self.degree && *k < last && end > start)
            .map(|(_, (start, end))| (*start, *end))
    }

    /// Segments enough for the span from `start` to `end` to keep within `tolerance`: from
    /// [`FIRST_SPAN_SEGMENTS`], doubled until every segment's middle is that close to the curve's.
    fn span_segments(&self, start: f64, end: f64, tolerance: f64) -> u32 {
        let mut n = FIRST_SPAN_SEGMENTS;
        while n < MOST_SPAN_SEGMENTS && !self.keeps(start, end, n, tolerance) {
            n = n.saturating_mul(2);
        }
        n.min(MOST_SPAN_SEGMENTS)
    }

    /// Whether `n` even segments of the span keep within `tolerance` at their middles.
    fn keeps(&self, start: f64, end: f64, n: u32, tolerance: f64) -> bool {
        let at = |part: f64| self.at(start + (end - start) * part);
        (0..n).all(|k| {
            let ends = at(fraction(k, n)).zip(at(fraction(k.saturating_add(1), n)));
            let middle = at((f64::from(k) + 0.5) / f64::from(n));
            match (ends, middle) {
                (Some((a, b)), Some(m)) => {
                    let chord = times(plus(a, b), 0.5);
                    let off = minus(m, chord);
                    libm::sqrt(dot(off, off)) <= tolerance
                }
                _ => true,
            }
        })
    }

    /// The curve's point at parameter `t`, by de Boor's algorithm on the weighted points.
    fn at(&self, t: f64) -> Option<Triple> {
        let degree = self.degree;
        let last = self.control.len().checked_sub(1)?;
        // The span holding t: the last knot at or before it, kept within the curve's spans.
        let below = self.knots.partition_point(|knot| *knot <= t);
        let span = below.checked_sub(1)?.clamp(degree, last);
        let first = span.checked_sub(degree)?;
        let mut points: Vec<[f64; 4]> = self.control.get(first..=span)?.to_vec();
        for round in 1..=degree {
            for place in (round..=degree).rev() {
                let knot = first.checked_add(place)?;
                let low = *self.knots.get(knot)?;
                let reach = knot
                    .checked_add(degree)?
                    .checked_add(1)?
                    .checked_sub(round)?;
                let high = *self.knots.get(reach)?;
                let alpha = if high > low {
                    (t - low) / (high - low)
                } else {
                    0.0
                };
                let before = *points.get(place.checked_sub(1)?)?;
                let here = points.get_mut(place)?;
                for (value, earlier) in here.iter_mut().zip(before) {
                    *value = (1.0 - alpha) * earlier + alpha * *value;
                }
            }
        }
        let [east, north, up, weight] = *points.get(degree)?;
        (weight > 0.0).then(|| [east / weight, north / weight, up / weight])
    }
}
