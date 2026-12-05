//! Auto dimensions (CON-A9-F1-P3): the string one step makes from the references it may take, in
//! order along its line, exactly, one at each place; the line it lies on; and the exact tests that
//! choose what a step takes. Written against this crate's own types only: where each reference is
//! comes from a table, so the same tests judge the model behind the locator whichever engine
//! answers.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::too_many_lines,
    clippy::assert_is_empty,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_dimensions::{
    Candidate, Curve, Dimension, DimensionError, Direction, Edge, Feature, Layout, Located, Locus,
    MAX_REFERENCES, NONE_KEY, OpeningPart, Rank, Reference, SAME_PLACE, Side, Sweep, WallPart,
    What, auto_string, between, covers, crosses, layout_along, measure, parallel, square,
    square_to,
};
use construct_grids::Point;
use construct_params::Length;
use kit_core::Id;

fn id(text: &str) -> Id {
    Id::parse(text).unwrap()
}

fn mm(mm: i32) -> Length {
    Length::from_mm(mm)
}

fn steps(steps: i64) -> Length {
    Length::from_steps(steps)
}

/// A line running along y through `x` steps: a wall face, a grid or an end seen across a
/// horizontal string.
fn across_x(x: i64) -> Locus {
    Locus::line(Point::new(steps(x), mm(0)), mm(0), mm(3000))
}

fn candidate(name: &str, feature: Feature, locus: Locus, rank: Rank) -> Candidate {
    Candidate {
        reference: Reference::new(id(name), feature),
        locus,
        rank,
    }
}

fn face(name: &str, side: Side, x: i64) -> Candidate {
    candidate(name, Feature::WallFace(side), across_x(x), Rank::Wall)
}

fn grid(name: &str, x: i64) -> Candidate {
    candidate(name, Feature::GridLine, across_x(x), Rank::Grid)
}

fn end(name: &str, edge: Edge, x: i64) -> Candidate {
    candidate(name, Feature::WallEnd(edge), across_x(x), Rank::End)
}

fn door(name: &str, x: i64) -> Candidate {
    candidate(
        name,
        Feature::Centre,
        Locus::Point(Point::new(steps(x), mm(0))),
        Rank::Opening,
    )
}

fn along_x() -> Layout {
    Layout::horizontal(mm(-1000)).unwrap()
}

fn names(references: &[Reference]) -> Vec<String> {
    references.iter().map(Reference::describe).collect()
}

fn refused(result: Result<Vec<Reference>, DimensionError>) -> String {
    match result {
        Err(error) => error.to_string(),
        Ok(references) => panic!("not refused: {:?}", names(&references)),
    }
}

const MM: i64 = 6400;

#[test]
fn what_a_step_measures_is_named_by_the_keys_the_command_takes() {
    for what in What::ALL {
        assert_eq!(What::from_key(what.key()), Some(what));
    }
    for part in OpeningPart::ALL {
        assert_eq!(OpeningPart::from_key(part.key()), Some(part));
    }
    for part in WallPart::ALL {
        assert_eq!(WallPart::from_key(part.key()), Some(part));
    }
    let keys: Vec<&str> = What::ALL.into_iter().map(What::key).collect();
    assert_eq!(keys, ["openings", "walls", "grid"]);
    let keys: Vec<&str> = OpeningPart::ALL.into_iter().map(OpeningPart::key).collect();
    assert_eq!(keys, ["centres", "edges"]);
    let keys: Vec<&str> = WallPart::ALL.into_iter().map(WallPart::key).collect();
    assert_eq!(keys, ["faces", "centres", "lines"]);
    assert_eq!(NONE_KEY, "none");
    for unknown in ["", "none", "Openings", "wall", "centre", "face"] {
        assert_eq!(What::from_key(unknown), None);
        assert_eq!(OpeningPart::from_key(unknown), None);
        assert_eq!(WallPart::from_key(unknown), None);
    }
}

#[test]
fn each_part_takes_the_features_it_names() {
    assert_eq!(OpeningPart::Centres.features(), [Feature::Centre]);
    assert_eq!(
        OpeningPart::Edges.features(),
        [Feature::Edge(Edge::Start), Feature::Edge(Edge::End)]
    );
    assert_eq!(
        WallPart::Faces.features(),
        [
            Feature::WallFace(Side::Exterior),
            Feature::WallFace(Side::Interior)
        ]
    );
    assert_eq!(WallPart::Centres.features(), [Feature::WallCentre]);
    assert_eq!(WallPart::Lines.features(), [Feature::WallLine]);
}

