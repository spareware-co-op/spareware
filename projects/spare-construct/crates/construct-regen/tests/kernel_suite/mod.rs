//! The kernel builder's suite: what Spare Construct asks of a shape built through the kernel's
//! engine seam, written over `engine_geometry`'s `Engine` trait and Construct's own `Geometry`
//! alone, so that any engine is judged by the same cases. A test file runs an engine through it by
//! calling each case with a way to make a fresh engine: this crate's `tests/kernel.rs` with a test
//! engine of its own, and the server's `tests/kernel.rs` (through `#[path]`) with the engine the
//! server links. An exact engine of the kernel's own runs the same file on the day it arrives.
//!
//! The cases: a wall of 4000 by 200 by 2700 mm along x and along y, a door of 900 by 300 by 2100 mm
//! and a block of 600 by 400 by 900 mm, each a recipe as the page and the seed write them; and the
//! wall with doors hosted in it, centred on its thickness as the seed places them (50 mm proud of
//! each side): one door to the floor, a raised opening, two doors, and the cases at the edge. The
//! cases that cut need an engine that subtracts; the refusals and the names do not reach the
//! engine's subtraction, so a test engine that only extrudes runs them too. Openings and shafts
//! (job 4.2): a plain opening cut through every layer of a layered wall beside a door, a floor
//! opening and a shaft cut through every layer of a floor, each with its volume exact, and every
//! refusal of either in its words; the cuts need an engine that subtracts and extrudes a profile
//! with holes, the refusals do not.
//!
//! Placed families (job 6.4): the library's single-swing door (`d900x2100`) and fixed window
//! (`w1200x1200`) in a three-layer wall of whole-millimetre faces, each layer losing exactly the
//! openings' volume, each family's solids exactly theirs and inside their opening; the opening
//! moving with its wall and resized with its type; and every refusal of a family that does not
//! fit, in the builder's words, the same from `fits`.
//!
//! Stairs (job 6.7): a run's side profile lofted across its width and a landing's outline
//! extruded up, each a closed solid of exactly its volume, named by its pieces' faces.
//!
//! Railings (job 14.2): a post's profile extruded up and a rail's upright section swept along its
//! piece, level or sloped, each a closed solid of exactly its volume, named by its pieces.

#![allow(
    dead_code,
    reason = "each test file that includes the suite runs the cases it needs"
)]

pub mod stacked;

use construct_model::geometry::{Built, Geometry, Mesh, Recipe};
use construct_regen::kernel::{BLOCK_ROLES, ENGINE, Hosted, Kernel, WALL_ROLES};
use engine_geometry::value::engine::Engine;
use engine_geometry::value::grid::P3;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// The persistent names of a straight wall's faces, by role, under `NameScheme v1`. Recorded:
/// a door hosted on a wall keeps its face only while these stay, so a change here is a new name
/// scheme, never an edit.
pub const WALL_NAMES: [(&str, &str); 6] = [
    ("base", "3e6bee217707ae9f30c5c0dae6f4cc2d"),
    ("end0", "e89b61a65a8238c369f27cf366582da2"),
    ("end1", "9dae105c2b0bc31fa83ec5ad954282f1"),
    ("exterior", "ea1ef69aaedba037dfde6e34608c45c1"),
    ("interior", "e0333d84c96c08f1e8fcde5b33a12518"),
    ("top", "927713314fdadf1dfdd625a7a73e8d1b"),
];

pub fn recipe(op: &str, args: Value) -> Recipe {
    Recipe::construct(op, serde_json::from_value(args).unwrap())
}

pub fn wall(length: i64, axis: &str) -> Recipe {
    recipe(
        "wall.straight",
        json!({ "length": length, "thickness": 200, "height": 2700, "axis": axis }),
    )
}

pub fn door() -> Recipe {
    recipe(
        "door.single",
        json!({ "width": 900, "thickness": 300, "height": 2100 }),
    )
}

pub fn block() -> Recipe {
    recipe(
        "block",
        json!({ "width": 600, "depth": 400, "height": 900 }),
    )
}

fn kernel<E: Engine + Send + 'static>(engine: E) -> Kernel<E> {
    Kernel::new(engine).expect("a millimetre is whole steps of the engine's grid")
}

fn built<E: Engine + Send + 'static>(k: &Kernel<E>, recipe: &Recipe) -> Built {
    k.build(recipe)
        .unwrap_or_else(|e| panic!("{} builds: {e}", recipe.op))
}

/// The roles of a built shape's names, and its names by role.
fn by_role(b: &Built) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    for n in &b.names {
        assert!(
            found.insert(n.role.clone(), n.name.clone()).is_none(),
            "two faces in the role {}",
            n.role
        );
    }
    found
}

/// A straight wall is its plan extruded by its height: its bounds are the box the stand-in gives,
/// along x and along y, and its outline is its plan.
pub fn a_straight_wall_is_its_plan_extruded<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let along_x = built(&k, &wall(4000, "x"));
    assert_eq!(along_x.bounds.min, [0, 0, 0]);
    assert_eq!(along_x.bounds.max, [4000, 200, 2700]);
    assert_eq!(
        along_x.displays[0].outline,
        vec![[0, 0], [4000, 0], [4000, 200], [0, 200]]
    );
    let along_y = built(&k, &wall(4000, "y"));
    assert_eq!(along_y.bounds.min, [0, 0, 0]);
    assert_eq!(along_y.bounds.max, [200, 4000, 2700]);
    let stand_in = construct_regen::geometry();
    for r in [wall(4000, "x"), wall(4000, "y"), door(), block()] {
        let boxed = stand_in.build(&r).unwrap();
        assert_eq!(built(&k, &r).bounds, boxed.bounds, "{}", r.op);
    }
}

/// Checks that `b`'s finest mesh is closed (with its points joined where they are equal, every
/// edge is used by two triangles, once each way, and no triangle has two corners at one point)
/// and returns six times the volume it holds, exactly, in cubic millimetres.
#[allow(
    clippy::many_single_char_names,
    reason = "the corners and edges of a triangle, as the formulas name them"
)]
pub fn closed_six_volume(b: &Built) -> i128 {
    closed_mesh_six_volume(&b.displays[0].mesh)
}

/// [`closed_six_volume`] of any one mesh.
#[allow(
    clippy::many_single_char_names,
    reason = "the corners and edges of a triangle, as the formulas name them"
)]
pub fn closed_mesh_six_volume(mesh: &Mesh) -> i128 {
    assert_eq!(mesh.positions.len() % 3, 0);
    assert_eq!(mesh.indices.len() % 3, 0);
    assert_ne!(mesh.indices, [] as [u32; 0]);
    let point = |i: u32| -> [i64; 3] {
        let i = usize::try_from(i).unwrap() * 3;
        [
            mesh.positions[i],
            mesh.positions[i + 1],
            mesh.positions[i + 2],
        ]
    };
    let mut uses: BTreeMap<([i64; 3], [i64; 3]), (u32, i32)> = BTreeMap::new();
    let mut six = 0_i128;
    for t in mesh.indices.as_chunks::<3>().0 {
        let [p, q, r] = [point(t[0]), point(t[1]), point(t[2])];
        for (u, v) in [(p, q), (q, r), (r, p)] {
            assert_ne!(u, v, "a triangle with two corners at one point");
            let entry = uses.entry((u.min(v), u.max(v))).or_default();
            entry.0 += 1;
            entry.1 += if u < v { 1 } else { -1 };
        }
        let w = |a: [i64; 3]| a.map(i128::from);
        let (p, q, r) = (w(p), w(q), w(r));
        let cross = [
            q[1] * r[2] - q[2] * r[1],
            q[2] * r[0] - q[0] * r[2],
            q[0] * r[1] - q[1] * r[0],
        ];
        six += p[0] * cross[0] + p[1] * cross[1] + p[2] * cross[2];
    }
    assert!(
        uses.values().all(|&(n, _)| n == 2),
        "an edge not used by two triangles"
    );
    assert!(
        uses.values().all(|&(_, w)| w == 0),
        "an edge used twice the same way"
    );
    six
}

/// Six times the volume a mesh of closed pieces holds, in cubic millimetres, each piece's
/// triangles facing out: the signed sum over its triangles, with no check that pieces are joined
/// (pieces drawn one by one share their sides).
pub fn pieces_six_volume(mesh: &Mesh) -> i128 {
    let point = |i: u32| -> [i128; 3] {
        let i = usize::try_from(i).unwrap() * 3;
        [0, 1, 2].map(|k| i128::from(mesh.positions[i + k]))
    };
    let mut six = 0_i128;
    for t in mesh.indices.as_chunks::<3>().0 {
        let [p, q, r] = [point(t[0]), point(t[1]), point(t[2])];
        let cross = [
            q[1] * r[2] - q[2] * r[1],
            q[2] * r[0] - q[0] * r[2],
            q[0] * r[1] - q[1] * r[0],
        ];
        six += p[0] * cross[0] + p[1] * cross[1] + p[2] * cross[2];
    }
    six
}

/// The engine's largest length tolerance, in millimetres, from the edition the builder recorded.
fn tolerance_mm<E: Engine + Send + 'static>(k: &Kernel<E>) -> f64 {
    let report = k.edition().report.expect("the engine's report");
    report
        .tolerances
        .iter()
        .filter(|t| t.unit == "m")
        .map(|t| t.value.parse::<f64>().expect("a decimal") * 1000.0)
        .fold(0.0, f64::max)
}

/// A wall built through the kernel holds the volume of its box, within the engine's stated
/// tolerance over its surface, and its mesh is closed; so do the door and the block.
#[allow(
    clippy::cast_precision_loss,
    reason = "a volume's difference set against a tolerance, both far under 2^53"
)]
pub fn the_wall_has_its_boxs_volume_and_a_closed_mesh<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let tolerance = tolerance_mm(&k);
    for (r, [a, b, c]) in [
        (wall(4000, "x"), [4000_i128, 200, 2700]),
        (wall(4000, "y"), [200, 4000, 2700]),
        (door(), [900, 300, 2100]),
        (block(), [600, 400, 900]),
    ] {
        let six = closed_six_volume(&built(&k, &r));
        let expected = 6 * a * b * c;
        let surface = 2 * (a * b + b * c + a * c);
        let allowed = 6.0 * surface as f64 * tolerance;
        assert!(
            ((six - expected).abs() as f64) <= allowed,
            "{}: six times the volume is {six}, not {expected} within {allowed}",
            r.op
        );
    }
}

/// Every face of a wall carries a persistent role name: the two sides, the top, the base and the
/// two ends, each once. The names are the recorded ones, and they stay when the wall is rebuilt,
/// lengthened or turned, so a door hosted on its exterior keeps its face. A door has a wall's
/// roles and a block an extrusion's, under names of their own operations.
pub fn every_face_carries_a_persistent_role_name<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let short = by_role(&built(&k, &wall(3000, "x")));
    let roles: BTreeSet<&str> = short.keys().map(String::as_str).collect();
    assert_eq!(roles, WALL_ROLES.into_iter().collect());
    let names: BTreeSet<&String> = short.values().collect();
    assert_eq!(names.len(), 6, "two faces share a name");
    let pinned: BTreeMap<String, String> = WALL_NAMES
        .iter()
        .map(|&(r, n)| (r.to_owned(), n.to_owned()))
        .collect();
    assert_eq!(short, pinned);
    for again in [wall(3000, "x"), wall(5000, "x"), wall(5000, "y")] {
        assert_eq!(by_role(&built(&k, &again)), short);
    }
    let again = kernel(make());
    assert_eq!(by_role(&built(&again, &wall(3000, "x"))), short);

    let door = by_role(&built(&k, &door()));
    let roles: BTreeSet<&str> = door.keys().map(String::as_str).collect();
    assert_eq!(roles, WALL_ROLES.into_iter().collect());
    assert_ne!(door["exterior"], short["exterior"]);
    let block = by_role(&built(&k, &block()));
    let roles: BTreeSet<&str> = block.keys().map(String::as_str).collect();
    assert_eq!(roles, BLOCK_ROLES.into_iter().collect());
}

/// The same model built twice, by two fresh builders, gives the same bytes: bodies, bounds,
/// names and every display record.
pub fn the_same_model_built_twice_gives_the_same_bytes<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let model = [wall(4000, "x"), wall(2500, "y"), door(), block()];
    let bytes = || {
        let k = kernel(make());
        let mut out = Vec::new();
        for r in &model {
            let b = built(&k, r);
            out.extend(b.body_id().into_bytes());
            out.extend(serde_json::to_vec(&b.bounds).unwrap());
            out.extend(serde_json::to_vec(&b.names).unwrap());
            for d in &b.displays {
                out.extend(d.bytes());
            }
        }
        out
    };
    let first = bytes();
    assert_ne!(first, [] as [u8; 0]);
    assert_eq!(first, bytes());
    let k = kernel(make());
    let b = built(&k, &model[0]);
    assert_ne!(
        b.displays[0].id(),
        b.displays[1].id(),
        "each level of detail is a record of its own"
    );
}

/// The edition is this builder's, with the engine's own report in it: its name, its version, its
/// grid step, its tolerances and which part answers each operation, word for word.
pub fn the_edition_carries_the_engines_report<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let said = make().edition();
    let k = kernel(make());
    let edition = k.edition();
    assert_eq!(edition.engine, ENGINE);
    assert_eq!(edition.name_scheme, 1);
    let report = edition.report.clone().expect("the engine's report");
    assert_eq!(report.engine, said.engine);
    assert_eq!(report.version, said.version);
    assert_eq!(report.steps_per_mm, k.units().steps_per_mm());
    assert_eq!(report.tolerances.len(), said.tolerances.len());
    for (kept, t) in report.tolerances.iter().zip(&said.tolerances) {
        assert_eq!(kept.name, t.name);
        assert_eq!(kept.unit, t.unit);
        assert_eq!(
            kept.value.parse::<f64>().unwrap().to_bits(),
            t.value.to_bits()
        );
    }
    let answers: Vec<(&str, &str, &str)> = report
        .answers
        .iter()
        .map(|a| (a.operation.as_str(), a.case.as_str(), a.by.as_str()))
        .collect();
    let given: Vec<(&str, &str, &str)> = said
        .answers
        .iter()
        .map(|a| (a.operation.as_str(), a.case.as_str(), a.by.as_str()))
        .collect();
    assert_eq!(answers, given);
    assert_ne!(edition, construct_regen::geometry().edition());
    assert_eq!(edition, kernel(make()).edition());
}

/// A recipe that can't build says why, with the codes the stand-in gives for the same recipe.
pub fn a_recipe_that_cant_build_says_why<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let stand_in = construct_regen::geometry();
    for bad in [
        recipe("stair.spiral", json!({})),
        recipe("block", json!({ "width": 1 })),
        recipe("block", json!({ "width": 0, "depth": 1, "height": 1 })),
        recipe(
            "wall.straight",
            json!({ "length": 1, "thickness": "2", "height": 1 }),
        ),
        recipe(
            "door.single",
            json!({ "width": 1, "thickness": 1, "height": -1 }),
        ),
    ] {
        let code = k.build(&bad).unwrap_err().code;
        assert_eq!(code, stand_in.build(&bad).unwrap_err().code, "{}", bad.op);
    }
    let huge = recipe(
        "block",
        json!({ "width": 200_000_000, "depth": 1, "height": 1 }),
    );
    assert_eq!(k.build(&huge).unwrap_err().code, "TooBig");
}

/// A grid line and a reference plane are datums, with no solid: the kernel's builder hands them to
/// the one datum builder, so each is built the same as by the stand-in, bytes included, and an
/// engine is never asked for one.
pub fn a_datum_is_built_as_the_stand_in_builds_it<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let stand_in = construct_regen::geometry();
    let text = |x: &str| json!(format!("length:q0:{x}"));
    for datum in [
        recipe(
            "grid.line",
            json!({ "x0": text("0"), "y0": text("0"), "x1": text("38400000"), "y1": text("0") }),
        ),
        recipe(
            "grid.arc",
            json!({ "cx": text("0"), "cy": text("0"), "radius": text("6400000"),
                    "from": "angle:0", "to": "angle:810000000" }),
        ),
        recipe("refplane.horizontal", json!({ "z": text("-1920000") })),
    ] {
        let here = k
            .build(&datum)
            .unwrap_or_else(|e| panic!("{}: {e}", datum.op));
        let there = stand_in.build(&datum).unwrap();
        assert_eq!(here, there, "{}", datum.op);
        assert_eq!(here.body_id(), there.body_id());
    }
    // One that is not as written is a failure, with the same code from both.
    let bad = recipe("grid.line", json!({ "x0": text("0") }));
    assert_eq!(k.build(&bad).unwrap_err().code, "BadDatum");
    assert_eq!(stand_in.build(&bad).unwrap_err().code, "BadDatum");
}

/// The persistent names of the faces door `D-1`'s opening makes in a straight wall, by role, under
/// `NameScheme v1`: `Created { op: the wall's, role: tool(D-1), from: [the opening's own face] }`.
/// Recorded: a reference to a reveal lands only while these stay, so a change here is a new name
/// scheme, never an edit.
pub const D1_NAMES: [(&str, &str); 4] = [
    ("tool(D-1).head", "d3d64ce857a2de69a72d29d028087078"),
    ("tool(D-1).jamb.end", "b6350eac010b7c426896ceb28b0e4eb0"),
    ("tool(D-1).jamb.start", "c604d634f5e0b6b6368855ff880da0ec"),
    ("tool(D-1).sill", "3bb75a32a59ed9793f97b8538b6183ff"),
];

/// A door of `width` by 300 by `height` mm, along `axis`.
pub fn door_of(width: i64, height: i64, axis: &str) -> Recipe {
    recipe(
        "door.single",
        json!({ "width": width, "thickness": 300, "height": height, "axis": axis }),
    )
}

/// The grid point `mm` millimetres from the wall's origin.
fn at<E: Engine + Send + 'static>(k: &Kernel<E>, mm: [i64; 3]) -> P3 {
    k.units().point(mm).unwrap()
}

/// The grid point `mm` millimetres and `steps` more steps along each axis from the wall's origin.
fn at_plus<E: Engine + Send + 'static>(k: &Kernel<E>, mm: [i64; 3], steps: [i64; 3]) -> P3 {
    let per = i64::try_from(k.units().steps_per_mm()).unwrap();
    P3::new(
        mm[0] * per + steps[0],
        mm[1] * per + steps[1],
        mm[2] * per + steps[2],
    )
    .unwrap()
}

fn hosted<'a>(key: &'a str, recipe: &'a Recipe, at: P3) -> Hosted<'a> {
    Hosted { key, recipe, at }
}

fn hosting<E: Engine + Send + 'static>(
    k: &Kernel<E>,
    wall: &Recipe,
    doors: &[Hosted<'_>],
) -> Built {
    k.build_hosting(wall, doors)
        .unwrap_or_else(|e| panic!("the wall with its doors builds: {e}"))
}

/// Checks that `mesh` is closed and that six times its volume is `expected` (six times cubic
/// millimetres), within the engine's stated tolerance over a surface of `surface` square
/// millimetres.
#[allow(
    clippy::cast_precision_loss,
    reason = "a volume's difference set against a tolerance, both far under 2^53"
)]
fn holds<E: Engine + Send + 'static>(k: &Kernel<E>, mesh: &Mesh, expected: i128, surface: i128) {
    let six = closed_mesh_six_volume(mesh);
    let allowed = 6.0 * surface as f64 * tolerance_mm(k);
    assert!(
        ((six - expected).abs() as f64) <= allowed,
        "six times the volume is {six}, not {expected} within {allowed}"
    );
}

/// Six times the volume of a box, in cubic millimetres, and its surface.
fn box_of([a, b, c]: [i128; 3]) -> (i128, i128) {
    (6 * a * b * c, 2 * (a * b + b * c + a * c))
}

/// A door hosted in a wall cuts a real opening: the wall's finest mesh is closed and holds the
/// wall less the opening, the door's width and height through the wall's thickness, whatever the
/// door's own thickness; its bounds and outline are the wall's. A door to the floor (the common
/// case) and a raised opening wholly inside the wall both build, along x and along y. The coarse
/// level is the wall before its openings were cut, closed, straying by at most half the opening's
/// width or half the wall's thickness.
pub fn a_door_cuts_a_real_opening<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let (whole, surface) = box_of([4000, 200, 2700]);
    for axis in ["x", "y"] {
        let wall = wall(4000, axis);
        let plain = built(&k, &wall);
        let place = |along: i64, up: i64| {
            if axis == "y" {
                at(&k, [-50, along, up])
            } else {
                at(&k, [along, -50, up])
            }
        };
        let to_floor = door_of(900, 2100, axis);
        let raised = door_of(800, 1000, axis);
        for (door, up, [w, h]) in [(&to_floor, 0, [900, 2100]), (&raised, 900, [800, 1000])] {
            let cut = hosting(&k, &wall, &[hosted("D-1", door, place(1000, up))]);
            assert_eq!(cut.bounds, plain.bounds, "{axis}: the wall's bounds");
            assert_eq!(cut.displays.len(), 2);
            assert_eq!(cut.displays[0].lod, 0);
            assert_eq!(cut.displays[0].deviation, 0);
            assert_eq!(cut.displays[0].outline, plain.displays[0].outline);
            let reveals = 2 * 200 * (h + w);
            holds(
                &k,
                &cut.displays[0].mesh,
                whole - 6 * w * 200 * h,
                surface + reveals,
            );
            assert_eq!(cut.displays[1].lod, 1);
            assert_eq!(
                cut.displays[1].mesh, plain.displays[1].mesh,
                "{axis}: the coarse level"
            );
            holds(&k, &cut.displays[1].mesh, whole, surface);
            assert_eq!(
                i128::from(cut.displays[1].deviation),
                (w / 2).max(100),
                "{axis}"
            );
            assert_ne!(cut.body_id(), plain.body_id());
        }
    }
}

/// A wall with two doors cuts both, one after another in the order of their keys, so the same
/// model gives the same bytes in whatever order the doors are given, and on a fresh builder: the
/// body, the bounds, the names and every display record. The body records each cutter by its
/// door's key, in that order; a wall with no doors writes none.
pub fn a_wall_with_two_doors_cuts_both_in_the_order_of_their_keys<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let wall = wall(4000, "x");
    let door = door();
    let (one, two) = (at(&k, [500, -50, 0]), at(&k, [2500, -50, 0]));
    let bytes = |b: &Built| {
        let mut out = b.body.clone();
        out.extend(serde_json::to_vec(&b.bounds).unwrap());
        out.extend(serde_json::to_vec(&b.names).unwrap());
        for d in &b.displays {
            out.extend(d.bytes());
        }
        out
    };
    let forward = hosting(
        &k,
        &wall,
        &[hosted("D-1", &door, one), hosted("D-2", &door, two)],
    );
    let backward = hosting(
        &k,
        &wall,
        &[hosted("D-2", &door, two), hosted("D-1", &door, one)],
    );
    assert_eq!(bytes(&forward), bytes(&backward));
    let fresh = kernel(make());
    let again = hosting(
        &fresh,
        &wall,
        &[hosted("D-1", &door, one), hosted("D-2", &door, two)],
    );
    assert_eq!(bytes(&forward), bytes(&again));
    let (whole, surface) = box_of([4000, 200, 2700]);
    holds(
        &k,
        &forward.displays[0].mesh,
        whole - 2 * 6 * 900 * 200 * 2100,
        surface + 2 * 2 * 200 * (900 + 2100),
    );
    let body: Value = serde_json::from_slice(&forward.body).unwrap();
    let keys: Vec<&str> = body["subtract"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["D-1", "D-2"]);
    let plain: Value = serde_json::from_slice(&built(&k, &wall).body).unwrap();
    assert!(
        plain.get("subtract").is_none(),
        "a wall without openings keeps its bytes"
    );
}

/// A cut wall keeps its six names, the recorded ones, and the faces each opening makes are named
/// by its door: its jambs and head, and its sill when the opening stands above the base, the
/// recorded names for door `D-1`. They stay when the wall is lengthened or turned and when another
/// door is added; two doors name their faces apart. The names are the builder's own, so this runs
/// on any engine whose subtraction answers, whatever shape it gives.
pub fn the_walls_names_survive_its_openings<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let door = door();
    let raised = door_of(800, 1000, "x");
    let pinned = |names: &[(&str, &str)]| -> BTreeMap<String, String> {
        names
            .iter()
            .map(|&(r, n)| (r.to_owned(), n.to_owned()))
            .collect()
    };
    let (walls, d1) = (pinned(&WALL_NAMES), pinned(&D1_NAMES));
    let floor = by_role(&hosting(
        &k,
        &wall(4000, "x"),
        &[hosted("D-1", &door, at(&k, [1000, -50, 0]))],
    ));
    let mut expected = walls.clone();
    expected.extend(d1.clone().into_iter().filter(|(r, _)| !r.ends_with("sill")));
    assert_eq!(
        floor, expected,
        "a door to the floor: the wall's six and its jambs and head"
    );
    let up = by_role(&hosting(
        &k,
        &wall(4000, "x"),
        &[hosted("D-1", &raised, at(&k, [1000, -50, 900]))],
    ));
    let mut expected = walls;
    expected.extend(d1);
    assert_eq!(up, expected, "a raised opening: its sill too");
    let longer = by_role(&hosting(
        &k,
        &wall(5000, "x"),
        &[hosted("D-1", &door, at(&k, [1000, -50, 0]))],
    ));
    assert_eq!(longer, floor, "lengthened");
    let turned = by_role(&hosting(
        &k,
        &wall(4000, "y"),
        &[hosted(
            "D-1",
            &door_of(900, 2100, "y"),
            at(&k, [-50, 1000, 0]),
        )],
    ));
    assert_eq!(turned, floor, "turned");
    let two = by_role(&hosting(
        &k,
        &wall(4000, "x"),
        &[
            hosted("D-1", &door, at(&k, [1000, -50, 0])),
            hosted("D-2", &door, at(&k, [2500, -50, 0])),
        ],
    ));
    for (role, name) in &floor {
        assert_eq!(two.get(role), Some(name), "{role} after another door");
    }
    let theirs: BTreeSet<&String> = two
        .iter()
        .filter(|(r, _)| r.starts_with("tool(D-2)."))
        .map(|(_, n)| n)
        .collect();
    assert_eq!(theirs.len(), 3);
    let names: BTreeSet<&String> = two.values().collect();
    assert_eq!(names.len(), two.len(), "two faces share a name");
}

/// The cases at the edge that are not built are refused before the engine is asked, each with a
/// code for its reason and a message that names the door: an opening wholly beside its wall's
/// end, over its top or under its base, or touching it only from outside, two openings that
/// overlap or touch, an opening with a face it makes inside the wall within the engine's
/// tolerance of a wall's face or of another opening's without being on it (named fault SC-4's
/// case, a sliver of opening at the wall's edge among them), one across its wall or beside it,
/// one key twice, a host that is not a wall, a hosted element that is not a door, a door that
/// can't build, and corners that are not whole millimetres. Nothing panics. (An opening at or past
/// an edge of its wall is cut there: `an_opening_at_its_walls_edge_cuts_it_clean_through`.)
#[allow(clippy::too_many_lines, reason = "one table of cases, each a line")]
pub fn an_opening_at_the_edge_is_refused_with_its_door_and_reason<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    type Case<'a> = (&'a str, &'a Recipe, Vec<Hosted<'a>>, &'a str, Vec<&'a str>);
    let k = kernel(make());
    let wall = wall(4000, "x");
    let door = door();
    let across = door_of(900, 2100, "y");
    let block = block();
    let bad = recipe("door.single", json!({ "thickness": 300, "height": 2100 }));
    let mm = |x: i64, z: i64| at(&k, [x, -50, z]);
    let step = |x: i64, z: i64, steps: [i64; 3]| at_plus(&k, [x, -50, z], steps);
    let one = |key, recipe, at| vec![hosted(key, recipe, at)];
    let cases: Vec<Case<'_>> = vec![
        (
            "beside end0, touching it",
            &wall,
            one("D-1", &door, mm(-900, 0)),
            "OpeningOutsideHost",
            vec!["D-1", "outside its wall"],
        ),
        (
            "beside end1, touching it",
            &wall,
            one("D-1", &door, mm(4000, 0)),
            "OpeningOutsideHost",
            vec!["D-1", "outside its wall"],
        ),
        (
            "wholly beside end1",
            &wall,
            one("D-1", &door, mm(5000, 0)),
            "OpeningOutsideHost",
            vec!["D-1", "outside its wall"],
        ),
        (
            "on the top",
            &wall,
            one("D-1", &door, mm(1000, 2700)),
            "OpeningOutsideHost",
            vec!["D-1", "outside its wall"],
        ),
        (
            "wholly under the base",
            &wall,
            one("D-1", &door, mm(1000, -2100)),
            "OpeningOutsideHost",
            vec!["D-1", "outside its wall"],
        ),
        (
            "a step of it inside end0",
            &wall,
            one("D-1", &door, step(-900, 0, [1, 0, 0])),
            "OpeningNearFace",
            vec!["D-1", "jamb.end", "end0"],
        ),
        (
            "a step of it over the base",
            &wall,
            one("D-1", &door, step(1000, -2100, [0, 0, 1])),
            "OpeningNearFace",
            vec!["D-1", "head", "base"],
        ),
        (
            "overlapping",
            &wall,
            vec![
                hosted("D-2", &door, mm(1500, 0)),
                hosted("D-1", &door, mm(1000, 0)),
            ],
            "OpeningsOverlap",
            vec!["D-1", "D-2", "overlap"],
        ),
        (
            "touching",
            &wall,
            vec![
                hosted("D-1", &door, mm(1000, 0)),
                hosted("D-2", &door, mm(1900, 0)),
            ],
            "OpeningsOverlap",
            vec!["D-1", "D-2", "touch"],
        ),
        (
            "head a step under the top",
            &wall,
            one("D-1", &door, step(1000, 600, [0, 0, -1])),
            "OpeningNearFace",
            vec!["D-1", "head", "top"],
        ),
        (
            "sill a step over the base",
            &wall,
            one("D-1", &door, step(1000, 0, [0, 0, 1])),
            "OpeningNearFace",
            vec!["D-1", "sill", "base"],
        ),
        (
            "jamb a step from end0",
            &wall,
            one("D-1", &door, step(0, 0, [1, 0, 0])),
            "OpeningNearFace",
            vec!["D-1", "jamb.start", "end0"],
        ),
        (
            "jamb a step short of end1",
            &wall,
            one("D-1", &door, step(3100, 0, [-1, 0, 0])),
            "OpeningNearFace",
            vec!["D-1", "jamb.end", "end1"],
        ),
        (
            "two openings a step apart",
            &wall,
            vec![
                hosted("D-1", &door, mm(1000, 0)),
                hosted("D-2", &door, step(1900, 0, [1, 0, 0])),
            ],
            "OpeningNearFace",
            vec!["D-1", "D-2"],
        ),
        (
            "half a millimetre off",
            &wall,
            one("D-1", &door, step(1000, 0, [3200, 0, 0])),
            "NotWholeMillimetres",
            vec!["D-1"],
        ),
        (
            "across its wall",
            &wall,
            one("D-1", &across, mm(1000, 0)),
            "OpeningAcrossWall",
            vec!["D-1"],
        ),
        (
            "beside its wall",
            &wall,
            one("D-1", &door, at(&k, [1000, 500, 0])),
            "OpeningNotInWall",
            vec!["D-1"],
        ),
        (
            "one key twice",
            &wall,
            vec![
                hosted("D-1", &door, mm(500, 0)),
                hosted("D-1", &door, mm(2500, 0)),
            ],
            "DuplicateOpening",
            vec!["D-1"],
        ),
        (
            "in a block",
            &block,
            one("D-1", &door, mm(100, 0)),
            "NotAHost",
            vec!["D-1"],
        ),
        (
            "a block hosted",
            &wall,
            one("B-1", &block, mm(1000, 0)),
            "NotAnOpening",
            vec!["B-1"],
        ),
        (
            "a door with no width",
            &wall,
            one("D-1", &bad, mm(1000, 0)),
            "MissingArgument",
            vec!["D-1"],
        ),
    ];
    for (case, host, doors, code, words) in &cases {
        let error = k.build_hosting(host, doors).expect_err(case);
        assert_eq!(&error.code, code, "{case}: {}", error.message);
        assert!(
            error.message.starts_with("door "),
            "{case}: {}",
            error.message
        );
        for word in words {
            assert!(error.message.contains(word), "{case}: {}", error.message);
        }
    }
}

