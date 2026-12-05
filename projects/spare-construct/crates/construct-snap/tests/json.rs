//! The page's JSON: the kinds and their glyphs, a question with its items or split in two, the
//! increments, and refusals in words.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_snap::{KINDS, ask_json, find_json, increment_json, kinds_json, scene_json};
use serde_json::{Value, json};

const MM: i64 = 6_400;

fn read(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

#[test]
fn the_kinds_are_listed_with_names_keys_and_glyphs() {
    let kinds = read(&kinds_json());
    let list = kinds["kinds"].as_array().unwrap();
    assert_eq!(list.len(), KINDS.len());
    assert_eq!(
        list[0],
        json!({ "id": "end", "name": "Endpoint", "keys": "se",
                "glyph": [{ "loop": [[-6, -6], [6, -6], [6, 6], [-6, 6]] }] })
    );
    assert_eq!(
        list[2]["glyph"][0],
        json!({ "ring": { "centre": [0, 0], "radius": 7 } })
    );
    assert_eq!(list[4]["glyph"][0], json!({ "line": [[-7, -7], [7, 7]] }));
    assert_eq!(kinds["increments"]["lengths"][0], json!(MM));
    assert_eq!(kinds["increments"]["angles"][4], json!(90 * 9_000_000));
    assert_eq!(kinds["min_pixels"], json!(10));
}

#[test]
fn a_question_with_its_items_is_answered_best_first() {
    let question = json!({
        "items": [
            { "of": "element", "shape": { "segment": [[0, 0], [4000 * MM, 0]] } },
            { "of": "grid", "shape": { "segment": [[2000 * MM, -1000 * MM], [2000 * MM, 1000 * MM]] } },
            { "of": "element", "shape": { "circle": { "centre": [0, 0], "radius": 500 * MM } } },
            { "of": "element", "shape": { "arc": { "centre": [0, 0], "radius": 500 * MM,
                "start": [500 * MM, 0], "end": [0, 500 * MM] } } },
            { "of": "reference-plane", "shape": { "point": [9 * MM, 9 * MM] } }
        ],
        "pointer": [1990 * MM, 10 * MM],
        "reach": 50 * MM,
        "kinds": ["intersection", "nearest", "grid"]
    });
    let answer = read(&find_json(&question.to_string()));
    assert_eq!(
        answer,
        json!({ "snaps": [
            { "kind": "intersection", "name": "Intersection", "point": [2000 * MM, 0],
              "class": "point", "items": [0, 1], "tracks": [] },
            { "kind": "nearest", "name": "Nearest", "point": [1990 * MM, 0],
              "class": "along", "items": [0], "tracks": [] },
            { "kind": "grid", "name": "Grid", "point": [2000 * MM, 10 * MM],
              "class": "along", "items": [1], "tracks": [] }
        ] })
    );
}

#[test]
fn a_question_split_in_two_gives_the_same_answer() {
    let items = json!({ "items": [
        { "of": "element", "shape": { "segment": [[0, 0], [100, 0]] } },
        { "of": "level", "shape": { "segment": [[50, -100], [50, 100]] } }
    ] });
    let scene = scene_json(&items.to_string()).unwrap();
    let ask = json!({
        "pointer": [52, 3], "reach": 10, "from": [50, 40],
        "tracks": [{ "through": [0, 3], "direction": [1, 0] }],
        "kinds": ["perpendicular", "tracking", "end"]
    });
    let split = read(&ask_json(&scene, &ask.to_string()));
    let mut whole = ask.clone();
    whole["items"] = items["items"].clone();
    assert_eq!(split, read(&find_json(&whole.to_string())));
    // Where the tracking line crosses the level (2 away), the foot on the wall (3.6 away), and the
    // pointer on the tracking line; the level's own foot is the point drawn from and left out.
    let found: Vec<(Value, Value)> = split["snaps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["kind"].clone(), s["point"].clone()))
        .collect();
    assert_eq!(
        found,
        vec![
            (json!("tracking"), json!([50, 3])),
            (json!("perpendicular"), json!([50, 0])),
            (json!("tracking"), json!([52, 3])),
        ]
    );
}

#[test]
fn unknown_fields_and_bad_items_are_refused_in_words() {
    let bad = read(&find_json(
        r#"{"items": [], "pointer": [0, 0], "reach": 1, "kinds": [], "colour": 1}"#,
    ));
    assert_eq!(bad["failed"]["code"], json!("BadQuestion"));
    let bad = read(&find_json("not json"));
    assert_eq!(bad["failed"]["code"], json!("BadQuestion"));
    let shape = read(&find_json(
        r#"{"items": [{"of": "element", "shape": {"segment": [[0, 0], [0, 0]]}}],
            "pointer": [0, 0], "reach": 1, "kinds": []}"#,
    ));
    assert_eq!(
        shape,
        json!({ "failed": { "code": "ZeroLength", "message": "a line's two points are one point" } })
    );
    let arc = read(&find_json(
        r#"{"items": [{"of": "element", "shape": {"arc": {"centre": [0, 0], "radius": 10,
            "start": [10, 0], "end": [0, 10], "turn": "left"}}}],
            "pointer": [0, 0], "reach": 1, "kinds": []}"#,
    ));
    assert_eq!(arc["failed"]["code"], json!("BadQuestion"));
    let kind = read(&find_json(
        r#"{"items": [], "pointer": [0, 0], "reach": 1, "kinds": ["corner"]}"#,
    ));
    assert_eq!(kind["failed"]["code"], json!("UnknownKind"));
    let track = read(&find_json(
        r#"{"items": [], "pointer": [0, 0], "reach": 1, "kinds": [],
            "tracks": [{"through": [0, 0], "direction": [0, 0]}]}"#,
    ));
    assert_eq!(track["failed"]["code"], json!("ZeroLength"));
    let reach = read(&find_json(
        r#"{"items": [], "pointer": [0, 0], "reach": 0, "kinds": []}"#,
    ));
    assert_eq!(reach["failed"]["code"], json!("NoReach"));
    let circle = read(&find_json(
        r#"{"items": [{"of": "grid", "shape": {"circle": {"centre": [0, 0], "radius": 0}}}],
            "pointer": [0, 0], "reach": 1, "kinds": []}"#,
    ));
    assert_eq!(circle["failed"]["code"], json!("NoRadius"));
    let point = read(&find_json(
        r#"{"items": [{"of": "element", "shape": {"point": [0, 2199023255552]}}],
            "pointer": [0, 0], "reach": 1, "kinds": []}"#,
    ));
    assert_eq!(point["failed"]["code"], json!("OutOfRange"));
    assert!(
        scene_json(r#"{"items": [], "extra": 1}"#)
            .unwrap_err()
            .contains("BadQuestion")
    );
    assert!(
        scene_json(r#"{"items": [{"of": "grid", "shape": {"segment": [[1, 1], [1, 1]]}}]}"#)
            .unwrap_err()
            .contains("ZeroLength")
    );
    let scene = scene_json(r#"{"items": []}"#).unwrap();
    let ask = read(&ask_json(&scene, r#"{"pointer": [0, 0], "reach": 1}"#));
    assert_eq!(ask["failed"]["code"], json!("BadQuestion"));
    let ask = read(&ask_json(
        &scene,
        r#"{"pointer": [0, 0], "reach": 1, "kinds": ["x"]}"#,
    ));
    assert_eq!(ask["failed"]["code"], json!("UnknownKind"));
    let ask = read(&ask_json(
        &scene,
        r#"{"pointer": [0, 0], "reach": 1, "kinds": [], "tracks": [{"through": [0, 0], "direction": [0, 0]}]}"#,
    ));
    assert_eq!(ask["failed"]["code"], json!("ZeroLength"));
    let ask = read(&ask_json(
        &scene,
        r#"{"pointer": [0, 0], "reach": 1, "kinds": []}"#,
    ));
    assert_eq!(ask, json!({ "snaps": [] }));
}

#[test]
fn the_increments_are_chosen_and_applied() {
    let first = read(&increment_json(
        &json!({ "pointer": [1234 * MM, 0], "pixel": MM }).to_string(),
    ));
    assert_eq!(
        first,
        json!({ "point": [1230 * MM, 0], "length": 10 * MM, "angle": 90 * 9_000_000 })
    );
    let from = read(&increment_json(
        &json!({ "from": [0, 0], "pointer": [0, 1234 * MM], "pixel": MM,
                 "increments": { "lengths": [100 * MM], "angles": [90 * 9_000_000] } })
        .to_string(),
    ));
    assert_eq!(
        from,
        json!({ "point": [0, 1200 * MM], "length": 100 * MM, "angle": 90 * 9_000_000 })
    );
    let none = read(&increment_json(
        &json!({ "from": [0, 0], "pointer": [1, 0], "pixel": MM }).to_string(),
    ));
    assert_eq!(none["point"], Value::Null);
    let bad = read(&increment_json(
        &json!({ "pointer": [0, 0], "pixel": MM, "increments": { "lengths": [], "angles": [1] } })
            .to_string(),
    ));
    assert_eq!(bad["failed"]["code"], json!("Increments"));
    let bad = read(&increment_json(
        &json!({ "pointer": [0, 0], "pixel": 0 }).to_string(),
    ));
    assert_eq!(bad["failed"]["code"], json!("NoReach"));
    let bad = read(&increment_json(r#"{"pointer": [0, 0]}"#));
    assert_eq!(bad["failed"]["code"], json!("BadQuestion"));
}

#[test]
fn every_kind_s_glyph_is_drawn_as_designed_within_its_box() {
    let kinds = read(&kinds_json());
    let glyphs: Vec<(&str, Value)> = kinds["kinds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| (k["id"].as_str().unwrap(), k["glyph"].clone()))
        .collect();
    let ring = |x: i64, y: i64, r: i64| json!({ "ring": { "centre": [x, y], "radius": r } });
    let want = vec![
        (
            "end",
            json!([{ "loop": [[-6, -6], [6, -6], [6, 6], [-6, 6]] }]),
        ),
        ("middle", json!([{ "loop": [[-7, -5], [7, -5], [0, 7]] }])),
        (
            "centre",
            json!([ring(0, 0, 7), { "line": [[-2, 0], [2, 0]] }, { "line": [[0, -2], [0, 2]] }]),
        ),
        (
            "quadrant",
            json!([{ "loop": [[0, -8], [8, 0], [0, 8], [-8, 0]] }]),
        ),
        (
            "intersection",
            json!([{ "line": [[-7, -7], [7, 7]] }, { "line": [[-7, 7], [7, -7]] }]),
        ),
        (
            "perpendicular",
            json!([
                { "line": [[-7, -6], [7, -6]] },
                { "line": [[0, -6], [0, 7]] },
                { "line": [[0, -2], [4, -2], [4, -6]] }
            ]),
        ),
        (
            "tangent",
            json!([ring(0, -2, 5), { "line": [[-8, 3], [8, 3]] }]),
        ),
        (
            "point",
            json!([{ "line": [[-5, -5], [5, 5]] }, { "line": [[-5, 5], [5, -5]] }, ring(0, 0, 7)]),
        ),
        (
            "tracking",
            json!([{ "line": [[-7, 0], [7, 0]] }, { "line": [[0, -7], [0, 7]] }]),
        ),
        (
            "nearest",
            json!([{ "loop": [[-7, 7], [7, 7], [-7, -7], [7, -7]] }]),
        ),
        (
            "grid",
            json!([ring(0, 4, 4), { "line": [[0, 0], [0, -8]] }]),
        ),
        (
            "level",
            json!([{ "line": [[-8, 0], [8, 0]] }, { "loop": [[-3, 0], [3, 0], [0, 5]] }]),
        ),
        (
            "reference-plane",
            json!([
                { "line": [[-8, -8], [-3, -3]] },
                { "line": [[-1, -1], [1, 1]] },
                { "line": [[3, 3], [8, 8]] }
            ]),
        ),
    ];
    assert_eq!(glyphs, want);
    // Every stroke within the box from -8 to 8: a line of two points or more, a loop of three.
    for (id, glyph) in &glyphs {
        for stroke in glyph.as_array().unwrap() {
            let inside = |v: &Value| (-8..=8).contains(&v.as_i64().unwrap());
            if let Some(ring) = stroke.get("ring") {
                let r = ring["radius"].as_i64().unwrap();
                for c in ring["centre"].as_array().unwrap() {
                    let c = c.as_i64().unwrap();
                    assert!(r > 0 && c - r >= -8 && c + r <= 8, "{id}");
                }
                continue;
            }
            let (points, least) = match (stroke.get("line"), stroke.get("loop")) {
                (Some(line), None) => (line, 2),
                (None, Some(outline)) => (outline, 3),
                _ => panic!("{id}: {stroke}"),
            };
            let points = points.as_array().unwrap();
            assert!(points.len() >= least, "{id}");
            assert!(
                points
                    .iter()
                    .flat_map(|p| p.as_array().unwrap())
                    .all(inside),
                "{id}"
            );
        }
    }
}