#[test]
fn the_new_features_are_named_as_the_model_names_them() {
    assert_eq!(Feature::WallCentre.key(), "wall.centre");
    assert_eq!(Feature::WallEnd(Edge::Start).key(), "wall.end.start");
    assert_eq!(Feature::WallEnd(Edge::End).key(), "wall.end.end");
    assert_eq!(
        Reference::new(id("W-1"), Feature::WallCentre).describe(),
        "the centre line of W-1"
    );
    assert_eq!(
        Reference::new(id("W-1"), Feature::WallEnd(Edge::Start)).describe(),
        "the start of W-1"
    );
    assert_eq!(
        Reference::new(id("W-1"), Feature::WallEnd(Edge::End)).describe(),
        "the end of W-1"
    );
    for feature in [
        Feature::WallCentre,
        Feature::WallEnd(Edge::Start),
        Feature::WallEnd(Edge::End),
    ] {
        assert_eq!(feature.noun(), "wall");
        assert_eq!(Feature::from_key(feature.key()), Some(feature));
    }
}

#[test]
fn a_string_runs_horizontal_vertical_or_aligned_with_the_way_it_measures() {
    let through = Point::mm(1000, 2000);
    assert_eq!(
        layout_along([7, 0], through).unwrap(),
        Layout::horizontal(mm(2000)).unwrap()
    );
    assert_eq!(
        layout_along([-7, 0], through).unwrap(),
        Layout::horizontal(mm(2000)).unwrap()
    );
    assert_eq!(
        layout_along([0, -3], through).unwrap(),
        Layout::vertical(mm(1000)).unwrap()
    );
    assert_eq!(
        layout_along([3, 4], through).unwrap(),
        Layout::aligned(through, Direction::new(steps(3), steps(4)).unwrap()).unwrap()
    );
    assert_eq!(
        layout_along([0, 0], through),
        Err(DimensionError::ZeroDirection)
    );
    assert_eq!(square_to([3, 4]), Some([4, -3]));
    assert_eq!(square_to([0, 1]), Some([1, 0]));
    assert_eq!(square_to([1, 0]), Some([0, -1]));
    assert_eq!(square_to([i64::MIN, 5]), None);
}

#[test]
fn the_string_is_in_order_along_its_line_whatever_order_the_references_come_in() {
    let candidates = vec![
        face("W-2", Side::Interior, 5000 * MM),
        door("D-1", 2500 * MM),
        end("W-1", Edge::Start, 0),
        grid("G-1", 7000 * MM),
        face("W-2", Side::Exterior, 5200 * MM),
    ];
    let expected = [
        "the start of W-1",
        "the centre of D-1",
        "the interior face of W-2",
        "the exterior face of W-2",
        "the grid line G-1",
    ];
    let mut reversed = candidates.clone();
    reversed.reverse();
    let mut turned = candidates.clone();
    turned.rotate_left(2);
    for order in [candidates, reversed, turned] {
        let references = auto_string(&along_x(), &order).unwrap();
        assert_eq!(names(&references), expected);
    }
}

#[test]
fn the_string_measures_what_its_references_say_exactly() {
    let candidates = [
        end("W-1", Edge::Start, 0),
        door("D-1", 2500 * MM),
        face("W-2", Side::Interior, 5000 * MM + 1),
    ];
    let references = auto_string(&along_x(), &candidates).unwrap();
    let mut located = Located::new();
    for candidate in &candidates {
        located.set(candidate.reference.clone(), Ok(candidate.locus));
    }
    let dimension = Dimension::new(id("DIM-1"), id("V-1"), along_x(), references).unwrap();
    let measured = measure(&dimension, &located);
    let values: Vec<Option<i64>> = measured
        .segments
        .iter()
        .map(|segment| segment.value.map(Length::steps))
        .collect();
    assert_eq!(values, [Some(2500 * MM), Some(2500 * MM + 1)]);
    assert!(measured.segments.iter().all(|segment| segment.exact));
    assert!(measured.unusable.is_empty());
}

