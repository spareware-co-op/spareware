//! Stacked walls (piece A127, note CON-A4-F2-P3-stacked-walls): a wall 4000 mm long along x and
//! 3000 mm high, of two parts: a 300 mm block base 900 mm high (one layer about the line) and a
//! 115 mm framed wall above it taking the rest, 2100 mm (12.5 mm, 90 mm and 12.5 mm about the
//! line). Every number is worked out by hand in the comments. Read as the builders read it and
//! drawn on the stand-in; the kernel suite (`kernel_suite::stacked`) builds it on an engine.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests; the rules are for the crate's own code"
)]

use construct_model::geometry::{Display, Geometry, Recipe};
use construct_params::{Length, Value};
use construct_regen::stack::{self, Stacked};
use construct_regen::stand_in::Boxes;
use construct_regen::wall_plan;
use serde_json::{Value as Json, json};
use std::collections::BTreeSet;

const MM: i64 = 6_400;

fn q0(steps: i64) -> String {
    Value::Length(Length::from_steps(steps)).stored()
}

fn point(x: i64, y: i64) -> Json {
    json!([q0(x * MM), q0(y * MM)])
}

fn layer(function: &str, material: &str, exterior: i64, interior: i64) -> Json {
    json!({ "function": function, "material": material, "exterior": q0(exterior), "interior": q0(interior) })
}

/// The block base: 300 mm about the line.
fn block() -> Json {
    json!([layer("structure", "block", 150 * MM, -150 * MM)])
}

/// The framed wall: 12.5 mm, 90 mm and 12.5 mm about the line (57.5 mm each side).
fn framed() -> Json {
    json!([
        layer("finish", "board", 368_000, 288_000),
        layer("structure", "timber", 288_000, -288_000),
        layer("finish", "board", -288_000, -368_000),
    ])
}

fn parts(base: Json) -> Json {
    let mut listed = json!([
        { "type": "block-300", "layers": block() },
        { "type": "framed-115", "height": "rest", "layers": framed() },
    ]);
    listed[0]["height"] = base;
    listed
}

/// The stacked wall, `height` high, its parts `parts`.
fn stacked(height: i64, parts: Json) -> Recipe {
    let mut args = json!({
        "start": point(0, 0),
        "end": point(4000, 0),
        "height": q0(height),
    });
    args["parts"] = parts;
    Recipe::construct(stack::OP, serde_json::from_value(args).unwrap())
}

fn wall() -> Recipe {
    stacked(3000 * MM, parts(json!(q0(900 * MM))))
}

fn refusal(recipe: &Recipe) -> (String, String) {
    let e = Stacked::of(recipe).unwrap_err();
    (e.code, e.message)
}

#[test]
fn each_part_stands_in_its_band_as_the_layered_wall_it_is() {
    let wall = Stacked::of(&wall()).unwrap();
    assert_eq!(wall.height, 3000 * MM);
    assert_eq!(wall.parts.len(), 2);
    let (base, above) = (&wall.parts[0], &wall.parts[1]);
    assert_eq!((base.wall_type.as_str(), base.base), ("block-300", 0));
    assert_eq!((base.wall.height, base.top()), (900 * MM, 900 * MM));
    // The rest: 3000 - 900 = 2100 mm, from 900 mm up.
    assert_eq!(
        (above.wall_type.as_str(), above.base),
        ("framed-115", 900 * MM)
    );
    assert_eq!((above.wall.height, above.top()), (2100 * MM, 3000 * MM));
    // Each part is a layered wall on the stacked wall's line, with its own layers.
    for part in &wall.parts {
        assert!(wall_plan::is_layered(&part.recipe));
        assert_eq!(part.wall.plan, wall.plan);
        assert_eq!(part.recipe.args["start"], point(0, 0));
        assert_eq!(part.recipe.args["end"], point(4000, 0));
    }
    assert_eq!(base.wall.layers.len(), 1);
    assert_eq!(above.wall.layers.len(), 3);
    assert_eq!(above.recipe.args["height"], json!(q0(2100 * MM)));
    // Each part's own layers, from the exterior.
    let materials = |part: &stack::StackedPart| -> Vec<String> {
        part.wall
            .layers
            .iter()
            .map(|l| l.material.clone())
            .collect()
    };
    assert_eq!(materials(base), ["block"]);
    assert_eq!(materials(above), ["board", "timber", "board"]);
    // The faces that bound every part: the block's, the thicker.
    assert_eq!(wall.outer(), (150 * MM, -150 * MM));
}

