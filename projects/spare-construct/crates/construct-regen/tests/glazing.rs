//! Sloped glazing and curtain systems as the builders take them (CON-A4-F6-P2, piece A124): a roof
//! of a sloped glazing type filled as a roof whose layers are its panels and mullions, read by the
//! roof's plan, drawn by the stand-in, refused in words where a face cannot take a grid; and a
//! curtain system seated on its host's face, handed nothing to its host. The kernel's own solids
//! are the kernel suite's (`tests/kernel_suite`, run on the server's engine).

#![cfg(feature = "server")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "test code; the rules are for the crate's own code"
)]

mod kernel_suite;

use construct_categories::CategoryTable;
use construct_curtain::{
    Crossing, CurtainSpec, Edits, Infill, Justify, Layout, Mullions, Panel, Profile,
    new_glazing_type, system_recipe,
};
use construct_materials::MaterialId;
use construct_model::element::{Element, Placement};
use construct_model::geometry::{Geometry, Recipe};
use construct_params::{Length, Units};
use construct_regen::curtain_plan::CurtainPlan;
use construct_regen::roof_plan::RoofPlan;
use construct_regen::stand_in::Boxes;
use construct_regen::{glazing, hosting, roofs};
use construct_roofs::{Roof, roof_recipe};
use construct_types::ElementType;
use kernel_suite::layered_wall;
use kit_core::Id;
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;

const MM: i64 = 6400;

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

fn mm(v: i64) -> Length {
    Length::checked_from_mm(v).unwrap()
}

fn material(text: &str) -> MaterialId {
    MaterialId::parse(text).unwrap()
}

/// A roof from construct-roofs' plain form: a footprint of whole millimetres and its edges.
fn roof(corners: &[[i64; 2]], edges: &Json) -> Roof {
    let outer: Vec<Json> = corners
        .iter()
        .map(|[x, y]| json!({ "at": [x * MM, y * MM] }))
        .collect();
    Roof::from_plain(&json!({ "footprint": { "outer": outer }, "edges": edges })).unwrap()
}

/// The lean-to 6 m by 4 m in plan rising at 3 in 4 from `o0`, no overhang: 5 m along its slope.
fn lean_to() -> Roof {
    roof(
        &[[0, 0], [6000, 0], [6000, 4000], [0, 4000]],
        &json!({ "o0": { "pitch": "slope:3/4" } }),
    )
}