/// An opening at or past an edge of its wall cuts the wall clean through there (piece A106): the
/// part outside is simply outside, and the wall keeps what the opening leaves of it. Each case is
/// worked by hand on the 4000 by 200 by 2700 mm wall (2,160,000,000 mm3), the opening through its
/// whole thickness: the level-0 mesh is closed pieces whose volume is the wall less the part of
/// the opening inside it, the opening names only the faces it makes inside the wall, and the
/// coarse level stays the uncut wall.
///
/// - over end1: a door of 900 by 2100 at 3500 mm keeps 500 mm of it inside, 500 x 200 x 2100 =
///   210,000,000 mm3 out, 1,950,000,000 left; no `jamb.end`;
/// - touching end0: at 0 mm, 900 x 200 x 2100 = 378,000,000 out, 1,782,000,000 left; no
///   `jamb.start`;
/// - through the top: 900 by 2800 at 1000 mm parts the wall in two, 900 x 200 x 2700 =
///   486,000,000 out, 1,674,000,000 left; only its jambs;
/// - below the base: 900 by 2100 at 1000 mm, 10 mm down, keeps 2090 mm of it, 900 x 200 x 2090 =
///   376,200,000 out, 1,783,800,000 left; no sill;
/// - raised: 900 by 2100 at 1000 mm, 300 mm up, 378,000,000 out, 1,782,000,000 left; a sill;
/// - past both ends and the top: 900 by 2800 at -100 mm in a 600 mm wall takes all of it: no
///   volume left, no face of its own, the wall's bounds its drawn box.
///
/// `closed` asks the level-0 mesh to be closed pieces too: an engine's subtraction that gives a
/// real solid; a test engine that keeps a cut as signed pieces is judged by the volume alone.
#[allow(
    clippy::too_many_lines,
    reason = "one table of cases, each worked by hand"
)]
pub fn an_opening_at_its_walls_edge_cuts_it_clean_through<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
    closed: bool,
) {
    type Case<'a> = (&'a str, Recipe, &'a Recipe, [i64; 2], i128, &'a [&'a str]);
    let k = kernel(make());
    let (whole, _) = box_of([4000, 200, 2700]);
    let door = door();
    let taller = door_of(900, 2800, "x");
    let tool = |role: &str| format!("tool(D-1).{role}");
    let cases: Vec<Case<'_>> = vec![
        (
            "over end1",
            wall(4000, "x"),
            &door,
            [3500, 0],
            whole - 6 * 210_000_000,
            &["jamb.start", "head"],
        ),
        (
            "touching end0",
            wall(4000, "x"),
            &door,
            [0, 0],
            whole - 6 * 378_000_000,
            &["jamb.end", "head"],
        ),
        (
            "through the top",
            wall(4000, "x"),
            &taller,
            [1000, 0],
            whole - 6 * 486_000_000,
            &["jamb.start", "jamb.end"],
        ),
        (
            "below the base",
            wall(4000, "x"),
            &door,
            [1000, -10],
            whole - 6 * 376_200_000,
            &["jamb.start", "jamb.end", "head"],
        ),
        (
            "raised",
            wall(4000, "x"),
            &door,
            [1000, 300],
            whole - 6 * 378_000_000,
            &["jamb.start", "jamb.end", "head", "sill"],
        ),
        (
            "past both ends and the top",
            wall(600, "x"),
            &taller,
            [-100, 0],
            0,
            &[],
        ),
    ];
    for (case, host, door, [x, z], six, roles) in &cases {
        let plain = built(&k, host);
        let cut = hosting(&k, host, &[hosted("D-1", door, at(&k, [*x, -50, *z]))]);
        assert_eq!(
            pieces_six_volume(&cut.displays[0].mesh),
            *six,
            "{case}: six times the volume left"
        );
        if closed && *six > 0 {
            closed_mesh_six_volume(&cut.displays[0].mesh);
        }
        if closed && *six == 0 {
            assert!(
                cut.displays[0].mesh.indices.is_empty(),
                "{case}: nothing left"
            );
        }
        assert_eq!(
            cut.displays[1].mesh, plain.displays[1].mesh,
            "{case}: the coarse level is the uncut wall"
        );
        assert_eq!(cut.displays[0].outline, plain.displays[0].outline, "{case}");
        let own: BTreeSet<String> = cut
            .names
            .iter()
            .filter(|n| n.role.starts_with("tool("))
            .map(|n| n.role.clone())
            .collect();
        let wanted: BTreeSet<String> = roles.iter().map(|r| tool(r)).collect();
        assert_eq!(own, wanted, "{case}: the faces it makes inside the wall");
        for (role, name) in WALL_NAMES {
            assert!(
                cut.names.iter().any(|n| n.role == role && n.name == name),
                "{case}: the wall keeps its {role}"
            );
        }
        if *six == 0 {
            assert_eq!(cut.bounds, plain.bounds, "{case}: its drawn box");
        }
        // The same rules without the engine say it fits.
        let at = construct_model::geometry::Hosted {
            key: "D-1",
            recipe: door,
            at: construct_model::element::Placement {
                x: *x,
                y: -50,
                z: *z,
            },
        };
        assert_eq!(
            construct_regen::kernel::fits(&k.edition(), host, &[at]),
            Ok(()),
            "{case}"
        );
    }
}

/// Named fault SC-4's case asked of the engine itself, past the builder, which refuses it: a wall
/// of 4000 by 200 by 2700 mm less a door's cutter whose head is one grid step under the wall's
/// top, inside the engine's tolerance. What the engine answers today is pinned here: its
/// subtraction keeps the sliver of one step over the head, the result's mesh closed and its six
/// volume, in cubic steps, exactly the wall less the opening (the interim register's row says so).
#[allow(
    clippy::cast_possible_truncation,
    reason = "mesh positions are whole steps under 2^40, which an i64 holds"
)]
#[allow(
    clippy::many_single_char_names,
    reason = "a box's length, thickness and height, and the engine"
)]
pub fn the_engine_keeps_a_sliver_within_its_tolerance<E: Engine>(mut e: E) {
    use engine_geometry::value::engine::Profile;
    let per = i64::try_from(
        construct_regen::kernel::Units::on(e.edition().step)
            .unwrap()
            .steps_per_mm(),
    )
    .unwrap();
    let p = |x: i64, y: i64, z: i64| P3::new(x, y, z).unwrap();
    let rect = |x0: i64, y0: i64, x1: i64, y1: i64, z: i64| Profile {
        outer: vec![p(x0, y0, z), p(x1, y0, z), p(x1, y1, z), p(x0, y1, z)],
        holes: vec![],
    };
    let (l, t, h) = (4000 * per, 200 * per, 2700 * per);
    let wall = e
        .extrude(&rect(0, 0, l, t, 0), [0, 0, h])
        .unwrap_or_else(|e| panic!("the wall: {e:?}"));
    let (x0, x1) = (1000 * per, 1900 * per);
    let head = h - 1;
    let cutter = e
        .extrude(
            &rect(x0, -100 * per, x1, 300 * per, -100 * per),
            [0, 0, head + 100 * per],
        )
        .unwrap_or_else(|e| panic!("the cutter: {e:?}"));
    let cut = e.subtract(&wall, &cutter);
    let cut = cut.unwrap_or_else(|e| panic!("the engine refused the cut: {e:?}"));
    let mesh = e
        .mesh(&cut)
        .unwrap_or_else(|e| panic!("the cut's mesh: {e:?}"));
    let positions = mesh
        .positions
        .iter()
        .flat_map(|q| q.map(|c| c as i64))
        .collect();
    let indices = mesh.triangles.iter().flatten().copied().collect();
    let six = closed_mesh_six_volume(&Mesh { positions, indices });
    let (l, t, h, w, head) = (
        i128::from(l),
        i128::from(t),
        i128::from(h),
        i128::from(x1 - x0),
        i128::from(head),
    );
    assert_eq!(
        six,
        6 * (l * t * h - w * t * head),
        "the sliver is kept exactly"
    );
}

/// A filled floor recipe (construct-slabs' `filled` form): `loops` of corners `(edge ID, x, y)` in
/// whole millimetres, the outer loop anticlockwise and each hole clockwise, written in grid steps;
/// and `layers` from the top down, `(function, thickness in mm)`, each of one material.
pub fn floor_of(loops: &[&[(&str, i64, i64)]], layers: &[(&str, i64)]) -> Recipe {
    let steps = |mm: i64| mm * 6400;
    let loops: Vec<Value> = loops
        .iter()
        .map(|ring| {
            Value::Array(
                ring.iter()
                    .map(|&(id, x, y)| json!({ "id": id, "at": [steps(x), steps(y)] }))
                    .collect(),
            )
        })
        .collect();
    let layers: Vec<Value> = layers
        .iter()
        .map(|&(function, mm)| {
            json!({ "function": function, "material": "concrete-regular", "thickness": steps(mm) })
        })
        .collect();
    recipe("floor", json!({ "loops": loops, "layers": layers }))
}

/// A 4 m by 3 m rectangle, its edges `e0` to `e3` anticlockwise from the origin.
pub const RECTANGLE: [(&str, i64, i64); 4] = [
    ("e0", 0, 0),
    ("e1", 4000, 0),
    ("e2", 4000, 3000),
    ("e3", 0, 3000),
];

/// The L-shaped floor of construct-slabs' tests: 8 m along x by 4 m, and 4 m by 4 m more above
/// its left half, 48 m2, its edges `e0` to `e5`.
pub const L_OUTER: [(&str, i64, i64); 6] = [
    ("e0", 0, 0),
    ("e1", 8000, 0),
    ("e2", 8000, 4000),
    ("e3", 4000, 4000),
    ("e4", 4000, 8000),
    ("e5", 0, 8000),
];

/// Its 2 m square hole at (1 m, 1 m), clockwise as the builder takes it (construct-slabs'
/// `Boundary::profile`), its edges `h0` to `h3` as drawn, so 44 m2 of floor in all.
pub const L_HOLE: [(&str, i64, i64); 4] = [
    ("h3", 1000, 1000),
    ("h2", 1000, 3000),
    ("h1", 3000, 3000),
    ("h0", 3000, 1000),
];

/// Six times the signed volume a mesh holds, in cubic millimetres, closed or not: the sum over
/// its triangles, which adds up shell by shell.
pub fn signed_six_volume(mesh: &Mesh) -> i128 {
    let point = |i: u32| -> [i128; 3] {
        let i = usize::try_from(i).unwrap() * 3;
        [
            i128::from(mesh.positions[i]),
            i128::from(mesh.positions[i + 1]),
            i128::from(mesh.positions[i + 2]),
        ]
    };
    let mut six = 0_i128;
    for t in mesh.indices.as_chunks::<3>().0 {
        let [p, q, r] = [point(t[0]), point(t[1]), point(t[2])];
        let cross = [
            q[1] * r[2] - q[2] * r[1],
            q[2] * r[0] - q[0] * r[2],
            q[0] * r[1] - q[1] * r[0],
        ];
        six += p[0] * cross[0] + p[1] * cross[1] + p[2] * cross[2];
    }
    six
}

/// The heights a mesh's points stand at, lowest first.
fn heights(mesh: &Mesh) -> BTreeSet<i64> {
    mesh.positions
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| p[2])
        .collect()
}

/// A rectangle floor is its plan extruded from its bottom face up to its top at 0: one layer is
/// one closed solid of its volume, its bounds the stand-in's box; its faces are named `top`,
/// `bottom` and a side per edge, the same names however long its edges; two layers are two
/// solids one under the other, `face.1` between them, the body listing each.
pub fn a_rectangle_floor_is_its_layers<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let one = floor_of(&[&RECTANGLE], &[("structure", 200)]);
    let b = built(&k, &one);
    assert_eq!(b.bounds.min, [0, 0, -200]);
    assert_eq!(b.bounds.max, [4000, 3000, 0]);
    assert_eq!(
        b.bounds,
        construct_regen::geometry().build(&one).unwrap().bounds
    );
    assert_eq!(
        b.displays[0].outline,
        vec![[0, 0], [4000, 0], [4000, 3000], [0, 3000]]
    );
    let (six, surface) = box_of([4000, 3000, 200]);
    holds(&k, &b.displays[0].mesh, six, surface);
    assert_eq!(b.displays[0].mesh, b.displays[1].mesh);
    let names = by_role(&b);
    let roles: BTreeSet<&str> = names.keys().map(String::as_str).collect();
    assert_eq!(
        roles,
        BTreeSet::from(["top", "bottom", "side.e0", "side.e1", "side.e2", "side.e3"])
    );
    let wider = [
        ("e0", 0, 0),
        ("e1", 5000, 0),
        ("e2", 5000, 3000),
        ("e3", 0, 3000),
    ];
    assert_eq!(
        by_role(&built(&k, &floor_of(&[&wider], &[("structure", 150)]))),
        names,
        "a floor keeps its faces' names when its edges and its thickness change"
    );
    let wall = by_role(&built(&k, &wall(4000, "x")));
    assert!(names.values().all(|n| !wall.values().any(|w| w == n)));

    let two = built(
        &k,
        &floor_of(&[&RECTANGLE], &[("finish", 50), ("structure", 150)]),
    );
    assert_eq!(two.bounds.min, [0, 0, -200]);
    assert_eq!(
        heights(&two.displays[0].mesh),
        BTreeSet::from([-200, -50, 0])
    );
    assert_eq!(
        signed_six_volume(&two.displays[0].mesh),
        6 * 4000 * 3000 * 200
    );
    // Each layer is a part, top first, in its material: its own triangles of the mesh, between
    // its faces, the outer loop seen from above.
    let parts = &two.displays[0].parts;
    let functions: Vec<&str> = parts.iter().map(|p| p.function.as_str()).collect();
    assert_eq!(functions, ["finish", "structure"]);
    assert!(parts.iter().all(|p| p.material == "concrete-regular"));
    assert!(parts.iter().all(|p| p.outline == two.displays[0].outline));
    let mesh = &two.displays[0].mesh;
    let mut next = 0;
    for (part, faces) in parts.iter().zip([[-50, 0], [-200, -50]]) {
        let [first, count] = part.triangles;
        assert_eq!(first, next, "{}", part.function);
        next = first + count;
        let from = usize::try_from(first).unwrap() * 3;
        let to = usize::try_from(next).unwrap() * 3;
        let at: BTreeSet<i64> = mesh.indices[from..to]
            .iter()
            .map(|&i| mesh.positions[usize::try_from(i).unwrap() * 3 + 2])
            .collect();
        assert_eq!(at, BTreeSet::from(faces), "{}", part.function);
    }
    assert_eq!(usize::try_from(next).unwrap() * 3, mesh.indices.len());
    assert_eq!(two.displays[1].parts, *parts);
    let names = by_role(&two);
    assert!(
        names.contains_key("face.1") && names.len() == 7,
        "{names:?}"
    );
    let body: Value = serde_json::from_slice(&two.body).unwrap();
    let layers = body["layers"].as_array().unwrap();
    assert_eq!(layers.len(), 2);
    assert_eq!(layers[0]["function"], "finish");
    assert_eq!(layers[0]["by"], json!([0, 0, 50 * 6400]));
    assert_eq!(layers[1]["extrude"][0], json!([0, 0, -200 * 6400]));
    assert!(layers[0].get("holes").is_none());
    let again = built(
        &kernel(make()),
        &floor_of(&[&RECTANGLE], &[("finish", 50), ("structure", 150)]),
    );
    assert_eq!(again.body_id(), two.body_id());
    assert_eq!(again.displays[0].bytes(), two.displays[0].bytes());
}

/// The L-shaped floor with a hole, on an engine that extrudes a profile with holes: one layer is
/// one closed solid of 44 m2 by its thickness, within the engine's tolerance, its outline the
/// outer loop and its bounds the box around it; its sides are named by the edges of both loops;
/// two layers hold the volume of both, `face.1` between them.
pub fn an_l_shaped_floor_with_a_hole_is_its_layers<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let one = floor_of(&[&L_OUTER, &L_HOLE], &[("structure", 200)]);
    let b = built(&k, &one);
    assert_eq!(b.bounds.min, [0, 0, -200]);
    assert_eq!(b.bounds.max, [8000, 8000, 0]);
    assert_eq!(
        b.bounds,
        construct_regen::geometry().build(&one).unwrap().bounds
    );
    assert_eq!(
        b.displays[0].outline,
        L_OUTER.iter().map(|&(_, x, y)| [x, y]).collect::<Vec<_>>()
    );
    let area = 44_000_000_i128;
    let perimeter = 40_000_i128;
    holds(
        &k,
        &b.displays[0].mesh,
        6 * area * 200,
        2 * area + perimeter * 200,
    );
    let names = by_role(&b);
    assert_eq!(names.len(), 2 + 6 + 4, "{names:?}");
    for edge in ["e0", "e5", "h0", "h3"] {
        assert!(names.contains_key(&format!("side.{edge}")), "{edge}");
    }
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    assert_eq!(body["layers"][0]["holes"][0].as_array().unwrap().len(), 4);

    let two = built(
        &k,
        &floor_of(&[&L_OUTER, &L_HOLE], &[("finish", 50), ("structure", 150)]),
    );
    assert_eq!(
        heights(&two.displays[0].mesh),
        BTreeSet::from([-200, -50, 0])
    );
    assert_eq!(signed_six_volume(&two.displays[0].mesh), 6 * area * 200);
    assert!(by_role(&two).contains_key("face.1"));
}

/// The depths (construct-slabs' `filled` form, piece A113) of one 200 mm layer falling 40 mm over
/// 4 m, 1 in 100, measured square to the slope: 200 mm x sqrt(1.0001) = 1,280,063.998 steps,
/// rounded once to 1,280,064 (200.01 mm).
pub fn fall_200() -> Value {
    json!([0, 1_280_064])
}

/// A filled floor recipe of a sloped floor or one with slab edges (construct-slabs' `filled` form,
/// version 2): `floor_of`'s with `extra` arguments, every length in whole millimetres written
/// in grid steps by the caller.
pub fn shaped_floor(base: Recipe, extra: &[(&str, Value)]) -> Recipe {
    let mut recipe = base;
    recipe.op_version = 2;
    for (key, value) in extra {
        recipe.args.insert((*key).to_owned(), value.clone());
    }
    recipe
}

/// A slab edge's filled form: its edge, its kind, its plan at the underside `top` at height
/// `under` and at its foot at `foot`, all in whole millimetres.
pub fn slab_edge(
    id: &str,
    kind: &str,
    (top, under): ([[i64; 2]; 4], i64),
    (foot, down): ([[i64; 2]; 4], i64),
) -> Value {
    let at = |p: &[[i64; 2]; 4], z: i64| -> Vec<[i64; 3]> {
        p.iter()
            .map(|&[x, y]| [x * 6400, y * 6400, z * 6400])
            .collect()
    };
    json!({ "id": id, "kind": kind, "top": at(&top, under), "foot": at(&foot, down) })
}

/// A rectangle floor falling 40 mm towards x (construct-slabs' tops: 0 at x = 0, -40 mm at
/// x = 4 m), of a 50 mm and a 150 mm layer measured square to the slope (piece A113: their faces
/// 50 mm and 200 mm x sqrt(1.0001), rounded once to 320,016 and 1,280,064 steps): each layer is
/// the rectangle lifted onto the sloped plane at its bottom face's depth and lofted straight up to
/// its top face's; its corners stand at 0 and -40 mm on top and 200.01 and 240.01 mm below, drawn
/// at the nearest millimetre, so the drawn floor holds 12 m2 by 200 mm; its bounds are the
/// stand-in's box, rounded outward to 241 mm deep; it keeps a flat floor's names; and the body
/// lists each layer's sloped profile.
pub fn a_sloped_floor_is_its_layers<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let flat = floor_of(&[&RECTANGLE], &[("finish", 50), ("structure", 150)]);
    let tops = json!([[0, -40 * 6400, -40 * 6400, 0]]);
    let depths = json!([0, 320_016, 1_280_064]);
    let sloped = shaped_floor(flat.clone(), &[("tops", tops), ("depths", depths)]);
    let b = built(&k, &sloped);
    assert_eq!(b.bounds.min, [0, 0, -241]);
    assert_eq!(b.bounds.max, [4000, 3000, 0]);
    assert_eq!(
        b.bounds,
        construct_regen::geometry().build(&sloped).unwrap().bounds
    );
    let area = 12_000_000_i128;
    // One layer is one closed solid; two are two shells sharing a face, measured together.
    let one = floor_of(&[&RECTANGLE], &[("structure", 200)]);
    let tops_one = json!([[0, -40 * 6400, -40 * 6400, 0]]);
    let single = built(
        &k,
        &shaped_floor(one, &[("tops", tops_one), ("depths", fall_200())]),
    );
    holds(
        &k,
        &single.displays[0].mesh,
        6 * area * 200,
        2 * area + 14_000 * 240,
    );
    assert_eq!(signed_six_volume(&b.displays[0].mesh), 6 * area * 200);
    assert_eq!(
        heights(&b.displays[0].mesh),
        BTreeSet::from([-240, -200, -90, -50, -40, 0])
    );
    assert_eq!(by_role(&b), by_role(&built(&k, &flat)));
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    // The screed's bottom at the low end: 40 mm down, and its 320,016 steps under that.
    assert_eq!(
        body["layers"][0]["extrude"][1],
        json!([4000 * 6400, 0, -40 * 6400 - 320_016])
    );
    assert_eq!(body["layers"][0]["by"], json!([0, 0, 320_016]));
    assert_eq!(body["layers"][0]["lofted"], json!(true));

    // The L-shaped floor with its hole, sloped along its diagonal from 100 mm at the origin
    // falling 160 mm to (8 m, 8 m): z = 100 - (x + y) / 100 mm at each corner, the hole cut
    // through each layer; 1 in 100 along x and along y, so its 200 mm layer is 200 mm x
    // sqrt(1.0002) -> 1,280,128 steps (200.02 mm) deep, drawn as 44 m2 by 200 mm, its bounds
    // rounded outward to 221 mm below its lowest corner's 20 mm.
    let z = |x: i64, y: i64| (100 - (x + y) / 100) * 6400;
    let ring = |r: &[(&str, i64, i64)]| r.iter().map(|&(_, x, y)| z(x, y)).collect::<Vec<_>>();
    let tops = json!([ring(&L_OUTER), ring(&L_HOLE)]);
    let l = floor_of(&[&L_OUTER, &L_HOLE], &[("structure", 200)]);
    let depths = json!([0, 1_280_128]);
    let b = built(&k, &shaped_floor(l, &[("tops", tops), ("depths", depths)]));
    assert_eq!(b.bounds.max[2], 100);
    assert_eq!(b.bounds.min[2], -221);
    assert_eq!(signed_six_volume(&b.displays[0].mesh), 6 * 44_000_000 * 200);
}

/// The 4 m by 3 m rectangle's top shape-edited (job 14.15): a waste at its middle 20 mm down, so
/// four triangles round it, each sharing an edge with the one before, as construct-slabs' `Top`
/// gives them; of a 50 mm and a 150 mm layer, the first marked variable when `variable`. Its face
/// depths (piece A113): every corner meets a triangle falling 1 in 75 and one falling 1 in 100,
/// so `1 + g^2` is 7201/7200 under each, and the faces following the top lie 50 mm and 200 mm x
/// sqrt(7201/7200) down, rounded once to 320,022 and 1,280,089 steps; with the screed variable
/// only the top face follows.
pub fn edited_floor(variable: bool) -> Recipe {
    let mut recipe = floor_of(&[&RECTANGLE], &[("finish", 50), ("structure", 150)]);
    recipe.op_version = 3;
    let at = |x: i64, y: i64, z: i64| [x * 6400, y * 6400, z * 6400];
    let waste = at(2000, 1500, -20);
    let faces = json!([
        [at(0, 0, 0), at(4000, 0, 0), waste],
        [at(4000, 0, 0), at(4000, 3000, 0), waste],
        [at(4000, 3000, 0), at(0, 3000, 0), waste],
        [at(0, 3000, 0), at(0, 0, 0), waste],
    ]);
    recipe.args.insert("faces".to_owned(), faces);
    let corner = if variable {
        json!([0])
    } else {
        json!([0, 320_022, 1_280_089])
    };
    let under = vec![json!([&corner, &corner, &corner]); 4];
    recipe
        .args
        .insert("face_depths".to_owned(), Value::Array(under));
    if variable {
        recipe.args.get_mut("layers").unwrap()[0]["variable"] = json!(true);
    }
    recipe
}

/// A shape-edited floor (job 14.15): each layer that follows the top is its triangles lofted down
/// by its faces' depths under each corner (measured square to the top, piece A113) and united, so
/// with every layer following, the floor is 220.0139 mm deep under the waste (its bounds rounded
/// outward to 221 mm) and, drawn at the nearest millimetre, holds 12 m2 by 200 mm; with the
/// screed variable, the bottom is flat 200 mm down, and the floor holds 12 m2 by 200 mm less the
/// pyramid the waste takes, a third of 12 m2 by 20 mm. Either way its bounds are the stand-in's
/// box, its faces keep a flat floor's names, and the body lists each layer's lofts.
pub fn a_shape_edited_floor_is_its_triangles<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let area = 12_000_000_i128;
    let follows = edited_floor(false);
    let b = built(&k, &follows);
    assert_eq!(
        (b.bounds.min, b.bounds.max),
        ([0, 0, -221], [4000, 3000, 0])
    );
    assert_eq!(
        b.bounds,
        construct_regen::geometry().build(&follows).unwrap().bounds
    );
    assert_eq!(signed_six_volume(&b.displays[0].mesh), 6 * area * 200);
    let flat = floor_of(&[&RECTANGLE], &[("finish", 50), ("structure", 150)]);
    assert_eq!(by_role(&b), by_role(&built(&k, &flat)));
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    assert_eq!(body["layers"][0]["faces"].as_array().unwrap().len(), 4);
    assert_eq!(body["layers"][1]["faces"].as_array().unwrap().len(), 4);

    let fills = edited_floor(true);
    let b = built(&k, &fills);
    assert_eq!(
        (b.bounds.min, b.bounds.max),
        ([0, 0, -200], [4000, 3000, 0])
    );
    assert_eq!(
        b.bounds,
        construct_regen::geometry().build(&fills).unwrap().bounds
    );
    assert_eq!(
        signed_six_volume(&b.displays[0].mesh),
        6 * (area * 200 - 80_000_000)
    );
    // The concrete below the variable screed is the flat floor's own extrusion.
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    assert_eq!(body["layers"][0]["faces"].as_array().unwrap().len(), 4);
    assert!(body["layers"][1].get("faces").is_none());
    assert_eq!(body["layers"][1]["extrude"][0], json!([0, 0, -200 * 6400]));
}

/// A rectangle floor 200 mm thick with a thickened edge all round, 400 mm wide at its underside
/// tapering to 200 mm at its foot 300 mm down, mitred at each corner: one solid, the slab united
/// with the four pieces (construct-slabs' volumes: 1.148 m3 of edges), its faces named
/// `edge.<edge ID>` besides the slab's; and a single 300 by 400 mm downturn, square at its ends.
pub fn a_floor_with_slab_edges_is_one_solid<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let flat = floor_of(&[&RECTANGLE], &[("structure", 200)]);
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
    let all_round = shaped_floor(flat.clone(), &[("edges", edges)]);
    let b = built(&k, &all_round);
    assert_eq!(b.bounds.min, [0, 0, -500]);
    assert_eq!(
        b.bounds,
        construct_regen::geometry()
            .build(&all_round)
            .unwrap()
            .bounds
    );
    let slab = 12_000_000_i128 * 200;
    let six = 6 * (slab + 1_148_000_000);
    holds(&k, &b.displays[0].mesh, six, 2 * 12_000_000 + 14_000 * 500);
    assert_eq!(signed_six_volume(&b.displays[0].mesh), six);
    assert_eq!(b.displays[0].parts.len(), 1);
    let names = by_role(&b);
    for edge in ["e0", "e1", "e2", "e3"] {
        assert!(names.contains_key(&format!("edge.{edge}")), "{edge}");
    }
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    assert_eq!(body["layers"][0]["edges"].as_array().unwrap().len(), 4);
    assert_eq!(
        body["layers"][0]["edges"][0]["loft"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    let down = slab_edge(
        "e0",
        "downturn",
        ([[0, 0], [4000, 0], [4000, 300], [0, 300]], -200),
        ([[0, 0], [4000, 0], [4000, 300], [0, 300]], -600),
    );
    let one = built(&k, &shaped_floor(flat, &[("edges", json!([down]))]));
    let six = 6 * (slab + 4000 * 300 * 400);
    assert_eq!(signed_six_volume(&one.displays[0].mesh), six);
    let body: Value = serde_json::from_slice(&one.body).unwrap();
    assert_eq!(
        body["layers"][0]["edges"][0]["by"],
        json!([0, 0, 400 * 6400])
    );
}

/// The default partition's layers (construct-walls' `wall-partition-stud-90`), from the exterior:
/// function, material and thickness in grid steps (12.5 mm, 90 mm, 12.5 mm; 115 mm in all).
pub const PARTITION: [(&str, &str, i64); 3] = [
    ("finish", "plasterboard-gypsum", 80_000),
    ("structure", "timber-douglas-fir", 576_000),
    ("finish", "plasterboard-gypsum", 80_000),
];

/// A stored length of `steps` grid steps, as a filled recipe holds it.
pub fn q0(steps: i64) -> String {
    construct_params::Value::Length(construct_params::Length::from_steps(steps)).stored()
}

/// A filled `wall.layered` recipe: its line from `start` to `end` and its height in whole
/// millimetres, and `layers` (function, material, thickness in steps) laid out from the exterior
/// face, centred on the line (the wall centreline as its location line).
pub fn layered_wall(
    start: [i64; 2],
    end: [i64; 2],
    height: i64,
    layers: &[(&str, &str, i64)],
) -> Recipe {
    layered_wall_side(start, end, height, layers, 1)
}

/// [`layered_wall`] flipped: its exterior on the left of its line, every offset negated.
pub fn layered_wall_flipped(
    start: [i64; 2],
    end: [i64; 2],
    height: i64,
    layers: &[(&str, &str, i64)],
) -> Recipe {
    layered_wall_side(start, end, height, layers, -1)
}

fn layered_wall_side(
    start: [i64; 2],
    end: [i64; 2],
    height: i64,
    layers: &[(&str, &str, i64)],
    side: i64,
) -> Recipe {
    let total: i64 = layers.iter().map(|l| l.2).sum();
    let mut face = total / 2;
    let mut listed = Vec::new();
    for &(function, material, thickness) in layers {
        listed.push(json!({
            "function": function, "material": material,
            "exterior": q0(side * face), "interior": q0(side * (face - thickness)),
        }));
        face -= thickness;
    }
    let mm = |v: i64| q0(v * 6400);
    recipe(
        "wall.layered",
        json!({
            "start": [mm(start[0]), mm(start[1])],
            "end": [mm(end[0]), mm(end[1])],
            "height": mm(height),
            "layers": listed,
        }),
    )
}

/// The default partition, 4000 mm long from the origin along x (or y), 2700 mm high.
pub fn partition(axis: &str) -> Recipe {
    let end = if axis == "y" { [0, 4000] } else { [4000, 0] };
    layered_wall([0, 0], end, 2700, &PARTITION)
}

/// One part's triangles of a display, as a mesh of their own.
pub fn part_mesh(display: &construct_model::geometry::Display, at: usize) -> Mesh {
    let [first, count] = display.parts[at].triangles;
    let (first, count) = (first as usize * 3, count as usize * 3);
    Mesh {
        positions: display.mesh.positions.clone(),
        indices: display.mesh.indices[first..first + count].to_vec(),
    }
}

/// A layered wall is one solid per layer: each layer's part of the finest display is a closed
/// mesh holding its layer's box, its faces each the nearest millimetre (12.5 mm lies 0.5 mm from
/// one, so the level strays by 1 mm), and the parts are listed from the exterior with their
/// materials and functions. Along x the exterior is on the right, at y below zero; along y at x
/// above zero. Its bounds are rounded outward, the stand-in's for the same recipe, and the body
/// lists what each layer asked of the engine, exactly in steps. Its names are the six roles and
/// the two faces between its layers, the same however long the wall is, and as
/// `construct_regen::kernel::names` gives them without building.
pub fn a_layered_wall_is_one_solid_per_layer<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let stand_in = construct_regen::geometry();
    for (axis, min, max) in [
        ("x", [0, -58, 0], [4000, 58, 2700]),
        ("y", [-58, 0, 0], [58, 4000, 2700]),
    ] {
        let wall = partition(axis);
        let b = built(&k, &wall);
        assert_eq!(b.bounds.min, min, "{axis}");
        assert_eq!(b.bounds.max, max, "{axis}");
        assert_eq!(b.bounds, stand_in.build(&wall).unwrap().bounds, "{axis}");
        let fine = &b.displays[0];
        assert_eq!(fine.deviation, 1, "{axis}: 12.5 mm is not on a millimetre");
        assert_eq!(fine.parts.len(), 3);
        let held: Vec<(&str, &str)> = fine
            .parts
            .iter()
            .map(|p| (p.function.as_str(), p.material.as_str()))
            .collect();
        let layers: Vec<(&str, &str)> = PARTITION.iter().map(|l| (l.0, l.1)).collect();
        assert_eq!(held, layers);
        // The faces at 57.5 and 45 mm from the line, each to its nearest millimetre: 13, 90 and
        // 13 mm thick.
        for (at, thick) in [(0, 13), (1, 90), (2, 13)] {
            let (whole, surface) = box_of([4000, thick, 2700]);
            holds(&k, &part_mesh(fine, at), whole, surface);
        }
        let parts: u32 = fine.parts.iter().map(|p| p.triangles[1]).sum();
        assert_eq!(
            parts as usize * 3,
            fine.mesh.indices.len(),
            "every triangle is a layer's"
        );
        assert_eq!(
            b.displays[1].mesh, fine.mesh,
            "no openings: one mesh at both levels"
        );
        let body: Value = serde_json::from_slice(&b.body).unwrap();
        let asked = body["layers"].as_array().unwrap();
        assert_eq!(asked.len(), 3);
        assert_eq!(asked[1]["material"], "timber-douglas-fir");
        assert_eq!(asked[1]["by"], json!([0, 0, 2700 * 6400]));
        assert!(body.get("subtract").is_none());
        let named = by_role(&b);
        let roles: Vec<&str> = named.keys().map(String::as_str).collect();
        assert_eq!(
            roles,
            [
                "base", "end0", "end1", "exterior", "face.1", "face.2", "interior", "top"
            ]
        );
        assert_eq!(construct_regen::kernel::names(&wall).unwrap(), b.names);
        let longer = layered_wall([0, 0], [6000, 0], 3000, &PARTITION);
        assert_eq!(
            by_role(&built(&k, &longer)),
            named,
            "names stay when it is lengthened"
        );
    }
    // Along x the exterior plasterboard is the layer at y below zero.
    let b = built(&k, &partition("x"));
    let exterior = part_mesh(&b.displays[0], 0);
    let ys: BTreeSet<i64> = exterior
        .indices
        .iter()
        .map(|&i| exterior.positions[i as usize * 3 + 1])
        .collect();
    assert_eq!(ys, BTreeSet::from([-58, -45]));
}

