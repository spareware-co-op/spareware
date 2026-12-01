//! Fill patterns laid by the hatch: dashes, dots, a shift from line to line, a pattern's origin,
//! drafting lengths that follow the scale and model lengths that do not, a model pattern turned
//! and moved with its element, the standard brick course, and the budget. Every expectation is
//! worked out by hand in the comment above it.

// The crate denies native arithmetic, lossy casts and unchecked indexing outside tests
// (Cargo.toml); a test's helpers may use them, and a broken helper must stop the test loudly.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "tests; the rules are for the crate's own code"
)]

use construct_drawing::DrawingError;
use construct_drawing::drawing::ViewPoint;
use construct_drawing::hatch::{FillPatterns, Frame, MOST_HATCH_LINES, Turn, hatch, hatch_on};
use construct_drawing::svg::PER_MM;
use construct_params::Length;
use construct_styles::{
    FillBody, FillId, FillLength, FillPattern, LineFamily, Mark, ModelLength, PaperLength, Scale,
};

fn p(x: i128, y: i128) -> ViewPoint {
    ViewPoint::grid(x * PER_MM, y * PER_MM)
}

fn rect(x0: i128, y0: i128, x1: i128, y1: i128) -> Vec<Vec<ViewPoint>> {
    vec![vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)]]
}

fn scale(n: u32) -> Scale {
    Scale::new(n).unwrap()
}

/// A model length of `mm` millimetres.
fn mm(mm: i64) -> ModelLength {
    ModelLength::from_units(Length::from_mm(i32::try_from(mm).unwrap()).steps()).unwrap()
}

fn model_family(
    direction: [i32; 2],
    shift: ModelLength,
    offset: ModelLength,
    marks: Vec<Mark<ModelLength>>,
) -> LineFamily<ModelLength> {
    LineFamily {
        direction,
        origin: [mm(0), mm(0)],
        shift,
        offset,
        marks,
    }
}

fn model(families: Vec<LineFamily<ModelLength>>) -> FillPattern {
    FillPattern {
        id: FillId(2000),
        name: "test".to_owned(),
        pen: 1,
        body: FillBody::Model(families),
    }
}

fn paper(units: i64) -> PaperLength {
    PaperLength::from_units(units).unwrap()
}

/// A horizontal run of one model family: 250 mm apart, a dash of 100 mm and a gap of 50 mm, over a
/// 1000 mm square. Lines at y = 250, 500 and 750 (y = 0 and 1000 are the square's edges and draw
/// nothing). A cycle is 150 mm, from x = 0: dashes at 0 to 100, 150 to 250, and so on up to 900 to
/// 1000: seven on each line, 21 in all.
#[test]
fn a_family_with_marks_is_cut_into_its_dashes() {
    let pattern = model(vec![model_family(
        [1, 0],
        mm(0),
        mm(250),
        vec![Mark::Dash(mm(100)), Mark::Gap(mm(50))],
    )]);
    let lines = hatch(&rect(0, 0, 1000, 1000), &pattern, scale(100)).unwrap();
    let mut expected = Vec::new();
    for y in [250, 500, 750] {
        for n in 0..7 {
            expected.push([p(150 * n, y), p(150 * n + 100, y)]);
        }
    }
    assert_eq!(lines, expected);
}

/// The same lines, each starting 50 mm further along than the one before (a shift): line k's cycle
/// starts at x = 50 k. Line 1 (y = 250) has its first dash at 50 to 150, then 200 to 300 ... and
/// the dash that would start at -100 ends at 0, on the edge, and draws nothing. Seven dashes, the
/// last at 950 to 1000 (cut at the edge); line 2 starts at 100, so its dash from -50 to 50 is cut
/// to 0 to 50, and it has seven (the dash from 1000 starts on the edge); line 3 starts at 150, so its
/// dash from 0 to 100 is whole, and it has seven.
#[test]
fn a_shift_moves_each_lines_dashes_along() {
    let pattern = model(vec![model_family(
        [1, 0],
        mm(50),
        mm(250),
        vec![Mark::Dash(mm(100)), Mark::Gap(mm(50))],
    )]);
    let lines = hatch(&rect(0, 0, 1000, 1000), &pattern, scale(100)).unwrap();
    let row = |y: i128| -> Vec<[ViewPoint; 2]> {
        lines
            .iter()
            .copied()
            .filter(|[a, _]| a.den == 1 && a.y == y * PER_MM)
            .collect()
    };
    let first_row = row(250);
    assert_eq!(first_row.first(), Some(&[p(50, 250), p(150, 250)]));
    assert_eq!(first_row.get(1), Some(&[p(200, 250), p(300, 250)]));
    assert_eq!(first_row.last(), Some(&[p(950, 250), p(1000, 250)]));
    assert_eq!(first_row.len(), 7);
    let middle_row = row(500);
    assert_eq!(middle_row.first(), Some(&[p(0, 500), p(50, 500)]));
    assert_eq!(middle_row.get(1), Some(&[p(100, 500), p(200, 500)]));
    assert_eq!(middle_row.len(), 7);
    let last_row = row(750);
    assert_eq!(last_row.first(), Some(&[p(0, 750), p(100, 750)]));
    assert_eq!(lines.len(), 21);
}

