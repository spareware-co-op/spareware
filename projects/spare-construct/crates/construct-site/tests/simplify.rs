//! Simplify Surface, against cases worked by hand: a flat grid keeps only its edge, a hill keeps
//! its top, every point taken away stays within the accuracy of the ground left, the outline is
//! kept, the order the points come in does not matter, and an accuracy out of range is refused.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_lossless,
    clippy::panic,
    clippy::many_single_char_names,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_params::Length;
use construct_site::{MOST_ACCURACY, Point, Points, SiteError, SitePoint, Surface, simplify};

/// Grid steps in a millimetre.
const MM: i64 = 6_400;

fn pt(x_mm: i64, y_mm: i64, z_mm: i64) -> SitePoint {
    SitePoint {
        at: Point {
            x: x_mm * MM,
            y: y_mm * MM,
        },
        elevation: Length::from_steps(z_mm * MM),
    }
}

/// A grid of `n` by `n` points 1 m apart, each at `height(x, y)` millimetres (x and y in metres).
fn grid(n: i64, height: impl Fn(i64, i64) -> i64) -> Points {
    let mut out = Vec::new();
    for x in 0..n {
        for y in 0..n {
            out.push(pt(x * 1000, y * 1000, height(x, y)));
        }
    }
    Points::new(out).unwrap()
}

/// Every point of `all` lies within `accuracy` millimetres of the ground `left` makes over it.
fn within(all: &Points, left: &Points, accuracy_mm: i64) {
    let ground = Surface::of(left).unwrap();
    for p in all.points() {
        let q = p.corner();
        let face = ground
            .faces()
            .iter()
            .find(|f| {
                let [a, b, c] = f.corners;
                let cross = |a: [i64; 3], b: [i64; 3], c: [i64; 3]| {
                    i128::from(b[0] - a[0]) * i128::from(c[1] - a[1])
                        - i128::from(b[1] - a[1]) * i128::from(c[0] - a[0])
                };
                let d = cross(a, b, c);
                let w = [cross(q, b, c), cross(a, q, c), cross(a, b, q)];
                w.iter().all(|&w| if d > 0 { w >= 0 } else { w <= 0 })
            })
            .unwrap_or_else(|| panic!("{q:?} is under the ground"));
        let [a, b, c] = face.corners;
        // The plane's height at q, in floating point: only to check the bound, with room for its
        // rounding.
        let det = ((b[0] - a[0]) as f64) * ((c[1] - a[1]) as f64)
            - ((b[1] - a[1]) as f64) * ((c[0] - a[0]) as f64);
        let wa = ((b[0] - q[0]) as f64) * ((c[1] - q[1]) as f64)
            - ((b[1] - q[1]) as f64) * ((c[0] - q[0]) as f64);
        let wb = ((q[0] - a[0]) as f64) * ((c[1] - a[1]) as f64)
            - ((q[1] - a[1]) as f64) * ((c[0] - a[0]) as f64);
        let wc = det - wa - wb;
        let z = (wa * a[2] as f64 + wb * b[2] as f64 + wc * c[2] as f64) / det;
        let off = (z - q[2] as f64).abs() / MM as f64;
        assert!(off <= accuracy_mm as f64 + 1e-6, "{q:?} is {off} mm off");
    }
}

#[test]
fn a_flat_grid_keeps_only_its_corners() {
    // A 6 by 6 flat grid: every inner point and every point along a side lies on the ground the
    // others make; only the outline's corners stay, and the sides' points too, since they are
    // corners of the outline (every point on the hull's edges is one).
    let flat = grid(6, |_, _| 0);
    let left = simplify(&flat, Length::from_steps(0)).unwrap();
    assert_eq!(left.len(), 20, "the 20 points round the edge, none inside");
    for p in left.points() {
        let (x, y) = (p.at.x / MM / 1000, p.at.y / MM / 1000);
        assert!(x == 0 || x == 5 || y == 0 || y == 5, "{x} {y}");
    }
    within(&flat, &left, 0);
}

#[test]
fn an_even_slope_is_flat_ground_too() {
    // z = 100 x + 50 y mm: one plane, so the inner points all go.
    let slope = grid(5, |x, y| 100 * x + 50 * y);
    let left = simplify(&slope, Length::from_steps(0)).unwrap();
    assert_eq!(left.len(), 16);
    within(&slope, &left, 0);
}

