//! Line's Offset in sketch mode (piece A248; construct-standard 04-floors-ceilings-roofs, F, read
//! from the other program's 2027 on 12 Dec 2026): with Offset set, each line drawn lies that far to
//! the left of the way it was drawn as seen on screen (a square drawn clockwise with Offset 500 came
//! out 500 larger all round, drawn anticlockwise 500 smaller), and Space flips it. In the grid's
//! terms, its y running down the screen, that is the side [`Plan::face`] calls the line's right, so
//! the line is the kernel's exact face of a wall's line and lies on the same grid steps as one.

use construct_regen::wall_plan::Plan;
use serde_json::json;
use wasm_bindgen::prelude::wasm_bindgen;

/// The line `line` (`[[x, y], [x, y]]` in grid steps) moved `offset` steps to its right in the
/// grid's terms, to the left of the way it was drawn on screen (the other side for a negative
/// offset), each end to the nearest step:
/// `{"line": [[x, y], [x, y]]}`, or `{"line": null}` for a line with no length, one that cannot
/// be read, or one moved beyond the grid.
#[wasm_bindgen]
#[must_use]
pub fn sketch_offset_line(line: &str, offset: i64) -> String {
    let moved = serde_json::from_str::<[[i64; 2]; 2]>(line)
        .ok()
        .and_then(|[start, end]| Plan::new(start, end).ok())
        .and_then(|plan| plan.face(offset).ok());
    json!({ "line": moved }).to_string()
}

#[cfg(test)]
mod tests {
    use super::sketch_offset_line;
    use serde_json::{Value, json};

    fn moved(line: &Value, offset: i64) -> Value {
        let answer: Value =
            serde_json::from_str(&sketch_offset_line(&line.to_string(), offset)).unwrap();
        answer["line"].clone()
    }

    /// The other program's readings, on screen (y down): drawn along +x, Offset 500 (in steps of
    /// 1/6400 mm) moves the line 500 up the screen, -y; drawn up the screen (-y), toward -x; a
    /// negative offset the other way.
    #[test]
    fn a_line_moves_to_its_left_by_its_offset() {
        let mm = |v: i64| v * 6400;
        let along_x = json!([[0, 0], [mm(2000), 0]]);
        assert_eq!(
            moved(&along_x, mm(500)),
            json!([[0, -mm(500)], [mm(2000), -mm(500)]])
        );
        assert_eq!(
            moved(&along_x, -mm(500)),
            json!([[0, mm(500)], [mm(2000), mm(500)]])
        );
        assert_eq!(moved(&along_x, 0), json!([[0, 0], [mm(2000), 0]]));
        let down = json!([[0, mm(2000)], [0, 0]]);
        assert_eq!(
            moved(&down, mm(500)),
            json!([[-mm(500), mm(2000)], [-mm(500), 0]])
        );
    }

    /// A slanted line moves square to itself, each end to the nearest step: a 3-4-5 line moved 5
    /// steps lands exactly 3 and 4 steps across.
    #[test]
    fn a_slanted_line_moves_square_to_itself() {
        assert_eq!(
            moved(&json!([[0, 0], [400, 300]]), 5),
            json!([[3, -4], [403, 296]])
        );
    }

    /// No line for a line with no length, for words that are not a line, or beyond the grid.
    #[test]
    fn no_line_for_what_is_not_one() {
        assert_eq!(moved(&json!([[5, 5], [5, 5]]), 10), Value::Null);
        assert_eq!(moved(&json!("a line"), 10), Value::Null);
        assert_eq!(moved(&json!([[0, 0], [10, 0]]), i64::MIN), Value::Null);
        assert_eq!(moved(&json!([[0, 0], [10, 0]]), i64::MAX), Value::Null);
    }
}
