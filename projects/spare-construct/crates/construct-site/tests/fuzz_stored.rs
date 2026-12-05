//! Fuzz targets for the stored forms. They run as property tests in `cargo test`, and under
//! libFuzzer with `cargo bolero test <name> --package construct-site`.

#![allow(
    clippy::unwrap_used,
    reason = "test code; the rules are for the crate's own code"
)]

use bolero::check;
use construct_model::geometry::Recipe;
use construct_site::{Points, filled, site_of, site_recipe};
use serde_json::Value;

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

/// Any arguments at all are refused or read as a site whose recipe is exactly that one, and
/// filling it never panics.
#[test]
fn site_recipes_never_panic() {
    check!().for_each(|bytes: &[u8]| {
        let Ok(Value::Object(map)) = serde_json::from_slice::<Value>(bytes) else {
            return;
        };
        let recipe = Recipe::construct("site", map.into_iter().collect());
        if let Ok(site) = site_of(&recipe) {
            assert_eq!(site_recipe(&site), recipe);
        }
        let _ = filled(&recipe);
    });
}
