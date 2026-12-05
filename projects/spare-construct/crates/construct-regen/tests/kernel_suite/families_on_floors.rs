//! Placed families on a floor or a ceiling (piece A146, job 14.17): what their voids cut from the
//! layers they reach, a hole through the whole thickness or a recess ending inside it, each layer
//! exactly its volume less what was cut; what the engine is asked to cut from each layer and the
//! cuts' faces named by the family's key; and each refusal of a void the floor cannot take, before
//! the engine is asked, the same from `fits`. The volumes need an engine that subtracts, what is
//! asked and named one that answers a subtraction; the refusals and a void that misses the floor
//! need neither.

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

/// A kernel over `engine` whose family source holds the floor waste and the light.
fn kernel<E: Engine + Send + 'static>(engine: E) -> Kernel<E> {
    let light = light_text();
    let library = Library::read([WASTE, light.as_str()]).unwrap();
    Kernel::with_families(engine, Arc::new(library)).unwrap()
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
    let light = light_text();
    let library = Library::read([WASTE, light.as_str()]).unwrap();
    construct_regen::kernel::fits_with(&k.edition(), floor, &placed, &library)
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

/// A floor 200 mm thick with a thickened edge all round (as `a_floor_with_slab_edges_is_one_solid`
/// builds it, 300 mm under the slab), and floor wastes over the edge along `y = 0`: one 400 mm deep
/// ends inside the edge, a recess in it with a floor of its own; one 700 mm deep goes through it,
/// past its foot; one 200 mm deep ends on the floor's underside and leaves the edge whole. Four
/// more, 600 mm deep, each touch the box round one edge's plan from inside the floor and cut no
/// edge. The lowest layer's part holds, exactly, its slab and its edges less what reaches them;
/// the body lists what cut each edge, a step past the faces each void passes, and the recess in
/// the edge names its floor.
pub fn a_familys_void_under_a_floor_cuts_the_slab_edges_it_meets<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let thick = |id: &str, top: [[i64; 2]; 4], foot: [[i64; 2]; 4]| {
        slab_edge(id, "thickened", (top, -200), (foot, -500))
    };
    let edges = json!([
        thick(
            "e0",
            [[0, 0], [4000, 0], [3600, 400], [400, 400]],
            [[0, 0], [4000, 0], [3800, 200], [200, 200]]
        ),
        thick(
            "e1",
            [[4000, 0], [4000, 3000], [3600, 2600], [3600, 400]],
            [[4000, 0], [4000, 3000], [3800, 2800], [3800, 200]]
        ),
        thick(
            "e2",
            [[4000, 3000], [0, 3000], [400, 2600], [3600, 2600]],
            [[4000, 3000], [0, 3000], [200, 2800], [3800, 2800]]
        ),
        thick(
            "e3",
            [[0, 3000], [0, 0], [400, 400], [400, 2600]],
            [[0, 3000], [0, 0], [200, 200], [200, 2800]]
        ),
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
        hosted("F-1", &inside, at(&k, [2000, 200, 0])),
        hosted("F-2", &through, at(&k, [1000, 100, 0])),
        hosted("F-3", &on, at(&k, [3000, 200, 0])),
        hosted("T-1", &touching, at(&k, [2000, 450, 0])),
        hosted("T-2", &touching, at(&k, [3550, 1500, 0])),
        hosted("T-3", &touching, at(&k, [2000, 2550, 0])),
        hosted("T-4", &touching, at(&k, [450, 1500, 0])),
    ];
    let cut = hosting(&k, &floor, &cuts);
    let slab: i64 = 4000 * 3000 * 200 - 7 * 100 * 100 * 200;
    let edges = 1_148_000_000 - 100 * 100 * 200 - 100 * 100 * 300;
    let six = 6 * i128::from(slab + edges);
    let mesh = &cut.displays[0].mesh;
    holds(&k, mesh, six, 2 * 12_000_000 + 14_000 * 500);
    assert_eq!(signed_six_volume(mesh), six);
    assert_eq!(cut.displays[0].parts.len(), 1);
    let body: Value = serde_json::from_slice(&cut.body).unwrap();
    let per = i64::try_from(k.units().steps_per_mm()).unwrap();
    let asked = |list: &Value| -> Vec<(String, i64, i64)> {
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
    };
    let layer = &body["layers"][0];
    let all: Vec<String> = asked(&layer["recesses"]).into_iter().map(|r| r.0).collect();
    assert_eq!(all, ["F-1", "F-2", "F-3", "T-1", "T-2", "T-3", "T-4"]);
    assert_eq!(
        asked(&layer["edges"][0]["recesses"]),
        [
            ("F-1".to_owned(), -400 * per, 200 * per + 1),
            ("F-2".to_owned(), -500 * per - 1, 300 * per + 2),
        ]
    );
    for edge in 1..4 {
        assert_eq!(layer["edges"][edge].get("recesses"), None, "e{edge}");
    }
    let named = by_role(&cut);
    assert!(named.contains_key("tool(F-1).cut.0.bottom"));
    for key in ["F-2", "F-3", "T-1"] {
        assert!(
            !named.contains_key(&format!("tool({key}).cut.0.bottom")),
            "{key}"
        );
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
/// floor's own hole, one meeting an opening, one on a sloped floor, and a family the source does
/// not hold. Two families' voids meeting each other are not refused.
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
