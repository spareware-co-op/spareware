//! Where a beam's ends meet columns and other beams, and how far each is cut back: face to face
//! square on, touched at the nearest point at an angle, a beam framing into another, two beams
//! ending at one point left as drawn, and a beam cut to nothing refused. Every number below is
//! worked by hand in the comment above it (one millimetre is 6,400 steps).

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_beams::{BeamError, Line, Member, Sweep, cut::cut, rectangle_profile};
use construct_params::Length;
use kit_core::Id;

const MM: i64 = 6_400;

fn id(text: &str) -> Id {
    Id::parse(text).unwrap()
}

fn line(start: [i64; 3], end: [i64; 3]) -> Line {
    Line {
        start: start.map(|v| v * MM),
        end: end.map(|v| v * MM),
    }
}

fn sweep_of(line: &Line, width: i32, depth: i32) -> Sweep {
    let profile = rectangle_profile(Length::from_mm(width), Length::from_mm(depth)).unwrap();
    Sweep::of(line, &profile).unwrap()
}

/// A square column `side` mm across centred on `(x, y)` mm, standing from `low` to `high` mm.
fn column(name: &str, [x, y]: [i64; 2], side: i64, [low, high]: [i64; 2]) -> Member {
    let h = side / 2;
    Member {
        id: id(name),
        outline: vec![
            [(x - h) * MM, (y - h) * MM],
            [(x + h) * MM, (y - h) * MM],
            [(x + h) * MM, (y + h) * MM],
            [(x - h) * MM, (y + h) * MM],
        ],
        span: [low * MM, high * MM],
        ends: None,
    }
}

/// Another beam as a member: its footprint and its line's ends in plan, standing `low` to `high`.
fn beam(name: &str, of: &Line, sweep: &Sweep, [low, high]: [i64; 2]) -> Member {
    Member {
        id: id(name),
        outline: sweep.footprint.to_vec(),
        span: [low * MM, high * MM],
        ends: Some([[of.start[0], of.start[1]], [of.end[0], of.end[1]]]),
    }
}

// A 300 by 600 beam from the centre of one 400 mm column to the next, 6 m apart, the columns
// standing 3 m up to the beam's top: each end is cut back 200 mm, face to face with the column.
#[test]
fn a_beam_between_two_columns_is_cut_back_to_their_faces() {
    let l = line([0, 0, 0], [6000, 0, 0]);
    let s = sweep_of(&l, 300, 600);
    let members = [
        column("C-1", [0, 0], 400, [-3000, 0]),
        column("C-2", [6000, 0], 400, [-3000, 0]),
    ];
    let done = cut(&l, &s, &members).unwrap();
    assert_eq!(done.line, line([200, 0, 0], [5800, 0, 0]));
    assert_eq!(done.start, vec![id("C-1")]);
    assert_eq!(done.end, vec![id("C-2")]);
    assert_eq!(done.line.length().unwrap(), Length::from_mm(5600));
}

// A column that stops at the beam's bottom only touches it: the beam is not cut there.
#[test]
fn a_column_that_only_touches_the_beams_height_is_not_met() {
    let l = line([0, 0, 0], [6000, 0, 0]);
    let s = sweep_of(&l, 300, 600);
    let members = [column("C-1", [0, 0], 400, [-3000, -600])];
    let done = cut(&l, &s, &members).unwrap();
    assert_eq!(done.line, l);
    assert_eq!((done.start, done.end), (Vec::new(), Vec::new()));
    // One step higher, it shares a step of height: cut.
    let members = [Member {
        span: [-3000 * MM, -600 * MM + 1],
        ..column("C-1", [0, 0], 400, [0, 0])
    }];
    assert_eq!(cut(&l, &s, &members).unwrap().start, vec![id("C-1")]);
}

// A column off the beam's end in plan is not met, however high it stands.
#[test]
fn a_column_beside_the_end_is_not_met() {
    let l = line([0, 0, 0], [6000, 0, 0]);
    let s = sweep_of(&l, 300, 600);
    let members = [column("C-9", [6000, 500], 400, [-3000, 0])];
    assert_eq!(cut(&l, &s, &members).unwrap().line, l);
}

