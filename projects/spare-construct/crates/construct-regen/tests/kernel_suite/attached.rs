//! Walls attached at their top or base on an engine (job 28.4): a concrete wall 4000 mm along x,
//! 200 mm thick about its line and 2700 mm high, its top or base attached to what reaches over
//! part of it, as the regenerator fills its recipe (`tops` and `bases`). Each layer is built in
//! parts, each from its own base to its own top, and a door is cut from the part it stands in.
//! Every corner is on a whole millimetre, so every volume is exact; each is worked out by hand in
//! the comments.

use super::{
    at, built, closed_mesh_six_volume, door_of, hosted, hosting, kernel, layered_wall, part_mesh,
    q0, seat_on,
};
use construct_model::geometry::{Geometry, Hosted as HostedAt, Mesh, Recipe};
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

/// A reach as the regenerator fills a roof's piece (piece A238): its height the plane through
/// `through` (millimetres up from the wall's base), over `outline`, both in the wall's frame.
fn sloped(through: [[i64; 3]; 3], outline: &[[i64; 2]]) -> Value {
    let corners: Vec<Value> = outline
        .iter()
        .map(|&[x, y]| json!([q0(x * MM), q0(y * MM)]))
        .collect();
    let points: Vec<Value> = through
        .iter()
        .map(|&[x, y, z]| json!([q0(x * MM), q0(y * MM), q0(z * MM)]))
        .collect();
    json!({ "through": points, "outline": corners })
}

/// The wall, with `tops` and `bases` filled.
fn attached(tops: &[Value], bases: &[Value]) -> Recipe {
    let mut wall = layered_wall([0, 0], [4000, 0], 2700, &CONCRETE);
    if !tops.is_empty() {
        wall.args
            .insert("tops".to_owned(), Value::Array(tops.to_vec()));
    }
    if !bases.is_empty() {
        wall.args
            .insert("bases".to_owned(), Value::Array(bases.to_vec()));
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
    assert_eq!(
        closed_mesh_six_volume(&part_mesh(fine, 0)),
        6 * 200 * 10_100_000
    );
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
    assert_eq!(
        closed_mesh_six_volume(&part_mesh(fine, 0)),
        6 * 200 * 11_600_000
    );
    assert_eq!(b.bounds.max, [4000, 100, 3500]);
    // Base raised: 200 x (2000 x 2700 + 2000 x 2200) = 200 x 9 800 000 mm³.
    let b = built(&k, &attached(&[], &[reach(500, &across(2000, 5000))]));
    let fine = &b.displays[0];
    assert_eq!(used(&fine.mesh), BTreeSet::from([0, 500, 2700]));
    assert_eq!(
        closed_mesh_six_volume(&part_mesh(fine, 0)),
        6 * 200 * 9_800_000
    );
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
    assert_eq!(
        closed_mesh_six_volume(&part_mesh(fine, 0)),
        6 * 2_090_000_000
    );
    let notch: BTreeSet<[i64; 2]> = fine
        .mesh
        .positions
        .chunks(3)
        .filter(|p| p[2] == 2000)
        .map(|p| [p[0], p[1]])
        .collect();
    assert!(
        notch.contains(&[3550, -100]) && notch.contains(&[3450, 100]),
        "{notch:?}"
    );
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

/// A top attached to a pitched roof's underside is one sloped face in its plane, as the other
/// program's is (construct-standard 02-walls, read in it, 2027, 12 Dec 2026), the part one solid of
/// flat faces. Rising along the wall, z = 2000 + x/4 mm: 2000 at x 0, 3000 at x 4000, so
/// 200 x 4000 x 2500 mm³. Rising across it, as under an eave, z = 3000 + y/2: 2950 on the exterior
/// face and 3050 on the interior, 200 x 4000 x 3000 mm³.
pub fn a_top_attached_to_a_pitched_roof_is_one_sloped_face<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let along = sloped(
        [[0, 0, 2000], [4000, 0, 3000], [0, 1000, 2000]],
        &across(-1000, 5000),
    );
    let b = built(&k, &attached(&[along], &[]));
    let fine = &b.displays[0];
    assert_eq!(used(&fine.mesh), BTreeSet::from([0, 2000, 3000]));
    assert_eq!(
        closed_mesh_six_volume(&part_mesh(fine, 0)),
        6 * 200 * 4000 * 2500
    );
    assert_eq!(b.bounds.min, [0, -100, 0]);
    assert_eq!(b.bounds.max, [4000, 100, 3000]);
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    let parts = body["layers"][0]["parts"].as_array().unwrap();
    assert_eq!(parts.len(), 1);
    assert_eq!(
        parts[0]["faces"].as_array().unwrap().len(),
        6,
        "its top, underside and four sides"
    );
    assert!(parts[0].get("by").is_none() && parts[0].get("extrude").is_none());
    let eave = sloped(
        [[0, 0, 3000], [1000, 0, 3000], [0, 1000, 3500]],
        &across(-1000, 5000),
    );
    let b = built(&k, &attached(&[eave], &[]));
    let fine = &b.displays[0];
    assert_eq!(used(&fine.mesh), BTreeSet::from([0, 2950, 3050]));
    assert_eq!(
        closed_mesh_six_volume(&part_mesh(fine, 0)),
        6 * 200 * 4000 * 3000
    );
}

/// A door under the pitched roof is cut from the sloped wall: the wall above, z = 2000 + x/4 mm,
/// loses exactly 900 x 200 x 2100 mm³ for a 900 by 2100 mm door at x 2500 mm.
pub fn a_door_under_a_pitched_roof_is_cut_from_the_sloped_wall<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let roof = sloped(
        [[0, 0, 2000], [4000, 0, 3000], [0, 1000, 2000]],
        &across(-1000, 5000),
    );
    let wall = attached(&[roof], &[]);
    let door = door_of(900, 2100, "x");
    let cut = hosting(&k, &wall, &[hosted("D-1", &door, at(&k, [2500, -150, 0]))]);
    let fine = &cut.displays[0];
    assert_eq!(
        closed_mesh_six_volume(&part_mesh(fine, 0)),
        6 * 200 * (4000 * 2500 - 900 * 2100)
    );
    assert_eq!(used(&fine.mesh), BTreeSet::from([0, 2000, 2100, 3000]));
}

