//! A site as a record and a recipe: its one stored spelling, every refusal in words, its bottom,
//! and the filled recipe the builder takes.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{id, material, mm, points_mm, pt, s2, site, stored};
use construct_categories::TOPOGRAPHY;
use construct_model::element::{Element, Placement};
use construct_model::geometry::Recipe;
use construct_params::Length;
use construct_site::{
    ContourRule, DEFAULT_MATERIAL, DEFAULT_THICKNESS, ELEVATION_LIMIT, MOST, MOST_THICKNESS,
    Points, Site, SiteError, Surface, contours, filled, is_site, is_site_recipe, site_of,
    site_of_record, site_recipe, site_record, with_site,
};
use construct_types::CATEGORY_KEY;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// A 6 m square at 0 with a 3 m hill at its middle.
fn hill() -> Points {
    points_mm(&[
        [0, 0, 0],
        [6000, 0, 0],
        [6000, 6000, 0],
        [0, 6000, 0],
        [3000, 3000, 3000],
    ])
}

/// A record of another kind.
fn wall() -> Element {
    Element {
        id: id("w1"),
        document: id("doc"),
        kind: "wall".to_owned(),
        name: "Wall 1".to_owned(),
        level: 0,
        placement: Placement { x: 0, y: 0, z: 0 },
        recipe: Recipe::construct("wall.straight", BTreeMap::new()),
        props: BTreeMap::new(),
        references: Vec::new(),
    }
}

