//! A site's contours: where each runs on the ground, which way round, which are major, how they are
//! joined, rounded and ordered, and the rules a contour rule is held to. Every case is worked by
//! hand in the comment above it.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, mm, points_mm, points_steps, s2};
use construct_params::Length;
use construct_site::{
    Contour, ContourRule, LEAST_INTERVAL, MOST_CONTOURS, MOST_INTERVAL, MOST_MAJOR, SiteError,
    Surface, contours,
};

/// The contours of `[x, y, z]` millimetre points by a rule of `interval` millimetres and `major`.
fn lines(at: &[[i64; 3]], interval: i64, major: u32) -> Vec<Contour> {
    let surface = Surface::of(&points_mm(at)).unwrap();
    contours(&surface, &ContourRule::new(mm(interval), major).unwrap()).unwrap()
}

/// A contour at `z` millimetres of `[x, y]` millimetre points.
fn line(z: i64, major: bool, closed: bool, points: &[[i64; 2]]) -> Contour {
    Contour {
        elevation: mm(z),
        major,
        closed,
        points: points.iter().copied().map(s2).collect(),
    }
}

/// Twice the signed area a closed line encloses: above zero anticlockwise.
fn turn(points: &[[i64; 2]]) -> i128 {
    let n = points.len();
    (0..n)
        .map(|k| {
            let [ax, ay] = points[k].map(i128::from);
            let [bx, by] = points[(k + 1) % n].map(i128::from);
            ax * by - ay * bx
        })
        .sum()
}

/// A 10 m square sloping up along x, 1 m in 1 m. One plane, so the diagonal is the one through
/// (0, 0). Each contour at k m runs across at x = k with the higher ground on its left, so from
/// the top edge down; it is cut where it crosses the diagonal, at (k, k). Its edges at 0 m and
/// 10 m are the outline, so no contour runs there. Every fifth metre is major.
#[test]
fn a_slope_has_straight_contours_with_the_high_side_on_the_left() {
    let got = lines(
        &[
            [0, 0, 0],
            [10_000, 0, 10_000],
            [10_000, 10_000, 10_000],
            [0, 10_000, 0],
        ],
        1000,
        5,
    );
    let expected: Vec<Contour> = (1..10)
        .map(|k| {
            let x = k * 1000;
            line(x, k == 5, false, &[[x, 10_000], [x, x], [x, 0]])
        })
        .collect();
    assert_eq!(got, expected);
}

/// A 6 m square at 0 with a 3 m hill at its middle: four faces from the top. At 1 m and 2 m a
/// closed line runs round the hill, a third and two thirds of the way in along each spoke,
/// anticlockwise (the hill on its left), from its least point. The top is one point at 3 m and
/// has no contour; the outline at 0 m has none.
#[test]
fn a_hill_has_closed_contours_anticlockwise() {
    let got = lines(
        &[
            [0, 0, 0],
            [6000, 0, 0],
            [6000, 6000, 0],
            [0, 6000, 0],
            [3000, 3000, 3000],
        ],
        1000,
        5,
    );
    assert_eq!(
        got,
        [
            line(
                1000,
                false,
                true,
                &[[1000, 1000], [5000, 1000], [5000, 5000], [1000, 5000]]
            ),
            line(
                2000,
                false,
                true,
                &[[2000, 2000], [4000, 2000], [4000, 4000], [2000, 4000]]
            ),
        ]
    );
}

/// The same square at 3 m with a hollow 3 m deep at its middle: the closed lines run clockwise
/// (the higher ground, outside, on their left). The outline is at 3 m all round, and the site
/// ends there, so no contour runs along it.
#[test]
fn a_hollow_has_closed_contours_clockwise_and_none_on_the_outline() {
    let got = lines(
        &[
            [0, 0, 3000],
            [6000, 0, 3000],
            [6000, 6000, 3000],
            [0, 6000, 3000],
            [3000, 3000, 0],
        ],
        1000,
        5,
    );
    assert_eq!(
        got,
        [
            line(
                1000,
                false,
                true,
                &[[2000, 2000], [2000, 4000], [4000, 4000], [4000, 2000]]
            ),
            line(
                2000,
                false,
                true,
                &[[1000, 1000], [1000, 5000], [5000, 5000], [5000, 1000]]
            ),
        ]
    );
    assert!(turn(&got[0].points) < 0);
}

