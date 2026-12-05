//! A site's records: the site, its outline, its summary, a cell's points and a tile, each in its
//! one stored spelling, every refusal in words, the outline kept in step as points come and go,
//! and the recipe the builder takes for a tile. A block's record is in `blocks.rs`.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, defaults, id, material, mm, points_mm, s3, site, stored};
use construct_categories::TOPOGRAPHY;
use construct_model::element::{Element, Placement};
use construct_model::geometry::Recipe;
use construct_params::Length;
use construct_site::{
    BOTTOM_ARG, GROUNDS_ARG, REGIONS_ARG, SUBDIVIDED_ARG, Subdivision, face_volumes,
    with_subdivided,
};
use construct_site::{
    BREAKS_ARG, Block, Breaks, Cell, ContourRule, DEFAULT_CELL, ELEVATION_LIMIT, Fill, LEAST_CELL,
    LEAST_LONGEST, LONGEST_ARG, Loaded, MOST_CELL, MOST_IN_CELL, MOST_LONGEST, MOST_SITE_ID,
    MOST_THICKNESS, MOST_TILES, Marks, Point, Points, Site, SiteError, SitePoint, base_of,
    cell_of_record, cell_record, cells_of_segment, cells_of_triangle, fill, filled_reads, hull,
    is_site, is_site_part, is_tile_recipe, outline_hole, outline_of, outline_record, outline_with,
    outline_without, points_of, points_record, segment, site_of_record, site_of_records,
    site_recipe, site_record, summary_of, summary_record, tile_of, tile_reads, tile_recipe,
    tile_record, with_site,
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

/// A site's own recipe: op `site` version 1, its settings and lowest elevation, each in its one
/// spelling: what every tile reads of it.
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
        ("low", json!(stored(mm(0)))),
        ("material", json!("earth-average")),
        ("thickness", json!(stored(mm(1000)))),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    assert_eq!(recipe.args, expected);
    assert_eq!(base_of(&recipe), Ok(site(&hill()).base()));
}

