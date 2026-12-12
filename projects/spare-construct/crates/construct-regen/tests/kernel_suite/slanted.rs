//! Slanted walls on an engine (job 28.32, piece A253; the other program's Cross-Section Slanted,
//! read from its 2027 on 12 Dec 2026): the extending-layers wall of [`super::extended`] (4000 mm
//! along x, 2700 mm high, 20 mm exterior finish, 200 mm structure, 40 mm interior finish, the
//! exterior face 130 mm to its right) at 10 degrees from upright. Every level cut through it is the
//! upright cut widened across by 1/cos(10 degrees) from its line, and moved across by its height
//! times tan(10 degrees) toward its interior (its left, +y).

use super::{built, closed_mesh_six_volume, kernel, layered_wall, part_mesh};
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
        refused.message.contains("piece A258"),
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

/// One 200 mm structure layer, centred on its line.
const ONE: [(&str, &str, i64); 1] = [("structure", "timber-douglas-fir", 200 * MM)];

/// A layer's corners in the asked body, as its box in tenths of a millimetre:
/// `[least x, least y, most x, most y]`.
fn tenths(ring: &Value) -> [i64; 4] {
    let ring = ring.as_array().unwrap();
    let tenth = |v: &Value| (v.as_i64().unwrap() as f64 / 640.0).round() as i64;
    let xs: Vec<i64> = ring.iter().map(|p| tenth(&p[0])).collect();
    let ys: Vec<i64> = ring.iter().map(|p| tenth(&p[1])).collect();
    [
        *xs.iter().min().unwrap(),
        *ys.iter().min().unwrap(),
        *xs.iter().max().unwrap(),
        *ys.iter().max().unwrap(),
    ]
}

/// Slanted walls stay joined (piece A254), as the other program's 2027 joins them (read 12 Dec
/// 2026, its numbers mirrored across the first wall's line): `A` from (0, 0) to (4000, 0) and `B`
/// from there to (4000, -3000), one 200 mm layer each, 3000 high, `A` choosing a butt it runs
/// through (the other program's Abut). `A` at 10 degrees: its faces 101.5 mm from its line at its
/// base and 427.4 to 630.5 mm over at its top, running through to `B`'s far face at 4100 at both;
/// upright `B` butts `A`'s exterior face at both heights, so it reaches from -101.5 at its base to
/// 427.4 at its top, a side of it slanting with `A`. Each is one closed solid whose volume is the
/// other program's within the display's millimetres (2.49795 and 1.89777 cubic metres), and each
/// display has its outline at its top for the plan's cut. `B` at 20 degrees too: `A` runs to
/// `B`'s far face where it leans, 4106.4 at the base and 5198.3 at the top.
pub fn slanted_walls_stay_joined_as_the_other_programs<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let mut a = layered_wall([0, 0], [4000, 0], 3000, &ONE);
    a.args.insert("slant".to_owned(), json!("angle:90000000"));
    a.args.insert(
        "joining".to_owned(),
        json!({"with": {"B": {"first": "A", "kind": "butt"}}}),
    );
    let mut b = layered_wall([4000, 0], [4000, -3000], 3000, &ONE);
    let joined = construct_regen::joins::among(&[("A", &a), ("B", &b)]);
    let (one, two) = (built(&k, &joined[0]), built(&k, &joined[1]));
    let asked = |built: &construct_model::geometry::Built| -> Value {
        serde_json::from_slice(&built.body).unwrap()
    };
    let (body_a, body_b) = (asked(&one), asked(&two));
    assert_eq!(
        tenths(&body_a["layers"][0]["extrude"]),
        [0, -1015, 41000, 1015]
    );
    assert_eq!(tenths(&body_a["layers"][0]["top"]), [0, 4274, 41000, 6305]);
    assert_eq!(
        tenths(&body_b["layers"][0]["extrude"]),
        [39000, -30000, 41000, -1015]
    );
    assert_eq!(
        tenths(&body_b["layers"][0]["top"]),
        [39000, -30000, 41000, 4274]
    );
    for (built, cubic) in [(&one, 2_497_950_000_i128), (&two, 1_897_770_000)] {
        let fine = &built.displays[0];
        let six = closed_mesh_six_volume(&part_mesh(fine, 0));
        // Within 1 per cent: the display's corners are each the nearest millimetre.
        assert!(
            (six / 6 - cubic).abs() * 100 <= cubic,
            "{six} against {cubic}"
        );
        assert_eq!(fine.top.len(), fine.outline.len());
        assert_eq!(fine.parts[0].top.len(), fine.parts[0].outline.len());
    }
    b.args.insert("slant".to_owned(), json!("angle:180000000"));
    let joined = construct_regen::joins::among(&[("A", &a), ("B", &b)]);
    let (body_a, body_b) = (asked(&built(&k, &joined[0])), asked(&built(&k, &joined[1])));
    assert_eq!(
        tenths(&body_a["layers"][0]["extrude"]),
        [0, -1015, 41064, 1015]
    );
    assert_eq!(tenths(&body_a["layers"][0]["top"]), [0, 4274, 51983, 6305]);
    assert_eq!(
        tenths(&body_b["layers"][0]["extrude"]),
        [38936, -30000, 41064, -1015]
    );
    assert_eq!(
        tenths(&body_b["layers"][0]["top"]),
        [49855, -30000, 51983, 4274]
    );
}

