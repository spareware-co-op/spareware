//! Items are checked where they are made: in range, not empty, arcs on their circles.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, mm, st};
use construct_grids::{LIMIT, Point};
use construct_params::Length;
use construct_snap::{END_TOLERANCE, Item, Of, Shape, SnapError};

fn arc(centre: Point, radius: i64, start: Point, end: Point) -> Result<Item, SnapError> {
    Item::new(
        Of::Element,
        Shape::Arc {
            centre,
            radius: Length::from_steps(radius),
            start,
            end,
        },
    )
}

fn circle(centre: Point, radius: i64) -> Result<Item, SnapError> {
    Item::new(
        Of::Element,
        Shape::Circle {
            centre,
            radius: Length::from_steps(radius),
        },
    )
}

#[test]
fn an_item_keeps_what_it_was_made_of() {
    let shape = Shape::Segment {
        from: mm(0, 0),
        to: mm(1, 0),
    };
    let item = Item::new(Of::Level, shape).unwrap();
    assert_eq!(item.of(), Of::Level);
    assert_eq!(item.shape(), shape);
}

#[test]
fn points_past_the_limit_are_refused() {
    let edge = LIMIT.steps();
    assert!(Item::new(Of::Element, Shape::Point(st(edge, -edge))).is_ok());
    for bad in [
        st(edge + 1, 0),
        st(0, edge + 1),
        st(-edge - 1, 0),
        st(0, -edge - 1),
    ] {
        assert_eq!(
            Item::new(Of::Element, Shape::Point(bad)),
            Err(SnapError::OutOfRange)
        );
        let segment = Shape::Segment {
            from: mm(0, 0),
            to: bad,
        };
        assert_eq!(Item::new(Of::Element, segment), Err(SnapError::OutOfRange));
        let segment = Shape::Segment {
            from: bad,
            to: mm(0, 0),
        };
        assert_eq!(Item::new(Of::Element, segment), Err(SnapError::OutOfRange));
    }
}

#[test]
fn a_segment_needs_two_points() {
    let shape = Shape::Segment {
        from: mm(5, 5),
        to: mm(5, 5),
    };
    assert_eq!(Item::new(Of::Grid, shape), Err(SnapError::ZeroLength));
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
    let t = END_TOLERANCE.steps();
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
        SnapError::Increments("a ladder is empty"),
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
            "the increments are not usable: a ladder is empty",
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
