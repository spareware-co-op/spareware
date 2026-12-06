//! Curtain wall mullions made from the document's profiles as both builders take them (job 14.1c,
//! piece A126): the plan's cross-section on the kernel's grid where each mullion starts, turned so
//! it is anticlockwise seen from where it is swept, its holes the other way, a corner profile
//! mirrored at the wall's start; a horizontal one off the plan's axes refused by name, and a
//! profile the recipe was not handed; the stand-in's prisms holding the profile's exact area along
//! the mullion; and what the kernel builder asks its engine, lists in its body and names in a
//! cut. The kernel's own solids are the server's kernel suite's.

#![cfg(feature = "server")]
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::many_single_char_names,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_curtain::{
    Crossing, CurtainSpec, Edits, Infill, Justify, Layout, Mullions, Panel, Profile,
    curtain_recipe, filled,
};
use construct_materials::MaterialId;
use construct_model::geometry::{Display, Geometry, Recipe};
use construct_params::{Length, Value as Typed};
use construct_profiles::{Profile as Section, ProfileError, Shape, with_profiles};
use construct_regen::curtain_plan::{CurtainPlan, PlanSolid};
use construct_regen::kernel::Kernel;
use construct_regen::stand_in::Boxes;
use engine_geometry::value::engine::{
    Answer, Cut, DisplayMesh, Edition, Engine, EngineError, Facet, GridPlane, Profile as Ring,
    Section as Loft, Tolerance, Volume,
};
use engine_geometry::value::grid::GridStep;
use kit_core::Id;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

const MM: i64 = 6400;

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

fn mm(v: i64) -> Length {
    Length::checked_from_mm(v).unwrap()
}

fn timber() -> MaterialId {
    MaterialId::parse("timber-douglas-fir").unwrap()
}

/// The document's profiles these tests name: a tee 60 by 120 mm (1480 mm2), a corner angle 100 mm
/// each way and 10 mm thick (1900 mm2), and a hollow box 60 by 100 mm with 5 mm walls (1500 mm2).
fn find(named: &Id) -> Result<Section, ProfileError> {
    let shape = match named.as_str() {
        "tee-60" => Shape::of_lengths(
            "tee",
            &[
                ("width", mm(60)),
                ("depth", mm(120)),
                ("flange", mm(10)),
                ("web", mm(8)),
            ],
        ),
        "corner-100" => Shape::of_lengths(
            "corner-angle",
            &[
                ("width", mm(100)),
                ("depth", mm(100)),
                ("thickness", mm(10)),
            ],
        ),
        "box-60" => Shape::of_lengths(
            "box",
            &[("width", mm(60)), ("depth", mm(100)), ("wall", mm(5))],
        ),
        _ => return Err(ProfileError::Missing(named.clone())),
    };
    Section::new(shape?)
}

fn section(name: &str) -> Section {
    find(&i(name)).unwrap()
}

fn made_from(name: &str) -> Profile {
    Profile::made_from(i(name), mm(0), timber()).unwrap()
}

fn rectangle() -> Profile {
    Profile::rectangle(mm(50), mm(150), mm(0), timber()).unwrap()
}

/// Lines every 1.5 m along and every 1 m up, the vertical mullions running through, 24 mm glass.
fn spec(mullions: Mullions) -> CurtainSpec {
    let every = |spacing| Layout::Spacing {
        spacing: mm(spacing),
        justify: Justify::Start,
    };
    let glass = MaterialId::parse("glass-plate").unwrap();
    CurtainSpec::new(
        every(1500),
        every(1000),
        Panel::Glazed(Infill::new(mm(24), mm(0), glass).unwrap()),
        mullions,
        Crossing::Vertical,
    )
    .unwrap()
}

/// The tee on the interior lines, the corner angle on the vertical borders, rectangles across the
/// borders.
fn tee_spec() -> CurtainSpec {
    spec(Mullions {
        interior_vertical: Some(made_from("tee-60")),
        interior_horizontal: Some(made_from("tee-60")),
        border_vertical: Some(made_from("corner-100")),
        border_horizontal: Some(rectangle()),
    })
}

/// A free curtain wall from the origin to `end` (mm), 3 m high, of `spec`, as the regenerator hands
/// it to a builder: its type read in and, with `handed`, every profile it names.
fn wall(end: [i64; 2], spec: &CurtainSpec, handed: bool) -> Recipe {
    let height = json!(Typed::Length(mm(3000)).stored());
    let recipe = curtain_recipe(
        [mm(0), mm(0)],
        [mm(end[0]), mm(end[1])],
        height,
        &Edits::new(),
    )
    .unwrap();
    let built = filled(&recipe, spec).unwrap();
    if !handed {
        return built;
    }
    let found: BTreeMap<Id, Option<String>> = spec
        .profiles_named()
        .into_iter()
        .map(|id| {
            let text = find(&id).unwrap().to_text().unwrap();
            (id, Some(text))
        })
        .collect();
    with_profiles(&built, &found)
}

