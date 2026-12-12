//! Slanted walls on an engine (job 28.32, piece A253; the other program's Cross-Section Slanted,
//! read from its 2027 on 12 Dec 2026): the extending-layers wall of [`super::extended`] (4000 mm
//! along x, 2700 mm high, 20 mm exterior finish, 200 mm structure, 40 mm interior finish, the
//! exterior face 130 mm to its right) at 10 degrees from upright. Every level cut through it is the
//! upright cut widened across by 1/cos(10 degrees) from its line, and moved across by its height
//! times tan(10 degrees) toward its interior (its left, +y).

use super::{built, closed_mesh_six_volume, kernel, part_mesh};
use construct_model::geometry::Recipe;
use engine_geometry::value::engine::Engine;
use serde_json::{Value, json};

/// Grid steps in a millimetre on the kernel's grid.
const MM: i64 = 6_400;

/// The wall at `degrees` from upright (the argument left out at 0).
pub fn slanted(degrees: i64) -> Recipe {
    let mut wall = super::extended::extended([None, None, None], 0, 0);
    if degrees != 0 {
        wall.args.insert(
            "slant".to_owned(),
            json!(format!("angle:{}", degrees * 9_000_000)),
        );
    }
    wall
}

/// Each layer is its base strip, widened (the exterior face from 130 to 132.005 mm right of the
/// line: 844,835 steps), risen along the lean (2700 mm x tan 10 degrees = 476.08 mm, 3,046,930
/// steps, toward +y): its volume its widened base's area times its height, as a sheared prism's
/// is; the box from 132 mm right of the line at the base to 476 mm over to the left at the top.
/// A slanted wall with a door, attached or with layers run past its top is refused, naming the
/// piece that builds it. Upright (0 degrees) is the plain wall, byte for byte.
pub fn a_slanted_walls_layers_lean_by_its_angle<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let wall = slanted(10);
    let b = built(&k, &wall);
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    for at in 0..3 {
        assert_eq!(
            body["layers"][at]["by"],
            json!([0, 3_046_930, 2700 * MM]),
            "layer {at}"
        );
    }
    // The exterior finish at the base: 132.005 to 111.697 mm right of the line (-y), each face
    // the nearest step to its offset over cos 10 degrees.
    assert_eq!(
        body["layers"][0]["extrude"],
        json!([
            [0, -844_835, 0],
            [25_600_000, -844_835, 0],
            [25_600_000, -714_860, 0],
            [0, -714_860, 0]
        ])
    );
    // 132.005 mm out at the base on the exterior; 132.005 + 476.08 mm over on the interior at the
    // top, each to the whole millimetre outside.
    assert_eq!(b.bounds.min, [0, -133, 0]);
    assert_eq!(b.bounds.max, [4000, 609, 2700]);
    let fine = &b.displays[0];
    assert_eq!(fine.parts.len(), 3);
    // Each layer's top outline, for the plan's cut: its base corners moved 476.08 mm over, each
    // to the nearest millimetre (-132.005 + 476.08 = 344.08, -111.697 + 476.08 = 364.39); the
    // browser's stand-in gives the same, and an upright wall none.
    assert_eq!(
        fine.parts[0].outline,
        vec![[0, -132], [4000, -132], [4000, -112], [0, -112]]
    );
    assert_eq!(
        fine.parts[0].top,
        vec![[0, 344], [4000, 344], [4000, 364], [0, 364]]
    );
    let stand_in = construct_regen::geometry().build(&slanted(10)).unwrap();
    for (theirs, ours) in stand_in.displays[0].parts.iter().zip(&fine.parts) {
        assert_eq!((&theirs.outline, &theirs.top), (&ours.outline, &ours.top));
    }
    assert!(
        built(&k, &slanted(0)).displays[0]
            .parts
            .iter()
            .all(|part| part.top.is_empty())
    );
    // A sheared prism's volume is its base's area times its height; the display's corners are on
    // whole millimetres (the faces at 132, 112, 91 and 132 mm), so 20, 203 and 41 mm thick.
    for (at, thick) in [(0, 20), (1, 203), (2, 41)] {
        assert_eq!(
            closed_mesh_six_volume(&part_mesh(fine, at)),
            6 * thick * 4000 * 2700,
            "layer {at}"
        );
    }
    // Leaning the other way: the top over to the exterior (-y) by the same 476.08 mm.
    let other = built(&k, &slanted(-10));
    assert_eq!(other.bounds.min, [0, -609, 0]);
    assert_eq!(other.bounds.max, [4000, 133, 2700]);
    // Lifted 500 above the level it turns about: every cut 500 tan 10 = 88.163 mm further over,
    // -43.84..696.25, the same height.
    let mut lifted = slanted(10);
    lifted.args.insert(
        "slant_lift".to_owned(),
        json!(format!("length:q0:{}", 500 * MM)),
    );
    let up = built(&k, &lifted);
    assert_eq!(up.bounds.min, [0, -44, 0]);
    assert_eq!(up.bounds.max, [4000, 697, 2700]);
    // What a slanted wall cannot have yet is refused, naming the piece that builds it.
    let mut extended = super::extended::extended([Some("top"), None, None], 0, 400);
    extended
        .args
        .insert("slant".to_owned(), json!("angle:90000000"));
    let refused = construct_regen::geometry().build(&extended).unwrap_err();
    assert_eq!(refused.code, "BadSlant");
    assert!(
        refused.message.contains("piece A254"),
        "{}",
        refused.message
    );
    // Out of range, in the other program's words.
    let mut over = slanted(0);
    over.args
        .insert("slant".to_owned(), json!("angle:810000000"));
    let refused = construct_regen::geometry().build(&over).unwrap_err();
    assert_eq!(refused.code, "BadSlant");
    assert!(
        refused.message.contains("between -90.0° and 90.0°"),
        "{}",
        refused.message
    );
    assert_eq!(
        b.bounds,
        construct_regen::geometry().build(&wall).unwrap().bounds
    );
    assert_eq!(
        built(&k, &slanted(0)).displays,
        built(&k, &super::extended::extended([None, None, None], 0, 0)).displays
    );
}