/// The other program's four-layer 265 mm wall (read in its 2027, 12 Dec 2026): 20 mm finish,
/// 15 mm substrate, 200 mm structure, 30 mm interior finish, its line at its middle, 3000 mm high.
const FOUR: [(&str, &str, i64); 4] = [
    ("finish", "plasterboard-gypsum", 20 * MM),
    ("substrate", "plywood", 15 * MM),
    ("structure", "timber-douglas-fir", 200 * MM),
    ("finish_2", "plasterboard-gypsum", 30 * MM),
];

/// An L of two of [`FOUR`] drawn one after the other, as the other program joins it by default
/// (job 28.1, piece A259; its 2027, 12 Dec 2026): a butt, the wall drawn first running through
/// with every layer. Its quantities: the first 4132.5 mm long, 3.28534 m3; the second 2867.5 mm,
/// 2.27966 m3. Its plan has no line between the two walls, nor between their layers of a kind:
/// each layer turns the corner.
pub fn an_l_is_a_butt_as_the_other_programs<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let a = layered_wall([0, 0], [4000, 0], 3000, &FOUR);
    let b = layered_wall([4000, 0], [4000, -3000], 3000, &FOUR);
    let joined = construct_regen::joins::among(&[("A", &a), ("B", &b)]);
    // Its quantities, exactly the other program's: Area the longer outer face as built times the
    // height, Volume every layer to the butt.
    for (recipe, area, volume) in [
        (&joined[0], 12_397_500, 3_285_337_500),
        (&joined[1], 8_602_500, 2_279_662_500),
    ] {
        let wall = construct_regen::wall_plan::Layered::of(recipe).unwrap();
        let read = construct_regen::wall_measure::quantities(&wall, [0, 0], &[]).unwrap();
        assert_eq!(
            (read.area, read.volume),
            (
                construct_params::Area::from_mm2(area),
                construct_params::Volume::from_mm3(volume)
            )
        );
    }
    let (one, two) = (built(&k, &joined[0]), built(&k, &joined[1]));
    let fine = |b: &construct_model::geometry::Built| b.displays[0].clone();
    let (one, two) = (fine(&one), fine(&two));
    // No line of the outline on the joint (x = 4000 - 132.5 to 4000 + 132.5, y = 0).
    assert_eq!(one.lines.len(), 3, "{:?}", one.lines);
    assert_eq!(two.lines.len(), 3, "{:?}", two.lines);
    for part in one.plan.iter().chain(&two.plan) {
        let lines = part
            .lines
            .as_ref()
            .expect("a joined wall's plan pieces have their lines");
        assert_eq!(
            lines.len(),
            3,
            "{}: the joint's edge left out",
            part.material
        );
    }
}
