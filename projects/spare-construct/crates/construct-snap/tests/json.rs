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
        list[1],
        json!({ "id": "end", "name": "Endpoint", "keys": "se", "rank": 20,
                "glyph": [{ "loop": [[-6, -6], [6, -6], [6, 6], [-6, 6]] }] })
    );
    assert_eq!(
        list[3]["glyph"][0],
        json!({ "ring": { "centre": [0, 0], "radius": 7 } })
    );
    assert_eq!(list[5]["glyph"][0], json!({ "line": [[-7, -7], [7, 7]] }));
    // In the order of their ranks, close first; the keys kept for other uses listed.
    let ranks: Vec<i64> = list.iter().map(|k| k["rank"].as_i64().unwrap()).collect();
    assert!(ranks.windows(2).all(|w| w[0] < w[1]), "{ranks:?}");
    assert_eq!(list[0]["id"], json!("close"));
    assert_eq!(kinds["reserved_keys"], json!(["so", "ss"]));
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
            { "kind": "intersection", "name": "Intersection", "also": [], "point": [2000 * MM, 0],
              "class": "point", "items": [0, 1], "tracks": [], "links": [], "hovered": false },
            { "kind": "nearest", "name": "Nearest", "also": [], "point": [1990 * MM, 0],
              "class": "along", "items": [0], "tracks": [], "links": [], "hovered": false },
            { "kind": "grid", "name": "Grid", "also": [], "point": [2000 * MM, 10 * MM],
              "class": "along", "items": [1], "tracks": [], "links": [], "hovered": false }
        ] })
    );
}