#[test]
fn the_string_follows_a_slanted_line_exactly() {
    // A wall running (3, 4): its ends and a door's centre, measured along it on a line beside it.
    let direction = [3 * MM, 4 * MM];
    let at = |s: i64| Point::new(steps(3 * MM * s), steps(4 * MM * s));
    let square = square_to(direction).unwrap();
    let across = |s: i64| Locus::Line {
        through: at(s),
        direction: square,
    };
    let candidates = [
        candidate("W-1", Feature::WallEnd(Edge::End), across(1000), Rank::End),
        candidate("W-1", Feature::WallEnd(Edge::Start), across(0), Rank::End),
        candidate("D-1", Feature::Centre, Locus::Point(at(400)), Rank::Opening),
    ];
    let layout = layout_along(direction, Point::mm(-800, 600)).unwrap();
    let references = auto_string(&layout, &candidates).unwrap();
    assert_eq!(
        names(&references),
        ["the start of W-1", "the centre of D-1", "the end of W-1"]
    );
    let mut located = Located::new();
    for candidate in &candidates {
        located.set(candidate.reference.clone(), Ok(candidate.locus));
    }
    let dimension = Dimension::new(id("DIM-1"), id("V-1"), layout, references).unwrap();
    let values: Vec<Option<Length>> = measure(&dimension, &located)
        .segments
        .iter()
        .map(|segment| segment.value)
        .collect();
    assert_eq!(values, [Some(mm(2000)), Some(mm(3000))]);
}

#[test]
fn references_at_one_place_are_one_and_the_best_is_kept() {
    // A grid on a wall's face, the wall's own end on the same face, and a door's edge there too.
    let candidates = [
        face("W-1", Side::Exterior, 0),
        end("W-2", Edge::Start, 0),
        candidate(
            "D-1",
            Feature::Edge(Edge::Start),
            Locus::Point(Point::new(steps(0), mm(500))),
            Rank::Opening,
        ),
        grid("G-1", 0),
        face("W-1", Side::Interior, 200 * MM),
    ];
    let references = auto_string(&along_x(), &candidates).unwrap();
    assert_eq!(
        names(&references),
        ["the grid line G-1", "the interior face of W-1"]
    );
    // Without the grid the wall is kept; without the wall, the end; without the end, the opening.
    let one = auto_string(&along_x(), candidates.get(..3).unwrap()).unwrap_err();
    assert_eq!(
        one.to_string(),
        "There is only one place there to measure to, and a dimension measures between two at least."
    );
    let rest = [
        candidates.first().unwrap().clone(),
        candidates.get(1).unwrap().clone(),
        candidates.get(2).unwrap().clone(),
        face("W-9", Side::Exterior, 900 * MM),
    ];
    let first = |from: usize| {
        names(&auto_string(&along_x(), rest.get(from..).unwrap()).unwrap())
            .into_iter()
            .next()
            .unwrap()
    };
    assert_eq!(first(0), "the exterior face of W-1");
    assert_eq!(first(1), "the start of W-2");
    assert_eq!(first(2), "the start edge of D-1");
}

#[test]
fn one_place_is_within_the_model_tolerance_of_the_first_and_no_further() {
    let tolerance = SAME_PLACE.steps();
    assert_eq!(tolerance, 64);
    let near = [
        grid("G-1", 0),
        face("W-1", Side::Exterior, tolerance),
        face("W-2", Side::Exterior, 900 * MM),
    ];
    assert_eq!(
        names(&auto_string(&along_x(), &near).unwrap()),
        ["the grid line G-1", "the exterior face of W-2"]
    );
    let far = [
        grid("G-1", 0),
        face("W-1", Side::Exterior, tolerance + 1),
        face("W-2", Side::Exterior, 900 * MM),
    ];
    assert_eq!(
        names(&auto_string(&along_x(), &far).unwrap()),
        [
            "the grid line G-1",
            "the exterior face of W-1",
            "the exterior face of W-2"
        ]
    );
    // Measured from the one kept, so a chain of near ones of one rank does not creep on.
    let chain = [
        face("W-1", Side::Exterior, 0),
        face("W-2", Side::Exterior, tolerance),
        face("W-3", Side::Exterior, 2 * tolerance),
    ];
    assert_eq!(
        names(&auto_string(&along_x(), &chain).unwrap()),
        ["the exterior face of W-1", "the exterior face of W-3"]
    );
    // The best of a place is kept wherever in the place it falls.
    let later = [
        face("W-1", Side::Exterior, 0),
        grid("G-1", tolerance),
        face("W-2", Side::Exterior, 900 * MM),
    ];
    assert_eq!(
        names(&auto_string(&along_x(), &later).unwrap()),
        ["the grid line G-1", "the exterior face of W-2"]
    );
}