/// A door hosted in a layered wall cuts its opening through every layer: each layer's part of the
/// finest display is closed and holds its layer less the opening's width and height through its
/// thickness; the coarse level is the wall before its openings, straying by half the opening's
/// width and the rounding; the opening's faces are named by its door as in the old box; the body
/// records its cutter once, by the door's key. Along x and along y.
pub fn a_door_cuts_every_layer_of_a_layered_wall<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    for axis in ["x", "y"] {
        let wall = partition(axis);
        let plain = built(&k, &wall);
        let door = door_of(900, 2100, axis);
        // A door 300 mm thick from 150 mm outside the exterior face: the opening goes through the
        // whole wall whatever the door's own thickness.
        let place = if axis == "y" {
            [-150, 1000, 0]
        } else {
            [1000, -150, 0]
        };
        let cut = hosting(&k, &wall, &[hosted("D-1", &door, at(&k, place))]);
        assert_eq!(cut.bounds, plain.bounds, "{axis}");
        let fine = &cut.displays[0];
        assert_eq!(fine.parts.len(), 3);
        for (at, thick) in [(0, 13), (1, 90), (2, 13)] {
            let (whole, surface) = box_of([4000, thick, 2700]);
            holds(
                &k,
                &part_mesh(fine, at),
                whole - 6 * 900 * thick * 2100,
                surface + 2 * thick * (2100 + 900),
            );
        }
        assert_eq!(
            cut.displays[1].mesh, plain.displays[1].mesh,
            "{axis}: the coarse level"
        );
        assert_eq!(cut.displays[1].deviation, 450 + 1, "{axis}");
        let named = by_role(&cut);
        for role in [
            "tool(D-1).jamb.start",
            "tool(D-1).jamb.end",
            "tool(D-1).head",
        ] {
            assert!(named.contains_key(role), "{axis}: {role}");
        }
        assert!(!named.contains_key("tool(D-1).sill"));
        let body: Value = serde_json::from_slice(&cut.body).unwrap();
        let keys: Vec<&str> = body["subtract"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["key"].as_str().unwrap())
            .collect();
        assert_eq!(keys, ["D-1"]);
    }
}

/// A door is refused in a layered wall as in the old box, before the engine is asked, and
/// `fits` says the same, word for word: an opening beside an end or on the top, opening nothing
/// of the wall, two openings that overlap, an element that is not a door, one beside its wall. A
/// wall at an angle refuses a door handed to it without its seat (piece A83): every element in
/// such a wall is placed through its seat, never by a placement.
pub fn a_door_in_a_layered_wall_is_refused_as_in_the_box<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    type Case<'a> = (&'a str, &'a Recipe, Vec<Hosted<'a>>, &'a str);
    let k = kernel(make());
    let wall = partition("x");
    let door = door();
    let block = block();
    let mm = |x: i64, z: i64| at(&k, [x, -150, z]);
    let one = |key, recipe, at| vec![hosted(key, recipe, at)];
    let angled = layered_wall([0, 0], [2400, 3200], 2700, &PARTITION);
    let cases: Vec<Case<'_>> = vec![
        (
            "beside end0",
            &wall,
            one("D-1", &door, mm(-900, 0)),
            "OpeningOutsideHost",
        ),
        (
            "beside end1",
            &wall,
            one("D-1", &door, mm(4000, 0)),
            "OpeningOutsideHost",
        ),
        (
            "on the top",
            &wall,
            one("D-1", &door, mm(1000, 2700)),
            "OpeningOutsideHost",
        ),
        (
            "overlapping",
            &wall,
            vec![
                hosted("D-2", &door, mm(1500, 0)),
                hosted("D-1", &door, mm(1000, 0)),
            ],
            "OpeningsOverlap",
        ),
        (
            "a block hosted",
            &wall,
            one("B-1", &block, mm(1000, 0)),
            "NotAnOpening",
        ),
        (
            "beside its wall",
            &wall,
            one("D-1", &door, at(&k, [1000, 500, 0])),
            "OpeningNotInWall",
        ),
        (
            "at an angle, not seated",
            &angled,
            one("D-1", &door, mm(1000, 0)),
            "NotSeated",
        ),
    ];
    let edition = k.edition();
    for (case, host, doors, code) in &cases {
        let error = k.build_hosting(host, doors).expect_err(case);
        assert_eq!(&error.code, code, "{case}: {}", error.message);
        assert!(
            error.message.starts_with("door "),
            "{case}: {}",
            error.message
        );
        let placed: Vec<construct_model::geometry::Hosted<'_>> = doors
            .iter()
            .map(|h| construct_model::geometry::Hosted {
                key: h.key,
                recipe: h.recipe,
                at: construct_model::element::Placement {
                    x: k.units().millimetres(h.at.x.get()).unwrap(),
                    y: k.units().millimetres(h.at.y.get()).unwrap(),
                    z: k.units().millimetres(h.at.z.get()).unwrap(),
                },
            })
            .collect();
        let said = construct_regen::kernel::fits(&edition, host, &placed).expect_err(case);
        assert_eq!(said, error, "{case}: fits says what building says");
    }
}

/// A layered wall at an angle: each layer is the parallelogram the plan gives
/// (`construct_regen::wall_plan::Plan::strip`), asked of the engine exactly, corner for corner;
/// its display is each corner's nearest millimetre, each layer's part closed, and its bounds hold
/// every corner, rounded outward. A 3-4-5 wall's faces fall on whole steps.
pub fn a_layered_wall_at_an_angle_is_its_strips_extruded<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let wall = layered_wall([0, 0], [2400, 3200], 2700, &PARTITION);
    let b = built(&k, &wall);
    let plan = construct_regen::wall_plan::Layered::of(&wall).unwrap();
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    let asked = body["layers"].as_array().unwrap();
    assert_eq!(asked.len(), plan.layers.len());
    for (layer, asked) in plan.layers.iter().zip(asked) {
        let (corners, _) = plan.plan.strip(layer.exterior, layer.interior).unwrap();
        let expected: Vec<[i64; 3]> = corners.iter().map(|&[x, y]| [x, y, 0]).collect();
        assert_eq!(asked["extrude"], json!(expected));
    }
    // The exterior face is 57.5 mm to the right of (3, 4) / 5: (46, -34.5) mm from the line.
    assert_eq!(b.bounds.min, [-46, -35, 0]);
    assert_eq!(b.bounds.max, [2446, 3235, 2700]);
    assert_eq!(b.displays[0].parts.len(), 3);
    assert_eq!(b.displays[0].deviation, 1);
    for at in 0..3 {
        let six = closed_mesh_six_volume(&part_mesh(&b.displays[0], at));
        assert!(six > 0, "layer {at} holds a volume");
    }
}

/// A lining, a stud and a lining of whole millimetres (20, 100 and 20 mm), so every corner of a
/// joint is on a millimetre and a display holds each piece exactly.
pub const LINED: [(&str, &str, i64); 3] = [
    ("finish", "plasterboard-gypsum", 128_000),
    ("structure", "timber-douglas-fir", 640_000),
    ("finish", "plasterboard-gypsum", 128_000),
];

/// Two walls of [`LINED`] at an L, filled with their joints as the regenerator fills them: `A`
/// along x from (-3000, 0) to the corner, `B` from the corner up y, 2700 mm high; the joined
/// shape is 3070 by 140 mm and 140 by 2930 mm in plan.
pub fn joined_l() -> Vec<Recipe> {
    let a = layered_wall([-3000, 0], [0, 0], 2700, &LINED);
    let b = layered_wall([0, 0], [0, 3000], 2700, &LINED);
    construct_regen::joins::among(&[("A", &a), ("B", &b)])
}

/// A T of [`LINED`] walls: `C` along x from (-3000, 0) to (3000, 0), `D` from (0, -3000) up to
/// `C`'s line; the joined shape is 6000 by 140 mm and 140 by 2930 mm in plan.
pub fn joined_t() -> Vec<Recipe> {
    let c = layered_wall([-3000, 0], [3000, 0], 2700, &LINED);
    let d = layered_wall([0, -3000], [0, 0], 2700, &LINED);
    construct_regen::joins::among(&[("C", &c), ("D", &d)])
}

/// Six times the volume each part of a built shape's finest display holds, every part closed, in
/// cubic millimetres.
fn parts_six_volumes(b: &Built) -> Vec<i128> {
    (0..b.displays[0].parts.len())
        .map(|at| closed_mesh_six_volume(&part_mesh(&b.displays[0], at)))
        .collect()
}

/// Two layered walls at an L and at a T, each built with its joints: each piece of each layer is
/// a closed solid, and the pieces' volumes add up exactly to the joined shape's, so the two walls
/// neither overlap nor leave a gap; the body asks the engine for each piece; the L's walls run to
/// the outer corner (70, -70); the T's through wall is cut back for the stud in two pieces; the
/// display's outline is the joined outline.
pub fn walls_joined_at_an_l_and_a_t_fill_the_joined_shape<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let height = 2700_i128;
    for (case, walls, area, pieces) in [
        ("L", joined_l(), 3070 * 140 + 140 * 2930, [3, 3]),
        ("T", joined_t(), 6000 * 140 + 140 * 2930, [4, 3]),
    ] {
        let built: Vec<Built> = walls.iter().map(|w| built(&k, w)).collect();
        let mut six = 0;
        for (b, count) in built.iter().zip(pieces) {
            let volumes = parts_six_volumes(b);
            assert_eq!(volumes.len(), count, "{case}: one part per piece");
            assert!(volumes.iter().all(|&v| v > 0), "{case}: {volumes:?}");
            six += volumes.iter().sum::<i128>();
            let body: Value = serde_json::from_slice(&b.body).unwrap();
            assert_eq!(body["layers"].as_array().unwrap().len(), count, "{case}");
            assert_eq!(
                b.displays[0].deviation, 0,
                "{case}: every corner on a millimetre"
            );
        }
        assert_eq!(
            six,
            6 * area * height,
            "{case}: the pieces fill the joined shape"
        );
    }
    let corner = joined_l();
    let along = built(&k, &corner[0]);
    assert_eq!(along.bounds.min, [-3000, -70, 0]);
    assert_eq!(along.bounds.max, [70, 70, 2700]);
    assert_eq!(
        along.displays[0].outline,
        vec![[-3000, 70], [-3000, -70], [70, -70], [-70, 70]]
    );
    let tee = joined_t();
    let through = built(&k, &tee[0]);
    let lining: Vec<_> = through.displays[0].parts[..2]
        .iter()
        .map(|p| p.outline.clone())
        .collect();
    assert_eq!(
        lining,
        vec![
            vec![[-3000, -70], [-50, -70], [-50, -50], [-3000, -50]],
            vec![[50, -70], [3000, -70], [3000, -50], [50, -50]]
        ]
    );
    let stand_in = construct_regen::geometry();
    for wall in corner.iter().chain(&tee) {
        assert!(stand_in.build(wall).is_ok(), "the stand-in keeps its box");
    }
}

/// Each piece a joined wall's body asks for, made again on `e` straight from the body: its plan
/// corners and its height, in steps.
fn body_pieces<E: Engine>(e: &mut E, b: &Built) -> Vec<(E::Solid, i128)> {
    use engine_geometry::value::engine::Profile;
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    body["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|layer| {
            let outer: Vec<P3> = layer["extrude"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| {
                    let c: Vec<i64> = p
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| v.as_i64().unwrap())
                        .collect();
                    P3::new(c[0], c[1], c[2]).unwrap()
                })
                .collect();
            let by: Vec<i64> = layer["by"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_i64().unwrap())
                .collect();
            let profile = Profile {
                outer,
                holes: vec![],
            };
            let solid = e
                .extrude(&profile, [by[0], by[1], by[2]])
                .unwrap_or_else(|e| panic!("a piece: {e:?}"));
            let six = engine_six_volume(e, &solid);
            (solid, six)
        })
        .collect()
}

/// Six times a solid's volume, in cubic steps, from the engine's mesh of it, which must close.
#[allow(
    clippy::cast_possible_truncation,
    reason = "mesh positions are whole steps under 2^40, which an i64 holds"
)]
fn engine_six_volume<E: Engine>(e: &mut E, solid: &E::Solid) -> i128 {
    let mesh = e.mesh(solid).unwrap_or_else(|e| panic!("a mesh: {e:?}"));
    let positions = mesh
        .positions
        .iter()
        .flat_map(|q| q.map(|c| c as i64))
        .collect();
    let indices = mesh.triangles.iter().flatten().copied().collect();
    closed_mesh_six_volume(&Mesh { positions, indices })
}

/// The two walls of an L and of a T, made on the engine itself from their bodies: each piece of
/// one wall less every piece of the other keeps its whole volume, so no two overlap, and the
/// pieces' volumes add up to the joined shape's, so there is no gap. Needs an engine that
/// subtracts.
pub fn joined_walls_meet_without_overlap_on_the_engine<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let mut e = make();
    let per = 6400_i128;
    for (case, walls, area) in [
        ("L", joined_l(), 3070 * 140 + 140 * 2930),
        ("T", joined_t(), 6000 * 140 + 140 * 2930),
    ] {
        let one = body_pieces(&mut e, &built(&k, &walls[0]));
        let two = body_pieces(&mut e, &built(&k, &walls[1]));
        let total: i128 = one.iter().chain(&two).map(|(_, v)| v).sum();
        assert_eq!(
            total,
            6 * area * 2700 * per * per * per,
            "{case}: the pieces fill the joined shape"
        );
        for (a, va) in &one {
            for (b, _) in &two {
                let less = e
                    .subtract(a, b)
                    .unwrap_or_else(|err| panic!("{case}: a piece less another: {err:?}"));
                assert_eq!(
                    engine_six_volume(&mut e, &less),
                    *va,
                    "{case}: no piece of one wall overlaps a piece of the other"
                );
            }
        }
    }
}

/// A filled roof recipe (construct-roofs' `filled` form) of the 6 m by 4 m footprint with 500 mm
/// over its eaves and 300 mm over its verges, every point a whole millimetre, written in grid
/// steps: `form` `gable` rising at 1 in 4 from `o0` (y = 0) and `o2` (y = 4 m) to a ridge at
/// y = 2 m, `mono` rising at 1 in 4 from `o0` to a high side 300 mm past `o2`, or `flat`; `faces`
/// the upright heights of its layer faces above its bottom face, top first and 0 last, each layer
/// between two of them (as construct-roofs gives them, a face of a slope stands higher upright
/// than square to it: 206 mm upright is 200 mm square at 1 in 4).
pub fn roof_of(form: &str, faces: &[i64]) -> Recipe {
    let steps = |mm: i64| mm * 6400;
    let outline = json!([
        { "id": "o0", "at": [steps(-300), steps(-500)] },
        { "id": "o1", "at": [steps(6300), steps(-500)] },
        { "id": "o2", "at": [steps(6300), steps(4500)] },
        { "id": "o3", "at": [steps(-300), steps(4500)] },
    ]);
    // The bottom face across the roof, (y, z) in mm.
    let bottom: Vec<(i64, i64)> = match form {
        "gable" => vec![(-500, -125), (2000, 500), (4500, -125)],
        _ => vec![(-500, -125), (4300, 1075)],
    };
    let functions = ["finish", "substrate", "structure"];
    let mut layers = Vec::new();
    for (at, pair) in faces.windows(2).enumerate() {
        let (high, low) = (pair[0], pair[1]);
        let solid = if form == "flat" {
            let corner = |x: i64, y: i64| [steps(x), steps(y), steps(low)];
            json!({
                "extrude": [corner(-300, -500), corner(6300, -500), corner(6300, 4500), corner(-300, 4500)],
                "by": [0, 0, steps(high - low)],
            })
        } else {
            let section = |x: i64| {
                let mut out: Vec<[i64; 3]> = bottom
                    .iter()
                    .map(|&(y, z)| [steps(x), steps(y), steps(z + low)])
                    .collect();
                out.extend(
                    bottom
                        .iter()
                        .rev()
                        .map(|&(y, z)| [steps(x), steps(y), steps(z + high)]),
                );
                out
            };
            json!({ "loft": [section(-300), section(6300)] })
        };
        layers.push(json!({
            "function": functions[at % 3], "material": "concrete-regular",
            "thickness": steps(high - low), "solid": solid,
        }));
    }
    let slopes = match form {
        "gable" => json!(["o0", "o2"]),
        "mono" => json!(["o0"]),
        _ => json!([]),
    };
    recipe(
        "roof",
        json!({ "form": form, "slopes": slopes, "outline": outline, "layers": layers }),
    )
}

/// A gable roof is one solid per layer, each its chevron lofted from verge to verge: each layer's
/// part is a closed mesh holding exactly its volume (5 m across by its upright thickness, 6.6 m
/// long), the parts top first in their materials, the bounds the stand-in's box; its faces are
/// named by the edges its slopes rise from and by every edge's side, the same names when its
/// layers change, and as `construct_regen::kernel::names` gives them without building. The body
/// lists each layer's two sections exactly in steps.
pub fn a_gable_roof_is_its_layers<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let two = roof_of("gable", &[210, 206, 0]);
    let b = built(&k, &two);
    assert_eq!(b.bounds.min, [-300, -500, -125]);
    assert_eq!(b.bounds.max, [6300, 4500, 710]);
    assert_eq!(
        b.bounds,
        construct_regen::geometry().build(&two).unwrap().bounds
    );
    assert_eq!(
        b.displays[0].outline,
        vec![[-300, -500], [6300, -500], [6300, 4500], [-300, 4500]]
    );
    assert_eq!(b.displays[0].deviation, 0);
    let parts = &b.displays[0].parts;
    let functions: Vec<&str> = parts.iter().map(|p| p.function.as_str()).collect();
    assert_eq!(functions, ["finish", "substrate"]);
    for (at, upright) in [(0, 4_i128), (1, 206)] {
        let six = closed_mesh_six_volume(&part_mesh(&b.displays[0], at));
        assert_eq!(six, 6 * 5000 * upright * 6600, "layer {at}");
    }
    assert_eq!(b.displays[1].mesh, b.displays[0].mesh);
    let names = by_role(&b);
    let roles: BTreeSet<&str> = names.keys().map(String::as_str).collect();
    assert_eq!(
        roles,
        BTreeSet::from([
            "top.o0",
            "bottom.o0",
            "face.1.o0",
            "top.o2",
            "bottom.o2",
            "face.1.o2",
            "side.o0",
            "side.o1",
            "side.o2",
            "side.o3",
        ])
    );
    let mut sorted = b.names.clone();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(construct_regen::kernel::names(&two).unwrap(), sorted);
    let thicker = built(&k, &roof_of("gable", &[300, 250, 0]));
    assert_eq!(by_role(&thicker), names, "a roof keeps its faces' names");
    let floor = by_role(&built(&k, &floor_of(&[&RECTANGLE], &[("structure", 200)])));
    assert!(names.values().all(|n| !floor.values().any(|f| f == n)));
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    let asked = body["layers"].as_array().unwrap();
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[1]["loft"], two.args["layers"][1]["solid"]["loft"]);
    assert!(asked[1].get("extrude").is_none());
}

/// A mono-pitch roof is one solid per layer, its parallelogram lofted from verge to verge: a
/// closed mesh holding exactly 4.8 m across by 206 mm upright by 6.6 m; its slope named by its
/// eaves edge.
pub fn a_mono_roof_is_its_layers<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let one = roof_of("mono", &[206, 0]);
    let b = built(&k, &one);
    assert_eq!(b.bounds.min, [-300, -500, -125]);
    assert_eq!(b.bounds.max, [6300, 4300, 1281]);
    assert_eq!(
        b.bounds,
        construct_regen::geometry().build(&one).unwrap().bounds
    );
    assert_eq!(closed_six_volume(&b), 6 * 4800 * 206 * 6600);
    let names = by_role(&b);
    let roles: BTreeSet<&str> = names.keys().map(String::as_str).collect();
    assert_eq!(
        roles,
        BTreeSet::from([
            "top.o0",
            "bottom.o0",
            "side.o0",
            "side.o1",
            "side.o2",
            "side.o3"
        ])
    );
}

/// A flat roof is one solid per layer, its eaves outline extruded straight up from the base: two
/// closed meshes of 6.6 m by 5 m by 100 and 200 mm, `face.1` between them.
pub fn a_flat_roof_is_its_layers<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let two = roof_of("flat", &[300, 200, 0]);
    let b = built(&k, &two);
    assert_eq!(b.bounds.min, [-300, -500, 0]);
    assert_eq!(b.bounds.max, [6300, 4500, 300]);
    for (at, thick) in [(0, 100_i128), (1, 200)] {
        let six = closed_mesh_six_volume(&part_mesh(&b.displays[0], at));
        assert_eq!(six, 6 * 6600 * 5000 * thick, "layer {at}");
    }
    let names = by_role(&b);
    assert!(
        names.contains_key("top") && names.contains_key("face.1") && names.len() == 7,
        "{names:?}"
    );
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    assert_eq!(body["layers"][0]["by"], json!([0, 0, 100 * 6400]));
    assert_eq!(
        body["layers"][1]["extrude"][0],
        json!([-300 * 6400, -500 * 6400, 0])
    );
}

/// A filled shape-edited flat roof recipe (piece A121, version 2): the outline of [`roof_of`] with a
/// point in its middle (3 m, 2 m) 30 mm below the plain top, four triangles round it, and each layer
/// (`faces` the upright heights of its layer faces above the base, top first, 0 last, as [`roof_of`]
/// takes them) one loft per triangle from its lower face to its upper, every face plumb under
/// each corner of the top, which is `faces[0]` high at the corners and `faces[0] - 30` at the middle.
pub fn edited_roof_of(faces: &[i64]) -> Recipe {
    let steps = |mm: i64| mm * 6400;
    let top = faces.first().copied().unwrap_or(0);
    let corners = [(-300, -500), (6300, -500), (6300, 4500), (-300, 4500)];
    let middle = (3000, 2000);
    let triangles: Vec<[(i64, i64); 3]> = (0..4)
        .map(|k| [corners[k], corners[(k + 1) % 4], middle])
        .collect();
    let at = |(x, y): (i64, i64), below: i64| {
        let corner_top = if (x, y) == middle { top - 30 } else { top };
        [steps(x), steps(y), steps(corner_top - below)]
    };
    let functions = ["finish", "substrate", "structure"];
    let mut layers = Vec::new();
    for (k, pair) in faces.windows(2).enumerate() {
        let (high, low) = (pair[0], pair[1]);
        let lofts: Vec<Value> = triangles
            .iter()
            .map(|tri| {
                json!([
                    tri.map(|c| at(c, top - low)),
                    tri.map(|c| at(c, top - high)),
                ])
            })
            .collect();
        layers.push(json!({
            "function": functions[k % 3], "material": "concrete-regular",
            "thickness": steps(high - low), "solid": { "lofts": lofts },
        }));
    }
    let outline: Vec<Value> = corners
        .iter()
        .enumerate()
        .map(|(k, (x, y))| json!({ "id": format!("o{k}"), "at": [steps(*x), steps(*y)] }))
        .collect();
    let mut recipe = recipe(
        "roof",
        json!({ "form": "flat", "slopes": [], "outline": outline, "layers": layers }),
    );
    recipe.op_version = 2;
    recipe
}

/// A shape-edited flat roof (piece A121) is one solid per layer, each triangle of its top face
/// lofted from the layer's lower face to its upper and the lofts united in order: with the top
/// 300 mm over the base at the corners and 270 mm at the middle and every layer plumb under it,
/// each layer holds the outline's 6.6 m by 5 m by its thickness, 100 mm and 200 mm, the box goes
/// down to 30 mm under the base at the middle and up to 300 mm (the stand-in's box, the same), the
/// faces keep a flat roof's names, and the body lists each layer's four lofts.
pub fn an_edited_flat_roof_is_its_lofts<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let edited = edited_roof_of(&[300, 200, 0]);
    let b = built(&k, &edited);
    assert_eq!(
        (b.bounds.min, b.bounds.max),
        ([-300, -500, -30], [6300, 4500, 300])
    );
    assert_eq!(
        b.bounds,
        construct_regen::geometry().build(&edited).unwrap().bounds
    );
    for (at, thick) in [(0, 100_i128), (1, 200)] {
        let six = signed_six_volume(&part_mesh(&b.displays[0], at));
        assert_eq!(six, 6 * 6600 * 5000 * thick, "layer {at}");
    }
    let flat = by_role(&built(&k, &roof_of("flat", &[300, 200, 0])));
    assert_eq!(by_role(&b), flat);
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    for at in [0, 1] {
        assert_eq!(body["layers"][at]["lofts"].as_array().unwrap().len(), 4);
        assert!(body["layers"][at].get("extrude").is_none());
    }
    assert_eq!(
        body["layers"][0]["lofts"][0][1][2],
        edited.args["layers"][0]["solid"]["lofts"][0][1][2]
    );
}

/// A filled solved roof recipe (construct-roofs' `filled` form, `solved`, job 6.2): rising from
/// every edge of `outline` (corners in whole millimetres, anticlockwise), its bottom face the flat
/// `pieces` (corners in whole millimetres, each anticlockwise from above, in the order they are
/// united), and `faces` the upright heights of its layer faces above the bottom face, top first and
/// 0 last, each layer every piece moved up to its lower face and extruded to its upper face.
pub fn solved_of(outline: &[(&str, [i64; 2])], pieces: &[Vec<[i64; 3]>], faces: &[i64]) -> Recipe {
    let steps = |mm: i64| mm * 6400;
    let corners: Vec<Value> = outline
        .iter()
        .map(|(id, [x, y])| json!({ "id": id, "at": [steps(*x), steps(*y)] }))
        .collect();
    let slopes: Vec<&str> = outline.iter().map(|(id, _)| *id).collect();
    let functions = ["finish", "substrate", "structure"];
    let mut layers = Vec::new();
    for (at, pair) in faces.windows(2).enumerate() {
        let (high, low) = (pair[0], pair[1]);
        let profiles: Vec<Vec<[i64; 3]>> = pieces
            .iter()
            .map(|piece| {
                piece
                    .iter()
                    .map(|[x, y, z]| [steps(*x), steps(*y), steps(z + low)])
                    .collect()
            })
            .collect();
        layers.push(json!({
            "function": functions[at % 3], "material": "concrete-regular",
            "thickness": steps(high - low),
            "solid": { "unite": profiles, "by": [0, 0, steps(high - low)] },
        }));
    }
    recipe(
        "roof",
        json!({ "form": "solved", "slopes": slopes, "outline": corners, "layers": layers }),
    )
}

/// The 6 m by 4 m hip roof at 3 in 4 with no overhang, as construct-roofs solves it: its bottom
/// face's four pieces, the ridge along y = 2 m from x = 2 m to 4 m, 1,500 mm up.
pub fn hip_roof(faces: &[i64]) -> Recipe {
    solved_of(
        &[
            ("o0", [0, 0]),
            ("o1", [6000, 0]),
            ("o2", [6000, 4000]),
            ("o3", [0, 4000]),
        ],
        &[
            vec![
                [0, 0, 0],
                [6000, 0, 0],
                [4000, 2000, 1500],
                [2000, 2000, 1500],
            ],
            vec![[6000, 0, 0], [6000, 4000, 0], [4000, 2000, 1500]],
            vec![
                [6000, 4000, 0],
                [0, 4000, 0],
                [2000, 2000, 1500],
                [4000, 2000, 1500],
            ],
            vec![[0, 4000, 0], [0, 0, 0], [2000, 2000, 1500]],
        ],
        faces,
    )
}

/// The L (8 m by 4 m, and 4 m by 4 m above its left half) hipped at 3 in 4, as construct-roofs
/// solves it: two ridges meeting at (2, 2) m, 1,500 mm up, and the valley from the inside corner
/// (4, 4) m down to them.
pub fn l_roof(faces: &[i64]) -> Recipe {
    solved_of(
        &[
            ("o0", [0, 0]),
            ("o1", [8000, 0]),
            ("o2", [8000, 4000]),
            ("o3", [4000, 4000]),
            ("o4", [4000, 8000]),
            ("o5", [0, 8000]),
        ],
        &[
            vec![
                [0, 0, 0],
                [8000, 0, 0],
                [6000, 2000, 1500],
                [2000, 2000, 1500],
            ],
            vec![[8000, 0, 0], [8000, 4000, 0], [6000, 2000, 1500]],
            vec![
                [8000, 4000, 0],
                [4000, 4000, 0],
                [2000, 2000, 1500],
                [6000, 2000, 1500],
            ],
            vec![
                [4000, 4000, 0],
                [4000, 8000, 0],
                [2000, 6000, 1500],
                [2000, 2000, 1500],
            ],
            vec![[4000, 8000, 0], [0, 8000, 0], [2000, 6000, 1500]],
            vec![
                [0, 8000, 0],
                [0, 0, 0],
                [2000, 2000, 1500],
                [2000, 6000, 1500],
            ],
        ],
        faces,
    )
}

/// A solved roof's layers on the engine and on the stand-in: each layer is one closed solid, the
/// union of its pieces, holding exactly its plan area times its upright thickness; the two
/// builders' bounds agree; each slope is named by its edge, with a side for every edge; the body
/// lists each layer's pieces exactly in steps.
fn a_solved_roof_is_its_pieces_united<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
    roof: &Recipe,
    area_mm2: i128,
    max: [i64; 3],
) {
    let k = kernel(make());
    let b = built(&k, roof);
    assert_eq!(b.bounds.min, [0, 0, 0]);
    assert_eq!(b.bounds.max, max);
    let stand_in = construct_regen::geometry().build(roof).unwrap();
    assert_eq!(b.bounds, stand_in.bounds);
    let parts = &b.displays[0].parts;
    let functions: Vec<&str> = parts.iter().map(|p| p.function.as_str()).collect();
    assert_eq!(functions, ["finish", "substrate"]);
    for (at, upright) in [(0, 50_i128), (1, 250)] {
        let six = closed_mesh_six_volume(&part_mesh(&b.displays[0], at));
        assert_eq!(six, 6 * area_mm2 * upright, "layer {at}");
        let drawn = pieces_six_volume(&part_mesh(&stand_in.displays[0], at));
        assert_eq!(
            drawn, six,
            "the stand-in draws layer {at}'s pieces as they are"
        );
    }
    let names = by_role(&b);
    let edges: Vec<String> = roof.args["slopes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e.as_str().unwrap().to_owned())
        .collect();
    for edge in &edges {
        for role in [
            format!("top.{edge}"),
            format!("bottom.{edge}"),
            format!("face.1.{edge}"),
            format!("side.{edge}"),
        ] {
            assert!(names.contains_key(&role), "{role}");
        }
    }
    assert_eq!(names.len(), edges.len() * 4);
    let mut sorted = b.names.clone();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(construct_regen::kernel::names(roof).unwrap(), sorted);
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    assert_eq!(
        body["layers"][1]["unite"],
        roof.args["layers"][1]["solid"]["unite"]
    );
    assert_eq!(
        body["layers"][1]["by"],
        roof.args["layers"][1]["solid"]["by"]
    );
}

/// A hip roof on a 6 m by 4 m rectangle (job 6.2): two layers, 50 mm and 250 mm upright at 3 in
/// 4 (40 mm and 200 mm square to the slope), each the union of its four pieces, 24 m2 by its
/// height; the ridge 1,800 mm up on the top face.
pub fn a_hip_roof_is_its_pieces_united<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    a_solved_roof_is_its_pieces_united(
        make,
        &hip_roof(&[300, 250, 0]),
        24_000_000,
        [6000, 4000, 1800],
    );
}

