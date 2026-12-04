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
    stacked_steps(height * MM, base * MM)
}

/// The stacked wall, `height` grid steps high, its base part `base` steps high.
pub fn stacked_steps(height: i64, base: i64) -> Recipe {
    let q = |mm: i64| super::q0(mm * MM);
    recipe(
        "wall.stacked",
        json!({
            "start": [q(0), q(0)],
            "end": [q(4000), q(0)],
            "height": super::q0(height),
            "parts": [
                { "type": "block-300", "height": super::q0(base), "layers": listed(&BLOCK) },
                { "type": "partition", "height": "rest", "layers": listed(&PARTITION) },
            ],
        }),
    )
}

/// The stacked wall 3000 mm high from `start` to `end` (in millimetres) on its block base 900 mm
/// high, both laid with their exterior finish faces on the line: the block 300 mm thick and the
/// partition 115 mm (its studs from 12.5 to 102.5 mm), each reaching from the line toward the
/// interior. Along x the exterior is at y below zero, so the block stands from y = 0 to 300 mm
/// and the partition from 0 to 115 mm: the partition stands over the block's exterior side alone.
pub fn flush_wall_from(start: [i64; 2], end: [i64; 2]) -> Recipe {
    stack_from(start, end, 0)
}

/// [`flush_wall`] with its partition's exterior finish face `exterior` grid steps toward the
/// exterior from the line instead of on it.
pub fn partition_from(exterior: i64) -> Recipe {
    stack_from([0, 0], [4000, 0], exterior)
}

/// [`flush_wall_from`], the partition laid from `exterior` grid steps toward the exterior.
fn stack_from(start: [i64; 2], end: [i64; 2], exterior: i64) -> Recipe {
    let q = |mm: i64| super::q0(mm * MM);
    recipe(
        "wall.stacked",
        json!({
            "start": [q(start[0]), q(start[1])],
            "end": [q(end[0]), q(end[1])],
            "height": q(3000),
            "parts": [
                { "type": "block-300", "height": q(900), "layers": laid_from(0, &BLOCK) },
                { "type": "partition", "height": "rest", "layers": laid_from(exterior, &PARTITION) },
            ],
        }),
    )
}

/// [`flush_wall_from`] 4000 mm along x from the origin.
pub fn flush_wall() -> Recipe {
    flush_wall_from([0, 0], [4000, 0])
}

/// The layers `layers` (function, material, thickness in steps) laid out from an exterior face
/// `exterior` steps toward the exterior from the line, as a filled recipe lists them.
fn laid_from(exterior: i64, layers: &[(&str, &str, i64)]) -> Value {
    let mut face = exterior;
    let mut out = Vec::with_capacity(layers.len());
    for &(function, material, thickness) in layers {
        out.push(json!({
            "function": function, "material": material,
            "exterior": super::q0(face), "interior": super::q0(face - thickness),
        }));
        face -= thickness;
    }
    Value::Array(out)
}

