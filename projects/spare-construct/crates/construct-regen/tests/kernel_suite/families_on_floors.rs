//! Placed families on a floor or a ceiling (piece A146, job 14.17): what their voids cut from the
//! layers they reach, a hole through the whole thickness or a recess ending inside it, each layer
//! exactly its volume less what was cut; what the engine is asked to cut from each layer and the
//! cuts' faces named by the family's key; what they cut from a downturn slab edge, and nothing from
//! a thickened one they lie beside; voids that meet cut as one; and each refusal of a void the
//! floor cannot take, before the engine is asked, the same from `fits`. The volumes need an engine
//! that subtracts, what is asked and named one that answers a subtraction (voids that meet and
//! slab edges one that unites too); the refusals and a void that misses the floor need neither.

use super::{
    L_HOLE, L_OUTER, RECTANGLE, at, by_role, closed_mesh_six_volume, fall_200, floor_of,
    floor_opening, holds, hosted, hosting, part_mesh, shaped_floor, signed_six_volume, slab_edge,
    square_mm,
};
use construct_families::{Key, Recipe as FamilyRecipe};
use construct_model::geometry::{Geometry, Recipe};
use construct_params::{Length, Value as Stored};
use construct_regen::families::{self, Library};
use construct_regen::kernel::{Hosted, Kernel};
use engine_geometry::value::engine::Engine;
use serde_json::{Value, json};
use std::sync::Arc;

/// The example floor waste: a grate on a floor's top face, its void a square of its size from its
/// origin `cut_depth` down.
const WASTE: &str = include_str!("../../../construct-families/recipes/floor-waste.json");

/// The floor waste's recipe hosted on a ceiling instead, its void `cut_depth` up from its origin:
/// a recessed light's pocket.
fn light_text() -> String {
    let mut recipe: Value = serde_json::from_str(WASTE).unwrap();
    recipe["hosting"] = json!({ "host": "ceiling" });
    recipe["voids"][0]["start"] = json!("0 mm");
    recipe["voids"][0]["end"] = json!("cut_depth");
    recipe.to_string()
}

/// The floor waste stepped down on one side: its void on the `xz` plane, 100 mm across y, an L of
/// two cells, 50 mm wide and 150 mm deep left of its origin, 50 mm wide and 80 mm deep right of it.
fn step_text() -> String {
    let mut recipe: Value = serde_json::from_str(WASTE).unwrap();
    recipe["name"] = json!("Stepped waste");
    let corners = [
        (-50, -150),
        (0, -150),
        (0, -80),
        (50, -80),
        (50, 0),
        (-50, 0),
    ];
    let name = |n: usize| format!("s{n}");
    let points: Vec<Value> = corners
        .iter()
        .enumerate()
        .map(|(n, (x, z))| {
            json!({ "key": name(n), "x": format!("length:q0:{}", x * 6400),
                    "y": format!("length:q0:{}", z * 6400) })
        })
        .collect();
    let lines: Vec<Value> = (0..corners.len())
        .map(|n| json!({ "key": format!("k{n}"), "start": name(n), "end": name((n + 1) % 6) }))
        .collect();
    let fixed: Vec<Value> = (0..corners.len())
        .map(|n| json!({ "kind": "fixed", "point": name(n) }))
        .collect();
    let profile: Vec<String> = (0..corners.len()).map(|n| format!("k{n}")).collect();
    recipe["planes"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "key": "side", "base": "xz", "offset": "0 mm" }));
    recipe["sketches"].as_array_mut().unwrap().push(json!({
        "key": "step", "plane": "side", "points": points, "lines": lines, "arcs": [],
        "circles": [], "constraints": fixed
    }));
    recipe["voids"] = json!([{ "key": "cut", "sketch": "step", "profile": profile,
                               "start": "0 mm - 50 mm", "end": "50 mm" }]);
    recipe.to_string()
}

/// The families the kernels here are built with: the floor waste, the light and the stepped waste.
fn library() -> Library {
    let (light, step) = (light_text(), step_text());
    Library::read([WASTE, light.as_str(), step.as_str()]).unwrap()
}

/// A kernel over `engine` whose family source holds [`library`].
fn kernel<E: Engine + Send + 'static>(engine: E) -> Kernel<E> {
    Kernel::with_families(engine, Arc::new(library())).unwrap()
}

