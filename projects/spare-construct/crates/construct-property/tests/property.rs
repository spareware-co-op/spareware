//! Property lines: bearings read and written, a surveyor's table worked into corners, sketched
//! sides, their area and misclosure, every refusal, and the record in its one spelling.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::cast_precision_loss,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_params::{Area, Length};

/// The grid's reach, in steps.
const LIMIT: i64 = construct_grids::LIMIT.steps();
use construct_property::{
    Arc, Bearing, Form, MOST_LENGTH, MOST_SIDES, Point, PropertyError, PropertyLine, Row, Side,
    Turn, property_of, property_recipe, property_record,
};
use kit_core::Id;
use serde_json::json;

/// Grid steps in a millimetre.
const MM: i64 = 6_400;
/// Angle units in a degree, a minute and a second.
const DEG: i64 = 9_000_000;
const MIN: i64 = 150_000;
const SEC: i64 = 2_500;

fn m(metres: i64) -> Length {
    Length::from_steps(metres * 1000 * MM)
}

fn at(x_m: i64, y_m: i64) -> Point {
    Point {
        x: x_m * 1000 * MM,
        y: y_m * 1000 * MM,
    }
}

fn bearing(text: &str) -> Bearing {
    Bearing::parse(text).unwrap()
}

fn row(distance_m: i64, b: &str) -> Row {
    Row {
        distance: m(distance_m),
        bearing: bearing(b),
        arc: None,
    }
}

fn line(to: Point) -> Side {
    Side { to, arc: None }
}

fn arc(to: Point, radius_m: i64, turn: Turn, large: bool) -> Side {
    Side {
        to,
        arc: Some(Arc {
            radius: m(radius_m),
            turn,
            large,
        }),
    }
}

fn square_metres(area: Area) -> f64 {
    area.half_square_steps() as f64 / 2.0 / (MM * MM) as f64 / 1e6
}

#[test]
fn a_bearing_reads_in_the_quadrant_form_and_as_an_azimuth() {
    let units = |text: &str| bearing(text).units();
    assert_eq!(units("N45° 30' 15\"E"), 45 * DEG + 30 * MIN + 15 * SEC);
    assert_eq!(units("N 45°30'15\" E"), 45 * DEG + 30 * MIN + 15 * SEC);
    assert_eq!(units("n45-30-15e"), 45 * DEG + 30 * MIN + 15 * SEC);
    assert_eq!(units("S 12°30' E"), 180 * DEG - 12 * DEG - 30 * MIN);
    assert_eq!(units("S12-30W"), 180 * DEG + 12 * DEG + 30 * MIN);
    assert_eq!(units("N 10 W"), 350 * DEG);
    assert_eq!(units("N 0 E"), 0);
    assert_eq!(units("N 0 W"), 0);
    assert_eq!(units("S 90 W"), 270 * DEG);
    assert_eq!(units("123.5"), 123 * DEG + DEG / 2);
    assert_eq!(units("123°30′"), 123 * DEG + 30 * MIN);
    assert_eq!(units("12d 0' 0.25\""), 12 * DEG + SEC / 4);
    assert_eq!(units("0.000001"), 9);
    assert_eq!(units("  N45E  "), 45 * DEG);
}

#[test]
fn a_bearing_that_does_not_read_says_why() {
    let why = |text: &str| match Bearing::parse(text) {
        Err(PropertyError::Bearing { why, .. }) => why,
        other => panic!("{text}: {other:?}"),
    };
    assert_eq!(why("N 45"), "it starts N or S, so it ends E or W");
    assert_eq!(why("45 E"), "it ends E or W, so it starts N or S");
    assert_eq!(why("N E"), "it has no angle");
    assert_eq!(why(""), "it has no angle");
    assert_eq!(why("N 91 E"), "an angle from north or south is at most 90°");
    assert_eq!(why("360"), "an azimuth is below 360°");
    assert_eq!(why("N 45 60 E"), "minutes and seconds are below 60");
    assert_eq!(why("N 45 30 60 E"), "minutes and seconds are below 60");
    assert_eq!(
        why("1 2 3 4"),
        "an angle is degrees, minutes and seconds at most"
    );
    assert_eq!(why("N 4x E"), "an angle is written in digits");
    assert_eq!(why("N 4. E"), "an angle is written in digits");
    assert_eq!(
        why("N 45.5 30 E"),
        "only the last part of an angle has decimals"
    );
    // Six digits read (and are too large an azimuth); seven do not.
    assert_eq!(why("123456"), "an azimuth is below 360°");
    assert_eq!(why("1234567"), "the angle is too large or too fine");
    assert_eq!(why("1.0000001"), "the angle is too large or too fine");
    assert_eq!(
        why("0 0 0.00001"),
        "it is finer than the 1/2,500 of a second an angle is kept to"
    );
    let words = Bearing::parse("N 91 E").unwrap_err().to_string();
    assert_eq!(
        words,
        "the bearing \"N 91 E\" does not read: an angle from north or south is at most 90°"
    );
}