fn solid<'a>(plan: &'a CurtainPlan, key: &str) -> &'a PlanSolid {
    plan.solids
        .iter()
        .find(|s| s.key == key)
        .unwrap_or_else(|| panic!("no solid {key}"))
}

/// Twice the signed area of a ring seen along axis `a` and `b` (anticlockwise positive).
fn twice_area(ring: &[[i64; 3]], [a, b]: [usize; 2]) -> i128 {
    (0..ring.len())
        .map(|k| {
            let (p, q) = (ring[k], ring[(k + 1) % ring.len()]);
            i128::from(p[a]) * i128::from(q[b]) - i128::from(q[a]) * i128::from(p[b])
        })
        .sum()
}

/// A profile's ring as the plan puts it: `(u, v)` to the point `at(u, v)`.
fn placed(ring: &[[Length; 2]], at: impl Fn(i64, i64) -> [i64; 3]) -> BTreeSet<[i64; 3]> {
    ring.iter().map(|[u, v]| at(u.steps(), v.steps())).collect()
}

/// Along x, a vertical mullion's cross-section stands at its box's middle along the wall and its
/// foot, its `v` across toward the exterior (the line's right, -y), swept straight up; a horizontal
/// one's stands where its run starts, its `u` up, swept along the wall. Each ring is anticlockwise
/// seen from where it is swept, and its convex pieces cover it exactly. The corner angle at the
/// wall's start is mirrored, its outside corner at the wall's end of its box there too; a
/// rectangle stays a box.
#[test]
fn a_profiled_mullion_is_its_cross_section_swept_along_it() {
    let plan = CurtainPlan::of(&wall([6000, 0], &tee_spec(), true)).unwrap();
    let tee = section("tee-60");
    let jamb = solid(&plan, &format!("mullion.v.{}.0", 1500 * MM));
    let swept = jamb.swept.as_ref().unwrap();
    assert_eq!(swept.by, [0, 0, jamb.z[1] - jamb.z[0]]);
    assert_eq!(swept.by, [0, 0, 1000 * MM]);
    let at = |middle: i64, foot: i64| move |u: i64, v: i64| [middle * MM + u, -v, foot];
    assert_eq!(
        swept.outer.iter().copied().collect::<BTreeSet<_>>(),
        placed(tee.outline().outer(), at(1500, jamb.z[0]))
    );
    assert_eq!(swept.holes, Vec::<Vec<[i64; 3]>>::new());
    let whole = twice_area(&swept.outer, [0, 1]);
    assert_eq!(whole, 2 * 1480 * i128::from(MM * MM));
    let pieces: Vec<i128> = swept.pieces.iter().map(|p| twice_area(p, [0, 1])).collect();
    assert!(pieces.iter().all(|a| *a > 0), "{pieces:?}");
    assert_eq!(pieces.iter().sum::<i128>(), whole);
    // Its box stays the box round it, for the plan's outline.
    assert_eq!(jamb.z, [0, 1000 * MM]);

    let transom = solid(&plan, &format!("mullion.h.{}.{}", 1000 * MM, 1500 * MM));
    let swept = transom.swept.as_ref().unwrap();
    assert_eq!(swept.by, [(2970 - 1530) * MM, 0, 0]);
    let lying = |u: i64, v: i64| [1530 * MM, -v, 1000 * MM + u];
    assert_eq!(
        swept.outer.iter().copied().collect::<BTreeSet<_>>(),
        placed(tee.outline().outer(), lying)
    );
    // Seen from +x, y then z.
    assert!(twice_area(&swept.outer, [1, 2]) > 0);
    assert!(swept.pieces.iter().all(|p| twice_area(p, [1, 2]) > 0));

    let corner = section("corner-100");
    let start = solid(&plan, "mullion.v.0.0").swept.as_ref().unwrap();
    let mirrored = corner.outline().mirrored().unwrap();
    assert_eq!(
        start.outer.iter().copied().collect::<BTreeSet<_>>(),
        placed(mirrored.outer(), at(50, 0))
    );
    assert!(twice_area(&start.outer, [0, 1]) > 0);
    let end = solid(&plan, &format!("mullion.v.{}.0", 6000 * MM))
        .swept
        .as_ref()
        .unwrap();
    assert_eq!(
        end.outer.iter().copied().collect::<BTreeSet<_>>(),
        placed(corner.outline().outer(), at(5950, 0))
    );
    assert_ne!(start.outer, end.outer);

    let sill = solid(&plan, &format!("mullion.h.0.{}", 1500 * MM));
    assert!(sill.swept.is_none());
    assert!(
        plan.solids
            .iter()
            .filter(|s| s.function != "mullion")
            .all(|s| s.swept.is_none())
    );
}

