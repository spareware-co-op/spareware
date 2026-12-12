//! The ground in a DXF or DWG drawing's layers (src/drawing.rs).
//!
//! The drawings are built here, in cadkit's model, and one goes through cadkit's DXF writer and back
//! through [`open`]; no project's drawing is in the repository.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use cadkit_core::{Attribute, Document, Entity, EntityKind, LengthUnit, Point3, Value, Vec3};
use construct_dimensions::SurveyPoint;
use construct_params::Length;
use construct_site::{Point, SitePoint};
use construct_survey::drawing::{open, read, unit_of};
use construct_survey::{LandPoint, Numbering, Shot, Skipped, SurveyError, Unit, number, place};
use std::f64::consts::FRAC_PI_2;

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(x, y, z)
}

fn mm(mm: i64) -> Length {
    Length::from_steps(mm * 6_400)
}

/// A point on the land, in millimetres.
fn land(east: i64, north: i64, elevation: i64) -> LandPoint {
    LandPoint {
        east: mm(east),
        north: mm(north),
        elevation: mm(elevation),
    }
}

fn shot(east: i64, north: i64, elevation: i64, line: usize) -> Shot {
    Shot {
        at: land(east, north, elevation),
        line,
    }
}

fn skip(line: usize, why: &str) -> Skipped {
    Skipped {
        line,
        why: why.to_owned(),
    }
}

fn document(unit: LengthUnit, entities: Vec<Entity>) -> Document {
    let mut document = Document::new();
    document.units.unit = unit;
    document.model_space_mut().entities = entities;
    document
}

fn face(points: Vec<Point3>, filled: bool) -> Entity {
    Entity::new(EntityKind::Face { points, filled })
}

fn attribute(tag: &str, text: &str, position: Option<Point3>) -> Attribute {
    let mut attribute = Attribute::default();
    tag.clone_into(&mut attribute.tag);
    attribute.value = Value::Text(text.to_owned());
    attribute.position = position;
    attribute
}

const NOT_A_LENGTH: &str = "a coordinate of it is not a number, or is past what a length holds";

