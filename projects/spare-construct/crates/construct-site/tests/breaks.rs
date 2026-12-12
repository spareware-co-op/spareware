//! A site's breaklines (src/breaks.rs): the cells a segment is kept in, the one stored spelling,
//! and the commands' checks, each against sums of our own. Run as property tests in `cargo test`,
//! and under libFuzzer with `cargo bolero test <name> --package construct-site`.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use bolero::check;
use common::{MM, points_mm, s3};
use construct_site::{
    Breaks, Cell, SiteError, Surface, cells_of_segment, check_breaks, check_point, line, meet,
    segment,
};
use serde_json::json;

/// Whether the segment `p`-`q` meets the closed square `[x0, y0, x1, y1]`: our own sum, by where
/// the segment's line leaves the square's sides, worked in fractions.
fn meets(p: [i64; 3], q: [i64; 3], [x0, y0, x1, y1]: [i64; 4]) -> bool {
    let (ax, ay) = (i128::from(p[0]), i128::from(p[1]));
    let (dx, dy) = (i128::from(q[0]) - ax, i128::from(q[1]) - ay);
    // The part of t in [0, 1] inside the square, as fractions n / d with d above zero.
    let (mut lo, mut hi) = ((0_i128, 1_i128), (1_i128, 1_i128));
    for (step, room_lo, room_hi) in [
        (dx, i128::from(x0) - ax, i128::from(x1) - ax),
        (dy, i128::from(y0) - ay, i128::from(y1) - ay),
    ] {
        if step == 0 {
            if room_lo > 0 || room_hi < 0 {
                return false;
            }
            continue;
        }
        let (a, b) = if step > 0 {
            ((room_lo, step), (room_hi, step))
        } else {
            ((-room_hi, -step), (-room_lo, -step))
        };
        if a.0 * lo.1 > lo.0 * a.1 {
            lo = a;
        }
        if b.0 * hi.1 < hi.0 * b.1 {
            hi = b;
        }
    }
    lo.0 * hi.1 <= hi.0 * lo.1
}

/// The cells of `s` by trying every cell of its box and the cells round it.
fn every_cell(s: [[i64; 3]; 2], size: i64) -> Vec<Cell> {
    let (i0, i1) = (
        s[0][0].min(s[1][0]).div_euclid(size),
        s[0][0].max(s[1][0]).div_euclid(size),
    );
    let (j0, j1) = (
        s[0][1].min(s[1][1]).div_euclid(size),
        s[0][1].max(s[1][1]).div_euclid(size),
    );
    let mut out = Vec::new();
    for i in i0 - 1..=i1 + 1 {
        for j in j0 - 1..=j1 + 1 {
            let cell = Cell { i, j };
            if meets(s[0], s[1], cell.square(size).unwrap()) {
                out.push(cell);
            }
        }
    }
    out
}

/// A segment is kept in every cell its line meets, sides and corners included: through a cell's
/// corner (all four cells there), along a grid line (the cells both sides), upright, and from one
/// cell to the next.
#[test]
fn a_segment_is_in_every_cell_its_line_meets() {
    let size = 10_000 * MM;
    let at = |x: i64, y: i64| s3([x, y, 0]);
    let corner = segment(at(5_000, 5_000), at(15_000, 15_000));
    assert_eq!(
        cells_of_segment(corner, size),
        [
            Cell { i: 0, j: 0 },
            Cell { i: 0, j: 1 },
            Cell { i: 1, j: 0 },
            Cell { i: 1, j: 1 }
        ]
    );
    let along = segment(at(2_000, 10_000), at(8_000, 10_000));
    assert_eq!(
        cells_of_segment(along, size),
        [Cell { i: 0, j: 0 }, Cell { i: 0, j: 1 }]
    );
    let upright = segment(at(-3_000, -25_000), at(-3_000, 1_000));
    assert_eq!(
        cells_of_segment(upright, size),
        [
            Cell { i: -1, j: -3 },
            Cell { i: -1, j: -2 },
            Cell { i: -1, j: -1 },
            Cell { i: -1, j: 0 }
        ]
    );
    for s in [corner, along, upright] {
        assert_eq!(cells_of_segment(s, size), every_cell(s, size));
    }
}

