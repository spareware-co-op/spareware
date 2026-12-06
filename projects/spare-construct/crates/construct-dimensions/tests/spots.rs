//! Spot levels and coordinates (CON-A9-F1-P2, job 14.12): what a spot elevation reads on a sloped
//! roof, a stair's landing and treads and a floor, from a level and from the project datum; what a
//! spot coordinate reads from the survey point, before and after it moves or turns; the first point
//! over a host along a section's way; the warnings in place of a wrong number; and the stored form.
//! Every expected value is worked by hand in the comment beside it.

#![allow(
    clippy::unwrap_used,
    clippy::too_many_lines,
    clippy::arithmetic_side_effects,
    clippy::panic,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_dimensions::{
    Base, DimensionError, HOST_MISSING, Heading, Height, Heights, LEVEL_MISSING, OFF_HOST,
    OUT_OF_RANGE, Patch, Reading, SURVEY_ID, Shown, Spot, SpotKind, Spots, SurveyPoint, Top,
    is_spot_record, nearest, survey_id,
};
use construct_grids::Point;
use construct_model::element::Element;
use construct_params::{Angle, Format, Kind, Length, Ratio, Unit, Units};
use kit_core::Id;
use num_bigint::BigInt;
use std::collections::BTreeMap;

const MM: i64 = 6400;

fn id(text: &str) -> Id {
    Id::parse(text).unwrap()
}

fn mm(mm: i32) -> Length {
    Length::from_mm(mm)
}

fn at(x: i32, y: i32) -> Point {
    Point::new(mm(x), mm(y))
}

fn steps(mm: i64) -> i64 {
    mm * MM
}

fn square(x0: i64, y0: i64, x1: i64, y1: i64) -> Vec<[i64; 2]> {
    vec![
        [steps(x0), steps(y0)],
        [steps(x1), steps(y0)],
        [steps(x1), steps(y1)],
        [steps(x0), steps(y1)],
    ]
}

/// The model as a table: each host's top, each level's elevation.
#[derive(Default)]
struct Table {
    tops: BTreeMap<Id, Result<Top, String>>,
    levels: BTreeMap<Id, Length>,
}

impl Heights for Table {
    fn top(&self, host: &Id) -> Result<Top, String> {
        self.tops
            .get(host)
            .cloned()
            .unwrap_or_else(|| Err(format!("There is no floor, roof or stair {host} here.")))
    }

    fn level(&self, level: &Id) -> Result<Length, String> {
        self.levels
            .get(level)
            .copied()
            .ok_or_else(|| format!("There is no level {level} here."))
    }
}

/// A mono-pitch roof's plane over 0..10 m by 0..4 m, its base 3 m up, rising 1 in 4 along +y from
/// 0 at y = 0: the plane through (0, 0, 0) with normal (0, -1, 4) in its own frame.
fn roof() -> Top {
    let plane = Patch::plane(
        square(0, 0, 10_000, 4000),
        Vec::new(),
        [0, 0, 0],
        [0, -1, 4],
    )
    .unwrap();
    Top::new(mm(3000), vec![plane])
}

/// A stair on a floor 0 m: a run of three treads along +x (each 250 mm going, 175 mm rise), its
/// first riser at x = 0, then a landing at 700 mm from x = 750 to 1750; 1 m wide, y 0..1000.
fn stair() -> Top {
    let mut patches = Vec::new();
    for (k, z) in [(0_i64, 175_i64), (1, 350), (2, 525)] {
        patches.push(
            Patch::level(
                square(k * 250, 0, (k + 1) * 250, 1000),
                Vec::new(),
                steps(z),
            )
            .unwrap(),
        );
    }
    patches.push(Patch::level(square(750, 0, 1750, 1000), Vec::new(), steps(700)).unwrap());
    Top::new(mm(0), patches)
}

fn table() -> Table {
    let mut table = Table::default();
    table.tops.insert(id("R-1"), Ok(roof()));
    table.tops.insert(id("S-1"), Ok(stair()));
    // A flat floor, 6 m by 6 m with a 2 m hole in its middle, on a level at 2.8 m, 25 mm up.
    let floor = Patch::level(
        square(0, 0, 6000, 6000),
        vec![square(2000, 2000, 4000, 4000)],
        0,
    )
    .unwrap();
    table
        .tops
        .insert(id("F-1"), Ok(Top::new(mm(2825), vec![floor])));
    table.tops.insert(
        id("F-bad"),
        Err("F-bad: its boundary is too far from the origin".to_owned()),
    );
    table.levels.insert(id("L-1"), mm(0));
    table.levels.insert(id("L-2"), mm(2800));
    table
}

fn elevation(host: &str, x: i32, y: i32, base: Base) -> Spot {
    Spot::elevation(id("SE-1"), id("V-1"), id(host), at(x, y), base).unwrap()
}

fn shown_height(reading: &Reading) -> Height {
    match &reading.value {
        Some(Shown::Elevation(height)) => height.clone(),
        other => panic!("not an elevation: {other:?}"),
    }
}

/// A coordinate's north and east, each the nearest step, and whether they are the true values.
fn north_east(reading: &Reading) -> (Length, Length, bool) {
    match &reading.value {
        Some(Shown::Coordinates(found)) => (found.north, found.east, found.exact),
        other => panic!("not a coordinate: {other:?}"),
    }
}

fn units() -> Units {
    Units::default()
}

