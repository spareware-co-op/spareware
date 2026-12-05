//! Intersection: where two items cross or touch, exactly, each point on both; checked by hand and
//! against floating point over many generated pairs.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::many_single_char_names,
    reason = "test code; the rules are for the crate's own code, and the oracle names points as a drawing would"
)]

mod common;

use common::{
    MM, arc, circle, find, found, mm, points, rounds_to, segment, st, wall, whole_line, xy,
};
use construct_snap::{Class, Item, Of};

fn crossings(items: Vec<Item>, pointer: construct_grids::Point, reach: i64) -> Vec<[i64; 2]> {
    points(&find(
        items,
        &common::ask(pointer, reach, &["intersection"]),
    ))
}

#[test]
fn two_walls_cross_at_a_whole_point() {
    let items = vec![
        wall(mm(0, 0), mm(2000, 2000)),
        wall(mm(0, 2000), mm(2000, 0)),
    ];
    let snaps = find(
        items,
        &common::ask(mm(990, 1010), 50 * MM, &["intersection"]),
    );
    assert_eq!(
        found(&snaps),
        vec![("intersection", [1000 * MM, 1000 * MM])]
    );
    assert_eq!(snaps[0].items, vec![0, 1]);
    assert_eq!(snaps[0].class, Class::Point);
    assert_eq!(snaps[0].name, "Intersection");
}

#[test]
fn a_crossing_off_the_grid_is_its_nearest_step_a_half_rounding_up() {
    // y = x / 3 meets x = 1 at y = 1/3 -> 0; x = 2 at y = 2/3 -> 1. Lines in steps.
    let slope = wall(st(0, 0), st(30, 10));
    assert_eq!(
        crossings(vec![slope.clone(), wall(st(1, -5), st(1, 5))], st(1, 0), 10),
        vec![[1, 0]]
    );
    assert_eq!(
        crossings(vec![slope, wall(st(2, -5), st(2, 5))], st(2, 1), 10),
        vec![[2, 1]]
    );
    // y = x / 2 meets x = 3 at y = 1.5 -> 2, and x = -3 at y = -1.5 -> -1.
    let half = wall(st(-30, -15), st(30, 15));
    assert_eq!(
        crossings(vec![half.clone(), wall(st(3, -5), st(3, 5))], st(3, 2), 10),
        vec![[3, 2]]
    );
    assert_eq!(
        crossings(vec![half, wall(st(-3, -5), st(-3, 5))], st(-3, -1), 10),
        vec![[-3, -1]]
    );
}

#[test]
fn an_end_on_another_segment_counts_and_segments_that_stop_short_do_not() {
    let t = vec![
        wall(mm(0, 0), mm(2000, 0)),
        wall(mm(1000, 0), mm(1000, 1000)),
    ];
    assert_eq!(crossings(t, mm(1000, 10), 50 * MM), vec![[1000 * MM, 0]]);
    let short = vec![
        wall(mm(0, 0), mm(2000, 0)),
        wall(mm(1000, 1), mm(1000, 1000)),
    ];
    assert_eq!(crossings(short, mm(1000, 10), 50 * MM), common::NO_POINTS);
    let past = vec![
        wall(mm(0, 0), mm(999, 0)),
        wall(mm(1000, -10), mm(1000, 1000)),
    ];
    assert_eq!(crossings(past, mm(1000, 0), 50 * MM), common::NO_POINTS);
}

#[test]
fn parallel_and_overlapping_segments_cross_nowhere() {
    let parallel = vec![wall(mm(0, 0), mm(2000, 0)), wall(mm(0, 10), mm(2000, 10))];
    assert_eq!(crossings(parallel, mm(1000, 5), 50 * MM), common::NO_POINTS);
    let along = vec![wall(mm(0, 0), mm(2000, 0)), wall(mm(1000, 0), mm(3000, 0))];
    assert_eq!(crossings(along, mm(1500, 0), 50 * MM), common::NO_POINTS);
}

