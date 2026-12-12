//! The setback outline, against cases worked by hand: a rectangle with four setbacks, an L shape
//! whose reflex corner keeps a quarter circle clear, a side that is an arc, setbacks wider than
//! the lot, and lines with none.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::cast_precision_loss,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_params::Length;
use construct_property::{Arc, Buildable, Form, Point, PropertyLine, Side, Turn};

/// Grid steps in a metre.
const M: i64 = 6_400_000;

fn at(x_m: i64, y_m: i64) -> Point {
    Point {
        x: x_m * M,
        y: y_m * M,
    }
}

fn m(metres: i64) -> Length {
    Length::from_steps(metres * M)
}

/// A length of tenths of a metre.
fn dm(tenths: i64) -> Length {
    Length::from_steps(tenths * M / 10)
}

fn line(to: Point) -> Side {
    Side { to, arc: None }
}

fn lot(corners: &[Point], setbacks: Vec<Length>) -> PropertyLine {
    let mut sides: Vec<Side> = corners[1..].iter().map(|&p| line(p)).collect();
    sides.push(line(corners[0]));
    PropertyLine::new(corners[0], Form::Sketch(sides), setbacks).unwrap()
}

fn square_metres(halves: i128) -> f64 {
    halves as f64 / 2.0 / (M * M) as f64
}

fn outline(buildable: Buildable) -> (Vec<Vec<Vec<Point>>>, f64) {
    match buildable {
        Buildable::Outline { pieces, area } => (pieces, square_metres(area.half_square_steps())),
        other => panic!("an outline, not {other:?}"),
    }
}

#[test]
fn a_rectangle_keeps_a_rectangle_inside_its_four_setbacks() {
    // 20 m along x by 30 m along y; the front (along y = 0) 6 m, the right side 1.5 m, the rear
    // 3 m, the left side 1.5 m: the ground left runs from x 1.5 to 18.5 m and y 6 to 27 m,
    // 17 by 21 m, 357 m², its corners sharp (each lot corner is convex).
    let rect = lot(
        &[at(0, 0), at(20, 0), at(20, 30), at(0, 30)],
        vec![m(6), dm(15), m(3), dm(15)],
    );
    let (pieces, area) = outline(rect.buildable());
    assert_eq!(pieces.len(), 1);
    assert_eq!(pieces[0].len(), 1, "no hole");
    let mut corners = pieces[0][0].clone();
    corners.sort_by_key(|p| (p.x, p.y));
    let p = |x_tenths: i64, y_m: i64| Point {
        x: x_tenths * M / 10,
        y: y_m * M,
    };
    assert_eq!(corners, [p(15, 6), p(15, 27), p(185, 6), p(185, 27)]);
    assert!((area - 357.0).abs() < 1e-6, "{area}");
}

#[test]
fn an_l_shape_keeps_a_quarter_circle_clear_of_its_reflex_corner() {
    // An L of 20 by 20 m less the square from (10, 10) to (20, 20); every setback 2 m. The ground
    // left: 16 by 6 m along the bottom, 6 by 10 m up the left, and between them the square from
    // (8, 8) to (10, 10) less the quarter circle of 2 m about the reflex corner (10, 10):
    // 96 + 60 + 4 - pi m².
    let l = lot(
        &[
            at(0, 0),
            at(20, 0),
            at(20, 10),
            at(10, 10),
            at(10, 20),
            at(0, 20),
        ],
        vec![m(2); 6],
    );
    let (pieces, area) = outline(l.buildable());
    assert_eq!(pieces.len(), 1);
    // Its round is asked for in chords of at most 2 acos(1 - 1/2000) = 0.0632 rad, a millimetre
    // from a 2 m circle; the buffer draws it finer still, 105 corners in all (measured), so a
    // coarser or finer ask than a millimetre's changes the count.
    let corners = pieces[0][0].len();
    assert!((100..=110).contains(&corners), "{corners} corners");
    let expected = 160.0 - std::f64::consts::PI;
    // The quarter circle (3.14 m long) is drawn by chords within a millimetre of it: the area is
    // within a millimetre times its length, 0.0031 m².
    assert!((area - expected).abs() < 0.0032, "{area} {expected}");
    // Every corner of the outline is at least 2 m from the reflex corner and inside the L.
    for p in &pieces[0][0] {
        let (x, y) = (p.x as f64 / M as f64, p.y as f64 / M as f64);
        // The circle is drawn by chords within a millimetre of it.
        assert!((x - 10.0).hypot(y - 10.0) >= 2.0 - 0.0011, "{x} {y}");
        assert!((2.0 - 1e-6..=18.0 + 1e-6).contains(&x) && (2.0 - 1e-6..=18.0 + 1e-6).contains(&y));
    }
}

#[test]
fn an_arc_side_keeps_its_setback_along_its_curve() {
    // A half circle of radius 10 m on the diameter from (0, 0) to (20, 0), the diameter set back
    // 0 and the arc 2 m: the ground left is the half circle of radius 8 m, 32 pi m².
    let half = PropertyLine::new(
        at(0, 0),
        Form::Sketch(vec![
            line(at(20, 0)),
            Side {
                to: at(0, 0),
                arc: Some(Arc {
                    radius: m(10),
                    turn: Turn::Left,
                    large: false,
                }),
            },
        ]),
        vec![Length::from_steps(0), m(2)],
    )
    .unwrap();
    let (pieces, area) = outline(half.buildable());
    assert_eq!(pieces.len(), 1);
    let expected = 32.0 * std::f64::consts::PI;
    // The lot's arc (31.4 m) and the band's (25.1 m) are drawn by chords within a millimetre of
    // them: the area is within a millimetre times their length, 0.057 m².
    assert!((area - expected).abs() < 0.057, "{area} {expected}");
    for p in &pieces[0][0] {
        let (x, y) = (p.x as f64 / M as f64, p.y as f64 / M as f64);
        assert!((x - 10.0).hypot(y) <= 8.0 + 0.002, "{x} {y}");
        assert!(y >= -1e-6, "{x} {y}");
    }
}

#[test]
fn setbacks_wider_than_the_lot_leave_nothing_and_say_so() {
    // 20 by 30 m with 11 m all round: no point is 11 m from both long sides.
    let rect = lot(
        &[at(0, 0), at(20, 0), at(20, 30), at(0, 30)],
        vec![m(11); 4],
    );
    let left = rect.buildable();
    assert_eq!(left, Buildable::Nothing);
    assert_eq!(
        left.words(),
        Some(
            "the setbacks leave no ground to build on: each side's setback reaches past the \
             others"
        )
    );
}

#[test]
fn a_line_with_no_setbacks_or_all_zero_has_no_outline() {
    let rect = lot(&[at(0, 0), at(20, 0), at(20, 30), at(0, 30)], vec![]);
    assert_eq!(rect.buildable(), Buildable::NoSetbacks);
    assert_eq!(rect.buildable().words(), None);
    let zero = lot(
        &[at(0, 0), at(20, 0), at(20, 30), at(0, 30)],
        vec![Length::from_steps(0); 4],
    );
    assert_eq!(zero.buildable(), Buildable::NoSetbacks);
    // One side alone set back: the rest of the lot.
    let one = lot(
        &[at(0, 0), at(20, 0), at(20, 30), at(0, 30)],
        vec![
            m(5),
            Length::from_steps(0),
            Length::from_steps(0),
            Length::from_steps(0),
        ],
    );
    let (_, area) = outline(one.buildable());
    // 20 by 25 m, less nothing at the corners: the band's round ends lie outside the lot.
    assert!((area - 500.0).abs() < 1e-6, "{area}");
}
