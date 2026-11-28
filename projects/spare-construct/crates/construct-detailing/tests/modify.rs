//! A detail item under the modify tools' motions: moved, turned by any angle and mirrored with the
//! exact rule every element takes, each point moved once. Each item reads back from the record the
//! motion writes, a region keeps its area exactly, an arc keeps running anticlockwise from its
//! start through a mirror, and a component is turned and moved but not mirrored.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_detailing::{
    BuiltIn, Curve, DetailComponent, DetailLine, DetailRepeat, Fill, Library, Region, SpotSlope,
    StyleRef, is_item, moved,
};
use construct_grids::Point;
use construct_modify::{Motion, Turn};
use construct_params::{Angle, Length};
use construct_styles::Colour;
use kit_core::Id;

fn id(text: &str) -> Id {
    Id::parse(text).unwrap()
}

fn mm(x: i32, y: i32) -> Point {
    Point::new(Length::from_mm(x), Length::from_mm(y))
}

/// Whole degrees, in the angle unit (9,000,000 to a degree).
fn deg(degrees: i64) -> Angle {
    Angle::from_units(degrees * 9_000_000)
}

fn steps(x: i64, y: i64) -> [i64; 2] {
    [x * 6400, y * 6400]
}

fn at(p: Point) -> [i64; 2] {
    [p.x.steps(), p.y.steps()]
}

fn line(curve: Curve) -> construct_model::element::Element {
    DetailLine::new(id("l"), id("v"), StyleRef::Built(BuiltIn::Standard), curve).to_record(&id("d"))
}

fn region(outline: Vec<Point>) -> construct_model::element::Element {
    let fill = Fill::Pattern {
        pattern: "timber".to_owned(),
        colour: Colour(1, 2, 3),
    };
    Region::new(id("r"), id("v"), fill, None, outline)
        .unwrap()
        .to_record(&id("d"))
}

#[test]
fn a_line_moves_by_the_displacement_and_reads_back() {
    let record = line(Curve::straight(mm(0, 0), mm(3000, 0)).unwrap());
    let by = Motion::by(steps(1000, 2000));
    let after = moved(&record, &by).unwrap();
    let read = DetailLine::from_record(&after).unwrap();
    let Curve::Straight { start, end } = *read.curve() else {
        panic!("still straight");
    };
    assert_eq!((at(start), at(end)), (steps(1000, 2000), steps(4000, 2000)));
    assert_eq!(read.view(), &id("v"));
    assert_eq!(read.style(), &StyleRef::Built(BuiltIn::Standard));
}

#[test]
fn a_quarter_turn_is_exact_and_any_other_angle_is_rounded_once_per_point() {
    let record = line(Curve::straight(mm(1000, 0), mm(3000, 0)).unwrap());
    let quarter = Motion::turn_about(steps(0, 0), &Turn::quarters(1));
    let read = DetailLine::from_record(&moved(&record, &quarter).unwrap()).unwrap();
    let Curve::Straight { start, end } = *read.curve() else {
        panic!("straight");
    };
    assert_eq!((at(start), at(end)), (steps(0, 1000), steps(0, 3000)));
    // Thirty degrees: (3000, 0) goes to (2598.076..., 1500), each coordinate the nearest step.
    let thirty = Motion::turn_about(steps(0, 0), &Turn::of_angle(deg(30)));
    let read = DetailLine::from_record(&moved(&record, &thirty).unwrap()).unwrap();
    let Curve::Straight { end, .. } = *read.curve() else {
        panic!("straight");
    };
    assert_eq!(end.y.steps(), 1500 * 6400);
    // 3000 cos 30 = 2598.0762113533..., in steps 16627687.7...: the nearest step is 16627688.
    assert_eq!(end.x.steps(), 16_627_688);
}

