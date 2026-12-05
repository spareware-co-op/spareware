//! The groups a person keeps, put on the plan through the survey point (src/place.rs).

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_dimensions::SurveyPoint;
use construct_grids::Point as PlanPoint;
use construct_params::{Angle, Length};
use construct_site::{Point, SitePoint, segment};
use construct_survey::columns::{Columns, Delimiter, read};
use construct_survey::{LineSkipped, Skipped, SurveyError, Unit, landxml, place, place_ground};

fn mm(mm: i64) -> Length {
    Length::from_steps(mm * 6_400)
}

/// A site point, place and elevation in millimetres.
fn site(x: i64, y: i64, elevation: i64) -> SitePoint {
    SitePoint {
        at: Point {
            x: x * 6_400,
            y: y * 6_400,
        },
        elevation: mm(elevation),
    }
}

fn skip(line: usize, why: &str) -> Skipped {
    Skipped {
        line,
        why: why.to_owned(),
    }
}

const COLUMNS: Columns = Columns {
    east: 0,
    north: 1,
    elevation: 2,
    code: Some(3),
    unit: Unit::Metre,
};

/// NZTM-sized coordinates, codes for ground and trees.
const FILE: &str = "1757000,5920000,10,G\n\
    1757010,5920000,11,T\n\
    1757000,5920010,12,G\n\
    1757000.00000004,5920010,13,G\n\
    1757010,5920010,99999,G\n";

/// The survey point at (500, 200) in plan, where the land is E 1,757,000 m, N 5,920,000 m.
fn survey_point(degrees: i64) -> SurveyPoint {
    SurveyPoint::new(
        PlanPoint::new(mm(500), mm(200)),
        mm(5_920_000_000),
        mm(1_757_000_000),
        Angle::from_units(degrees * Angle::UNITS_PER_DEGREE),
    )
    .unwrap()
}

/// The kept groups go to the plan through the survey point, in the file's order; a point at a
/// place an earlier line's point stands is skipped naming that line, and one beyond a site's reach
/// with the site's words.
#[test]
fn the_kept_groups_go_to_the_plan_through_the_survey_point() {
    let survey = read(FILE.as_bytes(), Delimiter::Comma, &COLUMNS).unwrap();
    let placed = place(&survey, &["G"], &survey_point(0)).unwrap();
    assert_eq!(
        placed.points.points(),
        [site(500, 200, 10_000), site(500, 10_200, 12_000)]
    );
    assert_eq!(
        placed.skipped,
        [
            skip(4, "its point stands where the point of line 3 does"),
            skip(
                5,
                "the point at x 10500 mm, y 10200 mm is more than 20000000 mm above or below the \
                 project's zero"
            ),
        ]
    );
    // Both groups, true north a quarter turn anticlockwise of the plan's +y: 10 m east is 10 m
    // along +y, 10 m north is 10 m along -x.
    let placed = place(&survey, &["T", "G"], &survey_point(90)).unwrap();
    assert_eq!(
        placed.points.points(),
        [
            site(-9_500, 200, 12_000),
            site(500, 200, 10_000),
            site(500, 10_200, 11_000)
        ]
    );
    assert_eq!(placed.skipped.len(), 2);
}

/// With the survey point left at the origin, a country's coordinates are beyond the model's
/// reach: every point is skipped and nothing is left.
#[test]
fn coordinates_beyond_the_model_s_reach_are_skipped() {
    let survey = read(FILE.as_bytes(), Delimiter::Comma, &COLUMNS).unwrap();
    assert_eq!(
        place(&survey, &["T"], &SurveyPoint::origin()),
        Err(SurveyError::NoPoints)
    );
    let near = read(
        b"1,2,3,G\n1757000,5920000,10,G\n",
        Delimiter::Comma,
        &COLUMNS,
    )
    .unwrap();
    let placed = place(&near, &["G"], &SurveyPoint::origin()).unwrap();
    assert_eq!(placed.points.points(), [site(1_000, 2_000, 3_000)]);
    assert_eq!(
        placed.skipped,
        [skip(
            2,
            "its point is beyond the model's reach from the survey point"
        )]
    );
}

/// A group the survey does not have is refused by name.
#[test]
fn a_group_the_survey_does_not_have_is_refused() {
    let survey = read(FILE.as_bytes(), Delimiter::Comma, &COLUMNS).unwrap();
    let refused = place(&survey, &["G", "Roof"], &survey_point(0)).unwrap_err();
    assert_eq!(
        refused,
        SurveyError::NoGroup {
            name: "Roof".to_owned()
        }
    );
    assert_eq!(refused.to_string(), "the survey has no group \"Roof\"");
    assert_eq!(
        place(&survey, &[], &survey_point(0)),
        Err(SurveyError::NoPoints)
    );
}

/// The same point twice, at the same place and elevation, is one point, passed over without a
/// word; a survey names its lines.
#[test]
fn the_same_point_twice_is_one_point() {
    let survey = read(b"1,2,3,G\n1,2,3,G\n1,2,4,G\n", Delimiter::Comma, &COLUMNS).unwrap();
    let placed = place(&survey, &["G"], &SurveyPoint::origin()).unwrap();
    assert_eq!(placed.points.points(), [site(1_000, 2_000, 3_000)]);
    assert_eq!(
        placed.skipped,
        [skip(3, "its point stands where the point of line 1 does")]
    );
}

fn line_skip(breakline: usize, why: &str) -> LineSkipped {
    LineSkipped {
        group: "G".to_owned(),
        breakline,
        why: why.to_owned(),
    }
}

/// A corner `[x, y, z]` in grid steps, given in millimetres.
fn corner(x: i64, y: i64, z: i64) -> [i64; 3] {
    [x * 6_400, y * 6_400, z * 6_400]
}