/// An L hipped all round (job 6.2), its valley where its two wings meet: two layers, each the
/// union of its six pieces, 48 m2 by its height.
pub fn an_l_roof_with_its_valley_is_its_pieces_united<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    a_solved_roof_is_its_pieces_united(
        make,
        &l_roof(&[300, 250, 0]),
        48_000_000,
        [8000, 8000, 1800],
    );
}

// Placed families (job 6.4, CON-A7-F3-P2): a door and a window made from the library's recipes
// in a three-layer wall.

/// A three-layer wall's layers, from the exterior: 15 mm of plasterboard, 200 mm of timber, 15 mm
/// of plasterboard, in grid steps; 230 mm in all, so every face is on a whole millimetre.
pub const THREE: [(&str, &str, i64); 3] = [
    ("finish", "plasterboard-gypsum", 15 * 6400),
    ("structure", "timber-douglas-fir", 200 * 6400),
    ("finish", "plasterboard-gypsum", 15 * 6400),
];

/// The library's single-swing door and fixed window, by their permanent ids.
pub const DOOR_FAMILY: &str = "library.doors-windows.single-swing-door";
pub const WINDOW_FAMILY: &str = "library.doors-windows.fixed-window";

/// A placed family's recipe as a builder is handed it: the library family `family`, its type
/// `ty`, turned by `turn`.
pub fn placed(family: &str, ty: &str, turn: construct_families::Turn) -> Recipe {
    let (id, _) = construct_regen::families::Library::baked()
        .family(family)
        .unwrap_or_else(|| panic!("{family} is in the library"));
    let ty = construct_families::Key::parse(ty).unwrap();
    construct_regen::families::turned(&construct_regen::families::recipe(&id, &ty), turn)
}

/// Each layer's six times its volume in a display, in cubic millimetres.
fn layer_volumes(display: &construct_model::geometry::Display) -> Vec<i128> {
    (0..display.parts.len())
        .map(|at| signed_six_volume(&part_mesh(display, at)))
        .collect()
}

/// Six times the volume of the three-layer wall `length` long and 2700 mm high, each layer less
/// the openings `cut` (each a width and a height in millimetres, through the whole wall).
fn three_less(length: i128, cut: &[(i128, i128)]) -> Vec<i128> {
    let open: i128 = cut.iter().map(|(w, h)| w * h).sum();
    [15, 200, 15]
        .iter()
        .map(|&t| 6 * t * (length * 2700 - open))
        .collect()
}

/// The lowest and highest along, across and up the cutter of the opening `key` in a wall's body.
fn cutter(body: &Value, key: &str) -> ([i64; 3], [i64; 3]) {
    let cut = body["subtract"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["key"] == key)
        .unwrap_or_else(|| panic!("{key} is cut"));
    let corners: Vec<[i64; 3]> = serde_json::from_value(cut["extrude"].clone()).unwrap();
    let by: [i64; 3] = serde_json::from_value(cut["by"].clone()).unwrap();
    let mut lo = [i64::MAX; 3];
    let mut hi = [i64::MIN; 3];
    for c in &corners {
        for p in [*c, [c[0] + by[0], c[1] + by[1], c[2] + by[2]]] {
            for a in 0..3 {
                lo[a] = lo[a].min(p[a] / 6400);
                hi[a] = hi[a].max(p[a] / 6400);
            }
        }
    }
    (lo, hi)
}

/// A placed door (900 by 2100) and a window (1200 by 1200 at its 900 mm sill) on the exterior of
/// a three-layer wall each cut their opening through every layer: each layer holds exactly its
/// box less the two openings' width by height through its thickness; the cutters are the
/// openings, reaching 100 mm past both sides (and below the base for the door); the openings'
/// faces are named by the families that made them (no sill for the door). Each family's solids
/// are its own: the door's frame and leaf and the window's frame and glass, each a part with its
/// material and exactly its volume; they stand inside their openings, across the wall's
/// thickness, the stand-in's bounds the same. Where the engine answers a subtraction, taking the
/// cut wall from each solid leaves the whole solid: none of a family is in its wall.
#[allow(
    clippy::too_many_lines,
    reason = "one wall's layers, its two families' solids and the engine's own answer, in order"
)]
pub fn a_family_cuts_every_layer_and_stands_in_its_opening<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    use construct_families::Turn;
    let k = kernel(make());
    let wall = layered_wall([0, 0], [4000, 0], 2700, &THREE);
    let door = placed(DOOR_FAMILY, "d900x2100", Turn::Half);
    let window = placed(WINDOW_FAMILY, "w1200x1200", Turn::Half);
    let plain = built(&k, &wall);
    let cut = hosting(
        &k,
        &wall,
        &[
            hosted("F-2", &window, at(&k, [3000, 0, 0])),
            hosted("F-1", &door, at(&k, [1500, 0, 0])),
        ],
    );
    assert_eq!(cut.bounds, plain.bounds);
    assert_eq!(layer_volumes(&plain.displays[0]), three_less(4000, &[]));
    assert_eq!(
        layer_volumes(&cut.displays[0]),
        three_less(4000, &[(900, 2100), (1200, 1200)]),
        "each layer loses exactly the two openings"
    );
    let body: Value = serde_json::from_slice(&cut.body).unwrap();
    let keys: Vec<&str> = body["subtract"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["F-1", "F-2"], "cut in the order of their keys");
    assert_eq!(
        cutter(&body, "F-1"),
        ([1050, -215, -100], [1950, 215, 2100])
    );
    assert_eq!(cutter(&body, "F-2"), ([2400, -215, 900], [3600, 215, 2100]));
    let named = by_role(&cut);
    for role in ["tool(F-1).jamb.start", "tool(F-1).head", "tool(F-2).sill"] {
        assert!(named.contains_key(role), "{role}");
    }
    assert!(
        !named.contains_key("tool(F-1).sill"),
        "the door is to the floor"
    );

    let stand_in = construct_regen::geometry();
    for (family, origin, opening, solids) in [
        (
            &door,
            [1500, 0, 0],
            ([1050, 0], [1950, 2100]),
            vec![
                (
                    "frame",
                    "timber-douglas-fir",
                    6 * (900 * 2100 - 820 * 2060) * 100,
                ),
                ("leaf", "timber-white-oak", 6 * 820 * 2060 * 40),
            ],
        ),
        (
            &window,
            [3000, 0, 0],
            ([2400, 900], [3600, 2100]),
            vec![
                (
                    "frame",
                    "aluminium-6061",
                    6 * (1200 * 1200 - 1100 * 1100) * 70,
                ),
                ("glass", "glass-plate", 6 * 1100 * 1100 * 24),
            ],
        ),
    ] {
        let b = built(&k, family);
        let fine = &b.displays[0];
        let held: Vec<(&str, &str, i128)> = fine
            .parts
            .iter()
            .enumerate()
            .map(|(at, p)| {
                (
                    p.function.as_str(),
                    p.material.as_str(),
                    signed_six_volume(&part_mesh(fine, at)),
                )
            })
            .collect();
        assert_eq!(
            held, solids,
            "each solid is a part with its material and volume"
        );
        // In the wall's frame: inside the opening along and up, within the wall across it.
        let (lo, hi) = (b.bounds.min, b.bounds.max);
        let placed_lo = [lo[0] + origin[0], lo[1] + origin[1], lo[2] + origin[2]];
        let placed_hi = [hi[0] + origin[0], hi[1] + origin[1], hi[2] + origin[2]];
        let ((x0, z0), (x1, z1)) = ((opening.0[0], opening.0[1]), (opening.1[0], opening.1[1]));
        assert!(
            placed_lo[0] >= x0 && placed_hi[0] <= x1,
            "{placed_lo:?} {placed_hi:?}"
        );
        assert!(
            placed_lo[2] >= z0 && placed_hi[2] <= z1,
            "{placed_lo:?} {placed_hi:?}"
        );
        assert!(
            placed_lo[1] > -115 && placed_hi[1] < 115,
            "{placed_lo:?} {placed_hi:?}"
        );
        assert_eq!(
            stand_in.build(family).unwrap().bounds,
            b.bounds,
            "the stand-in's box is the kernel's bounds"
        );
        assert_eq!(b.names.len(), 0, "a placed family names no face yet");
    }

    // Through the engine itself, where it answers: each of the door's solids, less the wall's
    // layers with the door's opening cut, is the whole solid. Everything is in the door's own
    // frame, its origin at 1500 mm along the wall.
    let mut e = make();
    let (_, recipe) = construct_regen::families::Library::baked()
        .family(DOOR_FAMILY)
        .unwrap();
    let values = construct_families::TypeValues::of(
        &recipe,
        &construct_families::Key::parse("d900x2100").unwrap(),
    )
    .unwrap();
    let solids = construct_families::evaluate_turned(
        &mut e,
        &recipe,
        &values,
        construct_families::Limits::DEFAULT,
        Turn::Half,
    )
    .unwrap();
    let mm = |v: i64| v * 6400;
    let slab = |lo: [i64; 3], hi: [i64; 3]| {
        let corner = |x: i64, y: i64| P3::new(mm(x), mm(y), mm(lo[2])).unwrap();
        engine_geometry::value::engine::Profile {
            outer: vec![
                corner(lo[0], lo[1]),
                corner(hi[0], lo[1]),
                corner(hi[0], hi[1]),
                corner(lo[0], hi[1]),
            ],
            holes: Vec::new(),
        }
    };
    let opening = e
        .extrude(&slab([-450, -215, -100], [450, 215, 0]), [0, 0, mm(2200)])
        .unwrap();
    let mut answered = 0;
    for (y0, y1) in [(-115, -100), (-100, 100), (100, 115)] {
        let layer = e
            .extrude(&slab([-1500, y0, 0], [2500, y1, 0]), [0, 0, mm(2700)])
            .unwrap();
        let Ok(cut) = e.subtract(&layer, &opening) else {
            continue;
        };
        for solid in &solids.solids {
            let (Ok(rest), Ok(whole)) = (e.subtract(&solid.solid, &cut), e.volume(&solid.solid))
            else {
                continue;
            };
            if let Ok(left) = e.volume(&rest) {
                assert_eq!(left, whole, "{} keeps its whole volume", solid.step);
                answered += 1;
            }
        }
    }
    eprintln!("the engine answered {answered} of 6 subtractions of a wall layer from a solid");
}

/// Six times the volume of each layer of the three-layer wall `length` by `height` mm, less the
/// openings' parts inside it `cut` (each a width and a height in millimetres, through the whole
/// wall).
fn three_of(length: i128, height: i128, cut: &[(i128, i128)]) -> Vec<i128> {
    let open: i128 = cut.iter().map(|(w, h)| w * h).sum();
    [15, 200, 15]
        .iter()
        .map(|&t| 6 * t * (length * height - open))
        .collect()
}

/// A placed family at or past an edge of its three-layer wall cuts every layer clean through
/// there (piece A106), each layer losing exactly the part of the opening inside the wall, worked
/// by hand; the family names only the faces it makes inside the wall:
///
/// - a door of 900 by 2100 through a wall strip 150 mm high, at 2000 mm along a 4000 mm wall:
///   900 x 150 out of each layer, nothing over the door, the strip in two; its jambs only;
/// - the door at 3800 mm, over end1: 650 x 2100 inside; no `jamb.end`;
/// - the door raised 300 mm: 900 x 2100 out; a sill;
/// - the window of 1200 by 1200 with its sill 50 mm under its floor line (a sill height below
///   zero), at the wall's base: 1200 x 1150 inside; no sill;
/// - the door in a wall 600 mm long and 150 mm high takes all of it: no layer has volume left,
///   and the wall's bounds are its drawn box.
///
/// A family whose point is past its wall's end is refused, naming it: the point it is placed by
/// stands on its wall. `closed` asks each layer's mesh to be closed pieces too (an engine's real
/// subtraction).
#[allow(
    clippy::too_many_lines,
    reason = "one table of cases, each worked by hand"
)]
pub fn an_opening_at_a_layered_walls_edge_cuts_every_layer<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
    closed: bool,
) {
    use construct_families::Turn;
    type Case<'a> = (
        &'a str,
        Recipe,
        &'a Recipe,
        [i64; 3],
        Vec<i128>,
        &'a [&'a str],
    );
    let k = kernel(make());
    let door = placed(DOOR_FAMILY, "d900x2100", Turn::Half);
    let mut low = placed(WINDOW_FAMILY, "w1200x1200", Turn::Half);
    low.args.insert(
        "value.sill_height".to_owned(),
        json!(format!("length:q0:{}", -50 * 6400)),
    );
    let tool = |role: &str| format!("tool(F-1).{role}");
    let cases: Vec<Case<'_>> = vec![
        (
            "through a low strip",
            layered_wall([0, 0], [4000, 0], 150, &THREE),
            &door,
            [2000, 0, 0],
            three_of(4000, 150, &[(900, 150)]),
            &["jamb.start", "jamb.end"],
        ),
        (
            "over end1",
            layered_wall([0, 0], [4000, 0], 2700, &THREE),
            &door,
            [3800, 0, 0],
            three_of(4000, 2700, &[(650, 2100)]),
            &["jamb.start", "head"],
        ),
        (
            "raised",
            layered_wall([0, 0], [4000, 0], 2700, &THREE),
            &door,
            [1500, 0, 300],
            three_of(4000, 2700, &[(900, 2100)]),
            &["jamb.start", "jamb.end", "head", "sill"],
        ),
        (
            "a sill under its floor line",
            layered_wall([0, 0], [4000, 0], 2700, &THREE),
            &low,
            [2000, 0, 0],
            three_of(4000, 2700, &[(1200, 1150)]),
            &["jamb.start", "jamb.end", "head"],
        ),
        (
            "all of a short strip",
            layered_wall([0, 0], [600, 0], 150, &THREE),
            &door,
            [300, 0, 0],
            vec![0, 0, 0],
            &[],
        ),
    ];
    for (case, wall, family, origin, volumes, roles) in &cases {
        let plain = built(&k, wall);
        let cut = hosting(&k, wall, &[hosted("F-1", family, at(&k, *origin))]);
        assert_eq!(
            layer_volumes(&cut.displays[0]),
            *volumes,
            "{case}: each layer loses exactly the opening's part inside the wall"
        );
        if closed {
            for (at, volume) in volumes.iter().enumerate() {
                let mesh = part_mesh(&cut.displays[0], at);
                if mesh.indices.is_empty() {
                    assert_eq!(*volume, 0, "{case}: layer {at} is left");
                } else {
                    closed_mesh_six_volume(&mesh);
                }
            }
        }
        assert_eq!(
            layer_volumes(&cut.displays[1]),
            layer_volumes(&plain.displays[0]),
            "{case}: the coarse level is the uncut wall"
        );
        let own: BTreeSet<String> = cut
            .names
            .iter()
            .filter(|n| n.role.starts_with("tool("))
            .map(|n| n.role.clone())
            .collect();
        let wanted: BTreeSet<String> = roles.iter().map(|r| tool(r)).collect();
        assert_eq!(own, wanted, "{case}: the faces it makes inside the wall");
        if volumes.iter().all(|v| *v == 0) {
            assert_eq!(cut.bounds, plain.bounds, "{case}: its drawn box");
        }
    }
    let wall = layered_wall([0, 0], [4000, 0], 2700, &THREE);
    let off = k
        .build_hosting(&wall, &[hosted("F-1", &door, at(&k, [4100, 0, 0]))])
        .unwrap_err();
    assert_eq!(off.code, "OpeningNotInWall");
    assert_eq!(
        off.message,
        "family F-1: its point is past the wall's end, off the wall that hosts it"
    );
}

/// Moving the wall moves its family's opening with it: the same family on a wall drawn 1000 mm
/// further along x and 500 mm along y, at the same offset along it, is cut there, exactly as far
/// away, every layer the same volume; the family itself builds to the same bytes, its place being
/// its placement's. Changing the family's type resizes its opening: a 1000 by 2400 door cuts
/// 1000 by 2400 from every layer.
pub fn a_wall_moved_or_a_type_changed_moves_or_resizes_the_opening<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    use construct_families::Turn;
    let k = kernel(make());
    let door = placed(DOOR_FAMILY, "d900x2100", Turn::Half);
    let here = layered_wall([0, 0], [4000, 0], 2700, &THREE);
    let there = layered_wall([1000, 500], [5000, 500], 2700, &THREE);
    let a = hosting(&k, &here, &[hosted("F-1", &door, at(&k, [1500, 0, 0]))]);
    let b = hosting(&k, &there, &[hosted("F-1", &door, at(&k, [2500, 500, 0]))]);
    let (ab, bb): (Value, Value) = (
        serde_json::from_slice(&a.body).unwrap(),
        serde_json::from_slice(&b.body).unwrap(),
    );
    let ((alo, ahi), (blo, bhi)) = (cutter(&ab, "F-1"), cutter(&bb, "F-1"));
    assert_eq!(
        [
            blo[0] - alo[0],
            blo[1] - alo[1],
            bhi[0] - ahi[0],
            bhi[1] - ahi[1]
        ],
        [1000, 500, 1000, 500]
    );
    assert_eq!(layer_volumes(&b.displays[0]), layer_volumes(&a.displays[0]));
    assert_eq!(built(&k, &door), built(&k, &door));
    let builds = k.family_builds().unwrap();
    built(&k, &door);
    assert_eq!(
        k.family_builds().unwrap(),
        builds,
        "a type is built once and kept"
    );

    let wider = placed(DOOR_FAMILY, "d1000x2400", Turn::Half);
    let c = hosting(&k, &here, &[hosted("F-1", &wider, at(&k, [1500, 0, 0]))]);
    let cb: Value = serde_json::from_slice(&c.body).unwrap();
    assert_eq!(cutter(&cb, "F-1"), ([1000, -215, -100], [2000, 215, 2400]));
    assert_eq!(
        layer_volumes(&c.displays[0]),
        three_less(4000, &[(1000, 2400)])
    );
    let shape = built(&k, &wider);
    assert_eq!(shape.bounds.min, [-500, -50, 0]);
    assert_eq!(shape.bounds.max, [500, 50, 2400]);
    assert_eq!(k.family_builds().unwrap(), builds + 1);
}

/// A family that does not fit is refused before the engine is asked, naming the family and why,
/// and `fits` says the same word for word: one whose point is past its wall's end or before its
/// start (its opening may reach past an end, piece A106, but the point it is placed by stands on
/// its wall), two whose openings overlap, one turned across its wall, one on the old box wall,
/// one handed to a wall at an angle without its seat and one seated for another wall (piece A83),
/// one whose recipe is not loaded and one whose type its recipe does not name.
#[allow(
    clippy::too_many_lines,
    reason = "one case per refusal, each asked of the builder and of fits"
)]
pub fn a_family_that_does_not_fit_is_refused_with_a_reason<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    use construct_families::Turn;
    type Case<'a> = (&'a str, &'a Recipe, Vec<Hosted<'a>>, &'a str);
    let k = kernel(make());
    let boxed = wall(4000, "x");
    let wall = layered_wall([0, 0], [4000, 0], 2700, &THREE);
    let angled = layered_wall([0, 0], [2400, 3200], 2700, &THREE);
    let door = placed(DOOR_FAMILY, "d900x2100", Turn::Half);
    let window = placed(WINDOW_FAMILY, "w1200x1200", Turn::Half);
    let across = placed(DOOR_FAMILY, "d900x2100", Turn::Quarter);
    let mut missing = door.clone();
    missing.args.insert(
        "family".to_owned(),
        json!(format!("sha256:{}", "0".repeat(64))),
    );
    let unnamed = placed(DOOR_FAMILY, "d1x1", Turn::Half);
    let elsewhere = construct_regen::hosting::with_seat(
        &placed(DOOR_FAMILY, "d900x2100", Turn::None),
        &construct_families::Seat::new([1, 0], [0, 0], [0, 0]).unwrap(),
    );
    let mm = |x: i64, z: i64| at(&k, [x, 0, z]);
    let one = |key, recipe, at| vec![hosted(key, recipe, at)];
    let cases: Vec<Case<'_>> = vec![
        (
            "its point past its end",
            &wall,
            one("F-1", &door, mm(4100, 0)),
            "OpeningNotInWall",
        ),
        (
            "its point before its start",
            &wall,
            one("F-1", &door, mm(-10, 0)),
            "OpeningNotInWall",
        ),
        (
            "overlapping",
            &wall,
            vec![
                hosted("F-1", &door, mm(1500, 0)),
                hosted("F-2", &window, mm(2000, 0)),
            ],
            "OpeningsOverlap",
        ),
        (
            "turned across",
            &wall,
            one("F-1", &across, mm(1500, 0)),
            "OpeningAcrossWall",
        ),
        (
            "on the box wall",
            &boxed,
            one("F-1", &door, at(&k, [1500, 100, 0])),
            "NotAHost",
        ),
        (
            "on a wall at an angle, not seated",
            &angled,
            one("F-1", &door, mm(1500, 0)),
            "NotSeated",
        ),
        (
            "seated for another wall",
            &angled,
            one("F-1", &elsewhere, mm(0, 0)),
            "SeatMismatch",
        ),
        (
            "not loaded",
            &wall,
            one("F-1", &missing, mm(1500, 0)),
            "FamilyMissing",
        ),
        (
            "no such type",
            &wall,
            one("F-1", &unnamed, mm(1500, 0)),
            "FamilyType",
        ),
    ];
    let edition = k.edition();
    for (case, host, families, code) in &cases {
        let error = k.build_hosting(host, families).expect_err(case);
        assert_eq!(&error.code, code, "{case}: {}", error.message);
        assert!(
            error.message.starts_with("family F-1"),
            "{case}: {}",
            error.message
        );
        let placed: Vec<construct_model::geometry::Hosted<'_>> = families
            .iter()
            .map(|h| construct_model::geometry::Hosted {
                key: h.key,
                recipe: h.recipe,
                at: construct_model::element::Placement {
                    x: k.units().millimetres(h.at.x.get()).unwrap(),
                    y: k.units().millimetres(h.at.y.get()).unwrap(),
                    z: k.units().millimetres(h.at.z.get()).unwrap(),
                },
            })
            .collect();
        let said = construct_regen::kernel::fits(&edition, host, &placed).expect_err(case);
        assert_eq!(said, error, "{case}: fits says what building says");
    }
    let message = k.build_hosting(&wall, &cases[0].2).unwrap_err().message;
    assert_eq!(
        message,
        "family F-1: its point is past the wall's end, off the wall that hosts it"
    );
    // A placed family is no host, and one whose type is unknown does not build on its own.
    let hosts = k
        .build_hosting(&door, &one("D-1", &door, mm(0, 0)))
        .unwrap_err();
    assert_eq!(hosts.code, "NotAHost");
    assert_eq!(k.build(&unnamed).unwrap_err().code, "FamilyType");
}

/// A plain opening through a wall (construct-openings' `opening.wall`): `width` by `height`
/// millimetres, its wall along `axis`, its lengths stored exactly.
pub fn plain_opening(width: i64, height: i64, axis: &str) -> Recipe {
    recipe(
        "opening.wall",
        json!({ "width": q0(width * 6400), "height": q0(height * 6400), "axis": axis }),
    )
}

/// An outline of corners in whole millimetres, stored in grid steps.
pub fn outline_mm(corners: &[[i64; 2]]) -> Value {
    Value::Array(
        corners
            .iter()
            .map(|&[x, y]| json!([x * 6400, y * 6400]))
            .collect(),
    )
}

/// The rectangle from `(x0, y0)` to `(x1, y1)` millimetres, anticlockwise.
pub fn square_mm(x0: i64, y0: i64, x1: i64, y1: i64) -> Vec<[i64; 2]> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// A floor opening (`opening.floor`) of `corners` millimetres in its floor's frame.
pub fn floor_opening(corners: &[[i64; 2]]) -> Recipe {
    recipe("opening.floor", json!({ "outline": outline_mm(corners) }))
}

/// A shaft (`shaft`) of `corners` millimetres from its place, its height filled: `height` mm.
pub fn shaft(corners: &[[i64; 2]], height: i64) -> Recipe {
    recipe(
        "shaft",
        json!({ "outline": outline_mm(corners), "height": q0(height * 6400) }),
    )
}

/// An 8 m by 6 m floor, its edges `e0` to `e3` anticlockwise from the origin.
pub const BIG: [(&str, i64, i64); 4] = [
    ("e0", 0, 0),
    ("e1", 8000, 0),
    ("e2", 8000, 6000),
    ("e3", 0, 6000),
];

/// A plain opening cuts every layer of a layered wall on the door's own path: each layer's part
/// is closed and holds its layer less the opening, exactly for the 90 mm stud layer (4000 by 2700
/// less 1200 by 1000, by 90: 864,000,000 mm3) and within the engine's tolerance for the two
/// boards whose faces are rounded; its four faces, a sill too, are named by the opening's key,
/// the body records its cutter, and a door beside it is cut as well. Along x and along y.
pub fn an_opening_cuts_every_layer_of_a_layered_wall<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    for axis in ["x", "y"] {
        let wall = partition(axis);
        let plain = built(&k, &wall);
        let opening = plain_opening(1200, 1000, axis);
        let door = door_of(900, 2100, axis);
        let (window_at, door_at) = if axis == "y" {
            ([0, 1000, 900], [-150, 2700, 0])
        } else {
            ([1000, 0, 900], [2700, -150, 0])
        };
        let cut = hosting(
            &k,
            &wall,
            &[
                hosted("O-1", &opening, at(&k, window_at)),
                hosted("D-1", &door, at(&k, door_at)),
            ],
        );
        assert_eq!(cut.bounds, plain.bounds, "{axis}");
        let fine = &cut.displays[0];
        assert_eq!(fine.parts.len(), 3);
        for (at, thick) in [(0, 13), (1, 90), (2, 13)] {
            let (whole, surface) = box_of([4000, thick, 2700]);
            let less = 6 * thick * (1200 * 1000 + 900 * 2100);
            let reveals = 2 * thick * (1200 + 1000) + 2 * thick * (900 + 2100);
            holds(&k, &part_mesh(fine, at), whole - less, surface + reveals);
        }
        assert_eq!(
            closed_mesh_six_volume(&part_mesh(fine, 1)),
            6 * (4000 * 2700 - 1200 * 1000 - 900 * 2100) * 90,
            "{axis}: the stud layer, exactly"
        );
        let named = by_role(&cut);
        for role in [
            "tool(O-1).jamb.start",
            "tool(O-1).jamb.end",
            "tool(O-1).head",
            "tool(O-1).sill",
            "tool(D-1).head",
        ] {
            assert!(named.contains_key(role), "{axis}: {role}");
        }
        let body: Value = serde_json::from_slice(&cut.body).unwrap();
        let keys: Vec<&str> = body["subtract"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["key"].as_str().unwrap())
            .collect();
        assert_eq!(keys, ["D-1", "O-1"]);
    }
}

/// A plain opening is refused in a wall as a door is, before the engine is asked, naming the
/// opening, and `fits` says the same word for word: wholly outside the wall, beside its end, over
/// its top or under its base, overlapping a door, across its wall's axis, in a wall at an angle.
/// (One across an end or through the top is cut there, piece A106.)
pub fn an_opening_in_a_wall_is_refused_by_name<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    type Case<'a> = (&'a str, &'a Recipe, Vec<Hosted<'a>>, &'a str, &'a str);
    let k = kernel(make());
    let wall = partition("x");
    let opening = plain_opening(1200, 1000, "x");
    let across = plain_opening(1200, 1000, "y");
    let door = door();
    let angled = layered_wall([0, 0], [2400, 3200], 2700, &PARTITION);
    let mm = |x: i64, z: i64| at(&k, [x, 0, z]);
    let one = |recipe, at| vec![hosted("O-1", recipe, at)];
    let cases: Vec<Case<'_>> = vec![
        (
            "beyond its end",
            &wall,
            one(&opening, mm(5000, 900)),
            "OpeningOutsideHost",
            "opening O-1: it lies outside its wall: an opening is cut inside the wall that hosts it",
        ),
        (
            "over its top",
            &wall,
            one(&opening, mm(1000, 2700)),
            "OpeningOutsideHost",
            "opening O-1: it lies outside its wall: an opening is cut inside the wall that hosts it",
        ),
        (
            "under its base, touching it",
            &wall,
            one(&opening, mm(1000, -1000)),
            "OpeningOutsideHost",
            "opening O-1: it lies outside its wall: an opening is cut inside the wall that hosts it",
        ),
        (
            "over a door",
            &wall,
            vec![
                hosted("O-1", &opening, mm(1000, 900)),
                hosted("D-1", &door, at(&k, [1500, -150, 0])),
            ],
            "OpeningsOverlap",
            "door D-1 and opening O-1: their openings overlap",
        ),
        (
            "across its wall",
            &wall,
            one(&across, mm(1000, 900)),
            "OpeningAcrossWall",
            "opening O-1: it does not run along its wall's axis",
        ),
        (
            "at an angle, not seated",
            &angled,
            one(&opening, mm(1000, 900)),
            "NotSeated",
            "opening O-1: it is not seated in its wall, which runs at an angle; an element is \
             placed in such a wall by its offsets along it and up it (hosted.move gives them)",
        ),
    ];
    let edition = k.edition();
    for (case, host, hosted, code, words) in &cases {
        let error = k.build_hosting(host, hosted).expect_err(case);
        assert_eq!(&error.code, code, "{case}: {}", error.message);
        assert_eq!(error.message, *words, "{case}");
        let placed: Vec<construct_model::geometry::Hosted<'_>> = hosted
            .iter()
            .map(|h| construct_model::geometry::Hosted {
                key: h.key,
                recipe: h.recipe,
                at: construct_model::element::Placement {
                    x: k.units().millimetres(h.at.x.get()).unwrap(),
                    y: k.units().millimetres(h.at.y.get()).unwrap(),
                    z: k.units().millimetres(h.at.z.get()).unwrap(),
                },
            })
            .collect();
        let said = construct_regen::kernel::fits(&edition, host, &placed).expect_err(case);
        assert_eq!(said, error, "{case}: fits says what building says");
    }
}

/// A floor opening and a shaft cut every layer of a floor, through the floor's own profile: each
/// layer's part is closed and holds, exactly, the floor's 48 m2 less the opening's 1 m2 and the
/// shaft's 1.8 m2, by its thickness (50 and 150 mm); a shaft beside the floor in plan passes it
/// by; the cuts' sides are named by their keys; the body lists the cuts in key order and each
/// layer's holes; the same model in another order gives the same bytes.
pub fn openings_and_a_shaft_cut_every_layer_of_a_floor<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let floor = floor_of(&[&BIG], &[("finish", 50), ("structure", 150)]);
    let hole = floor_opening(&square_mm(1000, 1000, 2000, 2000));
    let lift = shaft(&square_mm(0, 0, 1200, 1500), 9000);
    let beside = shaft(&square_mm(0, 0, 1000, 1000), 9000);
    let cuts = [
        hosted("S-1", &lift, at(&k, [4000, 2000, 0])),
        hosted("O-1", &hole, at(&k, [0, 0, 0])),
        hosted("S-0", &beside, at(&k, [20_000, 0, 0])),
    ];
    let cut = hosting(&k, &floor, &cuts);
    let area = 8000 * 6000 - 1000 * 1000 - 1200 * 1500;
    assert_eq!(area, 45_200_000);
    let fine = &cut.displays[0];
    assert_eq!(fine.parts.len(), 2);
    for (at, thick) in [(0, 50), (1, 150)] {
        let layer = part_mesh(fine, at);
        assert_eq!(
            closed_mesh_six_volume(&layer),
            6 * area * thick,
            "layer {at}"
        );
    }
    assert_eq!(signed_six_volume(&fine.mesh), 6 * area * 200);
    let named = by_role(&cut);
    for key in ["O-1", "S-1"] {
        for side in 0..4 {
            assert!(
                named.contains_key(&format!("tool({key}).side.{side}")),
                "{key} {side}"
            );
        }
    }
    assert!(!named.keys().any(|r| r.contains("S-0")));
    let body: Value = serde_json::from_slice(&cut.body).unwrap();
    assert_eq!(body["cut"], json!(["O-1", "S-1"]));
    assert_eq!(body["layers"][1]["holes"].as_array().unwrap().len(), 2);
    let mut backwards = cuts;
    backwards.reverse();
    let again = hosting(&kernel(make()), &floor, &backwards);
    assert_eq!(again.body_id(), cut.body_id());
    assert_eq!(again.names, cut.names);
    assert_eq!(again.displays[0].bytes(), cut.displays[0].bytes());
}

