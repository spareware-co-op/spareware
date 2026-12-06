//! Length and angle increments by zoom, and where the pointer lands by them.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, mm, rounds_to, st, xy};
use construct_grids::LIMIT;
use construct_params::{Angle, Length};
use construct_snap::{
    Increments, PIXELS_PER_INCH, SCREEN_MM, SnapError, Stepped, direction, incremented,
};

fn deg(d: i64) -> Angle {
    Angle::from_units(d * Angle::UNITS_PER_DEGREE)
}

fn len(steps: i64) -> Length {
    Length::from_steps(steps)
}

#[test]
fn the_default_ladders_are_those_an_architect_knows() {
    let ladders = Increments::default();
    let mms: Vec<i64> = ladders.lengths().iter().map(|l| l.steps() / MM).collect();
    assert_eq!(mms, vec![5, 20, 100, 1000]);
    let degrees: Vec<i64> = ladders
        .angles()
        .iter()
        .map(|a| a.units() / Angle::UNITS_PER_DEGREE)
        .collect();
    assert_eq!(degrees, vec![1, 5, 15, 45, 90]);
    assert_eq!((SCREEN_MM, PIXELS_PER_INCH), (2, 96));
}

#[test]
fn the_length_is_the_coarsest_under_two_millimetres_on_screen() {
    // A pixel is 1/96 inch, so 2 mm on screen is 7.56 pixels.
    let ladders = Increments::default();
    let at = |pixel: i64| ladders.length(len(pixel)).unwrap().unwrap().steps();
    assert_eq!(at(MM), 5 * MM);
    assert_eq!(at(10 * MM), 20 * MM);
    assert_eq!(at(20 * MM), 100 * MM);
    assert_eq!(at(200 * MM), 1000 * MM);
    // Zoomed in past the finest: the finest.
    assert_eq!(at(MM / 2), 5 * MM);
    // Exactly 2 mm on screen is not under it: 1,920 steps at a 254-step pixel is 2 mm; a step
    // larger pixel and it is under.
    let two = Increments::new(vec![len(960), len(1920)], vec![deg(90)]).unwrap();
    assert_eq!(two.length(len(254)).unwrap(), Some(len(960)));
    assert_eq!(two.length(len(255)).unwrap(), Some(len(1920)));
    assert_eq!(ladders.length(len(0)), Err(SnapError::NoReach));
    assert_eq!(ladders.length(len(-1)), Err(SnapError::NoReach));
    // Off: none.
    let off = Increments::new(vec![], vec![deg(90)]).unwrap();
    assert_eq!(off.length(len(MM)).unwrap(), None);
}

#[test]
fn the_angle_is_the_coarsest_whose_arc_is_under_two_millimetres_on_screen() {
    let ladders = Increments::default();
    let at = |pixel: i64, distance: i64| {
        ladders
            .angle(len(pixel), len(distance))
            .unwrap()
            .unwrap()
            .units()
            / Angle::UNITS_PER_DEGREE
    };
    // A pixel of 1 mm: 7.56 mm of arc. At 1 m even 1 degree is 17.5 mm: the finest.
    assert_eq!(at(MM, 1000 * MM), 1);
    // At 50 mm, 5 degrees is 4.4 mm and 15 is 13.1.
    assert_eq!(at(MM, 50 * MM), 5);
    // At 10 mm, 15 degrees is 2.6 mm and 45 is 7.9.
    assert_eq!(at(MM, 10 * MM), 15);
    // At 5 mm, 45 degrees is 3.9 mm and 90 is 7.9; at 4 mm, 90 is 6.3.
    assert_eq!(at(MM, 5 * MM), 45);
    assert_eq!(at(MM, 4 * MM), 90);
    // No distance: the coarsest.
    assert_eq!(at(MM, 0), 90);
    assert_eq!(ladders.angle(len(0), len(MM)), Err(SnapError::NoReach));
    let off = Increments::new(vec![len(MM)], vec![]).unwrap();
    assert_eq!(off.angle(len(MM), len(MM)).unwrap(), None);
    assert_eq!(off.angle(len(MM), len(0)).unwrap(), None);
}