#[test]
fn a_spot_on_a_sloped_roof_reads_its_height_there_exactly() {
    let table = table();
    let survey = SurveyPoint::origin();
    // At y = 2 m the roof has risen 2000 / 4 = 500 mm above its base at 3 m: 3500 mm, exactly.
    let reading = elevation("R-1", 5000, 2000, Base::Datum).read(&table, &survey);
    assert_eq!(reading.warnings, Vec::new());
    assert_eq!(shown_height(&reading).length, mm(3500));
    assert!(shown_height(&reading).exact);
    assert_eq!(reading.height, Some(shown_height(&reading)));
    assert!(reading.exact());
    assert_eq!(reading.text(&units()).unwrap(), vec!["+3500 mm".to_owned()]);
    // At y = 1 step the roof has risen a quarter of a step: 3000 mm and 1/4 step, which is not a
    // whole step. The nearest step is 3000 mm, and it is said not to be exact.
    let one_step = Point::new(mm(5000), Length::from_steps(1));
    let spot = elevation("R-1", 0, 0, Base::Datum)
        .with_point(one_step)
        .unwrap();
    let reading = spot.read(&table, &survey);
    assert_eq!(shown_height(&reading).length, mm(3000));
    assert!(!shown_height(&reading).exact);
    assert!(!reading.exact());
    // Two steps in: half a step, which rounds up.
    let two_steps = Point::new(mm(5000), Length::from_steps(2));
    let reading = spot.with_point(two_steps).unwrap().read(&table, &survey);
    assert_eq!(
        shown_height(&reading).length,
        Length::from_steps(steps(3000) + 1)
    );
}

#[test]
fn a_spot_on_a_stair_reads_the_landing_and_each_tread() {
    let table = table();
    let survey = SurveyPoint::origin();
    let read = |x: i32| shown_height(&elevation("S-1", x, 500, Base::Datum).read(&table, &survey));
    // The landing, 700 mm up, exactly.
    assert_eq!(read(1200).length, mm(700));
    assert!(read(1200).exact);
    // The second tread, 350 mm.
    assert_eq!(read(400).length, mm(350));
    // On the riser between the first and the second tread, the higher: the top seen from above.
    assert_eq!(read(250).length, mm(350));
    // Where the last tread meets the landing (x = 750), the landing.
    assert_eq!(read(750).length, mm(700));
}

#[test]
fn an_elevation_reads_from_a_level_or_from_the_project_datum() {
    let mut table = table();
    let survey = SurveyPoint::origin();
    let floor = |base: Base| elevation("F-1", 1000, 1000, base).read(&table, &survey);
    // From the datum: the floor's top, 2825 mm above the project's zero.
    assert_eq!(shown_height(&floor(Base::Datum)).length, mm(2825));
    // From level L-2 at 2.8 m: 25 mm above it.
    let above = floor(Base::Level(id("L-2")));
    assert_eq!(shown_height(&above).length, mm(25));
    assert_eq!(above.text(&units()).unwrap(), vec!["+25 mm".to_owned()]);
    // Where it sits in a section is the same either way: 2825 mm.
    assert_eq!(above.height.as_ref().unwrap().length, mm(2825));
    // From L-1 at 0: the same as the datum.
    assert_eq!(
        shown_height(&floor(Base::Level(id("L-1")))).length,
        mm(2825)
    );
    // The level moves up to 3 m: the spot, untouched, reads 175 mm below it.
    table.levels.insert(id("L-2"), mm(3000));
    let below = elevation("F-1", 1000, 1000, Base::Level(id("L-2"))).read(&table, &survey);
    assert_eq!(shown_height(&below).length, mm(-175));
    assert_eq!(below.text(&units()).unwrap(), vec!["-175 mm".to_owned()]);
    // On the level exactly: no sign.
    table.levels.insert(id("L-2"), mm(2825));
    let on = elevation("F-1", 1000, 1000, Base::Level(id("L-2"))).read(&table, &survey);
    assert_eq!(on.text(&units()).unwrap(), vec!["0 mm".to_owned()]);
}

/// The roof's top at `y = k` steps is 3000 mm and `k / 4` of a step (it rises a quarter of a step
/// for each step along `y`); read from a level a whole number of steps from 3000 mm, an elevation
/// can be put anywhere near a half millimetre (3200 steps). Each case is `(k, the level's
/// elevation in steps, the words)`.
fn words_on_the_roof(cases: &[(i64, i64, &str)]) {
    let mut table = table();
    let survey = SurveyPoint::origin();
    for &(k, level, words) in cases {
        table.levels.insert(id("L-x"), Length::from_steps(level));
        let reading = elevation("R-1", 0, 0, Base::Level(id("L-x")))
            .with_point(Point::new(mm(5000), Length::from_steps(k)))
            .unwrap()
            .read(&table, &survey);
        assert_eq!(
            reading.text(&units()).unwrap(),
            vec![words.to_owned()],
            "{k} {level}"
        );
        // Exact only where the top is a whole number of steps high.
        assert_eq!(reading.exact(), k == 0, "{k} {level}");
    }
}

/// A sign stands before every height shown but zero: a height that rounds to nothing shows `0 mm`
/// from either side, and an exact half goes to the even millimetre, signed as shown.
#[test]
fn a_height_that_rounds_to_nothing_has_no_sign() {
    let base = steps(3000);
    words_on_the_roof(&[
        // One step above the level and one below.
        (0, base - 1, "0 mm"),
        (0, base + 1, "0 mm"),
        // Exactly a half, either way: to the even millimetre, 0.
        (0, base - 3200, "0 mm"),
        (0, base + 3200, "0 mm"),
        // Exactly 1.5 mm and 2.5 mm: to 2.
        (0, base - 9600, "+2 mm"),
        (0, base + 9600, "-2 mm"),
        (0, base - 16_000, "+2 mm"),
    ]);
}

