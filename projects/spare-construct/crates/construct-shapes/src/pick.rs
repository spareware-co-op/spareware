//! Pick Walls in sketch mode, worked out in the browser by the same Rust as everything else
//! (piece A244; construct-standard 04-floors-ceilings-roofs, B and C, read from the other program's
//! 2027 on 12 Dec 2026): a picked wall gives one line along it, on its interior side whichever side
//! it was clicked from (the flip control puts it on the exterior side), on the core's face there
//! when Extend Into Wall is on and on the finish face when it is off, moved `offset` into the
//! floor, away from the wall (500 gave lines 500 in from the core faces). Picked lines are trimmed
//! and extended to meet where their extensions cross ([`sketch_crossing`]).

use construct_model::geometry::Recipe;
use construct_regen::wall_plan::Layered;
use construct_slabs::Point;
use construct_slabs::lines::crossing;
use serde_json::json;
use wasm_bindgen::prelude::wasm_bindgen;

/// The face across `layers` at boundary `at` (0 the exterior finish face, `layers.len()` the
/// interior one), as an offset from the wall's line, positive toward the exterior.
fn boundary_face(wall: &Layered, at: usize) -> Option<i64> {
    match wall.layers.get(at) {
        Some(layer) => Some(layer.exterior),
        None => wall.layers.last().map(|layer| layer.interior),
    }
}

/// The line a picked wall gives, in the wall's frame (its placement taken off), in grid steps.
/// `recipe` is the wall's filled recipe (a `wall.layered`), `core` its type's two core boundaries
/// as `[exterior, interior]` (layer indices, as the wall types view gives them), `exterior` true
/// once the line is flipped to the exterior side, `extend` Extend Into Wall, `offset` the tool's
/// Offset in grid steps. The answer is `{"line": [[x, y], [x, y]]}` from the wall's start end to
/// its end end, or `{"failed": "<why>"}`.
#[wasm_bindgen]
#[must_use]
pub fn picked_wall_line(
    recipe: &str,
    core: &str,
    exterior: bool,
    extend: bool,
    offset: i64,
) -> String {
    let failed = |why: String| json!({ "failed": why }).to_string();
    let recipe: Recipe = match serde_json::from_str(recipe) {
        Ok(recipe) => recipe,
        Err(e) => return failed(e.to_string()),
    };
    let wall = match Layered::of(&recipe) {
        Ok(wall) => wall,
        Err(e) => return failed(e.message),
    };
    let [core_exterior, core_interior]: [usize; 2] = match serde_json::from_str(core) {
        Ok(core) => core,
        Err(e) => return failed(e.to_string()),
    };
    let (exterior_face, interior_face) = wall.outer();
    let face = match (exterior, extend) {
        (false, true) => boundary_face(&wall, core_interior),
        (false, false) => Some(interior_face),
        (true, true) => boundary_face(&wall, core_exterior),
        (true, false) => Some(exterior_face),
    };
    // Into the floor is away from the wall: toward the interior (negative) on the interior side.
    let moved = face.and_then(|at| {
        if exterior {
            at.checked_add(offset)
        } else {
            at.checked_sub(offset)
        }
    });
    let Some(at) = moved else {
        return failed("The wall has no face there.".to_owned());
    };
    match wall.plan.face(at) {
        Ok(line) => json!({ "line": line }).to_string(),
        Err(e) => failed(e.message),
    }
}

/// Where the lines through `one` and `other` cross, each `[[x, y], [x, y]]` in grid steps, to the
/// nearest step (construct-slabs' `lines::crossing`): `{"at": [x, y]}`, or `{"at": null}` for
/// lines that are parallel or cannot be read.
#[wasm_bindgen]
#[must_use]
pub fn sketch_crossing(one: &str, other: &str) -> String {
    let line = |text: &str| -> Option<(Point, Point)> {
        let [[x0, y0], [x1, y1]]: [[i64; 2]; 2] = serde_json::from_str(text).ok()?;
        Some((Point { x: x0, y: y0 }, Point { x: x1, y: y1 }))
    };
    let at = line(one)
        .zip(line(other))
        .and_then(|(one, other)| crossing(one, other))
        .map(|p| [p.x, p.y]);
    json!({ "at": at }).to_string()
}

#[cfg(test)]
#[allow(
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]
mod tests {
    use super::{picked_wall_line, sketch_crossing};
    use serde_json::{Value, json};

    /// The 250 wall read in the other program: 20 exterior finish, 200 structure in the core, 30
    /// interior finish, its line at its centre, along x from 0 to 8000 mm (exterior to the right
    /// walking it: -y), in grid steps of 1/6400 mm.
    fn wall() -> String {
        let mm = |v: i64| format!("length:q0:{}", v * 6400);
        json!({
            "owner": "construct", "schema": 1, "op": "wall.layered", "op_version": 1,
            "args": {
                "start": [mm(0), mm(0)], "end": [mm(8000), mm(0)], "height": mm(3000),
                "layers": [
                    { "function": "finish1", "material": "m", "exterior": mm(125), "interior": mm(105) },
                    { "function": "structure", "material": "m", "exterior": mm(105), "interior": mm(-95) },
                    { "function": "finish2", "material": "m", "exterior": mm(-95), "interior": mm(-125) },
                ],
            },
        })
        .to_string()
    }

    fn line(answer: &str) -> Value {
        serde_json::from_str::<Value>(answer).unwrap()["line"].clone()
    }

    #[test]
    fn a_picked_wall_gives_its_interior_core_face_moved_into_the_floor() {
        let at = |y: i64| json!([[0, y * 6400], [8000 * 6400, y * 6400]]);
        // Exterior is -y (right of +x), so the interior side is +y: the core's face there is 95.
        assert_eq!(
            line(&picked_wall_line(&wall(), "[1, 2]", false, true, 0)),
            at(95)
        );
        assert_eq!(
            line(&picked_wall_line(&wall(), "[1, 2]", false, false, 0)),
            at(125)
        );
        assert_eq!(
            line(&picked_wall_line(
                &wall(),
                "[1, 2]",
                false,
                true,
                500 * 6400
            )),
            at(595)
        );
        assert_eq!(
            line(&picked_wall_line(&wall(), "[1, 2]", true, true, 0)),
            at(-105)
        );
        assert_eq!(
            line(&picked_wall_line(
                &wall(),
                "[1, 2]",
                true,
                false,
                500 * 6400
            )),
            at(-625)
        );
        let failed: Value =
            serde_json::from_str(&picked_wall_line("{}", "[1, 2]", false, true, 0)).unwrap();
        assert!(failed["failed"].is_string());
    }

    #[test]
    fn lines_cross_where_they_meet() {
        let answer: Value =
            serde_json::from_str(&sketch_crossing("[[0,5],[80,5]]", "[[95,10],[95,60]]")).unwrap();
        assert_eq!(answer, json!({ "at": [95, 5] }));
        let answer: Value =
            serde_json::from_str(&sketch_crossing("[[0,0],[10,0]]", "[[0,5],[10,5]]")).unwrap();
        assert_eq!(answer, json!({ "at": null }));
    }
}