#[test]
fn a_wall_crosses_a_grid_line() {
    let items = vec![
        wall(mm(0, 0), mm(6000, 0)),
        segment(Of::GRID, mm(3000, -2000), mm(3000, 2000)),
    ];
    assert_eq!(
        crossings(items, mm(3010, 10), 50 * MM),
        vec![[3000 * MM, 0]]
    );
}

#[test]
fn a_segment_meets_a_circle_twice_and_touches_it_once() {
    let r = 5 * MM;
    // Through the centre: (-r, 0) and (r, 0), exact.
    let across = vec![
        circle(Of::ELEMENT, st(0, 0), r),
        wall(st(-2 * r, 0), st(2 * r, 0)),
    ];
    assert_eq!(crossings(across, st(0, 0), 2 * r), vec![[-r, 0], [r, 0]]);
    // Touching the top: one point.
    let touch = vec![
        circle(Of::ELEMENT, st(0, 0), r),
        wall(st(-2 * r, r), st(2 * r, r)),
    ];
    assert_eq!(crossings(touch, st(0, r), r), vec![[0, r]]);
    // Above the circle: none.
    let above = vec![
        circle(Of::ELEMENT, st(0, 0), r),
        wall(st(-2 * r, r + 1), st(2 * r, r + 1)),
    ];
    assert_eq!(crossings(above, st(0, r), r), common::NO_POINTS);
    // A line at y = 1 m through a circle of radius 2 m: x = +- sqrt(3) m, irrational.
    let r = 2000 * MM;
    let chord = vec![
        circle(Of::ELEMENT, st(0, 0), r),
        wall(st(-r, 1000 * MM), st(r, 1000 * MM)),
    ];
    let got = crossings(chord, st(0, 1000 * MM), r);
    let x = 3f64.sqrt() * 1000.0 * MM as f64;
    assert_eq!(got.len(), 2);
    assert!(rounds_to(got[0], [-x, 1000.0 * MM as f64]));
    assert!(rounds_to(got[1], [x, 1000.0 * MM as f64]));
}

#[test]
fn a_segment_that_stops_inside_a_circle_meets_it_once() {
    let r = 1000 * MM;
    let items = vec![
        circle(Of::ELEMENT, st(0, 0), r),
        wall(st(0, 0), st(2 * r, 0)),
    ];
    assert_eq!(crossings(items, st(r, 0), r), vec![[r, 0]]);
}

#[test]
fn a_segment_meets_only_the_part_of_a_circle_an_arc_keeps() {
    let r = 1000 * MM;
    // The upper half arc, crossed by a vertical line at x = 0: only the top.
    let items = vec![
        arc(Of::ELEMENT, st(0, 0), r, st(r, 0), st(-r, 0)),
        wall(st(0, -2 * r), st(0, 2 * r)),
    ];
    assert_eq!(crossings(items, st(0, 0), 2 * r), vec![[0, r]]);
}

#[test]
fn two_circles_meet_twice_touch_once_or_not_at_all() {
    let r = 5 * MM;
    // Centres 6 mm apart, radius 5 mm: meet at x = 3 mm, y = +- 4 mm.
    let two = vec![
        circle(Of::ELEMENT, mm(0, 0), r),
        circle(Of::ELEMENT, mm(6, 0), r),
    ];
    assert_eq!(
        crossings(two, mm(3, 0), 5 * MM),
        vec![[3 * MM, -4 * MM], [3 * MM, 4 * MM]]
    );
    // Centres 10 mm apart: touch at (5, 0).
    let touch = vec![
        circle(Of::ELEMENT, mm(0, 0), r),
        circle(Of::ELEMENT, mm(10, 0), r),
    ];
    assert_eq!(crossings(touch, mm(5, 0), 5 * MM), vec![[5 * MM, 0]]);
    // Apart, one inside the other, and one centre: none.
    let apart = vec![
        circle(Of::ELEMENT, mm(0, 0), r),
        circle(Of::ELEMENT, mm(11, 0), r),
    ];
    assert_eq!(crossings(apart, mm(5, 0), 10 * MM), common::NO_POINTS);
    let inside = vec![
        circle(Of::ELEMENT, mm(0, 0), r),
        circle(Of::ELEMENT, mm(1, 0), MM),
    ];
    assert_eq!(crossings(inside, mm(0, 0), 10 * MM), common::NO_POINTS);
    let one_centre = vec![
        circle(Of::ELEMENT, mm(0, 0), r),
        circle(Of::ELEMENT, mm(0, 0), 2 * MM),
    ];
    assert_eq!(crossings(one_centre, mm(0, 0), 10 * MM), common::NO_POINTS);
}