/// A site's recipe: op `site` version 1, its points, thickness, material and contour rule, each
/// in its one spelling.
#[test]
fn a_sites_recipe_is_in_one_spelling() {
    let points = Points::new(vec![pt("a", 0, 0, 0), pt("b", 1, 0, 2), pt("c", 0, 1, 3)]).unwrap();
    let recipe = site_recipe(&site(points.clone()));
    assert_eq!(recipe.owner, "construct");
    assert_eq!(recipe.schema, 1);
    assert_eq!(recipe.op, "site");
    assert_eq!(recipe.op_version, 1);
    let args: BTreeMap<String, Value> = [
        (
            "contours",
            json!({"interval": stored(mm(1000)), "major": 5}),
        ),
        ("material", json!("earth-average")),
        ("points", points.to_value()),
        ("thickness", json!(stored(mm(1000)))),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    assert_eq!(recipe.args, args);
    assert!(is_site_recipe(&recipe));
    assert_eq!(site_of(&recipe), Ok(site(points)));
}

/// A site's parts and its defaults.
#[test]
fn a_site_holds_its_parts() {
    let rule = ContourRule::new(mm(500), 2).unwrap();
    let one = Site::new(hill(), mm(2500), material("soil-clay"), rule).unwrap();
    assert_eq!(one.points(), &hill());
    assert_eq!(one.thickness(), mm(2500));
    assert_eq!(one.material(), &material("soil-clay"));
    assert_eq!(one.contour_rule(), &rule);
    assert_eq!(site_of(&site_recipe(&one)), Ok(one.clone()));
    let moved = one.with_points(points_mm(&[[0, 0, 0], [5, 0, 0], [0, 5, 0]]));
    assert_eq!(
        moved.points(),
        &points_mm(&[[0, 0, 0], [5, 0, 0], [0, 5, 0]])
    );
    assert_eq!(moved.thickness(), mm(2500));
    assert_eq!(moved.material(), &material("soil-clay"));
    assert_eq!(moved.contour_rule(), &rule);
    assert_eq!(DEFAULT_THICKNESS, mm(1000));
    assert_eq!(DEFAULT_MATERIAL, "earth-average");
    assert_eq!(MOST_THICKNESS, mm(1_000_000));
}

/// A thickness is above zero and at most 1 km.
#[test]
fn a_thickness_is_held_to_its_range() {
    let make = |t: Length| {
        Site::new(hill(), t, material(DEFAULT_MATERIAL), ContourRule::DEFAULT).map(|_| ())
    };
    let step = Length::from_steps(1);
    assert_eq!(make(step), Ok(()));
    assert_eq!(make(MOST_THICKNESS), Ok(()));
    for bad in [
        Length::from_steps(0),
        Length::from_steps(-1),
        MOST_THICKNESS.checked_add(step).unwrap(),
    ] {
        assert_eq!(make(bad), Err(SiteError::Thickness), "{bad}");
    }
    assert_eq!(
        SiteError::Thickness.to_string(),
        format!(
            "a site's thickness is above zero and at most {}",
            mm(1_000_000)
        )
    );
}

/// The bottom is the lowest point's elevation less the thickness; past the elevation limit it is
/// refused.
#[test]
fn the_bottom_is_under_the_lowest_point() {
    let at = points_mm(&[[0, 0, -250], [1000, 0, 400], [0, 1000, 90]]);
    assert_eq!(site(at).bottom(), Ok(mm(-1250)));
    let limit = ELEVATION_LIMIT.steps();
    let deep = |z: i64| {
        let points = common::points_steps(&[[0, 0, z], [1, 0, 0], [0, 1, 0]]);
        Site::new(
            points,
            Length::from_steps(1),
            material(DEFAULT_MATERIAL),
            ContourRule::DEFAULT,
        )
        .unwrap()
        .bottom()
    };
    assert_eq!(deep(-limit + 1), Ok(Length::from_steps(-limit)));
    assert_eq!(deep(-limit), Err(SiteError::TooDeep));
    assert_eq!(
        site(Points::new(Vec::new()).unwrap()).bottom(),
        Err(SiteError::TooFew { count: 0 })
    );
    assert_eq!(
        SiteError::TooDeep.to_string(),
        format!(
            "the site's bottom, its thickness under its lowest point, is more than \
             {ELEVATION_LIMIT} below the project's zero"
        )
    );
}

/// Anything but a site's recipe of this version in its one spelling is refused, never
/// repaired: each fault below alone, with its words.
#[test]
fn other_recipes_are_refused_in_words() {
    let good = site_recipe(&site(hill()));
    let malformed = |why: &str| Err(SiteError::Malformed(why.to_owned()));
    let without = |key: &str| {
        let mut recipe = good.clone();
        recipe.args.remove(key);
        recipe
    };
    let mut other_op = good.clone();
    other_op.op = "wall.straight".to_owned();
    assert_eq!(
        site_of(&other_op),
        malformed("a wall.straight recipe of version 1 is not a site's of version 1")
    );
    let mut other_owner = good.clone();
    other_owner.owner = "kit.geom".to_owned();
    assert!(!is_site_recipe(&other_owner));
    assert_eq!(
        site_of(&other_owner),
        malformed("a site recipe of version 1 is not a site's of version 1")
    );
    let mut later = good.clone();
    later.op_version = 2;
    assert!(is_site_recipe(&later));
    assert_eq!(
        site_of(&later),
        malformed("a site recipe of version 2 is not a site's of version 1")
    );
    for key in ["points", "thickness", "material", "contours"] {
        assert_eq!(
            site_of(&without(key)),
            malformed(&format!("the recipe has no {key}"))
        );
    }
}

/// Each argument not in its one spelling is refused alone, with its words; a value that reads
/// but breaks a rule is refused by the rule.
#[test]
fn argument_spellings_are_refused_in_words() {
    let good = site_recipe(&site(hill()));
    let malformed = |why: &str| Err(SiteError::Malformed(why.to_owned()));
    let with = |key: &str, value: Value| {
        let mut recipe = good.clone();
        recipe.args.insert(key.to_owned(), value);
        recipe
    };
    for (recipe, why) in [
        (
            with("thickness", json!(6_400_000)),
            "its thickness is not a stored length",
        ),
        (
            with("thickness", json!("1 m")),
            "its thickness is not a stored length",
        ),
        (
            with("material", json!(5)),
            "its material is not a material's ID",
        ),
        (
            with("material", json!("")),
            "its material is not a material's ID",
        ),
        (
            with("contours", json!({"major": 5})),
            "its contour interval is not a stored length",
        ),
        (
            with("contours", json!([stored(mm(1000)), 5])),
            "its contour interval is not a stored length",
        ),
        (
            with("contours", json!({"interval": stored(mm(1000))})),
            "its major contour count is not a count",
        ),
        (
            with(
                "contours",
                json!({"interval": stored(mm(1000)), "major": "5"}),
            ),
            "its major contour count is not a count",
        ),
        (
            with(
                "contours",
                json!({"interval": stored(mm(1000)), "major": -1}),
            ),
            "its major contour count is not a count",
        ),
        (
            with(
                "contours",
                json!({"interval": stored(mm(1000)), "major": 4_294_967_296_u64}),
            ),
            "its major contour count is not a count",
        ),
        (
            with("note", json!("x")),
            "the site's recipe is not in its one spelling",
        ),
        (
            with(
                "contours",
                json!({"interval": stored(mm(1000)), "major": 5, "minor": 1}),
            ),
            "the site's recipe is not in its one spelling",
        ),
    ] {
        assert_eq!(site_of(&recipe), malformed(why), "{:?}", recipe.args);
    }
    let mut schema = good.clone();
    schema.schema = 2;
    assert_eq!(
        site_of(&schema),
        malformed("the site's recipe is not in its one spelling")
    );
}

/// Values that read but break a rule are refused by the rule; points that do not read are
/// refused by the points' reader.
#[test]
fn values_that_break_a_rule_are_refused_by_it() {
    let good = site_recipe(&site(hill()));
    let with = |key: &str, value: Value| {
        let mut recipe = good.clone();
        recipe.args.insert(key.to_owned(), value);
        recipe
    };
    assert_eq!(
        site_of(&with("thickness", json!(stored(mm(0))))),
        Err(SiteError::Thickness)
    );
    assert_eq!(
        site_of(&with(
            "contours",
            json!({"interval": stored(mm(0)), "major": 5})
        )),
        Err(SiteError::Interval)
    );
    assert_eq!(
        site_of(&with(
            "contours",
            json!({"interval": stored(mm(1000)), "major": 0})
        )),
        Err(SiteError::MajorEvery)
    );
    assert_eq!(
        site_of(&with("points", json!({}))),
        Err(SiteError::Malformed(
            "a site's points are a list of each point's place, elevation and ID".to_owned()
        ))
    );
    assert_eq!(
        SiteError::Malformed("why".to_owned()).to_string(),
        "the site's stored form does not read: why"
    );
}

/// The filled recipe: the ground's faces and outline, the bottom, the material and the contour
/// lines, and nothing else; the op and version stay.
#[test]
fn the_filled_recipe_holds_what_the_builder_takes() {
    let one = site(hill());
    let recipe = site_recipe(&one);
    let full = filled(&recipe).unwrap();
    assert_eq!(
        (&full.owner, full.schema, &full.op, full.op_version),
        (&recipe.owner, recipe.schema, &recipe.op, recipe.op_version)
    );
    let keys: Vec<&str> = full.args.keys().map(String::as_str).collect();
    assert_eq!(keys, ["bottom", "contours", "faces", "material", "outline"]);
    assert_eq!(full.args["bottom"], json!(-1000 * 6400));
    assert_eq!(full.args["material"], json!("earth-average"));
    let surface = Surface::of(&hill()).unwrap();
    let faces: Vec<Value> = surface.faces().iter().map(|f| json!(f.corners)).collect();
    assert_eq!(full.args["faces"], Value::Array(faces));
    assert_eq!(full.args["outline"], json!(surface.outline()));
    let inner = [[1000, 1000], [5000, 1000], [5000, 5000], [1000, 5000]].map(s2);
    let outer = [[2000, 2000], [4000, 2000], [4000, 4000], [2000, 4000]].map(s2);
    assert_eq!(
        full.args["contours"],
        json!([
            {
                "closed": true,
                "elevation": 1000 * 6400,
                "major": false,
                "points": inner,
            },
            {
                "closed": true,
                "elevation": 2000 * 6400,
                "major": false,
                "points": outer,
            },
        ])
    );
    assert_eq!(one.contours(), contours(&surface, &ContourRule::DEFAULT));
    assert_eq!(one.surface(), Ok(surface));
    assert_eq!(one.buildable(), Ok(()));
}

/// A site the builder would refuse is refused by `buildable` with the same words: points on one
/// line, too many contours, a malformed recipe.
#[test]
fn what_the_builder_refuses_is_not_buildable() {
    let line = site(points_mm(&[[0, 0, 0], [1000, 0, 0], [2000, 0, 0]]));
    assert_eq!(line.buildable(), Err(SiteError::OnOneLine));
    assert_eq!(filled(&site_recipe(&line)), Err(SiteError::OnOneLine));
    let steep = Site::new(
        points_mm(&[[0, 0, 0], [1000, 0, 0], [0, 1000, 2000]]),
        DEFAULT_THICKNESS,
        material(DEFAULT_MATERIAL),
        ContourRule::new(mm(1), 5).unwrap(),
    )
    .unwrap();
    assert_eq!(
        steep.buildable(),
        Err(SiteError::TooManyContours { count: 2001 })
    );
    let two = site(points_mm(&[[0, 0, 0], [1000, 0, 0]]));
    assert_eq!(two.buildable(), Err(SiteError::TooFew { count: 2 }));
    let mut bad = site_recipe(&site(hill()));
    bad.op_version = 7;
    assert_eq!(
        filled(&bad),
        Err(SiteError::Malformed(
            "a site recipe of version 7 is not a site's of version 1".to_owned()
        ))
    );
}

/// A site's record: kind `site`, at the origin on level 0, its category Topography, its recipe;
/// read back, and changed by its recipe only.
#[test]
fn a_sites_record_holds_its_recipe() {
    let one = site(hill());
    let record = site_record(&id("s1"), &id("doc"), "Site 1", &one);
    assert_eq!(record.id, id("s1"));
    assert_eq!(record.document, id("doc"));
    assert_eq!(record.kind, "site");
    assert_eq!(record.name, "Site 1");
    assert_eq!(record.level, 0);
    assert_eq!(record.placement, Placement { x: 0, y: 0, z: 0 });
    assert_eq!(record.recipe, site_recipe(&one));
    assert_eq!(record.references, Vec::new());
    let props: Vec<(&str, &str)> = record
        .props
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    assert_eq!(props, [(CATEGORY_KEY, "3000")]);
    assert_eq!(TOPOGRAPHY.0, 3000);
    assert!(is_site(&record));
    assert_eq!(site_of_record(&record), Ok(one.clone()));

    let other = one.with_points(points_mm(&[[0, 0, 0], [9000, 0, 0], [0, 9000, 500]]));
    let changed = with_site(record.clone(), &other).unwrap();
    assert_eq!(changed.recipe, site_recipe(&other));
    let mut unchanged = changed.clone();
    unchanged.recipe = record.recipe.clone();
    assert_eq!(unchanged, record);

    assert!(!is_site(&wall()));
    assert_eq!(
        site_of_record(&wall()),
        Err(SiteError::NotASite("Wall 1 is a wall".to_owned()))
    );
    assert_eq!(
        with_site(wall(), &one),
        Err(SiteError::NotASite("Wall 1 is a wall".to_owned()))
    );
    assert_eq!(
        SiteError::NotASite("Wall 1 is a wall".to_owned()).to_string(),
        "Wall 1 is a wall, not a site"
    );
}

/// The words of the refusals about points.
#[test]
fn point_refusals_are_in_words() {
    assert_eq!(
        SiteError::IdTwice { id: id("a") }.to_string(),
        "two points share the ID a"
    );
    assert_eq!(
        SiteError::PointsMeet {
            first: id("a"),
            second: id("b"),
        }
        .to_string(),
        "points a and b stand at one place"
    );
    assert_eq!(
        SiteError::PointFar { point: id("a") }.to_string(),
        "point a is too far from the origin"
    );
    assert_eq!(
        SiteError::ElevationFar { point: id("a") }.to_string(),
        format!("point a is more than {ELEVATION_LIMIT} above or below the project's zero")
    );
    assert_eq!(
        SiteError::TooMany { count: MOST + 1 }.to_string(),
        "a site holds at most 2000 points, and this one has 2001"
    );
    assert_eq!(
        SiteError::Triangulation("why".to_owned()).to_string(),
        "the points could not be joined up: why"
    );
}

/// The example in FORMAT.md is exactly what a site of its points writes, and reads back.
#[test]
fn the_format_example_is_what_is_written() {
    let format = include_str!("../FORMAT.md");
    let example = format
        .split("```json\n")
        .nth(1)
        .and_then(|rest| rest.split("\n```").next())
        .unwrap();
    let points = Points::new(vec![
        pt("p1", 0, 0, 0),
        pt("p2", 10_000, 0, 500),
        pt("p3", 0, 10_000, 1000),
    ])
    .unwrap();
    let recipe = site_recipe(&site(points));
    assert_eq!(serde_json::to_string(&recipe).unwrap(), example);
    let read: Recipe = serde_json::from_str(example).unwrap();
    assert_eq!(site_of(&read).map(|s| site_recipe(&s)), Ok(recipe));
}
