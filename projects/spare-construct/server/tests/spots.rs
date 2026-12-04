//! The spots of a view as the service lists them (job 14.12, `src/spots.rs`): each spot with what
//! it reads worked out from its host as it is now, read behind the same access as the model; a
//! view that is not there is not found.
// The server denies these outside tests (Cargo.toml); tests may use them, as service.rs does.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "tests; the rules are for the server's own code"
)]

mod support;

use kit_core::Id;
use kit_store::memory::{Memory, MemoryFiles};
use serde_json::{Value, json};
use spare_server::seed::seed;
use spare_server::service::{Refusal, Service};

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

async fn seeded() -> Service<Memory, MemoryFiles> {
    let store = Memory::new();
    let files = MemoryFiles::default();
    let service = support::build(&store, &files, construct_regen::geometry());
    seed(&store, &service).await.unwrap();
    service
}

fn corner(id: &str, x: i64, y: i64) -> Value {
    json!({ "id": id, "at": [x.to_string(), y.to_string()] })
}

/// A level of its own 30 m up, its plan, and a floor on it from 2 m to 6 m along x and 2 m to 5 m
/// along y: a spot elevation on it reads the floor's top, +30000 mm, from the project datum; the
/// level raised 500 mm, the same spot reads +30500 mm, worked out again.
#[tokio::test(flavor = "multi_thread")]
async fn a_views_spots_are_listed_with_what_each_reads_now() {
    let s = seeded().await;
    let (anna, project, model) = (i("anna"), i("example-1"), i("arch-model"));
    let edit = |cmd: &'static str, args: Value| {
        let (anna, project, model) = (anna.clone(), project.clone(), model.clone());
        let s = &s;
        async move { s.edit(&anna, &project, &model, cmd, args).await }
    };
    edit(
        "level.create",
        json!({ "level": "SL-L", "name": "Spot deck", "elevation": "30000 mm" }),
    )
    .await
    .unwrap();
    edit(
        "view.create",
        json!({ "view": "VP-sl", "kind": "floor_plan", "name": "Spot deck plan",
                "level": "SL-L" }),
    )
    .await
    .unwrap();
    let empty = s.spots(&anna, &project, &model, &i("VP-sl")).await.unwrap();
    assert_eq!(empty.view, "VP-sl");
    assert_eq!(empty.view_name, "Spot deck plan");
    assert_eq!(empty.view_kind, "floor_plan");
    assert_eq!(empty.refusal, None);
    assert_eq!(empty.spots.len(), 0);
    assert!(!empty.survey.set);

    edit("floor.defaults", json!({})).await.unwrap();
    let outer = [
        corner("a", 2000, 2000),
        corner("b", 6000, 2000),
        corner("c", 6000, 5000),
        corner("d", 2000, 5000),
    ];
    edit(
        "floor.create",
        json!({ "element": "F-sl", "type": "floor-concrete-200", "level": "SL-L",
                "boundary": { "outer": outer } }),
    )
    .await
    .unwrap();
    edit(
        "spot.create",
        json!({ "spot": "SE-1", "kind": "elevation", "view": "VP-sl", "host": "F-sl",
                "at": { "x": "4000", "y": "3500" } }),
    )
    .await
    .unwrap();
    let listed = s.spots(&anna, &project, &model, &i("VP-sl")).await.unwrap();
    assert_eq!(listed.spots.len(), 1);
    let spot = &listed.spots[0];
    assert_eq!(
        (spot.id.as_str(), spot.kind.as_str(), spot.host.as_str()),
        ("SE-1", "elevation", "F-sl")
    );
    assert_eq!(spot.level, None);
    assert_eq!(spot.text, ["+30000 mm"]);
    // 30000 mm in steps of 1/6400 mm.
    assert_eq!(spot.height.as_deref(), Some("length:q0:192000000"));
    assert!(spot.exact);
    assert_eq!(spot.warnings.len(), 0);

    // Its level raised, the floor goes with it: nothing of the spot is written, and it reads the
    // new top.
    edit(
        "level.elevation",
        json!({ "level": "SL-L", "elevation": "30500 mm" }),
    )
    .await
    .unwrap();
    let raised = s.spots(&anna, &project, &model, &i("VP-sl")).await.unwrap();
    assert_eq!(raised.spots[0].text, ["+30500 mm"]);

    // Read behind the model's access, and only for a view that is there.
    assert!(matches!(
        s.spots(&i("dan"), &project, &model, &i("VP-sl")).await,
        Err(Refusal::Refused(_))
    ));
    assert!(matches!(
        s.spots(&anna, &project, &model, &i("VP-9")).await,
        Err(Refusal::NotFound)
    ));
}