/// A `LandXML` surface G (north, east, elevation in metres) of three points and six breaklines:
/// one passing over a point, one kept, one crossing it, one with both corners at one place, one
/// with a corner where a point stands at another elevation, the kept one again the other way, and
/// one with a corner beyond the model's reach and another beyond a site's elevations.
const GROUND: &str = "<LandXML><Units><Metric linearUnit=\"meter\"/></Units><Surfaces>\
    <Surface name=\"G\"><SourceData><Breaklines>\
    <Breakline><PntList3D>0 0 1 0 10 2 10 10 3</PntList3D></Breakline>\
    <Breakline><PntList3D>5 -5 4 5 20 4</PntList3D></Breakline>\
    <Breakline><PntList3D>20 0 9 20 0 9</PntList3D></Breakline>\
    <Breakline><PntList3D>0 10 7 0 20 2</PntList3D></Breakline>\
    <Breakline><PntList3D>10 10 3 0 10 2</PntList3D></Breakline>\
    <Breakline><PntList3D>5920000 1757000 1 20 20 5 1 1 99999</PntList3D></Breakline>\
    </Breaklines></SourceData>\
    <Definition><Pnts><P>0 0 1</P><P>20 20 5</P><P>0 5 9</P></Pnts></Definition>\
    </Surface></Surfaces></LandXML>";

/// The kept groups' breaklines go to the plan with the points: each corner a point (one where a
/// point stands at its elevation is that point), each segment between two of them; a segment over
/// a point or crossing one kept before it is left out in construct-site's words, a corner beyond
/// reach or where a point stands at another elevation is named, and the same segment twice or two
/// corners at one place pass without a word.
#[test]
fn the_kept_breaklines_go_to_the_plan_with_their_corners() {
    let survey = landxml::read(GROUND.as_bytes()).unwrap();
    let ground = place_ground(&survey, &["G"], &SurveyPoint::origin()).unwrap();
    assert_eq!(
        ground.points.points(),
        [
            site(-5_000, 5_000, 4_000),
            site(0, 0, 1_000),
            site(0, 20_000, 9_000),
            site(5_000, 0, 9_000),
            site(10_000, 0, 2_000),
            site(10_000, 10_000, 3_000),
            site(20_000, 0, 2_000),
            site(20_000, 5_000, 4_000),
            site(20_000, 20_000, 5_000),
        ]
    );
    assert_eq!(
        ground.breaks.segments(),
        [segment(
            corner(10_000, 10_000, 3_000),
            corner(10_000, 0, 2_000)
        )]
    );
    assert_eq!(ground.skipped, Vec::new());
    assert_eq!(
        ground.lines_skipped,
        [
            line_skip(
                1,
                "the breakline from x 0 mm, y 0 mm to x 10000 mm, y 0 mm passes over the point at \
                 x 5000 mm, y 0 mm: make that point one of its corners"
            ),
            line_skip(
                2,
                "the breakline from x -5000 mm, y 5000 mm to x 20000 mm, y 5000 mm crosses the \
                 breakline from x 10000 mm, y 0 mm to x 10000 mm, y 10000 mm: breaklines meet only \
                 at their corners"
            ),
            line_skip(
                4,
                "its corner x 10000 mm, y 0 mm stands where a point does, at another elevation"
            ),
            line_skip(
                6,
                "its corner 1 is beyond the model's reach from the survey point"
            ),
            line_skip(
                6,
                "its corner 3: the point at x 1000 mm, y 1000 mm is more than 20000000 mm above or \
                 below the project's zero"
            ),
        ]
    );
    // The points alone are placed as before, the corners left out.
    let placed = place(&survey, &["G"], &SurveyPoint::origin()).unwrap();
    assert_eq!(
        placed.points.points(),
        [
            site(0, 0, 1_000),
            site(5_000, 0, 9_000),
            site(20_000, 20_000, 5_000)
        ]
    );
}

/// A breakline's corners where no point is left are the ground's points; a group the survey does
/// not have is refused by name, and nothing kept is no points.
#[test]
fn a_breakline_alone_is_ground() {
    let file = "<LandXML><Units><Metric linearUnit=\"meter\"/></Units><Surfaces>\
        <Surface name=\"G\"><Definition><Pnts><P>5920000 1757000 1</P></Pnts></Definition>\
        </Surface></Surfaces>\
        <Breakline><PntList3D>0 0 1 3 4 2</PntList3D></Breakline></LandXML>";
    let survey = landxml::read(file.as_bytes()).unwrap();
    let ground =
        place_ground(&survey, &[landxml::BREAKLINES, "G"], &SurveyPoint::origin()).unwrap();
    assert_eq!(
        ground.points.points(),
        [site(0, 0, 1_000), site(4_000, 3_000, 2_000)]
    );
    assert_eq!(
        ground.breaks.segments(),
        [segment(corner(0, 0, 1_000), corner(4_000, 3_000, 2_000))]
    );
    assert_eq!(
        ground.skipped,
        [skip(
            1,
            "its point is beyond the model's reach from the survey point"
        )]
    );
    assert_eq!(ground.lines_skipped, Vec::new());
    assert_eq!(
        place(&survey, &["G"], &SurveyPoint::origin()),
        Err(SurveyError::NoPoints)
    );
    assert_eq!(
        place_ground(&survey, &["G"], &SurveyPoint::origin()),
        Err(SurveyError::NoPoints)
    );
    assert_eq!(
        place_ground(&survey, &["Roof"], &SurveyPoint::origin()),
        Err(SurveyError::NoGroup {
            name: "Roof".to_owned()
        })
    );
}
