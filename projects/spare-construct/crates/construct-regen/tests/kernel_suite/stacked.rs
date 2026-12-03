//! Stacked walls on an engine (piece A127, note CON-A4-F2-P3-stacked-walls): a wall 4000 mm
//! along x and 3000 mm high, a 300 mm block base 900 mm high and the partition above it taking the
//! rest, 2100 mm. Each part is the layered wall it is, standing in its band; a door that spans
//! parts cuts each part it reaches. Every number is worked out by hand in the comments.

use super::{
    PARTITION, at, built, closed_mesh_six_volume, door_of, hosted, hosting, kernel, layered_wall,
    part_mesh, recipe,
};
use construct_model::geometry::{Built, Geometry, Mesh, Recipe};
use engine_geometry::value::engine::Engine;
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// Grid steps in a millimetre on the kernel's grid.
const MM: i64 = 6_400;

/// The block base: one layer, 300 mm about the line.
const BLOCK: [(&str, &str, i64); 1] = [("structure", "concrete-block", 300 * MM)];

/// The layers a layered wall of `layers` is filled with, about its line.
fn listed(layers: &[(&str, &str, i64)]) -> Value {
    layered_wall([0, 0], [4000, 0], 1000, layers).args["layers"].clone()
}

/// The stacked wall, `height` mm high, its base part `base` mm high.
pub fn stacked_wall(height: i64, base: i64) -> Recipe {
    let q = |mm: i64| super::q0(mm * MM);
    recipe(
        "wall.stacked",
        json!({
            "start": [q(0), q(0)],
            "end": [q(4000), q(0)],
            "height": q(height),
            "parts": [
                { "type": "block-300", "height": q(base), "layers": listed(&BLOCK) },
                { "type": "partition", "height": "rest", "layers": listed(&PARTITION) },
            ],
        }),
    )
}

/// The heights of the points a mesh's triangles use.
fn used(mesh: &Mesh) -> BTreeSet<i64> {
    mesh.indices
        .iter()
        .map(|&i| mesh.positions[i as usize * 3 + 2])
        .collect()
}

/// A mesh's triangles, each as its three corners' points. A part's mesh ([`part_mesh`]) keeps
/// the whole display's points, every other part's too, so two parts drawn alike compare equal by
/// their triangles, not by their meshes.
fn triangles(mesh: &Mesh) -> Vec<[[i64; 3]; 3]> {
    let point = |i: u32| {
        let at = i as usize * 3;
        [
            mesh.positions[at],
            mesh.positions[at + 1],
            mesh.positions[at + 2],
        ]
    };
    mesh.indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&[a, b, c]| [point(a), point(b), point(c)])
        .collect()
}

fn roles(b: &Built) -> BTreeSet<String> {
    b.names.iter().map(|n| n.role.clone()).collect()
}

/// A stacked wall is each of its parts built as a layered wall, standing in its band: the block
/// from 0 to 900 mm, the partition's three layers from 900 to 3000 mm, each part of the display
/// closed. Its faces are the first part's by their own roles and each part above's as
/// `part.<k>.<role>`, no two alike; its body lists each part's base in steps; the same wall gives
/// the same bytes.
pub fn a_stacked_wall_is_its_parts_each_in_its_band<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let wall = stacked_wall(3000, 900);
    let b = built(&k, &wall);
    assert_eq!(b.bounds.min, [0, -150, 0]);
    assert_eq!(b.bounds.max, [4000, 150, 3000]);
    let fine = &b.displays[0];
    assert_eq!(used(&fine.mesh), BTreeSet::from([0, 900, 3000]));
    let materials: Vec<&str> = fine.parts.iter().map(|p| p.material.as_str()).collect();
    assert_eq!(
        materials,
        [
            "concrete-block",
            "plasterboard-gypsum",
            "timber-douglas-fir",
            "plasterboard-gypsum"
        ]
    );
    // The block: 4000 x 300 x 900 mm, every corner on a millimetre, so exactly.
    let block = part_mesh(fine, 0);
    assert_eq!(used(&block), BTreeSet::from([0, 900]));
    assert_eq!(closed_mesh_six_volume(&block), 6 * 4000 * 300 * 900);
    for at in 1..4 {
        assert_eq!(used(&part_mesh(fine, at)), BTreeSet::from([900, 3000]));
    }
    // Its outline holds every part: the block's 300 mm.
    let ys: BTreeSet<i64> = fine.outline.iter().map(|p| p[1]).collect();
    assert_eq!(ys, BTreeSet::from([-150, 150]));
    let named = roles(&b);
    for role in ["exterior", "interior", "base", "top", "end0", "end1"] {
        assert!(named.contains(role), "{role}");
        assert!(named.contains(&format!("part.1.{role}")), "part.1.{role}");
    }
    assert!(named.contains("part.1.face.1"));
    assert!(named.contains("part.1.face.2"));
    assert!(!named.contains("face.1"), "the block has one layer");
    let distinct: BTreeSet<&str> = b.names.iter().map(|n| n.name.as_str()).collect();
    assert_eq!(distinct.len(), b.names.len());
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    let bases: Vec<i64> = body["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["base"].as_i64().unwrap())
        .collect();
    assert_eq!(bases, [0, 900 * MM]);
    assert_eq!(built(&kernel(make()), &wall), b);
    // A taller base moves the partition up.
    let other = built(&k, &stacked_wall(3000, 1200));
    assert_eq!(
        used(&other.displays[0].mesh),
        BTreeSet::from([0, 1200, 3000])
    );
    // A wall no taller than its fixed part is refused, as the reader refuses it.
    let e = k.build(&stacked_wall(900, 900)).unwrap_err();
    assert_eq!(e.code, "StackTooLow");
}