// A member's outline is met whichever way it turns: the two 400 mm columns of the first case,
// their corners listed clockwise, cut each end back 200 mm as before. An end on a column's face
// (the column standing wholly behind it, from -400 to 0 mm) meets it with nothing to cut back,
// whichever way its outline turns.
#[test]
fn a_members_outline_is_met_whichever_way_it_turns() {
    let l = line([0, 0, 0], [6000, 0, 0]);
    let s = sweep_of(&l, 300, 600);
    let clockwise = |mut member: Member| {
        member.outline.reverse();
        member
    };
    let members = [
        clockwise(column("C-1", [0, 0], 400, [-3000, 0])),
        clockwise(column("C-2", [6000, 0], 400, [-3000, 0])),
    ];
    let done = cut(&l, &s, &members).unwrap();
    assert_eq!(done.line, line([200, 0, 0], [5800, 0, 0]));
    assert_eq!(done.start, vec![id("C-1")]);
    assert_eq!(done.end, vec![id("C-2")]);
    let behind = column("C-3", [-200, 0], 400, [-3000, 0]);
    for member in [behind.clone(), clockwise(behind)] {
        let done = cut(&l, &s, &[member]).unwrap();
        assert_eq!(done.line, l);
        assert_eq!(done.start, vec![id("C-3")]);
        assert_eq!(done.end, Vec::<Id>::new());
    }
}

// A 400 mm column whose face runs along the beam's side: centred 50 mm right of the line at its
// end, it stands from -250 to 150 mm across, its face on the band's left edge at 150 mm. Its part
// inside the band runs back to 5,800 mm, where the end is cut, as for any column.
#[test]
fn a_column_whose_face_runs_along_the_beams_side_cuts_it_back() {
    let l = line([0, 0, 0], [6000, 0, 0]);
    let s = sweep_of(&l, 300, 600);
    let done = cut(&l, &s, &[column("C-2", [6000, -50], 400, [-3000, 0])]).unwrap();
    assert_eq!(done.line, line([0, 0, 0], [5800, 0, 0]));
    assert_eq!(done.end, vec![id("C-2")]);
}

// A diamond (a 400 mm square turned 45 degrees, corners 200 mm from its centre) at the end: inside
// the band of +-150 mm its nearest point is its corner on the line, 200 mm back: the end is cut
// there, touching it on the line, with room beside it.
#[test]
fn a_member_met_at_its_corner_is_touched_at_its_nearest_point_across_the_band() {
    let l = line([0, 0, 0], [6000, 0, 0]);
    let s = sweep_of(&l, 300, 600);
    let diamond = Member {
        id: id("C-2"),
        outline: vec![
            [5800 * MM, 0],
            [6000 * MM, -200 * MM],
            [6200 * MM, 0],
            [6000 * MM, 200 * MM],
        ],
        span: [-3000 * MM, 0],
        ends: None,
    };
    let done = cut(&l, &s, &[diamond]).unwrap();
    assert_eq!(done.line, line([0, 0, 0], [5800, 0, 0]));
}

// A beam on the 3-4-5 line into a 400 mm column at the origin. Across the band (|-0.8 x + 0.6 y|
// <= 150 mm) the column's furthest part back along the line is its corner (-200, -200): 0.056 of
// the 5 m line, 280 mm, so the end is cut to (-168, -224) mm exactly.
#[test]
fn a_beam_at_an_angle_is_cut_back_to_clear_a_square_column_across_its_whole_band() {
    let l = line([-3000, -4000, 0], [0, 0, 0]);
    let s = sweep_of(&l, 300, 600);
    let members = [column("C-1", [0, 0], 400, [-3000, 0])];
    let done = cut(&l, &s, &members).unwrap();
    assert_eq!(done.line, line([-3000, -4000, 0], [-168, -224, 0]));
}

// A sloping beam is cut back along its slope: rising 3 m over 6 m between the columns' centres,
// cut 200 mm each end in plan, its ends rise 100 mm and fall 100 mm with it.
#[test]
fn a_sloping_beam_is_cut_back_along_its_slope() {
    let l = line([0, 0, 0], [6000, 0, 3000]);
    let s = sweep_of(&l, 300, 600);
    let members = [
        column("C-1", [0, 0], 400, [-3000, 0]),
        column("C-2", [6000, 0], 400, [0, 3000]),
    ];
    let done = cut(&l, &s, &members).unwrap();
    assert_eq!(done.line, line([200, 0, 100], [5800, 0, 2900]));
}

// A 90 by 290 joist from y = 5 m down onto a 300 wide girder along x: it frames into the girder
// (neither of the girder's ends is in the joist's footprint) and is cut back 150 mm, to its face.
#[test]
fn a_beam_framing_into_another_is_cut_back_to_its_side() {
    let girder = line([0, 0, 0], [10000, 0, 0]);
    let girder_sweep = sweep_of(&girder, 300, 600);
    let joist = line([5000, 5000, 0], [5000, 0, 0]);
    let joist_sweep = sweep_of(&joist, 90, 290);
    let members = [beam("G-1", &girder, &girder_sweep, [-600, 0])];
    let done = cut(&joist, &joist_sweep, &members).unwrap();
    assert_eq!(done.line, line([5000, 5000, 0], [5000, 150, 0]));
    assert_eq!(done.end, vec![id("G-1")]);
    // The girder is not cut: the joist's own end is in the girder's footprint, so the girder
    // does not frame into the joist (it carries it).
    let back = [beam("J-1", &joist, &joist_sweep, [-290, 0])];
    assert_eq!(cut(&girder, &girder_sweep, &back).unwrap().line, girder);
}