#[test]
fn the_outer_faces_are_the_farthest_of_any_part_on_either_side() {
    // A framed part standing 100 mm proud outside and a block part 100 mm in: the strip that
    // holds both runs from the framed part's exterior to the block's interior.
    let parts = json!([
        { "type": "block-300", "height": q0(900 * MM),
          "layers": [layer("structure", "block", 50 * MM, -250 * MM)] },
        { "type": "framed-115", "height": "rest",
          "layers": [layer("structure", "timber", 160 * MM, 45 * MM)] },
    ]);
    let wall = Stacked::of(&stacked(3000 * MM, parts)).unwrap();
    assert_eq!(wall.outer(), (160 * MM, -250 * MM));
    // Flipped, every offset negated: still the farthest each way.
    let flipped = json!([
        { "type": "block-300", "height": q0(900 * MM),
          "layers": [layer("structure", "block", -50 * MM, 250 * MM)] },
        { "type": "framed-115", "height": "rest",
          "layers": [layer("structure", "timber", -160 * MM, -45 * MM)] },
    ]);
    let flipped = Stacked::of(&stacked(3000 * MM, flipped)).unwrap();
    assert_eq!(flipped.outer(), (-160 * MM, 250 * MM));
    // A part with no thickness between its faces, 300 mm out on the exterior side (the reader
    // never gives one: a layered wall refuses it, so it is set by hand): it bounds the strip where
    // it stands and does not turn it, whichever way the wall runs.
    let with_flat = |wall: &Stacked, at: i64| {
        let mut flat = wall.parts[1].clone();
        flat.wall.layers[0].exterior = at;
        flat.wall.layers[0].interior = at;
        let mut out = wall.clone();
        out.parts.push(flat);
        out
    };
    assert_eq!(with_flat(&wall, 300 * MM).outer(), (300 * MM, -250 * MM));
    assert_eq!(
        with_flat(&flipped, -300 * MM).outer(),
        (-300 * MM, 250 * MM)
    );
}

#[test]
fn an_element_is_seated_in_the_part_its_height_falls_in() {
    let wall = Stacked::of(&wall()).unwrap();
    assert_eq!(wall.part_at(-1), 0);
    assert_eq!(wall.part_at(0), 0);
    assert_eq!(wall.part_at(900 * MM - 1), 0);
    assert_eq!(wall.part_at(900 * MM), 1);
    assert_eq!(wall.part_at(3000 * MM), 1);
    assert_eq!(wall.part_at(i64::MAX), 1);
    // The part it is seated in, standing the whole wall's height.
    let low = wall.host(0).unwrap();
    assert_eq!((low.height, low.layers.len()), (3000 * MM, 1));
    let high = wall.host(1200 * MM).unwrap();
    assert_eq!((high.height, high.layers.len()), (3000 * MM, 3));
    assert_eq!(high.layers, wall.parts[1].wall.layers);
}

#[test]
fn the_middle_part_takes_the_rest_between_fixed_parts() {
    let parts = json!([
        { "type": "block-300", "height": q0(600 * MM), "layers": block() },
        { "type": "framed-115", "height": "rest", "layers": framed() },
        { "type": "block-300", "height": q0(300 * MM), "layers": block() },
    ]);
    let wall = Stacked::of(&stacked(2700 * MM, parts)).unwrap();
    let bands: Vec<(i64, i64)> = wall.parts.iter().map(|p| (p.base, p.top())).collect();
    // 600 mm, then 2700 - 900 = 1800 mm, then 300 mm on top.
    assert_eq!(
        bands,
        [(0, 600 * MM), (600 * MM, 2400 * MM), (2400 * MM, 2700 * MM)]
    );
}