#[test]
fn a_bearing_is_written_as_a_deeds_table_shows_it() {
    let text = |units: i64| Bearing::from_units(units).to_string();
    assert_eq!(text(0), "N0° 00' 00\"E");
    assert_eq!(text(45 * DEG + 30 * MIN + 15 * SEC), "N45° 30' 15\"E");
    assert_eq!(text(90 * DEG), "N90° 00' 00\"E");
    assert_eq!(text(90 * DEG + 1), "S89° 59' 59.9996\"E");
    assert_eq!(text(180 * DEG), "S0° 00' 00\"E");
    assert_eq!(text(200 * DEG + SEC / 4), "S20° 00' 00.25\"W");
    assert_eq!(text(270 * DEG), "S90° 00' 00\"W");
    assert_eq!(text(350 * DEG), "N10° 00' 00\"W");
    assert_eq!(text(-10 * DEG), "N10° 00' 00\"W");
    for units in [
        0,
        1,
        25,
        45 * DEG + 7,
        179 * DEG,
        271 * DEG + 3 * SEC,
        360 * DEG - 1,
    ] {
        let b = Bearing::from_units(units);
        assert_eq!(Bearing::parse(&b.to_string()).unwrap(), b, "{b}");
        assert_eq!(Bearing::from_stored(&b.stored()), Some(b));
    }
    assert_eq!(Bearing::from_stored("angle:3240000000"), None);
    assert_eq!(Bearing::from_stored("angle:-1"), None);
    assert_eq!(Bearing::from_stored("length:q0:5"), None);
}

#[test]
fn a_bearing_is_found_from_a_vector() {
    let of = |v: [i64; 2]| Bearing::of_vector(v).map(Bearing::units);
    assert_eq!(of([0, 5]), Some(0));
    assert_eq!(of([5, 0]), Some(90 * DEG));
    assert_eq!(of([0, -5]), Some(180 * DEG));
    assert_eq!(of([-5, 0]), Some(270 * DEG));
    assert_eq!(of([3, 3]), Some(45 * DEG));
    assert_eq!(of([0, 0]), None);
}

#[test]
fn a_table_of_rows_closed_by_a_last_side_works_out_its_corners_and_area() {
    let form = Form::Table {
        rows: vec![row(30, "N 0 E"), row(20, "N 90 E"), row(30, "S 0 E")],
        close: true,
    };
    let lot = PropertyLine::new(at(0, 0), form, vec![]).unwrap();
    assert!(lot.closed());
    assert_eq!(lot.corners(), [at(0, 0), at(0, 30), at(20, 30), at(20, 0)]);
    assert_eq!(lot.sides().len(), 4);
    assert_eq!(
        lot.area(),
        Some(Area::from_square_steps(600 * 1_000_000 * MM * MM))
    );
    let gap = lot.gap();
    assert_eq!(gap.vector, [0, 0]);
    assert_eq!(gap.distance, Length::from_steps(0));
    assert_eq!(gap.bearing, None);
    assert_eq!(gap.perimeter, m(100));
}

#[test]
fn rows_that_end_at_the_start_close_without_a_last_side_and_refuse_one() {
    let rows = vec![
        row(10, "N 90 E"),
        row(10, "N 0 E"),
        row(10, "S 90 W"),
        row(10, "S 0 E"),
    ];
    let lot = PropertyLine::new(
        at(5, 5),
        Form::Table {
            rows: rows.clone(),
            close: false,
        },
        vec![],
    )
    .unwrap();
    assert!(lot.closed());
    assert_eq!(
        lot.area(),
        Some(Area::from_square_steps(100 * 1_000_000 * MM * MM))
    );
    assert_eq!(
        PropertyLine::new(at(5, 5), Form::Table { rows, close: true }, vec![]),
        Err(PropertyError::ClosedAlready)
    );
}

#[test]
fn an_open_table_has_no_area_and_shows_its_misclosure() {
    // Three sides of a 3-4-5 triangle, each rounded on its own: the last falls short of the start.
    let lot = PropertyLine::new(
        at(0, 0),
        Form::Table {
            rows: vec![row(4, "N 90 E"), row(3, "N 0 E")],
            close: false,
        },
        vec![],
    )
    .unwrap();
    assert!(!lot.closed());
    assert_eq!(lot.area(), None);
    assert_eq!(lot.corners(), [at(0, 0), at(4, 0), at(4, 3)]);
    let gap = lot.gap();
    assert_eq!(gap.vector, [-4000 * MM, -3000 * MM]);
    assert_eq!(gap.distance, m(5));
    // atan(4/3) from south towards west, 53°07'48.36847", to the nearest 1/2,500 of a second.
    assert_eq!(gap.bearing.unwrap().to_string(), "S53° 07' 48.3684\"W");
    assert_eq!(gap.perimeter, m(7));
}

#[test]
fn a_leg_off_the_axes_is_the_nearest_step_on_every_machine() {
    let lot = PropertyLine::new(
        at(0, 0),
        Form::Table {
            rows: vec![row(10, "N 45 E"), row(10, "S 45 E")],
            close: true,
        },
        vec![],
    )
    .unwrap();
    // 10 m at 45°: 10,000 mm / sqrt 2 = 7,071.0678 mm, 45,254,833.99 steps, to the nearest step.
    assert_eq!(
        lot.corners(),
        [
            at(0, 0),
            Point {
                x: 45_254_834,
                y: 45_254_834
            },
            Point {
                x: 90_509_668,
                y: 0
            }
        ]
    );
    // Twice the triangle's area is 90,509,668 x 45,254,834 square steps: exact from its corners.
    assert_eq!(
        lot.area(),
        Some(Area::from_half_square_steps(90_509_668 * 45_254_834))
    );
}