/// A 10 m by 10 m slope on six points, the middle two at exactly 5 m. The contour at 5 m runs
/// along the edge between them, drawn once, from the top down; the face beside it that only
/// touches 5 m at one corner adds nothing.
#[test]
fn a_contour_along_an_edge_at_its_elevation_is_drawn_once() {
    let got = lines(
        &[
            [0, 0, 0],
            [0, 10_000, 0],
            [5000, 0, 5000],
            [5000, 10_000, 5000],
            [10_000, 0, 10_000],
            [10_000, 10_000, 10_000],
        ],
        5000,
        2,
    );
    assert_eq!(
        got,
        [line(5000, false, false, &[[5000, 10_000], [5000, 0]])]
    );
}

/// A ridge at exactly 5 m with lower ground both sides bounds no ground at 5 m: no contour
/// there. At 2.5 m one line runs up each side: on the left from the top down, on the right from
/// the bottom up, each cut at its rectangle's diagonal (through (0, 0) on the left, through
/// (5, 0) on the right, the least point of each).
#[test]
fn a_ridge_at_a_contours_elevation_has_none() {
    let got = lines(
        &[
            [0, 0, 0],
            [0, 10_000, 0],
            [5000, 0, 5000],
            [5000, 10_000, 5000],
            [10_000, 0, 0],
            [10_000, 10_000, 0],
        ],
        2500,
        2,
    );
    assert_eq!(
        got,
        [
            line(
                2500,
                false,
                false,
                &[[2500, 10_000], [2500, 5000], [2500, 0]]
            ),
            line(
                2500,
                false,
                false,
                &[[7500, 0], [7500, 5000], [7500, 10_000]]
            ),
        ]
    );
}

/// Major contours are counted from the project's zero, below it too: from -3 m to 3 m, every
/// second metre is major, -2, 0 and 2.
#[test]
fn major_contours_count_from_zero() {
    let got = lines(
        &[
            [0, 0, -3000],
            [6000, 0, 3000],
            [6000, 6000, 3000],
            [0, 6000, -3000],
        ],
        1000,
        2,
    );
    let elevations: Vec<(Length, bool)> = got.iter().map(|c| (c.elevation, c.major)).collect();
    assert_eq!(
        elevations,
        [
            (mm(-2000), true),
            (mm(-1000), false),
            (mm(0), true),
            (mm(1000), false),
            (mm(2000), true),
        ]
    );
    assert_eq!(
        got[0].points,
        [[1000, 6000], [1000, 1000], [1000, 0]].map(s2)
    );
}

/// Lines at one elevation are in order of their first points, open or closed: a hill on the left
/// of a 12 m by 6 m site and a slope up to its right edge. The slope's open line at 1 m starts at
/// (8, 6); the hill's closed line starts at (1, 1), so it comes first.
#[test]
fn lines_at_one_elevation_are_in_order_of_their_first_points() {
    let got = lines(
        &[
            [0, 0, 0],
            [0, 6000, 0],
            [6000, 0, 0],
            [6000, 6000, 0],
            [3000, 3000, 3000],
            [12_000, 0, 3000],
            [12_000, 6000, 3000],
        ],
        1000,
        5,
    );
    assert_eq!(
        got,
        [
            line(
                1000,
                false,
                true,
                &[[1000, 1000], [5000, 1000], [5000, 5000], [1000, 5000]]
            ),
            line(1000, false, false, &[[8000, 6000], [8000, 2000], [8000, 0]]),
            line(
                2000,
                false,
                true,
                &[[2000, 2000], [4000, 2000], [4000, 4000], [2000, 4000]]
            ),
            line(
                2000,
                false,
                false,
                &[[10_000, 6000], [10_000, 4000], [10_000, 0]]
            ),
        ]
    );
}

/// A closed line starts at its least point even when the joining starts elsewhere: here it passes
/// through a corner at exactly 1 m on the right, which the joining takes first.
#[test]
fn a_closed_line_starts_at_its_least_point() {
    let got = lines(
        &[
            [0, 0, 0],
            [6000, 0, 0],
            [6000, 6000, 0],
            [0, 6000, 0],
            [2000, 3000, 3000],
            [4500, 3000, 1000],
        ],
        1000,
        5,
    );
    let at_one: Vec<&Contour> = got.iter().filter(|c| c.elevation == mm(1000)).collect();
    assert_eq!(at_one.len(), 1);
    let ring = &at_one[0].points;
    assert!(at_one[0].closed);
    assert!(ring.contains(&s2([4500, 3000])));
    assert_eq!(ring.iter().min(), Some(&ring[0]));
    assert!(turn(ring) > 0);
}