/// An elevation's words are its true height rounded once, to the places the units show (whole
/// millimetres here, then metres to three places), never the nearest step rounded again.
#[test]
fn an_elevation_is_rounded_once_from_its_true_height() {
    let base = steps(3000);
    words_on_the_roof(&[
        // 3200 1/4 steps: a quarter of a step past a half, so up. The nearest step to it is the
        // half itself, which a second rounding would take to the even 0.
        (1, base - 3200, "+1 mm"),
        // 9599 3/4 steps: a quarter of a step short of 1.5 mm, so down, where the nearest step
        // (1.5 mm) would go up to 2.
        (3, base - 9599, "+1 mm"),
        // -3200 1/4 steps: a quarter of a step beyond -0.5 mm, so to -1, where the nearest step
        // (-0.5 mm) would go to 0.
        (3, base + 3201, "-1 mm"),
    ]);
    let mut table = table();
    let survey = SurveyPoint::origin();
    // In metres to three places, one place is a millimetre: 1234.5 mm and a quarter of a step
    // (7 900 800 1/4 steps) is 1.235 m, where the nearest step, 1234.5 mm, would go to 1.234.
    let mut metres = units();
    metres
        .set(
            Kind::Length,
            Format {
                unit: Unit::Metre,
                places: 3,
            },
        )
        .unwrap();
    table
        .levels
        .insert(id("L-x"), Length::from_steps(base - 7_900_800));
    let reading = elevation("R-1", 0, 0, Base::Level(id("L-x")))
        .with_point(Point::new(mm(5000), Length::from_steps(1)))
        .unwrap()
        .read(&table, &survey);
    assert_eq!(reading.text(&metres).unwrap(), vec!["+1.235 m".to_owned()]);
}

#[test]
fn a_spot_coordinate_reads_north_and_east_from_the_survey_point_as_it_moves() {
    let table = table();
    let spot = Spot::coordinate(id("SC-1"), id("V-1"), id("F-1"), at(1500, 1000)).unwrap();
    // Before a person sets one, the survey point is the origin: north is y, east is x.
    let reading = spot.read(&table, &Spots::default().survey());
    assert_eq!(north_east(&reading), (mm(1000), mm(1500), true));
    assert_eq!(
        reading.text(&units()).unwrap(),
        vec!["N 1000 mm".to_owned(), "E 1500 mm".to_owned()]
    );
    // The floor's top there, for its place in a section.
    assert_eq!(reading.height.as_ref().unwrap().length, mm(2825));
    // The survey point is put at (500, 200) in the plan, where the land is N 5 km, E 2 km: the
    // spot, 1000 east and 800 north of it, reads N 5000.8 m, E 2001 m.
    let moved = SurveyPoint::new(
        at(500, 200),
        mm(5_000_000),
        mm(2_000_000),
        Angle::from_units(0),
    )
    .unwrap();
    let reading = spot.read(&table, &moved);
    assert_eq!(north_east(&reading), (mm(5_000_800), mm(2_001_000), true));
    // True north a quarter turn anticlockwise of the plan's +y (toward -x): the offset (1000, 800)
    // turned a quarter clockwise is (800, -1000): 800 east, 1000 south.
    let turned = SurveyPoint::new(
        at(500, 200),
        mm(5_000_000),
        mm(2_000_000),
        Angle::from_units(90 * Angle::UNITS_PER_DEGREE),
    )
    .unwrap();
    assert_eq!(
        north_east(&spot.read(&table, &turned)),
        (mm(4_999_000), mm(2_000_800), true)
    );
    // A half turn: (1000, 800) becomes (-1000, -800).
    let half = SurveyPoint::new(
        at(500, 200),
        mm(0),
        mm(0),
        Angle::from_units(180 * Angle::UNITS_PER_DEGREE),
    )
    .unwrap();
    assert_eq!(
        north_east(&spot.read(&table, &half)),
        (mm(-800), mm(-1000), true)
    );
    // Three quarters (the same as a quarter the other way): (1000, 800) becomes (-800, 1000).
    let three = SurveyPoint::new(
        at(500, 200),
        mm(0),
        mm(0),
        Angle::from_units(-90 * Angle::UNITS_PER_DEGREE),
    )
    .unwrap();
    assert_eq!(
        three.angle(),
        Angle::from_units(270 * Angle::UNITS_PER_DEGREE)
    );
    assert_eq!(
        north_east(&spot.read(&table, &three)),
        (mm(1000), mm(-800), true)
    );
}

/// A survey's north and east go back to the plan's point they were read from (job 14.16), through
/// the survey point at every quarter turn exactly, and at 30 degrees to the nearest step; a point
/// beyond the kernel's grid is refused in words.
#[test]
fn a_survey_s_coordinates_go_back_to_the_point_of_the_plan() {
    let place =
        |survey: &SurveyPoint, north: i32, east: i32| survey.place_of(mm(north), mm(east)).unwrap();
    // The survey point at (500, 200), where the land is N 5 km, E 2 km.
    for (degrees, wanted) in [
        (0, at(1500, 1000)),
        (90, at(-300, 1200)),
        (180, at(-500, -600)),
        (270, at(1300, -800)),
    ] {
        let survey = SurveyPoint::new(
            at(500, 200),
            mm(5_000_000),
            mm(2_000_000),
            Angle::from_units(degrees * Angle::UNITS_PER_DEGREE),
        )
        .unwrap();
        // 800 north and 1000 east of the survey point's coordinates.
        assert_eq!(
            place(&survey, 5_000_800, 2_001_000),
            (wanted, true),
            "{degrees}"
        );
        let back = survey.coordinates(wanted).unwrap();
        assert_eq!(
            (back.north, back.east, back.exact),
            (mm(5_000_800), mm(2_001_000), true)
        );
        // The survey point's own coordinates are its place, at any angle.
        assert_eq!(place(&survey, 5_000_000, 2_000_000), (at(500, 200), true));
    }
    // True north at 30 degrees: east 5542563 steps and north -500 mm (where the point 1000 mm along
    // +x reads, to the nearest step) turned back is x 6400000.36..., y 0.20...: (1000 mm, 0).
    let thirty = SurveyPoint::new(
        at(0, 0),
        mm(0),
        mm(0),
        Angle::from_units(30 * Angle::UNITS_PER_DEGREE),
    )
    .unwrap();
    assert_eq!(
        thirty
            .place_of(mm(-500), Length::from_steps(5_542_563))
            .unwrap(),
        (at(1000, 0), false)
    );
    // A survey's coordinates read with the survey point left at the origin are kilometres beyond
    // the grid (NZTM's northings are near 5,900 km): refused, never wrapped.
    let origin = SurveyPoint::origin();
    assert_eq!(
        origin
            .place_of(Length::checked_from_mm(5_900_000_000).unwrap(), mm(0))
            .unwrap_err()
            .to_string(),
        DimensionError::OutOfRange("the coordinates' point is beyond the kernel's grid".to_owned())
            .to_string()
    );
}