// Two beams that end at one corner each have the other's end in their footprint: neither frames
// into the other, and each runs to the corner as drawn.
#[test]
fn two_beams_ending_at_one_point_run_to_it_as_drawn() {
    let a = line([6000, 0, 0], [0, 0, 0]);
    let b = line([0, 5000, 0], [0, 0, 0]);
    let (sa, sb) = (sweep_of(&a, 300, 600), sweep_of(&b, 300, 600));
    let cut_a = cut(&a, &sa, &[beam("B", &b, &sb, [-600, 0])]).unwrap();
    assert_eq!(cut_a.line, a);
    assert_eq!(cut_a.end, Vec::<Id>::new());
    let cut_b = cut(&b, &sb, &[beam("A", &a, &sa, [-600, 0])]).unwrap();
    assert_eq!(cut_b.line, b);
    // Two beams on one line, end to end, the same.
    let c = line([6000, 0, 0], [12000, 0, 0]);
    let sc = sweep_of(&c, 300, 600);
    assert_eq!(
        cut(&a, &sa, &[beam("C", &c, &sc, [-600, 0])]).unwrap().line,
        a
    );
}

// The deeper of two members met at one end sets the cut: a 400 mm column and a 600 mm one at the
// same centre cut the end back 300 mm, and both are named.
#[test]
fn the_member_that_reaches_furthest_back_sets_the_cut() {
    let l = line([0, 0, 0], [6000, 0, 0]);
    let s = sweep_of(&l, 300, 600);
    let members = [
        column("C-1", [6000, 0], 400, [-3000, 0]),
        column("C-2", [6000, 0], 600, [-3000, 0]),
    ];
    let done = cut(&l, &s, &members).unwrap();
    assert_eq!(done.line, line([0, 0, 0], [5700, 0, 0]));
    assert_eq!(done.end, vec![id("C-1"), id("C-2")]);
}

// A 300 mm beam between two 400 mm columns' centres: each cuts 200 mm, 400 in all, past its whole
// length. Refused, naming both.
#[test]
fn a_beam_cut_back_to_nothing_is_refused_naming_what_it_met() {
    let l = line([0, 0, 0], [300, 0, 0]);
    let s = sweep_of(&l, 300, 600);
    let members = [
        column("C-1", [0, 0], 400, [-3000, 0]),
        column("C-2", [300, 0], 400, [-3000, 0]),
    ];
    let refused = cut(&l, &s, &members).unwrap_err();
    assert_eq!(
        refused,
        BeamError::CutToNothing {
            start: vec![id("C-1")],
            end: vec![id("C-2")],
        }
    );
    assert_eq!(refused.code(), "CutToNothing");
    assert_eq!(
        refused.to_string(),
        "the beam is cut back where its start meets C-1 and where its end meets C-2 until \
         nothing is left of it"
    );
    // Exactly to nothing (two 300 mm columns): refused too.
    let members = [
        column("C-1", [0, 0], 300, [-3000, 0]),
        column("C-2", [300, 0], 300, [-3000, 0]),
    ];
    assert!(matches!(
        cut(&l, &s, &members),
        Err(BeamError::CutToNothing { .. })
    ));
}

// A cut that lands between steps is rounded once to the nearest: a beam 21 mm long rising 7
// steps, against a member reaching 7 mm in from its start, is cut a third of the way along, where
// its height is 7/3 = 2.33 steps: rounded to 2.
#[test]
fn a_cut_between_steps_is_rounded_to_the_nearest() {
    let l = Line {
        start: [0, 0, 0],
        end: [21 * MM, 0, 7],
    };
    let s = sweep_of(&l, 300, 600);
    let member = Member {
        id: id("C-1"),
        outline: vec![
            [-7 * MM, -200 * MM],
            [7 * MM, -200 * MM],
            [7 * MM, 200 * MM],
            [-7 * MM, 200 * MM],
        ],
        span: [-3000 * MM, 3000 * MM],
        ends: None,
    };
    let done = cut(&l, &s, &[member]).unwrap();
    assert_eq!(done.line.start, [7 * MM, 0, 2]);
}