/// A hollow box's hole turns the other way round from its outline, seen from where it is swept.
#[test]
fn a_hollow_profiles_hole_turns_the_other_way() {
    let boxed = spec(Mullions {
        interior_vertical: Some(made_from("box-60")),
        ..Mullions::default()
    });
    let plan = CurtainPlan::of(&wall([6000, 0], &boxed, true)).unwrap();
    let swept = solid(&plan, &format!("mullion.v.{}.0", 1500 * MM))
        .swept
        .as_ref()
        .unwrap();
    assert_eq!(swept.holes.len(), 1);
    assert!(twice_area(&swept.outer, [0, 1]) > 0);
    assert!(twice_area(&swept.holes[0], [0, 1]) < 0);
    let pieces: i128 = swept.pieces.iter().map(|p| twice_area(p, [0, 1])).sum();
    assert_eq!(pieces, 2 * 1500 * i128::from(MM * MM));
}

/// At an angle, a vertical profiled mullion is laid out (each corner rounded once, as a box's
/// are) and a horizontal one is refused by name; a profile the recipe was not handed is refused
/// by name.
#[test]
fn a_profiled_mullion_that_cannot_be_laid_out_says_why() {
    let upright = spec(Mullions {
        interior_vertical: Some(made_from("tee-60")),
        ..Mullions::default()
    });
    let plan = CurtainPlan::of(&wall([3000, 4000], &upright, true)).unwrap();
    let mullions: Vec<_> = plan
        .solids
        .iter()
        .filter(|s| s.function == "mullion")
        .collect();
    assert_ne!(mullions.len(), 0);
    assert!(mullions.iter().all(|s| {
        s.swept
            .as_ref()
            .is_some_and(|swept| twice_area(&swept.outer, [0, 1]) > 0)
    }));
    let failed = CurtainPlan::of(&wall([3000, 4000], &tee_spec(), true)).unwrap_err();
    assert_eq!(failed.code, "BadCurtain");
    assert!(
        failed.message.contains("runs off the plan's x and y axes"),
        "{}",
        failed.message
    );
    assert!(failed.message.contains("tee-60"), "{}", failed.message);
    let unhanded = CurtainPlan::of(&wall([6000, 0], &tee_spec(), false)).unwrap_err();
    assert_eq!(unhanded.code, "BadCurtain");
    assert!(
        unhanded
            .message
            .contains("the profile tee-60 is not in this document"),
        "{}",
        unhanded.message
    );
}

/// Six times the signed volume of one part's triangles, in cubic millimetres: each convex piece
/// is a closed prism of its own, so their sum is the part's.
fn six_volume(display: &Display, at: usize) -> i128 {
    let [first, count] = display.parts[at].triangles;
    let point = |n: u32| {
        let n = n as usize * 3;
        let p = &display.mesh.positions;
        [p[n], p[n + 1], p[n + 2]].map(i128::from)
    };
    display.mesh.indices[first as usize * 3..(first + count) as usize * 3]
        .chunks(3)
        .map(|t| {
            let [p, q, r] = [point(t[0]), point(t[1]), point(t[2])];
            p[0] * (q[1] * r[2] - q[2] * r[1])
                + p[1] * (q[2] * r[0] - q[0] * r[2])
                + p[2] * (q[0] * r[1] - q[1] * r[0])
        })
        .sum()
}

/// The stand-in draws each profiled mullion as its pieces swept along it: the tee's part holds
/// its 1480 mm2 for the mullion's length, the corner angle's its 1900 mm2, exactly; every other
/// part is drawn as before.
#[test]
fn the_stand_in_draws_a_profiled_mullion_as_its_pieces() {
    let recipe = wall([6000, 0], &tee_spec(), true);
    let plan = CurtainPlan::of(&recipe).unwrap();
    let built = Boxes.build(&recipe).unwrap();
    let display = &built.displays[0];
    assert_eq!(display.parts.len(), plan.solids.len());
    let index = |key: &str| plan.solids.iter().position(|s| s.key == key).unwrap();
    for (key, area, length) in [
        (format!("mullion.v.{}.0", 1500 * MM), 1480, 1000),
        (format!("mullion.h.{}.{}", 1000 * MM, 1500 * MM), 1480, 1440),
        ("mullion.v.0.0".to_owned(), 1900, 1000),
    ] {
        let at = index(&key);
        assert_eq!(display.parts[at].function, "mullion");
        assert_eq!(six_volume(display, at), 6 * area * length, "{key}");
    }
    let sill = index(&format!("mullion.h.0.{}", 1500 * MM));
    assert_eq!(display.parts[sill].triangles[1], 12);
    assert_eq!(six_volume(display, sill), 6 * 50 * 150 * 1440);
    assert_eq!(built.bounds.min, [0, -75, 0]);
    assert_eq!(built.bounds.max, [6000, 75, 3000]);
}