#[test]
fn a_spot_coordinate_with_true_north_at_thirty_degrees_is_the_nearest_step() {
    let table = table();
    // The spot is 1000 mm along +x of the survey point; true north is 30 degrees anticlockwise of
    // +y, so the offset in true north's frame is (1000 cos 30, -1000 sin 30) = (866.0254..., -500):
    // east 866.0254037844386 mm (5542562.584220407 steps, the nearest 5542563), north -500 mm.
    let spot = Spot::coordinate(id("SC-1"), id("V-1"), id("F-1"), at(1000, 0)).unwrap();
    let survey = SurveyPoint::new(
        at(0, 0),
        mm(0),
        mm(0),
        Angle::from_units(30 * Angle::UNITS_PER_DEGREE),
    )
    .unwrap();
    assert_eq!(
        north_east(&spot.read(&table, &survey)),
        (mm(-500), Length::from_steps(5_542_563), false)
    );
    // At the survey point itself the coordinates are its own, exactly, at any angle.
    let there = Spot::coordinate(id("SC-2"), id("V-1"), id("F-1"), at(0, 0)).unwrap();
    assert!(there.read(&table, &survey).exact());
}

/// A coordinate's words are rounded once, from the value as worked out, never from the nearest
/// step to it. With true north at 30 degrees, a spot 2 steps along `+x` and 6397 along `+y` of the
/// survey point is `2 cos 30 + 6397 sin 30` = 3200.2320508... steps east, 0.5000362... mm, which
/// shows as 1 mm; the nearest step, 3200, is 0.5 mm exactly, which would show as 0 mm (a half to
/// the even one). North is `-2 sin 30 + 6397 cos 30` = 5538.9645080... steps, 0.8654632... mm: 1 mm.
#[test]
fn a_spot_coordinate_s_words_are_rounded_once_from_its_value() {
    let table = table();
    let survey = SurveyPoint::new(
        at(0, 0),
        mm(0),
        mm(0),
        Angle::from_units(30 * Angle::UNITS_PER_DEGREE),
    )
    .unwrap();
    let point = Point::new(Length::from_steps(2), Length::from_steps(6397));
    let reading = Spot::coordinate(id("SC-1"), id("V-1"), id("F-1"), point)
        .unwrap()
        .read(&table, &survey);
    assert_eq!(
        north_east(&reading),
        (Length::from_steps(5539), Length::from_steps(3200), false)
    );
    assert_eq!(
        reading.text(&units()).unwrap(),
        vec!["N 1 mm".to_owned(), "E 1 mm".to_owned()]
    );
}

#[test]
fn what_cannot_be_read_is_a_warning_by_name_never_a_wrong_number() {
    let table = table();
    let survey = SurveyPoint::origin();
    // A host that is not there.
    let gone = elevation("F-gone", 1000, 1000, Base::Datum).read(&table, &survey);
    assert_eq!(gone.value, None);
    assert_eq!(gone.height, None);
    assert_eq!(gone.warnings.len(), 1);
    assert_eq!(gone.warnings[0].kind, HOST_MISSING);
    assert_eq!(gone.warnings[0].elements, vec![id("SE-1"), id("F-gone")]);
    assert_eq!(
        gone.warnings[0].words,
        "Spot elevation SE-1: There is no floor, roof or stair F-gone here."
    );
    assert_eq!(gone.text(&units()).unwrap(), Vec::<String>::new());
    assert!(!gone.exact());
    // A host that cannot be read.
    let bad = elevation("F-bad", 1000, 1000, Base::Datum).read(&table, &survey);
    assert_eq!(bad.warnings[0].kind, HOST_MISSING);
    assert!(bad.warnings[0].words.ends_with("too far from the origin"));
    // A point in the floor's hole, and one off it: over no part of it.
    for (x, y) in [(3000, 3000), (7000, 1000)] {
        let off = elevation("F-1", x, y, Base::Datum).read(&table, &survey);
        assert_eq!(off.value, None);
        assert_eq!(off.warnings[0].kind, OFF_HOST);
        assert_eq!(
            off.warnings[0].words,
            "Spot elevation SE-1: its point is over no part of F-1."
        );
    }
    // On the hole's edge it is over the floor.
    let edge = elevation("F-1", 2000, 3000, Base::Datum).read(&table, &survey);
    assert_eq!(shown_height(&edge).length, mm(2825));
    // A level that is gone: no value, but the height is still known.
    let level = elevation("F-1", 1000, 1000, Base::Level(id("L-gone"))).read(&table, &survey);
    assert_eq!(level.value, None);
    assert_eq!(level.height.as_ref().unwrap().length, mm(2825));
    assert_eq!(level.warnings[0].kind, LEVEL_MISSING);
    assert_eq!(level.warnings[0].elements, vec![id("SE-1"), id("L-gone")]);
    // A gone level and an off point: both said.
    let both = elevation("F-1", 7000, 1000, Base::Level(id("L-gone"))).read(&table, &survey);
    let kinds: Vec<&str> = both.warnings.iter().map(|w| w.kind).collect();
    assert_eq!(kinds, vec![OFF_HOST, LEVEL_MISSING]);
    // A coordinate keeps its north and east when its host is gone: they are of its own point.
    let coordinate = Spot::coordinate(id("SC-1"), id("V-1"), id("F-gone"), at(10, 20)).unwrap();
    let reading = coordinate.read(&table, &survey);
    assert_eq!(reading.height, None);
    assert_eq!(reading.warnings[0].kind, HOST_MISSING);
    assert_eq!(
        reading.text(&units()).unwrap(),
        vec!["N 20 mm".to_owned(), "E 10 mm".to_owned()]
    );
    // Coordinates past what a length holds.
    let far = SurveyPoint::new(
        at(0, 0),
        Length::from_steps(i64::MAX),
        mm(0),
        Angle::from_units(0),
    )
    .unwrap();
    let past = coordinate.read(&table, &far);
    assert_eq!(past.value, None);
    assert_eq!(past.warnings.last().unwrap().kind, OUT_OF_RANGE);
}