#[test]
fn an_arc_row_takes_its_chord_and_turns_the_short_way() {
    // A half circle of radius 10 m on a 20 m chord, turning left from east to west back home.
    let lot = PropertyLine::new(
        at(0, 0),
        Form::Table {
            rows: vec![
                row(20, "N 90 E"),
                Row {
                    distance: m(20),
                    bearing: bearing("S 90 W"),
                    arc: Some((m(10), Turn::Left)),
                },
            ],
            close: false,
        },
        vec![],
    )
    .unwrap();
    assert!(lot.closed());
    let half = std::f64::consts::PI * 100.0 / 2.0;
    assert!((square_metres(lot.area().unwrap()) - half).abs() < 1e-9);
    assert_eq!(
        lot.sides()[1].arc,
        Some(Arc {
            radius: m(10),
            turn: Turn::Left,
            large: false
        })
    );
    // Its length: the straight 20 m and the half circle, 10 pi m, each the nearest step.
    let perimeter = lot.gap().perimeter.steps() as f64;
    let expected = (20_000.0 + 10_000.0 * std::f64::consts::PI) * MM as f64;
    assert!(
        (perimeter - expected).abs() <= 1.0,
        "{perimeter} {expected}"
    );
}

#[test]
fn a_half_circle_has_the_area_pi_r_squared_over_two_to_the_nearest_half_step() {
    // Radius 64,000,001 steps: pi r² = 12,867,963,911,227,655.906 half square steps, so its
    // nearest whole half step is ...656, rounded up; and radius 64,000,003, pi r² =
    // ...400.358, rounded down.
    for (radius, halves) in [
        (64_000_001_i64, 12_867_963_911_227_656_i128),
        (64_000_003, 12_867_964_715_475_400),
    ] {
        let lot = PropertyLine::new(
            Point { x: 0, y: 0 },
            Form::Sketch(vec![
                line(Point {
                    x: 2 * radius,
                    y: 0,
                }),
                Side {
                    to: Point { x: 0, y: 0 },
                    arc: Some(Arc {
                        radius: Length::from_steps(radius),
                        turn: Turn::Left,
                        large: false,
                    }),
                },
            ]),
            vec![],
        )
        .unwrap();
        assert_eq!(lot.area(), Some(Area::from_half_square_steps(halves)));
    }
}

#[test]
fn an_arc_that_turns_right_takes_its_segment_away() {
    // A 20 m square whose top side bows in by a quarter circle's segment of radius 20 m... no:
    // the top side, run west, turns right (clockwise), so it bows down into the square.
    let lot = PropertyLine::new(
        at(0, 0),
        Form::Sketch(vec![
            line(at(20, 0)),
            line(at(20, 20)),
            arc(at(0, 20), 20, Turn::Right, false),
            line(at(0, 0)),
        ]),
        vec![],
    )
    .unwrap();
    // The segment of a 20 m circle on a 20 m chord: r²(θ - sin θ)/2 with θ = 60°.
    let theta = std::f64::consts::PI / 3.0;
    let segment = 400.0 * (theta - theta.sin()) / 2.0;
    let area = square_metres(lot.area().unwrap());
    assert!((area - (400.0 - segment)).abs() < 1e-9, "{area}");
    // Turned left, it bows out and adds the same.
    let out = PropertyLine::new(
        at(0, 0),
        Form::Sketch(vec![
            line(at(20, 0)),
            line(at(20, 20)),
            arc(at(0, 20), 20, Turn::Left, false),
            line(at(0, 0)),
        ]),
        vec![],
    )
    .unwrap();
    let area = square_metres(out.area().unwrap());
    assert!((area - (400.0 + segment)).abs() < 1e-9, "{area}");
}

#[test]
fn a_long_arc_sweeps_the_rest_of_its_circle() {
    // Two corners 20 m apart on a 10 m... a 20 m chord and a 20 m radius, the long way round:
    // the circle less the short segment, both sides with the chord, run back along the chord.
    let lot = PropertyLine::new(
        at(0, 0),
        Form::Sketch(vec![line(at(20, 0)), arc(at(0, 0), 20, Turn::Right, true)]),
        vec![],
    )
    .unwrap();
    let theta = std::f64::consts::PI / 3.0;
    let short = 400.0 * (theta - theta.sin()) / 2.0;
    let circle = std::f64::consts::PI * 400.0;
    let area = square_metres(lot.area().unwrap());
    assert!((area - (circle - short)).abs() < 1e-8, "{area}");
}

#[test]
fn every_side_is_checked_in_order() {
    let new = |sides: Vec<Side>| PropertyLine::new(at(0, 0), Form::Sketch(sides), vec![]);
    assert_eq!(new(vec![]), Err(PropertyError::SideCount { count: 0 }));
    assert_eq!(
        new(vec![line(at(1, 0)); MOST_SIDES + 1]),
        Err(PropertyError::SideCount {
            count: MOST_SIDES + 1
        })
    );
    assert_eq!(
        new(vec![line(at(1, 0)), line(at(1, 0))]),
        Err(PropertyError::NoLength { side: 2 })
    );
    assert_eq!(
        new(vec![line(at(0, 0))]),
        Err(PropertyError::NoLength { side: 1 })
    );
    assert_eq!(
        new(vec![arc(at(30, 0), 10, Turn::Left, false)]),
        Err(PropertyError::RadiusShort { side: 1 })
    );
    assert_eq!(
        new(vec![Side {
            to: at(1, 0),
            arc: Some(Arc {
                radius: Length::from_steps(0),
                turn: Turn::Left,
                large: false
            })
        }]),
        Err(PropertyError::Length {
            side: 1,
            what: "radius"
        })
    );
    let far = Point { x: LIMIT + 1, y: 0 };
    assert_eq!(
        new(vec![line(at(1, 0)), line(far)]),
        Err(PropertyError::Far { corner: 2 })
    );
    assert_eq!(
        PropertyLine::new(far, Form::Sketch(vec![line(at(0, 0))]), vec![]),
        Err(PropertyError::Far { corner: 0 })
    );
    // A radius of exactly half the chord is a half circle.
    assert!(new(vec![arc(at(20, 0), 10, Turn::Left, false)]).is_ok());
}