/// Every layer is a group of what gives points on it: points, lines and polylines with their
/// breaklines, faces and meshes (a point they share given once), block insertion points, and levels
/// written as text or in each attribute tag of a block; the rest is passed over.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one drawing of every kind that gives points, checked group by group"
)]
fn a_drawing_s_layers_are_groups_of_its_points_and_lines() {
    let mut spot = Entity::insert("SPOT", at(40.0, 40.0, 9.5)).on_layer("Survey");
    spot.attributes = vec![
        attribute("RL", "12.5", None),
        attribute("NO", "17", Some(at(41.0, 40.0, 0.0))),
        attribute("CODE", "GND", None),
    ];
    let drawing = document(
        LengthUnit::Meter,
        vec![
            Entity::point(at(1.0, 2.0, 3.0)).on_layer("Spot"),
            Entity::line(at(0.0, 0.0, 10.0), at(5.0, 0.0, 11.0)).on_layer("Kerb"),
            Entity::polyline(
                [at(5.0, 0.0, 11.0), at(5.0, 5.0, 12.0), at(0.0, 5.0, 13.0)],
                true,
            )
            .on_layer("Kerb"),
            face(
                vec![at(0.0, 0.0, 1.0), at(10.0, 0.0, 2.0), at(0.0, 10.0, 3.0)],
                false,
            )
            .on_layer("TIN"),
            face(
                vec![at(10.0, 0.0, 2.0), at(0.0, 10.0, 3.0), at(10.0, 10.0, 4.0)],
                false,
            )
            .on_layer("TIN"),
            face(
                vec![
                    at(50.0, 50.0, 0.0),
                    at(51.0, 50.0, 0.0),
                    at(50.0, 51.0, 0.0),
                ],
                true,
            )
            .on_layer("TIN"),
            Entity::new(EntityKind::Mesh {
                vertices: vec![at(20.0, 0.0, 5.0), at(21.0, 0.0, 6.0), at(20.0, 0.0, 5.0)],
                faces: vec![vec![0, 1, 2]],
            })
            .on_layer("Mesh"),
            spot,
            Entity::text(at(30.0, 30.0, 0.0), 1.0, "12.345").on_layer("Levels"),
            Entity::mtext(at(31.0, 30.0, 0.0), 1.0, "7").on_layer("Levels"),
            Entity::text(at(32.0, 30.0, 0.0), 1.0, "RL 3").on_layer("Levels"),
            Entity::point(at(9.0, 9.0, 9.0)),
            Entity::new(EntityKind::Leader {
                vertices: vec![at(0.0, 0.0, 0.0), at(1.0, 1.0, 0.0)],
                arrowhead: true,
            })
            .on_layer("Notes"),
            Entity::arc(at(100.0, 0.0, 2.0), 10.0, 0.0, FRAC_PI_2).on_layer("Edge"),
            Entity::circle(at(200.0, 0.0, 1.0), 2.0).on_layer("Edge"),
        ],
    );
    let survey = read(&drawing, None, Unit::Metre).unwrap();
    assert_eq!(survey.numbering(), Numbering::Entities);
    assert_eq!(survey.skipped(), []);
    let names: Vec<&str> = survey.groups().iter().map(|g| g.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "0",
            "Edge",
            "Kerb",
            "Levels: levels",
            "Mesh",
            "Spot",
            "Survey: attribute NO",
            "Survey: attribute RL",
            "Survey: blocks",
            "TIN"
        ]
    );
    let group = |name: &str| survey.group(name).unwrap();
    assert_eq!(group("Spot").points, [shot(1_000, 2_000, 3_000, 1)]);
    let kerb = group("Kerb");
    assert_eq!(
        kerb.points,
        [
            shot(0, 0, 10_000, 2),
            shot(5_000, 0, 11_000, 2),
            shot(5_000, 5_000, 12_000, 3),
            shot(0, 5_000, 13_000, 3)
        ]
    );
    assert_eq!(
        kerb.lines,
        [
            vec![land(0, 0, 10_000), land(5_000, 0, 11_000)],
            vec![
                land(5_000, 0, 11_000),
                land(5_000, 5_000, 12_000),
                land(0, 5_000, 13_000),
                land(5_000, 0, 11_000)
            ]
        ]
    );
    let tin = group("TIN");
    assert_eq!(
        tin.points,
        [
            shot(0, 0, 1_000, 4),
            shot(10_000, 0, 2_000, 4),
            shot(0, 10_000, 3_000, 4),
            shot(10_000, 10_000, 4_000, 5)
        ]
    );
    assert_eq!(
        tin.lines,
        [] as [std::vec::Vec<construct_survey::LandPoint>; 0]
    );
    assert_eq!(
        group("Mesh").points,
        [shot(20_000, 0, 5_000, 7), shot(21_000, 0, 6_000, 7)]
    );
    assert_eq!(
        group("Survey: blocks").points,
        [shot(40_000, 40_000, 9_500, 8)]
    );
    assert_eq!(
        group("Survey: attribute RL").points,
        [shot(40_000, 40_000, 12_500, 8)]
    );
    assert_eq!(
        group("Survey: attribute NO").points,
        [shot(41_000, 40_000, 17_000, 8)]
    );
    assert_eq!(
        group("Levels: levels").points,
        [
            shot(30_000, 30_000, 12_345, 9),
            shot(31_000, 30_000, 7_000, 10)
        ]
    );
    assert_eq!(group("0").points, [shot(9_000, 9_000, 9_000, 12)]);
    let edge = group("Edge");
    assert_eq!(edge.points.len(), 19 + 32);
    assert_eq!(edge.lines.len(), 2);
    assert_eq!(edge.lines[0].len(), 19);
    assert_eq!(edge.lines[0][0], land(110_000, 0, 2_000));
    assert_eq!(edge.lines[0][18], land(100_000, 10_000, 2_000));
    assert_eq!(edge.lines[1].len(), 33);
    assert_eq!(edge.lines[1][0], edge.lines[1][32]);
    assert_eq!(edge.points[19], shot(202_000, 0, 1_000, 15));
}