/// A sloped glazing type: bars every 1.5 m and transoms every 1 m, both from the start, 24 mm
/// glazing, 50 by 120 mm aluminium mullions on every line and edge.
fn glazing_type() -> ElementType {
    let bar = Profile::rectangle(mm(50), mm(120), mm(0), material("aluminium-6061")).unwrap();
    let spec = CurtainSpec::new(
        Layout::Spacing {
            spacing: mm(1500),
            justify: Justify::Start,
        },
        Layout::Spacing {
            spacing: mm(1000),
            justify: Justify::Start,
        },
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
    new_glazing_type(i("glazing-a"), "Glazing A", &spec, &CategoryTable::new()).unwrap()
}

/// The lean-to of the glazing type is filled as a roof whose layers are its 20 panels and 35
/// mullions, each a flat piece rising upright; the roof's plan reads it, names its faces with no
/// face between layers, and the grid's lines are carried for the page exactly where they stand.
#[test]
fn sloped_glazing_is_filled_as_a_roof_of_panels_and_mullions() {
    let recipe = roof_recipe(&lean_to());
    let ty = glazing_type();
    let filled = roofs::filled(&recipe, Some(&ty)).unwrap();
    assert_eq!(filled, glazing::filled(&recipe, &ty).unwrap());
    let plan = RoofPlan::of(&filled).unwrap();
    assert!(plan.glazed);
    assert_eq!(plan.form, "mono");
    assert_eq!(plan.slopes, ["o0"]);
    assert_eq!(plan.layers.len(), 20 + 35);
    let functions: Vec<&str> = plan.layers.iter().map(|l| l.function.as_str()).collect();
    assert_eq!(
        functions.iter().filter(|f| **f == "panel.glazed").count(),
        20
    );
    assert_eq!(functions.iter().filter(|f| **f == "mullion").count(), 35);
    // Glass 24 mm square to the slope is 30 mm upright; a mullion 120 mm deep, 150 mm.
    let first = &plan.layers[0];
    assert_eq!(first.thickness, 24 * MM);
    match &first.solid {
        Some(construct_regen::roof_plan::PlanSolid::Unite { profiles, by }) => {
            assert_eq!(profiles.len(), 1);
            assert_eq!(*by, [0, 0, 30 * MM]);
        }
        other => panic!("{other:?}"),
    }
    let roles = plan.roles();
    assert!(roles.iter().all(|r| !r.starts_with("face.")), "{roles:?}");
    assert!(roles.contains(&"top.o0".to_owned()));
    // The grid's lines: three bars up the slope and four transoms, each where it crosses the face.
    let lines = filled.args["glazing"]["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 7);
    let at = |v: &Json| -> Vec<i64> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|c| c.as_i64().unwrap() / MM)
            .collect()
    };
    assert_eq!(at(&lines[0]["from"]), [1500, 0, 0]);
    assert_eq!(at(&lines[0]["to"]), [1500, 4000, 3000]);
    assert_eq!(at(&lines[3]["from"]), [0, 800, 600]);
    assert_eq!(at(&lines[3]["to"]), [6000, 800, 600]);
    // The stand-in draws every panel and mullion as a part of the roof, each by its own outline
    // in plan: the first panel 50 to 1475 mm along and 50 to 975 mm up the slope, 40 to 780 mm in
    // plan; the first bar 1475 to 1525 mm along, from the eaves border to the first transom.
    let built = construct_regen::geometry().build(&filled).unwrap();
    let parts = &built.displays[0].parts;
    assert_eq!(parts.len(), 55);
    assert_eq!(parts[0].function, "panel.glazed");
    assert_eq!(parts[0].material, "glass-plate");
    assert_eq!(
        parts[0].outline,
        [[50, 40], [1475, 40], [1475, 780], [50, 780]]
    );
    assert_eq!(parts[20].function, "mullion");
    assert_eq!(
        parts[20].outline,
        [[1475, 40], [1525, 40], [1525, 800], [1475, 800]]
    );
    // Each part is its pieces' prisms, in order, and together they are the whole mesh: a panel is
    // one box, 12 triangles.
    let mut next = 0;
    for part in parts {
        assert_eq!(part.triangles[0], next);
        next += part.triangles[1];
    }
    assert_eq!(parts[0].triangles[1], 12);
    assert_eq!(next as usize, built.displays[0].mesh.indices.len() / 3);
    // The same recipe, the same bytes.
    assert_eq!(glazing::filled(&recipe, &ty).unwrap(), filled);
}

/// What a page is told of sloped glazing: its plan and slope areas, its pitch as given, then its
/// panels and mullions over every face.
#[test]
fn sloped_glazing_reads_back_its_panels_and_mullions() {
    let ty = glazing_type();
    let tie = construct_levels::Tie {
        level: i("L-1"),
        offset: mm(0),
    };
    let element =
        construct_roofs::roof_record(&i("R-1"), &i("doc"), "R-1", ty.id(), &tie, &lean_to());
    let rows = roofs::read_only_view(&element, Some(&ty), &Units::default());
    let by: BTreeMap<&str, Option<&str>> = rows
        .iter()
        .map(|r| (r.id.as_str(), r.value.as_deref()))
        .collect();
    assert_eq!(by["roof.area"], Some("area:q0:983040000000000"));
    assert_eq!(by["roof.slope-area"], Some("area:q0:1228800000000000"));
    assert_eq!(by["roof.pitch"], Some("slope:3/4"));
    assert_eq!(by["curtain.panels"], Some("number:20"));
    assert_eq!(by["curtain.mullions"], Some("number:35"));
    assert_eq!(rows.len(), 8);
}