/// A placed copy of the family `text`, of type `ty`, its void `depth` millimetres deep.
fn placed(text: &str, ty: &str, depth: i32) -> Recipe {
    let own = FamilyRecipe::from_json(text).unwrap();
    let recipe = families::recipe(&own.content_id(), &Key::parse(ty).unwrap());
    families::with_value(
        &recipe,
        &Key::parse("cut_depth").unwrap(),
        &Stored::Length(Length::from_mm(depth)).stored(),
    )
}

/// Asks `fits` with the same families as `k` is built with.
fn fits<E: Engine + Send + 'static>(
    k: &Kernel<E>,
    floor: &Recipe,
    hosted: &[Hosted<'_>],
) -> Result<(), construct_model::geometry::GeometryError> {
    let per = i64::try_from(k.units().steps_per_mm()).unwrap();
    let placed: Vec<construct_model::geometry::Hosted<'_>> = hosted
        .iter()
        .map(|h| construct_model::geometry::Hosted {
            key: h.key,
            recipe: h.recipe,
            at: construct_model::element::Placement {
                x: h.at.x.get() / per,
                y: h.at.y.get() / per,
                z: h.at.z.get() / per,
            },
        })
        .collect();
    construct_regen::kernel::fits_with(&k.edition(), floor, &placed, &library())
}

/// A floor of a 50 mm finish over 150 mm of structure, 4 m by 3 m, and families on it: a 100 mm
/// floor waste 500 mm deep through both layers, a 150 mm one 30 mm deep, a recess in the finish,
/// and a 100 mm light on the underside 40 mm up, a pocket in the structure.
struct Model {
    floor: Recipe,
    through: Recipe,
    recess: Recipe,
    pocket: Recipe,
}

impl Model {
    fn new() -> Self {
        let light = light_text();
        Self {
            floor: floor_of(&[&RECTANGLE], &[("finish", 50), ("structure", 150)]),
            through: placed(WASTE, "w100", 500),
            recess: placed(WASTE, "w150", 30),
            pocket: placed(&light, "w100", 40),
        }
    }

    /// The three families where `k` puts them, not in the order of their keys.
    fn three<E: Engine + Send + 'static>(&self, k: &Kernel<E>) -> Vec<Hosted<'_>> {
        vec![
            hosted("F-2", &self.recess, at(k, [3000, 2000, 0])),
            hosted("L-1", &self.pocket, at(k, [2000, 1500, -200])),
            hosted("F-1", &self.through, at(k, [1000, 1000, 0])),
        ]
    }
}

/// The floor's three families cut its layers ([`Model`]): each layer's part is closed and holds,
/// exactly, its plan by its thickness less what reaches it, and the same model in another order
/// gives the same bytes.
pub fn a_family_cuts_a_hole_or_a_recess_in_each_layer_it_reaches<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let floor = Model::new();
    let cuts = floor.three(&k);
    let cut = hosting(&k, &floor.floor, &cuts);
    let plan = 4000 * 3000;
    let fine = &cut.displays[0];
    assert_eq!(fine.parts.len(), 2);
    assert_eq!(
        closed_mesh_six_volume(&part_mesh(fine, 0)),
        6 * (plan * 50 - 100 * 100 * 50 - 150 * 150 * 30),
        "the finish"
    );
    assert_eq!(
        closed_mesh_six_volume(&part_mesh(fine, 1)),
        6 * (plan * 150 - 100 * 100 * 150 - 100 * 100 * 40),
        "the structure"
    );
    let mut backwards = cuts;
    backwards.reverse();
    let again = hosting(&kernel(make()), &floor.floor, &backwards);
    assert_eq!(again.body_id(), cut.body_id());
    assert_eq!(again.displays[0].bytes(), cut.displays[0].bytes());
}