/// A line's ends at one place, a polyline's vertex repeated, give one point and no breakline; a
/// closed polyline of two points is not doubled back, and one already closed is not closed again.
#[test]
fn a_breakline_leaves_out_repeated_points() {
    let drawing = document(
        LengthUnit::Meter,
        vec![
            Entity::line(at(1.0, 1.0, 1.0), at(1.0, 1.0, 1.0)).on_layer("A"),
            Entity::polyline(
                [at(0.0, 0.0, 0.0), at(0.0, 0.0, 0.0), at(2.0, 0.0, 0.0)],
                true,
            )
            .on_layer("B"),
            Entity::polyline(
                [
                    at(0.0, 5.0, 0.0),
                    at(1.0, 5.0, 0.0),
                    at(1.0, 6.0, 0.0),
                    at(0.0, 5.0, 0.0),
                ],
                true,
            )
            .on_layer("C"),
        ],
    );
    let survey = read(&drawing, None, Unit::Metre).unwrap();
    let a = survey.group("A").unwrap();
    assert_eq!(a.points, [shot(1_000, 1_000, 1_000, 1)]);
    assert_eq!(
        a.lines,
        [] as [std::vec::Vec<construct_survey::LandPoint>; 0]
    );
    let b = survey.group("B").unwrap();
    assert_eq!(b.lines, [vec![land(0, 0, 0), land(2_000, 0, 0)]]);
    let c = survey.group("C").unwrap();
    assert_eq!(c.points.len(), 3);
    assert_eq!(
        c.lines,
        [vec![
            land(0, 5_000, 0),
            land(1_000, 5_000, 0),
            land(1_000, 6_000, 0),
            land(0, 5_000, 0)
        ]]
    );
}

/// The drawing's unit is the one its header names, any of the seven, unless the person names
/// another; a curve keeps to it as closely whatever its unit. A drawing naming none is refused
/// until one is named.
#[test]
fn a_drawing_s_unit_is_its_header_s_or_the_one_named() {
    let pairs = [
        (LengthUnit::Millimeter, Unit::Millimetre, 1_000.0),
        (LengthUnit::Centimeter, Unit::Centimetre, 100.0),
        (LengthUnit::Meter, Unit::Metre, 1.0),
        (LengthUnit::Kilometer, Unit::Kilometre, 0.001),
        (LengthUnit::Inch, Unit::Inch, 1.0 / 0.0254),
        (LengthUnit::Foot, Unit::Foot, 1.0 / 0.3048),
        (
            LengthUnit::UsSurveyFoot,
            Unit::SurveyFoot,
            3_937.0 / 1_200.0,
        ),
        (LengthUnit::Mile, Unit::Mile, 1.0 / 1_609.344),
    ];
    for (header, unit, per_metre) in pairs {
        let drawing = document(
            header,
            vec![
                Entity::point(at(2.5, 0.0, 0.0)).on_layer("P"),
                Entity::arc(at(0.0, 0.0, 0.0), 10.0 * per_metre, 0.0, FRAC_PI_2).on_layer("Arc"),
            ],
        );
        assert_eq!(unit_of(&drawing), Some(unit));
        let survey = read(&drawing, None, Unit::Metre).unwrap();
        let east = survey.group("P").unwrap().points[0].at.east;
        assert_eq!(Some(east), number::read("2.5", unit), "{unit:?}");
        assert_eq!(survey.group("Arc").unwrap().points.len(), 19, "{unit:?}");
        // The person's unit over the header's.
        let named = read(&drawing, Some(Unit::Kilometre), Unit::Metre).unwrap();
        let east = named.group("P").unwrap().points[0].at.east;
        assert_eq!(Some(east), number::read("2.5", Unit::Kilometre));
    }
    for header in [LengthUnit::Unitless, LengthUnit::Yard, LengthUnit::Custom] {
        let drawing = document(header, vec![Entity::point(at(2.5, 0.0, 0.0))]);
        assert_eq!(unit_of(&drawing), None);
        let refused = read(&drawing, None, Unit::Metre).unwrap_err();
        assert_eq!(refused, SurveyError::NoDrawingUnit);
        assert_eq!(
            refused.to_string(),
            "the drawing does not say what unit it is drawn in: name it (mm, cm, m, km, in, ft, \
             usft or mi)"
        );
        let named = read(&drawing, Some(Unit::Foot), Unit::Metre).unwrap();
        assert_eq!(named.groups()[0].points[0].at.east, mm(762));
    }
}

/// Levels written as text are read in the unit they are written in, which need not be the
/// drawing's: a drawing in millimetres with its levels in metres.
#[test]
fn levels_are_read_in_their_own_unit() {
    let mut spot = Entity::insert("SPOT", at(3_000.0, 0.0, 0.0)).on_layer("S");
    spot.attributes = vec![attribute("RL", "4.5", None)];
    let drawing = document(
        LengthUnit::Millimeter,
        vec![
            Entity::text(at(1_000.0, 2_000.0, 0.0), 1.0, "12.345").on_layer("L"),
            spot,
        ],
    );
    let metres = read(&drawing, None, Unit::Metre).unwrap();
    assert_eq!(
        metres.group("L: levels").unwrap().points,
        [shot(1_000, 2_000, 12_345, 1)]
    );
    assert_eq!(
        metres.group("S: attribute RL").unwrap().points,
        [shot(3_000, 0, 4_500, 2)]
    );
    let millimetres = read(&drawing, None, Unit::Millimetre).unwrap();
    assert_eq!(
        millimetres.group("L: levels").unwrap().points[0]
            .at
            .elevation,
        Length::from_steps(79_008)
    );
}