/// Any segment's cells are those whose squares it meets, found by trying each.
#[test]
fn any_segments_cells_are_those_it_meets() {
    check!()
        .with_type::<(i16, i16, i16, i16, u8)>()
        .for_each(|(a, b, c, d, w)| {
            let size = (i64::from(*w % 20) + 1) * 1_000;
            let (p, q) = (
                [i64::from(*a) * 37, i64::from(*b) * 41, 0],
                [i64::from(*c) * 43, i64::from(*d) * 47, 0],
            );
            if [p[0], p[1]] == [q[0], q[1]] {
                return;
            }
            let s = segment(p, q);
            assert_eq!(cells_of_segment(s, size), every_cell(s, size));
        });
}

/// Breaklines keep each segment from its lesser end, in order, once; they are stored as whole
/// numbers and read back only in that one spelling.
#[test]
fn breaks_are_kept_in_order_and_read_in_one_spelling() {
    let (a, b, c) = ([5, 1, 9], [2, 7, 4], [8, 0, 1]);
    let breaks = Breaks::new(vec![[a, b], [c, b], [b, a]]).unwrap();
    assert_eq!(breaks.segments(), [[b, a], [b, c]]);
    assert_eq!(breaks.len(), 2);
    let stored = breaks.to_value();
    assert_eq!(
        stored,
        json!([[[2, 7, 4], [5, 1, 9]], [[2, 7, 4], [8, 0, 1]]])
    );
    assert_eq!(Breaks::from_value(&stored).unwrap(), breaks);
    for bad in [
        json!([[[5, 1, 9], [2, 7, 4]]]),
        json!([[[2, 7, 4], [8, 0, 1]], [[2, 7, 4], [5, 1, 9]]]),
        json!([[[2, 7, 4], [5, 1, 9]], [[2, 7, 4], [5, 1, 9]]]),
        json!([[[2, 7], [5, 1, 9]]]),
        json!([[[2, 7, 4]]]),
        json!({"a": 1}),
    ] {
        assert!(
            matches!(Breaks::from_value(&bad), Err(SiteError::Malformed(_))),
            "{bad}"
        );
    }
    assert_eq!(
        Breaks::new(vec![[[0, 0, 0], [0, 0, 5]]]),
        Err(SiteError::BreakShort {
            at: "x 0 mm, y 0 mm".to_owned()
        })
    );
    assert!(Breaks::default().is_empty());
}

/// Two segments meet when they cross, when an end of one lies on the other's middle, or when they
/// lie along each other; never when they only share an end or lie apart.
#[test]
fn segments_meet_other_than_at_an_end_they_share() {
    let s = |p: [i64; 2], q: [i64; 2]| segment([p[0], p[1], 0], [q[0], q[1], 0]);
    let base = s([0, 0], [10, 0]);
    assert!(meet(base, s([5, -5], [5, 5])));
    assert!(meet(base, s([5, 0], [5, 5])));
    assert!(meet(base, s([5, 0], [15, 0])));
    assert!(meet(base, s([0, 0], [10, 0])));
    assert!(meet(base, s([-5, 0], [15, 0])));
    assert!(!meet(base, s([10, 0], [20, 0])));
    assert!(!meet(base, s([0, 0], [5, 5])));
    assert!(!meet(base, s([0, 1], [10, 1])));
    assert!(!meet(base, s([11, -5], [11, 5])));
}

