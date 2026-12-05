//! A site's points: each checked on its own and against the others, known by its place, and
//! stored in one spelling.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, mm, pt, steps};
use construct_params::Length;
use construct_site::{ELEVATION_LIMIT, Point, Points, SiteError, place};
use construct_solver::COORD_LIMIT;
use serde_json::json;

/// Points that pass every check are held by `x`, then `y`, whatever order they came in, and
/// found by their place.
#[test]
fn points_are_held_by_place_and_found_by_it() {
    let points = Points::new(vec![pt(0, 1000, 30), pt(1000, 0, -20), pt(0, 0, 10)]).unwrap();
    let places: Vec<[i64; 2]> = points.points().iter().map(|p| [p.at.x, p.at.y]).collect();
    assert_eq!(places, [[0, 0], [0, 1000 * MM], [1000 * MM, 0]]);
    assert_eq!(
        points.at(Point { x: 1000 * MM, y: 0 }),
        Some(&pt(1000, 0, -20))
    );
    assert_eq!(points.at(Point { x: 1, y: 0 }), None);
    assert_eq!(points.range(), Some((mm(-20), mm(30))));
    assert_eq!(points.len(), 3);
    assert!(!points.is_empty());
    let none = Points::new(Vec::new()).unwrap();
    assert_eq!(none.range(), None);
    assert!(none.is_empty());
}

/// A place in a refusal is written in millimetres.
#[test]
fn a_place_is_written_in_millimetres() {
    assert_eq!(
        place(Point {
            x: 1500 * MM,
            y: -MM
        }),
        "x 1500 mm, y -1 mm"
    );
}

/// Two points at one place in plan are refused, naming the place, even at different elevations.
#[test]
fn two_points_at_one_place_are_refused() {
    let refused = Points::new(vec![pt(0, 0, 0), pt(500, 500, 0), pt(500, 500, 900)]);
    assert_eq!(
        refused,
        Err(SiteError::PointsMeet {
            at: "x 500 mm, y 500 mm".to_owned()
        })
    );
    assert_eq!(
        refused.unwrap_err().to_string(),
        "two points stand at x 500 mm, y 500 mm"
    );
}

/// A point just within the grid's reach is held; one step past it, either way, on either axis,
/// is refused.
#[test]
fn a_point_past_the_grids_reach_is_refused() {
    assert!(Points::new(vec![steps(COORD_LIMIT, -COORD_LIMIT, 0)]).is_ok());
    for (x, y) in [
        (COORD_LIMIT + 1, 0),
        (-COORD_LIMIT - 1, 0),
        (0, COORD_LIMIT + 1),
        (0, -COORD_LIMIT - 1),
    ] {
        assert_eq!(
            Points::new(vec![steps(x, y, 0)]),
            Err(SiteError::PointFar {
                at: place(Point { x, y })
            }),
            "{x}, {y}"
        );
    }
}

/// An elevation at the limit, above or below, is held; one step past it is refused.
#[test]
fn an_elevation_past_the_limit_is_refused() {
    let limit = ELEVATION_LIMIT.steps();
    assert_eq!(limit, 20_000_000 * 6_400);
    assert!(Points::new(vec![steps(0, 0, limit), steps(1, 0, -limit)]).is_ok());
    for z in [limit + 1, -limit - 1] {
        assert_eq!(
            Points::new(vec![steps(0, 0, z)]),
            Err(SiteError::ElevationFar {
                at: place(Point { x: 0, y: 0 })
            }),
            "{z}"
        );
    }
}

/// The refusal is the first met in the points' order as they came; two at one place only after
/// every point passes alone.
#[test]
fn the_first_fault_in_order_is_the_one_given() {
    let refused = Points::new(vec![
        pt(0, 0, 0),
        steps(COORD_LIMIT + 1, 0, 0),
        steps(0, 0, ELEVATION_LIMIT.steps() + 1),
    ]);
    assert_eq!(
        refused,
        Err(SiteError::PointFar {
            at: place(Point {
                x: COORD_LIMIT + 1,
                y: 0
            })
        })
    );
    let refused = Points::new(vec![
        pt(0, 0, 0),
        pt(0, 0, 5),
        steps(1, 0, ELEVATION_LIMIT.steps() + 1),
    ]);
    assert_eq!(
        refused,
        Err(SiteError::ElevationFar {
            at: place(Point { x: 1, y: 0 })
        })
    );
    // Of two pairs at one place, the lesser place is named.
    let refused = Points::new(vec![pt(9, 9, 0), pt(9, 9, 1), pt(1, 1, 0), pt(1, 1, 1)]);
    assert_eq!(
        refused,
        Err(SiteError::PointsMeet {
            at: "x 1 mm, y 1 mm".to_owned()
        })
    );
}

/// The stored form: each point `[x, y, z]` in grid steps, by place; read back to the same points.
#[test]
fn points_store_in_one_spelling_and_read_back() {
    let points = Points::new(vec![pt(1, -2, 1500), pt(0, 3, -7)]).unwrap();
    let value = points.to_value();
    assert_eq!(
        value,
        json!([[0, 19_200, -7 * MM], [6_400, -12_800, 1500 * MM]])
    );
    assert_eq!(Points::from_value(&value), Ok(points));
    assert_eq!(
        Points::from_value(&json!([])),
        Ok(Points::new(Vec::new()).unwrap())
    );
}

/// Anything not in the one spelling is refused, never repaired: each fault below alone.
#[test]
fn other_spellings_are_refused() {
    let words = "a site's points are a list of each point's place and elevation, [x, y, z] in grid \
                 steps";
    let malformed = |why: &str| Err(SiteError::Malformed(why.to_owned()));
    assert!(Points::from_value(&json!([[0, 0, 0]])).is_ok());
    for bad in [
        json!({"points": []}),
        json!("a"),
        json!([1]),
        json!([[0, 0]]),
        json!([[0, 0, 0, 0]]),
        json!([[0.5, 0, 0]]),
        json!([[0, "0", 0]]),
        json!([[0, 0, 1.5]]),
        json!([{"at": [0, 0], "elevation": 0}]),
    ] {
        assert_eq!(Points::from_value(&bad), malformed(words), "{bad}");
    }
    // Out of order: refused, not sorted.
    assert_eq!(
        Points::from_value(&json!([[MM, 0, 0], [0, 0, 0]])),
        malformed("the site's points are not in their one spelling")
    );
    // A value that reads but breaks a rule is refused by the rule.
    assert_eq!(
        Points::from_value(&json!([[0, 0, 0], [0, 0, 1]])),
        Err(SiteError::PointsMeet {
            at: "x 0 mm, y 0 mm".to_owned()
        })
    );
}

/// An elevation is stored to the grid step: a part of a millimetre is kept exactly.
#[test]
fn an_elevation_is_kept_to_the_step() {
    let points = Points::new(vec![steps(0, 0, 1)]).unwrap();
    let back = Points::from_value(&points.to_value()).unwrap();
    assert_eq!(back.points()[0].elevation, Length::from_steps(1));
    assert_eq!(back.points()[0].corner(), [0, 0, 1]);
}

/// Grid steps in one millimetre, as the points are written.
#[test]
fn a_millimetre_is_the_crates() {
    assert_eq!(mm(1).steps(), MM);
}