/// An entity with a coordinate that is not a length, a plane of no direction, or a spline with
/// nothing to follow is skipped, with why, giving none of its points; a text that is not a number
/// is not looked at.
#[test]
fn an_entity_that_cannot_be_read_is_skipped_with_why() {
    let mut spot = Entity::insert("SPOT", at(5.0, 5.0, 5.0)).on_layer("B");
    spot.attributes = vec![attribute("RL", "12", Some(at(f64::NAN, 0.0, 0.0)))];
    let drawing = document(
        LengthUnit::Meter,
        vec![
            Entity::point(at(f64::NAN, 0.0, 0.0)).on_layer("A"),
            Entity::polyline(
                [at(0.0, 0.0, 0.0), at(1.0, 0.0, 0.0), at(2.0, f64::NAN, 0.0)],
                false,
            )
            .on_layer("A"),
            Entity::new(EntityKind::Arc {
                center: at(0.0, 0.0, 0.0),
                radius: 1.0,
                start_angle: 0.0,
                end_angle: 1.0,
                normal: Vec3::new(0.0, 0.0, 0.0),
            })
            .on_layer("A"),
            Entity::new(EntityKind::Spline {
                degree: 3,
                knots: vec![],
                control_points: vec![],
                weights: vec![],
                fit_points: vec![],
                closed: false,
            })
            .on_layer("A"),
            spot,
            Entity::point(at(1e300, 0.0, 0.0)).on_layer("A"),
            Entity::text(at(f64::NAN, 0.0, 0.0), 1.0, "12").on_layer("A"),
            Entity::text(at(f64::NAN, 0.0, 0.0), 1.0, "abc").on_layer("A"),
            Entity::point(at(3.0, 3.0, 3.0)).on_layer("A"),
            face(
                vec![
                    at(0.0, 0.0, 0.0),
                    at(1.0, 0.0, 0.0),
                    at(0.0, f64::INFINITY, 0.0),
                ],
                false,
            )
            .on_layer("A"),
        ],
    );
    let survey = read(&drawing, None, Unit::Metre).unwrap();
    let names: Vec<&str> = survey.groups().iter().map(|g| g.name.as_str()).collect();
    assert_eq!(names, ["A"]);
    assert_eq!(survey.groups()[0].points, [shot(3_000, 3_000, 3_000, 9)]);
    assert_eq!(
        survey.groups()[0].lines,
        [] as [std::vec::Vec<construct_survey::LandPoint>; 0]
    );
    assert_eq!(
        survey.skipped(),
        [
            skip(1, NOT_A_LENGTH),
            skip(2, NOT_A_LENGTH),
            skip(3, "the plane it is drawn on has no direction"),
            skip(
                4,
                "it is a spline with neither control points and knots nor fit points"
            ),
            skip(5, NOT_A_LENGTH),
            skip(6, NOT_A_LENGTH),
            skip(7, NOT_A_LENGTH),
            skip(10, NOT_A_LENGTH),
        ]
    );
    // Nothing that gives a point: refused.
    let words = document(
        LengthUnit::Meter,
        vec![Entity::text(at(0.0, 0.0, 0.0), 1.0, "abc")],
    );
    assert_eq!(read(&words, None, Unit::Metre), Err(SurveyError::NoPoints));
    let mut empty = Document::new();
    empty.units.unit = LengthUnit::Meter;
    assert_eq!(read(&empty, None, Unit::Metre), Err(SurveyError::NoPoints));
}

