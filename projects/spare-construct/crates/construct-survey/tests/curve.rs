//! A drawing's curves as points along them, within the tolerance asked for (src/curve.rs).

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::float_cmp,
    reason = "test code; the rules are for the crate's own code, and the exact compares are meant"
)]

use cadkit_core::{Point3, Vec3, Vertex};
use construct_survey::curve::{
    MOST_SEGMENTS, MOST_SPAN_SEGMENTS, arc, circle, ellipse, polyline, spline,
};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

const UP: Vec3 = Vec3::new(0.0, 0.0, 1.0);
const DOWN: Vec3 = Vec3::new(0.0, 0.0, -1.0);

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(x, y, z)
}

fn distance(a: Point3, b: Point3) -> f64 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt()
}

fn close(a: Point3, b: Point3) -> bool {
    distance(a, b) < 1e-9
}

/// Every segment between `points` keeps within `tolerance` of the circle about `centre`: its
/// middle is no further inside it than that.
fn keeps_to_circle(points: &[Point3], centre: Point3, radius: f64, tolerance: f64) {
    for pair in points.windows(2) {
        let middle = at(
            f64::midpoint(pair[0].x, pair[1].x),
            f64::midpoint(pair[0].y, pair[1].y),
            f64::midpoint(pair[0].z, pair[1].z),
        );
        let off = radius - distance(middle, centre);
        assert!(off <= tolerance, "a segment {off} from the circle");
    }
}

/// An arc is points on its circle from its start angle anticlockwise to its end, as few segments
/// as keep within the tolerance: a quarter of 10 m within 10 mm is 18.
#[test]
fn an_arc_is_points_on_its_circle_within_the_tolerance() {
    let centre = at(100.0, 200.0, 7.5);
    let points = arc(centre, 10.0, (0.0, FRAC_PI_2), UP, 0.01).unwrap();
    assert_eq!(points.len(), 19);
    assert!(close(points[0], at(110.0, 200.0, 7.5)));
    assert!(close(points[18], at(100.0, 210.0, 7.5)));
    for point in &points {
        assert!((distance(*point, centre) - 10.0).abs() < 1e-9);
        assert_eq!(point.z, 7.5);
    }
    keeps_to_circle(&points, centre, 10.0, 0.01);
    // A tighter tolerance needs more; one wrapping past a full turn goes the short way round.
    assert_eq!(
        arc(centre, 10.0, (0.0, FRAC_PI_2), UP, 0.001)
            .unwrap()
            .len(),
        57
    );
    let wrapped = arc(centre, 10.0, (3.0 * FRAC_PI_2, 0.0), UP, 0.01).unwrap();
    assert_eq!(wrapped.len(), 19);
    assert!(close(wrapped[0], at(100.0, 190.0, 7.5)));
    assert!(close(wrapped[18], at(110.0, 200.0, 7.5)));
    // Start and end at one angle: the whole circle.
    let whole = arc(centre, 10.0, (1.0, 1.0), UP, 0.01).unwrap();
    assert!(close(whole[0], whole[whole.len() - 1]));
    assert_eq!(whole.len(), 72);
}

/// A circle smaller than the tolerance still has its four quarters, and one wider than about
/// 30 km has the most segments.
#[test]
fn a_curve_has_a_segment_a_quarter_turn_at_least_and_the_most_at_most() {
    let tiny = circle(at(0.0, 0.0, 0.0), 0.001, UP, 0.01).unwrap();
    assert_eq!(tiny.len(), 4);
    assert!(close(tiny[0], at(0.001, 0.0, 0.0)));
    assert!(close(tiny[1], at(0.0, 0.001, 0.0)));
    let wide = circle(at(0.0, 0.0, 0.0), 100_000.0, UP, 0.01).unwrap();
    assert_eq!(wide.len(), usize::try_from(MOST_SEGMENTS).unwrap());
    // A half turn: two segments at the least.
    assert_eq!(
        arc(at(0.0, 0.0, 0.0), 0.001, (0.0, PI), UP, 0.01)
            .unwrap()
            .len(),
        3
    );
}

/// A circle goes round from its plane's x axis, its first point not repeated at its end.
#[test]
fn a_circle_goes_round_once_without_repeating_its_first_point() {
    let centre = at(5.0, 5.0, 2.0);
    let points = circle(centre, 2.0, UP, 0.01).unwrap();
    assert_eq!(points.len(), 32);
    assert!(close(points[0], at(7.0, 5.0, 2.0)));
    assert!(!close(points[0], points[31]));
    let mut ring = points.clone();
    ring.push(points[0]);
    keeps_to_circle(&ring, centre, 2.0, 0.01);
}