#[test]
fn a_place_is_measured_from_the_reference_kept_there_so_no_segment_has_no_length() {
    let tolerance = SAME_PLACE.steps();
    // An opening at 0, a face 50 steps on and an end 100 steps on, all within 0.02 mm: the face is
    // kept for the opening's place, and the end, 50 steps from the face, is at that place too.
    let run = |end_at: i64| {
        let candidates = [
            door("D-1", 0),
            face("W-1", Side::Exterior, 50),
            end("W-2", Edge::Start, end_at),
            face("W-3", Side::Exterior, 900 * MM),
        ];
        names(&auto_string(&along_x(), &candidates).unwrap())
    };
    let one = ["the exterior face of W-1", "the exterior face of W-3"];
    assert_eq!(run(100), one);
    assert_eq!(run(50 + tolerance), one);
    // Past the tolerance of the one kept, the end is a place of its own.
    assert_eq!(
        run(50 + tolerance + 1),
        [
            "the exterior face of W-1",
            "the start of W-2",
            "the exterior face of W-3"
        ]
    );
    // A chain of near ones of one rank, their names the other way along the line, does not run on
    // into one place: W-1 is kept, W-2 is at its place, and W-3, two tolerances from it, is not.
    let chain = [
        face("W-3", Side::Exterior, 0),
        face("W-2", Side::Exterior, tolerance),
        face("W-1", Side::Exterior, 2 * tolerance),
    ];
    assert_eq!(
        names(&auto_string(&along_x(), &chain).unwrap()),
        ["the exterior face of W-3", "the exterior face of W-1"]
    );
}

#[test]
fn of_two_of_one_rank_at_one_place_the_first_by_name_is_kept_in_any_order() {
    let candidates = [
        face("W-2", Side::Exterior, 0),
        face("W-1", Side::Interior, 0),
        face("W-3", Side::Exterior, 900 * MM),
    ];
    let mut reversed = candidates.clone();
    reversed.reverse();
    for order in [&candidates, &reversed] {
        assert_eq!(
            names(&auto_string(&along_x(), order).unwrap()),
            ["the interior face of W-1", "the exterior face of W-3"]
        );
    }
}

#[test]
fn a_curve_or_a_line_along_the_string_is_refused_by_name() {
    let curve = candidate(
        "W-7",
        Feature::WallFace(Side::Exterior),
        Locus::Arc(Curve {
            centre: Point::mm(0, 0),
            radius: mm(3000),
            sweep: Sweep::Full,
        }),
        Rank::Wall,
    );
    assert_eq!(
        refused(auto_string(
            &along_x(),
            &[grid("G-1", 0), curve, grid("G-2", 900 * MM)]
        )),
        "The exterior face of W-7 is a curve: a string of linear dimensions has no straight line \
         to measure to there."
    );
    let along = candidate(
        "W-8",
        Feature::WallLine,
        Locus::line(Point::mm(0, 0), mm(3000), mm(0)),
        Rank::Wall,
    );
    assert_eq!(
        refused(auto_string(
            &along_x(),
            &[grid("G-1", 0), along, grid("G-2", 900 * MM)]
        )),
        "The reference line of W-8 runs along the string's line, so it has no place along it."
    );
}

#[test]
fn fewer_than_two_places_or_more_than_a_string_holds_are_refused() {
    assert_eq!(
        refused(auto_string(&along_x(), &[])),
        "There is nothing there to measure to."
    );
    assert_eq!(
        refused(auto_string(&along_x(), &[grid("G-1", 0)])),
        "There is only one place there to measure to, and a dimension measures between two at least."
    );
    let place = |n: usize| i64::try_from(n).unwrap() * MM;
    let most: Vec<Candidate> = (0..MAX_REFERENCES)
        .map(|n| grid(&format!("G-{n}"), place(n)))
        .collect();
    assert_eq!(
        auto_string(&along_x(), &most).unwrap().len(),
        MAX_REFERENCES
    );
    let too_many: Vec<Candidate> = (0..=MAX_REFERENCES)
        .map(|n| grid(&format!("G-{n}"), place(n)))
        .collect();
    assert_eq!(
        auto_string(&along_x(), &too_many),
        Err(DimensionError::TooManyReferences(MAX_REFERENCES + 1))
    );
}