#[test]
fn straight_sides_that_cross_touch_or_fold_back_are_refused() {
    let new = |sides: Vec<Side>| PropertyLine::new(at(0, 0), Form::Sketch(sides), vec![]);
    // A bow tie.
    assert_eq!(
        new(vec![
            line(at(10, 10)),
            line(at(10, 0)),
            line(at(0, 10)),
            line(at(0, 0))
        ]),
        Err(PropertyError::Cross {
            first: 1,
            second: 3
        })
    );
    // A side that ends on another, away from their corners.
    assert_eq!(
        new(vec![line(at(10, 0)), line(at(10, 10)), line(at(5, 0))]),
        Err(PropertyError::Cross {
            first: 1,
            second: 3
        })
    );
    // Back along the side before.
    assert_eq!(
        new(vec![line(at(10, 0)), line(at(5, 0))]),
        Err(PropertyError::FoldsBack { side: 2 })
    );
    // Along the same line, on: allowed (a corner on a straight boundary).
    assert!(new(vec![line(at(10, 0)), line(at(20, 0))]).is_ok());
    // A closed line whose last side runs back over its first.
    assert_eq!(
        new(vec![
            line(at(10, 0)),
            line(at(10, 10)),
            line(at(5, 0)),
            line(at(0, 0))
        ]),
        Err(PropertyError::Cross {
            first: 1,
            second: 3
        })
    );
    assert_eq!(
        new(vec![line(at(10, 0)), line(at(0, 0))]),
        Err(PropertyError::FoldsBack { side: 2 })
    );
    // The last side runs back over the first from the start: found before it crosses side 2.
    assert_eq!(
        new(vec![
            line(at(10, 0)),
            line(at(10, 10)),
            line(at(20, 0)),
            line(at(0, 0))
        ]),
        Err(PropertyError::FoldsBack { side: 1 })
    );
    // Closed, the first side folding back over the last at the start.
    assert_eq!(
        new(vec![
            line(at(-5, 0)),
            line(at(-5, 5)),
            line(at(-10, 0)),
            line(at(0, 0))
        ]),
        Err(PropertyError::FoldsBack { side: 1 })
    );
    // A square: no crossing.
    assert!(
        new(vec![
            line(at(10, 0)),
            line(at(10, 10)),
            line(at(0, 10)),
            line(at(0, 0))
        ])
        .is_ok()
    );
    // An arc is not yet checked against the others.
    assert!(new(vec![line(at(10, 0)), arc(at(0, 0), 5, Turn::Left, false)]).is_ok());
}

#[test]
fn a_table_checks_each_row() {
    let new =
        |rows: Vec<Row>| PropertyLine::new(at(0, 0), Form::Table { rows, close: false }, vec![]);
    assert_eq!(new(vec![]), Err(PropertyError::SideCount { count: 0 }));
    assert_eq!(
        new(vec![row(0, "N 0 E")]),
        Err(PropertyError::Length {
            side: 1,
            what: "distance"
        })
    );
    assert_eq!(
        new(vec![Row {
            distance: Length::from_steps(MOST_LENGTH.steps() + 1),
            bearing: bearing("N 0 E"),
            arc: None
        }]),
        Err(PropertyError::Length {
            side: 1,
            what: "distance"
        })
    );
    assert_eq!(
        new(vec![
            row(1, "N 0 E"),
            Row {
                distance: m(20),
                bearing: bearing("N 0 E"),
                arc: Some((m(9), Turn::Right))
            }
        ]),
        Err(PropertyError::RadiusShort { side: 2 })
    );
    assert_eq!(
        new(vec![Row {
            distance: m(20),
            bearing: bearing("N 0 E"),
            arc: Some((Length::from_steps(-1), Turn::Right))
        }]),
        Err(PropertyError::Length {
            side: 1,
            what: "radius"
        })
    );
    let rows = vec![row(1, "N 0 E"); MOST_SIDES];
    assert_eq!(
        PropertyLine::new(at(0, 0), Form::Table { rows, close: true }, vec![]),
        Err(PropertyError::SideCount {
            count: MOST_SIDES + 1
        })
    );
    // The last row may reach past the grid's reach.
    let far = PropertyLine::new(
        Point { x: LIMIT - 1, y: 0 },
        Form::Table {
            rows: vec![row(1, "N 90 E")],
            close: false,
        },
        vec![],
    );
    assert_eq!(far, Err(PropertyError::Far { corner: 1 }));
}

#[test]
fn a_half_circle_row_whose_ends_round_apart_keeps_its_arc() {
    // A chord along 45°, both ends rounded to steps: they can stand a hair further apart than the
    // radius allows, and the arc is then the half circle on them.
    let lot = PropertyLine::new(
        at(0, 0),
        Form::Table {
            rows: vec![Row {
                distance: Length::from_steps(2 * 7_000_001),
                bearing: bearing("N 45 E"),
                arc: Some((Length::from_steps(7_000_001), Turn::Left)),
            }],
            close: false,
        },
        vec![],
    )
    .unwrap();
    let side = lot.sides()[0];
    let radius = side.arc.unwrap().radius.steps();
    let c2 = i128::from(side.to.x).pow(2) + i128::from(side.to.y).pow(2);
    assert!(4 * i128::from(radius).pow(2) >= c2);
    assert!((radius - 7_000_001).abs() <= 1);
}