#[test]
fn an_arc_meets_a_circle_only_where_the_arc_is() {
    let r = 5 * MM;
    let items = vec![
        arc(Of::ELEMENT, mm(0, 0), r, mm(5, 0), mm(-5, 0)),
        circle(Of::ELEMENT, mm(6, 0), r),
    ];
    assert_eq!(crossings(items, mm(3, 0), 5 * MM), vec![[3 * MM, 4 * MM]]);
}

#[test]
fn a_crossing_out_of_reach_is_not_found() {
    let items = vec![
        wall(mm(0, 0), mm(2000, 2000)),
        wall(mm(0, 2000), mm(2000, 0)),
    ];
    assert_eq!(crossings(items, mm(1100, 1000), 50 * MM), common::NO_POINTS);
}

/// A small generator, the same on every run.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, below: i64) -> i64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % below as u64) as i64
    }
}

#[test]
fn generated_crossings_are_the_nearest_steps_to_the_true_ones() {
    let mut g = Lcg(7);
    let span = 40_000_000; // about 6 m
    let mut checked = 0;
    for _ in 0..400 {
        let p = |g: &mut Lcg| st(g.next(2 * span) - span, g.next(2 * span) - span);
        let (a, b, c, d) = (p(&mut g), p(&mut g), p(&mut g), p(&mut g));
        if a == b || c == d {
            continue;
        }
        let centre = p(&mut g);
        let r = 1 + g.next(span);
        let items = vec![wall(a, b), wall(c, d), circle(Of::ELEMENT, centre, r)];
        let [ax, ay] = xy(a).map(|v| v as f64);
        let [bx, by] = xy(b).map(|v| v as f64);
        let [cx, cy] = xy(c).map(|v| v as f64);
        let [dx, dy] = xy(d).map(|v| v as f64);
        let [ox, oy] = xy(centre).map(|v| v as f64);
        let r = r as f64;
        // Segment and segment.
        let den = (bx - ax) * (dy - cy) - (by - ay) * (dx - cx);
        let t = ((cx - ax) * (dy - cy) - (cy - ay) * (dx - cx)) / den;
        let s = ((cx - ax) * (by - ay) - (cy - ay) * (bx - ax)) / den;
        let mut want: Vec<[f64; 2]> = Vec::new();
        let size = ((bx - ax).hypot(by - ay)) * ((dx - cx).hypot(dy - cy));
        if den.abs() > 1e-3 * size
            && (1e-9..=1.0 - 1e-9).contains(&t)
            && (1e-9..=1.0 - 1e-9).contains(&s)
        {
            want.push([ax + t * (bx - ax), ay + t * (by - ay)]);
        }
        // Each segment and the circle.
        for ([px, py], [qx, qy]) in [([ax, ay], [bx, by]), ([cx, cy], [dx, dy])] {
            let (ex, ey) = (qx - px, qy - py);
            let (wx, wy) = (px - ox, py - oy);
            let aa = ex * ex + ey * ey;
            let bb = wx * ex + wy * ey;
            let disc = bb * bb - aa * (wx * wx + wy * wy - r * r);
            if disc > 1e-6 * bb.abs().max(1.0) * bb.abs().max(1.0) {
                for sign in [-1.0, 1.0] {
                    let t = (-bb + sign * disc.sqrt()) / aa;
                    if (1e-9..=1.0 - 1e-9).contains(&t) {
                        want.push([px + t * ex, py + t * ey]);
                    }
                }
            }
        }
        for truth in want {
            let pointer = st(truth[0].round() as i64, truth[1].round() as i64);
            let got = crossings(items.clone(), pointer, 4);
            assert!(
                got.iter().any(|&g| rounds_to(g, truth)),
                "{truth:?} not among {got:?} for {a:?} {b:?} {c:?} {d:?} {centre:?} {r}"
            );
            checked += 1;
        }
    }
    assert!(checked > 200, "only {checked} crossings were checked");
}

