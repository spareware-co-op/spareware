//! Items are checked where they are made: in range, not empty, arcs on their circles; and placed
//! from a linked model, part of an element, of a sort of the caller's.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, mm, st};
use construct_grids::{LIMIT, Point};
use construct_params::{Angle, Length};
use construct_snap::shapes::{Arc, Circle, Dot, Line, Segment};
use construct_snap::{
    Carrier, Item, Link, MOST_DIRECTION, Of, Shape, SnapError, Sweep, TOLERANCE, placed_direction,
    placed_point,
};

fn arc(centre: Point, radius: i64, start: Point, end: Point) -> Result<Arc, SnapError> {
    Arc::new(
        centre,
        Length::from_steps(radius),
        start,
        end,
        Sweep::Anticlockwise,
    )
}

fn circle(centre: Point, radius: i64) -> Result<Circle, SnapError> {
    Circle::new(centre, Length::from_steps(radius))
}

fn degrees(d: i64) -> Angle {
    Angle::from_units(d * Angle::UNITS_PER_DEGREE)
}

#[test]
fn an_item_keeps_what_it_was_made_of() {
    let item = Item::new(Of::LEVEL, Segment::new(mm(0, 0), mm(1, 0)).unwrap());
    assert_eq!(item.of(), &Of::LEVEL);
    assert_eq!(item.shape().ends(), vec![[0, 0], [MM, 0]]);
    assert_eq!(item.bounds(), Some([0, 0, MM, 0]));
    assert_eq!(item.element(), None);
    assert_eq!(item.link(), None);
    let item = item.of_element("w7");
    assert_eq!(item.element(), Some("w7"));
    // A sort of the caller's, by name, and the four built in.
    assert_eq!(Of::new("road").name(), "road");
    assert_ne!(Of::new("road"), Of::ELEMENT);
    assert_eq!(Of::new("element"), Of::ELEMENT);
    assert_eq!(Of::REFERENCE_PLANE.name(), "reference-plane");
    assert_eq!(Of::GRID.name(), "grid");
    assert_eq!(Of::LEVEL.name(), "level");
    assert_eq!(Of::ELEMENT.name(), "element");
}

#[test]
fn points_past_the_limit_are_refused() {
    let edge = LIMIT.steps();
    assert!(Dot::new(st(edge, -edge)).is_ok());
    for bad in [
        st(edge + 1, 0),
        st(0, edge + 1),
        st(-edge - 1, 0),
        st(0, -edge - 1),
    ] {
        assert_eq!(Dot::new(bad), Err(SnapError::OutOfRange));
        assert_eq!(Segment::new(mm(0, 0), bad), Err(SnapError::OutOfRange));
        assert_eq!(Segment::new(bad, mm(0, 0)), Err(SnapError::OutOfRange));
        assert_eq!(Line::new(bad, [1, 0]), Err(SnapError::OutOfRange));
    }
}

#[test]
fn a_segment_needs_two_points_and_a_line_a_direction() {
    assert_eq!(Segment::new(mm(5, 5), mm(5, 5)), Err(SnapError::ZeroLength));
    assert_eq!(Line::new(mm(5, 5), [0, 0]), Err(SnapError::ZeroLength));
    assert_eq!(
        Line::new(mm(0, 0), [MOST_DIRECTION + 1, 0]),
        Err(SnapError::OutOfRange)
    );
    assert!(Line::new(mm(0, 0), [MOST_DIRECTION, -MOST_DIRECTION]).is_ok());
}

#[test]
fn a_circle_needs_a_radius_and_room_within_the_limit() {
    let edge = LIMIT.steps();
    assert_eq!(circle(mm(0, 0), 0), Err(SnapError::NoRadius));
    assert_eq!(circle(mm(0, 0), -5), Err(SnapError::NoRadius));
    assert!(circle(st(edge - 10, 0), 10).is_ok());
    assert!(circle(st(0, -edge + 10), 10).is_ok());
    assert_eq!(circle(st(edge - 10, 0), 11), Err(SnapError::OutOfRange));
    assert_eq!(circle(st(-edge + 10, 0), 11), Err(SnapError::OutOfRange));
    assert_eq!(circle(st(0, edge - 10), 11), Err(SnapError::OutOfRange));
    assert_eq!(circle(st(0, -edge + 10), 11), Err(SnapError::OutOfRange));
    assert_eq!(circle(st(0, 0), i64::MAX), Err(SnapError::OutOfRange));
    assert_eq!(circle(st(edge + 1, 0), 1), Err(SnapError::OutOfRange));
    assert_eq!(
        arc(mm(0, 0), 0, mm(1, 0), mm(0, 1)),
        Err(SnapError::NoRadius)
    );
}