#[test]
fn a_mirror_keeps_an_arc_running_anticlockwise_from_its_start() {
    let record = line(Curve::arc(mm(0, 0), mm(1000, 0), mm(0, 1000)).unwrap());
    // About the x axis: the start stays, the end goes to (0, -1000); anticlockwise from the
    // mirrored end to the mirrored start is what it was, so the two swap.
    let about_x = Motion::mirror(steps(0, 0), steps(1000, 0)).unwrap();
    let read = DetailLine::from_record(&moved(&record, &about_x).unwrap()).unwrap();
    let Curve::Arc { centre, start, end } = *read.curve() else {
        panic!("still an arc");
    };
    assert_eq!(
        (at(centre), at(start), at(end)),
        (steps(0, 0), steps(0, -1000), steps(1000, 0))
    );
}

#[test]
fn a_region_keeps_its_area_exactly_through_a_turn_and_a_mirror() {
    let record = region(vec![
        mm(0, 0),
        mm(4000, 0),
        mm(4000, 2000),
        mm(2000, 2000),
        mm(2000, 4000),
        mm(0, 4000),
    ]);
    let area = Region::from_record(&record).unwrap().area().unwrap();
    for motion in [
        Motion::by(steps(-500, 700)),
        Motion::turn_about(steps(100, 100), &Turn::quarters(3)),
        Motion::mirror(steps(0, 0), steps(0, 1000)).unwrap(),
        Motion::mirror(steps(0, 0), steps(1000, 1000)).unwrap(),
    ] {
        let after = Region::from_record(&moved(&record, &motion).unwrap()).unwrap();
        assert_eq!(after.area().unwrap(), area);
        assert_eq!(after.outline().len(), 6);
        assert_eq!(after.fill(), Region::from_record(&record).unwrap().fill());
    }
}

#[test]
fn a_component_and_a_repeat_turn_with_the_selection_and_are_not_mirrored() {
    let library = Library::built_in().unwrap();
    let key = library.all()[0].key().to_owned();
    let placed = DetailComponent::new(id("c"), id("v"), &library, &key, mm(1000, 0), deg(30))
        .unwrap()
        .to_record(&id("d"));
    let quarter = Motion::turn_about(steps(0, 0), &Turn::quarters(1));
    let after = DetailComponent::from_record(&moved(&placed, &quarter).unwrap(), &library).unwrap();
    assert_eq!(at(after.position()), steps(0, 1000));
    assert_eq!(after.rotation(), deg(120));
    let repeat = DetailRepeat::new(
        id("p"),
        id("v"),
        &library,
        &key,
        (mm(0, 0), mm(3000, 0)),
        Length::from_mm(600),
        deg(0),
    )
    .unwrap()
    .to_record(&id("d"));
    let after = DetailRepeat::from_record(&moved(&repeat, &quarter).unwrap(), &library).unwrap();
    assert_eq!(
        (at(after.line().0), at(after.line().1)),
        (steps(0, 0), steps(0, 3000))
    );
    assert_eq!(after.rotation(), deg(90));
    let mirror = Motion::mirror(steps(0, 0), steps(0, 1000)).unwrap();
    for record in [&placed, &repeat] {
        let why = moved(record, &mirror).unwrap_err();
        assert!(why.contains("is a detail component"), "{why}");
    }
}

#[test]
fn a_spot_slope_moves_its_point_and_keeps_its_face() {
    let slope = SpotSlope::new(id("s"), id("v"), id("roof"), mm(1000, 1000)).unwrap();
    let record = slope.to_record(&id("d"));
    let by = Motion::by(steps(500, -250));
    let after = SpotSlope::from_record(&moved(&record, &by).unwrap()).unwrap();
    assert_eq!(at(after.at()), steps(1500, 750));
    assert_eq!(after.face(), &id("roof"));
}

#[test]
fn only_an_item_is_moved_and_a_line_style_is_not_one() {
    let line = line(Curve::straight(mm(0, 0), mm(1000, 0)).unwrap());
    assert!(is_item(&line));
    let mut other = line.clone();
    other.kind = "detail.linestyle".to_owned();
    assert!(!is_item(&other));
    assert!(moved(&other, &Motion::by(steps(1, 1))).is_err());
}