#[test]
fn the_first_point_over_a_host_along_a_section_is_found_exactly() {
    let floor = table().tops.remove(&id("F-1")).unwrap().unwrap();
    // From (1000, -5000) looking +y: the floor's edge y = 0 is 5000 mm on.
    assert_eq!(
        floor.first_along([steps(1000), steps(-5000)], Heading::PlusY, steps(10_000)),
        Some([steps(1000), 0])
    );
    // Not seen within 4 m.
    assert_eq!(
        floor.first_along([steps(1000), steps(-5000)], Heading::PlusY, steps(4000)),
        None
    );
    // From inside the floor: that point itself.
    assert_eq!(
        floor.first_along([steps(1000), steps(1000)], Heading::MinusX, 0),
        Some([steps(1000), steps(1000)])
    );
    // From inside the hole looking -x: the hole's edge at x = 2000.
    assert_eq!(
        floor.first_along([steps(3000), steps(3000)], Heading::MinusX, steps(5000)),
        Some([steps(2000), steps(3000)])
    );
    // Looking -y from above the floor, along the line x = 6000 (its edge): met at y = 6000.
    assert_eq!(
        floor.first_along([steps(6000), steps(9000)], Heading::MinusY, steps(9000)),
        Some([steps(6000), steps(6000)])
    );
    // Missed altogether.
    assert_eq!(
        floor.first_along([steps(7000), steps(9000)], Heading::MinusY, steps(90_000)),
        None
    );
    // A slanted edge, x + 3y = 3 steps from (0, 0) to (3, 0) to (0, 1): looking +x along y = 0
    // from x = -5 the first point is x = 0; along the line y = 1 the triangle's top corner (0, 1).
    let slanted = Top::new(
        mm(0),
        vec![Patch::level(vec![[0, 0], [3, 0], [0, 1]], Vec::new(), 0).unwrap()],
    );
    assert_eq!(
        slanted.first_along([-5, 0], Heading::PlusX, 100),
        Some([0, 0])
    );
    assert_eq!(
        slanted.first_along([-5, 1], Heading::PlusX, 100),
        Some([0, 1])
    );
    // Looking -x from x = 10 along y = 0: the edge from (3, 0) to (0, 1) meets y = 0 at x = 3.
    assert_eq!(
        slanted.first_along([10, 0], Heading::MinusX, 100),
        Some([3, 0])
    );
    // A triangle whose slanted edge meets the line between steps: from (0, 0) to (10, 0) to
    // (0, 3); along y = 1 looking -x from x = 20 the edge is met at x = 20/3, and the first whole
    // step over the triangle is x = 6.
    let thin = Top::new(
        mm(0),
        vec![Patch::level(vec![[0, 0], [10, 0], [0, 3]], Vec::new(), 0).unwrap()],
    );
    assert_eq!(
        thin.first_along([20, 1], Heading::MinusX, 100),
        Some([6, 1])
    );
    // Looking +x from x = -4 along y = 1: the edge x = 0 at x = 0.
    assert_eq!(thin.first_along([-4, 1], Heading::PlusX, 100), Some([0, 1]));
    assert_eq!(Heading::of([0, -7]), Some(Heading::MinusY));
    assert_eq!(Heading::of([7, 0]), Some(Heading::PlusX));
    assert_eq!(Heading::of([-7, 0]), Some(Heading::MinusX));
    assert_eq!(Heading::of([0, 7]), Some(Heading::PlusY));
    assert_eq!(Heading::of([1, 1]), None);
    assert_eq!(Heading::of([0, 0]), None);
}

