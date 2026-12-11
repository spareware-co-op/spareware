//! Walls attached at their top or base on an engine (job 28.4): a concrete wall 4000 mm along x,
//! 200 mm thick about its line and 2700 mm high, its top or base attached to what reaches over
//! part of it, as the regenerator fills its recipe (`tops` and `bases`). Each layer is built in
//! parts, each from its own base to its own top, and a door is cut from the part it stands in.
//! Every corner is on a whole millimetre, so every volume is exact; each is worked out by hand in
//! the comments.

use super::{at, built, closed_mesh_six_volume, door_of, hosted, hosting, kernel, layered_wall,
            part_mesh, q0};
use construct_model::geometry::{Geometry, Mesh, Recipe};
use engine_geometry::value::engine::Engine;
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// Grid steps in a millimetre on the kernel's grid.
const MM: i64 = 6_400;

/// One concrete layer, 200 mm about the line.
const CONCRETE: [(&str, &str, i64); 1] = [("structure", "concrete", 200 * MM)];

/// A reach as the regenerator fills it: `at` mm up from the wall's base, over `outline`
/// (millimetres, in the wall's frame).
fn reach(at: i64, outline: &[[i64; 2]]) -> Value {
    let corners: Vec<Value> = outline
        .iter()
        .map(|&[x, y]| json!([q0(x * MM), q0(y * MM)]))
        .collect();
    json!({ "at": q0(at * MM), "outline": corners })
}

/// The wall, with `tops` and `bases` filled.
fn attached(tops: &[Value], bases: &[Value]) -> Recipe {
    let mut wall = layered_wall([0, 0], [4000, 0], 2700, &CONCRETE);
    if !tops.is_empty() {
        wall.args.insert("tops".to_owned(), Value::Array(tops.to_vec()));
    }
    if !bases.is_empty() {
        wall.args.insert("bases".to_owned(), Value::Array(bases.to_vec()));
    }
    wall
}

/// A square from (`x0`, -1000) to (`x1`, 1000) mm: over the wall's whole thickness.
fn across(x0: i64, x1: i64) -> [[i64; 2]; 4] {
    [[x0, -1000], [x1, -1000], [x1, 1000], [x0, 1000]]
}

/// The heights of the points a mesh's triangles use.
fn used(mesh: &Mesh) -> BTreeSet<i64> {
    mesh.indices
        .iter()
        .map(|&i| mesh.positions[i as usize * 3 + 2])
        .collect()
}

/// A floor over x 1000 to 2000 mm with its underside 2000 mm up cuts the wall's top down there,
/// and one whose underside is 3500 mm up raises it: the wall is its three parts, 1000 mm at 2700,
/// 1000 mm at 2000 (or 3500) and 2000 mm at 2700, one solid, exactly their volume. A base attached
/// to a floor whose top is 500 mm up over x 2000 to 4000 mm raises the base there.
pub fn an_attached_walls_top_and_base_follow_what_they_meet<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    // Cut down: 200 x (1000 x 2700 + 1000 x 2000 + 2000 x 2700) = 200 x 10 100 000 mm³.
    let b = built(&k, &attached(&[reach(2000, &across(1000, 2000))], &[]));
    let fine = &b.displays[0];
    assert_eq!(used(&fine.mesh), BTreeSet::from([0, 2000, 2700]));
    assert_eq!(closed_mesh_six_volume(&part_mesh(fine, 0)), 6 * 200 * 10_100_000);
    assert_eq!(b.bounds.min, [0, -100, 0]);
    assert_eq!(b.bounds.max, [4000, 100, 2700]);
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    let rises: BTreeSet<i64> = body["layers"][0]["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|part| part["by"][2].as_i64().unwrap() / MM)
        .collect();
    assert_eq!(rises, BTreeSet::from([2000, 2700]));
    // Raised: 200 x (1000 x 2700 + 1000 x 3500 + 2000 x 2700) = 200 x 11 600 000 mm³.
    let b = built(&k, &attached(&[reach(3500, &across(1000, 2000))], &[]));
    let fine = &b.displays[0];
    assert_eq!(used(&fine.mesh), BTreeSet::from([0, 2700, 3500]));
    assert_eq!(closed_mesh_six_volume(&part_mesh(fine, 0)), 6 * 200 * 11_600_000);
    assert_eq!(b.bounds.max, [4000, 100, 3500]);
    // Base raised: 200 x (2000 x 2700 + 2000 x 2200) = 200 x 9 800 000 mm³.
    let b = built(&k, &attached(&[], &[reach(500, &across(2000, 5000))]));
    let fine = &b.displays[0];
    assert_eq!(used(&fine.mesh), BTreeSet::from([0, 500, 2700]));
    assert_eq!(closed_mesh_six_volume(&part_mesh(fine, 0)), 6 * 200 * 9_800_000);
    // Nothing reaching over the wall leaves it whole, as it always was.
    let plain = built(&k, &layered_wall([0, 0], [4000, 0], 2700, &CONCRETE));
    let missed = built(&k, &attached(&[reach(2000, &across(5000, 6000))], &[]));
    assert_eq!(missed.displays, plain.displays);
}