#[test]
fn generated_circles_cross_at_the_nearest_steps_to_the_true_points() {
    let mut g = Lcg(11);
    let span = 40_000_000; // about 6 m
    let mut checked = 0;
    for _ in 0..600 {
        let c1 = [g.next(2 * span) - span, g.next(2 * span) - span];
        let c2 = [g.next(2 * span) - span, g.next(2 * span) - span];
        let (r1, r2) = (1 + g.next(span), 1 + g.next(span));
        if c1 == c2 {
            continue;
        }
        let items = vec![
            circle(Of::ELEMENT, st(c1[0], c1[1]), r1),
            circle(Of::ELEMENT, st(c2[0], c2[1]), r2),
        ];
        let [x1, y1] = c1.map(|v| v as f64);
        let [x2, y2] = c2.map(|v| v as f64);
        let (r1, r2) = (r1 as f64, r2 as f64);
        let (ex, ey) = (x2 - x1, y2 - y1);
        let l = ex * ex + ey * ey;
        let k = r1 * r1 - r2 * r2 + l;
        let disc = 4.0 * r1 * r1 * l - k * k;
        // Well clear of touching, where floats are good.
        if disc <= 1e-6 * k * k {
            continue;
        }
        let root = disc.sqrt();
        for side in [-1.0, 1.0] {
            let truth = [
                x1 + (ex * k - side * ey * root) / (2.0 * l),
                y1 + (ey * k + side * ex * root) / (2.0 * l),
            ];
            let pointer = st(truth[0].round() as i64, truth[1].round() as i64);
            let got = crossings(items.clone(), pointer, 4);
            assert!(
                got.iter().any(|&g| rounds_to(g, truth)),
                "{truth:?} not among {got:?} for {c1:?} {r1} {c2:?} {r2}"
            );
            checked += 1;
        }
    }
    assert!(checked > 150, "only {checked} crossings were checked");
}

#[test]
fn whole_lines_cross_each_other_and_walls() {
    // Two whole grid lines through the origin, along x and along y: no ends, so no boxes, and
    // they cross at the origin.
    let grids = vec![
        whole_line(Of::GRID, mm(0, 0), [1, 0]),
        whole_line(Of::GRID, mm(0, 0), [0, 1]),
    ];
    assert_eq!(
        found(&find(
            grids,
            &common::ask(mm(1, 1), 50 * MM, &["intersection"])
        )),
        vec![("intersection", [0, 0])]
    );
    // A wall crossing a whole reference plane upright through x = 1 m: at (1, 0) m.
    let items = vec![
        wall(mm(0, 0), mm(2000, 0)),
        whole_line(Of::REFERENCE_PLANE, mm(1000, -3000), [0, 1]),
    ];
    let snaps = find(
        items.clone(),
        &common::ask(mm(1003, 4), 50 * MM, &["intersection"]),
    );
    assert_eq!(found(&snaps), vec![("intersection", [1000 * MM, 0])]);
    assert_eq!(snaps[0].items, vec![0, 1]);
    // Half a metre along the wall the plane is out of reach: nothing.
    assert_eq!(
        find(items, &common::ask(mm(1500, 4), 50 * MM, &["intersection"])),
        common::NO_SNAPS
    );
}

#[test]
fn the_intersection_is_named_typed_and_drawn() {
    // An x, each stroke from corner to corner of a square 14 across.
    let h = 7;
    let glyph = [
        common::stroke_line(&[[-h, -h], [h, h]]),
        common::stroke_line(&[[-h, h], [h, -h]]),
    ];
    assert_eq!(
        common::kind_json("intersection"),
        serde_json::json!({ "id": "intersection", "name": "Intersection", "keys": "si", "rank": 60,
                "glyph": glyph })
    );
}