/// A curve turns anticlockwise about its normal: about -z its plane's x axis is -x, so it turns
/// clockwise in plan; on a wall facing x its x axis is y and its y axis is z.
#[test]
fn a_curve_turns_about_its_normal_on_the_drawing_s_axes() {
    let centre = at(0.0, 0.0, 0.0);
    let down = arc(centre, 1.0, (0.0, FRAC_PI_2), DOWN, 0.01).unwrap();
    assert!(close(down[0], at(-1.0, 0.0, 0.0)));
    assert!(close(down[down.len() - 1], at(0.0, 1.0, 0.0)));
    let wall = arc(
        centre,
        1.0,
        (0.0, FRAC_PI_2),
        Vec3::new(1.0, 0.0, 0.0),
        0.01,
    )
    .unwrap();
    assert!(close(wall[0], at(0.0, 1.0, 0.0)));
    assert!(close(wall[wall.len() - 1], at(0.0, 0.0, 1.0)));
    // A normal near z but not on it still takes the y axis rule; one of no direction is refused.
    let near = arc(centre, 1.0, (0.0, 0.0), Vec3::new(0.01, 0.0, 1.0), 0.01).unwrap();
    assert!(near[0].z.abs() > 0.0);
    assert!(arc(centre, 1.0, (0.0, 1.0), Vec3::new(0.0, 0.0, 0.0), 0.01).is_none());
    assert!(circle(centre, 1.0, Vec3::new(0.0, 0.0, 0.0), 0.01).is_none());
    assert!(
        ellipse(
            centre,
            Vec3::new(1.0, 0.0, 0.0),
            0.5,
            (0.0, TAU),
            Vec3::new(0.0, 0.0, 0.0),
            0.01
        )
        .is_none()
    );
    assert!(polyline(&[], false, Vec3::new(0.0, 0.0, 0.0), 0.01).is_none());
    assert!(arc(centre, 1.0, (0.0, 1.0), Vec3::new(f64::NAN, 0.0, 1.0), 0.01).is_none());
}

/// An ellipse is points on it; a whole one does not repeat its first point and says it is whole,
/// a part of one runs from its start parameter to its end.
#[test]
fn an_ellipse_is_points_on_it() {
    let (points, whole) = ellipse(
        at(0.0, 0.0, 3.0),
        Vec3::new(10.0, 0.0, 0.0),
        0.5,
        (0.0, TAU),
        UP,
        0.01,
    )
    .unwrap();
    assert!(whole);
    assert_eq!(points.len(), 71);
    assert!(close(points[0], at(10.0, 0.0, 3.0)));
    for point in &points {
        let on = (point.x / 10.0).powi(2) + (point.y / 5.0).powi(2);
        assert!((on - 1.0).abs() < 1e-9);
        assert_eq!(point.z, 3.0);
    }
    let (half, whole) = ellipse(
        at(0.0, 0.0, 0.0),
        Vec3::new(10.0, 0.0, 0.0),
        0.5,
        (0.0, PI),
        UP,
        0.01,
    )
    .unwrap();
    assert!(!whole);
    assert!(close(half[0], at(10.0, 0.0, 0.0)));
    assert!(close(half[half.len() / 2], at(0.0, 5.0, 0.0)));
    assert!(close(half[half.len() - 1], at(-10.0, 0.0, 0.0)));
    // Its end before its start: round through the start of the turn.
    let (round, whole) = ellipse(
        at(0.0, 0.0, 0.0),
        Vec3::new(10.0, 0.0, 0.0),
        0.5,
        (PI, 0.0),
        UP,
        0.01,
    )
    .unwrap();
    assert!(!whole);
    assert!(close(round[round.len() / 2], at(0.0, -5.0, 0.0)));
}

fn vertex(x: f64, y: f64, z: f64, bulge: f64) -> Vertex {
    let mut vertex = Vertex::at(at(x, y, z));
    vertex.bulge = bulge;
    vertex
}

