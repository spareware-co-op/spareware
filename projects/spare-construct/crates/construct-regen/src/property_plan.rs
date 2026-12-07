//! The display shape of a property line (job 28.31, piece A231): the boundary of a lot, drawn in
//! plan, with no solid.
//!
//! What it promises:
//! - [`build`] answers for construct-property's operation and for no other (`None`), so each
//!   builder hands a recipe here first, as it does a flat thing's ([`crate::flat`]): a property
//!   line is the same whichever builds the rest, the server's or the browser's.
//! - The body is the recipe's own operation and arguments as canonical JSON, exactly as stored,
//!   with no float, so its content ID is the same on the server and in the browser.
//! - Its display is the line as drawn ([`construct_property::PropertyLine::drawn`]): its corners
//!   and its arcs by chords within a millimetre, worked in whole numbers, each point the nearest
//!   whole millimetre; it says it strays by 1 mm when an arc was drawn by chords or a point was
//!   rounded. No mesh and no thickness; the bounds are its points'.
//! - It has no faces to name: there is no solid.
//! - A recipe that does not read is refused with construct-property's words.
//!
//! Depends on construct-property and the rounding of [`crate::wall_plan`].

use crate::wall_plan::nearest_mm;
use construct_model::geometry::{Bounds, Built, Display, GeometryError, Mesh, Recipe};
use construct_property::{PROPERTY_OP, line_of};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// A property line's body: its operation and arguments, sorted.
#[derive(Serialize)]
struct Body<'a> {
    args: &'a BTreeMap<String, Value>,
    property: &'a str,
}

/// Whether a recipe is a property line's.
#[must_use]
pub fn is_property(recipe: &Recipe) -> bool {
    recipe.owner == "construct" && recipe.op == PROPERTY_OP
}

/// The display shape of a property line's recipe, or `None` for any other recipe.
#[must_use]
pub fn build(recipe: &Recipe) -> Option<Result<Built, GeometryError>> {
    is_property(recipe).then(|| made(recipe))
}

fn made(recipe: &Recipe) -> Result<Built, GeometryError> {
    let line = line_of(recipe).map_err(|e| GeometryError {
        code: "BadArgument".to_owned(),
        message: e.to_string(),
    })?;
    let drawn = line.drawn();
    let corners = line.sides().len().saturating_add(1);
    let mut rounded = drawn.len() != corners;
    let mut mm = |steps: i64| {
        let (value, exact) = nearest_mm(steps);
        rounded |= !exact;
        value
    };
    let outline: Vec<[i64; 2]> = drawn.iter().map(|p| [mm(p.x), mm(p.y)]).collect();
    let mut min = [i64::MAX, i64::MAX, 0];
    let mut max = [i64::MIN, i64::MIN, 0];
    for &[x, y] in &outline {
        min = [min[0].min(x), min[1].min(y), 0];
        max = [max[0].max(x), max[1].max(y), 0];
    }
    let displays = (0..2)
        .map(|lod| Display {
            lod,
            deviation: i64::from(rounded),
            mesh: Mesh {
                positions: Vec::new(),
                indices: Vec::new(),
            },
            outline: outline.clone(),
            parts: Vec::new(),
        })
        .collect();
    let body = serde_json::to_vec(&Body {
        args: &recipe.args,
        property: &recipe.op,
    })
    .unwrap_or_default();
    Ok(Built {
        body,
        bounds: Bounds { min, max },
        names: Vec::new(),
        displays,
    })
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]
mod tests {
    use super::*;
    use construct_params::Length;
    use construct_property::{Arc, Form, Point, PropertyLine, Side, Turn, property_recipe};

    const M: i64 = 6_400_000;

    fn at(x: i64, y: i64) -> Point {
        Point {
            x: x.saturating_mul(M),
            y: y.saturating_mul(M),
        }
    }

    /// A lot of straight sides is drawn as its corners in millimetres, closed back at its start,
    /// exactly; an arc's side is drawn by chords within a millimetre of it, every point on its
    /// circle to the nearest millimetre, and the display says so. The same recipe gives the same
    /// bytes, and another recipe is not this builder's.
    #[test]
    fn a_property_line_is_drawn_as_its_sides() {
        let square = PropertyLine::new(
            at(0, 0),
            Form::Sketch(vec![
                Side {
                    to: at(20, 0),
                    arc: None,
                },
                Side {
                    to: at(20, 30),
                    arc: None,
                },
                Side {
                    to: at(0, 0),
                    arc: None,
                },
            ]),
            vec![],
        )
        .unwrap();
        let built = build(&property_recipe(&square)).unwrap().unwrap();
        assert_eq!(
            built.displays[0].outline,
            [[0, 0], [20_000, 0], [20_000, 30_000], [0, 0]]
        );
        assert_eq!(built.displays[0].deviation, 0);
        assert!(built.names.is_empty() && built.displays[1].mesh.positions.is_empty());
        assert_eq!(built.bounds.max, [20_000, 30_000, 0]);
        let again = build(&property_recipe(&square)).unwrap().unwrap();
        assert_eq!(again.body, built.body);

        // A half circle of radius 10 m, turning left from (20 m, 0) back to the origin: through
        // (10 m, 10 m) on the circle about (10 m, 0).
        let half = PropertyLine::new(
            at(0, 0),
            Form::Sketch(vec![
                Side {
                    to: at(20, 0),
                    arc: None,
                },
                Side {
                    to: at(0, 0),
                    arc: Some(Arc {
                        radius: Length::from_steps(10 * M),
                        turn: Turn::Left,
                        large: false,
                    }),
                },
            ]),
            vec![],
        )
        .unwrap();
        let drawn = build(&property_recipe(&half)).unwrap().unwrap();
        let outline = &drawn.displays[0].outline;
        assert_eq!(drawn.displays[0].deviation, 1);
        assert_eq!(outline.first(), Some(&[0, 0]));
        assert_eq!(outline.last(), Some(&[0, 0]));
        assert!(outline.len() > 20, "{}", outline.len());
        for &[x, y] in &outline[2..outline.len() - 1] {
            let r2 = (x - 10_000).pow(2) + y.pow(2);
            assert!((r2 - 100_000_000).abs() <= 2 * 10_000 + 2, "{x} {y}");
            assert!(y > 0, "above the chord: {x} {y}");
        }
        // Each chord strays from the arc by at most a millimetre: its middle is within 1 mm of
        // the circle.
        for pair in outline[1..].windows(2) {
            let (mx, my) = (
                f64::from(i32::try_from(pair[0][0] + pair[1][0]).unwrap()) / 2.0,
                f64::from(i32::try_from(pair[0][1] + pair[1][1]).unwrap()) / 2.0,
            );
            let off = 10_000.0 - (mx - 10_000.0).hypot(my);
            assert!(off <= 1.5, "{off}");
        }
        assert!(build(&Recipe::construct("block", BTreeMap::new())).is_none());
        let mut bad = property_recipe(&half);
        bad.args.remove("start");
        assert_eq!(build(&bad).unwrap().unwrap_err().code, "BadArgument");
    }
}