/// A door from the floor 2100 mm high cuts the block through its whole 900 mm (no head of its own
/// there: it runs out through the block's top) and the partition from its foot up to 1200 mm above
/// it, where its head is (no sill there: it runs out through the partition's base). A window from
/// 900 mm up, on the line between the parts, cuts the partition alone. Each part's faces of the
/// opening are named under the part.
pub fn a_door_spanning_parts_cuts_each_part_it_reaches<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let wall = stacked_wall(3000, 900);
    let plain = built(&k, &wall);
    let door = door_of(900, 2100, "x");
    let cut = hosting(&k, &wall, &[hosted("D-1", &door, at(&k, [1000, -200, 0]))]);
    assert_eq!(cut.bounds, plain.bounds);
    let fine = &cut.displays[0];
    // The block less the door's 900 mm the block's whole height: two blocks of 1000 and 2100 mm.
    let block = part_mesh(fine, 0);
    assert_eq!(closed_mesh_six_volume(&block), 6 * (4000 - 900) * 300 * 900);
    assert_eq!(used(&block), BTreeSet::from([0, 900]));
    // The partition keeps a head over the opening at 2100 mm.
    let structure = part_mesh(fine, 2);
    assert_eq!(used(&structure), BTreeSet::from([900, 2100, 3000]));
    let named = roles(&cut);
    assert!(named.contains("tool(D-1).jamb.start"));
    assert!(named.contains("tool(D-1).jamb.end"));
    assert!(!named.contains("tool(D-1).head"));
    assert!(named.contains("part.1.tool(D-1).jamb.start"));
    assert!(named.contains("part.1.tool(D-1).head"));
    assert!(!named.contains("part.1.tool(D-1).sill"));

    let window = door_of(800, 1000, "x");
    let cut = hosting(
        &k,
        &wall,
        &[hosted("W-1", &window, at(&k, [1000, -200, 900]))],
    );
    let fine = &cut.displays[0];
    // The block is not reached: its triangles are the plain wall's, point for point (the points
    // listed after its own are the cut partition's, so the meshes differ).
    let block = part_mesh(fine, 0);
    assert_eq!(
        triangles(&block),
        triangles(&part_mesh(&plain.displays[0], 0))
    );
    assert_eq!(closed_mesh_six_volume(&block), 6 * 4000 * 300 * 900);
    assert_eq!(used(&part_mesh(fine, 2)), BTreeSet::from([900, 1900, 3000]));
    let named = roles(&cut);
    assert!(!named.iter().any(|role| role.starts_with("tool(W-1)")));
    assert!(named.contains("part.1.tool(W-1).head"));
    assert!(!named.contains("part.1.tool(W-1).sill"));
}

/// A stacked wall's layers for a drawing: each part's, the partition's raised to its band, each
/// face named as the built wall names it. The partition's base is the plane z = 900 mm.
pub fn a_stacked_walls_layers_stand_in_their_bands<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let wall = stacked_wall(3000, 900);
    let layers = k.layers(&wall).unwrap();
    let functions: Vec<&str> = layers.iter().map(|l| l.function.as_str()).collect();
    assert_eq!(functions, ["structure", "finish", "structure", "finish"]);
    let plane_of = |at: usize, role: &str| {
        layers[at]
            .solid
            .faces
            .iter()
            .find(|f| f.name.role == role)
            .unwrap_or_else(|| panic!("layer {at} has {role}"))
            .plane
    };
    let base = plane_of(2, "part.1.base");
    assert_eq!(base.normal[0..2], [0, 0]);
    assert_eq!(base.offset / base.normal[2], i128::from(900 * MM));
    let top = plane_of(2, "part.1.top");
    assert_eq!(top.offset / top.normal[2], i128::from(3000 * MM));
    let block_top = plane_of(0, "top");
    assert_eq!(block_top.offset / block_top.normal[2], i128::from(900 * MM));
    let names: BTreeSet<String> = built(&k, &wall).names.into_iter().map(|n| n.name).collect();
    for layer in &layers {
        for face in &layer.solid.faces {
            assert!(names.contains(&face.name.name), "{}", face.name.role);
        }
    }
}