#[test]
fn ladders_must_rise_and_be_usable_and_may_be_empty() {
    let lengths = || vec![len(MM), len(10 * MM)];
    let angles = || vec![deg(5), deg(45)];
    assert!(Increments::new(lengths(), angles()).is_ok());
    let refused = |l: Vec<Length>, a: Vec<Angle>| Increments::new(l, a).unwrap_err();
    // An empty ladder is that increment off.
    assert_eq!(Increments::new(vec![], angles()).unwrap().lengths(), &[]);
    assert_eq!(Increments::new(lengths(), vec![]).unwrap().angles(), &[]);
    assert!(Increments::new(vec![], vec![]).is_ok());
    assert_eq!(
        refused(vec![len(10 * MM), len(MM)], angles()),
        SnapError::Increments("a ladder does not rise")
    );
    assert_eq!(
        refused(vec![len(MM), len(MM)], angles()),
        SnapError::Increments("a ladder does not rise")
    );
    assert_eq!(
        refused(lengths(), vec![deg(45), deg(5)]),
        SnapError::Increments("a ladder does not rise")
    );
    let bad_length = SnapError::Increments("a length is not above zero or is past 171.8 km");
    assert_eq!(refused(vec![len(0), len(MM)], angles()), bad_length);
    assert_eq!(
        refused(vec![len(MM), len(LIMIT.steps() + 1)], angles()),
        bad_length
    );
    assert!(Increments::new(vec![LIMIT], angles()).is_ok());
    let bad_angle = SnapError::Increments(
        "an angle is not above zero, is past a half turn or is not a whole part of a turn",
    );
    assert_eq!(refused(lengths(), vec![Angle::from_units(0)]), bad_angle);
    assert_eq!(refused(lengths(), vec![deg(7)]), bad_angle);
    assert_eq!(refused(lengths(), vec![deg(360)]), bad_angle);
    assert!(Increments::new(lengths(), vec![deg(180)]).is_ok());
    assert!(Increments::new(lengths(), vec![Angle::from_units(1)]).is_ok());
}

#[test]
fn with_an_increment_off_the_pointer_keeps_its_own_distance_or_direction() {
    let defaults = Increments::default();
    let pointer = mm(997, 30);
    let own = (997.0f64 * 997.0 + 30.0 * 30.0).sqrt();
    // Lengths off: its own distance, to the nearest step, at the nearest whole degree (2).
    let lengths_off = Increments::new(vec![], defaults.angles().to_vec()).unwrap();
    let stepped = lengths_off
        .step(Some(mm(0, 0)), pointer, len(MM), &[])
        .unwrap();
    assert_eq!((stepped.length, stepped.angle), (None, Some(deg(1))));
    let t = 2f64.to_radians();
    let truth = [own * MM as f64 * t.cos(), own * MM as f64 * t.sin()];
    assert!(rounds_to(xy(stepped.point.unwrap()), truth), "{stepped:?}");
    // Angles off: its own direction, at the nearest whole 5 mm (995).
    let angles_off = Increments::new(defaults.lengths().to_vec(), vec![]).unwrap();
    let stepped = angles_off
        .step(Some(mm(0, 0)), pointer, len(MM), &[])
        .unwrap();
    assert_eq!((stepped.length, stepped.angle), (Some(len(5 * MM)), None));
    let truth = [
        995.0 * 997.0 / own * MM as f64,
        995.0 * 30.0 / own * MM as f64,
    ];
    assert!(rounds_to(xy(stepped.point.unwrap()), truth), "{stepped:?}");
    // Along an axis, exactly.
    let along = angles_off
        .step(Some(mm(0, 0)), mm(0, -1234), len(MM), &[])
        .unwrap();
    assert_eq!(along.point, Some(mm(0, -1235)));
    // Within half an increment: nowhere.
    let near = angles_off
        .step(Some(mm(0, 0)), st(1, 1), len(MM), &[])
        .unwrap();
    assert_eq!(near.point, None);
    // Both off: the pointer itself.
    let off = Increments::new(vec![], vec![]).unwrap();
    let free = off.step(Some(mm(0, 0)), pointer, len(MM), &[]).unwrap();
    assert_eq!(
        free,
        Stepped {
            point: Some(pointer),
            length: None,
            angle: None,
        }
    );
}