#[test]
fn setbacks_are_one_for_each_side_of_a_closed_line() {
    let square = || {
        Form::Sketch(vec![
            line(at(20, 0)),
            line(at(20, 30)),
            line(at(0, 30)),
            line(at(0, 0)),
        ])
    };
    let lot = PropertyLine::new(
        at(0, 0),
        square(),
        vec![m(6), m(1), m(3), Length::from_steps(0)],
    )
    .unwrap();
    assert_eq!(lot.setbacks(), [m(6), m(1), m(3), Length::from_steps(0)]);
    assert_eq!(
        PropertyLine::new(at(0, 0), square(), vec![m(6)]),
        Err(PropertyError::Setbacks {
            why: "a closed line has one setback for each side"
        })
    );
    assert_eq!(
        PropertyLine::new(at(0, 0), Form::Sketch(vec![line(at(20, 0))]), vec![m(1)]),
        Err(PropertyError::Setbacks {
            why: "only a line that closes has setbacks"
        })
    );
    assert_eq!(
        PropertyLine::new(
            at(0, 0),
            square(),
            vec![m(1), Length::from_steps(-1), m(1), m(1)]
        ),
        Err(PropertyError::Length {
            side: 2,
            what: "setback"
        })
    );
    assert_eq!(
        PropertyLine::new(
            at(0, 0),
            square(),
            vec![
                m(1),
                m(1),
                Length::from_steps(MOST_LENGTH.steps() + 1),
                m(1)
            ]
        ),
        Err(PropertyError::Length {
            side: 3,
            what: "setback"
        })
    );
}

#[test]
fn a_record_is_written_and_read_in_its_one_spelling() {
    let id = Id::parse("PL-1").unwrap();
    let doc = Id::parse("doc").unwrap();
    let table = PropertyLine::new(
        at(1, 2),
        Form::Table {
            rows: vec![
                row(30, "N 0 E"),
                Row {
                    distance: m(20),
                    bearing: bearing("N 90 E"),
                    arc: Some((m(15), Turn::Right)),
                },
                row(30, "S 0 E"),
            ],
            close: true,
        },
        vec![m(6), m(1), m(3), m(1)],
    )
    .unwrap();
    let record = property_record(&id, &doc, "Lot 1", &table);
    assert_eq!(record.kind, "property.line");
    assert_eq!(record.props["@category"], "3100");
    let text = serde_json::to_string(&record.recipe.args).unwrap();
    assert_eq!(
        text,
        concat!(
            r#"{"close":true,"rows":[{"bearing":"angle:0","distance":"length:q0:192000000"},"#,
            r#"{"bearing":"angle:810000000","distance":"length:q0:128000000","#,
            r#""radius":"length:q0:96000000","turn":"right"},"#,
            r#"{"bearing":"angle:1620000000","distance":"length:q0:192000000"}],"#,
            r#""setbacks":["length:q0:38400000","length:q0:6400000","length:q0:19200000","#,
            r#""length:q0:6400000"],"start":[6400000,12800000]}"#
        )
    );
    assert_eq!(property_of(&record).unwrap(), table);
    assert_eq!(table.sides()[1].arc.unwrap().radius, m(15));

    let sketch = PropertyLine::new(
        at(0, 0),
        Form::Sketch(vec![line(at(20, 0)), arc(at(0, 0), 20, Turn::Left, true)]),
        vec![],
    )
    .unwrap();
    let record = property_record(&id, &doc, "Lot 2", &sketch);
    assert_eq!(
        serde_json::to_string(&record.recipe.args).unwrap(),
        concat!(
            r#"{"setbacks":[],"sides":[{"to":[128000000,0]},"#,
            r#"{"large":true,"radius":"length:q0:128000000","to":[0,0],"turn":"left"}],"#,
            r#""start":[0,0]}"#
        )
    );
    assert_eq!(property_of(&record).unwrap(), sketch);
    assert_eq!(property_recipe(&sketch), record.recipe);
}

#[test]
fn a_record_not_in_its_one_spelling_is_refused() {
    let id = Id::parse("PL-1").unwrap();
    let doc = Id::parse("doc").unwrap();
    let lot = PropertyLine::new(at(0, 0), Form::Sketch(vec![line(at(1, 0))]), vec![]).unwrap();
    let good = property_record(&id, &doc, "Lot", &lot);
    let refused = |change: &dyn Fn(&mut serde_json::Map<String, serde_json::Value>)| {
        let mut record = good.clone();
        let mut args: serde_json::Map<String, serde_json::Value> =
            record.recipe.args.clone().into_iter().collect();
        change(&mut args);
        record.recipe.args = args.into_iter().collect();
        property_of(&record).unwrap_err().to_string()
    };
    let words = |why: &str| format!("the property line's stored form does not read: {why}");
    assert_eq!(
        refused(&|a| {
            a.insert("extra".into(), json!(1));
        }),
        words("the property line's recipe is not in its one spelling")
    );
    assert_eq!(
        refused(&|a| {
            a.insert("start".into(), json!([0]));
        }),
        words("its start is not [x, y]")
    );
    assert_eq!(
        refused(&|a| {
            a.insert("start".into(), json!([0, "1"]));
        }),
        words("its start is not [x, y]")
    );
    assert_eq!(
        refused(&|a| {
            a.remove("sides");
        }),
        words("the recipe has no list of rows")
    );
    assert_eq!(
        refused(&|a| {
            a.remove("setbacks");
        }),
        words("the recipe has no list of setbacks")
    );
    assert_eq!(
        refused(&|a| {
            a.insert(
                "sides".into(),
                json!([{"to": [6400, 0], "radius": "length:q0:6400"}]),
            );
        }),
        words("a turn is left or right")
    );
    assert_eq!(
        refused(&|a| {
            a.insert(
                "sides".into(),
                json!([{"to": [6400, 0], "radius": "length:q0:6400", "turn": "left"}]),
            );
        }),
        words("an arc's large is true or false")
    );
    assert_eq!(
        refused(&|a| {
            a.insert(
                "sides".into(),
                json!([{"to": [6400, 0], "radius": "6400", "turn": "left", "large": false}]),
            );
        }),
        words("its radius is not a stored length")
    );
    assert_eq!(
        refused(&|a| {
            a.remove("sides");
            a.insert(
                "rows".into(),
                json!([{"distance": "length:q0:6400", "bearing": "N 0 E"}]),
            );
            a.insert("close".into(), json!(false));
        }),
        words("a bearing is not a stored angle")
    );
    assert_eq!(
        refused(&|a| {
            a.remove("sides");
            a.insert(
                "rows".into(),
                json!([{"distance": "length:q0:6400", "bearing": "angle:0"}]),
            );
        }),
        words("its close is true or false")
    );
    assert_eq!(
        refused(&|a| {
            a.insert("sides".into(), json!([{"to": [0, 0]}]));
        }),
        "side 1 ends where it starts"
    );
}

