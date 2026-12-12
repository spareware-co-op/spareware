//! Object snaps in the browser: construct-snap's questions and answers, in JSON, as the page's snap
//! service (`app/core/snaps.js`) asks them. A view's items are read once into a [`SnapScene`] when
//! they change, and asked many times as the pointer moves; the kinds and the length and angle
//! increments are asked as they are needed. Every point and length is whole grid steps; an angle
//! is whole angle units. A question that cannot be answered gives `{"failed": {"code", "message"}}`.

use construct_snap::{Scene, ask_json, increment_json, kinds_json, scene_json};
use wasm_bindgen::prelude::wasm_bindgen;

/// The snap kinds, best rank first (`{"kinds": [{"id", "name", "keys", "rank", "glyph"}],
/// "reserved_keys", "increments", "min_pixels"}`): what the page draws and the settings list.
#[wasm_bindgen]
#[must_use]
pub fn snap_kinds() -> String {
    kinds_json()
}

/// Where the pointer goes by the length and angle increments from the last point
/// (construct-snap's `increment_json`).
#[wasm_bindgen]
#[must_use]
pub fn snap_increment(question: &str) -> String {
    increment_json(question)
}

/// A view's snap items, read once and asked many times.
#[wasm_bindgen]
pub struct SnapScene {
    scene: Result<Scene, String>,
}

#[wasm_bindgen]
impl SnapScene {
    /// The scene of `items` (`{"items": [item]}`); a scene that cannot be read answers every
    /// question with why.
    #[wasm_bindgen(constructor)]
    #[must_use]
    pub fn new(items: &str) -> SnapScene {
        SnapScene {
            scene: scene_json(items),
        }
    }

    /// The snaps within reach of the pointer, best first (construct-snap's `ask_json`).
    #[must_use]
    pub fn ask(&self, question: &str) -> String {
        match &self.scene {
            Ok(scene) => ask_json(scene, question),
            Err(why) => why.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::arithmetic_side_effects,
        reason = "test code; the rules are for the crate's own code"
    )]
    use super::*;
    use serde_json::{Value, json};

    fn read(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn the_kinds_come_as_the_crate_lists_them() {
        assert_eq!(read(&snap_kinds()), read(&kinds_json()));
        let kinds = read(&snap_kinds());
        assert!(kinds["kinds"].as_array().unwrap().len() > 1, "{kinds}");
    }

    #[test]
    fn a_scene_is_read_once_and_answers_each_pointer() {
        let a = 1000 * 6400;
        let items = json!({ "items": [
            { "of": "element", "element": "W-1", "shape": { "segment": [[0, 0], [a, 0]] } }
        ]});
        let scene = SnapScene::new(&items.to_string());
        let ask = |pointer: [i64; 2]| {
            let question = json!({ "pointer": pointer, "reach": 640, "kinds": ["end", "middle"] });
            read(&scene.ask(&question.to_string()))
        };
        let near_end = ask([a + 100, 300]);
        assert_eq!(near_end["snaps"][0]["kind"], "end");
        assert_eq!(near_end["snaps"][0]["point"], json!([a, 0]));
        let near_middle = ask([a / 2 - 200, -100]);
        assert_eq!(near_middle["snaps"][0]["kind"], "middle");
        assert_eq!(near_middle["snaps"][0]["point"], json!([a / 2, 0]));
        assert_eq!(ask([a / 2, 50 * 6400])["snaps"], json!([]));
    }

    #[test]
    fn a_scene_that_cannot_be_read_says_why_to_every_question() {
        let scene = SnapScene::new("{\"items\": [{\"of\": \"element\", \"shape\": {}}]}");
        let answer = read(&scene.ask("{\"pointer\": [0, 0], \"reach\": 1, \"kinds\": []}"));
        assert_eq!(answer["failed"]["code"], "BadQuestion");
        let bad = read(&SnapScene::new("not json").ask("{}"));
        assert_eq!(bad["failed"]["code"], "BadQuestion");
    }

    #[test]
    fn the_increments_come_as_the_crate_steps_them() {
        let question =
            json!({ "from": [0, 0], "pointer": [1234 * 6400, 3], "pixel": 6400 }).to_string();
        assert_eq!(
            read(&snap_increment(&question)),
            read(&increment_json(&question))
        );
        assert!(read(&snap_increment(&question))["point"].is_array());
    }
}
