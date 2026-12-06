//! Fuzz targets for the stored forms. They run as property tests in `cargo test`, and under
//! libFuzzer with `cargo bolero test <name> --package construct-site`.

#![allow(
    clippy::unwrap_used,
    reason = "test code; the rules are for the crate's own code"
)]

use bolero::check;
use construct_model::element::{Element, Placement};
use construct_model::geometry::Recipe;
use construct_site::{
    BLOCK_KIND, BLOCK_OP, Block, Cell, OUTLINE_KIND, OUTLINE_OP, POINTS_KIND, POINTS_OP, Points,
    SUMMARY_KIND, SUMMARY_OP, Site, TILE_OP, base_of, block_record, marks_of, outline_of,
    points_of, points_record, site_recipe, summary_of, summary_record, tile_of, tile_recipe,
};
use kit_core::Id;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Any JSON at all is refused or read as points that write back to exactly that value.
#[test]
fn points_values_never_panic() {
    check!().for_each(|bytes: &[u8]| {
        let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
            return;
        };
        if let Ok(points) = Points::from_value(&value) {
            assert_eq!(points.to_value(), value);
        }
    });
}

/// Arguments from any JSON object, or `None`.
fn args_of(bytes: &[u8]) -> Option<BTreeMap<String, Value>> {
    match serde_json::from_slice::<Value>(bytes) {
        Ok(Value::Object(map)) => Some(map.into_iter().collect()),
        _ => None,
    }
}

/// A record of site `s` of `kind` with a recipe of `op` and `args`.
fn record(id: &str, kind: &str, op: &str, args: BTreeMap<String, Value>) -> Element {
    Element {
        id: Id::parse(id).unwrap(),
        document: Id::parse("d").unwrap(),
        kind: kind.to_owned(),
        name: "s".to_owned(),
        level: 0,
        placement: Placement { x: 0, y: 0, z: 0 },
        recipe: Recipe::construct(op, args),
        props: BTreeMap::new(),
        references: Vec::new(),
    }
}

/// Any arguments at all are refused or read as a site's own recipe that is exactly that one.
#[test]
fn site_recipes_never_panic() {
    check!().for_each(|bytes: &[u8]| {
        let Some(args) = args_of(bytes) else {
            return;
        };
        let recipe = Recipe::construct("site", args);
        if let Ok(base) = base_of(&recipe) {
            let z = base.low().steps();
            let corner = [[0, 0, z], [6_400, 0, z], [0, 6_400, z]];
            let site = Site::new(
                base.settings().clone(),
                corner.to_vec(),
                base.low(),
                base.low(),
            )
            .unwrap();
            assert_eq!(site_recipe(&site), recipe);
        }
    });
}

/// Any arguments at all are refused or read as a site's outline whose record is exactly that one.
#[test]
fn outline_records_never_panic() {
    let site = Id::parse("s").unwrap();
    check!().for_each(|bytes: &[u8]| {
        let Some(args) = args_of(bytes) else {
            return;
        };
        let read = record("s.o", OUTLINE_KIND, OUTLINE_OP, args);
        if let Ok(outline) = outline_of(&read, &site) {
            assert_eq!(read.recipe.args.get("outline"), Some(&json!(outline)));
        }
    });
}

/// Any arguments at all are refused or read as a site's summary whose record is exactly that one.
#[test]
fn summary_records_never_panic() {
    let site = Id::parse("s").unwrap();
    let document = Id::parse("d").unwrap();
    check!().for_each(|bytes: &[u8]| {
        let Some(args) = args_of(bytes) else {
            return;
        };
        let read = record("s.s", SUMMARY_KIND, SUMMARY_OP, args);
        if let Ok((high, held)) = summary_of(&read, &site) {
            assert_eq!(
                summary_record(&site, &document, "s", high, &held).unwrap(),
                read
            );
        }
    });
}

/// Any arguments at all are refused or read as a block's marks whose record is exactly that one.
#[test]
fn block_records_never_panic() {
    let site = Id::parse("s").unwrap();
    let document = Id::parse("d").unwrap();
    let block = Block { i: 0, j: 0 };
    check!().for_each(|bytes: &[u8]| {
        let Some(args) = args_of(bytes) else {
            return;
        };
        let read = record("s.b.0_0", BLOCK_KIND, BLOCK_OP, args);
        if let Ok(marks) = marks_of(&read, &site, block) {
            assert_eq!(
                block_record(&site, &document, "s", &marks).unwrap(),
                Some(read)
            );
        }
    });
}

/// Any arguments at all are refused or read as a tile whose recipe is exactly that one.
#[test]
fn tile_recipes_never_panic() {
    check!().for_each(|bytes: &[u8]| {
        let Some(args) = args_of(bytes) else {
            return;
        };
        let recipe = Recipe::construct(TILE_OP, args);
        if let Ok((site, cell)) = tile_of(&recipe) {
            assert_eq!(tile_recipe(&site, cell), recipe);
        }
    });
}

/// Any arguments at all are refused or read as a cell's points whose record is exactly that one.
#[test]
fn points_records_never_panic() {
    let site = Id::parse("s").unwrap();
    let document = Id::parse("d").unwrap();
    let cell = Cell { i: 0, j: 0 };
    let width = 320_000_000;
    check!().for_each(|bytes: &[u8]| {
        let Some(args) = args_of(bytes) else {
            return;
        };
        let record = Element {
            id: Id::parse("s.p.0_0").unwrap(),
            document: document.clone(),
            kind: POINTS_KIND.to_owned(),
            name: "s".to_owned(),
            level: 0,
            placement: Placement { x: 0, y: 0, z: 0 },
            recipe: Recipe::construct(POINTS_OP, args),
            props: BTreeMap::new(),
            references: Vec::new(),
        };
        if let Ok(points) = points_of(&record, &site, width, cell) {
            assert_eq!(
                points_record(&site, &document, "s", width, cell, &points).unwrap(),
                record
            );
        }
    });
}
