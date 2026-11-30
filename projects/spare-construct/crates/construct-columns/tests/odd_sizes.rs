//! Sizes of an odd number of grid steps (piece A109, note CON-A5-F1-P1-odd-sizes): a column of
//! such a size is held exactly and built from its edges, and every even size keeps the ring it
//! always had. Every number below is worked by hand in the comment above it.
//!
//! The section used most: 400.00015625 by 300.00046875 mm, 2,560,001 by 1,920,003 steps (one and
//! three steps past 400 and 300 mm). Half of 2,560,001 is 1,280,000.5: the face below lands on
//! -1,280,000 and the face above on 1,280,001, half a step up each, 2,560,001 apart. Half of
//! 1,920,003 is 960,001.5: the faces land on -960,001 and 960,002, 1,920,003 apart.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_columns::{
    Column, ColumnError, ColumnSpec, MOST_SIDE, Position, Section, Top, column_recipe,
    filled_by_type, finish, quantities, twice_area,
};
use construct_grids::Datums;
use construct_materials::{MaterialId, Materials};
use construct_params::{Angle, Length, Value};

/// 400.00015625 mm.
const W: i64 = 2_560_001;
/// 300.00046875 mm.
const D: i64 = 1_920_003;

fn steps(n: i64) -> Length {
    Length::from_steps(n)
}

fn mm(mm: i64) -> Length {
    Length::checked_from_mm(mm).unwrap()
}

fn degrees(d: i64) -> Angle {
    Angle::from_units(d * Angle::UNITS_PER_DEGREE)
}

fn odd() -> Section {
    Section::rectangular(steps(W), steps(D)).unwrap()
}

fn spec(section: Section) -> ColumnSpec {
    ColumnSpec {
        section,
        material: MaterialId::parse("concrete-regular").unwrap(),
    }
}

/// How far a ring reaches along x and along y.
fn extents(ring: &[[i64; 2]]) -> [i64; 2] {
    let span = |axis: usize| {
        let all = ring.iter().map(|corner| corner[axis]);
        all.clone().max().unwrap() - all.min().unwrap()
    };
    [span(0), span(1)]
}

/// The ring before piece A109, as the crate worked it out then: half of an even size, every corner
/// turned through the float sine and cosine (exact 0 and 1 on a quarter turn), rounded half away
/// from zero. An even size must give the same ring now.
fn ring_before(section: Section, centre: [i64; 2], turn: Angle) -> Vec<[i64; 2]> {
    let full = 360 * Angle::UNITS_PER_DEGREE;
    let quarter = 90 * Angle::UNITS_PER_DEGREE;
    let unit = |units: i64| {
        let units = units.rem_euclid(full);
        if units.rem_euclid(quarter) == 0 {
            return match units / quarter {
                1 => (0.0, 1.0),
                2 => (-1.0, 0.0),
                3 => (0.0, -1.0),
                _ => (1.0, 0.0),
            };
        }
        let at = (units as f64) * (core::f64::consts::PI / (180.0 * 9_000_000.0));
        (libm::cos(at), libm::sin(at))
    };
    let turned = |dx: i64, dy: i64, units: i64| {
        let (c, s) = unit(units);
        let (dx, dy) = (dx as f64, dy as f64);
        [
            (dx * c - dy * s).round() as i64,
            (dx * s + dy * c).round() as i64,
        ]
    };
    let offsets: Vec<[i64; 2]> = match section {
        Section::Rectangular { width, depth } => {
            let (w, d) = (width.steps() / 2, depth.steps() / 2);
            let t = turn.units();
            vec![
                turned(-w, -d, t),
                turned(w, -d, t),
                turned(w, d, t),
                turned(-w, d, t),
            ]
        }
        Section::Round { diameter } => {
            let r = (diameter.steps() / 2) as f64;
            let each = full / 48;
            (0..48)
                .map(|k| {
                    let (c, s) = unit(turn.units() + k * each);
                    [(r * c).round() as i64, (r * s).round() as i64]
                })
                .collect()
        }
    };
    offsets
        .into_iter()
        .map(|[dx, dy]| [centre[0] + dx, centre[1] + dy])
        .collect()
}