#[test]
fn a_face_through_its_corners_is_its_plane_and_an_upright_one_is_none() {
    // The roof's plane through three of its corners: (0,0,0), (10,0,0), (10,4,1) in metres.
    let corners = [
        [0, 0, 0],
        [steps(10_000), 0, 0],
        [steps(10_000), steps(4000), steps(1000)],
        [0, steps(4000), steps(1000)],
    ];
    let patch = Patch::of_corners(&corners).unwrap().unwrap();
    assert_eq!(patch.outer().len(), 4);
    let top = Top::new(mm(3000), vec![patch]);
    assert_eq!(
        top.height_at([steps(5000), steps(2000)]),
        Some(construct_params::Ratio::from_integer(BigInt::from(steps(
            3500
        ))))
    );
    // Three corners on one line first: the next one makes the plane.
    let first_on_a_line = [[0, 0, 0], [5, 0, 0], [10, 0, 0], [0, 10, 10]];
    let patch = Patch::of_corners(&first_on_a_line).unwrap().unwrap();
    assert_eq!(
        patch.height_at([0, 5]),
        Ratio::from_integer(BigInt::from(5))
    );
    // A plane tilted both ways, through (10, 20, 30) square to (1, 2, 4): z = 30 - ((x - 10) +
    // 2 (y - 20)) / 4, so over (30, 50) it is 30 - (20 + 60) / 4 = 10, and over (31, 50)
    // 30 - (21 + 60) / 4 = 39/4.
    let tilted = Patch::plane(
        vec![[0, 0], [100, 0], [0, 100]],
        Vec::new(),
        [10, 20, 30],
        [1, 2, 4],
    )
    .unwrap();
    assert_eq!(
        tilted.height_at([30, 50]),
        Ratio::from_integer(BigInt::from(10))
    );
    assert_eq!(
        tilted.height_at([31, 50]),
        Ratio::new(BigInt::from(39), BigInt::from(4))
    );
    // A hole of three corners is enough: a point inside it is not over the patch, its corner is.
    let holed = Patch::level(
        vec![[0, 0], [10, 0], [10, 10], [0, 10]],
        vec![vec![[2, 2], [8, 2], [5, 8]]],
        0,
    )
    .unwrap();
    assert!(!holed.covers([5, 4]));
    assert!(holed.covers([2, 2]));
    assert!(holed.covers([1, 5]));
    // A riser: upright, so no patch.
    assert_eq!(
        Patch::of_corners(&[[0, 0, 0], [0, 10, 0], [0, 10, 5], [0, 0, 5]]).unwrap(),
        None
    );
    // All on one line, or none: no patch.
    assert_eq!(
        Patch::of_corners(&[[0, 0, 0], [1, 1, 1], [2, 2, 2]]).unwrap(),
        None
    );
    assert_eq!(Patch::of_corners(&[]).unwrap(), None);
    // Past the grid: refused.
    let far = construct_grids::LIMIT.steps() + 1;
    assert!(matches!(
        Patch::of_corners(&[[0, 0, 0], [far, 0, 0], [0, 1, 0]]),
        Err(DimensionError::OutOfRange(_))
    ));
    // A corner past the grid on either axis alone.
    for corner in [[far, 0], [0, far]] {
        assert!(matches!(
            Patch::level(vec![[0, 0], corner, [1, 1]], Vec::new(), 0),
            Err(DimensionError::OutOfRange(_))
        ));
    }
    assert!(matches!(
        Patch::level(vec![[0, 0], [1, 0]], Vec::new(), 0),
        Err(DimensionError::OutOfRange(_))
    ));
    assert!(matches!(
        Patch::level(vec![[0, 0], [1, 0], [0, 1]], vec![vec![[0, 0]]], 0),
        Err(DimensionError::OutOfRange(_))
    ));
    assert!(matches!(
        Patch::plane(
            vec![[0, 0], [1, 0], [0, 1]],
            Vec::new(),
            [0, 0, far],
            [0, 0, 1]
        ),
        Err(DimensionError::OutOfRange(_))
    ));
    assert!(matches!(
        Patch::plane(
            vec![[0, 0], [1, 0], [0, 1]],
            Vec::new(),
            [0, 0, 0],
            [1, 0, 0]
        ),
        Err(DimensionError::OutOfRange(_))
    ));
    // Off every patch: none.
    assert_eq!(top_of_one().height_at([50, 50]), None);
}

fn top_of_one() -> Top {
    Top::new(
        mm(0),
        vec![Patch::level(vec![[0, 0], [10, 0], [10, 10], [0, 10]], Vec::new(), 7).unwrap()],
    )
}

#[test]
fn the_nearest_step_rounds_a_half_up() {
    let r = |n: i64, d: i64| Ratio::new(BigInt::from(n), BigInt::from(d));
    assert_eq!(nearest(&r(1, 2)), Some(1));
    assert_eq!(nearest(&r(-1, 2)), Some(0));
    assert_eq!(nearest(&r(-3, 2)), Some(-1));
    assert_eq!(nearest(&r(7, 3)), Some(2));
    assert_eq!(nearest(&r(-7, 3)), Some(-2));
    assert_eq!(
        nearest(&Ratio::from_integer(BigInt::from(i64::MAX) * 2)),
        None
    );
    // A height of the top over its own zero, plus its base.
    assert_eq!(
        top_of_one().height_at([5, 5]),
        Some(Ratio::from_integer(BigInt::from(7)))
    );
    assert_eq!(top_of_one().base(), mm(0));
    assert_eq!(top_of_one().patches().len(), 1);
    assert!(top_of_one().covers([10, 10]));
    assert!(!top_of_one().covers([11, 10]));
}

const ELEVATION_ROW: &str = concat!(
    r#"{"id":"SE-1","document":"DOC-1","kind":"spot.elevation","name":"Spot elevation","level":0,"#,
    r#""placement":{"x":0,"y":0,"z":0},"#,
    r#""recipe":{"owner":"construct","schema":1,"op":"spot.elevation","op_version":1,"args":{}},"#,
    r#""props":{"@category":"5400","@spot.host":"R-1","@spot.level":"L-2","@spot.view":"V-1","#,
    r#""@spot.x":"length:q0:32000000","@spot.y":"length:q0:-6400"},"references":[]}"#
);