/// Each floor opening or shaft a floor cannot take is refused before the engine is asked, naming
/// the element and why, and `fits` says the same: an opening outside its floor, one across its
/// edge, two overlapping, one over the floor's own hole, a curved outline, an outline crossing
/// itself, a shaft taking the whole floor, a door hosted on a floor.
pub fn an_opening_in_a_floor_is_refused_by_name<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    type Case<'a> = (&'a str, Vec<Hosted<'a>>, &'a str, &'a str);
    let k = kernel(make());
    let floor = floor_of(&[&L_OUTER, &L_HOLE], &[("structure", 200)]);
    let outside = floor_opening(&square_mm(9000, 0, 9500, 500));
    let across = floor_opening(&square_mm(7500, 500, 8500, 1500));
    let first = floor_opening(&square_mm(4500, 500, 5500, 1500));
    let second = floor_opening(&square_mm(5000, 1000, 6000, 2000));
    let over = floor_opening(&square_mm(2500, 2500, 3500, 3500));
    let curved = recipe(
        "opening.floor",
        json!({ "outline": [[0, 0], { "arc": [6400, 6400] }, [0, 6400]] }),
    );
    let bow = floor_opening(&[[4500, 500], [5500, 1500], [5500, 500], [4500, 1500]]);
    let round = shaft(&square_mm(-1000, -1000, 9000, 9000), 9000);
    let door = door();
    let zero = at(&k, [0, 0, 0]);
    let one = |key, recipe| vec![hosted(key, recipe, zero)];
    let cases: Vec<Case<'_>> = vec![
        (
            "outside",
            one("O-1", &outside),
            "OpeningOutsideHost",
            "opening O-1 lies outside its floor: an opening is cut wholly inside the floor it is in",
        ),
        (
            "across its edge",
            one("O-1", &across),
            "OpeningAcrossEdge",
            "opening O-1 crosses or touches the edge of its floor: it must lie wholly inside the \
             floor, clear of its edge",
        ),
        (
            "overlapping",
            vec![hosted("O-2", &second, zero), hosted("O-1", &first, zero)],
            "OpeningsOverlap",
            "opening O-1 and opening O-2 overlap or touch; move one clear of the other",
        ),
        (
            "over its hole",
            one("O-1", &over),
            "OpeningOverHole",
            "opening O-1 overlaps or touches a hole of its floor's own boundary; move it clear of \
             the hole",
        ),
        (
            "curved",
            one("O-1", &curved),
            "CurvedOutline",
            "opening O-1: its outline has a curved edge, and a curved opening cannot be cut \
             exactly yet: draw it with straight edges",
        ),
        (
            "crossing itself",
            one("O-1", &bow),
            "OutlineCrossesItself",
            "opening O-1: its outline crosses or touches itself; draw it as one loop that does not",
        ),
        (
            "round the floor",
            one("S-1", &round),
            "ShaftTakesFloor",
            "shaft S-1 takes the whole of its floor: a shaft cuts a hole in a floor, not the floor \
             away",
        ),
        (
            "a door",
            one("D-1", &door),
            "NotAnOpening",
            "door D-1: a door.single is not cut through a floor; only an opening.floor or a shaft \
             is",
        ),
    ];
    let edition = k.edition();
    for (case, hosted, code, words) in &cases {
        let error = k.build_hosting(&floor, hosted).expect_err(case);
        assert_eq!(&error.code, code, "{case}: {}", error.message);
        assert_eq!(error.message, *words, "{case}");
        let placed: Vec<construct_model::geometry::Hosted<'_>> = hosted
            .iter()
            .map(|h| construct_model::geometry::Hosted {
                key: h.key,
                recipe: h.recipe,
                at: construct_model::element::Placement { x: 0, y: 0, z: 0 },
            })
            .collect();
        let said = construct_regen::kernel::fits(&edition, &floor, &placed).expect_err(case);
        assert_eq!(said, error, "{case}: fits says what building says");
    }
}

/// A floor with a slope or slab edges that an opening or a shaft would cut is refused by name,
/// never built wrongly, and `fits` says the same: the cutters are level outlines cut straight
/// through every layer, and a sloped floor's layers and an edge's piece are not level.
pub fn a_shaped_floor_that_is_cut_is_refused_by_name<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let flat = floor_of(&[&RECTANGLE], &[("structure", 200)]);
    let tops = json!([[0, -40 * 6400, -40 * 6400, 0]]);
    let sloped = shaped_floor(flat.clone(), &[("tops", tops), ("depths", fall_200())]);
    let square = [[0, 0], [4000, 0], [4000, 300], [0, 300]];
    let down = slab_edge("e0", "downturn", (square, -200), (square, -600));
    let edged = shaped_floor(flat, &[("edges", json!([down]))]);
    let inside = floor_opening(&square_mm(1000, 1000, 2000, 2000));
    let zero = at(&k, [0, 0, 0]);
    let edition = k.edition();
    for (case, floor, shaped, away) in [
        ("sloped", &sloped, "a slope", "the slope"),
        ("with slab edges", &edged, "slab edges", "the slab edges"),
    ] {
        let hosted = vec![hosted("O-1", &inside, zero)];
        let error = k.build_hosting(floor, &hosted).expect_err(case);
        assert_eq!(error.code, "ShapedFloorCut", "{case}");
        assert_eq!(
            error.message,
            format!(
                "opening O-1: it would be cut through a floor with {shaped}, and a floor with \
                 {shaped} is not cut by openings and shafts yet: take {away} away, or put the \
                 opening or shaft elsewhere"
            ),
            "{case}"
        );
        let placed: Vec<construct_model::geometry::Hosted<'_>> = hosted
            .iter()
            .map(|h| construct_model::geometry::Hosted {
                key: h.key,
                recipe: h.recipe,
                at: construct_model::element::Placement { x: 0, y: 0, z: 0 },
            })
            .collect();
        let said = construct_regen::kernel::fits(&edition, floor, &placed).expect_err(case);
        assert_eq!(said, error, "{case}: fits says what building says");
    }
}

/// A room's filled recipe (construct-rooms' `filled`), as the regenerator writes it: the 3800 by
/// 2800 mm room inside a box of 200 mm walls drawn to their centre lines, 2700 mm high, and with
/// `island` the 2000 by 200 mm island wall in it as a hole, clockwise.
pub fn room_of(island: bool) -> Recipe {
    let corner = |x: i64, y: i64, wall: &str| json!({ "at": [x * 6400, y * 6400], "wall": wall });
    let mut loops = vec![json!([
        corner(100, 100, "w-s"),
        corner(3900, 100, "w-e"),
        corner(3900, 2900, "w-n"),
        corner(100, 2900, "w-w"),
    ])];
    if island {
        loops.push(json!([
            corner(1000, 1400, "w-island"),
            corner(1000, 1600, "w-island"),
            corner(3000, 1600, "w-island"),
            corner(3000, 1400, "w-island"),
        ]));
    }
    recipe("room", json!({ "height": q0(2700 * 6400), "loops": loops }))
}

/// A room is its loop, holes and all, extruded from its base up to its height: one closed solid
/// of its area by its height, its bounds the stand-in's box, its outline its outer loop, its faces
/// named `bottom`, `top` and a side per edge of each loop; with nothing hosted on it.
pub fn a_room_is_its_loop_extruded<E: Engine + Send + 'static>(make: impl Fn() -> E, island: bool) {
    let k = kernel(make());
    let room = room_of(island);
    let b = built(&k, &room);
    assert_eq!(b.bounds.min, [100, 100, 0]);
    assert_eq!(b.bounds.max, [3900, 2900, 2700]);
    assert_eq!(
        b.bounds,
        construct_regen::geometry().build(&room).unwrap().bounds
    );
    assert_eq!(
        b.displays[0].outline,
        [[100, 100], [3900, 100], [3900, 2900], [100, 2900]]
    );
    let area: i128 = if island {
        10_640_000 - 400_000
    } else {
        10_640_000
    };
    assert_eq!(signed_six_volume(&b.displays[0].mesh), 6 * area * 2700);
    let names = by_role(&b);
    let sides = if island { 8 } else { 4 };
    assert_eq!(names.len(), 2 + sides, "{names:?}");
    for role in ["bottom", "top", "side.0", "side.3"] {
        assert!(names.contains_key(role), "{role}");
    }
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    assert_eq!(body["by"], json!([0, 0, 2700 * 6400]));
    assert_eq!(
        body["holes"].as_array().map_or(0, Vec::len),
        usize::from(island)
    );
}

/// A filled stair recipe (construct-stairs' `filled` form), every point a whole millimetre: a run
/// 1000 mm wide from the origin towards +x, two risers of 180 mm on a 300 mm going and an
/// underside from 300 mm along at the floor up to 200 mm high at its end, 600 mm along; then a
/// landing 900 mm long and 150 mm thick, its top 360 mm up. In the run's plane its profile is
/// (0, 0), (0, 180), (300, 180), (300, 360), (600, 360), (600, 200), (300, 0): 300 x 180 mm before
/// its middle and 300 x (360 - 100) mm after, 132,000 mm2.
pub fn stair_of() -> Recipe {
    let mm = |p: [i64; 3]| p.map(|c| c * 6400);
    let profile = [
        [0, 0],
        [0, 180],
        [300, 180],
        [300, 360],
        [600, 360],
        [600, 200],
        [300, 0],
    ];
    let side = |y: i64| -> Vec<[i64; 3]> { profile.iter().map(|&[a, z]| mm([a, y, z])).collect() };
    let plan = |corners: [[i64; 2]; 4]| -> Vec<[i64; 2]> {
        corners.iter().map(|&[x, y]| [x * 6400, y * 6400]).collect()
    };
    let landing = [
        [600, 0, 210],
        [1500, 0, 210],
        [1500, 1000, 210],
        [600, 1000, 210],
    ]
    .map(mm);
    recipe(
        "stair",
        json!({
            "material": "concrete-regular",
            "pieces": [
                {
                    "id": "run.1",
                    "treads": 1,
                    "plan": plan([[0, 0], [600, 0], [600, 1000], [0, 1000]]),
                    "loft": [side(0), side(1000)],
                },
                {
                    "id": "landing.1",
                    "plan": plan([[600, 0], [1500, 0], [1500, 1000], [600, 1000]]),
                    "extrude": landing,
                    "by": mm([0, 0, 150]),
                },
            ],
        }),
    )
}

/// A filled railing recipe (construct-railings' `filled` form): a post 50 mm square and 1000 mm
/// high at the origin, a piece of top rail 50 mm square along x for 1000 mm with its top at
/// 1000 mm (its section upright in the plane x = 0), and a piece of handrail 40 mm square 100 mm
/// along y, swept 1000 mm along x and 500 mm up.
pub fn railing_of() -> Recipe {
    let mm = |p: [i64; 3]| p.map(|c| c * 6400);
    let ring = |points: [[i64; 3]; 4]| points.map(mm);
    recipe(
        "railing",
        json!({
            "material": "steel-stainless-aisi-301",
            "pieces": [
                {
                    "id": "post.1.1",
                    "part": "post",
                    "extrude": ring([[-25, -25, 0], [25, -25, 0], [25, 25, 0], [-25, 25, 0]]),
                    "by": mm([0, 0, 1000]),
                },
                {
                    "id": "rail.1.1",
                    "part": "top-rail",
                    "extrude": ring([[0, -25, 1000], [0, 25, 1000], [0, 25, 950], [0, -25, 950]]),
                    "by": mm([1000, 0, 0]),
                },
                {
                    "id": "handrail.1.1",
                    "part": "handrail",
                    "extrude": ring([[0, 80, 900], [0, 120, 900], [0, 120, 860], [0, 80, 860]]),
                    "by": mm([1000, 0, 500]),
                },
            ],
        }),
    )
}

/// A railing is one solid per piece: its post 50 by 50 by 1000 mm, its level rail 50 by 50 mm by
/// 1000 mm, and its sloped handrail a prism of its 40 by 40 mm upright section times the 1000 mm
/// it runs across that section's plane, each a closed mesh of exactly its volume and a part with
/// its function in the railing's material; its bounds the stand-in's box; its faces named by its
/// pieces; the body lists what each piece asked of the engine.
pub fn a_railing_is_its_pieces<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let railing = railing_of();
    let b = built(&k, &railing);
    assert_eq!(b.bounds.min, [-25, -25, 0]);
    assert_eq!(b.bounds.max, [1000, 120, 1400]);
    assert_eq!(
        b.bounds,
        construct_regen::geometry().build(&railing).unwrap().bounds
    );
    let parts = &b.displays[0].parts;
    assert_eq!(
        parts
            .iter()
            .map(|p| p.function.as_str())
            .collect::<Vec<_>>(),
        vec!["post", "top-rail", "handrail"]
    );
    assert!(
        parts
            .iter()
            .all(|p| p.material == "steel-stainless-aisi-301")
    );
    for (at, volume) in [
        (0, 50 * 50 * 1000),
        (1, 50 * 50 * 1000),
        (2, 40 * 40 * 1000),
    ] {
        assert_eq!(
            closed_mesh_six_volume(&part_mesh(&b.displays[0], at)),
            6 * volume,
            "piece {at}"
        );
    }
    let names = by_role(&b);
    let roles: BTreeSet<&str> = names.keys().map(String::as_str).collect();
    assert_eq!(
        roles,
        BTreeSet::from(["post.1.1", "rail.1.1", "handrail.1.1"])
    );
    let mut sorted = b.names.clone();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(construct_regen::kernel::names(&railing).unwrap(), sorted);
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    let asked = body["pieces"].as_array().unwrap();
    assert_eq!(asked.len(), 3);
    assert_eq!(asked[2]["extrude"], railing.args["pieces"][2]["extrude"]);
    assert_eq!(asked[2]["by"], json!([1000 * 6400, 0, 500 * 6400]));
    // A post is extruded up; a rail is lofted along its piece.
    assert_eq!(
        asked
            .iter()
            .map(|a| a["lofted"].clone())
            .collect::<Vec<_>>(),
        vec![json!(false), json!(true), json!(true)]
    );
}

/// A stair is one solid per piece: its run's profile lofted across its 1000 mm width, a closed
/// mesh of exactly 132,000 mm2 by 1000 mm, and its landing's outline extruded up, exactly 900 by
/// 1000 by 150 mm, each a part in the stair's material; its bounds the stand-in's box; its faces
/// named by its pieces (a tread and a riser for each tread of a run, its sides, underside and end,
/// and a landing's top, underside and edges), as `construct_regen::kernel::names` gives them
/// without building; the body lists what each piece asked of the engine, exactly in steps.
pub fn a_stair_is_its_pieces<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let stair = stair_of();
    let b = built(&k, &stair);
    assert_eq!(b.bounds.min, [0, 0, 0]);
    assert_eq!(b.bounds.max, [1500, 1000, 360]);
    assert_eq!(
        b.bounds,
        construct_regen::geometry().build(&stair).unwrap().bounds
    );
    assert_eq!(b.displays[0].deviation, 0);
    assert_eq!(
        b.displays[0].outline,
        vec![[0, 0], [600, 0], [600, 1000], [0, 1000]]
    );
    let parts = &b.displays[0].parts;
    assert_eq!(parts.len(), 2);
    assert!(parts.iter().all(|p| p.material == "concrete-regular"));
    assert_eq!(
        closed_mesh_six_volume(&part_mesh(&b.displays[0], 0)),
        6 * 132_000 * 1000
    );
    assert_eq!(
        closed_mesh_six_volume(&part_mesh(&b.displays[0], 1)),
        6 * 900 * 1000 * 150
    );
    assert_eq!(b.displays[1].mesh, b.displays[0].mesh);
    let names = by_role(&b);
    let roles: BTreeSet<&str> = names.keys().map(String::as_str).collect();
    assert_eq!(
        roles,
        BTreeSet::from([
            "run.1.tread.1",
            "run.1.riser.1",
            "run.1.side.left",
            "run.1.side.right",
            "run.1.underside",
            "run.1.end",
            "landing.1.top",
            "landing.1.underside",
            "landing.1.edge.0",
            "landing.1.edge.1",
            "landing.1.edge.2",
            "landing.1.edge.3",
        ])
    );
    let mut sorted = b.names.clone();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(construct_regen::kernel::names(&stair).unwrap(), sorted);
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    let asked = body["pieces"].as_array().unwrap();
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[0]["loft"], stair.args["pieces"][0]["loft"]);
    assert_eq!(asked[1]["extrude"], stair.args["pieces"][1]["extrude"]);
    assert_eq!(asked[1]["by"], json!([0, 0, 150 * 6400]));
}

/// A mullion profile of `width` by `depth` whole millimetres, centred on the wall's line, in its
/// stored form.
fn curtain_profile(width: i64, depth: i64) -> String {
    format!(
        r#"{{"shape":"rectangle","width":"length:q0:{}","depth":"length:q0:{}","offset":"length:q0:0","material":"timber-douglas-fir"}}"#,
        width * 6400,
        depth * 6400
    )
}

/// A curtain wall type's grid and parts in its stored form (construct-curtain's FORMAT.md):
/// vertical lines every `vertical` mm and horizontal lines every `horizontal` mm from the start
/// (0 for none), 24 mm glazing, and 50 by 150 mm mullions on every line and border when
/// `mullions`, the vertical ones running through.
pub fn curtain_spec(vertical: i64, horizontal: i64, mullions: bool) -> String {
    let layout = |every: i64| {
        if every == 0 {
            r#"{"layout":"none"}"#.to_owned()
        } else {
            format!(
                r#"{{"layout":"spacing","spacing":"length:q0:{}","justify":"start"}}"#,
                every * 6400
            )
        }
    };
    let slot = if mullions {
        curtain_profile(50, 150)
    } else {
        "null".to_owned()
    };
    format!(
        r#"{{"version":1,"vertical":{},"horizontal":{},"panel":{{"kind":"glazed","thickness":"length:q0:153600","offset":"length:q0:0","material":"glass-plate"}},"mullions":{{"interior-vertical":{slot},"interior-horizontal":{slot},"border-vertical":{slot},"border-horizontal":{slot}}},"crossing":"vertical"}}"#,
        layout(vertical),
        layout(horizontal)
    )
}

/// A curtain wall's filled recipe, as the regenerator hands it to a builder: from the origin to
/// `end` (mm), `height` mm high, of the grid and parts `spec`, with its own edits `grid`.
pub fn curtain(end: [i64; 2], height: i64, spec: &str, grid: Option<Value>) -> Recipe {
    let q0 = |mm: i64| format!("length:q0:{}", mm * 6400);
    let mut args = json!({
        "start": [q0(0), q0(0)],
        "end": [q0(end[0]), q0(end[1])],
        "height": q0(height),
        "curtain": spec,
    });
    if let Some(grid) = grid {
        args["grid"] = grid;
    }
    recipe("wall.curtain", args)
}

/// A curtain wall of 6 m by 3 m, vertical lines every 1.5 m and horizontal lines every 1 m, with
/// 50 by 150 mm mullions on every line and border, is one solid per panel and per mullion: 12
/// panels then 31 mullions, each a closed mesh holding exactly its box (the panels between the
/// mullions' faces, 1425, 1450, 1450 and 1425 mm wide by 925, 950 and 925 mm high, 24 mm thick;
/// the vertical mullions 1 m long, running through; the horizontal ones as long as the columns
/// are wide), each with its material; the bounds the stand-in's; its faces the wall's six roles,
/// as `construct_regen::kernel::names` gives them without building.
pub fn a_curtain_wall_is_its_panels_and_mullions<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let wall = curtain([6000, 0], 3000, &curtain_spec(1500, 1000, true), None);
    let b = built(&k, &wall);
    let parts = &b.displays[0].parts;
    assert_eq!(parts.len(), 12 + 31);
    let (columns, rows) = ([1425_i128, 1450, 1450, 1425], [925_i128, 950, 925]);
    let mut expected = Vec::new();
    for w in columns {
        for h in rows {
            expected.push(("panel.glazed", "glass-plate", w * 24 * h));
        }
    }
    for _ in 0..15 {
        expected.push(("mullion", "timber-douglas-fir", 50 * 150 * 1000));
    }
    for _ in 0..4 {
        for w in columns {
            expected.push(("mullion", "timber-douglas-fir", 50 * 150 * w));
        }
    }
    for (at, (function, material, volume)) in expected.iter().enumerate() {
        assert_eq!(parts[at].function, *function, "part {at}");
        assert_eq!(parts[at].material, *material, "part {at}");
        let six = closed_mesh_six_volume(&part_mesh(&b.displays[0], at));
        assert_eq!(six, 6 * volume, "part {at}");
    }
    assert_eq!(b.bounds.min, [0, -75, 0]);
    assert_eq!(b.bounds.max, [6000, 75, 3000]);
    assert_eq!(
        b.bounds,
        construct_regen::geometry().build(&wall).unwrap().bounds
    );
    assert_eq!(
        b.displays[0].outline,
        vec![[0, 75], [0, -75], [6000, -75], [6000, 75]]
    );
    assert_eq!(b.displays[0].deviation, 0);
    assert_eq!(b.displays[1].mesh, b.displays[0].mesh);
    let roles: BTreeSet<String> = by_role(&b).into_keys().collect();
    let six: BTreeSet<String> = WALL_ROLES.iter().map(|r| (*r).to_owned()).collect();
    assert_eq!(roles, six);
    assert_eq!(construct_regen::kernel::names(&wall).unwrap(), b.names);
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    assert_eq!(body["solids"].as_array().unwrap().len(), 43);
    assert_eq!(body["solids"][0]["key"], "panel.0.0");
    assert!(body.get("doors").is_none());
    assert_eq!(
        built(&k, &wall).body,
        b.body,
        "the same recipe, the same bytes"
    );
}

/// Mullions made from the document's profiles are their sections swept along them (job 14.1c):
/// in a 3 m by 2 m curtain wall of 1.5 m columns and 1 m rows, its interior vertical mullions a
/// tee 60 by 120 mm (a 10 mm flange, an 8 mm web: 1480 mm2) and its interior horizontal ones a
/// hollow box 60 by 100 mm with 5 mm walls (1500 mm2), every part is one closed solid holding
/// exactly its section times its length: the tee in two pieces 1 m long, swept up and running
/// through; the box in two pieces 1496 mm long, each stopping at the tee's web (its flange stands
/// beyond the box's depth), swept along the wall with its hole through them; the four panels
/// between, 1496 by 970 mm, to the tee's web and the box's faces. Its bounds are the stand-in's,
/// its faces the wall's six roles, its names as `construct_regen::kernel::names` gives them. Only
/// an engine that extrudes any polygon, with holes and along any direction, runs this case.
pub fn a_profiled_mullion_is_its_section_swept<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let q0 = |mm: i64| format!("length:q0:{}", mm * 6400);
    let layout = |mm: i64| {
        format!(
            r#"{{"layout":"spacing","spacing":"{}","justify":"start"}}"#,
            q0(mm)
        )
    };
    let slot = |profile: &str| {
        format!(
            r#"{{"shape":"profile","profile":"{profile}","offset":"{}","material":"timber-douglas-fir"}}"#,
            q0(0)
        )
    };
    let spec = format!(
        r#"{{"version":3,"vertical":{},"horizontal":{},"panel":{{"kind":"glazed","thickness":"{}","offset":"{}","material":"glass-plate"}},"mullions":{{"interior-vertical":{},"interior-horizontal":{},"border-vertical":null,"border-horizontal":null}},"crossing":"vertical"}}"#,
        layout(1500),
        layout(1000),
        q0(24),
        q0(0),
        slot("tee-60"),
        slot("box-60")
    );
    let tee = format!(
        r#"{{"version":1,"profile":{{"shape":"tee","width":"{}","depth":"{}","flange":"{}","web":"{}"}}}}"#,
        q0(60),
        q0(120),
        q0(10),
        q0(8)
    );
    let hollow = format!(
        r#"{{"version":1,"profile":{{"shape":"box","width":"{}","depth":"{}","wall":"{}"}}}}"#,
        q0(60),
        q0(100),
        q0(5)
    );
    let mut wall = curtain([3000, 0], 2000, &spec, None);
    wall.args.insert(
        "profiles".to_owned(),
        json!({ "box-60": hollow, "tee-60": tee }),
    );
    let b = built(&k, &wall);
    let parts = &b.displays[0].parts;
    let mut found: Vec<(String, String, i128)> = (0..parts.len())
        .map(|at| {
            (
                parts[at].function.clone(),
                parts[at].material.clone(),
                closed_mesh_six_volume(&part_mesh(&b.displays[0], at)),
            )
        })
        .collect();
    found.sort();
    let mut expected = Vec::new();
    for _ in 0..4 {
        expected.push(("panel.glazed", "glass-plate", 1496 * 970 * 24));
    }
    for _ in 0..2 {
        expected.push(("mullion", "timber-douglas-fir", 1480 * 1000));
        expected.push(("mullion", "timber-douglas-fir", 1500 * 1496));
    }
    let mut expected: Vec<(String, String, i128)> = expected
        .into_iter()
        .map(|(f, m, v)| (f.to_owned(), m.to_owned(), 6 * v))
        .collect();
    expected.sort();
    assert_eq!(found, expected);
    assert_eq!(b.bounds.min, [0, -60, 0]);
    assert_eq!(b.bounds.max, [3000, 60, 2000]);
    assert_eq!(
        b.bounds,
        construct_regen::geometry().build(&wall).unwrap().bounds
    );
    let roles: BTreeSet<String> = by_role(&b).into_keys().collect();
    let six: BTreeSet<String> = WALL_ROLES.iter().map(|r| (*r).to_owned()).collect();
    assert_eq!(roles, six);
    assert_eq!(construct_regen::kernel::names(&wall).unwrap(), b.names);
    // The body lists what each solid asked of the engine: the box's two pieces with its hole,
    // swept along the wall; the tee's two swept up; the panels as boxes.
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    let solids = body["solids"].as_array().unwrap();
    assert_eq!(solids.len(), 8);
    let holed: Vec<&Value> = solids.iter().filter(|s| s.get("holes").is_some()).collect();
    assert_eq!(holed.len(), 2);
    for s in &holed {
        assert_eq!(s["holes"].as_array().unwrap().len(), 1);
        assert!(s["by"][0].as_i64().unwrap() > 0);
        assert_eq!(
            (s["by"][1].as_i64(), s["by"][2].as_i64()),
            (Some(0), Some(0))
        );
    }
    assert_eq!(
        built(&k, &wall).body,
        b.body,
        "the same recipe, the same bytes"
    );
}

/// A version 3 curtain wall type's grid and parts (construct-curtain's FORMAT.md): vertical lines
/// every `vertical` mm from the start (0 for none), no horizontal lines, 24 mm glazing on the
/// wall's line, and its interior and border vertical mullions made from the document's profiles
/// `interior` and `border` (none where `None`), on the line, of timber.
pub fn profiled_spec(vertical: i64, interior: Option<&str>, border: Option<&str>) -> String {
    let mm = |v: i64| q0(v * 6400);
    let layout = if vertical == 0 {
        r#"{"layout":"none"}"#.to_owned()
    } else {
        format!(
            r#"{{"layout":"spacing","spacing":"{}","justify":"start"}}"#,
            mm(vertical)
        )
    };
    let slot = |profile: Option<&str>| {
        profile.map_or_else(
            || "null".to_owned(),
            |id| {
                format!(
                    r#"{{"shape":"profile","profile":"{id}","offset":"{}","material":"timber-douglas-fir"}}"#,
                    mm(0)
                )
            },
        )
    };
    format!(
        r#"{{"version":3,"vertical":{layout},"horizontal":{{"layout":"none"}},"panel":{{"kind":"glazed","thickness":"{}","offset":"{}","material":"glass-plate"}},"mullions":{{"interior-vertical":{},"interior-horizontal":null,"border-vertical":{},"border-horizontal":null}},"crossing":"vertical"}}"#,
        mm(24),
        mm(0),
        slot(interior),
        slot(border)
    )
}

/// A profile's stored text (construct-profiles' FORMAT.md): version 1 of `shape`, its JSON.
pub fn profile_text(shape: &str) -> String {
    format!(r#"{{"version":1,"profile":{shape}}}"#)
}

/// A corner angle 100 by 100 mm with 10 mm legs (1900 mm2), stored.
pub fn corner_angle_100() -> String {
    let mm = |v: i64| q0(v * 6400);
    profile_text(&format!(
        r#"{{"shape":"corner-angle","width":"{}","depth":"{}","thickness":"{}"}}"#,
        mm(100),
        mm(100),
        mm(10)
    ))
}

/// The distinct points of part `at` of `display`'s mesh.
fn part_points(display: &construct_model::geometry::Display, at: usize) -> BTreeSet<[i64; 3]> {
    let mesh = part_mesh(display, at);
    mesh.indices
        .iter()
        .map(|&i| {
            let i = usize::try_from(i).unwrap() * 3;
            [
                mesh.positions[i],
                mesh.positions[i + 1],
                mesh.positions[i + 2],
            ]
        })
        .collect()
}

/// Each part of `b`'s finest display: its function and its closed mesh's six-volume, in order.
fn part_volumes(b: &Built) -> Vec<(String, i128)> {
    let display = &b.displays[0];
    (0..display.parts.len())
        .map(|at| {
            (
                display.parts[at].function.clone(),
                closed_mesh_six_volume(&part_mesh(display, at)),
            )
        })
        .collect()
}

/// `(function, mm3)` written as [`part_volumes`] gives it: six times the volume.
fn six(list: &[(&str, i128)]) -> Vec<(String, i128)> {
    list.iter().map(|&(f, v)| (f.to_owned(), 6 * v)).collect()
}

/// A round mullion is the 48-corner polygon its profile is drawn as, swept (job 14.1c, round 1):
/// in a 3 m by 2 m curtain wall with a 60 mm round on its line at 1.5 m, the two panels end on
/// the round's tangent planes at their line (1470 mm wide), each exactly its box; the round is
/// one closed solid whose 96 points are its 48 corners at its foot and its top, each the nearest
/// millimetre, the same points and the same volume as the stand-in draws (the engine swept the
/// polygon the plan gives, corner for corner); the body asks for 48 corners.
pub fn a_round_mullion_is_its_48_corner_polygon_swept<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let round = profile_text(&format!(
        r#"{{"shape":"circle","diameter":"{}"}}"#,
        q0(60 * 6400)
    ));
    let mut wall = curtain(
        [3000, 0],
        2000,
        &profiled_spec(1500, Some("round-60"), None),
        None,
    );
    wall.args
        .insert("profiles".to_owned(), json!({ "round-60": round }));
    let b = built(&k, &wall);
    let stand_in = construct_regen::geometry().build(&wall).unwrap();
    let found = part_volumes(&b);
    assert_eq!(
        found[..2],
        six(&[
            ("panel.glazed", 1470 * 24 * 2000),
            ("panel.glazed", 1470 * 24 * 2000)
        ])
    );
    assert_eq!(found.len(), 3);
    let (display, drawn) = (&b.displays[0], &stand_in.displays[0]);
    assert_eq!(
        (
            display.parts[2].function.as_str(),
            drawn.parts[2].function.as_str()
        ),
        ("mullion", "mullion")
    );
    assert_eq!(found[2].1, closed_mesh_six_volume(&part_mesh(drawn, 2)));
    let points = part_points(display, 2);
    assert_eq!(points.len(), 96);
    assert_eq!(points, part_points(drawn, 2));
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    let solids = body["solids"].as_array().unwrap();
    assert_eq!(solids[2]["extrude"].as_array().unwrap().len(), 48);
    assert_eq!(b.bounds, stand_in.bounds);
}