#[test]
fn a_record_of_another_version_or_kind_is_refused() {
    let id = Id::parse("PL-1").unwrap();
    let doc = Id::parse("doc").unwrap();
    let lot = PropertyLine::new(at(0, 0), Form::Sketch(vec![line(at(1, 0))]), vec![]).unwrap();
    let good = property_record(&id, &doc, "Lot", &lot);
    let words = |why: &str| format!("the property line's stored form does not read: {why}");
    let mut other = good.clone();
    other.recipe.op_version = 2;
    assert_eq!(
        property_of(&other).unwrap_err().to_string(),
        words("a property.line recipe of version 2 is not a property.line recipe of version 1")
    );
    let mut wall = good;
    wall.kind = "wall.straight".into();
    assert_eq!(
        property_of(&wall).unwrap_err().to_string(),
        "Lot is a wall.straight, not a property line"
    );
}

#[test]
fn every_refusal_is_in_words() {
    let said = [
        (
            PropertyError::SideCount { count: 0 },
            "a property line has from 1 to 1000 sides, and this one has 0",
        ),
        (
            PropertyError::NoLength { side: 2 },
            "side 2 ends where it starts",
        ),
        (
            PropertyError::RadiusShort { side: 3 },
            "side 3's radius is shorter than half its chord, so no arc joins its ends",
        ),
        (
            PropertyError::Far { corner: 1 },
            "corner 1 is too far from the origin for the model's grid",
        ),
        (
            PropertyError::Cross {
                first: 1,
                second: 3,
            },
            "sides 1 and 3 cross",
        ),
        (
            PropertyError::FoldsBack { side: 2 },
            "side 2 runs back along the side before it",
        ),
        (
            PropertyError::ClosedAlready,
            "the rows end at the start already, so no side is needed to close them",
        ),
        (
            PropertyError::Setbacks { why: "why" },
            "the setbacks do not fit: why",
        ),
    ];
    for (error, words) in said {
        assert_eq!(error.to_string(), words);
    }
    assert!(
        PropertyError::Length {
            side: 1,
            what: "distance"
        }
        .to_string()
        .starts_with("side 1's distance must be above zero and at most ")
    );
}

#[test]
fn a_line_is_drawn_through_its_corners_and_along_its_arcs() {
    // Straight sides: just the corners, the start again at the end of a closed line.
    let square = PropertyLine::new(
        at(0, 0),
        Form::Sketch(vec![line(at(10, 0)), line(at(10, 10)), line(at(0, 0))]),
        vec![],
    )
    .unwrap();
    assert_eq!(square.drawn(), [at(0, 0), at(10, 0), at(10, 10), at(0, 0)]);
    // An arc of radius 20 m on a 20 m chord from (3 m, 7 m), along a 3-4-5 slope to (15 m,
    // 23 m), each way and each length: every point between its ends on its circle to within two
    // steps, on the side of the chord it bows to, the chords within 1 mm of it, as many chords
    // as a millimetre allows (the short arc's sixth of a turn at 50 chords a radian, 53; the
    // long arc's five sixths, 262), and run one way round.
    let r = 20_000.0 * MM as f64;
    let (from, to) = (at(3, 7), at(15, 23));
    let (fx, fy) = (from.x as f64, from.y as f64);
    let (dx, dy) = ((to.x - from.x) as f64, (to.y - from.y) as f64);
    // The centre lies square off the chord's middle by h = sqrt(r² - (c/2)²), on the left of
    // the chord for a short arc turning left or a long arc turning right.
    let h_over_c = (r * r - (r / 2.0).powi(2)).sqrt() / r;
    for (turn, large, chords) in [
        (Turn::Left, false, 53),
        (Turn::Right, false, 53),
        (Turn::Left, true, 262),
        (Turn::Right, true, 262),
    ] {
        let lot =
            PropertyLine::new(from, Form::Sketch(vec![arc(to, 20, turn, large)]), vec![]).unwrap();
        let drawn = lot.drawn();
        assert_eq!(drawn.first(), Some(&from));
        assert_eq!(drawn.last(), Some(&to));
        assert_eq!(drawn.len(), chords + 1, "{turn:?} {large}");
        let left = (turn == Turn::Left) != large;
        let sign = if left { 1.0 } else { -1.0 };
        let (cx, cy) = (
            fx + dx / 2.0 - sign * h_over_c * dy,
            fy + dy / 2.0 + sign * h_over_c * dx,
        );
        for p in &drawn[1..drawn.len() - 1] {
            let d = (p.x as f64 - cx).hypot(p.y as f64 - cy);
            assert!((d - r).abs() < 2.0, "{turn:?} {large}: {p:?} {d}");
            // Turning left (anticlockwise), an arc keeps to the right of its chord, short or
            // long; turning right, to the left.
            let cross = dx * (p.y as f64 - fy) - dy * (p.x as f64 - fx);
            assert_eq!(cross < 0.0, turn == Turn::Left, "{turn:?} {large}: {p:?}");
        }
        for pair in drawn.windows(2) {
            let mx = (pair[0].x + pair[1].x) as f64 / 2.0;
            let my = (pair[0].y + pair[1].y) as f64 / 2.0;
            assert!(
                r - (mx - cx).hypot(my - cy) <= MM as f64 + 2.0,
                "{turn:?} {large}"
            );
        }
        let angle = |p: &Point| (p.y as f64 - cy).atan2(p.x as f64 - cx);
        let mut sweep = 0.0;
        for pair in drawn.windows(2) {
            let mut d = angle(&pair[1]) - angle(&pair[0]);
            if d > std::f64::consts::PI {
                d -= 2.0 * std::f64::consts::PI;
            }
            if d < -std::f64::consts::PI {
                d += 2.0 * std::f64::consts::PI;
            }
            sweep += d;
        }
        let expected = if large { 5.0 } else { 1.0 } * std::f64::consts::PI / 3.0;
        let signed = if turn == Turn::Left {
            expected
        } else {
            -expected
        };
        assert!((sweep - signed).abs() < 1e-6, "{turn:?} {large}: {sweep}");
    }
    // A short arc whose chords would stray less than a millimetre is drawn by its ends alone.
    let flat = PropertyLine::new(
        at(0, 0),
        Form::Sketch(vec![Side {
            to: Point { x: 64_000, y: 0 },
            arc: Some(Arc {
                radius: m(1),
                turn: Turn::Left,
                large: false,
            }),
        }]),
        vec![],
    )
    .unwrap();
    assert_eq!(flat.drawn(), [at(0, 0), Point { x: 64_000, y: 0 }]);
}