#[test]
fn from_a_point_the_pointer_goes_whole_increments_away_at_whole_angles() {
    let along = incremented(mm(0, 0), mm(1234, 10), len(100 * MM), deg(15), &[])
        .unwrap()
        .unwrap();
    assert_eq!(xy(along), [1200 * MM, 0]);
    // Up the view, exactly.
    let up = incremented(mm(500, 500), mm(510, 1764), len(100 * MM), deg(15), &[])
        .unwrap()
        .unwrap();
    assert_eq!(xy(up), [500 * MM, 1800 * MM]);
    // At 45 degrees: 1,400 mm along the diagonal, irrational.
    let diagonal = incremented(mm(0, 0), mm(1000, 1010), len(100 * MM), deg(15), &[])
        .unwrap()
        .unwrap();
    let v = 1400.0 * MM as f64 / 2f64.sqrt();
    assert!(rounds_to(xy(diagonal), [v, v]), "{diagonal:?}");
    // Just below the start of the turn: 359 degrees goes to 0.
    let wrap = incremented(mm(0, 0), mm(1000, -17), len(100 * MM), deg(15), &[])
        .unwrap()
        .unwrap();
    assert_eq!(xy(wrap), [1000 * MM, 0]);
    // Down and to the left.
    let back = incremented(mm(0, 0), mm(-990, -20), len(100 * MM), deg(90), &[])
        .unwrap()
        .unwrap();
    assert_eq!(xy(back), [-1000 * MM, 0]);
}

#[test]
fn half_an_increment_away_goes_to_one_and_less_goes_nowhere() {
    let one = incremented(mm(0, 0), mm(50, 0), len(100 * MM), deg(90), &[]).unwrap();
    assert_eq!(one.map(xy), Some([100 * MM, 0]));
    assert_eq!(
        incremented(mm(0, 0), st(50 * MM - 1, 0), len(100 * MM), deg(90), &[]).unwrap(),
        None
    );
    assert_eq!(
        incremented(mm(3, 3), mm(3, 3), len(100 * MM), deg(90), &[]).unwrap(),
        None
    );
    // 1.5 increments goes to 2.
    let two = incremented(mm(0, 0), mm(0, 150), len(100 * MM), deg(90), &[]).unwrap();
    assert_eq!(two.map(xy), Some([0, 200 * MM]));
}

#[test]
fn an_unusable_increment_or_a_point_past_the_limit_is_refused() {
    let length = SnapError::Increments("a length is not above zero or is past 171.8 km");
    let angle = SnapError::Increments(
        "an angle is not above zero, is past a half turn or is not a whole part of a turn",
    );
    assert_eq!(
        incremented(mm(0, 0), mm(1, 1), len(0), deg(15), &[]),
        Err(length)
    );
    assert_eq!(
        incremented(mm(0, 0), mm(1, 1), len(MM), deg(7), &[]),
        Err(angle)
    );
    let edge = LIMIT.steps();
    assert_eq!(
        incremented(st(edge + 1, 0), mm(1, 1), len(MM), deg(15), &[]),
        Err(SnapError::OutOfRange)
    );
    assert_eq!(
        incremented(mm(0, 0), st(0, edge + 1), len(MM), deg(15), &[]),
        Err(SnapError::OutOfRange)
    );
    // 10 steps of a 15-step increment is one increment, which ends past the limit.
    assert_eq!(
        incremented(st(edge - 10, 0), st(edge, 0), len(15), deg(90), &[]),
        Err(SnapError::OutOfRange)
    );
}