/// A site holds its settings, its points' outline (every point on its edges) and their lowest
/// and highest elevations, and its bottom under the lowest; its blocks' marks say which cells
/// hold points.
#[test]
fn a_site_holds_its_parts() {
    let one = site(&hill());
    assert_eq!(one.cell(), DEFAULT_CELL);
    assert_eq!(one.thickness(), mm(1000));
    assert_eq!(one.material().as_str(), "earth-average");
    assert_eq!(*one.contour_rule(), ContourRule::DEFAULT);
    assert_eq!(one.range(), (mm(0), mm(3000)));
    assert_eq!(one.base().bottom(), Ok(mm(-1000)));
    assert_eq!(one.base().low(), mm(0));
    assert_eq!(*one.base().settings(), defaults());
    assert_eq!(one.settings(), defaults());
    let spread = points_mm(&[[-1, 0, 0], [60_000, 0, 0], [0, 120_000, 0], [1, 1, 0]]);
    let held = BTreeSet::from([
        Cell { i: -1, j: 0 },
        Cell { i: 0, j: 0 },
        Cell { i: 0, j: 2 },
        Cell { i: 1, j: 0 },
    ]);
    let wide = site(&spread);
    let marks = wide.marks(&held);
    let marked: BTreeSet<Cell> = marks.values().flat_map(Marks::held).collect();
    assert_eq!(marked, held);
    assert_eq!(
        marks.keys().copied().collect::<BTreeSet<Block>>(),
        wide.blocks()
    );
    assert_eq!(
        wide.blocks(),
        BTreeSet::from([
            Block { i: -1, j: -1 },
            Block { i: -1, j: 0 },
            Block { i: 0, j: -1 },
            Block { i: 0, j: 0 }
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
    // A rectangle 256 cells across, a cell to every 10 m.
    let rectangle = |rows: i64| {
        points_mm(&[
            [0, 0, 0],
            [2_560_000, 0, 0],
            [2_560_000, rows * 10_000, 0],
            [0, rows * 10_000, 0],
        ])
    };
    let mut small = defaults();
    small.cell = LEAST_CELL;
    let rows = i64::try_from(MOST_TILES).unwrap() / 256;
    let ok = Site::of_points(small.clone(), &rectangle(rows)).unwrap();
    assert_eq!(ok.tiles().unwrap().len(), 131_072);
    // Counted only to the first past the most.
    assert_eq!(
        Site::of_points(small, &rectangle(rows + 1)),
        Err(SiteError::TooManyTiles { count: 131_073 })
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

/// Anything but a site's own recipe of this version in its one spelling is refused, never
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
        base_of(&other_op),
        malformed("a wall.straight recipe of version 1 is not a site recipe of version 1")
    );
    let mut later = good.clone();
    later.op_version = 2;
    assert_eq!(
        base_of(&later),
        malformed("a site recipe of version 2 is not a site recipe of version 1")
    );
    for key in ["cell", "contours", "low", "material", "thickness"] {
        let mut without = good.clone();
        without.args.remove(key);
        assert_eq!(
            base_of(&without),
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
            with("note", json!("x")),
            "the site's recipe is not in its one spelling",
        ),
    ] {
        assert_eq!(base_of(&recipe), malformed(why), "{:?}", recipe.args);
    }
    assert_eq!(
        base_of(&with("thickness", json!(stored(mm(0))))),
        Err(SiteError::Thickness)
    );
    assert_eq!(
        base_of(&with(
            "low",
            json!(stored(Length::from_steps(-ELEVATION_LIMIT.steps() + 1)))
        )),
        Err(SiteError::TooDeep)
    );
}

/// A site's outline and summary records: kinds `site.outline` and `site.summary`, named
/// `<site>.o` and `<site>.s`, each read back strictly; with the site's own record, the site and
/// the blocks holding points, its outline's elevations held to its lowest and highest.
#[test]
fn a_sites_outline_and_summary() {
    let one = site(&hill());
    let doc = id("doc");
    let outline = outline_record(&id("s1"), &doc, "Site 1", &one).unwrap();
    assert_eq!(outline.id, id("s1.o"));
    assert_eq!(outline.kind, "site.outline");
    assert_eq!(outline.name, "Site 1");
    assert_eq!(outline.level, 0);
    assert!(is_site_part(&outline));
    assert!(!is_site(&outline));
    assert_eq!(outline.recipe.op, "site.outline");
    assert_eq!(
        outline.recipe.args,
        [
            ("outline".to_owned(), json!(one.outline())),
            ("site".to_owned(), json!("s1")),
        ]
        .into_iter()
        .collect()
    );
    assert_eq!(outline_of(&outline, &id("s1")), Ok(one.outline().to_vec()));
    let held = BTreeSet::from([Block { i: 0, j: 0 }, Block { i: -1, j: 2 }]);
    let summary = summary_record(&id("s1"), &doc, "Site 1", mm(3000), &held).unwrap();
    assert_eq!(summary.id, id("s1.s"));
    assert_eq!(summary.kind, "site.summary");
    assert!(is_site_part(&summary));
    assert_eq!(summary.recipe.op, "site.summary");
    assert_eq!(
        summary.recipe.args,
        [
            ("held".to_owned(), json!([[-1, 2], [0, 0]])),
            ("high".to_owned(), json!(stored(mm(3000)))),
            ("site".to_owned(), json!("s1")),
        ]
        .into_iter()
        .collect()
    );
    assert_eq!(
        summary_of(&summary, &id("s1")),
        Ok((mm(3000), held.clone()))
    );
    let own = site_record(&id("s1"), &doc, "Site 1", &one).unwrap();
    assert_eq!(
        site_of_records(&own, &outline, &summary),
        Ok((one.clone(), held.clone()))
    );
    // Another site's, or not in its spelling: refused.
    let malformed = |why: &str| SiteError::Malformed(why.to_owned());
    assert_eq!(
        outline_of(&outline, &id("s2")),
        Err(malformed("s1.o is another site's outline"))
    );
    assert_eq!(
        summary_of(&summary, &id("s2")),
        Err(malformed("s1.s is another site's summary"))
    );
    let with = |record: &Element, key: &str, value: Value| {
        let mut changed = record.clone();
        changed.recipe.args.insert(key.to_owned(), value);
        changed
    };
    let mut raised = outline.clone();
    raised.level = 3;
    let mut wider = summary.clone();
    wider.level = 3;
    for (bad, why) in [
        (raised, "s1.o is not in its one spelling"),
        (
            with(&outline, "outline", json!([[0, 0]])),
            "its outline is not a list of [x, y, z]",
        ),
        (
            with(&outline, "outline", json!({})),
            "its outline is not a list of [x, y, z]",
        ),
        (
            with(
                &outline,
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
            with(&outline, "note", json!("x")),
            "s1.o is not in its one spelling",
        ),
    ] {
        assert_eq!(
            outline_of(&bad, &id("s1")),
            Err(malformed(why)),
            "{:?}",
            bad.recipe.args
        );
    }
    assert_eq!(
        outline_of(
            &with(
                &outline,
                "outline",
                json!([s3([0, 0, 0]), s3([1000, 0, 0])])
            ),
            &id("s1")
        ),
        Err(SiteError::TooFew { count: 2 })
    );
    let beyond = stored(Length::from_steps(ELEVATION_LIMIT.steps() + 1));
    for (bad, why) in [
        (wider, "s1.s is not in its one spelling"),
        (
            with(&summary, "held", json!({})),
            "its blocks holding points are not a list",
        ),
        (
            with(&summary, "held", json!([[0]])),
            "its cell is not [i, j]",
        ),
        (
            with(&summary, "high", json!(0)),
            "its highest elevation is not a stored length",
        ),
        (
            with(&summary, "high", json!(beyond)),
            "the highest elevation is not within the limit",
        ),
        // Out of order, or twice: refused, not sorted.
        (
            with(&summary, "held", json!([[0, 0], [-1, 2]])),
            "s1.s is not in its one spelling",
        ),
        (
            with(&summary, "held", json!([[0, 0], [0, 0]])),
            "s1.s is not in its one spelling",
        ),
    ] {
        assert_eq!(
            summary_of(&bad, &id("s1")),
            Err(malformed(why)),
            "{:?}",
            bad.recipe.args
        );
    }
    // A highest elevation under the lowest, or under a corner of the outline.
    for high in [mm(-1), mm(0)] {
        let low = summary_record(&id("s1"), &doc, "Site 1", high, &held).unwrap();
        let read = site_of_records(&own, &outline, &low);
        if high == mm(0) {
            assert!(read.is_ok());
        } else {
            assert_eq!(
                read,
                Err(malformed(
                    "the lowest and highest elevations are not within the limit, in order, round \
                     the outline's"
                ))
            );
        }
    }
    let raised = outline_record(
        &id("s1"),
        &doc,
        "Site 1",
        &site(&points_mm(&[
            [0, 0, 0],
            [6000, 0, 0],
            [6000, 6000, 4000],
            [0, 6000, 0],
        ])),
    )
    .unwrap();
    assert_eq!(
        site_of_records(&own, &raised, &summary),
        Err(malformed(
            "the lowest and highest elevations are not within the limit, in order, round the \
             outline's"
        ))
    );
    // Records of another kind, or of another site's records.
    assert_eq!(
        outline_of(&summary, &id("s1")),
        Err(SiteError::NotASite("Site 1 is a site.summary".to_owned()))
    );
    assert_eq!(
        summary_of(&outline, &id("s1")),
        Err(SiteError::NotASite("Site 1 is a site.outline".to_owned()))
    );
    let theirs = outline_record(&id("s2"), &doc, "Site 2", &one).unwrap();
    assert_eq!(
        site_of_records(&own, &theirs, &summary),
        Err(malformed("s2.o is another site's outline"))
    );
    let long = id(&"s".repeat(MOST_SITE_ID + 1));
    assert_eq!(
        outline_record(&long, &doc, "x", &one),
        Err(SiteError::IdLong)
    );
    assert_eq!(
        summary_record(&long, &doc, "x", mm(0), &held),
        Err(SiteError::IdLong)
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
    assert_eq!(site_of_record(&record), Ok(one.base()));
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

/// What a tile's fill reads before it reads anything: its site, the blocks of the nine cells round
/// it, and those cells' points.
#[test]
fn a_tile_reads_its_site_and_the_cells_round_it() {
    let reads = tile_reads(&tile_recipe(&id("s1"), Cell { i: 0, j: 0 }));
    assert_eq!(
        reads,
        [
            "s1",
            "s1.b.-1_-1",
            "s1.b.-1_0",
            "s1.b.0_-1",
            "s1.b.0_0",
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
    // Inside one block, the nine cells read one.
    let inner = tile_reads(&tile_recipe(&id("s1"), Cell { i: 5, j: 6 }));
    assert_eq!(inner.iter().filter(|r| r.starts_with("s1.b.")).count(), 1);
    let mut broken = tile_recipe(&id("s1"), Cell { i: 0, j: 0 });
    broken.args.clear();
    assert_eq!(tile_reads(&broken), Vec::<String>::new());
}

/// The site `one` of `points` (ID `s1`) filled for the tile of `recipe` as the regenerator fills
/// it: each round what [`fill`] asks for, read from the site's records, until it is built. The
/// names asked each round, and the recipe.
fn fill_all(
    recipe: &Recipe,
    one: &Site,
    points: &Points,
) -> Result<(Vec<Vec<String>>, Recipe), SiteError> {
    fill_with(recipe, one, points, &Breaks::default())
}

/// [`fill_all`] for a site with the breaklines `breaks`, each segment in every cell its line meets.
fn fill_with(
    recipe: &Recipe,
    one: &Site,
    points: &Points,
    breaks: &Breaks,
) -> Result<(Vec<Vec<String>>, Recipe), SiteError> {
    let mut by_cell: BTreeMap<Cell, Vec<SitePoint>> = BTreeMap::new();
    for p in points.points() {
        by_cell.entry(one.cell_of(p.at)).or_default().push(*p);
    }
    let mut crossed: BTreeMap<Cell, Vec<[[i64; 3]; 2]>> = BTreeMap::new();
    for s in breaks.segments() {
        for cell in cells_of_segment(*s, one.cell().steps()) {
            by_cell.entry(cell).or_default();
            crossed.entry(cell).or_default().push(*s);
        }
    }
    let cells: BTreeSet<Cell> = by_cell.keys().copied().collect();
    let marks = one.marks(&cells);
    let held: BTreeSet<Block> = cells.iter().map(|c| Block::of(*c)).collect();
    let mut loaded = Loaded::default();
    let mut asked = Vec::new();
    loop {
        match fill(recipe, &id("s1"), &one.base(), &loaded)? {
            Fill::Built(full) => return Ok((asked, full)),
            Fill::Need(wants) => {
                let mut names = Vec::new();
                if let Some(outline) = wants.outline {
                    names.push(outline.to_string());
                    loaded.outline = Some(one.outline().to_vec());
                }
                if let Some(summary) = wants.summary {
                    names.push(summary.to_string());
                    loaded.held = Some(held.clone());
                }
                for (block, name) in wants.blocks {
                    names.push(name.to_string());
                    let found = marks.get(&block).cloned();
                    loaded
                        .blocks
                        .insert(block, found.unwrap_or_else(|| Marks::outside(block)));
                }
                for (cell, name) in wants.points {
                    names.push(name.to_string());
                    let found = by_cell.get(&cell).cloned().unwrap_or_default();
                    loaded.points.insert(cell, Points::new(found).unwrap());
                    if let Some(list) = crossed.get(&cell) {
                        loaded
                            .breaks
                            .insert(cell, Breaks::new(list.clone()).unwrap());
                    }
                }
                assert!(!names.is_empty(), "a fill asked for nothing");
                asked.push(names);
            }
        }
    }
}

/// Filling a tile: first the blocks round it, then the outline (its cell is on the edge), then the
/// cells round it that hold points, then the recipe the builder takes, listing what it read; a
/// tile of another site, or of a cell with no ground, is refused.
#[test]
fn filling_a_tile() {
    let points = hill();
    let one = site(&points);
    let recipe = tile_recipe(&id("s1"), Cell { i: 0, j: 0 });
    let (asked, full) = fill_all(&recipe, &one, &points).unwrap();
    assert_eq!(
        asked,
        [
            vec!["s1.b.-1_-1", "s1.b.-1_0", "s1.b.0_-1", "s1.b.0_0"],
            vec!["s1.o"],
            vec!["s1.p.0_0"]
        ]
    );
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
    assert_eq!(
        filled_reads(&full),
        [
            "s1",
            "s1.o",
            "s1.b.-1_-1",
            "s1.b.-1_0",
            "s1.b.0_-1",
            "s1.b.0_0",
            "s1.p.0_0"
        ]
    );
    assert_eq!(filled_reads(&recipe), Vec::<String>::new());
    let loaded = Loaded::default();
    assert_eq!(
        fill(&recipe, &id("s2"), &one.base(), &loaded),
        Err(SiteError::Malformed(
            "the tile is of s1, not of s2".to_owned()
        ))
    );
    // A cell the outline does not reach: refused once its blocks are read, so a read loop ends.
    let far = tile_recipe(&id("s1"), Cell { i: 5, j: 5 });
    assert_eq!(
        fill_all(&far, &one, &points).map(|_| ()),
        Err(SiteError::NoGround)
    );
}

/// A tile over wide empty ground asks straight away for the nearest cells holding points, ring by
/// ring round it, never for a cell that holds none: a triangle 1 km across in 50 m cells, its
/// middle tile ten rings from two corners and fifteen from the third. Its cell and the eight round
/// it are inside, so it reads the outline only to look past its empty neighbours, and the summary
/// to find the blocks holding points.
#[test]
fn a_tile_over_empty_ground_asks_for_the_nearest_points() {
    let corners = [[0, 0, 0], [1_000_000, 0, 0], [0, 1_000_000, 0]];
    let points = points_mm(&corners);
    let one = site(&points);
    let recipe = tile_recipe(&id("s1"), Cell { i: 10, j: 5 });
    let (asked, full) = fill_all(&recipe, &one, &points).unwrap();
    let cells: Vec<Vec<String>> = asked
        .iter()
        .map(|round| {
            round
                .iter()
                .filter(|n| n.starts_with("s1.p."))
                .cloned()
                .collect::<Vec<_>>()
        })
        .filter(|round| !round.is_empty())
        .collect();
    assert_eq!(cells, [vec!["s1.p.0_0", "s1.p.20_0"], vec!["s1.p.0_20"]]);
    assert_eq!(full.args["faces"].as_array().unwrap().len(), 2);
    let reads = filled_reads(&full);
    assert!(reads.contains(&"s1.s".to_owned()), "{reads:?}");
    assert!(reads.ends_with(&[
        "s1.p.0_0".to_owned(),
        "s1.p.0_20".to_owned(),
        "s1.p.20_0".to_owned()
    ]));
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
            SiteError::TooManyTiles { count: 200_000 },
            "the site's outline reaches 200000 cells, and the most is 131072: make the site with \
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

/// A site's longest side kept: none unless set and then not written, written and read back when
/// set, and refused outside its range, in words.
#[test]
fn a_sites_longest_side_kept_is_written_only_when_set() {
    let points = points_mm(&[[0, 0, 0], [10_000, 0, 0], [0, 10_000, 0]]);
    let mut settings = defaults();
    let plain = Site::of_points(settings.clone(), &points).unwrap();
    assert!(!site_recipe(&plain).args.contains_key(LONGEST_ARG));
    assert_eq!(plain.settings().longest, None);
    settings.longest = Some(mm(5_000));
    let trimmed = Site::of_points(settings.clone(), &points).unwrap();
    let recipe = site_recipe(&trimmed);
    assert_eq!(
        recipe.args.get(LONGEST_ARG),
        Some(&Value::String(stored(mm(5_000))))
    );
    assert_eq!(base_of(&recipe), Ok(trimmed.base()));
    assert_eq!(trimmed.settings().longest, Some(mm(5_000)));
    for edge in [LEAST_LONGEST, MOST_LONGEST] {
        settings.longest = Some(edge);
        assert!(Site::of_points(settings.clone(), &points).is_ok());
    }
    for past in [
        Length::from_steps(LEAST_LONGEST.steps() - 1),
        Length::from_steps(MOST_LONGEST.steps() + 1),
    ] {
        settings.longest = Some(past);
        assert_eq!(
            Site::of_points(settings.clone(), &points).map(|_| ()),
            Err(SiteError::Longest)
        );
    }
    assert_eq!(
        SiteError::Longest.to_string(),
        "a site's longest side kept is from 10 mm to 100000000 mm"
    );
}

/// A tile of a site with a longest side kept that is not one ring is filled with its rings, for
/// the plan, and its cell's square in place of the outline: a survey every 2.5 m with its middle
/// point missing, in one cell 40 m across, has a hole at 4 m, so two rings; at 10 mm no triangle
/// is kept, and the tile has no faces and no rings. With every side kept, the same tile is filled
/// with its outline, as before.
#[test]
fn a_tile_of_pieces_is_filled_with_its_rings_and_square() {
    let mut at = Vec::new();
    for i in 0..=12 {
        for j in 0..=12 {
            if (i, j) != (6, 6) {
                at.push([
                    i * 2_500 + 1_000,
                    j * 2_500 + 1_000,
                    (i * 13 + j * 7) % 5 * 100,
                ]);
            }
        }
    }
    let points = points_mm(&at);
    let filled = |longest: Option<Length>| {
        let mut settings = defaults();
        settings.cell = mm(40_000);
        settings.longest = longest;
        let one = Site::of_points(settings, &points).unwrap();
        fill_all(&tile_recipe(&id("s1"), Cell { i: 0, j: 0 }), &one, &points)
            .unwrap()
            .1
    };
    let keys = |recipe: &Recipe| {
        recipe
            .args
            .keys()
            .cloned()
            .collect::<Vec<String>>()
            .join(",")
    };
    let holed = filled(Some(mm(4_000)));
    assert_eq!(
        keys(&holed),
        "bottom,contours,faces,material,reads,rings,square"
    );
    assert_eq!(holed.args["rings"].as_array().unwrap().len(), 2);
    let side = mm(40_000).steps();
    assert_eq!(holed.args["square"], json!([0, 0, side, side]));
    let bare = filled(Some(LEAST_LONGEST));
    assert_eq!(
        keys(&bare),
        "bottom,contours,faces,material,reads,rings,square"
    );
    assert_eq!(bare.args["faces"], json!([]));
    assert_eq!(bare.args["rings"], json!([]));
    let whole = filled(None);
    assert_eq!(keys(&whole), "bottom,contours,faces,material,outline,reads");
}

/// A cell's record with breaklines: its points and the segments its square meets, read back
/// strictly; a cell only breaklines meet has a record with no points; one with neither, a segment
/// that does not meet the cell, too many segments or an empty list written out are refused.
#[test]
fn a_cells_record_with_breaklines() {
    let width = mm(10_000).steps();
    let cell = Cell { i: 1, j: 0 };
    let points = points_mm(&[[12_000, 3_000, 100], [15_000, 6_000, 200]]);
    let across = segment(s3([5_000, 5_000, 0]), s3([25_000, 6_000, 300]));
    let breaks = Breaks::new(vec![across]).unwrap();
    let record = cell_record(
        &id("s1"),
        &id("doc"),
        "Site 1",
        width,
        cell,
        &points,
        &breaks,
    )
    .unwrap();
    assert_eq!(record.recipe.args[BREAKS_ARG], breaks.to_value());
    assert_eq!(
        cell_of_record(&record, &id("s1"), width, cell).unwrap(),
        (points.clone(), breaks.clone())
    );
    assert_eq!(points_of(&record, &id("s1"), width, cell).unwrap(), points);
    let plain = points_record(&id("s1"), &id("doc"), "Site 1", width, cell, &points).unwrap();
    assert!(!plain.recipe.args.contains_key(BREAKS_ARG));
    assert_eq!(
        cell_of_record(&plain, &id("s1"), width, cell).unwrap(),
        (points.clone(), Breaks::default())
    );
    let bare = cell_record(
        &id("s1"),
        &id("doc"),
        "S",
        width,
        cell,
        &Points::default(),
        &breaks,
    )
    .unwrap();
    assert_eq!(
        cell_of_record(&bare, &id("s1"), width, cell).unwrap(),
        (Points::default(), breaks.clone())
    );
    assert_eq!(
        cell_record(
            &id("s1"),
            &id("doc"),
            "S",
            width,
            cell,
            &Points::default(),
            &Breaks::default()
        ),
        Err(SiteError::TooFew { count: 0 })
    );
    let away = Breaks::new(vec![segment(s3([0, 0, 0]), s3([5_000, 9_000, 0]))]).unwrap();
    assert!(matches!(
        cell_record(&id("s1"), &id("doc"), "S", width, cell, &points, &away),
        Err(SiteError::Malformed(_))
    ));
    let record =
        |breaks: &Breaks| cell_record(&id("s1"), &id("doc"), "S", width, cell, &points, breaks);
    let along = |from: i64, to: i64| {
        Breaks::new(vec![segment(s3([from, 5_000, 0]), s3([to, 5_000, 0]))]).unwrap()
    };
    // Along y = 5 m, whose line crosses the cell: beyond either side is refused, touching either
    // side is not.
    assert!(matches!(
        record(&along(25_000, 30_000)),
        Err(SiteError::Malformed(_))
    ));
    assert!(matches!(
        record(&along(0, 5_000)),
        Err(SiteError::Malformed(_))
    ));
    assert!(record(&along(20_000, 25_000)).is_ok());
    assert!(record(&along(5_000, 10_000)).is_ok());
    let most = Breaks::new(
        (0..i64::try_from(MOST_IN_CELL).unwrap())
            .map(|k| segment(s3([10_000 + k, 0, 0]), s3([10_000 + k, 9_000, 0])))
            .collect(),
    )
    .unwrap();
    assert!(record(&most).is_ok());
    let many = Breaks::new(
        (0..=i64::try_from(MOST_IN_CELL).unwrap())
            .map(|k| segment(s3([10_000 + k, 0, 0]), s3([10_000 + k, 9_000, 0])))
            .collect(),
    )
    .unwrap();
    assert_eq!(
        cell_record(&id("s1"), &id("doc"), "S", width, cell, &points, &many),
        Err(SiteError::BreaksFull {
            at: "x 10000 mm, y 0 mm".to_owned()
        })
    );
    let mut empty = plain.clone();
    empty.recipe.args.insert(BREAKS_ARG.to_owned(), json!([]));
    assert!(matches!(
        cell_of_record(&empty, &id("s1"), width, cell),
        Err(SiteError::Malformed(_))
    ));
}

/// A tile a breakline crosses is filled with faces that follow it and its part in the cell for
/// the plan; with none the filled recipe has no such argument.
#[test]
fn a_tile_a_breakline_crosses_is_filled_with_its_part() {
    let points = points_mm(&[
        [0, 2_000, 0],
        [5_000, 1_000, 900],
        [10_000, 2_000, 0],
        [5_000, 3_000, 900],
    ]);
    let one = site(&points);
    let recipe = tile_recipe(&id("s1"), Cell { i: 0, j: 0 });
    let valley = segment(s3([0, 2_000, 0]), s3([10_000, 2_000, 0]));
    let (_, full) = fill_with(&recipe, &one, &points, &Breaks::new(vec![valley]).unwrap()).unwrap();
    assert_eq!(
        full.args[BREAKS_ARG],
        json!([[[0, 2_000 * MM], [10_000 * MM, 2_000 * MM]]])
    );
    let faces = full.args["faces"].as_array().unwrap();
    assert_eq!(faces.len(), 2);
    for face in faces {
        let corners: Vec<[i64; 3]> = serde_json::from_value(face.clone()).unwrap();
        assert!(
            corners.contains(&valley[0]) && corners.contains(&valley[1]),
            "{face}"
        );
    }
    let (_, plain) = fill_all(&recipe, &one, &points).unwrap();
    assert!(!plain.args.contains_key(BREAKS_ARG));
}

/// A tile's recipe is known as one, and no other record of a site is.
#[test]
fn only_a_tiles_recipe_is_a_tiles() {
    assert!(is_tile_recipe(&tile_recipe(&id("s1"), Cell { i: 0, j: 0 })));
    let record = site_record(&id("s1"), &id("doc"), "Hill", &site(&hill())).unwrap();
    assert!(!is_tile_recipe(&record.recipe));
}

/// A site's own record holds the sub-divided mark only while it is set, `true`; a change of its
/// settings keeps it, taking it away leaves the record as it was, and any other value is refused.
#[test]
fn a_sites_sub_divided_mark_is_kept_and_read_strictly() {
    let points = hill();
    let one = site(&points);
    let record = site_record(&id("s1"), &id("doc"), "Hill", &one).unwrap();
    assert!(!record.recipe.args.contains_key(SUBDIVIDED_ARG));
    assert!(!site_of_record(&record).unwrap().subdivided());
    let marked = with_subdivided(record.clone(), true).unwrap();
    assert_eq!(marked.recipe.args[SUBDIVIDED_ARG], json!(true));
    assert!(site_of_record(&marked).unwrap().subdivided());
    assert_eq!(with_site(marked.clone(), &one).unwrap(), marked);
    assert_eq!(with_subdivided(marked.clone(), false).unwrap(), record);
    let mut wrong = marked;
    wrong
        .recipe
        .args
        .insert(SUBDIVIDED_ARG.to_owned(), json!(false));
    assert!(matches!(
        site_of_record(&wrong),
        Err(SiteError::Malformed(_))
    ));
    let mut wall = record;
    wall.kind = "wall".to_owned();
    assert!(matches!(
        with_subdivided(wall, true),
        Err(SiteError::NotASite(_))
    ));
}

/// The tile at the origin of the site `one` (its points `points`), marked as sub-divided, filled
/// with the sub-division `path`, ID D-1, listed in every block it reaches, each record read as the
/// fill asks for it: the filled recipe, and every list and sub-division it asked for.
fn filled_with(one: &Site, points: &Points, path: &Subdivision) -> (Recipe, Vec<String>) {
    let record = site_record(&id("s1"), &id("doc"), "Hill", one).unwrap();
    let marked = site_of_record(&with_subdivided(record, true).unwrap()).unwrap();
    let listing: BTreeSet<Block> = path
        .blocks(one.cell().steps())
        .unwrap()
        .into_iter()
        .collect();
    let cells: BTreeSet<Cell> = [Cell { i: 0, j: 0 }].into_iter().collect();
    let marks = one.marks(&cells);
    let recipe = tile_recipe(&id("s1"), Cell { i: 0, j: 0 });
    let mut loaded = Loaded::default();
    let mut asked: Vec<String> = Vec::new();
    let full = loop {
        match fill(&recipe, &id("s1"), &marked, &loaded).unwrap() {
            Fill::Built(full) => break full,
            Fill::Need(wants) => {
                if wants.outline.is_some() {
                    loaded.outline = Some(one.outline().to_vec());
                }
                for (block, _) in wants.blocks {
                    let found = marks.get(&block).cloned();
                    loaded
                        .blocks
                        .insert(block, found.unwrap_or_else(|| Marks::outside(block)));
                }
                for cell in wants.points.keys() {
                    loaded.points.insert(*cell, points.clone());
                }
                for (block, name) in wants.index {
                    asked.push(name.to_string());
                    let listed = if listing.contains(&block) {
                        [id("D-1")].into_iter().collect()
                    } else {
                        BTreeSet::new()
                    };
                    loaded.index.insert(block, listed);
                }
                assert!(wants.listing.is_none(), "a small tile reads no listing");
                for sub in wants.subdivisions {
                    asked.push(sub.to_string());
                    loaded.subdivisions.insert(sub, path.clone());
                }
            }
        }
    };
    (full, asked)
}

/// The path of the tests below: a 1.5 m by 4 m rectangle on the hill's west side, 1 m in from its
/// south-west corner.
fn hill_path() -> Subdivision {
    let ring: Vec<[i64; 2]> = [
        [1_000, 1_000],
        [2_500, 1_000],
        [2_500, 5_000],
        [1_000, 5_000],
    ]
    .into_iter()
    .map(|p| p.map(|v| v * MM))
    .collect();
    Subdivision::new(id("s1"), material("concrete-regular"), vec![ring]).unwrap()
}

/// The tile of a sub-divided site is filled from the blocks' lists of sub-divisions and the
/// sub-divisions they name, read as it asks: each face's sub-division and each sub-division's ID
/// and material are written, and what it read is listed. The same site unmarked reads no list and
/// is filled as before.
#[test]
fn a_sub_divided_tile_is_filled_with_its_grounds() {
    let points = hill();
    let one = site(&points);
    let (full, asked) = filled_with(&one, &points, &hill_path());
    assert!(asked.contains(&"s1.d.0_0".to_owned()), "{asked:?}");
    assert!(asked.contains(&"D-1".to_owned()), "{asked:?}");
    assert_eq!(
        full.args[GROUNDS_ARG],
        json!([{ "id": "D-1", "material": "concrete-regular" }])
    );
    let faces = full.args["faces"].as_array().unwrap().len();
    let regions = full.args[REGIONS_ARG].as_array().unwrap();
    assert_eq!(regions.len(), faces);
    assert!(regions.contains(&json!(0)) && regions.contains(&Value::Null));
    let reads = filled_reads(&full);
    assert!(reads.contains(&"s1.d.0_0".to_owned()) && reads.contains(&"D-1".to_owned()));
    let recipe = tile_recipe(&id("s1"), Cell { i: 0, j: 0 });
    let (_, plain) = fill_all(&recipe, &one, &points).unwrap();
    assert!(!plain.args.contains_key(REGIONS_ARG) && !plain.args.contains_key(GROUNDS_ARG));
    assert!(filled_reads(&plain).iter().all(|r| !r.starts_with("s1.d")));
}

/// The faces of a filled tile and each one's sub-division, by its place in `grounds`.
fn faces_and_regions(full: &Recipe) -> Vec<([[i64; 3]; 3], Option<u64>)> {
    let faces: Vec<[[i64; 3]; 3]> = serde_json::from_value(full.args["faces"].clone()).unwrap();
    let regions: Vec<Option<u64>> = serde_json::from_value(full.args[REGIONS_ARG].clone()).unwrap();
    faces.into_iter().zip(regions).collect()
}

/// A pad's tile is filled with the pad's elevation and its cut and fill over the faces in it,
/// each the exact sum of those faces' shares, written as a fraction: a pad above every corner of
/// its ground only fills, one below every corner only cuts, one between does both. The site's
/// bottom stays under every tile but where a pad's elevation less the site's thickness is lower.
#[test]
fn a_pads_tile_is_filled_with_its_cut_and_fill() {
    let points = hill();
    let one = site(&points);
    let bottom = |full: &Recipe| full.args[BOTTOM_ARG].as_i64().unwrap();
    // (elevation in mm, whether it cuts, whether it fills, the bottom in mm)
    let cases = [
        (2_000, true, true, -1_000),
        (4_000, false, true, -1_000),
        (-500, true, false, -1_500),
        (0, true, false, -1_000),
        (-5_000, true, false, -6_000),
    ];
    for (level, cuts, fills, under) in cases {
        let pad = hill_path().with_elevation(Some(mm(level))).unwrap();
        let (full, _) = filled_with(&one, &points, &pad);
        let ground = &full.args[GROUNDS_ARG][0];
        assert_eq!(ground["id"], json!("D-1"));
        assert_eq!(ground["material"], json!("concrete-regular"));
        assert_eq!(ground["elevation"], json!(level * MM), "{level}");
        let mut cut = num_rational::BigRational::from_integer(0.into());
        let mut filled = cut.clone();
        let mut own = 0;
        for (face, region) in faces_and_regions(&full) {
            let share = face_volumes(face, level * MM).unwrap();
            if region == Some(0) {
                cut += share.cut;
                filled += share.fill;
                own += 1;
            }
        }
        assert!(own > 0, "{level}");
        assert_eq!(ground["cut"], json!(cut.to_string()), "{level}");
        assert_eq!(ground["fill"], json!(filled.to_string()), "{level}");
        let zero = num_rational::BigRational::from_integer(0.into());
        assert_eq!(cut > zero, cuts, "{level}: cut {cut}");
        assert_eq!(filled > zero, fills, "{level}: fill {filled}");
        assert_eq!(bottom(&full), under * MM, "{level}");
    }
    // A sub-division with no elevation leaves the site's bottom and writes no cut or fill.
    let (full, _) = filled_with(&one, &points, &hill_path());
    assert_eq!(bottom(&full), -1_000 * MM);
    assert!(full.args[GROUNDS_ARG][0].get("cut").is_none());
}

/// The bottom under a pad is its elevation less the site's thickness, as far as the elevation
/// limit below the project's zero and no further; the site's own bottom is refused as before.
#[test]
fn the_bottom_under_a_pad_reaches_the_limit_and_no_further() {
    let one = site(&hill());
    let base = one.base();
    let limit = ELEVATION_LIMIT.steps();
    let thick = defaults().thickness;
    let deepest = Length::from_steps(thick.steps() - limit);
    assert_eq!(base.under(deepest).unwrap(), Length::from_steps(-limit));
    assert_eq!(base.under(mm(250)).unwrap(), mm(250 - 1_000));
    assert!(matches!(
        base.under(Length::from_steps(deepest.steps() - 1)),
        Err(SiteError::PadDeep)
    ));
    assert!(matches!(
        base.under(Length::from_steps(i64::MIN)),
        Err(SiteError::PadDeep)
    ));
}