#[test]
fn a_wall_no_taller_than_its_fixed_parts_is_refused() {
    let (code, message) = refusal(&stacked(900 * MM, parts(json!(q0(900 * MM)))));
    assert_eq!(code, "StackTooLow");
    assert_eq!(
        message,
        "the wall is 900 mm tall and its fixed parts add up to 900 mm: it must be taller, so that \
         the part that takes the rest has a height"
    );
    // One step taller is enough to read; the kernel refuses a part within the engine's tolerance
    // (`PartTooThin`, tests/kernel.rs).
    let wall = Stacked::of(&stacked(900 * MM + 1, parts(json!(q0(900 * MM))))).unwrap();
    assert_eq!(wall.parts[1].wall.height, 1);
}

#[test]
fn parts_not_read_or_not_a_stack_say_why() {
    let (code, _) = refusal(&stacked(3000 * MM, stack::stack_arg()));
    assert_eq!(code, "Unfilled");
    let mut missing = wall();
    missing.args.remove(stack::PARTS);
    assert_eq!(refusal(&missing).0, "MissingArgument");
    let (code, message) = refusal(&stacked(3000 * MM, json!("parts")));
    assert_eq!(
        (code.as_str(), message.as_str()),
        (
            "MissingArgument",
            "parts must list the stacked wall's parts"
        )
    );
    let no_type = json!([
        { "type": "block-300", "height": q0(900 * MM), "layers": block() },
        { "height": "rest", "layers": framed() },
    ]);
    assert_eq!(
        refusal(&stacked(3000 * MM, no_type)),
        (
            "MissingArgument".to_owned(),
            "part 1 names no type".to_owned()
        )
    );
    let bad_id = json!([
        { "type": "Block 300", "height": q0(900 * MM), "layers": block() },
        { "type": "framed-115", "height": "rest", "layers": framed() },
    ]);
    assert_eq!(
        refusal(&stacked(3000 * MM, bad_id)).1,
        "part 0 names no type"
    );
    let bad_height = json!([
        { "type": "block-300", "height": "900", "layers": block() },
        { "type": "framed-115", "height": "rest", "layers": framed() },
    ]);
    let (code, message) = refusal(&stacked(3000 * MM, bad_height));
    assert_eq!(code, "MissingArgument");
    assert!(message.contains("part 0's height"), "{message}");
    // construct-walls' own refusals, in its words.
    let one = json!([{ "type": "block-300", "height": "rest", "layers": block() }]);
    assert_eq!(
        refusal(&stacked(3000 * MM, one)),
        (
            "BadStack".to_owned(),
            "a stacked wall type needs at least two parts, and it has 1".to_owned()
        )
    );
    let (code, message) = refusal(&stacked(3000 * MM, parts(json!("rest"))));
    assert_eq!(code, "BadStack");
    assert_eq!(
        message,
        "parts 0 and 1 both take the rest of the wall's height: one part may"
    );
    // A part's layered wall's own refusal, the part named in front.
    let flat = json!([
        { "type": "block-300", "height": q0(900 * MM), "layers": block() },
        { "type": "framed-115", "height": "rest", "layers": [] },
    ]);
    assert_eq!(
        refusal(&stacked(3000 * MM, flat)),
        (
            "BadLayers".to_owned(),
            "part 1: a wall has at least one layer".to_owned()
        )
    );
}

#[test]
fn a_stacked_recipe_is_told_by_its_operation_and_its_parts_argument() {
    assert!(stack::is_stacked(&wall()));
    let mut other = wall();
    other.op = "wall.layered".to_owned();
    assert!(!stack::is_stacked(&other));
    let mut foreign = wall();
    foreign.owner = "someone".to_owned();
    assert!(!stack::is_stacked(&foreign));
    assert_eq!(stack::stack_arg(), json!({ "wall": "stack" }));
    assert!(stack::reads_stack(&stacked(3000 * MM, stack::stack_arg())));
    assert!(!stack::reads_stack(&wall()));
    assert!(!stack::reads_stack(&stacked(
        3000 * MM,
        json!({ "wall": "stack", "also": 1 })
    )));
    assert!(!stack::reads_stack(&stacked(
        3000 * MM,
        json!({ "wall": "type" })
    )));
}