/// How many panels and mullions a filled glazing roof's layers hold, and how many parts the
/// stand-in draws.
fn counted(filled: &Recipe) -> (usize, usize, usize) {
    let plan = RoofPlan::of(filled).unwrap();
    let of = |f: &str| plan.layers.iter().filter(|l| l.function == f).count();
    let built = construct_regen::geometry().build(filled).unwrap();
    (
        of("panel.glazed"),
        of("mullion"),
        built.displays[0].parts.len(),
    )
}

/// The grid's lines of a filled glazing roof, each from and to in whole millimetres.
fn lines_mm(filled: &Recipe) -> Vec<[[i64; 3]; 2]> {
    let at = |v: &Json| -> [i64; 3] {
        let c: Vec<i64> = v
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c.as_i64().unwrap() / MM)
            .collect();
        [c[0], c[1], c[2]]
    };
    filled.args["glazing"]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| [at(&l["from"]), at(&l["to"])])
        .collect()
}

/// A hip roof 8 m by 6 m at 3 in 4 (ridge 2 m long, 2.25 m up, 3.75 m up each slope), each face
/// laid in its own eaves' frame, worked by hand. A long slope's box is 6 bays of 1.5 m by 4 rows
/// (3 of 1 m and 0.75 m); a row reaches as far as the hips at its foot leave it, 0.8 m in plan for
/// each metre up the slope, so 6, 5, 4 and 3 panels a row: 18. An end's box is 4 bays by 4 rows:
/// 4, 4, 2 and 2: 12. So 60 panels. Its mullions: a long slope's bars in each row 5, 4, 3 and 2,
/// its transoms 5, 4 and 3, its borders 4 (eaves, two hips and the ridge): 30; an end's bars 3,
/// 3, 1 and 1, transoms 4, 2 and 2, borders 3: 19. So 98 mullions. Every border of the hips is the
/// type's horizontal one. A line stands where it is worked: the south slope's first bar from the
/// eaves at 1.5 m to the hip, 1.5 m in and 1.125 m up; the east end's first bar along its eaves
/// from (8, 1.5) to the hip at (6.5, 1.5); each slope's first transom 0.8 m in plan from its
/// eaves, 0.6 m up, from hip to hip.
#[test]
fn a_hip_roof_glazes_each_face_as_worked_by_hand() {
    let hip = roof(
        &[[0, 0], [8000, 0], [8000, 6000], [0, 6000]],
        &json!({
            "o0": { "pitch": "slope:3/4" }, "o1": { "pitch": "slope:3/4" },
            "o2": { "pitch": "slope:3/4" }, "o3": { "pitch": "slope:3/4" },
        }),
    );
    let filled = glazing::filled(&roof_recipe(&hip), &glazing_type()).unwrap();
    assert_eq!(RoofPlan::of(&filled).unwrap().slopes.len(), 4);
    assert_eq!(counted(&filled), (60, 98, 158));
    let lines = lines_mm(&filled);
    for line in [
        [[1500, 0, 0], [1500, 1500, 1125]],
        [[8000, 1500, 0], [6500, 1500, 1125]],
        [[800, 800, 600], [7200, 800, 600]],
        [[7200, 800, 600], [7200, 5200, 600]],
    ] {
        assert!(lines.contains(&line), "{line:?} in {lines:?}");
    }
}

