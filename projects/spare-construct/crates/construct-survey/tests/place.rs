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
use construct_site::{Point, SitePoint};
use construct_survey::columns::{Columns, Delimiter, read};
use construct_survey::{Skipped, SurveyError, Unit, place};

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