#[test]
fn an_arc_s_ends_must_be_on_its_circle_within_the_tolerance() {
    let r = 1000 * MM;
    let t = TOLERANCE.steps();
    assert_eq!(t, 64);
    let ok = |start: Point, end: Point| arc(mm(0, 0), r, start, end);
    assert!(ok(st(r + t, 0), st(0, r - t)).is_ok());
    assert!(ok(st(-r - t, 0), st(0, -r + t)).is_ok());
    assert_eq!(ok(st(r + t + 1, 0), st(0, r)), Err(SnapError::OffCircle));
    assert_eq!(ok(st(r, 0), st(0, r - t - 1)), Err(SnapError::OffCircle));
    assert_eq!(ok(st(r - t - 1, 0), st(0, r)), Err(SnapError::OffCircle));
    assert_eq!(ok(st(r, 0), st(0, r + t + 1)), Err(SnapError::OffCircle));
    // An end at the centre of a tiny circle, within the tolerance of it, is still refused.
    assert_eq!(
        arc(mm(0, 0), 10, st(0, 0), st(0, 10)),
        Err(SnapError::OffCircle)
    );
    assert_eq!(
        arc(mm(0, 0), 10, st(10, 0), st(0, 0)),
        Err(SnapError::OffCircle)
    );
    assert_eq!(
        arc(mm(0, 0), 10, st(75, 0), st(0, 10)),
        Err(SnapError::OffCircle)
    );
    assert_eq!(
        arc(mm(0, 0), 10, st(10, 0), st(0, 75)),
        Err(SnapError::OffCircle)
    );
    // Within the tolerance of a tiny circle on the far side is fine.
    assert!(arc(mm(0, 0), 10, st(-50, 0), st(0, 10)).is_ok());
    assert_eq!(
        arc(st(edge(), 0), 1, st(edge(), 1), st(edge(), -1)),
        Err(SnapError::OutOfRange)
    );
    assert_eq!(
        arc(mm(0, 0), r, st(r, 0), st(LIMIT.steps() + 1, 0)),
        Err(SnapError::OutOfRange)
    );
    assert_eq!(
        arc(mm(0, 0), r, st(-LIMIT.steps() - 1, 0), st(r, 0)),
        Err(SnapError::OutOfRange)
    );
}

fn edge() -> i64 {
    LIMIT.steps()
}

#[test]
fn an_arc_s_ends_must_be_in_two_directions() {
    let r = 1000 * MM;
    assert_eq!(
        arc(mm(0, 0), r, st(r, 0), st(r, 0)),
        Err(SnapError::EmptyArc)
    );
    assert_eq!(
        arc(mm(0, 0), r, st(r, 0), st(r - 50, 0)),
        Err(SnapError::EmptyArc)
    );
    // Opposite directions are a half circle.
    assert!(arc(mm(0, 0), r, st(r, 0), st(-r, 0)).is_ok());
    // One step apart is a whole turn but for that step.
    assert!(arc(mm(0, 0), r, st(r, 0), st(r, -1)).is_ok());
}

#[test]
fn every_refusal_has_a_code_and_words() {
    let all = [
        SnapError::OutOfRange,
        SnapError::ZeroLength,
        SnapError::NoRadius,
        SnapError::OffCircle,
        SnapError::EmptyArc,
        SnapError::NoReach,
        SnapError::UnknownKind("x".to_owned()),
        SnapError::BadKind("y".to_owned()),
        SnapError::NoItem(4),
        SnapError::BadQuestion("z".to_owned()),
        SnapError::Increments("a ladder does not rise"),
    ];
    let codes: Vec<&str> = all.iter().map(SnapError::code).collect();
    assert_eq!(
        codes,
        vec![
            "OutOfRange",
            "ZeroLength",
            "NoRadius",
            "OffCircle",
            "EmptyArc",
            "NoReach",
            "UnknownKind",
            "BadKind",
            "NoItem",
            "BadQuestion",
            "Increments"
        ]
    );
    let words: Vec<String> = all.iter().map(ToString::to_string).collect();
    assert_eq!(
        words,
        vec![
            "a point is further from the origin than 171.8 km",
            "a line's two points are one point",
            "a circle's radius is not above zero",
            "an arc's end is not on its circle (within 0.01 mm) or is at its centre",
            "an arc's two ends lie in one direction from its centre",
            "the reach or the size of a pixel is not above zero, or too far",
            "there is no snap called \"x\"",
            "the snap cannot be added: y",
            "there is no item 4 in the view",
            "the question cannot be read: z",
            "the increments are not usable: a ladder does not rise",
        ]
    );
}

