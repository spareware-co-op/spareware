//! Sketch mode's loose lines made into a floor's loops: in any order, either way round; the
//! other program's four refusals in its own words, each naming the lines it is about.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_slabs::lines::{Fault, SketchLine, crossing, loops};
use construct_slabs::{Boundary, Corner};
use construct_solver::Point;
use kit_core::Id;

fn line(id: &str, from: (i64, i64), to: (i64, i64)) -> SketchLine {
    SketchLine {
        id: Id::parse(id).unwrap(),
        from: Point {
            x: from.0,
            y: from.1,
        },
        to: Point { x: to.0, y: to.1 },
    }
}

fn ids(lines: &[Id]) -> Vec<String> {
    lines.iter().map(ToString::to_string).collect()
}

fn walked(corners: &[Corner]) -> Vec<(String, i64, i64)> {
    corners
        .iter()
        .map(|c| (c.id.as_ref().unwrap().to_string(), c.at.x, c.at.y))
        .collect()
}

/// A 10 by 10 square drawn out of order, two of its lines the wrong way round.
fn square() -> Vec<SketchLine> {
    vec![
        line("top", (0, 10), (10, 10)),
        line("bottom", (0, 0), (10, 0)),
        line("left", (0, 0), (0, 10)),
        line("right", (10, 10), (10, 0)),
    ]
}

#[test]
fn loose_lines_make_one_loop_anticlockwise_each_edge_named_by_its_line() {
    let (outer, holes) = loops(&square()).unwrap();
    assert_eq!(holes.len(), 0);
    assert_eq!(
        walked(&outer),
        [
            ("top".to_owned(), 10, 10),
            ("left".to_owned(), 0, 10),
            ("bottom".to_owned(), 0, 0),
            ("right".to_owned(), 10, 0),
        ]
    );
    let boundary = Boundary::from_corners(&outer, &holes).unwrap();
    let edges: Vec<String> = boundary.outer().iter().map(|s| s.id.to_string()).collect();
    assert_eq!(edges, ["top", "left", "bottom", "right"]);
}

#[test]
fn a_loop_inside_is_a_hole_walked_clockwise() {
    let mut lines = vec![line("h1", (3, 3), (3, 6)), line("h2", (6, 6), (3, 6))];
    lines.extend(square());
    lines.extend([line("h3", (6, 3), (6, 6)), line("h4", (3, 3), (6, 3))]);
    let (outer, holes) = loops(&lines).unwrap();
    assert_eq!(outer.len(), 4);
    assert_eq!(
        walked(&holes[0]),
        [
            ("h1".to_owned(), 3, 3),
            ("h2".to_owned(), 3, 6),
            ("h3".to_owned(), 6, 6),
            ("h4".to_owned(), 6, 3),
        ]
    );
    assert!(Boundary::from_corners(&outer, &holes).is_ok());
}

#[test]
fn a_side_drawn_as_two_lines_in_one_line_is_two_edges() {
    let mut lines = square();
    lines[1] = line("bottom-a", (0, 0), (4, 0));
    lines.push(line("bottom-b", (10, 0), (4, 0)));
    let (outer, _) = loops(&lines).unwrap();
    assert_eq!(outer.len(), 5);
}

#[test]
fn no_line_is_the_sketch_is_empty() {
    let fault = loops(&[]).unwrap_err();
    assert_eq!(fault, Fault::Empty);
    assert_eq!(fault.to_string(), "Sketch is empty.");
    assert_eq!(fault.lines().len(), 0);
}

#[test]
fn a_gap_names_the_lines_open_on_one_end() {
    let lines = &square()[..3];
    let fault = loops(lines).unwrap_err();
    assert_eq!(
        fault.to_string(),
        "Lines must be in closed loops. The highlighted lines are open on one end."
    );
    assert_eq!(ids(fault.lines()), ["top", "bottom"]);
}

#[test]
fn a_line_of_no_length_is_open() {
    let mut lines = square();
    lines.push(line("dot", (20, 20), (20, 20)));
    assert_eq!(
        loops(&lines).unwrap_err(),
        Fault::Open(vec![Id::parse("dot").unwrap()])
    );
}