/// A person's own outline with corners on a straight line through their neighbours is swept
/// without them (construct-profiles' FORMAT.md): a tee 60 by 100 mm drawn with ten corners, one
/// halfway along its flange's edge and one on its web's side, is asked of the engine with its
/// eight, and is one closed solid of exactly its area (1200 mm2 of flange and 1600 mm2 of web)
/// times its 2 m; the panels either side end at its web, 1490 mm wide.
pub fn an_own_outline_with_corners_on_a_line_is_swept<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let corners: Vec<[String; 2]> = [
        [-30, -50],
        [0, -50],
        [30, -50],
        [30, -30],
        [10, -30],
        [10, 0],
        [10, 50],
        [-10, 50],
        [-10, -30],
        [-30, -30],
    ]
    .iter()
    .map(|&[u, v]| [q0(u * 6400), q0(v * 6400)])
    .collect();
    let own = profile_text(&format!(
        r#"{{"shape":"own","outline":{}}}"#,
        serde_json::to_string(&corners).unwrap()
    ));
    let mut wall = curtain(
        [3000, 0],
        2000,
        &profiled_spec(1500, Some("own-tee"), None),
        None,
    );
    wall.args
        .insert("profiles".to_owned(), json!({ "own-tee": own }));
    let b = built(&k, &wall);
    assert_eq!(
        part_volumes(&b),
        six(&[
            ("panel.glazed", 1490 * 24 * 2000),
            ("panel.glazed", 1490 * 24 * 2000),
            ("mullion", 2800 * 2000),
        ])
    );
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    let solids = body["solids"].as_array().unwrap();
    assert_eq!(solids[2]["extrude"].as_array().unwrap().len(), 8);
    assert_eq!(
        b.bounds,
        construct_regen::geometry().build(&wall).unwrap().bounds
    );
}

/// A corner profile on the border at a curtain wall's start is mirrored (construct-curtain's
/// FORMAT.md, version 3): in a 3 m by 2 m curtain wall bordered by a 100 by 100 mm corner angle
/// with 10 mm legs, each border is one closed solid of exactly 1900 mm2 times 2 m, the one at the
/// start exactly the one at the end mirrored about the wall's middle, point for point; the panel
/// between ends at each upright leg, 2980 mm wide.
pub fn a_mirrored_corner_profile_is_swept<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let mut wall = curtain(
        [3000, 0],
        2000,
        &profiled_spec(0, None, Some("corner-100")),
        None,
    );
    wall.args.insert(
        "profiles".to_owned(),
        json!({ "corner-100": corner_angle_100() }),
    );
    let b = built(&k, &wall);
    assert_eq!(
        part_volumes(&b),
        six(&[
            ("panel.glazed", 2980 * 24 * 2000),
            ("mullion", 1900 * 2000),
            ("mullion", 1900 * 2000),
        ])
    );
    let display = &b.displays[0];
    let mirrored: BTreeSet<[i64; 3]> = part_points(display, 2)
        .into_iter()
        .map(|[x, y, z]| [3000 - x, y, z])
        .collect();
    assert_eq!(part_points(display, 1), mirrored);
    assert!(part_points(display, 1).contains(&[0, -50, 0]));
    assert_eq!(b.bounds.min, [0, -50, 0]);
    assert_eq!(b.bounds.max, [3000, 50, 2000]);
    assert_eq!(
        b.bounds,
        construct_regen::geometry().build(&wall).unwrap().bounds
    );
}

/// An embedded curtain wall of mullions made from profiles is swept on its host's line: 4 m by
/// 2.4 m, 1 m along a 6 m partition, a tee 60 by 120 mm on its line at 2 m and a corner angle on
/// each border, seated as the regenerator seats it, stands from 1 to 5 m along x; each part is one
/// closed solid of exactly its volume (the panels 1986 mm wide, between the corner angles' upright
/// legs and the tee's web).
pub fn an_embedded_curtain_wall_of_profiles_is_swept<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let mm = |v: i64| q0(v * 6400);
    let host = layered_wall([0, 0], [6000, 0], 3000, &PARTITION);
    let spec = construct_curtain::CurtainSpec::from_text(&profiled_spec(
        2000,
        Some("tee-60"),
        Some("corner-100"),
    ))
    .unwrap();
    let own = construct_curtain::embedded_recipe(
        construct_params::Length::from_mm(4000),
        construct_params::Length::from_mm(2400),
        &construct_curtain::Edits::new(),
    )
    .unwrap();
    let mut cw = construct_curtain::filled(&own, &spec).unwrap();
    let tee = profile_text(&format!(
        r#"{{"shape":"tee","width":"{}","depth":"{}","flange":"{}","web":"{}"}}"#,
        mm(60),
        mm(120),
        mm(10),
        mm(8)
    ));
    cw.args.insert(
        "profiles".to_owned(),
        json!({ "corner-100": corner_angle_100(), "tee-60": tee }),
    );
    let (at, seated) = seat_on(&k.edition(), &host, ("CW-1", &cw), ("exterior", 1000, 0));
    assert_eq!((at.x, at.y, at.z), (0, 0, 0));
    let b = built(&k, &seated);
    let mut found = part_volumes(&b);
    found.sort();
    let mut expected = six(&[
        ("panel.glazed", 1986 * 24 * 2400),
        ("panel.glazed", 1986 * 24 * 2400),
        ("mullion", 1900 * 2400),
        ("mullion", 1900 * 2400),
        ("mullion", 1480 * 2400),
    ]);
    expected.sort();
    assert_eq!(found, expected);
    assert_eq!(b.bounds.min, [1000, -60, 0]);
    assert_eq!(b.bounds.max, [5000, 60, 2400]);
    assert_eq!(
        b.bounds,
        construct_regen::geometry().build(&seated).unwrap().bounds
    );
}

/// Two curtain walls that meet square are one corner member between them, swept (job 14.1c,
/// round 1; construct-curtain's FORMAT.md, "Corners"): walls 3 m high from the origin 6 m along x
/// and from there 4 m along y, each bordered by a 100 by 100 mm corner angle with 10 mm legs and
/// cornered by construct-curtain's rule. The first, whose end meets the second's start, builds the
/// member: one closed solid of exactly 1900 mm2 times 3 m whose twelve points are the angle's six
/// corners hugging the corner's outside faces (x 6050, y -50), at its foot and its top. The second
/// builds no border at that end. Each glass is one closed solid ending on the mitre at its inner
/// face, the first's at 5988 mm along x and the second's from 12 mm along y, so the two touch.
pub fn a_curtain_corner_is_one_member_swept<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let spec = profiled_spec(0, None, Some("corner-100"));
    let mut first = curtain([6000, 0], 3000, &spec, None);
    let mut second = curtain([6000, 4000], 3000, &spec, None);
    second
        .args
        .insert("start".to_owned(), json!([q0(6000 * 6400), q0(0)]));
    for wall in [&mut first, &mut second] {
        wall.args.insert(
            "profiles".to_owned(),
            json!({ "corner-100": corner_angle_100() }),
        );
    }
    let meeting = |id, recipe| construct_curtain::Meeting {
        id,
        recipe,
        base: construct_params::Length::from_steps(0),
    };
    let (a, _) =
        construct_curtain::with_corners(&meeting("CW-A", &first), &[meeting("CW-B", &second)])
            .unwrap();
    let (b, _) =
        construct_curtain::with_corners(&meeting("CW-B", &second), &[meeting("CW-A", &first)])
            .unwrap();
    let (built_a, built_b) = (built(&k, &a), built(&k, &b));
    assert_eq!(
        part_volumes(&built_a),
        six(&[
            ("panel.glazed", 5978 * 24 * 3000),
            ("mullion", 1900 * 3000),
            ("mullion", 1900 * 3000),
        ])
    );
    assert_eq!(
        part_volumes(&built_b),
        six(&[("panel.glazed", 3978 * 24 * 3000), ("mullion", 1900 * 3000),])
    );
    let outline = [
        [6050, -50],
        [6050, 50],
        [6040, 50],
        [6040, -40],
        [5950, -40],
        [5950, -50],
    ];
    let member: BTreeSet<[i64; 3]> = [0, 3000]
        .iter()
        .flat_map(|&z| outline.map(|[x, y]| [x, y, z]))
        .collect();
    assert_eq!(part_points(&built_a.displays[0], 2), member);
    assert_eq!(built_a.bounds.min, [0, -50, 0]);
    assert_eq!(built_a.bounds.max, [6050, 50, 3000]);
    assert_eq!(built_b.bounds.min, [5950, 12, 0]);
    assert_eq!(built_b.bounds.max, [6050, 4000, 3000]);
    let glass_a = part_points(&built_a.displays[0], 0);
    let glass_b = part_points(&built_b.displays[0], 0);
    assert!(glass_a.contains(&[5988, 12, 0]));
    assert!(glass_b.contains(&[5988, 12, 0]));
    for (wall, built) in [(&a, &built_a), (&b, &built_b)] {
        assert_eq!(
            built.bounds,
            construct_regen::geometry().build(wall).unwrap().bounds
        );
    }
}

/// A door panel is its family's solids, sized to its panel: in a 6 m by 3 m curtain wall of 1 m
/// columns with a horizontal line added at 2.1 m and no mullions, the library's single-swing door
/// in the cell from 1 m along stands inside that cell (1 to 2 m along), drawn as parts named for
/// its family's steps, as the stand-in draws them; the other 11 panels are glazed. The body names
/// the door, its size and where it stands.
pub fn a_door_panel_is_its_familys_solids<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let (content, _) = construct_regen::families::Library::baked()
        .family("library.doors-windows.single-swing-door")
        .unwrap();
    let q0 = |mm: i64| format!("length:q0:{}", mm * 6400);
    let grid = json!({
        "added": { "vertical": [], "horizontal": [q0(2100)] },
        "removed": { "vertical": [], "horizontal": [] },
        "omitted": [],
        "panels": [{ "at": [q0(1000), q0(0)],
            "panel": { "kind": "door", "family": content.as_str(), "type": "d900x2100" } }],
    });
    let wall = curtain([6000, 0], 3000, &curtain_spec(1000, 0, false), Some(grid));
    let b = built(&k, &wall);
    let parts = &b.displays[0].parts;
    let glazed = parts
        .iter()
        .filter(|p| p.function == "panel.glazed")
        .count();
    assert_eq!(glazed, 11);
    let doors: Vec<_> = parts
        .iter()
        .filter(|p| p.function.starts_with("door."))
        .collect();
    assert_ne!(doors.len(), 0);
    for door in &doors {
        for [x, _] in &door.outline {
            assert!((1000..=2000).contains(x), "{door:?}");
        }
    }
    let stand_in = construct_regen::geometry().build(&wall).unwrap();
    let functions = |parts: &[construct_model::geometry::Part]| -> Vec<String> {
        parts.iter().map(|p| p.function.clone()).collect()
    };
    assert_eq!(functions(parts), functions(&stand_in.displays[0].parts));
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    let door = &body["doors"][0];
    assert_eq!(door["family"], content.as_str());
    assert_eq!(door["width"], json!(q0(1000)));
    assert_eq!(door["height"], json!(q0(2100)));
    assert_eq!(door["origin"], json!([1500 * 6400, 0, 0]));
    assert!(b.bounds.max[2] <= 3000 && b.bounds.min[0] >= 0);
}

/// The walls at an angle the suite hosts in (piece A83): 5 m long from the origin, their ends in
/// whole millimetres, at 30, 45 and 60 degrees (each end the nearest millimetre to it) and at a
/// 3:4:5 slope.
pub const ANGLES: [(&str, [i64; 2]); 4] = [
    ("30 degrees", [4330, 2500]),
    ("45 degrees", [3536, 3536]),
    ("60 degrees", [2500, 4330]),
    ("3:4:5", [3000, 4000]),
];

/// Whether `m` is the nearest whole number to `n / sqrt(dd)`, a half away from zero, asked of
/// whole numbers by squaring: `(2|m| - 1)^2 dd <= (2n)^2 < (2|m| + 1)^2 dd`, `m` signed as `n`.
pub fn is_nearest(m: i64, n: i128, dd: i128) -> bool {
    let (m, n2) = (i128::from(m), (2 * n).pow(2));
    let signed = m == 0 || (m > 0) == (n > 0);
    let low = if m == 0 {
        0
    } else {
        (2 * m.abs() - 1).pow(2) * dd
    };
    signed && low <= n2 && n2 < (2 * m.abs() + 1).pow(2) * dd
}

/// Whether the plan point `got` (grid steps from the wall's start) is, on each axis, the nearest
/// grid step to the point `along` the wall's line (of direction `d`, in steps) and `left` to its
/// left: one rounding from the exact point, as the builder promises.
pub fn lands_at(d: [i64; 2], [along, left]: [i64; 2], got: [i64; 2]) -> bool {
    let [dx, dy] = d.map(i128::from);
    let (along, left) = (i128::from(along), i128::from(left));
    let dd = dx * dx + dy * dy;
    is_nearest(got[0], along * dx - left * dy, dd) && is_nearest(got[1], along * dy + left * dx, dd)
}

/// An element `key` of `recipe` hosted on the `role` side of the filled layered wall `wall`,
/// `along` and `up` millimetres, seated as the regenerator seats it (construct-regen's
/// `hosting::seat`): its place in the wall's frame and its recipe as the builder is handed it.
pub fn seat_on(
    edition: &construct_model::geometry::Edition,
    wall: &Recipe,
    (key, recipe): (&str, &Recipe),
    (role, along, up): (&str, i32, i32),
) -> (construct_model::element::Placement, Recipe) {
    use construct_model::element::{Element, Placement};
    use construct_regen::hosting;
    let id = |text: &str| kit_core::Id::parse(text).unwrap();
    let element = |key: &str, recipe: &Recipe| Element {
        id: id(key),
        document: id("doc"),
        kind: "door".to_owned(),
        name: key.to_owned(),
        level: 0,
        placement: Placement { x: 0, y: 0, z: 0 },
        recipe: recipe.clone(),
        props: BTreeMap::new(),
        references: Vec::new(),
    };
    let host = element("W-1", wall);
    let mut hosted = element(key, recipe);
    let face = hosting::side_by_role(edition, wall, role).unwrap();
    hosting::write(
        &mut hosted,
        &host.id,
        &face,
        construct_params::Length::from_mm(along),
        construct_params::Length::from_mm(up),
    );
    let how = hosting::read(&hosted).unwrap().unwrap();
    hosting::seat(edition, &host, wall, &hosted, &hosted.recipe, &how)
        .unwrap_or_else(|e| panic!("{key} is seated: {e}"))
}

/// One element the any-angle case hosts: its key and recipe, its side, along and up, and its
/// opening's along and up, in millimetres.
type AtAngle<'a> = (&'a str, &'a Recipe, &'a str, i32, i32, [i64; 2], [i64; 2]);

/// A door, a window, a plain opening and a placed door, each in a three-layer wall at 30, 45 and
/// 60 degrees and at a 3:4:5 slope (piece A83), fit and cut it as along an axis: `fits` passes
/// them; each opening lies in the wall's frame exactly where its offsets put it; each layer is
/// made of its cells outside the openings (the wall cut at its ends and every jamb: five stretches
/// beside the openings their whole height, a piece over each door and a piece under and over the
/// window and the opening, eleven), every cell corner either the
/// layer's own at the wall's ends or the nearest grid step to a frame point on one of its faces
/// at a jamb (on the 3:4:5 wall, exactly that point), swept straight up; each layer holds a
/// volume. Each element built alone builds on this engine and on the stand-in, placed at the
/// nearest millimetre to the origin its seat puts it at; the box door's own corners are its
/// seat's frame points, rounded once, and those on the exterior face are exactly the exterior
/// layer's corners at its jambs: it stands in its hole on the same grid points; and each family's
/// every point stands inside its opening, across the wall's thickness.
#[allow(
    clippy::too_many_lines,
    reason = "four elements in four walls, each asked of the wall, of itself and of the stand-in"
)]
pub fn elements_at_any_angle_cut_their_wall_and_stand_in_it<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    use construct_families::Turn;
    use construct_model::geometry::Hosted as HostedAt;
    let k = kernel(make());
    let edition = k.edition();
    let door = recipe(
        "door.single",
        json!({ "width": 900, "thickness": 100, "height": 2100, "axis": "x" }),
    );
    let opening = plain_opening(600, 1200, "x");
    let window = placed(WINDOW_FAMILY, "w1200x1200", Turn::None);
    let leaf = placed(DOOR_FAMILY, "d900x2100", Turn::None);
    let mm = 6400_i64;
    let elements: [AtAngle<'_>; 4] = [
        ("D-1", &door, "exterior", 300, 0, [300, 1200], [0, 2100]),
        (
            "F-1",
            &window,
            "exterior",
            2000,
            0,
            [1400, 2600],
            [900, 2100],
        ),
        (
            "O-1",
            &opening,
            "interior",
            2800,
            900,
            [2800, 3400],
            [900, 2100],
        ),
        ("F-2", &leaf, "interior", 4000, 0, [3550, 4450], [0, 2100]),
    ];
    for (name, end) in ANGLES {
        let wall = layered_wall([0, 0], end, 2700, &THREE);
        let d = end.map(|c| c * mm);
        let seated: Vec<_> = elements
            .iter()
            .map(|(key, recipe, role, along, up, ..)| {
                seat_on(&edition, &wall, (key, recipe), (role, *along, *up))
            })
            .collect();
        let list: Vec<HostedAt<'_>> = elements
            .iter()
            .zip(&seated)
            .map(|(e, (at, recipe))| HostedAt {
                key: e.0,
                recipe,
                at: *at,
            })
            .collect();
        construct_regen::kernel::fits(&edition, &wall, &list)
            .unwrap_or_else(|e| panic!("{name}: they fit: {e}"));
        let built = Geometry::build_hosting(&k, &wall, &list)
            .unwrap_or_else(|e| panic!("{name}: the wall builds with them: {e}"));
        let body: Value = serde_json::from_slice(&built.body).unwrap();
        assert!(
            body.get("subtract").is_none(),
            "{name}: nothing is subtracted"
        );
        for (key, .., [a0, a1], [foot, head]) in &elements {
            let opening = body["openings"]
                .as_array()
                .unwrap()
                .iter()
                .find(|o| o["key"] == *key)
                .unwrap_or_else(|| panic!("{name}: {key} is cut"));
            assert_eq!(opening["along"], json!([a0 * mm, a1 * mm]), "{name}: {key}");
            assert_eq!(
                opening["up"],
                json!([foot * mm, head * mm]),
                "{name}: {key}"
            );
        }
        let jambs: Vec<i64> = elements
            .iter()
            .flat_map(|e| [e.5[0] * mm, e.5[1] * mm])
            .collect();
        let plan = construct_regen::wall_plan::Layered::of(&wall).unwrap();
        let mut exterior_corners = Vec::new();
        for (layer, asked) in plan.layers.iter().zip(body["layers"].as_array().unwrap()) {
            let cells = asked["cells"].as_array().unwrap();
            assert_eq!(cells.len(), 11, "{name}");
            let faces = [layer.exterior, layer.interior];
            let ends: Vec<[i64; 2]> = faces
                .iter()
                .flat_map(|&o| plan.plan.face(o).unwrap())
                .collect();
            for cell in cells {
                let corners: Vec<[i64; 3]> =
                    serde_json::from_value(cell["extrude"].clone()).unwrap();
                let by: [i64; 3] = serde_json::from_value(cell["by"].clone()).unwrap();
                assert_eq!(
                    (by[0], by[1]),
                    (0, 0),
                    "{name}: a cell is swept straight up"
                );
                assert!(by[2] > 0, "{name}");
                for c in &corners {
                    let at = [c[0], c[1]];
                    let on_a_jamb = jambs.iter().any(|&a| {
                        faces.iter().any(|&o| {
                            let landed = lands_at(d, [a, -o], at);
                            if landed && name == "3:4:5" {
                                // (3, 4) / 5 takes a multiple of five steps to a grid point.
                                let l = 5000 * mm;
                                assert_eq!(at[0] * l, a * d[0] + o * d[1]);
                                assert_eq!(at[1] * l, a * d[1] - o * d[0]);
                            }
                            landed
                        })
                    });
                    assert!(
                        on_a_jamb || ends.contains(&at),
                        "{name}: a cell corner {c:?} is neither a jamb's nor the layer's own"
                    );
                }
                if layer.exterior == plan.outer().0 {
                    exterior_corners.extend(corners.iter().map(|c| [c[0], c[1]]));
                }
            }
        }
        assert_eq!(built.displays[0].parts.len(), 3, "{name}");
        for at in 0..3 {
            let six = pieces_six_volume(&part_mesh(&built.displays[0], at));
            assert!(six > 0, "{name}: layer {at} holds a volume");
        }
        for ((key, _, _, _, _, [a0, a1], [foot, head]), (at, recipe)) in
            elements.iter().zip(&seated)
        {
            let own = k
                .build(recipe)
                .unwrap_or_else(|e| panic!("{name}: {key} builds: {e}"));
            construct_regen::stand_in::Boxes
                .build(recipe)
                .unwrap_or_else(|e| panic!("{name}: {key} builds on the stand-in: {e}"));
            let seat = construct_regen::hosting::seat_of(recipe).unwrap().unwrap();
            let origin = seat.plan([0, 0]).unwrap();
            let nearest = |steps: i64| construct_regen::wall_plan::nearest_mm(steps).0;
            assert_eq!(
                [
                    nearest(origin[0] + at.x * mm),
                    nearest(origin[1] + at.y * mm)
                ],
                [at.x, at.y],
                "{name}: {key} is placed at the nearest millimetre to its origin"
            );
            if *key == "D-1" {
                // Flush with the exterior face, 115 mm right of the line, 100 mm into the wall.
                let own_body: Value = serde_json::from_slice(&own.body).unwrap();
                let corners: Vec<[i64; 3]> =
                    serde_json::from_value(own_body["extrude"].clone()).unwrap();
                let (s0, s1) = (-115 * mm, -15 * mm);
                let frame = [[a0 * mm, s0], [a1 * mm, s0], [a1 * mm, s1], [a0 * mm, s1]];
                for (c, f) in corners.iter().zip(frame) {
                    let got = [c[0] + at.x * mm, c[1] + at.y * mm];
                    assert!(lands_at(d, f, got), "{name}: the door's corner {got:?}");
                    if f[1] == s0 {
                        assert!(
                            exterior_corners.contains(&got),
                            "{name}: the door's corner {got:?} is its hole's"
                        );
                    }
                }
            }
            if key.starts_with('F') {
                family_stands_in(name, key, end, *at, &own, [*a0, *a1], [*foot, *head]);
            }
        }
    }
}

/// A joined wall builds joined with nothing hosted at an angle and with a door along an axis:
/// the wall at 30 degrees joined at an L to a wall square to it, bare, and the L's wall along x
/// with a door in it. Each one's display outline is its joined outline, which is not its strip.
pub fn joined_walls_bare_or_along_an_axis_with_a_door_are_built_joined<
    E: Engine + Send + 'static,
>(
    make: impl Fn() -> E,
) {
    use construct_model::geometry::Hosted as HostedAt;
    use construct_regen::wall_plan::{Layered, nearest_mm};
    let k = kernel(make());
    let edition = k.edition();
    let joined_outline = |wall: &Recipe| -> Vec<[i64; 2]> {
        let plan = Layered::of(wall).unwrap();
        let outline: Vec<[i64; 2]> = plan
            .joined
            .expect("the wall is joined")
            .outline
            .iter()
            .map(|p| p.map(|c| nearest_mm(c).0))
            .collect();
        let strip = Geometry::build(
            &k,
            &Recipe::construct(&wall.op, {
                let mut args = wall.args.clone();
                args.remove("joins");
                args
            }),
        )
        .unwrap();
        assert_ne!(
            strip.displays[0].outline, outline,
            "{}: the joined outline is not the strip",
            wall.op
        );
        outline
    };
    let a = layered_wall([0, 0], [4330, 2500], 2700, &THREE);
    let b = layered_wall([4330, 2500], [1830, 6830], 2700, &THREE);
    let at_angle = &construct_regen::joins::among(&[("A", &a), ("B", &b)])[0];
    let bare = Geometry::build(&k, at_angle).unwrap();
    assert_eq!(
        bare.displays[0].outline,
        joined_outline(at_angle),
        "the wall at an angle with nothing hosted is built joined"
    );
    let door = recipe(
        "door.single",
        json!({ "width": 900, "thickness": 100, "height": 2100, "axis": "x" }),
    );
    let on_x = &joined_l()[0];
    let (at, seated) = seat_on(&edition, on_x, ("D-1", &door), ("exterior", 1000, 0));
    let list = [HostedAt {
        key: "D-1",
        recipe: &seated,
        at,
    }];
    let built = Geometry::build_hosting(&k, on_x, &list).unwrap();
    assert_eq!(
        built.displays[0].outline,
        joined_outline(on_x),
        "the wall along x with a door is built joined"
    );
}

/// Twice the signed area of a plan ring of grid points, in square steps: positive when it runs
/// anticlockwise ([`twice_area`] on the ring's corners).
fn twice_area_of_steps(ring: &[[i64; 2]]) -> i128 {
    let corners: Vec<[i128; 2]> = ring.iter().map(|p| p.map(i128::from)).collect();
    twice_area(&corners)
}

/// Whether the plan ring `ring` turns left at every corner: strictly convex, anticlockwise.
fn strictly_convex(ring: &[[i64; 2]]) -> bool {
    let n = ring.len();
    n >= 3
        && (0..n).all(|i| {
            let (a, b, c) = (ring[i], ring[(i + 1) % n], ring[(i + 2) % n]);
            i128::from(b[0] - a[0]) * i128::from(c[1] - b[1])
                - i128::from(b[1] - a[1]) * i128::from(c[0] - b[0])
                > 0
        })
}

/// Whether `got` is, on each axis, within half a step of where the side from `p` to `q` crosses
/// the upright plane `along` steps along the line from the origin along `d`: the true crossing,
/// worked in doubles from numbers far under 2^53, as a bound, not as the rule.
#[allow(
    clippy::cast_precision_loss,
    clippy::many_single_char_names,
    reason = "a test's bound in steps, from numbers far under 2^53, in the geometry's own names"
)]
fn crosses_at(d: [i64; 2], along: i64, (p, q): ([i64; 2], [i64; 2]), got: [i64; 2]) -> bool {
    let f = |v: i64| v as f64;
    let length = f(d[0]).hypot(f(d[1]));
    let place = |x: f64, y: f64| (x * f(d[0]) + y * f(d[1])) / length;
    let (from, to) = (place(f(p[0]), f(p[1])), place(f(q[0]), f(q[1])));
    if (to - from).abs() < 1e-9 {
        return false;
    }
    let t = (f(along) - from) / (to - from);
    (0.0..=1.0).contains(&t)
        && (f(got[0]) - (f(p[0]) + t * f(q[0] - p[0]))).abs() <= 0.5 + 1e-6
        && (f(got[1]) - (f(p[1]) + t * f(q[1] - p[1]))).abs() <= 0.5 + 1e-6
}

