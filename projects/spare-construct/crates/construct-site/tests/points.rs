//! A site's points: each checked on its own and against the others, and stored in one spelling.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{id, mm, pt, steps, stored};
use construct_params::Length;
use construct_site::{ELEVATION_LIMIT, MOST, Points, SiteError, SitePoint};
use construct_solver::COORD_LIMIT;
use serde_json::{Value, json};

/// Points that pass every check are held in the order they came, and found by ID.
#[test]
fn points_are_held_in_order_and_found_by_id() {
    let points = Points::new(vec![
        pt("b", 0, 0, 10),
        pt("a", 1000, 0, -20),
        pt("c", 0, 1000, 30),
    ])
    .unwrap();
    let ids: Vec<&str> = points.points().iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["b", "a", "c"]);
    assert_eq!(points.point(&id("a")), Some(&pt("a", 1000, 0, -20)));
    assert_eq!(points.point(&id("z")), None);
    assert_eq!(points.range(), Some((mm(-20), mm(30))));
    assert_eq!(Points::new(Vec::new()).unwrap().range(), None);
}

/// Two points of one ID are refused, naming the ID.
#[test]
fn an_id_twice_is_refused() {
    let refused = Points::new(vec![pt("a", 0, 0, 0), pt("a", 1000, 0, 0)]);
    assert_eq!(refused, Err(SiteError::IdTwice { id: id("a") }));
}

/// Two points at one place in plan are refused, naming both, even at different elevations.
#[test]
fn two_points_at_one_place_are_refused() {
    let refused = Points::new(vec![
        pt("a", 0, 0, 0),
        pt("b", 500, 500, 0),
        pt("c", 500, 500, 900),
    ]);
    assert_eq!(
        refused,
        Err(SiteError::PointsMeet {
            first: id("b"),
            second: id("c"),
        })
    );
}

/// A point just within the grid's reach is held; one step past it, either way, on either axis,
/// is refused.
#[test]
fn a_point_past_the_grids_reach_is_refused() {
    let edge = steps("e", COORD_LIMIT, -COORD_LIMIT, 0);
    assert!(Points::new(vec![edge]).is_ok());
    for (x, y) in [
        (COORD_LIMIT + 1, 0),
        (-COORD_LIMIT - 1, 0),
        (0, COORD_LIMIT + 1),
        (0, -COORD_LIMIT - 1),
    ] {
        assert_eq!(
            Points::new(vec![steps("far", x, y, 0)]),
            Err(SiteError::PointFar { point: id("far") }),
            "{x}, {y}"
        );
    }
}

/// An elevation at the limit, above or below, is held; one step past it is refused.
#[test]
fn an_elevation_past_the_limit_is_refused() {
    let limit = ELEVATION_LIMIT.steps();
    assert_eq!(limit, 20_000_000 * 6_400);
    assert!(Points::new(vec![steps("hi", 0, 0, limit), steps("lo", 1, 0, -limit)]).is_ok());
    for z in [limit + 1, -limit - 1] {
        assert_eq!(
            Points::new(vec![steps("deep", 0, 0, z)]),
            Err(SiteError::ElevationFar { point: id("deep") }),
            "{z}"
        );
    }
}

/// At most [`MOST`] points: that many are held, one more is refused with the count.
#[test]
fn too_many_points_are_refused() {
    let many = |n: usize| -> Vec<SitePoint> {
        (0..n)
            .map(|k| {
                let k = i64::try_from(k).unwrap();
                pt(&format!("p{k}"), k % 100 * 1000, k / 100 * 1000, k)
            })
            .collect()
    };
    assert_eq!(MOST, 2_000);
    assert!(Points::new(many(MOST)).is_ok());
    assert_eq!(
        Points::new(many(MOST + 1)),
        Err(SiteError::TooMany { count: MOST + 1 })
    );
}

/// The refusal is the first met in the points' order.
#[test]
fn the_first_fault_in_order_is_the_one_given() {
    let refused = Points::new(vec![
        pt("a", 0, 0, 0),
        steps("far", COORD_LIMIT + 1, 0, 0),
        pt("a", 1000, 0, 0),
    ]);
    assert_eq!(refused, Err(SiteError::PointFar { point: id("far") }));
    let refused = Points::new(vec![
        pt("a", 0, 0, 0),
        pt("b", 0, 0, 0),
        steps("deep", 1, 0, ELEVATION_LIMIT.steps() + 1),
    ]);
    assert_eq!(
        refused,
        Err(SiteError::PointsMeet {
            first: id("a"),
            second: id("b"),
        })
    );
}

/// The stored form: each point's place in grid steps, its elevation in construct-params'
/// spelling and its ID, in the points' order; read back to the same points.
#[test]
fn points_store_in_one_spelling_and_read_back() {
    let points = Points::new(vec![pt("b", 1, -2, 1500), pt("a", 0, 3, -7)]).unwrap();
    let value = points.to_value();
    assert_eq!(
        value,
        json!([
            {"at": [6_400, -12_800], "elevation": stored(mm(1500)), "id": "b"},
            {"at": [0, 19_200], "elevation": stored(mm(-7)), "id": "a"},
        ])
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
    let good = json!({"at": [0, 0], "elevation": stored(mm(1)), "id": "a"});
    let words = "a site's points are a list of each point's place, elevation and ID";
    let malformed = |why: &str| Err(SiteError::Malformed(why.to_owned()));
    let with = |key: &str, value: Value| {
        let mut entry = good.clone();
        entry[key] = value;
        json!([entry])
    };
    let without = |key: &str| {
        let mut entry = good.clone();
        entry.as_object_mut().unwrap().remove(key);
        json!([entry])
    };
    assert!(Points::from_value(&json!([good.clone()])).is_ok());
    for bad in [
        json!({"points": []}),
        json!("a"),
        json!([1]),
        without("at"),
        without("elevation"),
        without("id"),
        with("at", json!([0])),
        with("at", json!([0, 0, 0])),
        with("at", json!([0.5, 0])),
        with("at", json!([0, "0"])),
        with("at", json!({"x": 0, "y": 0})),
        with("elevation", json!(6_400)),
        with("elevation", json!("1 mm")),
        with("elevation", json!(stored(mm(1)).replace("6400", "x"))),
        with("id", json!("")),
        with("id", json!("-a")),
        with("id", json!(1)),
    ] {
        assert_eq!(Points::from_value(&bad), malformed(words), "{bad}");
    }
    let extra = with("note", json!("x"));
    assert_eq!(
        Points::from_value(&extra),
        malformed("the site's points are not in their one spelling")
    );
    // A value that reads but breaks a rule is refused by the rule.
    let twice = json!([good.clone(), good]);
    assert_eq!(
        Points::from_value(&twice),
        Err(SiteError::IdTwice { id: id("a") })
    );
}

/// An elevation is stored to the grid step: a part of a millimetre is kept exactly.
#[test]
fn an_elevation_is_kept_to_the_step() {
    let points = Points::new(vec![steps("a", 0, 0, 1)]).unwrap();
    let back = Points::from_value(&points.to_value()).unwrap();
    assert_eq!(back.points()[0].elevation, Length::from_steps(1));
}
