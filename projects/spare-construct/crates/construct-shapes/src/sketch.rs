//! Sketch mode's loose lines checked in the browser (piece A244): the same
//! `construct_slabs::lines::loops` the floor commands run, so the page highlights exactly the lines
//! the server's refusal is about.

use construct_slabs::Point;
use construct_slabs::lines::{SketchLine, loops};
use kit_core::Id;
use serde::Deserialize;
use serde_json::json;
use wasm_bindgen::prelude::wasm_bindgen;

/// One line as the page holds it: its ID and its ends in grid steps.
#[derive(Deserialize)]
struct Line {
    id: String,
    from: [i64; 2],
    to: [i64; 2],
}

/// Whether sketch mode's lines make an outline, as the floor commands decide it: `lines` is a JSON
/// list of `{"id", "from": [x, y], "to": [x, y]}` in grid steps. The answer is `{"loops": n}` (the
/// outer loop and its holes), or `{"fault": "<the other program's words>", "lines": [IDs]}` with the
/// lines to highlight, or `{"fault": "<why>", "lines": []}` for lines that cannot be read.
#[wasm_bindgen]
#[must_use]
pub fn sketch_loops(lines: &str) -> String {
    let unreadable = |why: String| json!({ "fault": why, "lines": [] }).to_string();
    let sent: Vec<Line> = match serde_json::from_str(lines) {
        Ok(sent) => sent,
        Err(e) => return unreadable(e.to_string()),
    };
    let mut sketch = Vec::with_capacity(sent.len());
    for line in sent {
        let id = match Id::parse(&line.id) {
            Ok(id) => id,
            Err(e) => return unreadable(format!("Line {:?}: {e}", line.id)),
        };
        let [fx, fy] = line.from;
        let [tx, ty] = line.to;
        sketch.push(SketchLine {
            id,
            from: Point { x: fx, y: fy },
            to: Point { x: tx, y: ty },
        });
    }
    match loops(&sketch) {
        Ok((_, holes)) => json!({ "loops": holes.len().saturating_add(1) }).to_string(),
        Err(fault) => {
            let ids: Vec<String> = fault.lines().iter().map(ToString::to_string).collect();
            json!({ "fault": fault.to_string(), "lines": ids }).to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::sketch_loops;
    use serde_json::{Value, json};

    fn asked(lines: &Value) -> Value {
        serde_json::from_str(&sketch_loops(&lines.to_string())).unwrap()
    }

    #[test]
    fn lines_answer_as_the_floor_commands_decide() {
        let square = json!([
            { "id": "a", "from": [0, 0], "to": [10, 0] },
            { "id": "b", "from": [10, 10], "to": [10, 0] },
            { "id": "c", "from": [10, 10], "to": [0, 10] },
            { "id": "d", "from": [0, 0], "to": [0, 10] },
        ]);
        assert_eq!(asked(&square), json!({ "loops": 1 }));
        let open = json!([
            { "id": "a", "from": [0, 0], "to": [10, 0] },
            { "id": "b", "from": [10, 10], "to": [10, 0] },
        ]);
        assert_eq!(
            asked(&open),
            json!({ "fault": "Lines must be in closed loops. The highlighted lines are open on one end.",
                    "lines": ["a", "b"] })
        );
        assert_eq!(asked(&json!([]))["fault"], "Sketch is empty.");
        assert_eq!(asked(&json!({ "not": "lines" }))["lines"], json!([]));
    }
}