#[test]
fn an_arc_away_from_the_origin_needs_its_ends_in_two_directions() {
    let c = [1000, -700];
    let at = |dx: i64, dy: i64| st(c[0] + dx, c[1] + dy);
    let centre = st(c[0], c[1]);
    // Opposite directions, the nearer end within the tolerance of a tiny circle: a half circle.
    assert!(arc(centre, 10, at(10, 0), at(-5, 0)).is_ok());
    assert!(arc(centre, 10, at(0, 10), at(0, -5)).is_ok());
    // One direction, at two distances: refused.
    assert_eq!(
        arc(centre, 10, at(6, 8), at(3, 4)),
        Err(SnapError::EmptyArc)
    );
    assert_eq!(
        arc(centre, 10, at(-6, 8), at(-3, 4)),
        Err(SnapError::EmptyArc)
    );
    let big = st(3000 * MM, -2000 * MM);
    let (x, y) = (3000 * MM, -2000 * MM);
    assert_eq!(
        arc(
            big,
            500 * MM,
            st(x + 300 * MM, y + 400 * MM),
            st(x + 300 * MM - 24, y + 400 * MM - 32)
        ),
        Err(SnapError::EmptyArc)
    );
    assert!(
        arc(
            big,
            500 * MM,
            st(x + 300 * MM, y + 400 * MM),
            st(x + 400 * MM, y + 300 * MM)
        )
        .is_ok()
    );
}

#[test]
fn an_arc_s_box_holds_its_stored_ends() {
    // An end stored 64 steps outside its circle (within the tolerance) lies outside the circle's
    // box; the arc's box takes it in, on each side.
    let r = 6_400;
    let t = TOLERANCE.steps();
    let arc = arc(mm(0, 0), r, st(r + t, 0), st(0, -r - t)).unwrap();
    assert_eq!(arc.bounds(), Some([-r, -r - t, r + t, r]));
    let arc2 = Arc::new(
        mm(0, 0),
        Length::from_steps(r),
        st(-r - t, 0),
        st(0, r + t),
        Sweep::Clockwise,
    )
    .unwrap();
    assert_eq!(arc2.bounds(), Some([-r - t, -r, r, r + t]));
}

#[test]
fn a_linked_model_s_items_are_placed_in_the_host() {
    let link = Link {
        id: "site".to_owned(),
        turn: degrees(90),
        by: mm(1000, 0),
    };
    // A quarter turn and a move: exact.
    let item = Item::new(Of::ELEMENT, Segment::new(mm(10, 0), mm(10, 20)).unwrap())
        .of_element("w1")
        .in_link(&link)
        .unwrap();
    assert_eq!(item.link(), Some("site"));
    assert_eq!(item.element(), Some("w1"));
    assert_eq!(
        item.shape().ends(),
        vec![[1000 * MM, 10 * MM], [980 * MM, 10 * MM]]
    );
    assert_eq!(item.bounds(), Some([980 * MM, 10 * MM, 1000 * MM, 10 * MM]));
    // A circle keeps its radius; its frame turns with the link.
    let ring = Item::new(Of::ELEMENT, circle(mm(10, 0), 5 * MM).unwrap())
        .in_link(&link)
        .unwrap();
    assert_eq!(ring.shape().centre(), Some([1000 * MM, 10 * MM]));
    assert_eq!(
        ring.shape().carrier(),
        Some(Carrier::Circle {
            centre: [1000 * MM, 10 * MM],
            radius: 5 * MM,
            frame: 90 * Angle::UNITS_PER_DEGREE
        })
    );
    // 30 degrees: each point the nearest step to the true one.
    let thirty = Link {
        id: "b".to_owned(),
        turn: degrees(30),
        by: st(7, -3),
    };
    let dot = Item::new(Of::ELEMENT, Dot::new(st(1_000_000, 0)).unwrap())
        .in_link(&thirty)
        .unwrap();
    let (s, c) = (30f64.to_radians().sin(), 30f64.to_radians().cos());
    let truth = [7.0 + 1_000_000.0 * c, -3.0 + 1_000_000.0 * s];
    assert!(common::rounds_to(dot.shape().point().unwrap(), truth));
    assert_eq!(
        placed_point([1_000_000, 0], degrees(30), [7, -3]).unwrap(),
        dot.shape().point().unwrap()
    );
    // An arc turns its ends and keeps its sweep; a line turns its way.
    let arc = Item::new(
        Of::ELEMENT,
        Arc::new(
            mm(0, 0),
            Length::from_mm(10),
            mm(10, 0),
            mm(0, 10),
            Sweep::Clockwise,
        )
        .unwrap(),
    )
    .in_link(&link)
    .unwrap();
    assert_eq!(
        arc.shape().ends(),
        vec![[1000 * MM, 10 * MM], [990 * MM, 0]]
    );
    let grid_line = Item::new(Of::GRID, Line::new(mm(0, 0), [3, 4]).unwrap())
        .in_link(&link)
        .unwrap();
    let (through, direction) = match grid_line.shape().carrier() {
        Some(Carrier::Line { through, direction }) => Some((through, direction)),
        _ => None,
    }
    .unwrap();
    assert_eq!(through, [1000 * MM, 0]);
    // [3, 4] brought to 2^39 and more, turned a quarter: [-4, 3] times the same.
    assert_eq!(direction[0] * 3, -direction[1] * 4);
    assert!(direction[1] > 0);
    // Past the limit is refused.
    let far = Link {
        id: "far".to_owned(),
        turn: degrees(0),
        by: st(LIMIT.steps(), 0),
    };
    assert_eq!(
        Item::new(Of::ELEMENT, Dot::new(st(1, 0)).unwrap())
            .in_link(&far)
            .unwrap_err(),
        SnapError::OutOfRange
    );
    let off = Link {
        id: "off".to_owned(),
        turn: degrees(0),
        by: st(LIMIT.steps() + 1, 0),
    };
    assert_eq!(
        Item::new(Of::ELEMENT, Dot::new(st(0, 0)).unwrap())
            .in_link(&off)
            .unwrap_err(),
        SnapError::OutOfRange
    );
}