/// A gable 8 m by 6 m at 3 in 4: two slopes, each a box of 6 bays by 4 rows whole, 24 panels;
/// its bars 5 in each of 4 rows, its transoms 3 across 6 bays, its borders 4 (eaves, ridge, two
/// verges): 42 mullions. Its first bar runs from the eaves straight up to the ridge, 3 m in and
/// 2.25 m up.
#[test]
fn a_gable_glazes_both_slopes_as_worked_by_hand() {
    let gable = roof(
        &[[0, 0], [8000, 0], [8000, 6000], [0, 6000]],
        &json!({ "o0": { "pitch": "slope:3/4" }, "o2": { "pitch": "slope:3/4" } }),
    );
    let filled = glazing::filled(&roof_recipe(&gable), &glazing_type()).unwrap();
    let plan = RoofPlan::of(&filled).unwrap();
    assert_eq!(plan.form, "gable");
    assert_eq!(plan.slopes.len(), 2);
    assert_eq!(counted(&filled), (48, 84, 132));
    let lines = lines_mm(&filled);
    assert_eq!(lines.len(), 2 * (5 + 3));
    assert!(
        lines.contains(&[[1500, 0, 0], [1500, 3000, 2250]]),
        "{lines:?}"
    );
    assert!(
        lines.contains(&[[0, 800, 600], [8000, 800, 600]]),
        "{lines:?}"
    );
}

/// Sloped glazing on a flat roof 6 m by 4 m, end to end: one face in plan's x and y, 4 by 4
/// panels, 3 bars and 3 transoms each in 4 pieces and 4 borders, 28 mullions; its lines where
/// they stand; what a page is told of it; and the stand-in draws every part.
#[test]
fn sloped_glazing_on_a_flat_roof_is_laid_in_plan() {
    let flat = roof(&[[0, 0], [6000, 0], [6000, 4000], [0, 4000]], &json!({}));
    let ty = glazing_type();
    let recipe = roof_recipe(&flat);
    let filled = roofs::filled(&recipe, Some(&ty)).unwrap();
    let plan = RoofPlan::of(&filled).unwrap();
    assert!(plan.glazed);
    assert_eq!(plan.form, "flat");
    assert_eq!(counted(&filled), (16, 28, 44));
    let lines = lines_mm(&filled);
    assert_eq!(lines.len(), 6);
    assert_eq!(lines[0], [[1500, 0, 0], [1500, 4000, 0]]);
    assert_eq!(lines[3], [[0, 1000, 0], [6000, 1000, 0]]);
    let tie = construct_levels::Tie {
        level: i("L-1"),
        offset: mm(0),
    };
    let element = construct_roofs::roof_record(&i("R-2"), &i("doc"), "R-2", ty.id(), &tie, &flat);
    let rows = roofs::read_only_view(&element, Some(&ty), &Units::default());
    let by: BTreeMap<&str, Option<&str>> = rows
        .iter()
        .map(|r| (r.id.as_str(), r.value.as_deref()))
        .collect();
    assert_eq!(by["curtain.panels"], Some("number:16"));
    assert_eq!(by["curtain.mullions"], Some("number:28"));
}