/// An extrusion as an engine is asked for it: its outline, its holes and how far it is swept.
type Asked = (Vec<[i64; 3]>, Vec<Vec<[i64; 3]>>, [i64; 3]);

/// A test engine that records every extrusion it is asked for and answers it with the box round
/// it: it judges what the builder asks and names, not the shape it makes.
#[derive(Clone, Default)]
struct Sweeps {
    asked: Arc<Mutex<Vec<Asked>>>,
}

/// A box's lowest and highest corners, in grid steps.
#[derive(Clone, Debug)]
struct Boxed {
    lo: [i64; 3],
    hi: [i64; 3],
}

fn unsupported(operation: &'static str) -> EngineError {
    EngineError::Unsupported {
        operation,
        what: "anything but an extrusion".to_owned(),
    }
}

impl Engine for Sweeps {
    type Solid = Boxed;

    fn edition(&self) -> Edition {
        Edition {
            engine: "test.sweeps".to_owned(),
            version: "this test file".to_owned(),
            step: GridStep::Q0,
            tolerances: vec![Tolerance {
                name: "none".to_owned(),
                value: 0.0,
                unit: "m".to_owned(),
            }],
            answers: vec![Answer {
                operation: "extrude".to_owned(),
                case: "the box round it".to_owned(),
                by: "the test engine".to_owned(),
            }],
        }
    }