/// Walls joined at any angle with doors and an opening in them (piece A110): a three-layer wall
/// 5 m long at 30, 45 and 60 degrees and at a 3:4:5 slope, joined at an L at its end to a wall
/// square to it (toward its interior) and at a T at its middle by a wall abutting its interior
/// face, with a door near its free start, an opening past the T and a door whose end jamb lies
/// inside the L's mitre. The wall is built with its joints made: its body asks for its joined
/// pieces in order (its exterior finish and its structure whole, its interior finish in two,
/// cut back for the abutting wall's structure), and its display's outline is the joined outline,
/// not its strip. Each piece is cut in cells: 8, 8, 3 and 5 (a column the whole height between
/// the jambs in it, the piece over each door, the pieces under and over the opening), each
/// strictly convex and anticlockwise, swept straight up within the wall's height. Every cell
/// corner is the piece's own, or a jamb's frame point on one of the wall's faces (the nearest
/// grid step to it; on the 3:4:5 wall exactly that point), or, where a jamb crosses a joint's
/// side (the door's end jamb across the structure's mitre, once), the nearest grid step to that
/// crossing. The cells of each piece tile it: their stretches' areas add up to the piece's,
/// short only by the slivers where a jamb's rounded corners stand off the piece's sides; each
/// stretch's heights are the wall's height less the openings across it. Both doors stand on
/// their holes' grid points: their own corners on the exterior face are exactly the exterior
/// finish's. The same wall builds the same bytes twice, and its neighbours build joined.
#[allow(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    reason = "one joined wall at four angles, asked of its pieces, its cells and its doors, in \
              the cases' own names: the walls a, b and c, the line's way d and the builder k"
)]
pub fn joined_walls_at_any_angle_cut_their_pieces_in_cells<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    use construct_model::geometry::Hosted as HostedAt;
    use construct_regen::wall_plan::{Layered, nearest_mm};
    let k = kernel(make());
    let edition = k.edition();
    let door = recipe(
        "door.single",
        json!({ "width": 900, "thickness": 100, "height": 2100, "axis": "x" }),
    );
    let opening = plain_opening(600, 1200, "x");
    let mm = 6400_i64;
    let elements: [AtAngle<'_>; 3] = [
        ("D-1", &door, "exterior", 600, 0, [600, 1500], [0, 2100]),
        (
            "O-1",
            &opening,
            "interior",
            3000,
            900,
            [3000, 3600],
            [900, 2100],
        ),
        ("D-2", &door, "exterior", 4050, 0, [4050, 4950], [0, 2100]),
    ];
    let jambs: Vec<i64> = elements
        .iter()
        .flat_map(|e| [e.5[0] * mm, e.5[1] * mm])
        .collect();
    let faces = [115 * mm, 100 * mm, -100 * mm, -115 * mm];
    for (name, end) in ANGLES {
        let [ex, ey] = end;
        let left = [-ey, ex];
        let a = layered_wall([0, 0], end, 2700, &THREE);
        let b = layered_wall(
            end,
            [ex + left[0] * 4 / 5, ey + left[1] * 4 / 5],
            2700,
            &THREE,
        );
        let middle = [ex / 2, ey / 2];
        let c = layered_wall(
            [middle[0] + left[0] * 3 / 5, middle[1] + left[1] * 3 / 5],
            middle,
            2700,
            &THREE,
        );
        let joined = construct_regen::joins::among(&[("A", &a), ("B", &b), ("C", &c)]);
        let wall = &joined[0];
        assert_eq!(wall.args["joins"]["with"], json!(["B", "C"]), "{name}");
        let plan = Layered::of(wall).unwrap();
        let joints = plan.joined.clone().expect("the wall is joined");
        let pieces: Vec<&Vec<[i64; 2]>> = joints.layers.iter().flatten().collect();
        assert_eq!(
            joints.layers.iter().map(Vec::len).collect::<Vec<_>>(),
            [1, 1, 2],
            "{name}: the interior finish is cut back for the abutting structure"
        );
        let d = end.map(|c| c * mm);
        let seated: Vec<_> = elements
            .iter()
            .map(|(key, recipe, role, along, up, ..)| {
                seat_on(&edition, wall, (key, recipe), (role, *along, *up))
            })
            .collect();
        let list: Vec<HostedAt<'_>> = elements
            .iter()
            .zip(&seated)
            .map(|(e, (at, recipe))| HostedAt {
                key: e.0,
                recipe,
                at: *at,
            })
            .collect();
        construct_regen::kernel::fits(&edition, wall, &list)
            .unwrap_or_else(|e| panic!("{name}: they fit: {e}"));
        let built = Geometry::build_hosting(&k, wall, &list)
            .unwrap_or_else(|e| panic!("{name}: the joined wall builds with them: {e}"));
        let again = Geometry::build_hosting(&k, wall, &list).unwrap();
        assert_eq!(built.body, again.body, "{name}: the same bytes twice");
        assert_eq!(
            built.displays[0].outline,
            joints
                .outline
                .iter()
                .map(|p| p.map(|c| nearest_mm(c).0))
                .collect::<Vec<_>>(),
            "{name}: the display's outline is the joined outline"
        );
        let body: Value = serde_json::from_slice(&built.body).unwrap();
        assert!(
            body.get("subtract").is_none(),
            "{name}: nothing is subtracted"
        );
        let asked = body["layers"].as_array().unwrap();
        assert_eq!(asked.len(), 4, "{name}: one asked layer per joined piece");
        let mut exterior_corners = Vec::new();
        let mut joint_crossings = Vec::new();
        for (at, ((layer, piece), count)) in asked.iter().zip(&pieces).zip([8, 8, 3, 5]).enumerate()
        {
            let outline: Vec<[i64; 3]> = serde_json::from_value(layer["extrude"].clone()).unwrap();
            assert_eq!(
                outline.iter().map(|p| [p[0], p[1]]).collect::<Vec<_>>(),
                **piece,
                "{name}: piece {at} is its joined piece"
            );
            let cells = layer["cells"].as_array().unwrap();
            assert_eq!(cells.len(), count, "{name}: piece {at}'s cells");
            let sides: Vec<([i64; 2], [i64; 2])> = (0..piece.len())
                .map(|i| (piece[i], piece[(i + 1) % piece.len()]))
                .collect();
            let mut crossings = BTreeSet::new();
            let mut stretches: BTreeMap<Vec<[i64; 2]>, Vec<[i64; 2]>> = BTreeMap::new();
            for cell in cells {
                let corners: Vec<[i64; 3]> =
                    serde_json::from_value(cell["extrude"].clone()).unwrap();
                let by: [i64; 3] = serde_json::from_value(cell["by"].clone()).unwrap();
                assert_eq!(
                    (by[0], by[1]),
                    (0, 0),
                    "{name}: a cell is swept straight up"
                );
                let foot = corners[0][2];
                assert!(
                    corners.iter().all(|c| c[2] == foot) && foot >= 0 && by[2] > 0,
                    "{name}: a cell is level, at or over the base"
                );
                assert!(foot + by[2] <= 2700 * mm, "{name}: a cell is under the top");
                let ring: Vec<[i64; 2]> = corners.iter().map(|c| [c[0], c[1]]).collect();
                assert!(
                    strictly_convex(&ring),
                    "{name}: piece {at}'s cell {ring:?} is strictly convex, anticlockwise"
                );
                for &c in &ring {
                    let own = piece.contains(&c);
                    let framed = jambs.iter().any(|&a| {
                        faces.iter().any(|&o| {
                            let landed = lands_at(d, [a, -o], c);
                            if landed && name == "3:4:5" {
                                // (3, 4) / 5 takes a multiple of five steps to a grid point.
                                let l = 5000 * mm;
                                assert_eq!(c[0] * l, a * d[0] + o * d[1]);
                                assert_eq!(c[1] * l, a * d[1] - o * d[0]);
                            }
                            landed
                        })
                    });
                    let across_a_joint = !own
                        && !framed
                        && jambs
                            .iter()
                            .any(|&a| sides.iter().any(|&side| crosses_at(d, a, side, c)));
                    assert!(
                        own || framed || across_a_joint,
                        "{name}: piece {at}'s cell corner {c:?} is neither the piece's, a \
                         jamb's on a face, nor a jamb's across a joint's side"
                    );
                    if across_a_joint {
                        crossings.insert(c);
                    }
                }
                if at == 0 {
                    exterior_corners.extend(ring.iter().copied());
                }
                stretches
                    .entry(ring)
                    .or_default()
                    .push([foot, foot + by[2]]);
            }
            joint_crossings.push(crossings.len());
            // The stretches tile the piece, short only by the slivers of their rounded corners.
            let tiled: i128 = stretches.keys().map(|ring| twice_area_of_steps(ring)).sum();
            let whole = twice_area_of_steps(piece);
            let longest = sides
                .iter()
                .map(|(p, q)| i128::from((q[0] - p[0]).abs() + (q[1] - p[1]).abs()))
                .max()
                .unwrap();
            let slack = 2 * 3 * longest * i128::try_from(jambs.len()).unwrap();
            assert!(
                (tiled - whole).abs() <= slack,
                "{name}: piece {at}'s stretches tile it: {tiled} against {whole}"
            );
            // Each stretch's heights: the wall's less the openings across it.
            for (ring, mut runs) in stretches {
                runs.sort_unstable();
                let height: i64 = runs.iter().map(|r| r[1] - r[0]).sum();
                assert!(
                    [2700, 600, 1500].map(|h| h * mm).contains(&height),
                    "{name}: piece {at}'s stretch {ring:?} stands {runs:?}"
                );
            }
        }
        assert_eq!(
            joint_crossings,
            [0, 1, 0, 0],
            "{name}: the end jamb of the door by the L crosses the structure's mitre"
        );
        assert_eq!(built.displays[0].parts.len(), 4, "{name}");
        for at in 0..4 {
            let six = pieces_six_volume(&part_mesh(&built.displays[0], at));
            assert!(six > 0, "{name}: piece {at} holds a volume");
        }
        // Each door flush with the exterior face, 115 mm right of the line and 100 mm into the
        // wall, stands on the exterior finish's corners at its jambs.
        for ((key, .., [a0, a1], _), (at, recipe)) in elements.iter().zip(&seated) {
            if !key.starts_with('D') {
                continue;
            }
            let own = k
                .build(recipe)
                .unwrap_or_else(|e| panic!("{name}: {key} builds: {e}"));
            let own_body: Value = serde_json::from_slice(&own.body).unwrap();
            let corners: Vec<[i64; 3]> =
                serde_json::from_value(own_body["extrude"].clone()).unwrap();
            let (s0, s1) = (-115 * mm, -15 * mm);
            let frame = [[a0 * mm, s0], [a1 * mm, s0], [a1 * mm, s1], [a0 * mm, s1]];
            for (c, f) in corners.iter().zip(frame) {
                let got = [c[0] + at.x * mm, c[1] + at.y * mm];
                assert!(lands_at(d, f, got), "{name}: {key}'s corner {got:?}");
                if f[1] == s0 {
                    assert!(
                        exterior_corners.contains(&got),
                        "{name}: {key}'s corner {got:?} is its hole's"
                    );
                }
            }
        }
        for other in &joined[1..] {
            let built = Geometry::build(&k, other)
                .unwrap_or_else(|e| panic!("{name}: the walls it meets build joined: {e}"));
            assert!(built.displays[0].parts.len() >= 3, "{name}");
        }
        assert!(
            construct_regen::stand_in::Boxes
                .build_hosting(wall, &list)
                .is_ok(),
            "{name}: the stand-in builds it with them"
        );
    }
}

/// Every point of the family `key`'s mesh (whole millimetres from its placement `at`), in the
/// frame of the wall along `end` from the origin, within a millimetre of its opening from `a0` to
/// `a1` along and `foot` to `head` up, and of the wall's 230 mm thickness.
#[allow(
    clippy::cast_precision_loss,
    reason = "a test's bound in millimetres, from numbers far under 2^53"
)]
fn family_stands_in(
    name: &str,
    key: &str,
    end: [i64; 2],
    at: construct_model::element::Placement,
    own: &Built,
    [a0, a1]: [i64; 2],
    [foot, head]: [i64; 2],
) {
    let (ex, ey) = (end[0] as f64, end[1] as f64);
    let length = ex.hypot(ey);
    let (a0, a1, foot, head) = (a0 as f64, a1 as f64, foot as f64, head as f64);
    for p in own.displays[0].mesh.positions.as_chunks::<3>().0 {
        let (x, y, z) = ((p[0] + at.x) as f64, (p[1] + at.y) as f64, p[2] as f64);
        let along = (x * ex + y * ey) / length;
        let right = (x * ey - y * ex) / length;
        assert!(
            along >= a0 - 1.0 && along <= a1 + 1.0,
            "{name}: {key} at {along} along"
        );
        assert!(
            z >= foot - 1.0 && z <= head + 1.0,
            "{name}: {key} at {z} up"
        );
        assert!(right.abs() <= 116.0, "{name}: {key} at {right} across");
    }
}

// The starter content (job 14.9, piece A90): families that stand on a level or hang against a
// wall's face, built by the kernel builder through the recipe evaluator.

/// Every family of the library that does not cut a wall (furniture, casework, plumbing fixtures,
/// lighting, planting, generic models), each of its types, turned none and a quarter, builds on
/// the engine, and the builder's bounds are the stand-in's box; the shower tray, a solid with a
/// recess taken out of it, holds exactly its block less its recess; a wall cabinet and a basin hung
/// on the two faces of a three-layer wall cut nothing (each layer keeps its whole volume, no
/// opening is cut), and one that would cross the wall's end is refused naming it.
#[allow(
    clippy::too_many_lines,
    reason = "every family's types, the tray's volume and the wall with its two hung families, in order"
)]
pub fn the_starter_content_builds_and_hangs_without_cutting<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    use construct_families::{Hosting, Turn};
    let k = kernel(make());
    let stand_in = construct_regen::geometry();
    let library = construct_regen::families::Library::baked();
    let mut built_types = 0;
    for (_, family) in library.recipes() {
        if matches!(family.hosting, Hosting::Wall { .. }) {
            continue;
        }
        for ty in family.named_types() {
            for turn in [Turn::None, Turn::Quarter] {
                let recipe = placed(family.id.as_str(), ty.key().as_str(), turn);
                let b = built(&k, &recipe);
                assert!(
                    !b.displays.is_empty() && !b.displays[0].parts.is_empty(),
                    "{} {}",
                    family.name,
                    ty.name()
                );
                assert_eq!(
                    stand_in.build(&recipe).unwrap().bounds,
                    b.bounds,
                    "{} {} turned {}: the stand-in's box is the kernel's bounds",
                    family.name,
                    ty.name(),
                    turn.quarters()
                );
                built_types += 1;
            }
        }
    }
    assert_eq!(built_types, 72, "every type of every family");

    // The shower tray is its block less its recess, exactly: 900 by 900 by 60, a recess 800 by 800
    // from 25 up through the top.
    let tray = built(
        &k,
        &placed("library.plumbing.shower-tray", "t900x900", Turn::None),
    );
    let fine = &tray.displays[0];
    assert_eq!(fine.parts.len(), 1);
    assert_eq!(fine.parts[0].function, "tray");
    assert_eq!(
        signed_six_volume(&part_mesh(fine, 0)),
        6 * (900 * 900 * 60 - 800 * 800 * 35)
    );

    // A wall cabinet on the exterior face (the right of the wall's line, 115 mm off it, its front
    // facing out: half a turn) and a basin on the interior face: neither cuts the wall.
    let wall = layered_wall([0, 0], [4000, 0], 2700, &THREE);
    let cabinet = placed("library.casework.wall-cabinet", "w600", Turn::Half);
    let basin = placed("library.plumbing.basin", "standard", Turn::None);
    let plain = built(&k, &wall);
    let hung = hosting(
        &k,
        &wall,
        &[
            hosted("B-1", &basin, at(&k, [3000, 115, 0])),
            hosted("C-1", &cabinet, at(&k, [1500, -115, 0])),
        ],
    );
    assert_eq!(hung.bounds, plain.bounds);
    assert_eq!(
        layer_volumes(&hung.displays[0]),
        layer_volumes(&plain.displays[0]),
        "a family hung on a face takes nothing from the wall"
    );
    let body: Value = serde_json::from_slice(&hung.body).unwrap();
    assert!(
        body["subtract"].as_array().is_none_or(Vec::is_empty),
        "no opening is cut: {}",
        body["subtract"]
    );
    assert_eq!(hung.names.len(), plain.names.len());
    // Past the wall's end, at either end, is refused, naming the family.
    for x in [3800, 100] {
        let refused = k
            .build_hosting(&wall, &[hosted("C-1", &cabinet, at(&k, [x, -115, 0]))])
            .unwrap_err();
        assert_eq!(refused.code, "OpeningPastEnd");
        assert_eq!(refused.message, "family C-1: it crosses the wall's end");
    }
    // Just inside each end it hangs.
    for x in [3700, 300] {
        k.build_hosting(&wall, &[hosted("C-1", &cabinet, at(&k, [x, -115, 0]))])
            .unwrap();
    }
}

/// Cladding (wraps), a cavity, the frame (the core) and a lining (wraps), of whole millimetres:
/// 20, 50, 140 and 10 mm, 220 mm in all.
pub const CLAD: [(&str, &str, i64); 4] = [
    ("finish", "brick-clay", 128_000),
    ("thermal", "air-gap", 320_000),
    ("structure", "timber-douglas-fir", 896_000),
    ("finish", "plasterboard-gypsum", 64_000),
];

/// A [`CLAD`] wall 4000 mm along x from the origin, 2700 mm high, wrapping on the exterior at its
/// free ends and at its inserts as its filled recipe says (`wrap`, as construct-regen's `walls`
/// fills it), with its joins filled the regenerator's way (its wrapped ends).
pub fn wrapped_wall(inserts: &str) -> Recipe {
    let mut wall = layered_wall([0, 0], [4000, 0], 2700, &CLAD);
    wall.args.insert(
        "wrap".to_owned(),
        json!({ "core": [2, 3], "ends": "exterior", "inserts": inserts,
                "layers": [true, false, false, true] }),
    );
    construct_regen::joins::among(&[("W", &wall)]).remove(0)
}

/// A wall wrapped on the exterior at its free ends and at its inserts, with a door and a window:
/// the cladding turns round both ends and into both openings (two jambs and a head at the door,
/// and a sill at the window too), the cavity and the frame are cut back by the cladding's 20 mm,
/// the lining is cut flush; the body lists each layer's own cutters; and nothing is lost or
/// doubled: the parts' volumes add up to the wall less the two openings, exactly. Wrapped on both
/// sides, the lining turns too and the frame is cut back from each side to its middle. Wrapping
/// nothing at inserts builds the openings as before.
pub fn a_wall_wraps_at_its_free_ends_and_its_inserts<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let door = door_of(900, 2100, "x");
    let window = door_of(1000, 1000, "x");
    let whole = 6 * (4000 * 220 * 2700 - 900 * 220 * 2100 - 1000 * 220 * 1000);
    for (inserts, cladding, lining) in [("exterior", 3 + 7, 1), ("both", 3 + 7, 1 + 7)] {
        let wall = wrapped_wall(inserts);
        let cut = hosting(
            &k,
            &wall,
            &[
                hosted("D-1", &door, at(&k, [1000, -150, 0])),
                hosted("W-1", &window, at(&k, [2500, -150, 900])),
            ],
        );
        let fine = &cut.displays[0];
        let materials: Vec<&str> = fine.parts.iter().map(|p| p.material.as_str()).collect();
        let count = |m: &str| materials.iter().filter(|&&x| x == m).count();
        // The cladding: its strip, a turn at each end, and at each opening its jambs and head,
        // and the window's sill.
        assert_eq!(count("brick-clay"), cladding, "{inserts}: {materials:?}");
        assert_eq!(
            count("plasterboard-gypsum"),
            lining,
            "{inserts}: {materials:?}"
        );
        let six: i128 = (0..fine.parts.len())
            .map(|at| signed_six_volume(&part_mesh(fine, at)))
            .sum();
        assert_eq!(
            six, whole,
            "{inserts}: the parts fill the wall less its openings"
        );
        let body: Value = serde_json::from_slice(&cut.body).unwrap();
        assert!(!body["grown"].as_array().unwrap().is_empty(), "{inserts}");
        assert_eq!(body["subtract"].as_array().unwrap().len(), 2);
    }
    // The cavity is cut back by the cladding at the door's jamb: its opening is 940 mm wide.
    let wall = wrapped_wall("exterior");
    let cut = hosting(&k, &wall, &[hosted("D-1", &door, at(&k, [1000, -150, 0]))]);
    let body: Value = serde_json::from_slice(&cut.body).unwrap();
    let cavity: Vec<&Value> = body["grown"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["layer"] == 1)
        .collect();
    assert_eq!(cavity.len(), 1);
    let xs: BTreeSet<i64> = cavity[0]["extrude"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p[0].as_i64().unwrap())
        .collect();
    let per = i64::try_from(k.units().steps_per_mm()).unwrap();
    assert_eq!(
        xs.into_iter().collect::<Vec<_>>(),
        [980 * per, 1920 * per],
        "the cavity's opening grown 20 mm at each jamb"
    );
    // Wrapping nothing at inserts: the openings cut flush, no own cutters, no turns in them.
    let flush = wrapped_wall("none");
    let plain = hosting(&k, &flush, &[hosted("D-1", &door, at(&k, [1000, -150, 0]))]);
    let body: Value = serde_json::from_slice(&plain.body).unwrap();
    assert!(body.get("grown").is_none());
    let clad = plain.displays[0]
        .parts
        .iter()
        .filter(|p| p.material == "brick-clay")
        .count();
    assert_eq!(clad, 3, "the strip and the two end turns only");
}

/// A column's filled recipe (construct-columns' `finish`), as the regenerator writes it: the ring
/// of a 400 by 400 mm section about (1000, 2000) mm, 3000 mm tall, of concrete.
pub fn column_of() -> Recipe {
    let corner = |x: i64, y: i64| json!([x * 6400, y * 6400]);
    recipe(
        "column",
        json!({
            "ring": [corner(800, 1800), corner(1200, 1800), corner(1200, 2200), corner(800, 2200)],
            "height": q0(3000 * 6400),
            "material": "concrete-regular",
            "grids": ["g1", "ga"],
        }),
    )
}

/// A column is its ring extruded from its base up to its height: one closed solid of its section
/// by its height (160,000 mm2 by 3000 mm is 480,000,000 mm3), its bounds the stand-in's box, its
/// outline its ring, one part of its material, its faces named `bottom`, `top` and a side per edge
/// of the ring; with nothing hosted on it.
pub fn a_column_is_its_ring_extruded<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let column = column_of();
    let b = built(&k, &column);
    assert_eq!(b.bounds.min, [800, 1800, 0]);
    assert_eq!(b.bounds.max, [1200, 2200, 3000]);
    assert_eq!(
        b.bounds,
        construct_regen::geometry().build(&column).unwrap().bounds
    );
    assert_eq!(
        b.displays[0].outline,
        [[800, 1800], [1200, 1800], [1200, 2200], [800, 2200]]
    );
    assert_eq!(signed_six_volume(&b.displays[0].mesh), 6 * 160_000 * 3000);
    assert_eq!(b.displays[0].parts.len(), 1);
    assert_eq!(b.displays[0].parts[0].material, "concrete-regular");
    assert_eq!(b.displays[0].parts[0].function, "structure");
    let names = by_role(&b);
    assert_eq!(names.len(), 6, "{names:?}");
    for role in ["bottom", "top", "side.0", "side.3"] {
        assert!(names.contains_key(role), "{role}");
    }
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    assert_eq!(body["by"], json!([0, 0, 3000 * 6400]));
    let stand_in = construct_regen::geometry().build(&column).unwrap();
    assert_eq!(stand_in.displays[0].parts.len(), 1);
    assert_eq!(stand_in.displays[0].outline, b.displays[0].outline);
}

/// A round column's ring is a polygon of 48 corners (the interim, until the kernel's sweep takes
/// arcs): the engine builds it as one closed solid whose volume is exactly the polygon's area by
/// its height, within 0.3 per cent of the circle's, and every face named. Only an engine that
/// extrudes any polygon runs this case.
pub fn a_round_column_is_a_polygon_solid<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    // 48 corners on a circle of 450 mm across, each the nearest grid step (this file is a test
    // and may use floats; construct-columns writes the same ring for the same section).
    let r = 225.0 * 6400.0_f64;
    let ring: Vec<[i64; 2]> = (0..48)
        .map(|k| {
            let at = f64::from(k) * core::f64::consts::TAU / 48.0;
            [(r * at.cos()).round() as i64, (r * at.sin()).round() as i64]
        })
        .collect();
    let corners: Vec<Value> = ring.iter().map(|[x, y]| json!([x, y])).collect();
    let column = recipe(
        "column",
        json!({
            "ring": corners,
            "height": q0(3000 * 6400),
            "material": "concrete-regular",
            "grids": [],
        }),
    );
    let b = built(&k, &column);
    // The mesh is in whole millimetres, each corner the nearest: the volume the mesh holds is the
    // polygon's within a corner's rounding, and the circle's within 0.3 per cent.
    let six = signed_six_volume(&b.displays[0].mesh);
    let circle: i128 = 6 * 159_043 * 3000;
    let off = (six - circle).abs();
    assert!(
        off * 1000 < circle * 5,
        "{six} against the circle's {circle}"
    );
    assert_eq!(by_role(&b).len(), 2 + 48);
}

/// Twice the signed area of a ring of corners (the shoelace sum), exactly.
fn twice_area(ring: &[[i128; 2]]) -> i128 {
    let n = ring.len();
    (0..n)
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum()
}

/// Twice the area of the parts of `layers`' pieces (convex rings of grid points) between two
/// lines, each through two grid points (`near`, `far`), exactly: a fraction, numerator then
/// denominator, the denominator above zero. Each piece is cut by each line (Sutherland and
/// Hodgman's clipping, 1974), its corners whole-number fractions `[x, y, w]`, `w` above zero.
fn exact_between(
    layers: &[Vec<Vec<[i64; 2]>>],
    near: ([i64; 2], [i64; 2]),
    far: ([i64; 2], [i64; 2]),
) -> (num_bigint::BigInt, num_bigint::BigInt) {
    use num_bigint::BigInt;
    type Point = [BigInt; 3];
    // Which side of the line `(a, b)` `p` is on, times its `w`.
    let side = |(a, b): ([i64; 2], [i64; 2]), p: &Point| -> BigInt {
        let (ax, ay) = (BigInt::from(a[0]), BigInt::from(a[1]));
        BigInt::from(b[0] - a[0]) * (&p[1] - &ay * &p[2])
            - BigInt::from(b[1] - a[1]) * (&p[0] - &ax * &p[2])
    };
    let whole =
        |p: [i64; 2]| -> Point { [BigInt::from(p[0]), BigInt::from(p[1]), BigInt::from(1)] };
    // Each line keeps the side the other line's first point is on.
    let lines = [(near, whole(far.0)), (far, whole(near.0))];
    let zero = BigInt::from(0);
    let (mut num, mut den) = (BigInt::from(0), BigInt::from(1));
    for piece in layers.iter().flatten() {
        let mut ring: Vec<Point> = piece.iter().map(|&p| whole(p)).collect();
        for (line, inside) in &lines {
            let way: i32 = if side(*line, inside) > zero { 1 } else { -1 };
            let mut kept = Vec::new();
            for i in 0..ring.len() {
                let (p, q) = (&ring[i], &ring[(i + 1) % ring.len()]);
                let (gp, gq) = (side(*line, p) * way, side(*line, q) * way);
                if gp >= zero {
                    kept.push(p.clone());
                }
                if (gp > zero && gq < zero) || (gp < zero && gq > zero) {
                    let crossing: Point = [
                        &gq * &p[0] - &gp * &q[0],
                        &gq * &p[1] - &gp * &q[1],
                        &gq * &p[2] - &gp * &q[2],
                    ];
                    kept.push(if crossing[2] < zero {
                        crossing.map(|v| -v)
                    } else {
                        crossing
                    });
                }
            }
            ring = kept;
        }
        for i in 0..ring.len() {
            let (p, q) = (&ring[i], &ring[(i + 1) % ring.len()]);
            let (term, under) = (&p[0] * &q[1] - &p[1] * &q[0], &p[2] * &q[2]);
            num = num * &under + term * &den;
            den *= under;
        }
    }
    (num, den)
}

/// A quarter circle of 5 m about the origin, from (5000, 0) anticlockwise to (0, 5000) mm, 3000 mm
/// high, a 10 mm finish, 230 mm of structure and a 10 mm finish about its centreline (piece A102):
/// its filled recipe.
pub fn arc_wall() -> Recipe {
    let q = |mm: i64| q0(mm * 6_400);
    let layer = |function: &str, e: i64, i: i64| json!({ "function": function, "material": "m", "exterior": q(e), "interior": q(i) });
    recipe(
        "wall.arc",
        json!({
            "centre": [q(0), q(0)],
            "radius": q(5_000),
            "start": [q(5_000), q(0)],
            "end": [q(0), q(5_000)],
            "turn": "left",
            "height": q(3_000),
            "layers": [layer("finish", 125, 115), layer("structure", 115, -115), layer("finish", -115, -125)],
        }),
    )
}

/// The curved wall is its facets, each a closed solid of its own: 40 a layer (its outermost face of
/// 5125 mm needs n^2 >= 5125 (pi/2)^2 / 8, so 40, each chord within 1 mm of its arc), 120 in all:
/// the meshes hold exactly its pieces with their corners on whole millimetres, and the pieces
/// hold the facets' 20 sin(pi/80) (5125^2 - 4875^2) x 3000 = 5,888,972,364 mm3 within what the
/// lattice moves their corners. A door 900 mm wide 3477 mm along, its middle at 45 degrees, is
/// seated on the tangent there and cuts it: the meshes hold exactly the builder's cells on whole
/// millimetres, and the cells leave, exactly, the opening the builder records between its two
/// jambs square to the arc (900 mm wide in its frame, from the base to 2100 mm up): the cells
/// under its head are gone and those over it stay, so the door takes the plan area of the cells
/// over it times 2100 mm, and the cells are the pieces cut, their plan area moved only by each
/// jamb crossing's rounding, every cell a closed solid; the coarse display keeps the facets whole.
/// The door itself, seated, builds and stands in the wall's band.
#[allow(
    clippy::cast_precision_loss,
    clippy::too_many_lines,
    reason = "volumes in whole steps read as millimetres to compare with the facets' formula"
)]
pub fn a_curved_wall_is_its_facets_and_a_door_cuts_it_square_to_its_arc<
    E: Engine + Send + 'static,
>(
    make: impl Fn() -> E,
) {
    use construct_regen::arc::ArcWall;
    use num_bigint::BigInt;
    let k = kernel(make());
    let edition = k.edition();
    let wall = arc_wall();
    let plain = built(&k, &wall);
    let fine = &plain.displays[0];
    assert_eq!(fine.parts.len(), 120);
    let mut total = 0_i128;
    for at in 0..fine.parts.len() {
        let six = closed_mesh_six_volume(&part_mesh(fine, at));
        assert!(six > 0, "facet {at} holds a volume");
        total += six;
    }
    // What the meshes hold, exactly: each piece of the wall (ArcWall::pieces) with every corner
    // put on the nearest whole millimetre (Units::nearest_mm, as the displays put it), from its
    // base to its top. No tolerance: the volume is worked out here from the pieces themselves.
    let arc = ArcWall::of(&wall).unwrap();
    let pieces = arc.pieces().unwrap();
    let units = k.units();
    let on_mm = |steps: i64| i128::from(units.nearest_mm(steps).0);
    let rounded = |corners: &[[i64; 2]], foot: i64, head: i64| -> i128 {
        let mm: Vec<[i128; 2]> = corners.iter().map(|p| [on_mm(p[0]), on_mm(p[1])]).collect();
        3 * twice_area(&mm) * (on_mm(head) - on_mm(foot))
    };
    let whole: i128 = pieces
        .layers
        .iter()
        .flatten()
        .map(|piece| rounded(piece, 0, arc.height))
        .sum();
    assert_eq!(
        total, whole,
        "the meshes hold the pieces rounded to whole millimetres"
    );
    // The pieces themselves, unrounded, hold the facets' 20 sin(pi/80) (5125^2 - 4875^2) x 3000
    // mm3 (5,888,972,364 to the cubic millimetre), within what the lattice moves their corners.
    // A piece's corners p_i are each within s of the true facet corner on each axis, s from the
    // proved figures alone, rho the outermost face's radius (5125 mm) in steps: one step, as the
    // lattice point is the nearest even step to its approximation (exact::lattice_point); rho
    // (1/2 + 2^-70) / 2^40 steps, as the approximation scales the unit direction at 2^40 steps,
    // within 1/2 + 2^-70 of a step (construct-dimensions' trig); and rho 2^-113 steps, as the
    // angle used is within 2^-113 radians of k pi/80 (trig: a direction's angle and 2 pi each
    // within 2^12 of the last of their 128 bits, so the start's, the end's and 2 pi's together
    // under 2^14, and the sweep's division by 40 under one more: under 2^15). Moving the corners
    // by d_i changes a piece's area by exactly 1/2 sum d_i x (p_i+1 - p_i-1) + 1/2 sum d_i x d_i+1,
    // so by at most s/2 (|dx| + |dy| + 4 s) a corner, its neighbours' differences read from the
    // lattice (each within 2 s of the true one on each axis), and s^2 a side. The true pieces tile
    // the facets exactly, so the sum of these bounds over every corner bounds the whole.
    // In whole numbers, so that every figure counts: s = S / 2^113 steps, S (`slack`) = 2^113 +
    // rho 2^72 + 8 rho (rho (1/2 + 2^-70) / 2^40 is rho 2^-41 + rho 2^-110) + rho (rho 2^-113).
    // Over every corner, sum s/2 (|dx| + |dy| + 4 s) + s^2 = s P / 2 + 3 n s^2, P the corners'
    // sum of |dx| + |dy| in steps and n their count: S P 2^112 + 3 n S^2 in 2^-226 square steps.
    // The facets' area is 20 sin(pi/80) (R^2 - r^2), R and r the outer and inner faces in steps,
    // and sin(pi/80) lies within one of y / 2^40, y (`sine`) the point trig puts at 2.25 degrees
    // on a circle of 2^40 steps: within 1/2 + 2^-70 of 2^40 sin of the angle it holds, within 2^-116
    // radians of pi/80 (pi within 2^11 of its last bits). So the pieces' area, exact / 2 square
    // steps, is held to both ends of that enclosure within the bound (their height is the same
    // for both, so it is left out): |exact 2^225 - 20 (R^2 - r^2) (y -+ 1) 2^186| <= the bound.
    let big = |v: i64| -> BigInt { BigInt::from(v) };
    let rho = 5_125_i64 * 6_400;
    let slack: BigInt = (big(1) << 113_u32) + (big(rho) << 72_u32) + big(rho) * 9_i32;
    let (mut exact, mut corners_n, mut sum_dxdy) = (0_i128, 0_i64, 0_i64);
    for piece in pieces.layers.iter().flatten() {
        let wide: Vec<[i128; 2]> = piece
            .iter()
            .map(|p| [i128::from(p[0]), i128::from(p[1])])
            .collect();
        exact += twice_area(&wide);
        let n = piece.len();
        for i in 0..n {
            let (before, after) = (piece[(i + n - 1) % n], piece[(i + 1) % n]);
            sum_dxdy += (after[0] - before[0]).abs() + (after[1] - before[1]).abs();
            corners_n += 1;
        }
    }
    let moved: BigInt =
        &slack * big(sum_dxdy) * (big(1) << 112_u32) + big(3 * corners_n) * &slack * &slack;
    let sine = construct_dimensions::trig::point_at([0, 0], 1_i64 << 40, 20_250_000).unwrap()[1];
    let (outer, inner) = (big(5_125 * 6_400), big(4_875 * 6_400));
    let rings: BigInt = big(20) * (&outer * &outer - &inner * &inner);
    let held: BigInt = BigInt::from(exact) << 225_u32;
    for end in [sine - 1, sine + 1] {
        let facets: BigInt = (&rings * big(end)) << 186_u32;
        assert!(
            (&held - &facets).magnitude() <= moved.magnitude(),
            "the pieces hold {exact} twice square steps, the facets 20 (R^2 - r^2) {end} / 2^40"
        );
    }
    let door = recipe(
        "door.single",
        json!({ "width": 900, "thickness": 100, "height": 2100, "axis": "x" }),
    );
    let (place, seated) = seat_on(&edition, &wall, ("D-1", &door), ("exterior", 3_477, 0));
    assert_eq!((place.x, place.y, place.z), (3_942, 3_306, 0));
    let guests = [hosted("D-1", &seated, at(&k, [place.x, place.y, place.z]))];
    let cut = k.build_hosting(&wall, &guests).unwrap();
    let (fine, coarse) = (&cut.displays[0], &cut.displays[1]);
    assert_eq!(coarse.parts.len(), 120);
    assert!(fine.parts.len() > 120);
    let mut left = 0_i128;
    for at in 0..fine.parts.len() {
        let six = closed_mesh_six_volume(&part_mesh(fine, at));
        assert!(six > 0, "cell {at} holds a volume");
        left += six;
    }
    // The cells the meshes hold, exactly, as the builder cuts them (kernel::arc_cells, the same
    // rule without the engine), each corner and each foot and head on the nearest millimetre.
    let at_place = construct_model::geometry::Hosted {
        key: "D-1",
        recipe: &seated,
        at: place,
    };
    let cells = construct_regen::kernel::arc_cells(
        &edition,
        &wall,
        &[at_place],
        &*construct_regen::families::baked(),
    )
    .unwrap();
    let kept: i128 = cells
        .layers
        .iter()
        .flatten()
        .map(|cell| rounded(&cell.corners, cell.foot, cell.head))
        .sum();
    assert_eq!(
        left, kept,
        "the meshes hold the cells rounded to whole millimetres"
    );
    // The opening as the builder records it, exactly: 900 mm wide in its frame, from the wall's
    // base to 2100 mm up.
    let (lintel, top) = (2_100 * 6_400, arc.height);
    assert_eq!(cells.openings, vec![[900 * 6_400, 0, lintel]]);
    // Unrounded, exactly in steps: every cell reaches the wall's top and stands on its base or
    // over the opening, from its head.
    let (mut footprint, mut over, mut cut_exact) = (0_i128, 0_i128, 0_i128);
    let mut crossings = std::collections::BTreeSet::new();
    let corners: std::collections::BTreeSet<[i64; 2]> =
        pieces.layers.iter().flatten().flatten().copied().collect();
    for cell in cells.layers.iter().flatten() {
        let wide: Vec<[i128; 2]> = cell
            .corners
            .iter()
            .map(|p| [i128::from(p[0]), i128::from(p[1])])
            .collect();
        let twice = twice_area(&wide);
        assert_eq!(cell.head, top, "a cell reaches the wall's top");
        if cell.foot == lintel {
            over += twice;
        } else {
            assert_eq!(
                cell.foot, 0,
                "a cell stands on the base or over the opening"
            );
        }
        footprint += twice;
        cut_exact += twice * i128::from(cell.head - cell.foot);
        crossings.extend(
            cell.corners
                .iter()
                .filter(|p| !corners.contains(*p))
                .copied(),
        );
    }
    assert!(over > 0, "the door cuts the wall");
    assert_eq!(
        footprint * i128::from(top) - cut_exact,
        over * i128::from(lintel)
    );
    // And the cells are the pieces cut, rounding only where a jamb line crosses an edge: every
    // corner of a cell that is no piece's corner is such a crossing, the true one on the edge p q
    // rounded once to the nearest step (arc::cells), so within half a step of it on each axis. A
    // part with that corner in place of the true one gains or loses the triangle p c q: twice its
    // area is |(c - c_true) x (q - p)|, at most (|dx| + |dy|) / 2 of the edge, and an edge two
    // pieces share counts twice. So twice the cells' plan area is within the crossings' count
    // times the longest edge's |dx| + |dy| of twice the pieces'.
    let longest = pieces
        .layers
        .iter()
        .flatten()
        .flat_map(|piece| {
            (0..piece.len()).map(move |i| {
                let (p, q) = (piece[i], piece[(i + 1) % piece.len()]);
                i128::from((q[0] - p[0]).abs() + (q[1] - p[1]).abs())
            })
        })
        .max()
        .unwrap();
    let rounding = i128::try_from(crossings.len()).unwrap() * longest;
    assert!(!crossings.is_empty(), "the jambs cross the pieces");
    assert!(
        (footprint - exact).abs() <= rounding,
        "twice the cells' plan area {footprint}, the pieces' {exact}, rounding allows {rounding}"
    );
    // Where the door is, worked out from its own seat apart from the cells: its opening runs from
    // its origin (a box's near jamb, ArcWall::tangent_wall) 900 mm along its way, through the
    // wall's two finish faces, 125 mm either side of its frame's line. Each jamb is the line
    // through its two points on those faces, each the nearest step to its true place in the frame
    // (construct-families' Seat::plan, the rule of a wall at an angle in construct-model's
    // FORMAT.md), so the door's region is the pieces cut between those two lines, worked out here
    // exactly, in fractions. The cells over the opening are that region with each crossing of a
    // jamb and an edge rounded once to the nearest step: a crossing moved by e (within half a step
    // on each axis) moves twice a cell's area by e x (next - previous) and e x e, at most
    // (|vx| + |vy| + 2) / 2 + 1/2, v the cell's own next less previous corner (within a step of
    // the true one on each axis). So twice the cells' area over the opening is within half the
    // sum of |vx| + |vy| + 3 over their crossings of twice the door's region.
    let seat = construct_regen::seating::seat_of(&seated).unwrap().unwrap();
    let placed = [place.x * 6_400, place.y * 6_400];
    let jamb = |along: i64, left: i64| -> [i64; 2] {
        let p = seat.plan([along, left - seat.at()[1]]).unwrap();
        [placed[0] + p[0], placed[1] + p[1]]
    };
    let face = 125 * 6_400;
    let near = (jamb(0, -face), jamb(0, face));
    let far = (jamb(900 * 6_400, -face), jamb(900 * 6_400, face));
    let (num, den) = exact_between(&pieces.layers, near, far);
    let mut allowed = 0_i64;
    for cell in cells
        .layers
        .iter()
        .flatten()
        .filter(|cell| cell.foot == lintel)
    {
        let n = cell.corners.len();
        for i in 0..n {
            if corners.contains(&cell.corners[i]) {
                continue;
            }
            let (before, after) = (cell.corners[(i + n - 1) % n], cell.corners[(i + 1) % n]);
            allowed += (after[0] - before[0]).abs() + (after[1] - before[1]).abs() + 3;
        }
    }
    let gap: BigInt = BigInt::from(over) * &den - &num;
    assert!(
        (gap * 2_i32).magnitude() <= (big(allowed) * &den).magnitude(),
        "twice the cells' area over the opening {over}, the door's region {num} / {den}"
    );
    // The door's opening's faces are named, as on a straight wall.
    assert!(cut.names.len() > plain.names.len());
    // The seated door builds, its middle in the wall's band: the middle of its bounds (a box
    // round a door turned 45 degrees) lies between the faces, 4900 and 5100 mm from the centre,
    // round 45 degrees.
    let alone = built(&k, &seated);
    let (lo, hi) = (alone.bounds.min, alone.bounds.max);
    let middle = (
        place.x as f64 + (lo[0] + hi[0]) as f64 / 2.0,
        place.y as f64 + (lo[1] + hi[1]) as f64 / 2.0,
    );
    let r = middle.0.hypot(middle.1);
    assert!(r > 4_875.0 && r < 5_125.0, "{middle:?}");
    assert!(
        (middle.1.atan2(middle.0).to_degrees() - 45.0).abs() < 1.0,
        "{middle:?}"
    );
}