/// What the engine is asked to cut from each layer of the floor ([`Model`]) and what the cuts'
/// faces are named, whatever a cut gives: with a 100 mm floor waste 50 mm deep, to the finish's
/// underside, and a light 150 mm up, to the structure's top, besides the three. A void through a
/// layer's face reaches a step past it, one ending inside the layer is asked to its own face, and
/// one ending on a layer's face does not reach the layer past it. The through cut names its sides,
/// a recess its floor (`bottom`) and a pocket its top; a void that ends on a layer's face leaves
/// that face, the layer's, and names none of its own there. The body lists each layer's recesses
/// and the families in key order, whatever order they come in.
pub fn a_familys_cuts_are_asked_of_each_layer_it_reaches_and_named<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let floor = Model::new();
    let to_finish = placed(WASTE, "w100", 50);
    let light = light_text();
    let to_structure = placed(&light, "w100", 150);
    let mut cuts = floor.three(&k);
    cuts.push(hosted("L-2", &to_structure, at(&k, [1000, 2000, -200])));
    cuts.push(hosted("F-3", &to_finish, at(&k, [3000, 1000, 0])));
    let cut = hosting(&k, &floor.floor, &cuts);
    let named = by_role(&cut);
    for key in ["F-1", "F-2", "F-3", "L-1", "L-2"] {
        for side in 0..4 {
            let role = format!("tool({key}).cut.0.side.{side}");
            assert!(named.contains_key(&role), "{role}");
        }
    }
    for role in ["tool(F-2).cut.0.bottom", "tool(L-1).cut.0.top"] {
        assert!(named.contains_key(role), "{role}");
    }
    for role in [
        "tool(F-1).cut.0.bottom",
        "tool(F-1).cut.0.top",
        "tool(F-2).cut.0.top",
        "tool(F-3).cut.0.bottom",
        "tool(F-3).cut.0.top",
        "tool(L-1).cut.0.bottom",
        "tool(L-2).cut.0.bottom",
        "tool(L-2).cut.0.top",
    ] {
        assert!(!named.contains_key(role), "{role}");
    }
    let body: Value = serde_json::from_slice(&cut.body).unwrap();
    assert_eq!(body["cut"], json!(["F-1", "F-2", "F-3", "L-1", "L-2"]));
    let per = i64::try_from(k.units().steps_per_mm()).unwrap();
    let recesses = |layer: usize| -> Vec<(String, i64, i64)> {
        body["layers"][layer]["recesses"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| {
                (
                    r["key"].as_str().unwrap().to_owned(),
                    r["extrude"][0][2].as_i64().unwrap(),
                    r["by"][2].as_i64().unwrap(),
                )
            })
            .collect()
    };
    let through = (-50 * per - 1, 50 * per + 2);
    assert_eq!(
        recesses(0),
        [
            ("F-1".to_owned(), through.0, through.1),
            ("F-2".to_owned(), -30 * per, 30 * per + 1),
            ("F-3".to_owned(), through.0, through.1),
        ]
    );
    let through = (-200 * per - 1, 150 * per + 2);
    assert_eq!(
        recesses(1),
        [
            ("F-1".to_owned(), through.0, through.1),
            ("L-1".to_owned(), through.0, 40 * per + 1),
            ("L-2".to_owned(), through.0, through.1),
        ]
    );
    // The through cut's outline is its grate's square about its point.
    let ring = &body["layers"][0]["recesses"][0]["extrude"];
    let mut xs: Vec<i64> = (0..4).map(|c| ring[c][0].as_i64().unwrap()).collect();
    let mut ys: Vec<i64> = (0..4).map(|c| ring[c][1].as_i64().unwrap()).collect();
    xs.sort_unstable();
    ys.sort_unstable();
    assert_eq!(xs, [950 * per, 950 * per, 1050 * per, 1050 * per]);
    assert_eq!(ys, [950 * per, 950 * per, 1050 * per, 1050 * per]);
    cuts.reverse();
    let again = hosting(&kernel(make()), &floor.floor, &cuts);
    assert_eq!(again.body_id(), cut.body_id());
    assert_eq!(again.names, cut.names);
}