/// A wall at an angle (3:4:5, from (0, 0) to (3000, 4000) mm, 200 mm thick: its corners at x -80,
/// 80, 2920 and 3080 mm) with its top under a roof rising z = 3000 + x/10 mm is cut below the
/// roof's lowest corner over it (2992 mm) round a door, and the sloped part above is united with
/// those cells: the door takes from it exactly what it takes from the same wall cut flat at
/// 2992 mm, and the slope adds what it adds with no door. A door reaching above that lowest corner
/// (a roof 1000 mm lower) is refused in words, as not built yet.
pub fn a_door_in_a_wall_at_an_angle_under_a_pitched_roof_is_cut_below_its_slope<
    E: Engine + Send + 'static,
>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let far = [[-2000, -2000], [6000, -2000], [6000, 6000], [-2000, 6000]];
    let wall = |top: Value| {
        let mut wall = layered_wall([0, 0], [3000, 4000], 2700, &CONCRETE);
        wall.args.insert("tops".to_owned(), Value::Array(vec![top]));
        wall
    };
    let roof = |z: i64| sloped([[0, 0, z], [10, 0, z + 1], [0, 10, z]], &far);
    let door = door_of(900, 2100, "x");
    let with_door = |wall: &Recipe| {
        let (at, seated) = seat_on(&k.edition(), wall, ("D-1", &door), ("exterior", 1000, 0));
        let list = [HostedAt {
            key: "D-1",
            recipe: &seated,
            at,
        }];
        Geometry::build_hosting(&k, wall, &list)
    };
    let six = |b: &construct_model::geometry::Built| {
        closed_mesh_six_volume(&part_mesh(&b.displays[0], 0))
    };
    let sloped_wall = wall(roof(3000));
    let flat_wall = wall(reach(2992, &far));
    let cut = with_door(&sloped_wall).unwrap();
    let (whole, flat_cut, flat_whole) = (
        built(&k, &sloped_wall),
        with_door(&flat_wall).unwrap(),
        built(&k, &flat_wall),
    );
    assert_eq!(six(&whole) - six(&cut), six(&flat_whole) - six(&flat_cut));
    assert!(
        six(&flat_whole) > six(&flat_cut),
        "the door takes something"
    );
    let heights = used(&cut.displays[0].mesh);
    for z in [0, 2100, 2992, 3008, 3292, 3308] {
        assert!(heights.contains(&z), "{z} in {heights:?}");
    }
    let body: Value = serde_json::from_slice(&cut.body).unwrap();
    let cells = body["layers"][0]["cells"].as_array().unwrap();
    assert_eq!(
        cells.iter().filter(|c| c.get("faces").is_some()).count(),
        1,
        "one sloped part"
    );
    let refused = with_door(&wall(roof(2000))).unwrap_err();
    assert_eq!(refused.code, "BadAttached");
    assert_eq!(
        refused.message,
        "an opening in a wall at an angle reaches up into its sloped top or down into its sloped base, which is not built yet"
    );
}