/// Dots: a family 500 mm apart (one line inside, at y = 500) with a dot then a gap of 250 mm: a dot
/// every 250 mm, those on the square's edges (x = 0 and 1000) not drawn: three dots, each a piece
/// of no length.
#[test]
fn dots_are_pieces_of_no_length_inside_the_region() {
    let pattern = model(vec![model_family(
        [1, 0],
        mm(0),
        mm(500),
        vec![Mark::Dot, Mark::Gap(mm(250))],
    )]);
    let lines = hatch(&rect(0, 0, 1000, 1000), &pattern, scale(100)).unwrap();
    assert_eq!(
        lines,
        [250, 500, 750].map(|x| [p(x, 500), p(x, 500)]).to_vec()
    );
}

/// A family that runs straight up has its run along y: lines 500 mm apart along x (one inside, at
/// x = 500), a dash of 100 mm and a gap of 100 mm from y = 0: dashes 0 to 100 up to 800 to 900
/// (the one from 1000 starts on the edge).
#[test]
fn a_vertical_family_runs_along_y() {
    let pattern = model(vec![model_family(
        [0, 1],
        mm(0),
        mm(500),
        vec![Mark::Dash(mm(100)), Mark::Gap(mm(100))],
    )]);
    let lines = hatch(&rect(0, 0, 1000, 1000), &pattern, scale(100)).unwrap();
    let expected: Vec<_> = (0..5)
        .map(|n| [p(500, 200 * n), p(500, 200 * n + 100)])
        .collect();
    assert_eq!(lines, expected);
}

/// A family's origin moves where its line 0 is: with the origin at (0, 100) the lines 250 mm apart
/// are at y = 100, 350, 600 and 850, and with the origin's x at 40 a dash cycle of 100 mm starts at
/// x = 40.
#[test]
fn the_origin_places_line_zero_and_the_cycle() {
    let mut family = model_family(
        [1, 0],
        mm(0),
        mm(250),
        vec![Mark::Dash(mm(60)), Mark::Gap(mm(40))],
    );
    family.origin = [mm(40), mm(100)];
    let lines = hatch(&rect(0, 0, 1000, 1000), &model(vec![family]), scale(100)).unwrap();
    let ys: Vec<i128> = lines.iter().map(|[a, _]| a.y / PER_MM).collect();
    let mut seen = ys.clone();
    seen.dedup();
    assert_eq!(seen, [100, 350, 600, 850]);
    // Along the first line: a dash from 40 - 100 + 60 = 0 to ... the cycle starts at 40: 40 to 100,
    // 140 to 200; the dash before it (-60 to 0) draws nothing.
    assert_eq!(lines[0], [p(40, 100), p(100, 100)]);
    assert_eq!(lines[1], [p(140, 100), p(200, 100)]);
}

/// A drafting pattern's lengths are on the paper: a dash of 2 mm and a gap of 1 mm, lines 10 mm
/// apart, at 1:100 are 200 and 100 mm of model and 1000 mm apart. Over a 1500 mm-high square the
/// one line inside (y = 1000) has dashes 0 to 200, 300 to 500, ... 1200 to 1400.
#[test]
fn a_drafting_pattern_follows_the_scale() {
    let pattern = FillPattern {
        id: FillId(2001),
        name: "paper".to_owned(),
        pen: 1,
        body: FillBody::Drafting(vec![LineFamily {
            direction: [1, 0],
            origin: [paper(0); 2],
            shift: paper(0),
            offset: paper(10_000),
            marks: vec![Mark::Dash(paper(2000)), Mark::Gap(paper(1000))],
        }]),
    };
    let lines = hatch(&rect(0, 0, 1500, 1500), &pattern, scale(100)).unwrap();
    let expected: Vec<_> = (0..5)
        .map(|n| [p(300 * n, 1000), p(300 * n + 200, 1000)])
        .collect();
    assert_eq!(lines, expected);
    // At 1:50 the lengths halve: 1000 / 2 = 500 mm apart, one line in 1500 mm of height 1 and 2.
    let half = hatch(&rect(0, 0, 1500, 1500), &pattern, scale(50)).unwrap();
    assert_eq!(half.first(), Some(&[p(0, 500), p(100, 500)]));
}