#[test]
fn the_limits_themselves_are_allowed() {
    let edge = Point {
        x: LIMIT,
        y: -LIMIT,
    };
    assert!(PropertyLine::new(edge, Form::Sketch(vec![line(at(0, 0))]), vec![]).is_ok());
    let edge = Point {
        x: -LIMIT,
        y: LIMIT,
    };
    assert!(PropertyLine::new(at(0, 0), Form::Sketch(vec![line(edge)]), vec![]).is_ok());
    let zigzag: Vec<Side> = (1..=i64::try_from(MOST_SIDES).unwrap())
        .map(|k| line(Point { x: k, y: k % 2 }))
        .collect();
    assert!(PropertyLine::new(at(0, 0), Form::Sketch(zigzag), vec![]).is_ok());
    let longest = Row {
        distance: MOST_LENGTH,
        bearing: bearing("N 0 E"),
        arc: Some((MOST_LENGTH, Turn::Left)),
    };
    assert!(
        PropertyLine::new(
            at(0, 0),
            Form::Table {
                rows: vec![longest],
                close: false
            },
            vec![]
        )
        .is_ok()
    );
}

#[test]
fn lengths_are_the_nearest_step() {
    // A side of (2, 2) steps is sqrt 8 = 2.83 steps long: 3 to the nearest.
    let short = PropertyLine::new(
        Point { x: 0, y: 0 },
        Form::Sketch(vec![line(Point { x: 2, y: 2 })]),
        vec![],
    )
    .unwrap();
    assert_eq!(short.gap().perimeter, Length::from_steps(3));
    assert_eq!(short.gap().distance, Length::from_steps(3));
    // A half circle of radius 64,000,001 steps: pi r = 201,061,932.97 steps, so 201,061,933,
    // after its 128,000,002-step diameter.
    let radius = 64_000_001;
    let half = PropertyLine::new(
        Point { x: 0, y: 0 },
        Form::Sketch(vec![
            line(Point {
                x: 2 * radius,
                y: 0,
            }),
            Side {
                to: Point { x: 0, y: 0 },
                arc: Some(Arc {
                    radius: Length::from_steps(radius),
                    turn: Turn::Left,
                    large: false,
                }),
            },
        ]),
        vec![],
    )
    .unwrap();
    assert_eq!(
        half.gap().perimeter,
        Length::from_steps(128_000_002 + 201_061_933)
    );
    // Radius 64,000,002: pi r = 201,061,936.11 steps, rounded down to 201,061,936.
    let radius = 64_000_002;
    let half = PropertyLine::new(
        Point { x: 0, y: 0 },
        Form::Sketch(vec![
            line(Point {
                x: 2 * radius,
                y: 0,
            }),
            Side {
                to: Point { x: 0, y: 0 },
                arc: Some(Arc {
                    radius: Length::from_steps(radius),
                    turn: Turn::Left,
                    large: false,
                }),
            },
        ]),
        vec![],
    )
    .unwrap();
    assert_eq!(
        half.gap().perimeter,
        Length::from_steps(128_000_004 + 201_061_936)
    );
}