#[test]
fn a_step_chooses_its_increments_by_zoom_and_distance() {
    let ladders = Increments::default();
    // No point drawn from: the first point is free, where the pointer is, not on the grid of
    // the length increment (5 mm at a 1 mm pixel).
    let first = ladders
        .step(None, st(1234 * MM + 17, -1236 * MM), len(MM), &[])
        .unwrap();
    assert_eq!(
        first,
        Stepped {
            point: Some(st(1234 * MM + 17, -1236 * MM)),
            length: Some(len(5 * MM)),
            angle: Some(deg(90)),
        }
    );
    assert_eq!(
        ladders.step(None, st(LIMIT.steps() + 1, 0), len(MM), &[]),
        Err(SnapError::OutOfRange)
    );
    // From a point 997.5 mm away: 1 degree, 5 mm: 995 mm at 2 degrees.
    let from = ladders
        .step(Some(mm(0, 0)), mm(997, 30), len(MM), &[])
        .unwrap();
    assert_eq!(from.length, Some(len(5 * MM)));
    assert_eq!(from.angle, Some(deg(1)));
    let p = from.point.unwrap();
    let t = 2f64.to_radians();
    assert!(rounds_to(
        xy(p),
        [995.0 * MM as f64 * t.cos(), 995.0 * MM as f64 * t.sin()]
    ));
    // Zoomed out to a 10 mm pixel, from a point 300 mm away: 5 degrees and 20 mm.
    let near = ladders
        .step(Some(mm(0, 0)), mm(300, 0), len(10 * MM), &[])
        .unwrap();
    assert_eq!(
        (near.length, near.angle),
        (Some(len(20 * MM)), Some(deg(5)))
    );
    assert_eq!(near.point, Some(mm(300, 0)));
    assert_eq!(
        ladders.step(Some(st(LIMIT.steps() + 1, 0)), mm(0, 0), len(MM), &[]),
        Err(SnapError::OutOfRange)
    );
    assert_eq!(
        ladders.step(Some(mm(0, 0)), st(0, LIMIT.steps() + 1), len(MM), &[]),
        Err(SnapError::OutOfRange)
    );
    assert_eq!(
        ladders.step(None, mm(0, 0), len(0), &[]),
        Err(SnapError::NoReach)
    );
}

#[test]
fn a_step_measures_the_distance_from_the_point_drawn_from_wherever_it_is() {
    let ladders = Increments::default();
    let from = mm(2000, -1500);
    // 300 mm away (180 across, 240 up) at a 10 mm pixel: 5 degrees; 600 mm away at a 1 mm
    // pixel: 1 degree.
    let near = ladders
        .step(Some(from), mm(2180, -1260), len(10 * MM), &[])
        .unwrap();
    assert_eq!(near.angle, Some(deg(5)));
    // Its direction, 53.13 degrees, goes to 55.
    let t = 55f64.to_radians();
    let truth = [
        2000.0 * MM as f64 + 300.0 * MM as f64 * t.cos(),
        -1500.0 * MM as f64 + 300.0 * MM as f64 * t.sin(),
    ];
    assert!(rounds_to(xy(near.point.unwrap()), truth), "{near:?}");
    let far = ladders
        .step(Some(from), mm(2360, -1020), len(MM), &[])
        .unwrap();
    assert_eq!(far.angle, Some(deg(1)));
    let p = far.point.unwrap();
    let t = 53f64.to_radians();
    let truth = [
        2000.0 * MM as f64 + 600.0 * MM as f64 * t.cos(),
        -1500.0 * MM as f64 + 600.0 * MM as f64 * t.sin(),
    ];
    assert!(rounds_to(xy(p), truth), "{p:?}");
}