/// A model pattern's lengths are real: the same pattern gives the same lines at every scale.
#[test]
fn a_model_pattern_does_not_follow_the_scale() {
    let table = FillPatterns::default_metric();
    let brick = table.by_name("brick running").unwrap();
    let region = rect(0, 0, 1000, 300);
    let at = |n| hatch(&region, brick, scale(n)).unwrap();
    assert_eq!(at(20), at(100));
    assert_eq!(at(100), at(500));
}

/// The standard running-bond brick pattern over a wall face 1000 mm by 300 mm: courses 75 mm high,
/// so lines at y = 75, 150 and 225 (0 and 300 are edges). Joint lines every 112.5 mm (x = 112.5 k,
/// k = 1 to 8; 900 is the last inside), each dashed 75 mm on and 75 mm off with its cycle starting
/// 75 mm higher for each line: line 1 is drawn at 75 to 150 and at 225 to 300, line 2 at 0 to 75
/// and 150 to 225, and so on, so a joint sits in every other course and the next course's joints
/// sit half a brick over. 3 + 16 pieces.
#[test]
fn the_standard_brick_courses_lay_as_a_running_bond() {
    let table = FillPatterns::default_metric();
    let brick = table.by_name("brick running").unwrap();
    let lines = hatch(&rect(0, 0, 1000, 300), brick, scale(100)).unwrap();
    assert_eq!(lines.len(), 3 + 16);
    assert_eq!(lines[0], [p(0, 75), p(1000, 75)]);
    assert_eq!(lines[2], [p(0, 225), p(1000, 225)]);
    // x = 112.5 mm is 720,000 steps.
    let x = |k: i128| k * 720_000;
    let at = |k: i128, y0: i128, y1: i128| {
        [
            ViewPoint::grid(x(k), y0 * PER_MM),
            ViewPoint::grid(x(k), y1 * PER_MM),
        ]
    };
    assert_eq!(lines[3], at(1, 75, 150));
    assert_eq!(lines[4], at(1, 225, 300));
    assert_eq!(lines[5], at(2, 0, 75));
    assert_eq!(lines[6], at(2, 150, 225));
    assert_eq!(lines[18], at(8, 150, 225));
    // Every joint is in a course: between two course lines, never across one.
    for [a, b] in &lines[3..] {
        assert_eq!(a.x, b.x);
        assert_eq!((b.y - a.y) / PER_MM, 75);
        assert_eq!((a.y / PER_MM) % 75, 0);
    }
}

/// A frame moves a model pattern with its element: with the origin at (10 mm, 20 mm), the courses
/// are at y = 20 + 75 k (20, 95, 170 and 245 inside the face) and the joint lines at x = 10 + 112.5 k.
#[test]
fn a_model_pattern_moves_with_its_frame() {
    let table = FillPatterns::default_metric();
    let brick = table.by_name("brick running").unwrap();
    let frame = Frame {
        origin: [10 * PER_MM, 20 * PER_MM],
        turn: Turn::NONE,
    };
    let lines = hatch_on(&rect(0, 0, 1000, 300), brick, scale(100), &frame).unwrap();
    let courses: Vec<i128> = lines
        .iter()
        .filter(|[a, b]| a.y == b.y)
        .map(|[a, _]| a.y / PER_MM)
        .collect();
    assert_eq!(courses, [20, 20 + 75, 20 + 150, 20 + 225]);
    // The joint lines lie at x = 10 + 112.5 k: line 0 is now inside the face, at 10 mm.
    let mut joints: Vec<i128> = lines
        .iter()
        .filter(|[a, b]| a.x == b.x)
        .map(|[a, _]| a.x)
        .collect();
    joints.dedup();
    assert_eq!(joints[..2], [10 * PER_MM, 10 * PER_MM + 720_000]);
    // A drafting pattern ignores the frame: it is the paper's.
    let concrete = table.by_name("concrete").unwrap();
    assert_eq!(
        hatch_on(&rect(0, 0, 100, 100), concrete, scale(100), &frame).unwrap(),
        hatch(&rect(0, 0, 100, 100), concrete, scale(100)).unwrap()
    );
}

