//! Walls whose layers run past their top or base on an engine (job 28.35, the other program's
//! vertical structure, read from its 2027 on 12 Dec 2026): a wall 4000 mm along x and 2700 mm
//! high, a 20 mm exterior finish, 200 mm of structure and a 40 mm interior finish about its line
//! (the exterior face 130 mm to its right), the exterior finish unlocked at its top and the
//! interior finish at its bottom, with a Top Extension Distance of 400 mm and a Base Extension
//! Distance of -300 mm. Every corner is on a whole millimetre, so every volume is exact.

use super::{
    at, built, closed_mesh_six_volume, door_of, hosted, hosting, kernel, layered_wall, part_mesh,
    q0,
};
use construct_model::geometry::{Mesh, Recipe};
use engine_geometry::value::engine::Engine;
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// Grid steps in a millimetre on the kernel's grid.
const MM: i64 = 6_400;

/// The three layers, from the exterior face.
const LAYERS: [(&str, &str, i64); 3] = [
    ("finish", "cladding", 20 * MM),
    ("structure", "concrete", 200 * MM),
    ("finish", "plaster", 40 * MM),
];

/// The wall with each layer's `extends` (left out where `None`) and its extension distances in
/// millimetres (the argument left out where both are 0).
pub fn extended(extends: [Option<&str>; 3], base: i64, top: i64) -> Recipe {
    let mut wall = layered_wall([0, 0], [4000, 0], 2700, &LAYERS);
    if let Some(Value::Array(layers)) = wall.args.get_mut("layers") {
        for (layer, extends) in layers.iter_mut().zip(extends) {
            if let Some(extends) = extends {
                layer["extends"] = json!(extends);
            }
        }
    }
    let mut distances = serde_json::Map::new();
    if base != 0 {
        distances.insert("base".to_owned(), json!(q0(base * MM)));
    }
    if top != 0 {
        distances.insert("top".to_owned(), json!(q0(top * MM)));
    }
    if !distances.is_empty() {
        wall.args
            .insert("extension".to_owned(), Value::Object(distances));
    }
    wall
}

/// The heights of the points a mesh's triangles use.
fn used(mesh: &Mesh) -> BTreeSet<i64> {
    mesh.indices
        .iter()
        .map(|&i| mesh.positions[i as usize * 3 + 2])
        .collect()
}

/// The exterior finish runs from the base to 3100 mm (400 over the top), the structure from the
/// base to the top, the interior finish from 300 mm under the base to the top: each layer a
/// closed solid of exactly its volume, the bounds from -300 to 3100 mm, the stand-in's the same.
/// Locked layers take no distance, and distances of 0 move nothing: both are the plain wall,
/// byte for byte. One layer unlocked at both edges, with a base of 500 and a top of -1000 mm,
/// runs from 500 to 1700 mm; a top of -2700 mm takes the exterior finish to nothing, and it is
/// gone, the space it leaves empty.
pub fn an_extending_layers_top_and_base_move_with_the_walls_distances<
    E: Engine + Send + 'static,