#[test]
fn the_stand_in_draws_each_part_in_its_band() {
    let built = Boxes.build(&wall()).unwrap();
    assert_eq!(built.bounds.min, [0, -150, 0]);
    assert_eq!(built.bounds.max, [4000, 150, 3000]);
    assert_eq!(built.displays.len(), 2);
    for display in &built.displays {
        // Every band is on a millimetre, but the framed part's faces, 57.5 mm from the line, are
        // drawn at 58 mm: its layered wall strays by 1 mm, and so the stack does.
        assert_eq!(display.deviation, 1);
        // The outline holds every part: the block's 300 mm.
        let xs: BTreeSet<i64> = display.outline.iter().map(|p| p[0]).collect();
        let ys: BTreeSet<i64> = display.outline.iter().map(|p| p[1]).collect();
        assert_eq!(xs, BTreeSet::from([0, 4000]));
        assert_eq!(ys, BTreeSet::from([-150, 150]));
        let materials: Vec<&str> = display.parts.iter().map(|p| p.material.as_str()).collect();
        assert_eq!(materials, ["block", "board", "timber", "board"]);
        // Each layer's prism stands in its part's band: the block from 0 to 900 mm, the framed
        // layers from 900 to 3000 mm.
        let positions = &display.mesh.positions;
        let mut first = 0;
        for (part, (foot, head)) in
            display
                .parts
                .iter()
                .zip([(0, 900), (900, 3000), (900, 3000), (900, 3000)])
        {
            assert_eq!(part.triangles[0], first);
            first += part.triangles[1];
            let from = part.triangles[0] as usize * 3;
            let to = from + part.triangles[1] as usize * 3;
            let heights: BTreeSet<i64> = display.mesh.indices[from..to]
                .iter()
                .map(|&i| positions[i as usize * 3 + 2])
                .collect();
            assert_eq!(heights, BTreeSet::from([foot, head]), "{}", part.material);
        }
    }
    // The same wall gives the same bytes; another band gives others.
    assert_eq!(Boxes.build(&wall()).unwrap(), built);
    let other = Boxes
        .build(&stacked(3000 * MM, parts(json!(q0(1200 * MM)))))
        .unwrap();
    assert_ne!(other.body, built.body);
    assert_eq!(
        construct_regen::stand_in::names(&wall()).unwrap(),
        built.names,
        "named as a box is"
    );
}

/// Two block parts, 300 mm and 200 mm about the line, every face on a millimetre, the lower one
/// `base` steps high: only a band can be off a millimetre.
fn blocks(base: i64) -> Json {
    json!([
        { "type": "block-300", "height": q0(base), "layers": block() },
        { "type": "block-200", "height": "rest",
          "layers": [layer("structure", "block", 100 * MM, -100 * MM)] },
    ])
}

fn deviations(recipe: &Recipe) -> Vec<i64> {
    let built = Boxes.build(recipe).unwrap();
    built.displays.iter().map(|d| d.deviation).collect()
}

#[test]
fn a_band_off_the_millimetre_is_drawn_to_the_nearest_and_says_so() {
    // Every face and band on a millimetre: the displays are the wall exactly.
    assert_eq!(deviations(&stacked(3000 * MM, blocks(900 * MM))), [0, 0]);
    // A base 900.5 mm high: its top and the part above's foot are drawn at 901 mm (half up),
    // and the displays stray by 1 mm.
    let off = stacked(3000 * MM, blocks(900 * MM + MM / 2));
    let built = Boxes.build(&off).unwrap();
    let heights: BTreeSet<i64> = built.displays[0]
        .mesh
        .positions
        .chunks(3)
        .map(|p| p[2])
        .collect();
    assert_eq!(heights, BTreeSet::from([0, 901, 3000]));
    assert_eq!(deviations(&off), [1, 1]);
    // A wall whose top is off the millimetre is bounded at the millimetre above it.
    let built = Boxes
        .build(&stacked(3000 * MM + 1, parts(json!(q0(900 * MM)))))
        .unwrap();
    assert_eq!(built.bounds.max[2], 3001);
    // A refused wall builds nothing, with the reader's reason.
    let e = Boxes
        .build(&stacked(900 * MM, parts(json!(q0(900 * MM)))))
        .unwrap_err();
    assert_eq!(e.code, "StackTooLow");
    assert_eq!(
        construct_regen::stand_in::names(&stacked(900 * MM, parts(json!(q0(900 * MM)))))
            .unwrap_err()
            .code,
        "StackTooLow"
    );
}

