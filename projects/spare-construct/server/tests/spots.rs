//! The spots of a view as the service lists them (job 14.12, `src/spots.rs`): each spot with what
//! it reads worked out from its host as it is now, read behind the same access as the model; a
//! view that is not there is not found; and the route the page asks, served behind sign-in and
//! answering a signed-in person the listing.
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

use clap::Parser;
use kit_core::Id;
use kit_store::memory::{Memory, MemoryFiles};
use kit_store::{Kv, Place, Txn, to_row};
use reqwest::StatusCode;
use serde_json::{Value, json};
use spare_server::http::{App, routes};
use spare_server::seed::seed;
use spare_server::service::{Refusal, Service};
use spare_server::settings::Settings;
use spare_server::store::Store;
use std::sync::Arc;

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

/// The server's settings, read from a command line as the program reads its own.
#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    settings: Settings,
}

/// The route is the server's own and behind sign-in, as every API route is: asked with no session
/// it answers 401, where a path the server does not serve answers 404; asked with Anna's session
/// cookie it answers her view's spots as the service lists them, a spot elevation on the spot
/// deck's floor reading +30000 mm. On the local store, which needs no store cluster; her session
/// is the row a sign-in leaves (the accounts service's: who and until when, under the hash of the
/// cookie), written here because signing in itself needs an identity provider.
#[tokio::test(flavor = "multi_thread")]
async fn the_spots_route_is_served_behind_sign_in() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("store");
    let settings = Cli::try_parse_from(["spare-server", "--local-store", file.to_str().unwrap()])
        .unwrap()
        .settings;
    let (store, files) = Store::open(&settings).await.unwrap();
    let service = support::build(&store, &files, construct_regen::geometry());
    seed(&store, &service).await.unwrap();
    let (anna, project, model) = (i("anna"), i("example-1"), i("arch-model"));
    let outer = [
        corner("a", 2000, 2000),
        corner("b", 6000, 2000),
        corner("c", 6000, 5000),
        corner("d", 2000, 5000),
    ];
    let edits = [
        (
            "level.create",
            json!({ "level": "SL-L", "name": "Spot deck", "elevation": "30000 mm" }),
        ),
        (
            "view.create",
            json!({ "view": "VP-sl", "kind": "floor_plan", "name": "Spot deck plan",
                    "level": "SL-L" }),
        ),
        ("floor.defaults", json!({})),
        (
            "floor.create",
            json!({ "element": "F-sl", "type": "floor-concrete-200", "level": "SL-L",
                    "boundary": { "outer": outer } }),
        ),
        (
            "spot.create",
            json!({ "spot": "SE-1", "kind": "elevation", "view": "VP-sl", "host": "F-sl",
                    "at": { "x": "4000", "y": "3500" } }),
        ),
    ];
    for (cmd, args) in edits {
        service
            .edit(&anna, &project, &model, cmd, args)
            .await
            .unwrap();
    }
    let token = "a-session-of-annas";
    let session = Place::Session(i(&kit_ops::sha256_hex(token.as_bytes())));
    let row = json!({ "person": "anna", "until_ms": u64::MAX });
    let mut txn = store.begin().await.unwrap();
    txn.put(session.key(), to_row(&row).unwrap()).await.unwrap();
    txn.commit().await.unwrap();

    let app = Arc::new(App { service, settings });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, routes(app)).await });
    let view = format!("http://{at}/api/projects/example-1/models/arch-model/views/VP-sl");
    let spots = reqwest::get(format!("{view}/spots")).await.unwrap();
    assert_eq!(spots.status(), StatusCode::UNAUTHORIZED);
    let other = reqwest::get(format!("{view}/nothing")).await.unwrap();
    assert_eq!(other.status(), StatusCode::NOT_FOUND);
    let signed_in = reqwest::Client::new()
        .get(format!("{view}/spots"))
        .header("cookie", format!("spare_session={token}"))
        .send()
        .await
        .unwrap();
    assert_eq!(signed_in.status(), StatusCode::OK);
    let listed: Value = serde_json::from_str(&signed_in.text().await.unwrap()).unwrap();
    assert_eq!(listed["view"], "VP-sl");
    assert_eq!(listed["view_name"], "Spot deck plan");
    assert_eq!(listed["spots"].as_array().map(Vec::len), Some(1));
    assert_eq!(listed["spots"][0]["id"], "SE-1");
    assert_eq!(listed["spots"][0]["text"], json!(["+30000 mm"]));
    assert_eq!(listed["spots"][0]["height"], "length:q0:192000000");
}