/// A hip roof all but square (6.02 m by 6 m, its ridge 20 mm long, shorter than its borders
/// leave it) and one square (no ridge) both glaze: the ridge's border drops out where the hips'
/// meet below it. The grid is of equal bays, so no bay is narrower than its mullions.
#[test]
fn a_hip_roof_all_but_square_or_square_glazes() {
    let bar = Profile::rectangle(mm(50), mm(120), mm(0), material("aluminium-6061")).unwrap();
    let spec = CurtainSpec::new(
        Layout::Most { spacing: mm(1500) },
        Layout::Most { spacing: mm(1000) },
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
    let ty = new_glazing_type(i("glazing-b"), "Glazing B", &spec, &CategoryTable::new()).unwrap();
    for x in [6020, 6000] {
        let hip = roof(
            &[[0, 0], [x, 0], [x, 6000], [0, 6000]],
            &json!({
                "o0": { "pitch": "slope:3/4" }, "o1": { "pitch": "slope:3/4" },
                "o2": { "pitch": "slope:3/4" }, "o3": { "pitch": "slope:3/4" },
            }),
        );
        let filled = glazing::filled(&roof_recipe(&hip), &ty)
            .unwrap_or_else(|e| panic!("{x} by 6000: {}", e.message));
        let (panels, mullions, parts) = counted(&filled);
        assert!(
            panels >= 4 * 4 && parts == panels + mullions,
            "{x}: {panels} {mullions}"
        );
    }
}

/// A roof turned off the plan's axes is refused in construct-curtain's words.
#[test]
fn a_turned_roof_is_refused_in_words() {
    let ty = glazing_type();
    let turned = roof(
        &[[0, 0], [3000, 4000], [-1000, 7000], [-4000, 3000]],
        &json!({ "o0": { "pitch": "slope:1/4" } }),
    );
    let refused = glazing::filled(&roof_recipe(&turned), &ty).unwrap_err();
    assert_eq!(refused.code, "BadGlazing");
    assert_eq!(
        refused.message,
        format!(
            "the slope from edge o0: {}",
            construct_curtain::CurtainError::FaceOffAxis
        )
    );
}

fn element(id: &str, kind: &str, recipe: Recipe) -> Element {
    Element {
        id: i(id),
        document: i("doc"),
        kind: kind.to_owned(),
        name: id.to_owned(),
        level: 0,
        placement: Placement { x: 0, y: 0, z: 0 },
        recipe,
        props: BTreeMap::new(),
        references: Vec::new(),
    }
}

/// A curtain system on the exterior face of a 6 m partition 3 m high stands on that face, the wall's
/// way, its height the wall's; on the interior face it runs the other way, so the side away from
/// the wall is its exterior; its host is handed nothing of it.
#[test]
fn a_curtain_system_stands_on_its_hosts_face() {
    let host_recipe = layered_wall([0, 0], [6000, 0], 3000, &kernel_suite::PARTITION);
    let host = element("W-1", "wall", host_recipe.clone());
    let spec = CurtainSpec::from_text(&kernel_suite::curtain_spec(1500, 1000, true)).unwrap();
    let edition = Boxes.edition();
    let on = |side: &str| {
        let recipe =
            construct_curtain::filled(&system_recipe(&Edits::new()).unwrap(), &spec).unwrap();
        let mut cs = element("CS-1", "curtain", recipe);
        let face = hosting::side_by_role(&edition, &host_recipe, side).unwrap();
        hosting::write(&mut cs, &host.id, &face, mm(0), mm(0));
        let hosting = hosting::read(&cs).unwrap().unwrap();
        hosting::seat(&edition, &host, &host_recipe, &cs, &cs.recipe, &hosting).unwrap()
    };
    // The partition is 115 mm thick, its faces 57.5 mm either side of its line; along +x its
    // exterior (on the right) is at y = -57.5 mm.
    let (at, seated) = on("exterior");
    assert_eq!(at, Placement { x: 0, y: 0, z: 0 });
    let plan = CurtainPlan::of(&seated).unwrap();
    assert_eq!(plan.line.start(), [0, -368_000]);
    assert_eq!(plan.line.end(), [6000 * MM, -368_000]);
    assert_eq!(plan.height, 3000 * MM);
    assert_eq!(plan.grid.panels.len(), 12);
    let (_, seated) = on("interior");
    let plan = CurtainPlan::of(&seated).unwrap();
    assert_eq!(plan.line.start(), [6000 * MM, 368_000]);
    assert_eq!(plan.line.end(), [0, 368_000]);
    assert!(hosting::cuts_nothing(
        &system_recipe(&Edits::new()).unwrap()
    ));
    assert!(!hosting::cuts_nothing(&host_recipe));
}

/// The line a curtain system stands on, seated on the face `side` of `host_recipe` (a filled
/// layered wall, its joints filled or not), with the grid of [`kernel_suite::curtain_spec`] every
/// 1.4 m (so no bay of a face 6 m, 6.0575 m or 5.9425 m long is narrower than its mullions).
fn seated_line(host_recipe: &Recipe, side: &str) -> [[i64; 2]; 2] {
    let host = element("W-1", "wall", host_recipe.clone());
    let spec = CurtainSpec::from_text(&kernel_suite::curtain_spec(1400, 1000, true)).unwrap();
    let edition = Boxes.edition();
    let recipe = construct_curtain::filled(&system_recipe(&Edits::new()).unwrap(), &spec).unwrap();
    let mut cs = element("CS-1", "curtain", recipe);
    let face = hosting::side_by_role(&edition, host_recipe, side).unwrap();
    hosting::write(&mut cs, &host.id, &face, mm(0), mm(0));
    let hosting = hosting::read(&cs).unwrap().unwrap();
    let (_, seated) =
        hosting::seat(&edition, &host, host_recipe, &cs, &cs.recipe, &hosting).unwrap();
    let plan = CurtainPlan::of(&seated).unwrap();
    [plan.line.start(), plan.line.end()]
}

/// A flipped wall has its exterior on the left of its line: a system on its exterior face stands
/// on that face, run so the side away from the wall is on its right, whichever way the wall is
/// drawn; on its interior face the other way. The partition's faces are 57.5 mm (368 000 steps)
/// either side of its line.
#[test]
fn a_curtain_system_faces_out_from_a_flipped_wall_drawn_either_way() {
    let (x, y) = (6000 * MM, 368_000);
    let p = &kernel_suite::PARTITION;
    let ahead = kernel_suite::layered_wall_flipped([0, 0], [6000, 0], 3000, p);
    assert_eq!(seated_line(&ahead, "exterior"), [[x, y], [0, y]]);
    assert_eq!(seated_line(&ahead, "interior"), [[0, -y], [x, -y]]);
    let back = kernel_suite::layered_wall_flipped([6000, 0], [0, 0], 3000, p);
    assert_eq!(seated_line(&back, "exterior"), [[0, -y], [x, -y]]);
    assert_eq!(seated_line(&back, "interior"), [[x, y], [0, y]]);
    // Not flipped, drawn backwards: the exterior on the right of its line again.
    let plain_back = kernel_suite::layered_wall([6000, 0], [0, 0], 3000, p);
    assert_eq!(seated_line(&plain_back, "exterior"), [[x, y], [0, y]]);
    assert_eq!(seated_line(&plain_back, "interior"), [[0, -y], [x, -y]]);
}

/// At an L-corner the wall's faces are as its joint shapes them: a system on the outer face runs
/// to the corner of the two walls' outer faces, one on the inner face stops where the inner faces
/// meet, as the wall's own body does.
#[test]
fn a_curtain_system_runs_to_its_hosts_faces_as_joined() {
    let partition = &kernel_suite::PARTITION;
    let along = kernel_suite::layered_wall([0, 0], [6000, 0], 3000, partition);
    let up = kernel_suite::layered_wall([6000, 0], [6000, 4000], 3000, partition);
    let joined = construct_regen::joins::among(&[("A", &along), ("B", &up)]);
    assert!(
        construct_regen::wall_plan::Layered::of(&joined[0])
            .unwrap()
            .joined
            .is_some()
    );
    let (x, y) = (6000 * MM, 368_000);
    // A runs along +x, B up +y from A's end: A's exterior (y = -57.5 mm) is the outer face, out
    // to x = 6057.5 mm; its interior (y = +57.5 mm) stops at x = 5942.5 mm.
    assert_eq!(seated_line(&joined[0], "exterior"), [[0, -y], [x + y, -y]]);
    assert_eq!(seated_line(&joined[0], "interior"), [[x - y, y], [0, y]]);
    // Unjoined, the bare faces.
    assert_eq!(seated_line(&along, "exterior"), [[0, -y], [x, -y]]);
}