const SURVEY_ROW: &str = concat!(
    r#"{"id":"survey-point","document":"DOC-1","kind":"spot.survey","name":"Survey point","level":0,"#,
    r#""placement":{"x":0,"y":0,"z":0},"#,
    r#""recipe":{"owner":"construct","schema":1,"op":"spot.survey","op_version":1,"args":{}},"#,
    r#""props":{"@category":"5400","@survey.angle":"angle:2430000000","@survey.east":"length:q0:12800","#,
    r#""@survey.north":"length:q0:-6400","@survey.x":"length:q0:0","@survey.y":"length:q0:64000"},"#,
    r#""references":[]}"#
);

fn row(element: &Element) -> String {
    serde_json::to_string(element).unwrap()
}

#[test]
fn spots_and_the_survey_point_are_written_in_one_spelling_and_read_back_strictly() {
    let doc = id("DOC-1");
    let spot = elevation("R-1", 5000, -1, Base::Level(id("L-2")));
    let record = spot.to_record(&doc);
    assert_eq!(row(&record), ELEVATION_ROW);
    assert!(is_spot_record(&record));
    // A record of another kind is not a spot's.
    let mut floor = record.clone();
    floor.kind = "floor".to_owned();
    assert!(!is_spot_record(&floor));
    assert_eq!(Spot::from_record(&record).unwrap(), spot);
    // From the datum: no level key.
    let datum = elevation("R-1", 5000, -1, Base::Datum);
    let record = datum.to_record(&doc);
    assert!(!record.props.contains_key("@spot.level"));
    assert_eq!(Spot::from_record(&record).unwrap(), datum);
    // A coordinate.
    let coordinate = Spot::coordinate(id("SC-1"), id("V-2"), id("S-1"), at(1, 2)).unwrap();
    let record = coordinate.to_record(&doc);
    assert_eq!(record.kind, "spot.coordinate");
    assert_eq!(record.name, "Spot coordinate");
    assert_eq!(Spot::from_record(&record).unwrap(), coordinate);
    assert_eq!(coordinate.kind(), SpotKind::Coordinate);
    assert_eq!(coordinate.base(), &Base::Datum);
    assert_eq!(coordinate.view(), &id("V-2"));
    assert_eq!(coordinate.host(), &id("S-1"));
    assert_eq!(coordinate.at(), at(1, 2));
    assert_eq!(coordinate.id(), &id("SC-1"));
    // A survey point, its angle a quarter turn less than none (kept as three quarters).
    let survey = SurveyPoint::new(
        at(0, 10),
        mm(-1),
        mm(2),
        Angle::from_units(-90 * Angle::UNITS_PER_DEGREE),
    )
    .unwrap();
    let record = survey.to_record(&survey_id().unwrap(), &doc);
    assert_eq!(row(&record), SURVEY_ROW);
    assert!(is_spot_record(&record));
    assert_eq!(SurveyPoint::from_record(&record).unwrap(), survey);
    assert_eq!(survey.at(), at(0, 10));
    assert_eq!(survey.north(), mm(-1));
    assert_eq!(survey.east(), mm(2));
    assert_eq!(SURVEY_ID, "survey-point");

    // Anything writing would not give is refused, naming the record.
    let refused = |record: &Element| match Spot::from_record(record) {
        Err(DimensionError::Malformed(why)) => why,
        other => panic!("not refused: {other:?}"),
    };
    let base = spot.to_record(&doc);
    let mut wrong = base.clone();
    wrong.kind = "spot.other".to_owned();
    assert_eq!(
        refused(&wrong),
        "The spot record SE-1 is not of a spot's kind."
    );
    let mut wrong = base.clone();
    wrong
        .props
        .insert("@spot.x".to_owned(), "length:2400".to_owned());
    assert_eq!(
        refused(&wrong),
        "The spot record SE-1 is not as a spot record is written."
    );
    let mut wrong = base.clone();
    wrong.props.remove("@spot.host");
    assert_eq!(
        refused(&wrong),
        "The spot record SE-1 holds no @spot.host ID."
    );
    let mut wrong = base.clone();
    wrong
        .props
        .insert("@spot.level".to_owned(), "not an id!".to_owned());
    assert_eq!(
        refused(&wrong),
        "The spot record SE-1 holds no @spot.level ID."
    );
    let mut wrong = base.clone();
    wrong
        .props
        .insert("@spot.y".to_owned(), "text:2".to_owned());
    assert_eq!(
        refused(&wrong),
        "The spot record SE-1 holds no @spot.y length."
    );
    let mut wrong = base.clone();
    wrong
        .props
        .insert("@spot.extra".to_owned(), "text:2".to_owned());
    assert_eq!(
        refused(&wrong),
        "The spot record SE-1 is not as a spot record is written."
    );
    let mut wrong = base.clone();
    wrong.placement.x = 1;
    assert_eq!(
        refused(&wrong),
        "The spot record SE-1 is not as a spot record is written."
    );
    let mut wrong = coordinate.to_record(&doc);
    wrong
        .props
        .insert("@spot.level".to_owned(), "L-1".to_owned());
    assert_eq!(
        refused(&wrong),
        "The spot record SC-1 is not as a spot record is written."
    );
    let mut wrong = base.clone();
    wrong.props.insert(
        "@spot.x".to_owned(),
        format!("length:q0:{}", construct_grids::LIMIT.steps() + 1),
    );
    assert_eq!(
        refused(&wrong),
        "The spot record SE-1 Out of range: a spot's point is beyond the kernel's grid.."
    );

    let survey_refused = |record: &Element| match SurveyPoint::from_record(record) {
        Err(DimensionError::Malformed(why)) => why,
        other => panic!("not refused: {other:?}"),
    };
    let base = survey.to_record(&survey_id().unwrap(), &doc);
    let mut wrong = base.clone();
    wrong.id = id("survey-2");
    assert_eq!(
        survey_refused(&wrong),
        "The survey point record survey-2 is not the document's one survey point."
    );
    let mut wrong = base.clone();
    wrong
        .props
        .insert("@survey.angle".to_owned(), "angle:3240000000".to_owned());
    assert_eq!(
        survey_refused(&wrong),
        "The survey point record survey-point is not as a survey point record is written."
    );
    let mut wrong = base.clone();
    wrong
        .props
        .insert("@survey.angle".to_owned(), "length:q0:1".to_owned());
    assert_eq!(
        survey_refused(&wrong),
        "The survey point record survey-point holds @survey.angle that is not an angle."
    );
    let mut wrong = base.clone();
    wrong
        .props
        .insert("@survey.north".to_owned(), "angle:1".to_owned());
    assert_eq!(
        survey_refused(&wrong),
        "The survey point record survey-point holds @survey.north that is not a length."
    );
    let mut wrong = base.clone();
    wrong.props.remove("@survey.east");
    assert_eq!(
        survey_refused(&wrong),
        "The survey point record survey-point holds no @survey.east."
    );
    let mut wrong = base.clone();
    wrong.props.insert(
        "@survey.x".to_owned(),
        format!("length:q0:{}", construct_grids::LIMIT.steps() + 1),
    );
    assert!(survey_refused(&wrong).contains("beyond the kernel's grid"));
    let mut wrong = base;
    wrong.name = "Survey".to_owned();
    assert_eq!(
        survey_refused(&wrong),
        "The survey point record survey-point is not as a survey point record is written."
    );
}

