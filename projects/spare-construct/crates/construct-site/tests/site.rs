//! A site's records: the site, a cell's points and a tile, each in its one stored spelling, every
//! refusal in words, the outline kept in step as points come and go, and the recipe the builder
//! takes for a tile.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, defaults, id, mm, points_mm, s3, site, stored};
use construct_categories::TOPOGRAPHY;
use construct_model::element::Placement;
use construct_params::Length;
use construct_site::{
    Cell, ContourRule, DEFAULT_CELL, ELEVATION_LIMIT, Fill, LEAST_CELL, MOST_CELL, MOST_IN_CELL,
    MOST_SITE_ID, MOST_THICKNESS, MOST_TILES, Point, Points, Site, SiteError, SitePoint,
    cells_of_triangle, fill, filled_reads, hull, is_site, is_site_part, is_tile_recipe,
    outline_hole, outline_with, outline_without, points_of, points_record, site_of, site_of_record,
    site_recipe, site_record, tile_of, tile_reads, tile_recipe, tile_record, with_site,
};
use construct_types::CATEGORY_KEY;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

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

/// A site's recipe: op `site` version 1, its settings, outline, elevations and the cells holding
/// points, each in its one spelling.
#[test]
fn a_sites_recipe_is_in_one_spelling() {
    let recipe = site_recipe(&site(&hill()));
    assert_eq!(recipe.owner, "construct");
    assert_eq!(recipe.op, "site");
    assert_eq!(recipe.op_version, 1);
    let expected: BTreeMap<String, Value> = [
        ("cell", json!(stored(mm(50_000)))),
        (
            "contours",
            json!({"interval": stored(mm(1000)), "major": 5}),
        ),
        ("held", json!([[0, 0]])),
        ("high", json!(stored(mm(3000)))),
        ("low", json!(stored(mm(0)))),
        ("material", json!("earth-average")),
        (
            "outline",
            json!([
                s3([0, 0, 0]),
                s3([6000, 0, 0]),
                s3([6000, 6000, 0]),
                s3([0, 6000, 0])
            ]),
        ),
        ("thickness", json!(stored(mm(1000)))),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    assert_eq!(recipe.args, expected);
    assert_eq!(site_of(&recipe), Ok(site(&hill())));
}

/// A site holds its settings, its points' outline (every point on its edges) and their lowest
/// and highest elevations, and its bottom under the lowest.
#[test]
fn a_site_holds_its_parts() {
    let one = site(&hill());
    assert_eq!(one.cell(), DEFAULT_CELL);
    assert_eq!(one.thickness(), mm(1000));
    assert_eq!(one.material().as_str(), "earth-average");
    assert_eq!(*one.contour_rule(), ContourRule::DEFAULT);
    assert_eq!(one.range(), (mm(0), mm(3000)));
    assert_eq!(one.bottom(), Ok(mm(-1000)));
    assert_eq!(one.settings(), defaults());
    assert_eq!(one.held(), &BTreeSet::from([Cell { i: 0, j: 0 }]));
    let spread = points_mm(&[[-1, 0, 0], [60_000, 0, 0], [0, 120_000, 0], [1, 1, 0]]);
    assert_eq!(
        site(&spread).held(),
        &BTreeSet::from([
            Cell { i: -1, j: 0 },
            Cell { i: 0, j: 0 },
            Cell { i: 0, j: 2 },
            Cell { i: 1, j: 0 }
        ])
    );
    let edge = points_mm(&[[0, 0, 0], [3000, 0, 7], [6000, 0, 0], [0, 6000, 0]]);
    assert_eq!(
        site(&edge).outline(),
        [[0, 0, 0], [3000, 0, 7], [6000, 0, 0], [0, 6000, 0]].map(s3)
    );
    assert_eq!(one.cell_of(Point { x: -1, y: 0 }), Cell { i: -1, j: 0 });
}

/// Fewer than three points, or all on one line, are refused in words.
#[test]
fn too_few_points_or_one_line_are_refused() {
    let two = points_mm(&[[0, 0, 0], [1000, 0, 0]]);
    assert_eq!(
        Site::of_points(defaults(), &two),
        Err(SiteError::TooFew { count: 2 })
    );
    assert_eq!(
        Site::of_points(defaults(), &Points::default()),
        Err(SiteError::TooFew { count: 0 })
    );
    let line = points_mm(&[[0, 0, 0], [1000, 0, 0], [2000, 0, 0]]);
    assert_eq!(
        Site::of_points(defaults(), &line),
        Err(SiteError::OnOneLine)
    );
    assert_eq!(
        SiteError::TooFew { count: 2 }.to_string(),
        "a site needs at least three points, and this one has 2"
    );
}

/// Each setting is held to its range, at both ends, in words.
#[test]
fn settings_are_held_to_their_ranges() {
    let points = hill();
    let with = |change: &dyn Fn(&mut construct_site::Settings)| {
        let mut settings = defaults();
        change(&mut settings);
        Site::of_points(settings, &points)
    };
    assert!(with(&|s| s.cell = LEAST_CELL).is_ok());
    assert!(with(&|s| s.cell = MOST_CELL).is_ok());
    assert_eq!(
        with(&|s| s.cell = Length::from_steps(LEAST_CELL.steps() - 1)),
        Err(SiteError::CellSize)
    );
    assert_eq!(
        with(&|s| s.cell = Length::from_steps(MOST_CELL.steps() + 1)),
        Err(SiteError::CellSize)
    );
    assert!(with(&|s| s.thickness = MOST_THICKNESS).is_ok());
    assert!(with(&|s| s.thickness = Length::from_steps(1)).is_ok());
    assert_eq!(with(&|s| s.thickness = mm(0)), Err(SiteError::Thickness));
    assert_eq!(
        with(&|s| s.thickness = Length::from_steps(MOST_THICKNESS.steps() + 1)),
        Err(SiteError::Thickness)
    );
    assert_eq!(
        SiteError::CellSize.to_string(),
        "a site's cells are from 10000 mm to 300000 mm across"
    );
}

/// The bottom may reach the elevation limit and no further; the contours at most a thousand;
/// the tiles at most [`MOST_TILES`].
#[test]
fn the_bottom_contours_and_tiles_are_limited() {
    let limit = ELEVATION_LIMIT.steps();
    let at = |z: i64| {
        Points::new(vec![
            SitePoint {
                at: Point { x: 0, y: 0 },
                elevation: Length::from_steps(z),
            },
            SitePoint {
                at: Point { x: MM, y: 0 },
                elevation: Length::from_steps(z),
            },
            SitePoint {
                at: Point { x: 0, y: MM },
                elevation: Length::from_steps(z),
            },
        ])
        .unwrap()
    };
    let deepest = -limit + mm(1000).steps();
    let mut settings = defaults();
    settings.contours = ContourRule::new(mm(1_000_000), 5).unwrap();
    assert!(Site::of_points(settings.clone(), &at(deepest)).is_ok());
    assert_eq!(
        Site::of_points(settings, &at(deepest - 1)),
        Err(SiteError::TooDeep)
    );
    let tall = points_mm(&[[0, 0, 0], [1000, 0, 0], [0, 1000, 999_000]]);
    let mut fine = defaults();
    fine.contours = ContourRule::new(mm(1000), 5).unwrap();
    assert!(Site::of_points(fine.clone(), &tall).is_ok());
    fine.contours = ContourRule::new(mm(999), 5).unwrap();
    assert_eq!(
        Site::of_points(fine, &tall),
        Err(SiteError::TooManyContours { count: 1001 })
    );
    // A strip 10 m deep along the x axis, a cell to every 10 m of length.
    let long = |cells: i64| {
        points_mm(&[
            [0, 0, 0],
            [cells * 10_000, 0, 0],
            [cells * 10_000, 5_000, 0],
            [0, 5_000, 0],
        ])
    };
    let mut small = defaults();
    small.cell = LEAST_CELL;
    let most = i64::try_from(MOST_TILES).unwrap();
    let ok = Site::of_points(small.clone(), &long(most)).unwrap();
    assert_eq!(ok.tiles().unwrap().len(), 16_384);
    assert_eq!(
        Site::of_points(small, &long(most + 1)),
        Err(SiteError::TooManyTiles { count: 16_385 })
    );
}

/// A site's tiles are the cells its outline reaches into; its cells every one it touches.
#[test]
fn a_sites_tiles_and_cells() {
    let mut small = defaults();
    small.cell = LEAST_CELL;
    let points = points_mm(&[[0, 0, 0], [20_000, 0, 0], [0, 15_000, 0]]);
    let one = Site::of_points(small, &points).unwrap();
    let cell = |i, j| Cell { i, j };
    assert_eq!(one.tiles().unwrap(), [cell(0, 0), cell(1, 0), cell(0, 1)]);
    assert_eq!(
        one.cells(),
        [
            cell(-1, -1),
            cell(0, -1),
            cell(1, -1),
            cell(2, -1),
            cell(-1, 0),
            cell(0, 0),
            cell(1, 0),
            cell(2, 0),
            cell(-1, 1),
            cell(0, 1),
        ]
    );
}

/// Anything but a site's recipe of this version in its one spelling is refused, never
/// repaired, with its words.
#[test]
fn other_site_recipes_are_refused_in_words() {
    let good = site_recipe(&site(&hill()));
    let malformed = |why: &str| Err(SiteError::Malformed(why.to_owned()));
    let with = |key: &str, value: Value| {
        let mut recipe = good.clone();
        recipe.args.insert(key.to_owned(), value);
        recipe
    };
    let mut other_op = good.clone();
    other_op.op = "wall.straight".to_owned();
    assert_eq!(
        site_of(&other_op),
        malformed("a wall.straight recipe of version 1 is not a site recipe of version 1")
    );
    let mut later = good.clone();
    later.op_version = 2;
    assert_eq!(
        site_of(&later),
        malformed("a site recipe of version 2 is not a site recipe of version 1")
    );
    for key in [
        "cell",
        "contours",
        "held",
        "high",
        "low",
        "material",
        "outline",
        "thickness",
    ] {
        let mut without = good.clone();
        without.args.remove(key);
        assert_eq!(
            site_of(&without),
            malformed(&format!("the recipe has no {key}")),
            "{key}"
        );
    }
    for (recipe, why) in [
        (
            with("cell", json!(5)),
            "its cell size is not a stored length",
        ),
        (
            with("thickness", json!("1 m")),
            "its thickness is not a stored length",
        ),
        (
            with("low", json!(0)),
            "its lowest elevation is not a stored length",
        ),
        (
            with("high", json!(null)),
            "its highest elevation is not a stored length",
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
            with(
                "contours",
                json!({"interval": stored(mm(1000)), "major": "5"}),
            ),
            "its major contour count is not a count",
        ),
        (
            with("outline", json!([[0, 0]])),
            "its outline is not a list of [x, y, z]",
        ),
        (
            with("outline", json!({})),
            "its outline is not a list of [x, y, z]",
        ),
        (
            with(
                "outline",
                json!([
                    s3([6000, 0, 0]),
                    s3([6000, 6000, 0]),
                    s3([0, 6000, 0]),
                    s3([0, 0, 0])
                ]),
            ),
            "the outline is not the convex hull of its corners, from its least",
        ),
        (
            with(
                "outline",
                json!([
                    s3([0, 0, 0]),
                    s3([6000, 0, 0]),
                    s3([6000, 6000, 0]),
                    s3([0, 6000, 9000])
                ]),
            ),
            "the lowest and highest elevations are not within the limit, in order, round the \
             outline's",
        ),
        (
            with("low", json!(stored(mm(4000)))),
            "the lowest and highest elevations are not within the limit, in order, round the \
             outline's",
        ),
        (
            with("note", json!("x")),
            "the site's recipe is not in its one spelling",
        ),
        (
            with("held", json!({})),
            "its cells holding points are not a list",
        ),
        (with("held", json!([[0]])), "its cell is not [i, j]"),
        (
            with("held", json!([])),
            "the cells holding points leave out a corner of the outline's, or lie where the \
             outline does not reach",
        ),
        (
            with("held", json!([[0, 0], [1, 0]])),
            "the cells holding points leave out a corner of the outline's, or lie where the \
             outline does not reach",
        ),
        // Out of order, or twice: refused, not sorted.
        (
            with("held", json!([[0, 0], [-1, 0]])),
            "the site's recipe is not in its one spelling",
        ),
        (
            with("held", json!([[0, 0], [0, 0]])),
            "the site's recipe is not in its one spelling",
        ),
    ] {
        assert_eq!(site_of(&recipe), malformed(why), "{:?}", recipe.args);
    }
    assert_eq!(
        site_of(&with("outline", json!([s3([0, 0, 0]), s3([1000, 0, 0])]))),
        Err(SiteError::TooFew { count: 2 })
    );
    assert_eq!(
        site_of(&with("thickness", json!(stored(mm(0))))),
        Err(SiteError::Thickness)
    );
}

/// A site's record: kind `site`, on no level at the origin, its recipe; read back strictly, and
/// changed only in its recipe.
#[test]
fn a_sites_record_holds_its_recipe() {
    let one = site(&hill());
    let record = site_record(&id("s1"), &id("doc"), "Site 1", &one).unwrap();
    assert_eq!(record.kind, "site");
    assert_eq!(record.level, 0);
    assert_eq!(record.placement, Placement { x: 0, y: 0, z: 0 });
    assert!(record.props.is_empty());
    assert_eq!(record.references, []);
    assert!(is_site(&record));
    assert!(is_site_part(&record));
    assert_eq!(site_of_record(&record), Ok(one.clone()));
    let mut thicker = defaults();
    thicker.thickness = mm(2000);
    let two = one.with_settings(thicker).unwrap();
    let changed = with_site(record.clone(), &two).unwrap();
    // Cells of another size hold other points: such a site is made again from them.
    let mut wider = defaults();
    wider.cell = MOST_CELL;
    assert_eq!(
        one.with_settings(wider),
        Err(SiteError::Malformed(
            "a site's cells change size only when it is made again from all its points".to_owned()
        ))
    );
    assert_eq!(changed.recipe, site_recipe(&two));
    assert_eq!(changed.name, record.name);
    let mut wall = record.clone();
    wall.kind = "wall".to_owned();
    assert!(!is_site_part(&wall));
    assert_eq!(
        site_of_record(&wall),
        Err(SiteError::NotASite("Site 1 is a wall".to_owned()))
    );
    assert_eq!(
        with_site(wall, &one),
        Err(SiteError::NotASite("Site 1 is a wall".to_owned()))
    );
    assert_eq!(
        SiteError::NotASite("Site 1 is a wall".to_owned()).to_string(),
        "Site 1 is a wall, not a site"
    );
    let long = "s".repeat(MOST_SITE_ID + 1);
    assert_eq!(
        site_record(&id(&long), &id("doc"), "x", &one),
        Err(SiteError::IdLong)
    );
    assert!(site_record(&id(&"s".repeat(MOST_SITE_ID)), &id("doc"), "x", &one).is_ok());
}

/// A cell's points' record: kind `site.points`, named `<site>.p.<i>_<j>`, its points in their
/// spelling; read back strictly.
#[test]
fn a_cells_points_record() {
    let width = DEFAULT_CELL.steps();
    let cell = Cell { i: -1, j: 0 };
    let points = points_mm(&[[-1000, 0, 5], [-49_000, 49_999, 0]]);
    let record = points_record(&id("s1"), &id("doc"), "Site 1", width, cell, &points).unwrap();
    assert_eq!(record.id, id("s1.p.-1_0"));
    assert_eq!(record.kind, "site.points");
    assert!(is_site_part(&record));
    assert_eq!(record.recipe.op, "site.points");
    assert_eq!(
        record.recipe.args,
        [
            ("cell".to_owned(), json!([-1, 0])),
            ("points".to_owned(), points.to_value()),
            ("site".to_owned(), json!("s1")),
        ]
        .into_iter()
        .collect()
    );
    assert_eq!(
        points_of(&record, &id("s1"), width, cell),
        Ok(points.clone())
    );
    // Another site's or cell's, or not in its spelling: refused.
    let malformed = |why: &str| Err(SiteError::Malformed(why.to_owned()));
    assert_eq!(
        points_of(&record, &id("s2"), width, cell),
        malformed("s1.p.-1_0 holds another site's or cell's points")
    );
    assert_eq!(
        points_of(&record, &id("s1"), width, Cell { i: 0, j: 0 }),
        malformed("s1.p.-1_0 holds another site's or cell's points")
    );
    let mut renamed = record.clone();
    renamed.level = 3;
    assert_eq!(
        points_of(&renamed, &id("s1"), width, cell),
        malformed("s1.p.-1_0 is not in its one spelling")
    );
    // No point, too many, or one outside the cell: refused.
    assert_eq!(
        points_record(&id("s1"), &id("doc"), "S", width, cell, &Points::default()),
        Err(SiteError::TooFew { count: 0 })
    );
    let outside = points_mm(&[[1000, 0, 0]]);
    assert_eq!(
        points_record(&id("s1"), &id("doc"), "S", width, cell, &outside),
        Err(SiteError::Malformed(
            "a point of the cell from x -50000 mm, y 0 mm is outside it".to_owned()
        ))
    );
    let full = |n: usize| {
        Points::new(
            (0..n)
                .map(|k| {
                    let k = i64::try_from(k).unwrap();
                    SitePoint {
                        at: Point {
                            x: k % 1000 * MM,
                            y: k / 1000 * MM,
                        },
                        elevation: mm(0),
                    }
                })
                .collect(),
        )
        .unwrap()
    };
    let home = Cell { i: 0, j: 0 };
    assert!(points_record(&id("s1"), &id("doc"), "S", width, home, &full(MOST_IN_CELL)).is_ok());
    assert_eq!(
        points_record(
            &id("s1"),
            &id("doc"),
            "S",
            width,
            home,
            &full(MOST_IN_CELL + 1)
        ),
        Err(SiteError::CellFull {
            at: "x 0 mm, y 0 mm".to_owned()
        })
    );
    assert_eq!(
        SiteError::CellFull {
            at: "x 0 mm, y 0 mm".to_owned()
        }
        .to_string(),
        "the cell from x 0 mm, y 0 mm would hold more than 10000 points: make the site with \
         smaller cells"
    );
    let mut wall = record;
    wall.kind = "wall".to_owned();
    assert_eq!(
        points_of(&wall, &id("s1"), width, cell),
        Err(SiteError::NotASite("Site 1 is a wall".to_owned()))
    );
}

/// A tile's record: kind `site.tile`, named `<site>.t.<i>_<j>`, the site's name, the topography
/// category, a recipe of the site and the cell alone; read back strictly.
#[test]
fn a_tiles_record() {
    let record = tile_record(&id("s1"), &id("doc"), "Site 1", Cell { i: 2, j: -3 }).unwrap();
    assert_eq!(record.id, id("s1.t.2_-3"));
    assert_eq!(record.kind, "site.tile");
    assert_eq!(record.name, "Site 1");
    assert_eq!(record.level, 0);
    assert_eq!(record.placement, Placement { x: 0, y: 0, z: 0 });
    assert_eq!(
        record.props.get(CATEGORY_KEY),
        Some(&TOPOGRAPHY.0.to_string())
    );
    assert!(is_site_part(&record));
    assert!(is_tile_recipe(&record.recipe));
    assert_eq!(record.recipe, tile_recipe(&id("s1"), Cell { i: 2, j: -3 }));
    assert_eq!(
        record.recipe.args,
        [
            ("cell".to_owned(), json!([2, -3])),
            ("site".to_owned(), json!("s1")),
        ]
        .into_iter()
        .collect()
    );
    assert_eq!(
        tile_of(&record.recipe),
        Ok((id("s1"), Cell { i: 2, j: -3 }))
    );
    let malformed = |why: &str| Err(SiteError::Malformed(why.to_owned()));
    let with = |key: &str, value: Value| {
        let mut recipe = record.recipe.clone();
        recipe.args.insert(key.to_owned(), value);
        recipe
    };
    assert_eq!(
        tile_of(&with("cell", json!([2]))),
        malformed("its cell is not [i, j]")
    );
    assert_eq!(
        tile_of(&with("cell", json!([2, 0.5]))),
        malformed("its cell is not [i, j]")
    );
    assert_eq!(
        tile_of(&with("site", json!(""))),
        malformed("its site is not an ID")
    );
    assert_eq!(
        tile_of(&with("note", json!(1))),
        malformed("the tile's recipe is not in its one spelling")
    );
    let mut later = record.recipe.clone();
    later.op_version = 2;
    assert!(is_tile_recipe(&later));
    assert_eq!(
        tile_of(&later),
        malformed("a site.tile recipe of version 2 is not a site.tile recipe of version 1")
    );
    let long = "s".repeat(MOST_SITE_ID + 1);
    assert_eq!(
        tile_record(&id(&long), &id("doc"), "x", Cell { i: 0, j: 0 }),
        Err(SiteError::IdLong)
    );
    assert_eq!(
        points_record(
            &id(&long),
            &id("doc"),
            "x",
            DEFAULT_CELL.steps(),
            Cell { i: 0, j: 0 },
            &points_mm(&[[0, 0, 0]])
        ),
        Err(SiteError::IdLong)
    );
}

/// What a tile's fill reads before it reads anything: its site and the nine cells round it.
#[test]
fn a_tile_reads_its_site_and_the_cells_round_it() {
    let reads = tile_reads(&tile_recipe(&id("s1"), Cell { i: 0, j: 0 }));
    assert_eq!(
        reads,
        [
            "s1",
            "s1.p.-1_-1",
            "s1.p.-1_0",
            "s1.p.-1_1",
            "s1.p.0_-1",
            "s1.p.0_0",
            "s1.p.0_1",
            "s1.p.1_-1",
            "s1.p.1_0",
            "s1.p.1_1"
        ]
    );
    let mut broken = tile_recipe(&id("s1"), Cell { i: 0, j: 0 });
    broken.args.clear();
    assert_eq!(tile_reads(&broken), Vec::<String>::new());
}

/// Filling a tile: first the cells round it that hold points, then the recipe the builder takes,
/// listing what it read; a tile of another site, or of a cell with no ground, is refused.
#[test]
fn filling_a_tile() {
    let points = hill();
    let one = site(&points);
    let recipe = tile_recipe(&id("s1"), Cell { i: 0, j: 0 });
    let first = fill(&recipe, &id("s1"), &one, &BTreeMap::new()).unwrap();
    let Fill::Need(cells) = first else {
        panic!("a first fill reads nothing yet");
    };
    let names: Vec<&str> = cells.values().map(kit_core::Id::as_str).collect();
    assert_eq!(names, ["s1.p.0_0"]);
    let loaded = BTreeMap::from([(Cell { i: 0, j: 0 }, points.clone())]);
    let Fill::Built(full) = fill(&recipe, &id("s1"), &one, &loaded).unwrap() else {
        panic!("the cells round it are enough");
    };
    assert_eq!(full.op, "site.tile");
    assert_eq!(full.op_version, 1);
    let keys: Vec<&str> = full.args.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        [
            "bottom", "contours", "faces", "material", "outline", "reads"
        ]
    );
    assert_eq!(full.args["bottom"], json!(mm(-1000).steps()));
    assert_eq!(full.args["material"], json!("earth-average"));
    assert_eq!(full.args["outline"], json!(one.outline()));
    assert_eq!(full.args["faces"].as_array().unwrap().len(), 4);
    // At 1 m and 2 m: none at the peak's single point, nor along the outline at 0.
    assert_eq!(full.args["contours"].as_array().unwrap().len(), 2);
    assert_eq!(filled_reads(&full), ["s1", "s1.p.0_0"]);
    assert_eq!(filled_reads(&recipe), Vec::<String>::new());
    assert_eq!(
        fill(&recipe, &id("s2"), &one, &loaded),
        Err(SiteError::Malformed(
            "the tile is of s1, not of s2".to_owned()
        ))
    );
    let far = tile_recipe(&id("s1"), Cell { i: 5, j: 5 });
    assert_eq!(
        fill(&far, &id("s1"), &one, &loaded),
        Err(SiteError::NoGround)
    );
    // Before anything is read too: it never asks for no cell, so a read loop always ends.
    assert_eq!(
        fill(&far, &id("s1"), &one, &BTreeMap::new()),
        Err(SiteError::NoGround)
    );
}