/// 400.00015625 by 300.00046875 mm about (1000, 2000) mm (6,400,000 and 12,800,000 steps),
/// unturned: x from 6,400,000 - 1,280,000 = 5,120,000 to 6,400,000 + 1,280,001 = 7,680,001, y from
/// 12,800,000 - 960,001 = 11,839,999 to 12,800,000 + 960,002 = 13,760,002, anticlockwise from the
/// lower left. Face to face 2,560,001 and 1,920,003 steps, the type's sizes exactly; its centre
/// (6,400,000.5, 12,800,000.5) is half a step from the point on each axis.
#[test]
fn an_odd_rectangle_is_built_from_its_edges() {
    let centre = [6_400_000, 12_800_000];
    let ring = odd().ring(centre, degrees(0)).unwrap();
    assert_eq!(
        ring,
        vec![
            [5_120_000, 11_839_999],
            [7_680_001, 11_839_999],
            [7_680_001, 13_760_002],
            [5_120_000, 13_760_002],
        ]
    );
    assert_eq!(extents(&ring), [W, D]);
    // Twice the area is 2 x 2,560,001 x 1,920,003 = 9,830,419,200,006: the area is whole.
    assert_eq!(twice_area(&ring), Some(2 * i128::from(W) * i128::from(D)));
    // The section's centre, in half steps, is one half step up from the point on each axis.
    let twice_centre = [ring[0][0] + ring[2][0], ring[0][1] + ring[2][1]];
    assert_eq!(twice_centre, [2 * centre[0] + 1, 2 * centre[1] + 1]);
}

/// Every quarter turn keeps the odd sizes exactly: turned 90 or 270 degrees the section reaches
/// 1,920,003 along x and 2,560,001 along y; turned 180 (and -90 as 270), 2,560,001 and 1,920,003.
/// Every true corner of an odd size is half a step off the grid on each axis (twice its offset
/// turned is odd), and each lands half a step above it, never anywhere else.
#[test]
fn quarter_turns_keep_an_odd_size_exact() {
    let centre = [-3_000_001, 7];
    let true_halves = |turn: i64, [dx, dy]: [i64; 2]| match turn.rem_euclid(360) {
        90 => [-dy, dx],
        180 => [-dx, -dy],
        270 => [dy, -dx],
        _ => [dx, dy],
    };
    for turn in [0, 90, 180, 270, -90, 450] {
        let ring = odd().ring(centre, degrees(turn)).unwrap();
        let along = if turn.rem_euclid(180) == 0 {
            [W, D]
        } else {
            [D, W]
        };
        assert_eq!(extents(&ring), along, "turned {turn}");
        assert_eq!(
            twice_area(&ring),
            Some(2 * i128::from(W) * i128::from(D)),
            "turned {turn}"
        );
        let unturned = [[-W, -D], [W, -D], [W, D], [-W, D]];
        for (corner, offset) in ring.iter().zip(unturned) {
            let exact = true_halves(turn, offset);
            let landed: Vec<i64> = corner
                .iter()
                .zip(centre)
                .zip(exact)
                .map(|((at, from), truth)| 2 * (at - from) - truth)
                .collect();
            assert_eq!(
                landed,
                vec![1, 1],
                "turned {turn}: {corner:?} from {exact:?}"
            );
        }
    }
    // Turned 90: (-w, -d) half steps go to (d, -w), landing on (960,002, -1,280,000).
    assert_eq!(
        odd().ring([0, 0], degrees(90)).unwrap()[0],
        [960_002, -1_280_000]
    );
}

/// A column one step by one step (0.00015625 mm): its corners are 0 and 1 on each axis about the
/// point 0, its area one square step, and turned a quarter it is the same square from the next
/// corner, anticlockwise. One step by two: x from 0 to 1, y from -1 to 1.
#[test]
fn a_one_step_column() {
    let one = Section::rectangular(steps(1), steps(1)).unwrap();
    assert_eq!(
        one.ring([0, 0], degrees(0)).unwrap(),
        vec![[0, 0], [1, 0], [1, 1], [0, 1]]
    );
    assert_eq!(
        one.ring([0, 0], degrees(90)).unwrap(),
        vec![[1, 0], [1, 1], [0, 1], [0, 0]]
    );
    assert_eq!(Value::Area(one.area().unwrap()).stored(), "area:q0:1");
    let q = quantities(&spec(one), mm(3000), &Materials::default_metric()).unwrap();
    // 1 square step x 3000 mm (19,200,000 steps) = 19,200,000 cubic steps.
    assert_eq!(Value::Volume(q.volume).stored(), "volume:q0:19200000");
    let thin = Section::rectangular(steps(1), steps(2)).unwrap();
    assert_eq!(
        thin.ring([0, 0], degrees(0)).unwrap(),
        vec![[0, -1], [1, -1], [1, 1], [0, 1]]
    );
}