/// A floor 200 mm thick with a downturn edge 300 mm wide and 400 mm deep along each long side (as
/// `a_floor_with_slab_edges_is_one_solid` builds one), and floor wastes over the edge along
/// `y = 0`: one 400 mm deep ends inside the edge, a recess in it with a floor of its own; one
/// 700 mm deep goes through it, past its foot; one 200 mm deep ends on the floor's underside and
/// leaves the edge whole. Two more, 600 mm deep, each touch an edge's inner face from inside the
/// floor and cut no edge. The lowest layer's part holds, exactly, its slab and its edges less what
/// reaches them; the body lists what cut each edge, a step past the faces each void passes, and the
/// recess in the edge names its floor.
pub fn a_familys_void_under_a_floor_cuts_the_slab_edges_it_meets<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let down =
        |id: &str, plan: [[i64; 2]; 4]| slab_edge(id, "downturn", (plan, -200), (plan, -600));
    let edges = json!([
        down("e0", [[0, 0], [4000, 0], [4000, 300], [0, 300]]),
        down("e2", [[4000, 3000], [0, 3000], [0, 2700], [4000, 2700]]),
    ]);
    let floor = shaped_floor(
        floor_of(&[&RECTANGLE], &[("structure", 200)]),
        &[("edges", edges)],
    );
    let (inside, through, on, touching) = (
        placed(WASTE, "w100", 400),
        placed(WASTE, "w100", 700),
        placed(WASTE, "w100", 200),
        placed(WASTE, "w100", 600),
    );
    let cuts = [
        hosted("F-1", &inside, at(&k, [2000, 150, 0])),
        hosted("F-2", &through, at(&k, [1000, 150, 0])),
        hosted("F-3", &on, at(&k, [3000, 150, 0])),
        hosted("T-1", &touching, at(&k, [2000, 350, 0])),
        hosted("T-2", &touching, at(&k, [2000, 2650, 0])),
    ];
    let cut = hosting(&k, &floor, &cuts);
    let slab: i64 = 4000 * 3000 * 200 - 5 * 100 * 100 * 200;
    let edges: i64 = 2 * 4000 * 300 * 400 - 100 * 100 * 200 - 100 * 100 * 400;
    let six = 6 * i128::from(slab + edges);
    let mesh = &cut.displays[0].mesh;
    holds(&k, mesh, six, 2 * 12_000_000 + 14_000 * 600);
    assert_eq!(signed_six_volume(mesh), six);
    assert_eq!(cut.displays[0].parts.len(), 1);
    let body: Value = serde_json::from_slice(&cut.body).unwrap();
    let per = i64::try_from(k.units().steps_per_mm()).unwrap();
    let layer = &body["layers"][0];
    let all: Vec<String> = asked(&layer["recesses"]).into_iter().map(|r| r.0).collect();
    assert_eq!(all, ["F-1", "F-2", "F-3", "T-1", "T-2"]);
    assert_eq!(
        asked(&layer["edges"][0]["recesses"]),
        [
            ("F-1".to_owned(), -400 * per, 200 * per + 1),
            ("F-2".to_owned(), -600 * per - 1, 400 * per + 2),
        ]
    );
    assert_eq!(layer["edges"][1].get("recesses"), None, "e2");
    let named = by_role(&cut);
    assert!(named.contains_key("tool(F-1).cut.0.bottom"));
    for key in ["F-2", "F-3", "T-1", "T-2"] {
        assert!(
            !named.contains_key(&format!("tool({key}).cut.0.bottom")),
            "{key}"
        );
    }
}