#[test]
fn a_question_split_in_two_gives_the_same_answer() {
    let items = json!({ "items": [
        { "of": "element", "shape": { "segment": [[0, 0], [100, 0]] } },
        { "of": "level", "shape": { "segment": [[50, -100], [50, 1000]] } }
    ] });
    let scene = scene_json(&items.to_string()).unwrap();
    let ask = json!({
        "pointer": [52, 3], "reach": 10, "from": [50, 400],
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
    // The first point is free: the pointer itself, the increments still chosen for the page.
    let first = read(&increment_json(
        &json!({ "pointer": [1234 * MM + 1, 0], "pixel": MM }).to_string(),
    ));
    assert_eq!(
        first,
        json!({ "point": [1234 * MM + 1, 0], "length": 10 * MM, "angle": 90 * 9_000_000 })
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

fn ring(x: i64, y: i64, r: i64) -> Value {
    json!({ "ring": { "centre": [x, y], "radius": r } })
}

/// Each kind's glyph as designed, in the order of the kinds' ranks.
fn designed() -> Vec<(&'static str, Value)> {
    vec![
        ("close", json!([ring(0, 0, 7), ring(0, 0, 3)])),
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
            "apparent-intersection",
            json!([
                { "loop": [[-7, -7], [7, -7], [7, 7], [-7, 7]] },
                { "line": [[-4, -4], [4, 4]] },
                { "line": [[-4, 4], [4, -4]] }
            ]),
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
            "parallel",
            json!([{ "line": [[-7, -7], [3, 7]] }, { "line": [[-3, -7], [7, 7]] }]),
        ),
        (
            "extension",
            json!([
                { "line": [[-8, -3], [-8, 3]] },
                { "line": [[-5, 0], [-2, 0]] },
                { "line": [[1, 0], [4, 0]] },
                { "line": [[7, 0], [8, 0]] }
            ]),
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
    ]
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
    assert_eq!(glyphs, designed());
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

/// `base` with each field of `extra` set in it.
fn with(mut base: Value, extra: &Value) -> Value {
    let fields = base.as_object_mut().unwrap();
    for (key, value) in extra.as_object().unwrap() {
        fields.insert(key.clone(), value.clone());
    }
    base
}

const DEG: i64 = 9_000_000;

#[test]
fn every_sort_of_shape_is_read_with_its_way_round_and_frame() {
    let r = 1000 * MM;
    // r / sqrt(2) is 4,525,483.4 steps.
    let half = 4_525_483;
    let ask = |items: Value, pointer: [i64; 2], extra: &Value| {
        let question = json!({ "items": items, "pointer": pointer, "reach": 2 * r, "kinds": [] });
        read(&find_json(&with(question, extra).to_string()))
    };
    let points = |answer: &Value| -> Vec<Value> {
        answer["snaps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["point"].clone())
            .collect()
    };
    // A grid line drawn whole: the point of it nearest the pointer, however far along.
    let line = json!([{ "of": "grid",
        "shape": { "line": { "through": [500 * MM, 0], "direction": [0, 1] } } }]);
    let answer = ask(
        line,
        [505 * MM, 20_000 * MM],
        &json!({ "kinds": ["grid"], "reach": 10 * MM }),
    );
    assert_eq!(points(&answer), vec![json!([500 * MM, 20_000 * MM])]);
    // An arc clockwise from the top to the right: its middle at 45 degrees, not 225.
    let clockwise = json!([{ "of": "element", "shape": { "arc": { "centre": [0, 0], "radius": r,
        "start": [0, r], "end": [r, 0], "sweep": "clockwise" } } }]);
    let answer = ask(clockwise, [0, 0], &json!({ "kinds": ["middle"] }));
    assert_eq!(points(&answer), vec![json!([half, half])]);
    // An arc of a family turned 45 degrees: the quadrant of its own frame between its ends as well
    // as the view's at them.
    let turned = json!([{ "of": "element", "shape": { "arc": { "centre": [0, 0], "radius": r,
        "start": [r, 0], "end": [0, r], "frame": 45 * DEG } } }]);
    let answer = ask(turned, [half, half], &json!({ "kinds": ["quadrant"] }));
    assert_eq!(
        points(&answer),
        vec![json!([half, half]), json!([0, r]), json!([r, 0])]
    );
    // A circle in a view turned 45 degrees, and one turned in its own frame.
    let plain =
        json!([{ "of": "element", "shape": { "circle": { "centre": [0, 0], "radius": r } } }]);
    let near = json!({ "kinds": ["quadrant"], "reach": 10 * MM });
    let answer = ask(
        plain,
        [half, half],
        &with(near.clone(), &json!({ "turn": 45 * DEG })),
    );
    assert_eq!(points(&answer), vec![json!([half, half])]);
    let framed = json!([{ "of": "element",
        "shape": { "circle": { "centre": [0, 0], "radius": r, "frame": 45 * DEG } } }]);
    let answer = ask(framed, [half, half], &near);
    assert_eq!(points(&answer), vec![json!([half, half])]);
    // A way round that is not one, and a shape with two names, are refused.
    let sideways = json!([{ "of": "element", "shape": { "arc": { "centre": [0, 0], "radius": r,
        "start": [r, 0], "end": [0, r], "sweep": "sideways" } } }]);
    assert_eq!(
        ask(sideways, [0, 0], &json!({}))["failed"]["code"],
        json!("BadQuestion")
    );
    let two = json!([{ "of": "element", "shape": { "point": [0, 0], "line": { "through": [0, 0],
        "direction": [1, 0] } } }]);
    assert_eq!(
        ask(two, [0, 0], &json!({}))["failed"]["code"],
        json!("BadQuestion")
    );
}

#[test]
fn links_hovering_the_chain_and_tracks_by_turn_are_read() {
    // A wall, and a linked model's wall turned a quarter about the origin: both start there.
    let items = json!({ "items": [
        { "of": "element", "element": "w1", "shape": { "segment": [[0, 0], [1000 * MM, 0]] } },
        { "of": "element", "element": "w2", "link": { "id": "site", "turn": 90 * DEG, "by": [0, 0] },
          "shape": { "segment": [[0, 0], [1000 * MM, 0]] } }
    ] });
    let scene = scene_json(&items.to_string()).unwrap();
    let ask = |extra: &Value| {
        let question = json!({ "pointer": [5 * MM, 5 * MM], "reach": 50 * MM, "kinds": ["end"] });
        read(&ask_json(&scene, &with(question, extra).to_string()))
    };
    let first = |answer: &Value| answer["snaps"][0].clone();
    let corner = first(&ask(&json!({})));
    assert_eq!(corner["point"], json!([0, 0]));
    assert_eq!(corner["items"], json!([0, 1]));
    assert_eq!(corner["links"], json!(["site"]));
    assert_eq!(corner["hovered"], json!(false));
    // The linked wall runs up: its far end is at (0, 1) m.
    let far = first(&ask(&json!({ "pointer": [5 * MM, 995 * MM] })));
    assert_eq!(far["point"], json!([0, 1000 * MM]));
    assert_eq!(far["items"], json!([1]));
    assert_eq!(
        first(&ask(&json!({ "hovered": "w2" })))["hovered"],
        json!(true)
    );
    let off = first(&ask(&json!({ "links_off": ["site"] })));
    assert_eq!(
        (off["items"].clone(), off["links"].clone()),
        (json!([0]), json!([]))
    );
    // The chain began at the corner: close, with the end named.
    let close = first(&ask(&json!({ "first": [0, 0], "kinds": ["end", "close"] })));
    assert_eq!(
        (close["kind"].clone(), close["also"].clone()),
        (json!("close"), json!(["end"]))
    );
    // Paused on the wall, from (0, 0.3) m: the parallel line; stepped by 100 mm from there.
    let parallel = first(&ask(
        &json!({ "pointer": [1234 * MM, 310 * MM], "from": [0, 300 * MM],
        "paused": [0], "increment": 100 * MM, "kinds": ["parallel"] }),
    ));
    assert_eq!(parallel["point"], json!([1200 * MM, 300 * MM]));
    // A tracking line given by its turn; one with a turn and a direction, or neither, is refused.
    let tracked = first(&ask(&json!({ "pointer": [300 * MM, 505 * MM],
        "tracks": [{ "through": [0, 500 * MM], "turn": 0 }], "kinds": ["tracking"] })));
    assert_eq!(tracked["point"], json!([300 * MM, 500 * MM]));
    for track in [
        json!({ "through": [0, 0], "turn": 0, "direction": [1, 0] }),
        json!({ "through": [0, 0] }),
    ] {
        let answer = ask(&json!({ "tracks": [track] }));
        assert_eq!(answer["failed"]["code"], json!("BadQuestion"));
    }
}