/// The stacked wall 3000 mm high on its block base 900 mm high, its partition set back behind the
/// block so the two share no point in plan: the block from 150 mm outside the line to 150 mm
/// inside it, the partition from 287.5 to 402.5 mm inside it (its studs from 300 to 390 mm).
/// Along x the exterior is at y below zero, so the block stands from y = -150 to 150 mm and the
/// partition from y = 287.5 to 402.5 mm.
pub fn set_back_wall() -> Recipe {
    let q = |mm: i64| super::q0(mm * MM);
    recipe(
        "wall.stacked",
        json!({
            "start": [q(0), q(0)],
            "end": [q(4000), q(0)],
            "height": q(3000),
            "parts": [
                { "type": "block-300", "height": q(900), "layers": listed(&BLOCK) },
                { "type": "partition", "height": "rest",
                  "layers": laid_from(-287 * MM - MM / 2, &PARTITION) },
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
/// `part.<k>.<role>`, no two alike, and as `construct_regen::kernel::names` gives them without
/// building; its body lists each part's base in steps; the same wall gives the same bytes.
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
    assert_eq!(construct_regen::kernel::names(&wall).unwrap(), b.names);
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

/// The plan x of the points a mesh's triangles use.
fn along(mesh: &Mesh) -> BTreeSet<i64> {
    mesh.indices
        .iter()
        .map(|&i| mesh.positions[i as usize * 3])
        .collect()
}

/// A window 800 mm wide from the partition's base at 900 mm to the wall's top at 3000 mm cuts the
/// raised partition clean through its whole height (piece A106's rule, in a part standing on
/// another): each of its three layers is left in two pieces, from x = 0 to 1000 mm and from 1800
/// to 4000 mm, closed and standing from 900 to 3000 mm, its studs 6 x 90 x 2100 x (4000 - 800);
/// the block under it is not reached, its triangles the plain wall's. The opening makes its jambs
/// in the partition and neither a head (it runs out through the wall's top) nor a sill (it runs
/// out through the partition's base), and nothing in the block.
pub fn an_opening_through_a_raised_parts_whole_height_cuts_it_in_two<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let wall = stacked_wall(3000, 900);
    let plain = built(&k, &wall);
    let window = door_of(800, 2100, "x");
    let cut = hosting(
        &k,
        &wall,
        &[hosted("W-1", &window, at(&k, [1000, -200, 900]))],
    );
    let fine = &cut.displays[0];
    for layer in 1..4 {
        let mesh = part_mesh(fine, layer);
        assert_eq!(used(&mesh), BTreeSet::from([900, 3000]), "layer {layer}");
        assert_eq!(
            along(&mesh),
            BTreeSet::from([0, 1000, 1800, 4000]),
            "layer {layer}"
        );
        closed_mesh_six_volume(&mesh);
    }
    assert_eq!(
        closed_mesh_six_volume(&part_mesh(fine, 2)),
        6 * 90 * 2100 * (4000 - 800)
    );
    assert_eq!(
        triangles(&part_mesh(fine, 0)),
        triangles(&part_mesh(&plain.displays[0], 0))
    );
    let named = roles(&cut);
    assert!(named.contains("part.1.tool(W-1).jamb.start"));
    assert!(named.contains("part.1.tool(W-1).jamb.end"));
    assert!(!named.contains("part.1.tool(W-1).head"));
    assert!(!named.contains("part.1.tool(W-1).sill"));
    assert!(!named.iter().any(|role| role.starts_with("tool(W-1)")));
}

/// A stacked wall whose partition is set back behind its block, the two sharing no point in plan
/// ([`set_back_wall`]): each opening is cut from the parts its foot and head overlap whose plan
/// meets the plan of the part it is seated in. A window 800 by 1000 mm from 1500 mm up, its box from y = 300 mm in, within
/// the partition's plan and past the block's, is cut from the partition's three layers; a door 900
/// by 2100 mm from 300 mm up, its box from y = -200 to 100 mm, within the block's plan and past
/// the partition's, is cut from the block alone though its head runs up into the partition's band.
/// What each part keeps, worked by hand:
///
/// - the block, 4000 x 300 x 900 mm less the door's 900 x 300 x 600 mm from 300 mm up to the
///   block's top, where it runs out: six times 300 x (3 600 000 - 540 000);
/// - the partition's studs, 4000 x 90 x 2100 mm less the window's 800 x 90 x 1000 mm: six times
///   90 x (8 400 000 - 800 000).
///
/// The door makes its jambs and its sill in the block, no head (it runs out through the block's
/// top) and nothing in the partition; the window makes all four of its faces in the partition and
/// nothing in the block.
pub fn openings_in_a_set_back_part_are_cut_where_they_stand<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let wall = set_back_wall();
    let plain = built(&k, &wall);
    let door = door_of(900, 2100, "x");
    let window = door_of(800, 1000, "x");
    let cut = hosting(
        &k,
        &wall,
        &[
            hosted("D-1", &door, at(&k, [2500, -200, 300])),
            hosted("W-1", &window, at(&k, [1000, 300, 1500])),
        ],
    );
    assert_eq!(cut.bounds, plain.bounds);
    let fine = &cut.displays[0];
    let block = part_mesh(fine, 0);
    assert_eq!(
        closed_mesh_six_volume(&block),
        6 * 300 * (4000 * 900 - 900 * 600)
    );
    assert_eq!(used(&block), BTreeSet::from([0, 300, 900]));
    let studs = part_mesh(fine, 2);
    assert_eq!(
        closed_mesh_six_volume(&studs),
        6 * 90 * (4000 * 2100 - 800 * 1000)
    );
    assert_eq!(used(&studs), BTreeSet::from([900, 1500, 2500, 3000]));
    let named = roles(&cut);
    for face in ["jamb.start", "jamb.end", "sill"] {
        assert!(named.contains(&format!("tool(D-1).{face}")), "{face}");
    }
    assert!(!named.contains("tool(D-1).head"));
    for face in ["jamb.start", "jamb.end", "head", "sill"] {
        assert!(
            named.contains(&format!("part.1.tool(W-1).{face}")),
            "{face}"
        );
    }
    assert!(
        !named
            .iter()
            .any(|role| role.starts_with("part.1.tool(D-1)") || role.starts_with("tool(W-1)")),
        "{named:?}"
    );
}

/// A door 50 mm thick seated flush with the block's interior face in [`flush_wall`], from the
/// floor 2100 mm high at x = 1000 mm: its opening goes through the block's whole thickness, so it
/// is cut from the partition over the block's exterior side too, though the door's own box misses
/// the partition's plan. What each part keeps, worked by hand:
///
/// - the block, 4000 x 300 x 900 mm less the opening's 900 x 300 x 900 mm through its whole
///   height: six times 300 x (3 600 000 - 810 000);
/// - the partition's studs, 4000 x 90 x 2100 mm less the opening's 900 x 90 x 1200 mm from its
///   base up to the head at 2100 mm: six times 90 x (8 400 000 - 1 080 000).
///
/// The block has the opening's jambs and no head (it runs out through the block's top); the
/// partition has its jambs and its head and no sill (it runs out through the partition's base).
pub fn a_door_seated_in_a_base_cuts_the_part_over_it_wherever_it_stands_across<
    E: Engine + Send + 'static,
>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let wall = flush_wall();
    let plain = built(&k, &wall);
    let door = recipe(
        "door.single",
        json!({ "width": 900, "thickness": 50, "height": 2100, "axis": "x" }),
    );
    let cut = hosting(&k, &wall, &[hosted("D-1", &door, at(&k, [1000, 250, 0]))]);
    assert_eq!(cut.bounds, plain.bounds);
    let fine = &cut.displays[0];
    let block = part_mesh(fine, 0);
    assert_eq!(
        closed_mesh_six_volume(&block),
        6 * 300 * (4000 * 900 - 900 * 900)
    );
    assert_eq!(used(&block), BTreeSet::from([0, 900]));
    let studs = part_mesh(fine, 2);
    assert_eq!(
        closed_mesh_six_volume(&studs),
        6 * 90 * (4000 * 2100 - 900 * 1200)
    );
    assert_eq!(used(&studs), BTreeSet::from([900, 2100, 3000]));
    let named = roles(&cut);
    for role in [
        "tool(D-1).jamb.start",
        "tool(D-1).jamb.end",
        "part.1.tool(D-1).jamb.start",
        "part.1.tool(D-1).jamb.end",
        "part.1.tool(D-1).head",
    ] {
        assert!(named.contains(role), "{role}");
    }
    assert!(!named.contains("tool(D-1).head"));
    assert!(!named.contains("part.1.tool(D-1).sill"));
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