    fn extrude(&mut self, profile: &Ring, by: [i64; 3]) -> Result<Boxed, EngineError> {
        let ring = |r: &[engine_geometry::value::grid::P3]| -> Vec<[i64; 3]> {
            r.iter()
                .map(|p| [p.x.get(), p.y.get(), p.z.get()])
                .collect()
        };
        let outer = ring(&profile.outer);
        let holes = profile.holes.iter().map(|h| ring(h)).collect();
        self.asked.lock().unwrap().push((outer.clone(), holes, by));
        let ends = outer
            .iter()
            .flat_map(|p| [*p, [p[0] + by[0], p[1] + by[1], p[2] + by[2]]]);
        let (mut lo, mut hi) = ([i64::MAX; 3], [i64::MIN; 3]);
        for p in ends {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        Ok(Boxed { lo, hi })
    }

    fn subtract(&mut self, _: &Boxed, _: &Boxed) -> Result<Boxed, EngineError> {
        Err(unsupported("subtract"))
    }

    fn subtract_pieces(&mut self, _: &Boxed, _: &Boxed) -> Result<Vec<Boxed>, EngineError> {
        Err(unsupported("subtract_pieces"))
    }

    fn loft(&mut self, _: &[Loft]) -> Result<Boxed, EngineError> {
        Err(unsupported("loft"))
    }

    fn polyhedron(&mut self, _: &[Facet]) -> Result<Boxed, EngineError> {
        Err(unsupported("polyhedron"))
    }

    fn unite(&mut self, _: &Boxed, _: &Boxed) -> Result<Boxed, EngineError> {
        Err(unsupported("unite"))
    }

    fn volume(&mut self, _: &Boxed) -> Result<Volume, EngineError> {
        Err(unsupported("volume"))
    }

    fn mesh(&mut self, s: &Boxed) -> Result<DisplayMesh, EngineError> {
        let ([x0, y0, z0], [x1, y1, z1]) = (s.lo, s.hi);
        let faces = [
            [[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]],
            [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
            [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
            [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
            [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]],
            [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]],
        ];
        let mut mesh = DisplayMesh::default();
        for corners in faces {
            let base = mesh.positions.len() as u32;
            for p in corners {
                mesh.positions.push(p.map(|c| c as f64));
                mesh.normals.push([0.0, 0.0, 0.0]);
            }
            mesh.triangles.push([base, base + 1, base + 2]);
            mesh.triangles.push([base, base + 2, base + 3]);
        }
        Ok(mesh)
    }

    fn section(&mut self, _: &Boxed, _: &GridPlane) -> Result<Cut, EngineError> {
        Err(unsupported("section"))
    }
}

/// `a × b`.
fn cross(a: [i128; 3], b: [i128; 3]) -> [i128; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [i128; 3], b: [i128; 3]) -> i128 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The kernel builder asks its engine to extrude each profiled mullion's cross-section, holes and
/// all, along it, and lists what it asked in its body (a box's solid lists no holes); a cut's
/// solid of one has its caps `base` and `top` and a side for each edge round its outline, then
/// round each hole, each plane holding its edge and facing out of the solid.
#[test]
fn the_kernel_builder_sweeps_a_profiled_mullion() {
    let both = spec(Mullions {
        interior_vertical: Some(made_from("tee-60")),
        interior_horizontal: Some(made_from("box-60")),
        ..Mullions::default()
    });
    let recipe = wall([6000, 0], &both, true);
    let plan = CurtainPlan::of(&recipe).unwrap();
    let engine = Sweeps::default();
    let k = Kernel::new(engine.clone()).unwrap();
    let built = k.build(&recipe).unwrap();
    let body: Value = serde_json::from_slice(&built.body).unwrap();
    let asked = engine.asked.lock().unwrap().clone();
    assert_eq!(asked.len(), plan.solids.len());
    for (at, solid) in plan.solids.iter().enumerate() {
        let listed = &body["solids"][at];
        assert_eq!(listed["key"], solid.key);
        let (outer, holes, by) = &asked[at];
        if let Some(swept) = &solid.swept {
            assert_eq!(*outer, swept.outer, "{}", solid.key);
            assert_eq!(*holes, swept.holes, "{}", solid.key);
            assert_eq!(*by, swept.by, "{}", solid.key);
            assert_eq!(listed["extrude"], json!(swept.outer));
            assert_eq!(listed["by"], json!(swept.by));
            if swept.holes.is_empty() {
                assert!(listed.get("holes").is_none());
            } else {
                assert_eq!(listed["holes"], json!(swept.holes));
            }
        } else {
            assert_eq!(outer.len(), 4, "{}", solid.key);
            assert_eq!(*holes, Vec::<Vec<[i64; 3]>>::new());
            assert_eq!(*by, [0, 0, solid.z[1] - solid.z[0]]);
            assert!(listed.get("holes").is_none());
        }
    }
    let swept_keys: Vec<&str> = plan
        .solids
        .iter()
        .filter(|s| s.swept.is_some())
        .map(|s| s.key.as_str())
        .collect();
    assert!(swept_keys.contains(&format!("mullion.v.{}.0", 1500 * MM).as_str()));
    assert!(swept_keys.iter().any(|k| k.starts_with("mullion.h.")));

    let layers = k.layers(&recipe).unwrap();
    assert_eq!(layers.len(), plan.solids.len());
    for (solid, layer) in plan.solids.iter().zip(&layers) {
        let Some(swept) = &solid.swept else {
            continue;
        };
        let faces = &layer.solid.faces;
        let rings: Vec<&Vec<[i64; 3]>> =
            std::iter::once(&swept.outer).chain(&swept.holes).collect();
        let edges: usize = rings.iter().map(|r| r.len()).sum();
        assert_eq!(faces.len(), 2 + edges, "{}", solid.key);
        let wide = |p: [i64; 3]| p.map(i128::from);
        let by = wide(swept.by);
        let first = wide(swept.outer[0]);
        let top = [first[0] + by[0], first[1] + by[1], first[2] + by[2]];
        assert_eq!(faces[0].name.role, format!("{}.base", solid.key));
        assert_eq!(faces[1].name.role, format!("{}.top", solid.key));
        let (base, cap) = (&faces[0].plane, &faces[1].plane);
        assert_eq!(dot(base.normal, first), base.offset);
        assert!(dot(base.normal, by) < 0);
        assert_eq!(dot(cap.normal, top), cap.offset);
        assert!(dot(cap.normal, by) > 0);
        let mut side = 0;
        for ring in rings {
            for (n, from) in ring.iter().enumerate() {
                let to = ring[(n + 1) % ring.len()];
                let face = &faces[2 + side];
                assert_eq!(face.name.role, format!("{}.side.{side}", solid.key));
                let plane = &face.plane;
                assert_eq!(dot(plane.normal, wide(*from)), plane.offset);
                assert_eq!(dot(plane.normal, wide(to)), plane.offset);
                assert_eq!(dot(plane.normal, by), 0);
                let edge = [0, 1, 2].map(|c| i128::from(to[c] - from[c]));
                assert!(dot(plane.normal, cross(edge, by)) > 0, "{}", face.name.role);
                side += 1;
            }
        }
    }
}