#[test]
fn angles_step_from_the_last_segment_as_well_as_the_view_s_axis() {
    // The last segment ran at 20 degrees; 15-degree increments from it give 20 + 90 = 110, which
    // the pointer at 108 degrees is nearer than to 105 from the x axis.
    let last = deg(20);
    let t = 108f64.to_radians();
    let pointer = st(
        (1000.0 * MM as f64 * t.cos()).round() as i64,
        (1000.0 * MM as f64 * t.sin()).round() as i64,
    );
    let bases = [deg(0), last];
    let p = incremented(mm(0, 0), pointer, len(100 * MM), deg(15), &bases)
        .unwrap()
        .unwrap();
    let t = 110f64.to_radians();
    let truth = [1000.0 * MM as f64 * t.cos(), 1000.0 * MM as f64 * t.sin()];
    assert!(rounds_to(xy(p), truth), "{p:?}");
    // From the x axis alone it is 105.
    let p = incremented(mm(0, 0), pointer, len(100 * MM), deg(15), &[deg(0)])
        .unwrap()
        .unwrap();
    let t = 105f64.to_radians();
    let truth = [1000.0 * MM as f64 * t.cos(), 1000.0 * MM as f64 * t.sin()];
    assert!(rounds_to(xy(p), truth), "{p:?}");
    // A tie: the pointer at 87 degrees (100 km away, so its direction is that to the unit) is 7
    // from 80 (from the x axis, 20-degree steps) and from 94 (from 14 degrees): the first base
    // given wins.
    let far = 100_000_000.0 * MM as f64;
    let t = 87f64.to_radians();
    let tie = st(
        (far * t.cos()).round() as i64,
        (far * t.sin()).round() as i64,
    );
    let at = |d: f64| {
        let t = d.to_radians();
        [far * t.cos(), far * t.sin()]
    };
    let p = incremented(mm(0, 0), tie, len(1000 * MM), deg(20), &[deg(0), deg(14)])
        .unwrap()
        .unwrap();
    assert!(rounds_to(xy(p), at(80.0)), "{p:?}");
    let p = incremented(mm(0, 0), tie, len(1000 * MM), deg(20), &[deg(14), deg(0)])
        .unwrap()
        .unwrap();
    assert!(rounds_to(xy(p), at(94.0)), "{p:?}");
    // A turned view's x axis: 30 degrees, 45-degree steps; the pointer at 70 goes to 75.
    let t = 70f64.to_radians();
    let turned = st(
        (500.0 * MM as f64 * t.cos()).round() as i64,
        (500.0 * MM as f64 * t.sin()).round() as i64,
    );
    let p = incremented(mm(0, 0), turned, len(100 * MM), deg(45), &[deg(30)])
        .unwrap()
        .unwrap();
    let t = 75f64.to_radians();
    let truth = [500.0 * MM as f64 * t.cos(), 500.0 * MM as f64 * t.sin()];
    assert!(rounds_to(xy(p), truth), "{p:?}");
    // A base past a turn, or below zero, is the same direction.
    let p2 = incremented(mm(0, 0), turned, len(100 * MM), deg(45), &[deg(30 - 360)])
        .unwrap()
        .unwrap();
    assert_eq!(p2, p);
    let p3 = incremented(mm(0, 0), turned, len(100 * MM), deg(45), &[deg(30 + 720)])
        .unwrap()
        .unwrap();
    assert_eq!(p3, p);
}

#[test]
fn a_step_takes_the_bases_it_is_given() {
    let ladders = Increments::default();
    // 1 m away at 1-degree steps from 0.5 degrees: the pointer at 10.2 degrees goes to 10.5.
    let half = Angle::from_units(Angle::UNITS_PER_DEGREE / 2);
    let t = 10.2f64.to_radians();
    let pointer = st(
        (1000.0 * MM as f64 * t.cos()).round() as i64,
        (1000.0 * MM as f64 * t.sin()).round() as i64,
    );
    let stepped = ladders
        .step(Some(mm(0, 0)), pointer, len(MM), &[half])
        .unwrap();
    let t = 10.5f64.to_radians();
    let truth = [1000.0 * MM as f64 * t.cos(), 1000.0 * MM as f64 * t.sin()];
    assert!(rounds_to(xy(stepped.point.unwrap()), truth), "{stepped:?}");
}

#[test]
fn the_direction_of_the_last_segment() {
    assert_eq!(direction(mm(0, 0), mm(10, 0)).unwrap(), Some(deg(0)));
    assert_eq!(direction(mm(0, 0), mm(0, 10)).unwrap(), Some(deg(90)));
    assert_eq!(direction(mm(5, 5), mm(-5, -5)).unwrap(), Some(deg(225)));
    assert_eq!(direction(mm(0, 0), mm(0, -10)).unwrap(), Some(deg(270)));
    assert_eq!(direction(mm(3, 3), mm(3, 3)).unwrap(), None);
    assert_eq!(
        direction(st(LIMIT.steps() + 1, 0), mm(0, 0)),
        Err(SnapError::OutOfRange)
    );
    assert_eq!(
        direction(mm(0, 0), st(0, LIMIT.steps() + 1)),
        Err(SnapError::OutOfRange)
    );
    // Just below a whole turn stays below it.
    let d = direction(mm(0, 0), st(1_000_000_000, -1)).unwrap().unwrap();
    assert!(d.units() > 359 * Angle::UNITS_PER_DEGREE && d.units() < 360 * Angle::UNITS_PER_DEGREE);
}