/// The largest sizes: 5 m (32,000,000 steps, even) and one step under it (31,999,999, odd) are
/// both taken and built exactly; one step past 5 m is refused. The odd square's area is
/// 31,999,999^2 = 1,023,999,936,000,001 square steps. A round section of 31,999,999 steps reaches
/// from -15,999,999 to 16,000,000 along each axis: its diameter exactly.
#[test]
fn the_largest_sizes_in_range() {
    let most = MOST_SIDE.steps();
    assert_eq!(most, 32_000_000);
    for side in [most, most - 1] {
        let square = Section::rectangular(steps(side), steps(side)).unwrap();
        for turn in [0, 90, 180, 270] {
            let ring = square.ring([0, 0], degrees(turn)).unwrap();
            assert_eq!(extents(&ring), [side, side], "{side} turned {turn}");
        }
    }
    let odd_most = Section::rectangular(steps(most - 1), steps(most - 1)).unwrap();
    assert_eq!(
        Value::Area(odd_most.area().unwrap()).stored(),
        "area:q0:1023999936000001"
    );
    assert!(matches!(
        Section::rectangular(steps(most + 1), steps(400)),
        Err(ColumnError::BadSize(_))
    ));
    assert!(matches!(
        Section::round(steps(most + 1)),
        Err(ColumnError::BadSize(_))
    ));
    let round = Section::round(steps(most - 1)).unwrap();
    let ring = round.ring([0, 0], degrees(0)).unwrap();
    assert_eq!(ring[0], [16_000_000, 0]);
    assert_eq!(ring[12], [0, 16_000_000]);
    assert_eq!(ring[24], [-15_999_999, 0]);
    assert_eq!(ring[36], [0, -15_999_999]);
}

/// Whether a corner is within half a step (and 2^-24 of one, the float sine's share) of a true
/// point on each axis.
fn within_half_a_step(corner: [i64; 2], truth: (f64, f64)) -> bool {
    (corner[0] as f64 - truth.0).abs() <= 0.5 + 1e-6
        && (corner[1] as f64 - truth.1).abs() <= 0.5 + 1e-6
}

/// A round section of 450.00015625 mm (2,880,001 steps): its corners on the axes are exact on
/// whole numbers, 1,440,001 one way and -1,440,000 the other, so it is 2,880,001 across along x and
/// along y; every other corner is within half a step (and 2^-24 of one) of its true place on the
/// circle of radius 1,440,000.5.
#[test]
fn an_odd_round_section_is_its_diameter_across_each_axis() {
    let diameter = 2_880_001_i64;
    let round = Section::round(steps(diameter)).unwrap();
    let ring = round.ring([0, 0], degrees(0)).unwrap();
    assert_eq!(ring.len(), 48);
    assert_eq!(ring[0], [1_440_001, 0]);
    assert_eq!(ring[12], [0, 1_440_001]);
    assert_eq!(ring[24], [-1_440_000, 0]);
    assert_eq!(ring[36], [0, -1_440_000]);
    assert_eq!(extents(&ring), [diameter, diameter]);
    let radius = diameter as f64 / 2.0;
    for (k, corner) in ring.iter().enumerate() {
        let at = (k as f64) * 7.5_f64.to_radians();
        assert!(
            within_half_a_step(*corner, (radius * at.cos(), radius * at.sin())),
            "corner {k}: {corner:?}"
        );
    }
}

/// Off the quarter turns an odd section's corners are its true corners rounded once, as every
/// turned corner is: within half a step (and 2^-24 of one) on each axis of the 400.00015625 by
/// 300.00046875 mm rectangle turned about its point.
#[test]
fn an_odd_section_turned_off_the_quarters_rounds_each_corner_once() {
    for tenths in [75, 300, 450, 1_234, -600, 3_599] {
        let turn = Angle::from_units(tenths * Angle::UNITS_PER_DEGREE / 10);
        let ring = odd().ring([0, 0], turn).unwrap();
        let angle = (tenths as f64 / 10.0).to_radians();
        let (cos, sin) = (angle.cos(), angle.sin());
        let (half_w, half_d) = (W as f64 / 2.0, D as f64 / 2.0);
        let unturned = [
            (-half_w, -half_d),
            (half_w, -half_d),
            (half_w, half_d),
            (-half_w, half_d),
        ];
        for (corner, (along, across)) in ring.iter().zip(unturned) {
            let truth = (along * cos - across * sin, along * sin + across * cos);
            assert!(
                within_half_a_step(*corner, truth),
                "{tenths} tenths of a degree: {corner:?} for {truth:?}"
            );
        }
    }
}