#[test]
fn lines_crossing_or_ending_on_another_or_three_at_an_end_intersect() {
    let words = "Lines cannot intersect each other. The highlighted lines currently intersect.";
    let mut crossing = square();
    crossing.push(line("across", (5, -5), (5, 15)));
    let fault = loops(&crossing).unwrap_err();
    assert_eq!(fault.to_string(), words);
    assert_eq!(ids(fault.lines()), ["top", "bottom", "across"]);

    let mut tee = square();
    tee.push(line("stem", (5, 0), (5, 5)));
    assert_eq!(ids(loops(&tee).unwrap_err().lines()), ["bottom", "stem"]);

    let mut three = square();
    three.push(line("diagonal", (0, 0), (10, 10)));
    let fault = loops(&three).unwrap_err();
    assert!(matches!(fault, Fault::Intersect(_)));
    assert_eq!(
        ids(fault.lines()),
        ["top", "bottom", "left", "right", "diagonal"]
    );
}

#[test]
fn lines_over_each_other_overlap_and_only_by_a_length() {
    let mut over = square();
    over.push(line("again", (2, 0), (12, 0)));
    let fault = loops(&over).unwrap_err();
    assert_eq!(fault.to_string(), "Cannot have overlapping lines.");
    assert_eq!(ids(fault.lines()), ["bottom", "again"]);
    // Two lines in one line meeting end to end only, beyond the square: not an overlap but open.
    let mut beyond = square();
    beyond.push(line("on", (10, 0), (14, 0)));
    assert!(matches!(loops(&beyond).unwrap_err(), Fault::Intersect(_)));
}

#[test]
fn loops_side_by_side_and_a_loop_in_a_hole_are_floors_of_their_own() {
    let mut apart = square();
    apart.extend([
        line("b1", (20, 0), (30, 0)),
        line("b2", (30, 0), (30, 10)),
        line("b3", (30, 10), (20, 10)),
        line("b4", (20, 10), (20, 0)),
    ]);
    let fault = loops(&apart).unwrap_err();
    assert!(matches!(fault, Fault::Separate(_)));
    assert_eq!(fault.lines().len(), 8);

    let mut island = vec![
        line("o1", (-10, -10), (20, -10)),
        line("o2", (20, -10), (20, 20)),
        line("o3", (20, 20), (-10, 20)),
        line("o4", (-10, 20), (-10, -10)),
    ];
    island.extend(square());
    island.extend([
        line("i1", (3, 3), (6, 3)),
        line("i2", (6, 3), (6, 6)),
        line("i3", (6, 6), (3, 6)),
        line("i4", (3, 6), (3, 3)),
    ]);
    let fault = loops(&island).unwrap_err();
    assert!(matches!(fault, Fault::Island(_)));
    assert_eq!(ids(fault.lines()), ["i1", "i2", "i3", "i4"]);
}

fn p(x: i64, y: i64) -> Point {
    Point { x, y }
}

#[test]
fn lines_cross_where_their_extensions_meet_to_the_nearest_step() {
    // Two picked lines short of their corner: extended, they meet there.
    assert_eq!(
        crossing((p(0, 5), p(80, 5)), (p(95, 10), p(95, 60))),
        Some(p(95, 5))
    );
    // At an angle: (0,0)-(3,1) and (0,1)-(1,0) cross at (3/4, 1/4): the nearest step is (1, 0).
    assert_eq!(
        crossing((p(0, 0), p(3, 1)), (p(0, 1), p(1, 0))),
        Some(p(1, 0))
    );
    // A half rounds away from zero, either side of it.
    assert_eq!(
        crossing((p(0, 0), p(2, 1)), (p(1, -5), p(1, 5))),
        Some(p(1, 1))
    );
    assert_eq!(
        crossing((p(0, 0), p(-2, -1)), (p(-1, -5), p(-1, 5))),
        Some(p(-1, -1))
    );
    // Parallel lines never cross, one line over the other neither.
    assert_eq!(crossing((p(0, 0), p(10, 0)), (p(0, 5), p(10, 5))), None);
    assert_eq!(crossing((p(0, 0), p(10, 0)), (p(20, 0), p(30, 0))), None);
}
