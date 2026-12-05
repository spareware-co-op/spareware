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
    Cell, POINTS_KIND, POINTS_OP, Points, TILE_OP, points_of, points_record, site_of, site_recipe,
    tile_of, tile_recipe,
};
use kit_core::Id;
use serde_json::Value;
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

/// Any arguments at all are refused or read as a site whose recipe is exactly that one.
#[test]
fn site_recipes_never_panic() {
    check!().for_each(|bytes: &[u8]| {
        let Some(args) = args_of(bytes) else {
            return;
        };
        let recipe = Recipe::construct("site", args);
        if let Ok(site) = site_of(&recipe) {
            assert_eq!(site_recipe(&site), recipe);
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