/// A tile over wide empty ground asks straight away for the nearest cells holding points, ring by
/// ring round it, never for a cell that holds none: a triangle 1 km across in 50 m cells, its
/// middle tile ten rings from two corners and fifteen from the third.
#[test]
fn a_tile_over_empty_ground_asks_for_the_nearest_points() {
    let corners = [[0, 0, 0], [1_000_000, 0, 0], [0, 1_000_000, 0]];
    let points = points_mm(&corners);
    let one = site(&points);
    let recipe = tile_recipe(&id("s1"), Cell { i: 10, j: 5 });
    let mut loaded = BTreeMap::new();
    let mut asked = Vec::new();
    let full = loop {
        match fill(&recipe, &id("s1"), &one, &loaded).unwrap() {
            Fill::Built(full) => break full,
            Fill::Need(cells) => {
                let names: Vec<String> = cells.values().map(ToString::to_string).collect();
                asked.push(names);
                for cell in cells.keys() {
                    let held: Vec<SitePoint> = points
                        .points()
                        .iter()
                        .filter(|p| one.cell_of(p.at) == *cell)
                        .copied()
                        .collect();
                    loaded.insert(*cell, Points::new(held).unwrap());
                }
            }
        }
    };
    assert_eq!(asked, [vec!["s1.p.0_0", "s1.p.20_0"], vec!["s1.p.0_20"]]);
    assert_eq!(full.args["faces"].as_array().unwrap().len(), 2);
    assert_eq!(
        filled_reads(&full),
        ["s1", "s1.p.0_0", "s1.p.0_20", "s1.p.20_0"]
    );
}