/// A DXF drawing written by cadkit's own writer opens to the drawing it was, unit and all; a file
/// that is neither DXF nor DWG is refused, and one that starts as a DWG and is not one is refused in
/// the reader's words.
#[test]
fn a_dxf_drawing_opens_and_a_file_that_is_not_one_is_refused() {
    let drawing = document(
        LengthUnit::Meter,
        vec![
            Entity::point(at(1_757_000.5, 5_920_000.25, 12.75)).on_layer("Spot"),
            Entity::line(
                at(1_757_001.0, 5_920_000.0, 10.0),
                at(1_757_002.0, 5_920_001.0, 11.0),
            )
            .on_layer("Kerb"),
            face(
                vec![
                    at(1_757_000.0, 5_920_000.0, 1.0),
                    at(1_757_010.0, 5_920_000.0, 2.0),
                    at(1_757_000.0, 5_920_010.0, 3.0),
                ],
                false,
            )
            .on_layer("TIN"),
        ],
    );
    let bytes = cadkit_dxf::write_bytes(&drawing, &cadkit_dxf::WriteOptions::default()).unwrap();
    let opened = open(&bytes).unwrap();
    assert_eq!(unit_of(&opened), Some(Unit::Metre));
    let read_back = read(&opened, None, Unit::Metre).unwrap();
    assert_eq!(
        read_back.groups(),
        read(&drawing, None, Unit::Metre).unwrap().groups()
    );
    assert_eq!(
        read_back.group("Spot").unwrap().points,
        [shot(1_757_000_500, 5_920_000_250, 12_750, 1)]
    );
    for not in [&b"E,N,Z\n1,2,3\n"[..], b"", b"<LandXML/>"] {
        let refused = open(not).unwrap_err();
        assert_eq!(refused, SurveyError::NotDrawing);
        assert_eq!(refused.to_string(), "the file is not a DXF or DWG drawing");
    }
    let mut broken = b"AC1032".to_vec();
    broken.extend([0_u8; 64]);
    let refused = open(&broken).unwrap_err();
    assert!(
        matches!(refused, SurveyError::Drawing { .. }),
        "{refused:?}"
    );
    assert!(
        refused
            .to_string()
            .starts_with("the drawing cannot be read: "),
        "{refused}"
    );
}

/// Placed, a drawing's skipped points name entities: the same point in two layers is one point,
/// a point where another entity's stands at another elevation names that entity, and two of one
/// entity's points at one place say so.
#[test]
fn a_drawing_s_points_placed_name_its_entities() {
    let drawing = document(
        LengthUnit::Meter,
        vec![
            Entity::point(at(0.0, 0.0, 1.0)).on_layer("A"),
            Entity::point(at(0.0, 0.0, 1.0)).on_layer("B"),
            Entity::point(at(0.0, 0.0, 2.0)).on_layer("B"),
            face(
                vec![at(5.0, 5.0, 1.0), at(5.0, 5.0, 2.0), at(6.0, 5.0, 1.0)],
                false,
            )
            .on_layer("C"),
        ],
    );
    let survey = read(&drawing, None, Unit::Metre).unwrap();
    let placed = place(&survey, &["A", "B", "C"], &SurveyPoint::origin()).unwrap();
    let site = |x: i64, y: i64, elevation: i64| SitePoint {
        at: Point {
            x: x * 6_400,
            y: y * 6_400,
        },
        elevation: mm(elevation),
    };
    assert_eq!(
        placed.points.points(),
        [
            site(0, 0, 1_000),
            site(5_000, 5_000, 1_000),
            site(6_000, 5_000, 1_000)
        ]
    );
    assert_eq!(
        placed.skipped,
        [
            skip(3, "its point stands where the point of entity 1 does"),
            skip(
                4,
                "another of its points stands at the same place, at another elevation"
            ),
        ]
    );
}

/// An ellipse in a drawing is points round it within 10 mm, the first at the end of its major
/// axis.
#[test]
fn a_drawing_s_ellipse_is_points_round_it() {
    let drawing = document(
        LengthUnit::Meter,
        vec![
            Entity::new(EntityKind::Ellipse {
                center: at(0.0, 0.0, 0.0),
                major_axis: Vec3::new(10.0, 0.0, 0.0),
                ratio: 0.5,
                start_param: 0.0,
                end_param: std::f64::consts::TAU,
                normal: Vec3::new(0.0, 0.0, 1.0),
            })
            .on_layer("E"),
        ],
    );
    let survey = read(&drawing, None, Unit::Metre).unwrap();
    let group = survey.group("E").unwrap();
    // A whole turn 10 m from its centre within 10 mm: 71 segments, the first point not repeated.
    assert_eq!(group.points.len(), 71);
    assert_eq!(group.points[0].at, land(10_000, 0, 0));
}
