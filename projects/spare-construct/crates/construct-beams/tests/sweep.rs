//! A beam's line and its section stood in space: along the axes exactly, at an angle and on a
//! slope rounded once, and the lines and sections refused. Every number below is worked by hand
//! in the comment above it (one millimetre is 6,400 steps).

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_beams::{BeamError, Line, MOST_LENGTH, Sweep, rectangle_profile};
use construct_params::Length;
use construct_profiles::{Profile, Shape};
use std::collections::BTreeSet;

const MM: i64 = 6_400;

fn line(start: [i64; 3], end: [i64; 3]) -> Line {
    Line {
        start: start.map(|v| v * MM),
        end: end.map(|v| v * MM),
    }
}

fn rect(width: i32, depth: i32) -> Profile {
    rectangle_profile(Length::from_mm(width), Length::from_mm(depth)).unwrap()
}

/// An I 200 wide, 400 deep, flanges 20 thick, web 10 thick.
fn i_200x400() -> Profile {
    let mm = Length::from_mm;
    let shape = Shape::of_lengths(
        "i",
        &[
            ("width", mm(200)),
            ("depth", mm(400)),
            ("flange", mm(20)),
            ("web", mm(10)),
        ],
    )
    .unwrap();
    Profile::new(shape).unwrap()
}

fn corners(ring: &[[i64; 3]]) -> BTreeSet<[i64; 3]> {
    ring.iter().copied().collect()
}

// A 300 by 600 beam along +x from the origin, level: its left is +y, so its section stands in the
// plane x = 0 from y = -150 to 150 mm, its top on the line (z = 0) and its bottom 600 mm below.
#[test]
fn a_level_beam_along_x_stands_its_section_square_across_with_its_top_on_the_line() {
    let sweep = Sweep::of(&line([0, 0, 0], [6000, 0, 0]), &rect(300, 600)).unwrap();
    let want: BTreeSet<[i64; 3]> = [
        [0, -150 * MM, 0],
        [0, 150 * MM, 0],
        [0, -150 * MM, -600 * MM],
        [0, 150 * MM, -600 * MM],
    ]
    .into();
    assert_eq!(corners(&sweep.outer), want);
    assert_eq!(sweep.by, [6000 * MM, 0, 0]);
    assert_eq!(sweep.below, 600 * MM);
    assert_eq!(
        sweep.footprint,
        [
            [0, -150 * MM],
            [6000 * MM, -150 * MM],
            [6000 * MM, 150 * MM],
            [0, 150 * MM]
        ]
    );
    assert_eq!(sweep.holes, Vec::<Vec<[i64; 3]>>::new());
    assert_eq!(sweep.pieces.len(), 1);
}

// Along -y the left is +x: the right side's start is at x = -150 mm.
#[test]
fn a_beam_along_minus_y_has_its_left_toward_plus_x() {
    let sweep = Sweep::of(&line([0, 0, 0], [0, -5000, 0]), &rect(300, 600)).unwrap();
    assert_eq!(
        sweep.footprint,
        [
            [-150 * MM, 0],
            [-150 * MM, -5000 * MM],
            [150 * MM, -5000 * MM],
            [150 * MM, 0]
        ]
    );
}

// The outer ring turns anticlockwise seen looking back along the run: its normal (Newell's) points
// along the run, for an extrusion that keeps its faces outward.
#[test]
fn the_outer_ring_turns_so_its_normal_points_along_the_run() {
    for end in [
        [6000, 0, 0],
        [0, -5000, 0],
        [3000, 4000, 0],
        [4000, 0, 3000],
    ] {
        let sweep = Sweep::of(&line([0, 0, 0], end), &rect(300, 600)).unwrap();
        let ring = &sweep.outer;
        let mut normal = [0_i128; 3];
        for (i, a) in ring.iter().enumerate() {
            let b = ring[(i + 1) % ring.len()];
            let (a, b) = (a.map(i128::from), b.map(i128::from));
            normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
            normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
            normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
        }
        let dot: i128 = (0..3).map(|k| normal[k] * i128::from(sweep.by[k])).sum();
        assert!(dot > 0, "{end:?}");
    }
}