#[test]
fn a_layout_with_no_offset_line_makes_no_string() {
    let radial = Layout::radial(Direction::new(mm(1), mm(0)).unwrap());
    assert_eq!(
        refused(auto_string(
            &radial,
            &[grid("G-1", 0), grid("G-2", 900 * MM)]
        )),
        "An auto dimension is a string along an offset line: horizontal, vertical or aligned."
    );
    assert!(!between(
        &radial,
        &[&across_x(0), &across_x(MM)],
        &across_x(5)
    ));
}

#[test]
fn a_grid_crosses_a_wall_line_anywhere_along_it_ends_included() {
    let from = Point::mm(0, 0);
    let to = Point::mm(6000, 0);
    let up = [0, 1];
    assert!(crosses(Point::mm(3000, -9000), up, from, to));
    assert!(crosses(Point::mm(0, 50), up, from, to));
    assert!(crosses(Point::mm(6000, 50), up, from, to));
    assert!(crosses(Point::mm(6000, 50), [0, -1], to, from));
    assert!(!crosses(
        Point::new(steps(6000 * MM + 1), mm(50)),
        up,
        from,
        to
    ));
    assert!(!crosses(Point::new(steps(-1), mm(50)), up, from, to));
    // Slanted: the line x + y = 6000 mm crosses at (6000, 0); x + y = 6000 mm + 1 step does not.
    assert!(crosses(Point::mm(3000, 3000), [1, -1], from, to));
    assert!(!crosses(
        Point::new(steps(3000 * MM + 1), mm(3000)),
        [1, -1],
        from,
        to
    ));
    // A line running the wall's way, on it or beside it, has no one place on it.
    assert!(!crosses(Point::mm(0, 0), [1, 0], from, to));
    assert!(!crosses(Point::mm(0, 10), [-5, 0], from, to));
    assert!(!crosses(Point::mm(3000, 0), [0, 0], from, to));
    assert!(!crosses(Point::mm(0, -10), up, from, from));
}

#[test]
fn a_slanted_line_crosses_only_a_stretch_with_an_end_on_each_side_of_it() {
    let slant = [1, 1];
    // The line y = x, with both ends of each stretch on one side of it: below, then above.
    assert!(!crosses(
        Point::mm(0, 0),
        slant,
        Point::mm(3, 1),
        Point::mm(5, 2)
    ));
    assert!(!crosses(
        Point::mm(0, 0),
        slant,
        Point::mm(2, 3),
        Point::mm(1, 5)
    ));
    // The same stretches across it, one end moved over the line.
    assert!(crosses(
        Point::mm(0, 0),
        slant,
        Point::mm(1, 3),
        Point::mm(5, 2)
    ));
    assert!(crosses(
        Point::mm(0, 0),
        slant,
        Point::mm(2, 3),
        Point::mm(5, 1)
    ));
    // A slanted stretch along the line, away from the origin, has no one place on it.
    assert!(!crosses(
        Point::mm(2, 2),
        slant,
        Point::mm(2, 2),
        Point::mm(12, 12)
    ));
    // A line that does not pass through the origin is placed by its own point: y = -10 mm lies
    // below the whole stretch from y 5 to y 20 mm, y = 10 mm crosses it.
    let along_x = [1, 0];
    let (low, high) = (Point::mm(0, 5), Point::mm(0, 20));
    assert!(!crosses(Point::mm(0, -10), along_x, low, high));
    assert!(crosses(Point::mm(0, 10), along_x, low, high));
}