#[test]
fn a_direction_is_turned_at_a_size_that_keeps_its_way() {
    // A small direction is brought up first, so a turn that is not a quarter keeps its way.
    let d = placed_direction([1, 1], degrees(30)).unwrap();
    let way = (d[1] as f64).atan2(d[0] as f64).to_degrees();
    assert!((way - 75.0).abs() < 1e-9, "{way}");
    // A large one is brought down, and stays within the bound.
    let d = placed_direction([MOST_DIRECTION, MOST_DIRECTION], degrees(45)).unwrap();
    assert_eq!(d[0], 0);
    assert!(d[1] > 0 && d[1] <= MOST_DIRECTION);
    let d = placed_direction([MOST_DIRECTION, 0], degrees(45)).unwrap();
    assert_eq!(d[0], d[1]);
    assert!(d.iter().all(|p| p.abs() <= MOST_DIRECTION));
    // A quarter turn is exact in its way: (3, -4) turns to (4, 3).
    let d = placed_direction([3, -4], degrees(90)).unwrap();
    assert_eq!(d[0] * 3, d[1] * 4);
    assert!(d[0] > 0);
    assert_eq!(
        placed_direction([0, 0], degrees(10)),
        Err(SnapError::ZeroLength)
    );
}

#[test]
fn an_arc_keeps_its_way_round_and_a_point_holds_nothing_along_a_carrier() {
    let clockwise = Arc::new(
        mm(0, 0),
        Length::from_mm(10),
        mm(10, 0),
        mm(0, 10),
        Sweep::Clockwise,
    )
    .unwrap();
    assert_eq!(clockwise.sweep(), Sweep::Clockwise);
    assert_eq!(
        arc(mm(0, 0), 10 * MM, mm(10, 0), mm(0, 10))
            .unwrap()
            .sweep(),
        Sweep::Anticlockwise
    );
    // A point has no line or circle, so no point along one is on it, its own included.
    let dot = Dot::new(mm(5, 5)).unwrap();
    assert_eq!(dot.carrier(), None);
    assert!(!dot.holds(&construct_snap::Exact::at([5 * MM, 5 * MM])));
}

#[test]
fn a_linked_arc_whose_end_rounds_onto_its_centre_is_refused() {
    // A quarter arc of radius one step about (1, 0), from (2, 0) to (1, 1), turned an eighth of a
    // turn: its centre goes to (0.71, 0.71) and its start to (1.41, 1.41), both the step (1, 1).
    let tiny = Item::new(
        Of::ELEMENT,
        Arc::new(
            st(1, 0),
            Length::from_steps(1),
            st(2, 0),
            st(1, 1),
            Sweep::Anticlockwise,
        )
        .unwrap(),
    );
    let link = Link {
        id: "site".to_owned(),
        turn: degrees(45),
        by: st(0, 0),
    };
    assert_eq!(tiny.in_link(&link).unwrap_err(), SnapError::OffCircle);
}