/// Six times the volume the triangles `first` to `first + count` of a display enclose: the sum of
/// each triangle's triple product of its corners, which is positive where the surface faces
/// outward and negative where it is turned inside out.
fn six_volumes(display: &Display, first: u32, count: u32) -> i128 {
    let at = |index: u32| -> [i128; 3] {
        let from = index as usize * 3;
        let corner = &display.mesh.positions[from..from + 3];
        [corner[0], corner[1], corner[2]].map(i128::from)
    };
    let (from, to) = (first as usize * 3, (first + count) as usize * 3);
    display.mesh.indices[from..to]
        .chunks(3)
        .map(|triangle| {
            let [a, b, c] = [at(triangle[0]), at(triangle[1]), at(triangle[2])];
            a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0])
        })
        .sum()
}

/// Each drawn part's six volumes, in the order its display lists them.
fn drawn_volumes(display: &Display) -> Vec<i128> {
    display
        .parts
        .iter()
        .map(|part| six_volumes(display, part.triangles[0], part.triangles[1]))
        .collect()
}

#[test]
fn each_part_is_drawn_right_way_up_from_its_base_to_its_top() {
    // The 300 mm block 900 mm high, then the 200 mm block 2100 mm high, both 4000 mm long.
    let wall = stacked(3000 * MM, blocks(900 * MM));
    let built = Boxes.build(&wall).unwrap();
    let expected: [i128; 2] = [300 * 4000 * 900, 200 * 4000 * 2100];
    // Each part's layers, built alone as the layered wall it is, enclose the same: the stack
    // moves a part up and never turns it over.
    let alone: Vec<Vec<i128>> = Stacked::of(&wall)
        .unwrap()
        .parts
        .iter()
        .map(|part| drawn_volumes(&Boxes.build(&part.recipe).unwrap().displays[0]))
        .collect();
    let alone: Vec<i128> = alone.concat();
    assert_eq!(
        alone.iter().map(|v| v.abs()).collect::<Vec<_>>(),
        expected.map(|v| 6 * v)
    );
    for display in &built.displays {
        assert_eq!(drawn_volumes(display), alone);
    }
}

#[test]
fn whatever_is_off_the_millimetre_the_displays_say_so() {
    // The deviation of a stacked wall is the largest of its parts' (each a layered wall that
    // counts what it rounds): a band, the wall's top, a line's end or a face, off the millimetre
    // by itself, is drawn at the nearest and says 1 mm.
    let half = MM / 2;
    let off_base = stacked(3000 * MM, blocks(900 * MM + half));
    // A wall 1 step above 3000 mm: the part that takes the rest ends there.
    let off_top = stacked(3000 * MM + 1, blocks(900 * MM));
    let mut off_end = stacked(3000 * MM, blocks(900 * MM));
    off_end
        .args
        .insert("end".to_owned(), json!([q0(4000 * MM + half), q0(0)]));
    let faces = json!([
        { "type": "block-300", "height": q0(900 * MM),
          "layers": [layer("structure", "block", 150 * MM + half, -150 * MM)] },
        { "type": "block-200", "height": "rest",
          "layers": [layer("structure", "block", 100 * MM, -100 * MM)] },
    ]);
    let off_face = stacked(3000 * MM, faces);
    for (what, wall) in [
        ("a band", off_base),
        ("the top", off_top),
        ("an end of the line", off_end),
        ("a face", off_face),
    ] {
        assert_eq!(deviations(&wall), [1, 1], "{what}");
    }
    // Nothing off: nothing said.
    assert_eq!(deviations(&stacked(3000 * MM, blocks(900 * MM))), [0, 0]);
}