/// Every even size gives the ring it gave before piece A109, at every turn tried: rectangles and
/// round sections from 2 steps to 5 m, at quarter turns, 1 angle unit, 7.5, 30, 45 and 123.456789
/// degrees and others, about points either side of the origin.
#[test]
fn an_even_size_gives_the_ring_it_always_gave() {
    let mut sizes = vec![
        2, 4, 6, 896_000, 2_560_000, 2_880_000, 2_560_002, 31_999_998, 32_000_000,
    ];
    // And 40 more even sizes spread over the range, the same every run.
    sizes.extend((1..=40_i64).map(|k| 2 * ((k * 390_625 + k * k * 7_919) % 16_000_000) + 2));
    let turns = [
        0,
        1,
        67_500_000,
        270_000_000,
        405_000_000,
        810_000_000,
        1_111_111_101,
        1_620_000_000,
        2_430_000_000,
        -810_000_000,
        -270_000_000,
        3_239_999_999,
        3_240_000_000 + 270_000_000,
    ];
    for (n, size) in sizes.iter().enumerate() {
        let other = sizes[(n * 7 + 3) % sizes.len()];
        let sections = [
            Section::rectangular(steps(*size), steps(other)).unwrap(),
            Section::round(steps(*size)).unwrap(),
        ];
        for section in sections {
            for units in turns {
                let turn = Angle::from_units(units);
                for centre in [[0, 0], [6_400_000, -12_800_001], [-7, 3]] {
                    assert_eq!(
                        section.ring(centre, turn).unwrap(),
                        ring_before(section, centre, turn),
                        "{section:?} turned {units} about {centre:?}"
                    );
                }
            }
        }
    }
}

/// A type of an odd size is stored as it is written, in its one spelling, and read back the same:
/// `length:q0:2560001` and `length:q0:1920003`. Before piece A109 the reader refused it.
#[test]
fn an_odd_size_type_is_stored_and_read_as_written() {
    let text = spec(odd()).to_text().unwrap();
    assert_eq!(
        text,
        r#"{"version":1,"section":{"kind":"rect","width":"length:q0:2560001","depth":"length:q0:1920003"},"material":"concrete-regular"}"#
    );
    assert_eq!(ColumnSpec::from_text(&text), Ok(spec(odd())));
    let round = spec(Section::round(steps(2_880_001)).unwrap());
    assert_eq!(ColumnSpec::from_text(&round.to_text().unwrap()), Ok(round));
    // The sizes are shown exactly: 400.00015625 mm by 300.00046875 mm.
    assert_eq!(steps(W).to_string(), "400.00015625 mm");
    assert_eq!(steps(D).to_string(), "300.00046875 mm");
}

/// What an odd column reads back is exact: 2,560,001 x 1,920,003 = 4,915,209,600,003 square steps
/// of section, and 2700 mm tall (17,280,000 steps) a volume of 4,915,209,600,003 x 17,280,000 =
/// 84,934,821,888,051,840,000 cubic steps; its mass is the library's one function on that volume.
#[test]
fn an_odd_columns_quantities_are_exact() {
    let library = Materials::default_metric();
    let q = quantities(&spec(odd()), mm(2700), &library).unwrap();
    assert_eq!(Value::Area(q.area).stored(), "area:q0:4915209600003");
    assert_eq!(
        Value::Volume(q.volume).stored(),
        "volume:q0:84934821888051840000"
    );
    assert_eq!(
        q.mass_grams,
        Some(
            library
                .mass_grams(&MaterialId::parse("concrete-regular").unwrap(), q.volume)
                .unwrap()
        )
    );
}

/// The builders take an odd column's filled recipe as any other: its ring about its point, in grid
/// steps. At (1000, 2000) mm: the ring of the first test.
#[test]
fn the_builders_take_an_odd_columns_ring() {
    let column = Column {
        position: Position::Point {
            x: mm(1000),
            y: mm(2000),
        },
        turn: degrees(0),
        top: Top::Height(mm(3000)),
    };
    let mut recipe = filled_by_type(&column_recipe(&column), &spec(odd())).unwrap();
    recipe.args.insert(
        "height".to_owned(),
        serde_json::Value::from(Value::Length(mm(3000)).stored()),
    );
    let done = finish(&recipe, &Datums::new()).unwrap();
    assert_eq!(
        serde_json::to_value(&done.args["ring"]).unwrap(),
        serde_json::json!([
            [5_120_000, 11_839_999],
            [7_680_001, 11_839_999],
            [7_680_001, 13_760_002],
            [5_120_000, 13_760_002]
        ])
    );
}