/// A quarter turn is exact: the courses of a pattern turned 90 degrees about the origin run up the
/// sheet, at x = -75 k, so over a square from 0 to 1000 they are at x = 75, 150 ... 975, each from
/// the bottom of the square to its top.
#[test]
fn a_quarter_turn_is_exact() {
    let pattern = model(vec![model_family([1, 0], mm(0), mm(75), vec![])]);
    let frame = Frame {
        origin: [0, 0],
        turn: Turn::along([0, 1]).unwrap(),
    };
    let lines = hatch_on(&rect(0, 0, 1000, 1000), &pattern, scale(100), &frame).unwrap();
    let mut xs: Vec<i128> = lines
        .iter()
        .map(|[a, b]| {
            assert_eq!((a.x, a.den), (b.x, b.den), "a vertical line");
            assert_eq!(a.den, 1);
            assert_eq!([a.y, b.y].iter().copied().min(), Some(0));
            assert_eq!([a.y, b.y].iter().copied().max(), Some(1000 * PER_MM));
            a.x / PER_MM
        })
        .collect();
    xs.sort_unstable();
    let expected: Vec<i128> = (1..=13).map(|k| 75 * k).collect();
    assert_eq!(xs, expected);
}

/// The direction of a line (b - a) crossed with `along`, over the two lengths: the sine of the
/// angle between them (measured here in floating point, for the test only).
fn sine_between(line: &[ViewPoint; 2], along: [i128; 2]) -> f64 {
    let [a, b] = line;
    let (dx, dy) = (b.x * a.den - a.x * b.den, b.y * a.den - a.y * b.den);
    let cross = (dx * along[1] - dy * along[0]) as f64;
    let norm = (dx as f64).hypot(dy as f64) * (along[0] as f64).hypot(along[1] as f64);
    cross / norm
}

/// A turn along (3, 4), which is 53.13 degrees, is exact (its half-tangent is one half): every
/// course lies exactly along it. A turn along (1, 2) has an irrational half-tangent: the courses
/// lie along it within 2^-19 of a radian, the one rounding of a turn by any other angle.
#[test]
fn a_turn_by_any_angle_is_within_its_bound() {
    let pattern = model(vec![model_family([1, 0], mm(0), mm(100), vec![])]);
    for (along, exact) in [
        ([3, 4], true),
        ([1, 2], false),
        ([-2, 1], false),
        ([5, -1], false),
    ] {
        let frame = Frame {
            origin: [0, 0],
            turn: Turn::along(along).unwrap(),
        };
        let lines = hatch_on(&rect(0, 0, 2000, 2000), &pattern, scale(100), &frame).unwrap();
        assert_ne!(lines, Vec::<[ViewPoint; 2]>::new());
        for line in &lines {
            let sine = sine_between(line, along).abs();
            if exact {
                assert_eq!(sine, 0.0, "{along:?}");
            } else {
                assert!(sine < 2e-6, "{along:?}: {sine}");
            }
        }
    }
    // A turn is refused unless its cosine and sine square to one.
    assert!(Turn::new(3, 4, 5).is_ok());
    assert!(matches!(Turn::new(3, 3, 5), Err(DrawingError::BadShape(_))));
    assert!(matches!(Turn::new(0, 0, 0), Err(DrawingError::BadShape(_))));
    assert_eq!(Turn::along([1, 0]), Ok(Turn::NONE));
    assert!(matches!(
        Turn::along([0, 0]),
        Err(DrawingError::BadShape(_))
    ));
    // A half turn: the courses are the same lines, laid the other way round.
    assert_eq!(Turn::along([-1, 0]), Ok(Turn::new(-1, 0, 1).unwrap()));
}

/// The solid fill has no line to lay.
#[test]
fn the_solid_fill_lays_no_line() {
    let table = FillPatterns::default_metric();
    let solid = table.by_name("solid").unwrap();
    let lines = hatch(&rect(0, 0, 1000, 1000), solid, scale(100)).unwrap();
    assert_eq!(lines, Vec::<[ViewPoint; 2]>::new());
}