// Along 3-4-5 in plan the left is (-0.8, 0.6): 150 mm across is exactly (-120, 90) mm.
#[test]
fn a_beam_at_a_three_four_five_angle_stands_its_corners_exactly() {
    let sweep = Sweep::of(&line([0, 0, 0], [3000, 4000, 0]), &rect(300, 600)).unwrap();
    assert_eq!(sweep.footprint[3], [-120 * MM, 90 * MM]);
    assert_eq!(sweep.footprint[0], [120 * MM, -90 * MM]);
    assert_eq!(sweep.footprint[2], [2880 * MM, 4090 * MM]);
}

// At 45 degrees, 150 mm across is 960,000 / sqrt 2 = 678,822.5099... steps each way: rounded
// once to 678,823. The section stays flat: its corners stand at two places in plan.
#[test]
fn a_rectangle_at_45_degrees_rounds_each_place_across_once() {
    let sweep = Sweep::of(&line([0, 0, 0], [1000, 1000, 0]), &rect(300, 600)).unwrap();
    assert_eq!(sweep.footprint[3], [-678_823, 678_823]);
    assert_eq!(sweep.footprint[0], [678_823, -678_823]);
    let plan: BTreeSet<[i64; 2]> = sweep.outer.iter().map(|&[x, y, _]| [x, y]).collect();
    assert_eq!(plan.len(), 2);
}

// Rounding down: 1 mm across at 45 degrees is 6,400 / sqrt 2 = 4,525.48 steps, to 4,525, the
// other side the same the other way; 2 mm down on a level beam stays 12,800 steps exactly.
#[test]
fn a_place_across_rounds_half_away_from_zero_on_both_sides() {
    let tiny = Profile::new(
        Shape::of_lengths(
            "rectangle",
            &[("width", Length::from_mm(2)), ("depth", Length::from_mm(2))],
        )
        .unwrap(),
    )
    .unwrap();
    let sweep = Sweep::of(&line([0, 0, 0], [1000, 1000, 0]), &tiny).unwrap();
    assert_eq!(sweep.footprint[3], [-4_525, 4_525]);
    assert_eq!(sweep.footprint[0], [4_525, -4_525]);
    assert_eq!(sweep.below, 2 * MM);
}

// A 4-3 slope (rise 3000 over 4000) stretches the section 5/4 plumb: 600 deep is 750 mm down,
// exactly. The section stays in the plane x = 0 and the run is the line's.
#[test]
fn a_sloping_beam_stretches_its_section_plumb_so_its_depth_square_to_it_is_the_profiles() {
    let sweep = Sweep::of(&line([0, 0, 0], [4000, 0, 3000]), &rect(300, 600)).unwrap();
    assert_eq!(sweep.below, 750 * MM);
    assert!(sweep.outer.iter().all(|&[x, _, _]| x == 0));
    assert_eq!(sweep.by, [4000 * MM, 0, 3000 * MM]);
    let zs: BTreeSet<i64> = sweep.outer.iter().map(|&[_, _, z]| z).collect();
    assert_eq!(zs, [-750 * MM, 0].into());
}

// At 45 degrees up, 600 mm stretched by sqrt 2 is 3,840,000 x 1.41421356 = 5,430,580.08 steps:
// 5,430,580.
#[test]
fn a_beam_sloping_45_degrees_rounds_its_plumb_depth_once() {
    let sweep = Sweep::of(&line([0, 0, 0], [1000, 0, 1000]), &rect(300, 600)).unwrap();
    assert_eq!(sweep.below, 5_430_580);
    assert_eq!(
        sweep
            .span_at(&line([0, 0, 0], [1000, 0, 1000]), true)
            .unwrap(),
        [1000 * MM - 5_430_580, 1000 * MM]
    );
}