/// A polyline's vertices are as drawn; an arc segment's points lie on its arc, a bulge of one a
/// half circle, anticlockwise about the normal (so to the right of the way it goes), at the
/// elevation of its ends.
#[test]
fn a_polyline_s_arc_segments_are_points_on_their_arcs() {
    let vertices = [
        vertex(0.0, 0.0, 4.0, 1.0),
        vertex(6.0, 0.0, 4.0, 0.0),
        vertex(6.0, 6.0, 4.0, -1.0),
        vertex(12.0, 6.0, 4.0, 0.0),
    ];
    let points = polyline(&vertices, false, UP, 0.01).unwrap();
    assert_eq!(points[0], vertices[0].position);
    assert_eq!(points[points.len() - 1], vertices[3].position);
    let corner = points
        .iter()
        .position(|p| *p == vertices[1].position)
        .unwrap();
    let centre = at(3.0, 0.0, 4.0);
    // A half circle of 3 m within 10 mm: 20 segments.
    assert_eq!(corner, 20);
    for point in &points[1..corner] {
        assert!((distance(*point, centre) - 3.0).abs() < 1e-9);
        assert!(
            point.y < 0.0,
            "anticlockwise from (0, 0) to (6, 0) passes below"
        );
        assert_eq!(point.z, 4.0);
    }
    assert!(close(points[10], at(3.0, -3.0, 4.0)));
    keeps_to_circle(&points[..=corner], centre, 3.0, 0.01);
    // The straight segment gives nothing between; the clockwise one passes above.
    assert_eq!(points[corner + 1], vertices[2].position);
    assert!(
        points[corner + 2..points.len() - 1]
            .iter()
            .all(|p| p.y > 6.0)
    );
    assert_eq!(points.len(), 42);
    // About -z the same bulge turns the other way.
    let mirrored = polyline(&vertices[..2], false, DOWN, 0.01).unwrap();
    assert!(mirrored[1..mirrored.len() - 1].iter().all(|p| p.y > 0.0));
}

/// A closed polyline's segment back to its first vertex is an arc when its last vertex bulges;
/// its first vertex is not repeated. An open one's last bulge is nothing.
#[test]
fn a_closed_polyline_s_last_segment_comes_back_to_its_first_vertex() {
    let vertices = [vertex(0.0, 0.0, 0.0, 0.0), vertex(10.0, 0.0, 0.0, 1.0)];
    let closed = polyline(&vertices, true, UP, 0.01).unwrap();
    assert_eq!(closed[0], vertices[0].position);
    assert_eq!(closed[1], vertices[1].position);
    assert!(
        closed[2..]
            .iter()
            .all(|p| p.y > 0.0 && (distance(*p, at(5.0, 0.0, 0.0)) - 5.0).abs() < 1e-9)
    );
    assert_ne!(closed[closed.len() - 1], vertices[0].position);
    let open = polyline(&vertices, false, UP, 0.01).unwrap();
    assert_eq!(open, [vertices[0].position, vertices[1].position]);
    // A 3D polyline without bulges is its vertices; one vertex is itself; none is nothing.
    let three = [
        vertex(0.0, 0.0, 1.0, 0.0),
        vertex(1.0, 2.0, 3.0, 0.0),
        vertex(4.0, 5.0, 6.0, 0.0),
    ];
    assert_eq!(
        polyline(&three, true, UP, 0.01).unwrap(),
        three.map(|v| v.position)
    );
    assert_eq!(
        polyline(&three[..1], false, UP, 0.01).unwrap(),
        [three[0].position]
    );
    assert_eq!(
        polyline(&three[..1], true, UP, 0.01).unwrap(),
        [three[0].position]
    );
    assert_eq!(
        polyline(&[], true, UP, 0.01).unwrap(),
        [] as [cadkit_core::Point3; 0]
    );
    // A bulge between two vertices at one place gives nothing between them.
    let same = [vertex(1.0, 1.0, 0.0, 1.0), vertex(1.0, 1.0, 0.0, 0.0)];
    assert_eq!(polyline(&same, false, UP, 0.01).unwrap().len(), 2);
    // An arc segment rising from one end's elevation to the other's.
    let rising = [vertex(0.0, 0.0, 0.0, 1.0), vertex(6.0, 0.0, 8.0, 0.0)];
    let points = polyline(&rising, false, UP, 0.01).unwrap();
    assert_eq!(points.len(), 21);
    assert!(close(points[10], at(3.0, -3.0, 4.0)));
    assert!(close(
        points[5],
        at(3.0 - 3.0 * 0.5_f64.sqrt(), -3.0 * 0.5_f64.sqrt(), 2.0)
    ));
}

/// A clamped quadratic spline is a parabola: its points lie on it, from its first control point to
/// its last, each span split until its segments keep within the tolerance.
#[test]
fn a_spline_is_points_on_it_within_the_tolerance() {
    let control = [at(0.0, 0.0, 1.0), at(5.0, 10.0, 1.0), at(10.0, 0.0, 1.0)];
    let knots = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let points = spline(2, &knots, &control, &[], &[], 0.01).unwrap();
    assert_eq!(points[0], at(0.0, 0.0, 1.0));
    assert!(close(points[points.len() - 1], at(10.0, 0.0, 1.0)));
    for point in &points {
        assert!((point.y - (2.0 * point.x - point.x * point.x / 5.0)).abs() < 1e-9);
    }
    // Along t the curve bends by 40: a segment of a 32nd keeps within 5 mm, of a 16th 20 mm.
    assert_eq!(points.len(), 33);
    // Weights of one are no weights.
    assert_eq!(
        spline(2, &knots, &control, &[1.0, 1.0, 1.0], &[], 0.01).unwrap(),
        points
    );
    // Straight: four segments, the fewest a span has.
    let line = [at(0.0, 0.0, 0.0), at(1.0, 1.0, 1.0), at(2.0, 2.0, 2.0)];
    assert_eq!(spline(2, &knots, &line, &[], &[], 0.01).unwrap().len(), 5);
    // A tolerance no span can keep: the most a span has.
    let most = spline(2, &knots, &control, &[], &[], 1e-12).unwrap();
    assert_eq!(most.len(), usize::try_from(MOST_SPAN_SEGMENTS).unwrap() + 1);
}