>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let plain = built(&k, &layered_wall([0, 0], [4000, 0], 2700, &LAYERS));
    let wall = extended([Some("top"), None, Some("bottom")], -300, 400);
    let b = built(&k, &wall);
    let fine = &b.displays[0];
    assert_eq!(fine.parts.len(), 3);
    for (at, volume, heights) in [
        (0, 20 * 4000 * 3100, [0, 3100]),
        (1, 200 * 4000 * 2700, [0, 2700]),
        (2, 40 * 4000 * 3000, [-300, 2700]),
    ] {
        let mesh = part_mesh(fine, at);
        assert_eq!(closed_mesh_six_volume(&mesh), 6 * volume, "layer {at}");
        assert_eq!(used(&mesh), BTreeSet::from(heights), "layer {at}");
    }
    assert_eq!(b.bounds.min, [0, -130, -300]);
    assert_eq!(b.bounds.max, [4000, 130, 3100]);
    assert_eq!(
        b.bounds,
        construct_regen::geometry().build(&wall).unwrap().bounds
    );
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    assert_eq!(body["layers"][1]["by"], json!([0, 0, 2700 * MM]));
    for same in [
        extended([None, None, None], -300, 400),
        extended([Some("top"), None, Some("bottom")], 0, 0),
        extended([Some("bottom"), None, Some("top")], 0, 0),
    ] {
        assert_eq!(built(&k, &same).displays, plain.displays);
    }
    let both = built(&k, &extended([Some("both"), None, None], 500, -1000));
    let exterior = part_mesh(&both.displays[0], 0);
    assert_eq!(closed_mesh_six_volume(&exterior), 6 * 20 * 4000 * 1200);
    assert_eq!(used(&exterior), BTreeSet::from([500, 1700]));
    let gone = built(&k, &extended([Some("top"), None, None], 0, -2700));
    assert_eq!(gone.displays[0].parts.len(), 2);
    assert_eq!(gone.displays[0].parts[0].material, "concrete");
    let body: Value = serde_json::from_slice(&gone.body).unwrap();
    assert_eq!(body["layers"].as_array().unwrap().len(), 2);
}

/// A 900 by 2100 mm door to the floor at x 2500 mm is cut from each layer from its own foot to its
/// own head, as the other program's is (read 12 Dec 2026: the 300 mm of an interior finish run
/// under the base stay under the door): each layer loses exactly 900 x its thickness x 2100 mm³.
/// The door's sill is named, as that layer makes one under it.
pub fn a_door_cuts_an_extending_layer_from_its_own_foot_to_its_own_head<
    E: Engine + Send + 'static,
>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let wall = extended([Some("top"), None, Some("bottom")], -300, 400);
    let door = door_of(900, 2100, "x");
    let cut = hosting(&k, &wall, &[hosted("D-1", &door, at(&k, [2500, -150, 0]))]);
    let fine = &cut.displays[0];
    for (at, volume) in [
        (0, 20 * (4000 * 3100 - 900 * 2100)),
        (1, 200 * (4000 * 2700 - 900 * 2100)),
        (2, 40 * (4000 * 3000 - 900 * 2100)),
    ] {
        assert_eq!(
            closed_mesh_six_volume(&part_mesh(fine, at)),
            6 * volume,
            "layer {at}"
        );
    }
    assert_eq!(
        used(&part_mesh(fine, 2)),
        BTreeSet::from([-300, 0, 2100, 2700])
    );
    let roles: BTreeSet<&str> = cut.names.iter().map(|n| n.role.as_str()).collect();
    assert!(roles.contains("tool(D-1).sill"), "{roles:?}");
    let plain = hosting(
        &k,
        &layered_wall([0, 0], [4000, 0], 2700, &LAYERS),
        &[hosted("D-1", &door, at(&k, [2500, -150, 0]))],
    );
    let plain_roles: BTreeSet<&str> = plain.names.iter().map(|n| n.role.as_str()).collect();
    assert!(!plain_roles.contains("tool(D-1).sill"), "{plain_roles:?}");
}

/// A curved wall's exterior finish unlocked at its top and its interior finish at its bottom, 400
/// over the top and 200 under the base: each stands from its own base to its own top.
pub fn a_curved_walls_extending_layers_move_with_its_distances<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let mut wall = super::arc_wall();
    if let Some(Value::Array(layers)) = wall.args.get_mut("layers") {
        layers[0]["extends"] = json!("top");
        layers[2]["extends"] = json!("bottom");
    }
    wall.args.insert(
        "extension".to_owned(),
        json!({ "base": q0(-200 * MM), "top": q0(400 * MM) }),
    );
    let b = built(&k, &wall);
    assert_eq!(b.bounds.min[2], -200);
    assert_eq!(b.bounds.max[2], 3400);
    for display in &b.displays {
        assert_eq!(used(&display.mesh), BTreeSet::from([-200, 0, 3000, 3400]));
    }
}