/// The outline kept in step as points come and go, point by point, is the hull of the points
/// standing: a point added outside, on an edge, inside, at an outline corner's place at another
/// elevation; a corner taken away (the points in its hole looked at), one on an edge, one inside.
#[test]
fn the_outline_keeps_step_with_the_points() {
    let mut standing: BTreeMap<[i64; 2], i64> = BTreeMap::new();
    let mut outline: Vec<[i64; 3]> = Vec::new();
    let hull_of = |standing: &BTreeMap<[i64; 2], i64>| {
        let all: Vec<[i64; 3]> = standing.iter().map(|(p, z)| [p[0], p[1], *z]).collect();
        hull(&all)
    };
    let add = |standing: &mut BTreeMap<[i64; 2], i64>, outline: &mut Vec<[i64; 3]>, p: [i64; 3]| {
        standing.insert([p[0], p[1]], p[2]);
        *outline = outline_with(outline, p);
    };
    let take = |standing: &mut BTreeMap<[i64; 2], i64>,
                outline: &mut Vec<[i64; 3]>,
                at: [i64; 2]| {
        standing.remove(&at);
        let found: Vec<[i64; 3]> = match outline_hole(outline, at) {
            Some(t) => {
                let cells = cells_of_triangle(t, LEAST_CELL.steps());
                standing
                    .iter()
                    .filter(|(p, _)| {
                        cells.contains(&Cell::of(Point { x: p[0], y: p[1] }, LEAST_CELL.steps()))
                    })
                    .map(|(p, z)| [p[0], p[1], *z])
                    .collect()
            }
            None => Vec::new(),
        };
        *outline = outline_without(outline, at, &found);
    };
    for p in [
        [0, 0, 0],
        [40, 0, 1],
        [0, 40, 2],
        [20, 20, 3],
        [60, 60, 4],
        [20, 0, 5],
        [10, 10, 6],
        [40, 0, 9],
        [80, 0, 1],
        [30, -20, 2],
    ] {
        add(&mut standing, &mut outline, s3(p.map(|v| v * 1000)));
        if standing.len() >= 3 {
            assert_eq!(outline, hull_of(&standing), "after adding {p:?}");
        }
    }
    for at in [[10, 10], [20, 0], [30, -20], [60, 60], [80, 0], [0, 0]] {
        take(
            &mut standing,
            &mut outline,
            [at[0] * 1000 * MM, at[1] * 1000 * MM],
        );
        assert_eq!(outline, hull_of(&standing), "after taking {at:?}");
    }
    // A point inside, or on a straight edge, leaves no hole to look in.
    let square = [[0, 0, 0], [10, 0, 0], [10, 10, 0], [5, 10, 0], [0, 10, 0]].map(s3);
    assert_eq!(outline_hole(&square, [5 * MM, 10 * MM]), None);
    assert_eq!(outline_hole(&square, [1, 1]), None);
    assert_eq!(
        outline_hole(&square, [10 * MM, 0]),
        Some([s3([0, 0, 0]), s3([10, 0, 0]), s3([10, 10, 0])])
    );
}

/// Every refusal names what to do in words.
#[test]
fn refusals_are_in_words() {
    for (error, words) in [
        (
            SiteError::NoPoint {
                at: "x 1 mm, y 2 mm".to_owned(),
            },
            "the site has no point at x 1 mm, y 2 mm",
        ),
        (
            SiteError::TooManyTiles { count: 20_000 },
            "the site's outline reaches 20000 cells, and the most is 16384: make the site with \
             larger cells",
        ),
        (SiteError::IdLong, "a site's ID is at most 46 characters"),
        (
            SiteError::Triangulation("why".to_owned()),
            "the points could not be joined up: why",
        ),
        (
            SiteError::Malformed("why".to_owned()),
            "the site's stored form does not read: why",
        ),
    ] {
        assert_eq!(error.to_string(), words);
    }
}