#[test]
fn a_document_lists_its_spots_by_view_and_its_one_survey_point() {
    let doc = id("DOC-1");
    let one = Spot::elevation(id("SE-1"), id("V-1"), id("F-1"), at(1, 1), Base::Datum).unwrap();
    let two = Spot::coordinate(id("SC-2"), id("V-2"), id("F-1"), at(2, 2)).unwrap();
    let three = Spot::elevation(id("SE-3"), id("V-1"), id("R-1"), at(3, 3), Base::Datum).unwrap();
    let mut other = one.to_record(&doc);
    other.id = id("X-1");
    other.kind = "dimension.style".to_owned();
    let records = [
        one.to_record(&doc),
        two.to_record(&doc),
        three.to_record(&doc),
        other,
    ];
    let spots = Spots::from_records(records.iter()).unwrap();
    assert_eq!(spots.all().len(), 3);
    assert_eq!(spots.get(&id("SC-2")), Some(&two));
    assert_eq!(spots.get(&id("X-1")), None);
    let in_one: Vec<&Id> = spots
        .of_view(&id("V-1"))
        .into_iter()
        .map(Spot::id)
        .collect();
    assert_eq!(in_one, vec![&id("SE-1"), &id("SE-3")]);
    assert!(!spots.has_survey());
    assert_eq!(spots.survey(), SurveyPoint::origin());
    let survey = SurveyPoint::new(at(5, 5), mm(1), mm(2), Angle::from_units(3)).unwrap();
    let with = [survey.to_record(&survey_id().unwrap(), &doc)];
    let spots = Spots::from_records(with.iter()).unwrap();
    assert!(spots.has_survey());
    assert_eq!(spots.survey(), survey);
    // A spot record that does not read stops the reading, naming it.
    let mut bad = one.to_record(&doc);
    bad.name = "Spot".to_owned();
    assert!(matches!(
        Spots::from_records([bad].iter()),
        Err(DimensionError::Malformed(_))
    ));
    let mut bad = survey.to_record(&survey_id().unwrap(), &doc);
    bad.name = "Survey".to_owned();
    assert!(matches!(
        Spots::from_records([bad].iter()),
        Err(DimensionError::Malformed(_))
    ));
}

#[test]
fn a_spot_moves_and_changes_its_base_and_refuses_what_it_cannot_be() {
    let spot = elevation("F-1", 0, 0, Base::Datum);
    let far = Point::new(
        Length::from_steps(construct_grids::LIMIT.steps() + 1),
        mm(0),
    );
    assert!(matches!(
        spot.clone().with_point(far),
        Err(DimensionError::OutOfRange(_))
    ));
    assert!(matches!(
        Spot::elevation(id("S"), id("V"), id("H"), far, Base::Datum),
        Err(DimensionError::OutOfRange(_))
    ));
    assert!(matches!(
        Spot::coordinate(id("S"), id("V"), id("H"), far),
        Err(DimensionError::OutOfRange(_))
    ));
    assert!(matches!(
        SurveyPoint::new(far, mm(0), mm(0), Angle::from_units(0)),
        Err(DimensionError::OutOfRange(_))
    ));
    let moved = spot.clone().with_point(at(5, 6)).unwrap();
    assert_eq!(moved.at(), at(5, 6));
    let based = spot.with_base(Base::Level(id("L-1"))).unwrap();
    assert_eq!(based.base(), &Base::Level(id("L-1")));
    let coordinate = Spot::coordinate(id("SC-1"), id("V-1"), id("F-1"), at(0, 0)).unwrap();
    assert_eq!(
        coordinate.with_base(Base::Datum),
        Err(DimensionError::WrongLayout(
            "A spot coordinate reads north and east, not a height from a level.".to_owned()
        ))
    );
    // A coordinate's point past the grid is refused as it is read, too.
    let survey = SurveyPoint::origin();
    assert!(matches!(
        survey.coordinates(far),
        Err(DimensionError::OutOfRange(_))
    ));
    assert_eq!(SpotKind::Elevation.key(), "elevation");
    assert_eq!(SpotKind::Coordinate.key(), "coordinate");
    assert_eq!(
        SpotKind::of_record_kind("spot.elevation"),
        Some(SpotKind::Elevation)
    );
    assert_eq!(SpotKind::of_record_kind("spot.survey"), None);
}