/// A crossing is rounded once to the nearest grid step, a half to the even step, whichever way
/// the edge runs: at half way along an edge one step long, 0.5 rounds to 0 and 1.5 to 2.
#[test]
fn crossings_round_to_the_nearest_step_half_to_even() {
    let rule = ContourRule::new(LEAST_INTERVAL, 1).unwrap();
    let one = |at: &[[i64; 3]]| contours(&Surface::of(&points_steps(at)).unwrap(), &rule).unwrap();
    let up = 2 * MM;
    // Rising from (0, 0): the crossings at 1 mm are (0.5, 0) and (0, 500).
    assert_eq!(
        one(&[[0, 0, 0], [1, 0, up], [0, 1000, up]]),
        [Contour {
            elevation: mm(1),
            major: true,
            closed: false,
            points: vec![[0, 500], [0, 0]],
        }]
    );
    // Three steps long: 1.5 rounds to 2.
    assert_eq!(
        one(&[[0, 0, 0], [3, 0, up], [0, 1000, up]])[0].points,
        [[0, 500], [2, 0]]
    );
    // Falling from (0, 0) to (1, 0): 0.5 still rounds to 0.
    assert_eq!(
        one(&[[0, 0, up], [1, 0, 0], [1, 1000, up]])[0].points,
        [[0, 0], [1, 500]]
    );
}

/// A line whose points all round onto one step is left out: it has nothing to draw.
#[test]
fn a_line_that_rounds_to_one_point_is_left_out() {
    let rule = ContourRule::new(LEAST_INTERVAL, 1).unwrap();
    let surface = Surface::of(&points_steps(&[[0, 0, 0], [1, 0, 2 * MM], [0, 1, 2 * MM]])).unwrap();
    assert_eq!(contours(&surface, &rule), Ok(Vec::new()));
}

/// At most [`MOST_CONTOURS`] elevations: a rise that gives exactly that many is drawn, one more
/// is refused with the count, whether the ground is above or below the zero.
#[test]
fn too_many_contours_are_refused() {
    let rule = ContourRule::new(LEAST_INTERVAL, 5).unwrap();
    let rise = |low: i64, high: i64| {
        let surface =
            Surface::of(&points_mm(&[[0, 0, low], [1000, 0, high], [0, 1000, high]])).unwrap();
        contours(&surface, &rule).map(|c| c.len())
    };
    assert_eq!(MOST_CONTOURS, 1_000);
    // 0 mm to 999 mm: 1000 elevations. The lowest touches the ground at one corner and the
    // highest runs along the outline, so 998 are drawn.
    assert_eq!(rise(0, 999), Ok(998));
    assert_eq!(rise(-500, 499), Ok(998));
    assert_eq!(
        rise(0, 1000),
        Err(SiteError::TooManyContours { count: 1001 })
    );
    assert_eq!(
        rise(-501, 499),
        Err(SiteError::TooManyContours { count: 1001 })
    );
    assert_eq!(
        SiteError::TooManyContours { count: 1001 }.to_string(),
        "that interval draws 1001 contours over the site's rise, and the most is 1000: choose a \
         wider interval"
    );
}

/// A contour rule's interval is from 1 mm to 1 km and its major count from 1 to 100.
#[test]
fn a_contour_rule_is_held_to_its_ranges() {
    assert_eq!(LEAST_INTERVAL, mm(1));
    assert_eq!(MOST_INTERVAL, mm(1_000_000));
    assert_eq!(MOST_MAJOR, 100);
    let step = Length::from_steps(1);
    assert!(ContourRule::new(LEAST_INTERVAL, 1).is_ok());
    assert!(ContourRule::new(MOST_INTERVAL, MOST_MAJOR).is_ok());
    assert_eq!(
        ContourRule::new(LEAST_INTERVAL.checked_sub(step).unwrap(), 1),
        Err(SiteError::Interval)
    );
    assert_eq!(
        ContourRule::new(MOST_INTERVAL.checked_add(step).unwrap(), 1),
        Err(SiteError::Interval)
    );
    assert_eq!(ContourRule::new(mm(1000), 0), Err(SiteError::MajorEvery));
    assert_eq!(
        ContourRule::new(mm(1000), MOST_MAJOR + 1),
        Err(SiteError::MajorEvery)
    );
    let rule = ContourRule::new(mm(250), 4).unwrap();
    assert_eq!((rule.interval(), rule.major_every()), (mm(250), 4));
    assert_eq!(
        (
            ContourRule::DEFAULT.interval(),
            ContourRule::DEFAULT.major_every()
        ),
        (mm(1000), 5)
    );
    assert_eq!(
        SiteError::Interval.to_string(),
        format!("a contour interval is from {} to {}", mm(1), mm(1_000_000))
    );
    assert_eq!(
        SiteError::MajorEvery.to_string(),
        "every major contour is one of 1 to 100 contours"
    );
}
