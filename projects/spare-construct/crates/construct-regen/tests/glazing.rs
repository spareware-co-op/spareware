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
    // The stand-in draws every panel and mullion as a part of the roof.
    let built = construct_regen::geometry().build(&filled).unwrap();
    assert_eq!(built.displays[0].parts.len(), 55);
    assert_eq!(built.displays[0].parts[0].function, "panel.glazed");
    assert_eq!(built.displays[0].parts[0].material, "glass-plate");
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

/// A hip roof's four faces each take the grid (the ends are triangles); a roof turned off the
/// plan's axes is refused in construct-curtain's words; a type of layers is no glazing.
#[test]
fn a_hip_roof_glazes_and_a_turned_roof_is_refused_in_words() {
    let hip = roof(
        &[[0, 0], [8000, 0], [8000, 6000], [0, 6000]],
        &json!({
            "o0": { "pitch": "slope:3/4" }, "o1": { "pitch": "slope:3/4" },
            "o2": { "pitch": "slope:3/4" }, "o3": { "pitch": "slope:3/4" },
        }),
    );
    let ty = glazing_type();
    let filled = glazing::filled(&roof_recipe(&hip), &ty).unwrap();
    let plan = RoofPlan::of(&filled).unwrap();
    assert_eq!(plan.slopes.len(), 4);
    // Each face has its eaves and hip borders: two hips and an eaves on each end, the long slopes
    // a ridge too.
    let built = construct_regen::geometry().build(&filled).unwrap();
    assert!(built.displays[0].parts.len() > 30);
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