/// The commands' checks refuse a segment there already, one meeting another (one sent before it
/// in the same command too), and one over a point not its end, in the first segment's order, in
/// words; a point on a segment's middle is refused alone.
#[test]
fn the_commands_checks_refuse_in_words() {
    let size = 10_000 * MM;
    let at = |x: i64, y: i64| s3([x, y, 0]);
    let near = [segment(at(0, 0), at(20_000, 0))];
    let points = [
        at(0, 0),
        at(20_000, 0),
        at(5_000, 5_000),
        at(5_000, -5_000),
        at(30_000, 5_000),
    ];
    assert_eq!(
        check_breaks(&[segment(at(20_000, 0), at(0, 0))], &near, &points, size),
        Err(SiteError::BreakTwice {
            line: line(near[0])
        })
    );
    let crossing = segment(at(5_000, -5_000), at(5_000, 5_000));
    assert_eq!(
        check_breaks(&[crossing], &near, &points, size),
        Err(SiteError::BreaksCross {
            line: line(crossing),
            other: line(near[0])
        })
    );
    assert_eq!(
        line(crossing),
        "from x 5000 mm, y -5000 mm to x 5000 mm, y 5000 mm"
    );
    let over = segment(at(0, 10_000), at(10_000, 0));
    let mid = [at(5_000, 5_000), at(0, 10_000), at(10_000, 0)];
    assert_eq!(
        check_breaks(&[over], &[], &mid, size),
        Err(SiteError::BreakOverPoint {
            line: line(over),
            at: "x 5000 mm, y 5000 mm".to_owned()
        })
    );
    let first = segment(at(5_000, 5_000), at(30_000, 5_000));
    let second = segment(at(10_000, 0), at(10_000, 10_000));
    assert!(check_breaks(&[first], &near, &points, size).is_ok());
    assert_eq!(
        check_breaks(&[first, second], &near, &points, size),
        Err(SiteError::BreaksCross {
            line: line(second),
            other: line(near[0])
        })
    );
    let beside = segment(at(5_000, 5_000), at(5_000, 9_000));
    assert_eq!(
        check_breaks(
            &[first, segment(at(10_000, 4_000), at(10_000, 6_000))],
            &[],
            &[],
            size
        ),
        Err(SiteError::BreaksCross {
            line: line(segment(at(10_000, 4_000), at(10_000, 6_000))),
            other: line(first)
        })
    );
    assert!(check_breaks(&[first, beside], &near, &points, size).is_ok());
    assert_eq!(
        check_point([10_000 * MM, 0], &near),
        Err(SiteError::BreakOverPoint {
            line: line(near[0]),
            at: "x 10000 mm, y 0 mm".to_owned()
        })
    );
    assert!(check_point([0, 0], &near).is_ok());
    assert!(check_point([10_000 * MM, MM], &near).is_ok());
}

/// The ground with a breakline keeps it as an edge where its points' Delaunay triangulation takes
/// the other diagonal: a thin diamond whose short diagonal is the Delaunay one, its long one kept
/// as a valley.
#[test]
fn the_ground_keeps_a_breakline() {
    let points = points_mm(&[
        [0, 0, 0],
        [5_000, -1_000, 900],
        [10_000, 0, 0],
        [5_000, 1_000, 900],
    ]);
    let plain = Surface::of(&points).unwrap();
    let long = segment(s3([0, 0, 0]), s3([10_000, 0, 0]));
    let has = |ground: &Surface, [p, q]: [[i64; 3]; 2]| {
        ground.faces().iter().any(|f| {
            (0..3).any(|k| {
                let (a, b) = (f.corners[k], f.corners[(k + 1) % 3]);
                (a, b) == (p, q) || (a, b) == (q, p)
            })
        })
    };
    assert!(!has(&plain, long));
    let kept = Surface::of_breaks(&points, &Breaks::new(vec![long]).unwrap()).unwrap();
    assert!(has(&kept, long));
    assert_eq!(kept.faces().len(), 2);
    assert_eq!(kept.outline(), plain.outline());
    let off = segment(s3([0, 0, 0]), s3([7_000, 0, 0]));
    assert_eq!(
        Surface::of_breaks(&points, &Breaks::new(vec![off]).unwrap()),
        Err(SiteError::NoPoint {
            at: "x 7000 mm, y 0 mm".to_owned()
        })
    );
}

/// A segment's ends are put lesser first by their places in plan; two ends at one place keep the
/// order they were given in.
#[test]
fn a_segment_s_ends_at_one_place_keep_their_order() {
    let (low, high) = (s3([1_000, 2_000, 0]), s3([1_000, 2_000, 500]));
    assert_eq!(segment(high, low), [high, low]);
    assert_eq!(segment(low, high), [low, high]);
}