/// Sloped glazing (CON-A4-F6-P2, piece A124): the lean-to 6 m by 4 m in plan at 3 in 4 (5 m along
/// its slope), of a glazing type with bars every 1.5 m and transoms every 1 m along the slope and
/// 50 by 120 mm mullions on every line and edge, is one solid per panel and per mullion, each
/// rising upright from its outline on the face. Each holds exactly its outline's area on the face
/// times its thickness square to it (an upright prism over a slope holds its slanted slab's
/// volume): the panels 1425, 1450, 1450 and 1425 mm along by 925, 950, 950, 950 and 925 mm up the
/// slope, 24 mm of glass; the bars up the slope 950, 1000, 1000, 1000 and 950 mm long; the
/// transoms as long as the columns are wide; the four borders trapezoids mitred at the corners
/// (the eaves and the high side 6 m outside and 5.9 m inside, the verges 5 m and 4.9 m). Every
/// point falls on a whole millimetre on this slope, so the meshes are exact.
pub fn sloped_glazing_is_its_panels_and_mullions<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let recipe = glazed_roof(
        &[[0, 0], [6000, 0], [6000, 4000], [0, 4000]],
        &json!({ "o0": { "pitch": "slope:3/4" } }),
    );
    let b = built(&k, &recipe);
    let parts = &b.displays[0].parts;
    assert_eq!(parts.len(), 20 + 35);
    // Each part is drawn in plan by its own outline, as the stand-in draws it.
    let stand_in = construct_regen::geometry().build(&recipe).unwrap();
    assert_eq!(
        parts[0].outline,
        [[50, 40], [1475, 40], [1475, 780], [50, 780]]
    );
    for (at, part) in parts.iter().enumerate() {
        assert_eq!(
            part.outline, stand_in.displays[0].parts[at].outline,
            "part {at}"
        );
    }
    let (columns, rows) = (
        [1425_i128, 1450, 1450, 1425],
        [925_i128, 950, 950, 950, 925],
    );
    let expected = glazed_face(&columns, &rows, &[950, 1000, 1000, 1000, 950]);
    for (at, (function, material, volume)) in expected.iter().enumerate() {
        assert_eq!(parts[at].function, *function, "part {at}");
        assert_eq!(parts[at].material, *material, "part {at}");
        let six = closed_mesh_six_volume(&part_mesh(&b.displays[0], at));
        assert_eq!(six, 6 * volume, "part {at}");
    }
    let mut borders: Vec<i128> = (expected.len()..parts.len())
        .map(|at| closed_mesh_six_volume(&part_mesh(&b.displays[0], at)))
        .collect();
    borders.sort_unstable();
    assert_eq!(
        borders,
        [
            trapezoid(5000, 4900),
            trapezoid(5000, 4900),
            trapezoid(6000, 5900),
            trapezoid(6000, 5900)
        ]
    );
    // Below the eaves by a mullion's half depth upright (60 mm square to the slope, 75 mm
    // upright), above the high side by the same.
    assert_eq!(b.bounds.min, [0, 0, -75]);
    assert_eq!(b.bounds.max, [6000, 4000, 3075]);
    assert_eq!(b.displays[0].deviation, 0);
    let roles: BTreeSet<String> = by_role(&b).into_keys().collect();
    assert!(roles.contains("top.o0") && !roles.iter().any(|r| r.starts_with("face.")));
    assert_eq!(construct_regen::kernel::names(&recipe).unwrap(), b.names);
    assert_eq!(
        built(&k, &recipe).body,
        b.body,
        "the same recipe, the same bytes"
    );
}

/// Six times the volume of a border mullion 50 by 120 mm whose outline is a trapezoid `outside`
/// mm long on its edge and `inside` mm on its inner face, in cubic millimetres.
fn trapezoid(outside: i128, inside: i128) -> i128 {
    6 * (outside + inside) * 50 / 2 * 120
}

/// The panels and grid mullions of a face of [`glazed_roof`]'s type, in the order it lays them,
/// each with its volume in cubic millimetres: the panels column by column (`columns` wide, `rows`
/// up the slope, 24 mm of glass), the bars up the slope one by one, each in pieces `bars` long,
/// then the transoms, one per row line, each as long as the columns are wide (50 by 120 mm).
fn glazed_face(
    columns: &[i128],
    rows: &[i128],
    bars: &[i128],
) -> Vec<(&'static str, &'static str, i128)> {
    let mut expected = Vec::new();
    for w in columns {
        for h in rows {
            expected.push(("panel.glazed", "glass-plate", w * h * 24));
        }
    }
    for _ in 1..columns.len() {
        for l in bars {
            expected.push(("mullion", "aluminium-6061", 50 * l * 120));
        }
    }
    for _ in 1..rows.len() {
        for w in columns {
            expected.push(("mullion", "aluminium-6061", 50 * w * 120));
        }
    }
    expected
}

/// Sloped glazing filled on the roof of these footprint `corners` (whole millimetres) and `edges`,
/// of a glazing type with bars every 1.5 m and transoms every 1 m along the slope, both from the
/// start, 24 mm glazing, and 50 by 120 mm aluminium mullions on every line and edge.
pub fn glazed_roof(corners: &[[i64; 2]], edges: &Value) -> Recipe {
    use construct_curtain::{
        Crossing, CurtainSpec, Infill, Justify, Layout, Mullions, Panel, Profile, new_glazing_type,
    };
    use construct_params::Length;
    let mm = |v: i64| Length::checked_from_mm(v).unwrap();
    let material = |id: &str| construct_materials::MaterialId::parse(id).unwrap();
    let bar = Profile::rectangle(mm(50), mm(120), mm(0), material("aluminium-6061")).unwrap();
    let every = |spacing: i64| Layout::Spacing {
        spacing: mm(spacing),
        justify: Justify::Start,
    };
    let spec = CurtainSpec::new(
        every(1500),
        every(1000),
        Panel::Glazed(Infill::new(mm(24), mm(0), material("glass-plate")).unwrap()),
        Mullions {
            interior_vertical: Some(bar.clone()),
            interior_horizontal: Some(bar.clone()),
            border_vertical: Some(bar.clone()),
            border_horizontal: Some(bar),
        },
        Crossing::Vertical,
    )
    .unwrap();
    let ty = new_glazing_type(
        kit_core::Id::parse("glazing-a").unwrap(),
        "Glazing A",
        &spec,
        &construct_categories::CategoryTable::new(),
    )
    .unwrap();
    let at = |[x, y]: &[i64; 2]| json!({ "at": [x * 6400, y * 6400] });
    let outer: Vec<Value> = corners.iter().map(at).collect();
    let roof = construct_roofs::Roof::from_plain(&json!({
        "footprint": { "outer": outer },
        "edges": edges,
    }))
    .unwrap();
    construct_regen::glazing::filled(&construct_roofs::roof_recipe(&roof), &ty).unwrap()
}

/// Sloped glazing on a gable 8 m by 6 m at 3 in 4 (each slope 3.75 m long, the ridge 2.25 m up)
/// is the lean-to's grid on each slope, every point on a whole millimetre: on each, 6 columns
/// 1425, 1450, 1450, 1450, 1450 and 425 mm wide (the last bay 0.5 m) by 4 rows 925, 950, 950 and
/// 675 mm up the slope, its bars in pieces 950, 1000, 1000 and 700 mm, its transoms across each
/// column, and its borders the eaves and the ridge 8 m outside and 7.9 m inside, the verges 3.75 m
/// and 3.65 m; the far slope laid from its own eaves' start, so the same, solid by solid.
pub fn sloped_glazing_on_a_gable_is_both_slopes<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let recipe = glazed_roof(
        &[[0, 0], [8000, 0], [8000, 6000], [0, 6000]],
        &json!({ "o0": { "pitch": "slope:3/4" }, "o2": { "pitch": "slope:3/4" } }),
    );
    let b = built(&k, &recipe);
    let parts = &b.displays[0].parts;
    assert_eq!(parts.len(), 2 * (24 + 42));
    let face = glazed_face(
        &[1425, 1450, 1450, 1450, 1450, 425],
        &[925, 950, 950, 675],
        &[950, 1000, 1000, 700],
    );
    let mut want = [
        trapezoid(3750, 3650),
        trapezoid(3750, 3650),
        trapezoid(8000, 7900),
        trapezoid(8000, 7900),
    ];
    want.sort_unstable();
    for side in 0..2 {
        let first = side * (24 + 42);
        for (k_at, (function, material, volume)) in face.iter().enumerate() {
            let at = first + k_at;
            assert_eq!(parts[at].function, *function, "part {at}");
            assert_eq!(parts[at].material, *material, "part {at}");
            let six = closed_mesh_six_volume(&part_mesh(&b.displays[0], at));
            assert_eq!(six, 6 * volume, "part {at}");
        }
        let mut borders: Vec<i128> = (first + face.len()..first + 24 + 42)
            .map(|at| closed_mesh_six_volume(&part_mesh(&b.displays[0], at)))
            .collect();
        borders.sort_unstable();
        assert_eq!(borders, want, "slope {side}");
    }
    assert_eq!(b.bounds.min, [0, 0, -75]);
    assert_eq!(b.bounds.max, [8000, 6000, 2325]);
    assert_eq!(b.displays[0].deviation, 0);
    assert_eq!(construct_regen::kernel::names(&recipe).unwrap(), b.names);
}

/// Sloped glazing on a hip roof 8 m by 6 m at 3 in 4 is each face's panels and mullions, as the
/// regenerator's tests count them by hand (60 panels, 98 mullions), each a closed solid holding
/// some volume, listed face by face, panels first, each as the stand-in lists it; the glass in
/// all is less than the slopes' area times 24 mm and within a fifth of it (the mullions take the
/// rest); it rises to the ridge's mullions, 2.25 m and 75 mm up.
pub fn sloped_glazing_on_a_hip_is_its_four_faces<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let corners = [[0, 0], [8000, 0], [8000, 6000], [0, 6000]];
    let edges = json!({
        "o0": { "pitch": "slope:3/4" }, "o1": { "pitch": "slope:3/4" },
        "o2": { "pitch": "slope:3/4" }, "o3": { "pitch": "slope:3/4" },
    });
    let recipe = glazed_roof(&corners, &edges);
    let b = built(&k, &recipe);
    let parts = &b.displays[0].parts;
    assert_eq!(parts.len(), 60 + 98);
    let mut glass = 0_i128;
    let mut in_glass = true;
    let mut faces = 0;
    for (at, part) in parts.iter().enumerate() {
        let six = closed_mesh_six_volume(&part_mesh(&b.displays[0], at));
        assert!(six > 0, "part {at}");
        match part.function.as_str() {
            "panel.glazed" => {
                assert_eq!(part.material, "glass-plate");
                if !in_glass {
                    faces += 1;
                }
                in_glass = true;
                glass += six;
            }
            "mullion" => {
                assert_eq!(part.material, "aluminium-6061");
                in_glass = false;
            }
            other => panic!("part {at} is {other}"),
        }
    }
    assert_eq!(
        faces + 1,
        4,
        "four faces, each its panels then its mullions"
    );
    // The roof's slope area is its plan area over 4/5: 48 m2 in plan, 60 m2 on the slopes.
    let slopes = 6 * 60_000_000_i128 * 24;
    assert!(
        glass < slopes && glass * 100 > slopes * 80,
        "the glass {glass} of {slopes}"
    );
    let stand_in = construct_regen::geometry().build(&recipe).unwrap();
    let listed = |p: &[construct_model::geometry::Part]| -> Vec<(String, String)> {
        p.iter()
            .map(|p| (p.function.clone(), p.material.clone()))
            .collect()
    };
    assert_eq!(listed(parts), listed(&stand_in.displays[0].parts));
    assert_eq!(b.bounds.min, [0, 0, -75]);
    assert_eq!(b.bounds.max, [8000, 6000, 2325]);
    assert_eq!(construct_regen::kernel::names(&recipe).unwrap(), b.names);
    assert_eq!(
        built(&k, &recipe).body,
        b.body,
        "the same recipe, the same bytes"
    );
}

/// A filled site (job 14.16): a 6 m square at 0 with a 3 m hill at its middle, four triangles
/// from the top in the order a builder unites them, 1 m thick under its lowest point, of average
/// earth, as construct-site fills it.
pub fn hill_site() -> Recipe {
    let at = |x: i64, y: i64, z: i64| [x * 6400, y * 6400, z * 6400];
    let top = at(3000, 3000, 3000);
    recipe(
        "site.tile",
        json!({
            "bottom": -1000 * 6400,
            "contours": [],
            "faces": [
                [at(0, 0, 0), top, at(0, 6000, 0)],
                [at(0, 0, 0), at(6000, 0, 0), top],
                [at(0, 6000, 0), top, at(6000, 6000, 0)],
                [top, at(6000, 0, 0), at(6000, 6000, 0)],
            ],
            "material": "earth-average",
            "outline": [at(0, 0, 0), at(6000, 0, 0), at(6000, 6000, 0), at(0, 6000, 0)],
        }),
    )
}

/// A site is one solid, the engine's polyhedron of its ground's triangles, its flat bottom 1 m
/// under the lowest point and an upright side under each edge of its outline. Each of the four
/// triangles is 9 m2 over a mean height of 1 m, so 2 m deep on average: 72 m3 in all, held
/// exactly by its mesh. Its bounds run from the bottom to the hilltop; its faces are named
/// `bottom`, `top` and `side.<k>` for each edge of the outline, as `names` gives them without
/// building; it draws as one part of its material, its outline the ground's edge; and the body
/// lists each facet the engine was asked for, anticlockwise seen from outside.
pub fn a_site_is_its_ground_over_a_flat_bottom<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let site = hill_site();
    let b = built(&k, &site);
    assert_eq!(
        (b.bounds.min, b.bounds.max),
        ([0, 0, -1000], [6000, 6000, 3000])
    );
    assert_eq!(
        signed_six_volume(&b.displays[0].mesh),
        6 * 72_000_000_000_i128
    );
    let roles: Vec<String> = by_role(&b).into_keys().collect();
    assert_eq!(
        roles,
        ["bottom", "side.0", "side.1", "side.2", "side.3", "top"]
    );
    assert_eq!(construct_regen::kernel::names(&site).unwrap(), b.names);
    assert_eq!(b.displays.len(), 2);
    for display in &b.displays {
        assert_eq!(
            display.outline,
            [[0, 0], [6000, 0], [6000, 6000], [0, 6000]]
        );
        assert_eq!(display.parts.len(), 1);
        let part = &display.parts[0];
        assert_eq!(
            (part.material.as_str(), part.function.as_str()),
            ("earth-average", "ground")
        );
        assert_eq!(
            part.triangles,
            [0, u32::try_from(display.mesh.indices.len() / 3).unwrap()]
        );
        assert_eq!(part.outline, display.outline);
        assert_eq!(display.deviation, 0);
    }
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    let step = |mm: i64| k.units().from_q0(mm * 6400).unwrap();
    let p = |x: i64, y: i64, z: i64| json!([step(x), step(y), step(z)]);
    let low = |x: i64, y: i64| p(x, y, -1000);
    assert_eq!(
        body,
        json!({ "facets": [
            // The ground's four triangles, as the recipe lists them.
            [p(0, 0, 0), p(3000, 3000, 3000), p(0, 6000, 0)],
            [p(0, 0, 0), p(6000, 0, 0), p(3000, 3000, 3000)],
            [p(0, 6000, 0), p(3000, 3000, 3000), p(6000, 6000, 0)],
            [p(3000, 3000, 3000), p(6000, 0, 0), p(6000, 6000, 0)],
            // The bottom: the outline run the other way round, 1 m under the lowest point.
            [low(0, 6000), low(6000, 6000), low(6000, 0), low(0, 0)],
            // An upright side under each edge of the outline, in its order.
            [low(0, 0), low(6000, 0), p(6000, 0, 0), p(0, 0, 0)],
            [low(6000, 0), low(6000, 6000), p(6000, 6000, 0), p(6000, 0, 0)],
            [low(6000, 6000), low(0, 6000), p(0, 6000, 0), p(6000, 6000, 0)],
            [low(0, 6000), low(0, 0), p(0, 0, 0), p(0, 6000, 0)],
        ] })
    );
    let d = door();
    let hosted = [hosted("d1", &d, P3::new(0, 0, 0).unwrap())];
    let refused = k.build_hosting(&site, &hosted).unwrap_err();
    assert_eq!(refused.code, "NotAHost");
}

/// A point of a site's ground `x`, `y`, `z` millimetres from the origin, in grid steps.
fn ground(x: i64, y: i64, z: i64) -> [i64; 3] {
    [x * 6400, y * 6400, z * 6400]
}

/// A frame of ground 6 m square round a 2 m square hole, its outside at 0 and the rim round the
/// hole at 1 m, as eight triangles from the top.
fn frame() -> Vec<[[i64; 3]; 3]> {
    let (o, i) = (|x, y| ground(x, y, 0), |x, y| ground(x, y, 1000));
    vec![
        [o(0, 0), o(6000, 0), i(4000, 2000)],
        [o(0, 0), i(4000, 2000), i(2000, 2000)],
        [o(6000, 0), o(6000, 6000), i(4000, 4000)],
        [o(6000, 0), i(4000, 4000), i(4000, 2000)],
        [o(6000, 6000), o(0, 6000), i(2000, 4000)],
        [o(6000, 6000), i(2000, 4000), i(4000, 4000)],
        [o(0, 6000), o(0, 0), i(2000, 2000)],
        [o(0, 6000), i(2000, 2000), i(2000, 4000)],
    ]
}

/// A filled tile of pieces (job 14.16, a site with a longest side kept): `faces` in a cell 20 m
/// square at the origin, 1 m thick under its lowest point, of average earth, as construct-site
/// fills it.
pub fn pieces_site(faces: &[[[i64; 3]; 3]]) -> Recipe {
    recipe(
        "site.tile",
        json!({
            "bottom": -1000 * 6400,
            "contours": [],
            "faces": faces,
            "material": "earth-average",
            "square": [0, 0, 20_000 * 6400, 20_000 * 6400],
        }),
    )
}

/// A tile of pieces is a solid for each piece: a frame round a hole (its bottom its eight
/// triangles laid flat), and two triangles beside it that touch at a corner (each its bottom one
/// facet), each the engine's polyhedron. The frame's triangles hold 136/3 m3 over the bottom 1 m
/// under the outside (four of 6 m2 at a mean depth of 4/3 m, four of 2 m2 at 5/3 m), each small
/// triangle 2 m3, held exactly by the mesh; the faces are named `bottom`, `top` and
/// `side.<r>.<k>` for each edge of each ring, as `names` gives them without building; it draws a
/// part for each solid, its outline its outside, and the display's outline is the frame's; and
/// the body lists each solid's facets, solid after solid.
pub fn a_tile_of_pieces_is_its_solids<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let o = |x, y| ground(x, y, 0);
    let mut faces = frame();
    faces.push([o(8000, 0), o(10_000, 0), o(8000, 2000)]);
    faces.push([o(10_000, 0), o(12_000, 0), o(10_000, 2000)]);
    let site = pieces_site(&faces);
    let b = built(&k, &site);
    assert_eq!(
        (b.bounds.min, b.bounds.max),
        ([0, 0, -1000], [12_000, 6000, 1000])
    );
    assert_eq!(
        signed_six_volume(&b.displays[0].mesh),
        272_000_000_000 + 2 * 12_000_000_000_i128
    );
    let mut roles: Vec<String> = vec!["bottom".to_owned(), "top".to_owned()];
    for (r, sides) in [(0, 4), (1, 4), (2, 3), (3, 3)] {
        roles.extend((0..sides).map(|k| format!("side.{r}.{k}")));
    }
    roles.sort();
    assert_eq!(by_role(&b).into_keys().collect::<Vec<_>>(), roles);
    assert_eq!(construct_regen::kernel::names(&site).unwrap(), b.names);
    let outsides = [
        vec![[0, 0], [6000, 0], [6000, 6000], [0, 6000]],
        vec![[8000, 0], [10_000, 0], [8000, 2000]],
        vec![[10_000, 0], [12_000, 0], [10_000, 2000]],
    ];
    assert_eq!(b.displays.len(), 2);
    for display in &b.displays {
        assert_eq!(display.outline, outsides[0]);
        assert_eq!(
            display.parts.iter().map(|p| &p.outline).collect::<Vec<_>>(),
            outsides.iter().collect::<Vec<_>>()
        );
        let mut next = 0;
        for part in &display.parts {
            assert_eq!(
                (part.material.as_str(), part.function.as_str()),
                ("earth-average", "ground")
            );
            assert_eq!(part.triangles[0], next);
            next += part.triangles[1];
        }
        assert_eq!(next, u32::try_from(display.mesh.indices.len() / 3).unwrap());
        assert_eq!(display.deviation, 0);
    }
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    let step = |mm: i64| k.units().from_q0(mm * 6400).unwrap();
    let p = |x: i64, y: i64, z: i64| json!([step(x), step(y), step(z)]);
    let low = |x: i64, y: i64| p(x, y, -1000);
    let laid = body["facets"].as_array().unwrap();
    // The frame: eight triangles, eight laid flat, eight sides; each small one: one, one, three.
    assert_eq!(laid.len(), 24 + 5 + 5);
    assert_eq!(
        laid[0],
        json!([p(0, 0, 0), p(6000, 0, 0), p(4000, 2000, 1000)])
    );
    assert_eq!(laid[8], json!([low(4000, 2000), low(6000, 0), low(0, 0)]));
    // The frame's sides: its outside from (0,0), then its hole from (2,2), clockwise.
    assert_eq!(
        laid[16],
        json!([low(0, 0), low(6000, 0), p(6000, 0, 0), p(0, 0, 0)])
    );
    assert_eq!(
        laid[20],
        json!([
            low(2000, 2000),
            low(2000, 4000),
            p(2000, 4000, 1000),
            p(2000, 2000, 1000)
        ])
    );
    // The first small triangle: itself, its bottom one facet, its three sides.
    assert_eq!(
        laid[24..29],
        [
            json!([p(8000, 0, 0), p(10_000, 0, 0), p(8000, 2000, 0)]),
            json!([low(8000, 2000), low(10_000, 0), low(8000, 0)]),
            json!([low(8000, 0), low(10_000, 0), p(10_000, 0, 0), p(8000, 0, 0)]),
            json!([
                low(10_000, 0),
                low(8000, 2000),
                p(8000, 2000, 0),
                p(10_000, 0, 0)
            ]),
            json!([
                low(8000, 2000),
                low(8000, 0),
                p(8000, 0, 0),
                p(8000, 2000, 0)
            ]),
        ]
    );
}

/// A piece of a tile that meets itself at a corner (a frame whose hole reaches its outside at
/// one corner, where the sides under it would meet twice each way, which no solid can) gives up
/// the two faces at that corner, each a solid of its own, and the rest is one solid: the engine
/// builds all three, which together hold the frame's 30 m2 at 1 m deep.
pub fn a_piece_meeting_itself_is_split_at_the_corner<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let o = |x, y| ground(x, y, 0);
    let faces = [
        [o(0, 0), o(6000, 0), o(4000, 2000)],
        [o(0, 0), o(4000, 2000), o(2000, 2000)],
        [o(6000, 0), o(6000, 4000), o(4000, 2000)],
        [o(6000, 4000), o(6000, 6000), o(4000, 4000)],
        [o(6000, 6000), o(0, 6000), o(2000, 4000)],
        [o(6000, 6000), o(2000, 4000), o(4000, 4000)],
        [o(0, 6000), o(0, 0), o(2000, 2000)],
        [o(0, 6000), o(2000, 2000), o(2000, 4000)],
    ];
    let b = built(&k, &pieces_site(&faces));
    assert_eq!(
        signed_six_volume(&b.displays[0].mesh),
        6 * 30_000_000_000_i128
    );
    let parts = &b.displays[0].parts;
    assert_eq!(
        parts.iter().map(|p| p.outline.clone()).collect::<Vec<_>>(),
        [
            vec![
                [0, 0],
                [6000, 0],
                [4000, 2000],
                [2000, 2000],
                [2000, 4000],
                [4000, 4000],
                [6000, 6000],
                [0, 6000],
            ],
            vec![[4000, 2000], [6000, 0], [6000, 4000]],
            vec![[4000, 4000], [6000, 4000], [6000, 6000]],
        ]
    );
}

/// A tile left with no ground (job 14.16, a site with a longest side kept) asks the engine
/// nothing and draws nothing: no names, two displays with no triangles, no outline and no part,
/// its bounds its cell's square at the bottom, and a body that lists no facet.
pub fn a_tile_with_no_ground_builds_nothing<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let site = pieces_site(&[]);
    let b = built(&k, &site);
    assert_eq!(
        (b.bounds.min, b.bounds.max),
        ([0, 0, -1000], [20_000, 20_000, -1000])
    );
    assert_eq!(b.names, Vec::new());
    assert_eq!(construct_regen::kernel::names(&site).unwrap(), b.names);
    assert_eq!(b.displays.len(), 2);
    for display in &b.displays {
        assert!(display.mesh.indices.is_empty() && display.mesh.positions.is_empty());
        assert!(display.outline.is_empty() && display.parts.is_empty());
    }
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    assert_eq!(body, json!({ "facets": [] }));
}

/// A piece of one ring and more than one triangle (a 2 m square of two) is bounded by its two
/// triangles, its bottom as one facet (its ring flat 1 m down, run the other way round) and its
/// four sides, holding 4 m3.
pub fn a_piece_of_one_ring_has_one_bottom<E: Engine + Send + 'static>(make: impl Fn() -> E) {
    let k = kernel(make());
    let o = |x, y| ground(x, y, 0);
    let b = built(
        &k,
        &pieces_site(&[
            [o(0, 0), o(2000, 0), o(2000, 2000)],
            [o(0, 0), o(2000, 2000), o(0, 2000)],
        ]),
    );
    assert_eq!(
        signed_six_volume(&b.displays[0].mesh),
        6 * 4_000_000_000_i128
    );
    let body: Value = serde_json::from_slice(&b.body).unwrap();
    let step = |mm: i64| k.units().from_q0(mm * 6400).unwrap();
    let low = |x: i64, y: i64| json!([step(x), step(y), step(-1000)]);
    let laid = body["facets"].as_array().unwrap();
    assert_eq!(laid.len(), 2 + 1 + 4);
    assert_eq!(
        laid[2],
        json!([low(0, 2000), low(2000, 2000), low(2000, 0), low(0, 0)])
    );
}

/// A tile of pieces with a corner off the millimetre (2,000.5 mm) is shown rounded: each display's
/// deviation is a millimetre.
pub fn a_tile_off_the_millimetre_is_shown_rounded<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let o = |x, y| ground(x, y, 0);
    let half = [8000 * 6400, 2000 * 6400 + 3200, 0];
    let b = built(&k, &pieces_site(&[[o(8000, 0), o(10_000, 0), half]]));
    assert_eq!(b.displays.len(), 2);
    for display in &b.displays {
        assert_eq!(display.deviation, 1, "2000.5 mm is not on a millimetre");
    }
}