/// Marks that make more pieces than the budget are refused whole, with the count, and not cut
/// short: a dash of one grid step over a 1000 mm line is 6.4 million pieces.
#[test]
fn marks_past_the_budget_are_refused() {
    let step = ModelLength::from_units(1).unwrap();
    let pattern = model(vec![model_family(
        [1, 0],
        mm(0),
        mm(500),
        vec![Mark::Dash(step), Mark::Gap(step)],
    )]);
    let refused = hatch(&rect(0, 0, 1000, 1000), &pattern, scale(100));
    match refused {
        Err(DrawingError::Budget { lines, most }) => {
            assert!(lines > MOST_HATCH_LINES);
            assert_eq!(most, MOST_HATCH_LINES);
        }
        other => panic!("expected the budget refusal, got {other:?}"),
    }
}

/// The same pattern over the same region gives the same lines every time.
#[test]
fn the_same_input_gives_the_same_lines() {
    let table = FillPatterns::default_metric();
    for name in [
        "hardcore",
        "concrete",
        "brick running",
        "block running",
        "tile 600 by 300 running",
    ] {
        let pattern = table.by_name(name).unwrap();
        let region = rect(0, 0, 3000, 1200);
        assert_eq!(
            hatch(&region, pattern, scale(50)).unwrap(),
            hatch(&region, pattern, scale(50)).unwrap(),
            "{name}"
        );
    }
}

/// The standard dotted pattern: two families of dots, the second half a spacing over and down, so
/// the dots are staggered: over a 6 mm paper square at 1:1 (spacing 2 mm), dots at (2, 2), (4, 2),
/// (2, 4), (4, 4) from the first family and (1, 1), (3, 1), (5, 1), (1, 3), ... from the second.
#[test]
fn the_hardcore_dots_are_staggered() {
    let table = FillPatterns::default_metric();
    let hardcore = table.by_name("hardcore").unwrap();
    let lines = hatch(&rect(0, 0, 6, 6), hardcore, scale(1)).unwrap();
    assert!(lines.iter().all(|[a, b]| a == b), "every mark is a dot");
    let mut dots: Vec<(i128, i128)> = lines
        .iter()
        .map(|[a, _]| (a.x / PER_MM, a.y / PER_MM))
        .collect();
    dots.sort_unstable();
    let mut expected = vec![];
    for x in [2, 4] {
        for y in [2, 4] {
            expected.push((x, y));
        }
    }
    for x in [1, 3, 5] {
        for y in [1, 3, 5] {
            expected.push((x, y));
        }
    }
    expected.sort_unstable();
    assert_eq!(dots, expected);
}

/// A turn whose squares are past 128 bits is refused as too big. Two overflows used to compare
/// equal (both read as nothing), so a number that is no rotation was accepted.
#[test]
fn a_turn_whose_squares_overflow_is_refused() {
    // cos and sin of 2^63 each square to 2^126, which fit, but their sum and the denominator's
    // square (2^64 squared) do not: both used to overflow to nothing and compare equal.
    assert_eq!(
        Turn::new(1 << 63, 1 << 63, 1 << 64),
        Err(DrawingError::TooBig)
    );
    assert_eq!(
        Turn::new(i128::MAX, i128::MAX, i128::MAX),
        Err(DrawingError::TooBig)
    );
    // The ordinary refusals and acceptances are as they were.
    assert!(Turn::new(3, 4, 5).is_ok());
    assert!(matches!(Turn::new(1, 1, 1), Err(DrawingError::BadShape(_))));
    assert!(matches!(Turn::new(3, 4, 0), Err(DrawingError::BadShape(_))));
}

/// The budget is a hatch's, as the docs say, not each family's. Over 1000 by 500 mm, one family is a
/// run of 4,000 dashes (a dash of 1,600 grid steps along a line), and the other 96,971 lines 33 steps
/// apart: each is within the 100,000 alone, and together they are past it. The pattern is refused
/// with the count of both, before the second family's lines are made.
#[test]
fn the_budget_is_per_hatch_not_per_family() {
    let steps = |n: i64| ModelLength::from_units(n).unwrap();
    let dashes = model_family([1, 0], mm(0), mm(250), vec![Mark::Dash(steps(1600))]);
    let lines = model_family([1, 0], mm(0), steps(33), Vec::new());
    let region = rect(0, 0, 1000, 500);
    match hatch(&region, &model(vec![dashes, lines]), scale(100)) {
        Err(DrawingError::Budget { lines, most }) => {
            assert_eq!(most, MOST_HATCH_LINES);
            assert!(
                (100_001..102_000).contains(&lines),
                "both families' count: {lines}"
            );
        }
        other => panic!("expected the budget refusal for the two families, got {other:?}"),
    }
}