/// A floor whose edge crosses the wall at an angle (x = 3500 - y/2 mm) notches the wall along that
/// edge, as the other program does: from x = 3550 mm on the exterior face (y = -100) to 3450 mm on
/// the interior face (y = 100). The part beyond the edge is 100 000 mm² in plan (the mean of 450
/// and 550 mm, by 200), so the wall is 700 000 x 2700 + 100 000 x 2000 = 2 090 000 000 mm³.
pub fn an_angled_edge_notches_the_wall_along_it<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let floor = [[4000, -1000], [6000, -1000], [6000, 1000], [3000, 1000]];
    let b = built(&k, &attached(&[reach(2000, &floor)], &[]));
    let fine = &b.displays[0];
    assert_eq!(used(&fine.mesh), BTreeSet::from([0, 2000, 2700]));
    assert_eq!(closed_mesh_six_volume(&part_mesh(fine, 0)), 6 * 2_090_000_000);
    let notch: BTreeSet<[i64; 2]> = fine
        .mesh
        .positions
        .chunks(3)
        .filter(|p| p[2] == 2000)
        .map(|p| [p[0], p[1]])
        .collect();
    assert!(notch.contains(&[3550, -100]) && notch.contains(&[3450, 100]), "{notch:?}");
}

/// A door stands in the part it is in: in the wall cut down to 2000 mm over x 1000 to 2000, a
/// 900 by 2100 mm door at x 2500 mm is cut from the 2700 mm part, so the wall loses exactly
/// 900 x 200 x 2100 mm³.
pub fn a_door_in_an_attached_wall_is_cut_from_its_part<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let wall = attached(&[reach(2000, &across(1000, 2000))], &[]);
    let door = door_of(900, 2100, "x");
    let cut = hosting(&k, &wall, &[hosted("D-1", &door, at(&k, [2500, -150, 0]))]);
    let fine = &cut.displays[0];
    assert_eq!(
        closed_mesh_six_volume(&part_mesh(fine, 0)),
        6 * 200 * (10_100_000 - 900 * 2100)
    );
    assert_eq!(used(&fine.mesh), BTreeSet::from([0, 2000, 2100, 2700]));
}

/// A top and a base that would meet are refused in the other program's words, with the code
/// `AttachedThrough`, and nothing is built.
pub fn a_top_attached_below_the_base_is_refused<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let wall = attached(
        &[reach(300, &across(1000, 2000))],
        &[reach(500, &across(1500, 3000))],
    );
    let refused = k.build(&wall).unwrap_err();
    assert_eq!(refused.code, "AttachedThrough");
    assert_eq!(
        refused.message,
        "Joining the highlighted wall to the highlighted element moves the wall's top below its bottom or its bottom above its top, or interferes with wall joins or holes in the wall."
    );
}