#[test]
fn a_hill_keeps_its_top_and_stays_within_the_accuracy() {
    // A cone 3 m high over a 9 by 9 grid: its top at the middle stays at any accuracy under its
    // height; with 50 mm allowed, points go, and every one taken away is within 50 mm.
    let hill = grid(9, |x, y| {
        let d = (((x - 4) * (x - 4) + (y - 4) * (y - 4)) as f64).sqrt();
        (3000.0 - 600.0 * d).max(0.0).round() as i64
    });
    for accuracy in [0, 50, 500] {
        let left = simplify(&hill, Length::from_steps(accuracy * MM)).unwrap();
        assert!(
            left.at(Point {
                x: 4000 * MM,
                y: 4000 * MM
            })
            .is_some(),
            "the top stays at {accuracy} mm"
        );
        // A cone rounded to whole millimetres has no inner point exactly on its neighbours'
        // ground, so at 0 mm none goes; at 50 mm and 500 mm some do.
        if accuracy == 0 {
            assert_eq!(left.len(), hill.len());
        } else {
            assert!(left.len() < hill.len(), "some go at {accuracy} mm");
        }
        within(&hill, &left, accuracy);
    }
    let coarse = simplify(&hill, Length::from_steps(500 * MM)).unwrap();
    let fine = simplify(&hill, Length::from_steps(50 * MM)).unwrap();
    assert!(coarse.len() <= fine.len());
}

#[test]
fn the_outline_is_kept_and_order_does_not_matter() {
    let wavy = |x: i64, y: i64| ((x * 37 + y * 91) % 23) * 10;
    let points = grid(7, wavy);
    let left = simplify(&points, Length::from_steps(40 * MM)).unwrap();
    let outline = |p: &Points| Surface::of(p).unwrap().outline().to_vec();
    assert_eq!(outline(&left), outline(&points));
    within(&points, &left, 40);
    // The same points in reverse give the same points left.
    let mut reversed: Vec<SitePoint> = points.points().to_vec();
    reversed.reverse();
    let again = simplify(&Points::new(reversed).unwrap(), Length::from_steps(40 * MM)).unwrap();
    assert_eq!(again, left);
    // Simplified again at the same accuracy, nothing more goes that would stray.
    let twice = simplify(&left, Length::from_steps(40 * MM)).unwrap();
    within(&left, &twice, 40);
}

#[test]
fn an_accuracy_out_of_range_is_refused_in_words() {
    let flat = grid(3, |_, _| 0);
    assert_eq!(
        simplify(&flat, Length::from_steps(-1)),
        Err(SiteError::Accuracy)
    );
    assert_eq!(
        simplify(&flat, Length::from_steps(MOST_ACCURACY.steps() + 1)),
        Err(SiteError::Accuracy)
    );
    assert!(simplify(&flat, MOST_ACCURACY).is_ok());
    assert_eq!(
        SiteError::Accuracy.to_string(),
        format!("a surface is simplified to an accuracy from 0 to {MOST_ACCURACY}")
    );
    // Too few points to make ground is the surface's own refusal.
    let two = Points::new(vec![pt(0, 0, 0), pt(1000, 0, 0)]).unwrap();
    assert!(simplify(&two, Length::from_steps(0)).is_err());
}

#[test]
fn every_point_taken_away_stays_within_the_accuracy_on_rough_ground() {
    // Rough grids of 8 by 8 points, each height a pseudo-random number of millimetres (a linear
    // congruential generator, the same every run), simplified at several accuracies: a point taken
    // away early must stay within the accuracy after its neighbours go in later passes too.
    let mut seed: u64 = 2_026;
    let mut next = |n: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        i64::try_from((seed >> 33) % n).unwrap()
    };
    for _ in 0..12 {
        let heights: Vec<i64> = (0..64).map(|_| next(1_200)).collect();
        let rough = grid(8, |x, y| heights[usize::try_from(x * 8 + y).unwrap()]);
        for accuracy in [100, 300, 600, 900] {
            let left = simplify(&rough, Length::from_steps(accuracy * MM)).unwrap();
            within(&rough, &left, accuracy);
        }
    }
}
