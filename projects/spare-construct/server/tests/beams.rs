//! The beams' read-only view over HTTP (job 18.1): the route the page's Beam tool asks, served
//! behind sign-in and answering a signed-in person the model's beam types and beams as the service
//! lists them (`Service::beams`, tested in service.rs).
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
use kit_store::{Kv, Place, Txn, to_row};
use reqwest::StatusCode;
use serde_json::{Value, json};
use spare_server::http::{App, routes};
use spare_server::seed::seed;
use spare_server::settings::Settings;
use spare_server::store::Store;
use std::sync::Arc;

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

/// The route is the server's own and behind sign-in, as every API route is: asked with no session
/// it answers 401, where a path the server does not serve answers 404; asked with Anna's session
/// cookie it answers the three default beam types and a beam she placed between two points on
/// level 1. On the local store, which needs no store cluster; her session is the row a sign-in
/// leaves (the accounts service's: who and until when, under the hash of the cookie), written here
/// because signing in itself needs an identity provider.
#[tokio::test(flavor = "multi_thread")]
async fn the_beams_route_is_served_behind_sign_in() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("store");
    let settings = Cli::try_parse_from(["spare-server", "--local-store", file.to_str().unwrap()])
        .unwrap()
        .settings;
    let (store, files) = Store::open(&settings).await.unwrap();
    let service = support::build(&store, &files, construct_regen::geometry());
    seed(&store, &service).await.unwrap();
    let (anna, project, model) = (i("anna"), i("example-1"), i("arch-model"));
    let place = json!({ "element": "BX-1", "type": "beam-concrete-300x600", "level": "1",
                        "offset": "3 m", "start": ["70 m", "0"], "end": ["76 m", "0"] });
    for (cmd, args) in [("beam.defaults", json!({})), ("beam.place", place)] {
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
    let model = format!("http://{at}/api/projects/example-1/models/arch-model");
    let beams = reqwest::get(format!("{model}/beams")).await.unwrap();
    assert_eq!(beams.status(), StatusCode::UNAUTHORIZED);
    let other = reqwest::get(format!("{model}/nothing")).await.unwrap();
    assert_eq!(other.status(), StatusCode::NOT_FOUND);
    let signed_in = reqwest::Client::new()
        .get(format!("{model}/beams"))
        .header("cookie", format!("spare_session={token}"))
        .send()
        .await
        .unwrap();
    assert_eq!(signed_in.status(), StatusCode::OK);
    let listed: Value = serde_json::from_str(&signed_in.text().await.unwrap()).unwrap();
    assert_eq!(listed["types"].as_array().map(Vec::len), Some(3));
    assert_eq!(listed["beams"].as_array().map(Vec::len), Some(1));
    assert_eq!(listed["beams"][0]["id"], "BX-1");
    assert_eq!(listed["beams"][0]["type"], "beam-concrete-300x600");
}

/// The server's settings, read from a command line as the program reads its own.
#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    settings: Settings,
}