// An I along x stands every one of its twelve corners in the plane x = 0, exactly, its top flange
// on the line.
#[test]
fn an_i_along_an_axis_stands_every_corner_exactly() {
    let sweep = Sweep::of(&line([0, 0, 0], [6000, 0, 0]), &i_200x400()).unwrap();
    assert_eq!(sweep.outer.len(), 12);
    assert!(sweep.outer.iter().all(|&[x, _, _]| x == 0));
    let ys: BTreeSet<i64> = sweep.outer.iter().map(|&[_, y, _]| y).collect();
    assert_eq!(ys, [-100 * MM, -5 * MM, 5 * MM, 100 * MM].into());
    let zs: BTreeSet<i64> = sweep.outer.iter().map(|&[_, _, z]| z).collect();
    assert_eq!(zs, [-400 * MM, -380 * MM, -20 * MM, 0].into());
    assert_eq!(sweep.below, 400 * MM);
}

// At an angle the I's four places across would round apart, off one plane: refused by name.
#[test]
fn an_i_at_an_angle_in_plan_is_refused_by_name() {
    let refused = Sweep::of(&line([0, 0, 0], [3000, 4000, 0]), &i_200x400()).unwrap_err();
    assert_eq!(
        refused,
        BeamError::NotFlat {
            shape: "i".to_owned()
        }
    );
    assert_eq!(refused.code(), "NotFlat");
    assert!(refused.to_string().contains("i profile"));
    // Sloping along an axis is not an angle in plan: it builds.
    Sweep::of(&line([0, 0, 0], [4000, 0, 3000]), &i_200x400()).unwrap();
}

#[test]
fn a_line_with_no_run_in_plan_is_refused() {
    let refused = line([5, 5, 0], [5, 5, 3000]).check().unwrap_err();
    assert_eq!(refused, BeamError::NoRun);
    assert_eq!(refused.code(), "NoRun");
}

// 60 degrees is a rise of sqrt 3 = 1.73205 times the run: 1,732 over 1,000 builds (1,732² =
// 2,999,824 <= 3,000,000) and 1,733 does not (3,003,289).
#[test]
fn a_line_steeper_than_60_degrees_is_refused_and_one_just_under_builds() {
    line([0, 0, 0], [1000, 0, 1732]).check().unwrap();
    line([0, 0, 0], [0, 1000, -1732]).check().unwrap();
    assert_eq!(
        line([0, 0, 0], [1000, 0, 1733]).check().unwrap_err(),
        BeamError::TooSteep
    );
    assert_eq!(
        line([0, 0, 0], [1000, 0, -1733]).check().unwrap_err(),
        BeamError::TooSteep
    );
}

#[test]
fn a_line_longer_than_100_m_is_refused_naming_its_length() {
    let longest = Line {
        start: [0, 0, 0],
        end: [MOST_LENGTH.steps(), 0, 0],
    };
    longest.check().unwrap();
    let past = Line {
        start: [0, 0, 0],
        end: [MOST_LENGTH.steps() + 1, 0, 0],
    };
    let refused = past.check().unwrap_err();
    assert_eq!(
        refused,
        BeamError::TooLong {
            length: Length::from_steps(MOST_LENGTH.steps() + 1)
        }
    );
    assert_eq!(refused.code(), "BadSize");
}

// 3-4-5 is 5,000 mm exactly, and a line from a point to itself is 0 mm; sqrt 2 steps is 1.41 (1),
// sqrt 5 is 2.24 (2), sqrt 13 is 3.61 (4), sqrt 12.25 can't be (whole steps), sqrt 6.25 neither:
// 6 is 2.449 (2), 7 is 2.646 (3).
#[test]
fn a_lines_length_is_the_nearest_step() {
    assert_eq!(
        line([0, 0, 0], [3000, 4000, 0]).length().unwrap(),
        Length::from_mm(5000)
    );
    assert_eq!(
        line([2000, 1000, 500], [2000, 1000, 500]).length().unwrap(),
        Length::from_mm(0)
    );
    for (end, steps) in [
        ([1, 1, 0], 1),
        ([1, 2, 0], 2),
        ([2, 3, 0], 4),
        ([1, 1, 2], 2),
        ([1, 2, 1], 2),
        ([1, 1, -2], 2),
        ([2, 1, 1], 2),
        ([3, 1, -1], 3),
    ] {
        let l = Line {
            start: [0, 0, 0],
            end,
        };
        assert_eq!(l.length().unwrap(), Length::from_steps(steps), "{end:?}");
    }
}