#[test]
fn a_half_circle_row_whose_ends_round_apart_takes_the_least_radius_that_reaches() {
    // 14,000,000 steps along N 45° E: each leg is 9,899,494.94 to the nearest step, 9,899,495,
    // so the ends stand sqrt(196,000,002,510,050) = 14,000,000.09 steps apart, more than twice
    // the radius of 7,000,000 given. The radius grows to 7,000,001, the least that reaches.
    let lot = PropertyLine::new(
        Point { x: 0, y: 0 },
        Form::Table {
            rows: vec![Row {
                distance: Length::from_steps(14_000_000),
                bearing: bearing("N 45 E"),
                arc: Some((Length::from_steps(7_000_000), Turn::Left)),
            }],
            close: false,
        },
        vec![],
    )
    .unwrap();
    assert_eq!(
        lot.sides()[0],
        Side {
            to: Point {
                x: 9_899_495,
                y: 9_899_495
            },
            arc: Some(Arc {
                radius: Length::from_steps(7_000_001),
                turn: Turn::Left,
                large: false
            })
        }
    );
    // A radius that reaches already is kept as given.
    let lot = PropertyLine::new(
        at(0, 0),
        Form::Table {
            rows: vec![Row {
                distance: m(20),
                bearing: bearing("N 45 E"),
                arc: Some((m(15), Turn::Right)),
            }],
            close: false,
        },
        vec![],
    )
    .unwrap();
    assert_eq!(lot.sides()[0].arc.unwrap().radius, m(15));
}

#[test]
fn a_recipe_of_another_op_is_refused_by_its_op() {
    let lot = PropertyLine::new(at(0, 0), Form::Sketch(vec![line(at(1, 0))]), vec![]).unwrap();
    let mut recipe = property_recipe(&lot);
    recipe.op = "block".into();
    assert_eq!(
        construct_property::line_of(&recipe)
            .unwrap_err()
            .to_string(),
        "the property line's stored form does not read: a block recipe of version 1 is not a \
         property.line recipe of version 1"
    );
    let mut recipe = property_recipe(&lot);
    recipe.owner = "workshop".into();
    assert!(construct_property::line_of(&recipe).is_err());
}

/// A plain reference for the straight sides' checks, by other means than the crate's: two
/// segments meet when the parameters of their meeting point both lie in [0, 1], or, on one line,
/// when their spans overlap; two sides that follow one another fold back when they lie on one line
/// and run over each other past their shared corner.
#[allow(
    clippy::many_single_char_names,
    reason = "the textbook letters of segment intersection: p + t r meets q + u s"
)]
fn reference(start: Point, ends: &[Point]) -> Result<(), PropertyError> {
    let mut segs = Vec::new();
    let mut from = start;
    for &to in ends {
        segs.push((from, to));
        from = to;
    }
    let closed = from == start;
    let n = segs.len();
    let sub = |a: Point, b: Point| [i128::from(a.x - b.x), i128::from(a.y - b.y)];
    let cross = |u: [i128; 2], v: [i128; 2]| u[0] * v[1] - u[1] * v[0];
    let dot = |u: [i128; 2], v: [i128; 2]| u[0] * v[0] + u[1] * v[1];
    // t = num / den lies in [0, 1].
    let unit = |num: i128, den: i128| {
        let (num, den) = if den < 0 { (-num, -den) } else { (num, den) };
        0 <= num && num <= den
    };
    for i in 0..n {
        for j in i + 1..n {
            let (p, p2) = segs[i];
            let (q, q2) = segs[j];
            let (r, s) = (sub(p2, p), sub(q2, q));
            let next = j == i + 1;
            let wraps = closed && i == 0 && j == n - 1;
            if next || wraps {
                let (shared, a, b) = if next { (p2, p, q2) } else { (p, p2, q) };
                let (u, v) = (sub(a, shared), sub(b, shared));
                if cross(u, v) == 0 && dot(u, v) > 0 {
                    return Err(PropertyError::FoldsBack {
                        side: if next { j } else { i } + 1,
                    });
                }
                continue;
            }
            let qp = sub(q, p);
            let rs = cross(r, s);
            let hit = if rs == 0 {
                if cross(qp, r) != 0 {
                    false
                } else {
                    // On one line: q and q2 as parameters along p..p2, num / r·r.
                    let rr = dot(r, r);
                    let t0 = dot(qp, r);
                    let t1 = t0 + dot(s, r);
                    let (lo, hi) = (t0.min(t1), t0.max(t1));
                    lo <= rr && hi >= 0
                }
            } else {
                unit(cross(qp, s), rs) && unit(cross(qp, r), rs)
            };
            if hit {
                return Err(PropertyError::Cross {
                    first: i + 1,
                    second: j + 1,
                });
            }
        }
    }
    Ok(())
}

#[test]
fn straight_sides_are_checked_as_a_plain_reference_checks_them() {
    // Lines of 2 to 5 sides on a small grid, many of them touching, crossing, running along one
    // line or folding back; open and closed. A pseudo-random sequence (a linear congruential
    // generator) picks them, the same every run.
    let mut seed: u64 = 12_345;
    let mut next = |n: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        i64::try_from((seed >> 33) % n).unwrap()
    };
    let (mut refused, mut kept) = (0, 0);
    for _ in 0..20_000 {
        let sides = 2 + next(4);
        let start = Point {
            x: next(4),
            y: next(4),
        };
        let mut ends: Vec<Point> = (0..sides)
            .map(|_| Point {
                x: next(4),
                y: next(4),
            })
            .collect();
        if next(3) == 0 {
            *ends.last_mut().unwrap() = start;
        }
        // Sides of no length are refused before these checks.
        let mut from = start;
        if ends.iter().any(|&to| {
            let same = to == from;
            from = to;
            same
        }) {
            continue;
        }
        let got = PropertyLine::new(
            start,
            Form::Sketch(ends.iter().map(|&to| line(to)).collect()),
            vec![],
        )
        .map(|_| ());
        assert_eq!(got, reference(start, &ends), "{start:?} {ends:?}");
        if got.is_ok() {
            kept += 1;
        } else {
            refused += 1;
        }
    }
    assert!(refused > 1_000 && kept > 1_000, "{refused} {kept}");
}