/// What the engine was asked to cut, as `list` records it: each cutter's family, the height it is
/// extruded from and how far, in steps.
fn asked(list: &Value) -> Vec<(String, i64, i64)> {
    list.as_array()
        .map(|all| {
            all.iter()
                .map(|r| {
                    (
                        r["key"].as_str().unwrap().to_owned(),
                        r["extrude"][0][2].as_i64().unwrap(),
                        r["by"][2].as_i64().unwrap(),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `a_floor_with_slab_edges_is_one_solid`'s floor with its edge e0 alone: thickened along `y = 0`,
/// 400 mm wide at the slab's underside tapering to 200 mm at its foot 300 mm down, mitred at each
/// end (construct-slabs' volumes: 0.332 m3).
fn haunched() -> Recipe {
    let e0 = slab_edge(
        "e0",
        "thickened",
        ([[0, 0], [4000, 0], [3600, 400], [400, 400]], -200),
        ([[0, 0], [4000, 0], [3800, 200], [200, 200]], -500),
    );
    shaped_floor(
        floor_of(&[&RECTANGLE], &[("structure", 200)]),
        &[("edges", json!([e0]))],
    )
}

/// A void beside a thickened edge's shape, though inside the box round it, cuts no edge (piece
/// A146's review): on [`haunched`], a floor waste 400 mm deep at (150, 350) mm lies beside the
/// mitre at e0's end, where the edge is narrower than its box. It is a hole through the slab and no
/// more: the floor holds, exactly, the slab less the hole and the whole edge; the edge is asked of
/// no recess, and the waste names its sides and no floor, which no solid holds.
pub fn a_void_beside_a_thickened_edge_cuts_no_edge<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let deep = placed(WASTE, "w100", 400);
    let cut = hosting(
        &k,
        &haunched(),
        &[hosted("F-1", &deep, at(&k, [150, 350, 0]))],
    );
    let six = 6 * (4000 * 3000 * 200 - 100 * 100 * 200 + 332_000_000_i128);
    assert_eq!(signed_six_volume(&cut.displays[0].mesh), six);
    let body: Value = serde_json::from_slice(&cut.body).unwrap();
    assert_eq!(body["layers"][0]["edges"][0].get("recesses"), None);
    let named = by_role(&cut);
    for side in 0..4 {
        let role = format!("tool(F-1).cut.0.side.{side}");
        assert!(named.contains_key(&role), "{role}");
    }
    assert!(!named.contains_key("tool(F-1).cut.0.bottom"));
}

/// Voids that meet in a solid are one cutter there, united before it is subtracted (construct-
/// regen's floor builder), so no cutter's face lies on a face another cut made: in a floor 200 mm
/// thick, two floor wastes through it 50 mm apart, whose squares overlap; a waste 100 mm deep over
/// a light 100 mm up, whose voids end on each other; and the stepped waste, whose two cells share
/// some of a side. The slab holds, exactly, its volume less the union of what reaches it; the body
/// asks each second cutter of a group united with the first; and a side inside another void or
/// against another's side running the other way is not named, nor a floor or a top on another
/// void, while every other side and floor is.
pub fn voids_that_meet_are_cut_as_one<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let floor = floor_of(&[&RECTANGLE], &[("structure", 200)]);
    let (light, step) = (light_text(), step_text());
    let (through, shallow, pocket, stepped) = (
        placed(WASTE, "w100", 500),
        placed(WASTE, "w100", 100),
        placed(&light, "w100", 100),
        placed(&step, "w100", 500),
    );
    let cuts = [
        hosted("S-1", &stepped, at(&k, [3000, 1500, 0])),
        hosted("F-2", &through, at(&k, [1050, 1000, 0])),
        hosted("L-1", &pocket, at(&k, [2000, 2000, -200])),
        hosted("F-1", &through, at(&k, [1000, 1000, 0])),
        hosted("F-3", &shallow, at(&k, [2000, 2000, 0])),
    ];
    let cut = hosting(&k, &floor, &cuts);
    let gone: i128 = 150 * 100 * 200 + 50 * 100 * (150 + 80) + 100 * 100 * 200;
    let six = 6 * (4000 * 3000 * 200 - gone);
    assert_eq!(signed_six_volume(&cut.displays[0].mesh), six);
    let body: Value = serde_json::from_slice(&cut.body).unwrap();
    let united: Vec<(String, bool)> = body["layers"][0]["recesses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["key"].as_str().unwrap().to_owned(),
                r.get("united").is_some(),
            )
        })
        .collect();
    let groups = [
        ("F-1", false),
        ("F-2", true),
        ("F-3", false),
        ("L-1", true),
        ("S-1", false),
        ("S-1", true),
    ];
    let want: Vec<(String, bool)> = groups
        .iter()
        .map(|&(key, with)| (key.to_owned(), with))
        .collect();
    assert_eq!(united, want);
    let named = by_role(&cut);
    let unnamed = [
        // F-1's east side lies in F-2, F-2's west side in F-1.
        "tool(F-1).cut.0.side.1",
        "tool(F-2).cut.0.side.3",
        // The waste's floor is the light's top: a hole through.
        "tool(F-3).cut.0.bottom",
        "tool(L-1).cut.0.top",
        // The shallow cell's west side runs down the deep cell's east side.
        "tool(S-1).cut.1.side.3",
    ];
    for role in unnamed {
        assert!(!named.contains_key(role), "{role}");
    }
    let left = [
        "tool(F-1).cut.0.side.0",
        "tool(F-1).cut.0.side.2",
        "tool(F-1).cut.0.side.3",
        "tool(F-2).cut.0.side.1",
        "tool(F-3).cut.0.side.0",
        "tool(L-1).cut.0.side.0",
        // The deep cell's east side, below the shallow cell's floor.
        "tool(S-1).cut.0.side.1",
        "tool(S-1).cut.0.bottom",
        "tool(S-1).cut.1.bottom",
    ];
    for role in left {
        assert!(named.contains_key(role), "{role}");
    }
}

/// A family whose voids miss the floor's thickness, above its top or under its underside, cuts
/// nothing: the floor is built as it is with nothing hosted, and its body lists no cut.
pub fn a_family_whose_voids_miss_the_floor_cuts_nothing<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let floor = floor_of(&[&RECTANGLE], &[("structure", 200)]);
    let waste = placed(WASTE, "w100", 500);
    let light = light_text();
    let pocket = placed(&light, "w100", 40);
    let above = [
        hosted("F-1", &waste, at(&k, [1000, 1000, 500])),
        hosted("L-1", &pocket, at(&k, [2000, 1000, -240])),
    ];
    let plain = hosting(&k, &floor, &[]);
    let built = hosting(&k, &floor, &above);
    assert_eq!(built.body_id(), plain.body_id());
    assert_eq!(built.names, plain.names);
    assert!(fits(&k, &floor, &above).is_ok());
}

/// Each family's void a floor cannot take is refused before the engine is asked, naming the family
/// and why, and `fits` says the same: one outside its floor, one across its edge, one over the
/// floor's own hole, one meeting an opening, one on a sloped floor, one meeting a thickened slab
/// edge (the review's input: a waste 400 mm deep at (2000, 300) mm meets e0's sloped inner face at
/// y = 266 2/3 mm, off the grid), and a family the source does not hold. Two families' voids
/// meeting each other are not refused.
pub fn a_family_void_a_floor_cannot_take_is_refused_by_name<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    type Case<'a> = (&'a str, Recipe, Vec<Hosted<'a>>, &'a str, &'a str);
    let k = kernel(make());
    let floor = floor_of(&[&L_OUTER, &L_HOLE], &[("structure", 200)]);
    let sloped = shaped_floor(
        floor_of(&[&RECTANGLE], &[("structure", 200)]),
        &[
            ("tops", json!([[0, -40 * 6400, -40 * 6400, 0]])),
            ("depths", fall_200()),
        ],
    );
    let waste = placed(WASTE, "w100", 500);
    let deep = placed(WASTE, "w100", 400);
    let hatch = floor_opening(&square_mm(4500, 500, 5500, 1500));
    let mut unknown = waste.clone();
    unknown.args.insert(
        families::FAMILY_ARG.to_owned(),
        json!(format!("sha256:{}", "0".repeat(64))),
    );
    let on = |x: i64, y: i64| at(&k, [x, y, 0]);
    let cases: Vec<Case<'_>> = vec![
        (
            "outside",
            floor.clone(),
            vec![hosted("F-1", &waste, on(9250, 250))],
            "OpeningOutsideHost",
            "family F-1 lies outside its floor: an opening is cut wholly inside the floor it is in",
        ),
        (
            "across its edge",
            floor.clone(),
            vec![hosted("F-1", &waste, on(8000, 1000))],
            "OpeningAcrossEdge",
            "family F-1 crosses or touches the edge of its floor: it must lie wholly inside the \
             floor, clear of its edge",
        ),
        (
            "over its hole",
            floor.clone(),
            vec![hosted("F-1", &waste, on(2000, 2000))],
            "OpeningOverHole",
            "family F-1 overlaps or touches a hole of its floor's own boundary; move it clear of \
             the hole",
        ),
        (
            "meeting an opening",
            floor.clone(),
            vec![
                hosted("O-1", &hatch, on(0, 0)),
                hosted("F-1", &waste, on(5000, 1000)),
            ],
            "OpeningsOverlap",
            "family F-1 and opening O-1 overlap or touch; move one clear of the other",
        ),
        (
            "sloped",
            sloped,
            vec![hosted("F-1", &waste, on(1000, 1000))],
            "ShapedFloorCut",
            "family F-1: its voids would cut a sloped or shape-edited floor, and such a floor is \
             not cut by a family yet: put the family on a flat floor",
        ),
        (
            "meeting a thickened edge",
            haunched(),
            vec![hosted("F-1", &deep, on(2000, 300))],
            "ShapedFloorCut",
            "family F-1: its voids would cut slab edge e0, a thickened edge whose inner face \
             slopes, and such an edge is not cut by a family yet: put the family clear of the \
             edge, or make it a downturn",
        ),
        (
            "not held",
            floor.clone(),
            vec![hosted("F-1", &unknown, on(5000, 1000))],
            "FamilyMissing",
            "family sha256:0000000000000000000000000000000000000000000000000000000000000000: no \
             family recipe with this content id is loaded",
        ),
    ];
    for (case, host, hosted, code, words) in &cases {
        let error = k.build_hosting(host, hosted).expect_err(case);
        assert_eq!(&error.code, code, "{case}: {}", error.message);
        assert_eq!(error.message, *words, "{case}");
        let said = fits(&k, host, hosted).expect_err(case);
        assert_eq!(said, error, "{case}: fits says what building says");
    }
    // Two families' voids may meet: neither is refused for the other.
    let meeting = [
        hosted("F-1", &waste, on(5000, 1000)),
        hosted("F-2", &waste, on(5050, 1000)),
    ];
    assert!(fits(&k, &floor, &meeting).is_ok());
}