/// A rational spline: a quarter of the unit circle, its middle weight a half of root two.
#[test]
fn a_rational_spline_is_its_conic() {
    let control = [at(1.0, 0.0, 0.0), at(1.0, 1.0, 0.0), at(0.0, 1.0, 0.0)];
    let weights = [1.0, std::f64::consts::FRAC_1_SQRT_2, 1.0];
    let points = spline(
        2,
        &[0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        &control,
        &weights,
        &[],
        0.001,
    )
    .unwrap();
    for point in &points {
        assert!((distance(*point, at(0.0, 0.0, 0.0)) - 1.0).abs() < 1e-12);
    }
    keeps_to_circle(&points, at(0.0, 0.0, 0.0), 1.0, 0.001);
    assert!(close(points[points.len() - 1], at(0.0, 1.0, 0.0)));
}

/// A spline of several spans goes through each in turn, a point where two meet given once.
#[test]
fn a_spline_s_spans_follow_on_without_repeating_where_they_meet() {
    let control = [
        at(0.0, 0.0, 0.0),
        at(1.0, 2.0, 0.0),
        at(3.0, 2.0, 0.0),
        at(4.0, 0.0, 0.0),
        at(6.0, 1.0, 0.0),
    ];
    let knots = [0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0, 1.0];
    let points = spline(3, &knots, &control, &[], &[], 0.01).unwrap();
    assert_eq!(points[0], control[0]);
    assert!(close(points[points.len() - 1], control[4]));
    for pair in points.windows(2) {
        assert!(!close(pair[0], pair[1]), "a point repeated");
        assert!(pair[1].x > pair[0].x, "the points go on along it");
    }
    // A knot repeated inside makes an empty span, passed over.
    let doubled = [0.0, 0.0, 0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 1.0, 1.0];
    let six = [
        control[0], control[1], control[2], control[2], control[3], control[4],
    ];
    let points = spline(3, &doubled, &six, &[], &[], 0.01).unwrap();
    for pair in points.windows(2) {
        assert!(!close(pair[0], pair[1]), "a point repeated");
    }
}

/// A spline stored by its fit points alone is taken straight through them; one with nothing to
/// follow, or a definition that does not hold together, gives its fit points or nothing.
#[test]
fn a_spline_without_a_definition_is_its_fit_points_or_nothing() {
    let fit = [at(0.0, 0.0, 0.0), at(1.0, 1.0, 0.0), at(2.0, 0.0, 0.0)];
    assert_eq!(spline(3, &[], &[], &[], &fit, 0.01).unwrap(), fit);
    assert!(spline(3, &[], &[], &[], &fit[..1], 0.01).is_none());
    assert!(spline(3, &[], &[], &[], &[], 0.01).is_none());
    let control = [at(0.0, 0.0, 0.0), at(5.0, 10.0, 0.0), at(10.0, 0.0, 0.0)];
    let knots = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    // Degree nought; too few control points; knots one short; knots falling; weights not
    // matched; a weight of nought.
    assert_eq!(spline(0, &knots, &control, &[], &fit, 0.01).unwrap(), fit);
    assert_eq!(
        spline(3, &[0.0; 6], &control, &[], &fit, 0.01).unwrap(),
        fit
    );
    assert_eq!(
        spline(2, &knots[1..], &control, &[], &fit, 0.01).unwrap(),
        fit
    );
    assert_eq!(
        spline(
            2,
            &[0.0, 0.0, 1.0, 0.0, 1.0, 1.0],
            &control,
            &[],
            &fit,
            0.01
        )
        .unwrap(),
        fit
    );
    assert_eq!(
        spline(2, &knots, &control, &[1.0, 1.0], &fit, 0.01).unwrap(),
        fit
    );
    assert_eq!(
        spline(2, &knots, &control, &[1.0, 0.0, 1.0], &fit, 0.01).unwrap(),
        fit
    );
    assert_eq!(
        spline(2, &knots, &control, &[1.0, f64::INFINITY, 1.0], &fit, 0.01).unwrap(),
        fit
    );
    assert!(spline(2, &knots, &control, &[1.0, -1.0, 1.0], &[], 0.01).is_none());
}