#[test]
fn a_meeting_wall_covers_the_end_between_its_faces() {
    // The run wall from (0, 0) to (6000, 0); a wall across it whose faces are at x 5900 and 6100.
    let start = Point::mm(0, 0);
    let run = [1, 0];
    let (low, high) = (across_x(5900 * MM), across_x(6100 * MM));
    let end = Point::mm(6000, 0);
    assert!(covers(start, run, end, [&low, &high]));
    assert!(covers(start, run, end, [&high, &low]));
    // The end on a face, or within the tolerance outside it, is covered; one step more is not.
    let tolerance = SAME_PLACE.steps();
    assert!(covers(start, run, Point::mm(5900, 0), [&low, &high]));
    let just = |x: i64| Point::new(steps(x), mm(0));
    assert!(covers(
        start,
        run,
        just(5900 * MM - tolerance),
        [&low, &high]
    ));
    assert!(!covers(
        start,
        run,
        just(5900 * MM - tolerance - 1),
        [&low, &high]
    ));
    assert!(covers(
        start,
        run,
        just(6100 * MM + tolerance),
        [&low, &high]
    ));
    assert!(!covers(
        start,
        run,
        just(6100 * MM + tolerance + 1),
        [&low, &high]
    ));
    // A wall that meets the run at an angle covers the end on the run's own line.
    let slant = |x: i64| Locus::Line {
        through: Point::new(steps(x), mm(0)),
        direction: [MM, 2 * MM],
    };
    assert!(covers(
        start,
        run,
        end,
        [&slant(5900 * MM), &slant(6100 * MM)]
    ));
    assert!(!covers(
        start,
        run,
        Point::mm(6300, 0),
        [&slant(5900 * MM), &slant(6100 * MM)]
    ));
    // A face that runs with the run, a curve and no direction cover nothing.
    let along = Locus::line(Point::mm(0, 100), mm(1), mm(0));
    assert!(!covers(start, run, end, [&low, &along]));
    let curve = Locus::Arc(Curve {
        centre: end,
        radius: mm(100),
        sweep: Sweep::Full,
    });
    assert!(!covers(start, run, end, [&curve, &high]));
    assert!(!covers(start, [0, 0], end, [&low, &high]));
}

#[test]
fn a_grid_between_the_first_and_last_wall_of_a_string_is_taken() {
    let layout = along_x();
    let first = across_x(1000 * MM);
    let last = across_x(5000 * MM);
    let span = [&last, &first];
    let tolerance = SAME_PLACE.steps();
    assert!(between(&layout, &span, &across_x(3000 * MM)));
    assert!(between(&layout, &span, &across_x(1000 * MM)));
    assert!(between(&layout, &span, &across_x(5000 * MM)));
    assert!(between(&layout, &span, &across_x(1000 * MM - tolerance)));
    assert!(!between(
        &layout,
        &span,
        &across_x(1000 * MM - tolerance - 1)
    ));
    assert!(between(&layout, &span, &across_x(5000 * MM + tolerance)));
    assert!(!between(
        &layout,
        &span,
        &across_x(5000 * MM + tolerance + 1)
    ));
    let along = Locus::line(Point::mm(0, 0), mm(1), mm(0));
    assert!(!between(&layout, &span, &along));
    assert!(!between(&layout, &[], &across_x(3000 * MM)));
    assert!(!between(&layout, &[&along], &across_x(3000 * MM)));
    let curve = Locus::Arc(Curve {
        centre: Point::mm(3000, 0),
        radius: mm(10),
        sweep: Sweep::Full,
    });
    assert!(!between(&layout, &span, &curve));
}

#[test]
fn walls_and_grids_run_one_way_when_their_directions_are_parallel_exactly() {
    assert!(parallel([3, 4], [6, 8]));
    assert!(parallel([3, 4], [-3, -4]));
    assert!(parallel([0, 5], [0, -1]));
    assert!(!parallel([3, 4], [6, 9]));
    assert!(!parallel([1, 0], [0, 1]));
    // Past 64 bits, still exact: (2^62, 2^62 - 1) and (2^62 - 1, 2^62 - 2) are not parallel.
    let big = 1_i64 << 62;
    assert!(!parallel([big, big - 1], [big - 1, big - 2]));
    assert!(parallel([i64::MAX, i64::MIN + 1], [-1, 1]));
    // No length: no one way, so it runs any way.
    assert!(parallel([0, 0], [7, 3]));
}

#[test]
fn a_line_is_square_to_another_only_when_their_dot_product_is_exactly_nought() {
    assert!(square([3, 4], [-4, 3]));
    assert!(square([0, 5], [7, 0]));
    assert!(square([1, 1], [-1, 1]));
    // 45 degrees, and a step off square.
    assert!(!square([1, 0], [1, 1]));
    assert!(!square([3, 4], [-4, 4]));
    assert!(!square([3, 4], [6, 8]));
    // Exact past 64 bits: the products each overflow, their sum is nought only for the first.
    let big = i64::MAX;
    assert!(square([big, big], [big, -big]));
    assert!(!square([big, big], [big, 1 - big]));
    // No length: no one way, so square to none.
    assert!(!square([0, 0], [7, 3]));
    assert!(!square([7, 3], [0, 0]));
}
