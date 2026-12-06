//! Select all instances in the model (plan job 25.1): the route the page asks for the elements of
//! one kind and one type on every level, `/kind/{kind}/type/{type}`, served behind sign-in and
//! answering a signed-in person what the service lists. What the listing holds is tests/service.rs's
//! (`the_elements_of_a_kind_and_a_type_are_listed_on_every_level`).
// The server denies these outside tests (Cargo.toml); tests may use them, as service.rs does.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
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

/// The server's settings, read from a command line as the program reads its own.
#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    settings: Settings,
}

/// The IDs a listing holds, from the route's answer.
fn ids(answer: &Value) -> Vec<String> {
    answer["pieces"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect()
}

/// Asked with no session the route answers 401, as every API route does; asked with Ben's session
/// cookie it answers the seed's outside walls, every one the service lists for that kind and type
/// (on both levels), and for a type nothing has, none. On the local store, which needs no store
/// cluster; Ben's session is the row a sign-in leaves (who and until when, under the hash of the
/// cookie), written here because signing in itself needs an identity provider.
#[tokio::test(flavor = "multi_thread")]
async fn the_instances_route_is_served_behind_sign_in() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("store");
    let settings = Cli::try_parse_from(["spare-server", "--local-store", file.to_str().unwrap()])
        .unwrap()
        .settings;
    let (store, files) = Store::open(&settings).await.unwrap();
    let service = support::build(&store, &files, construct_regen::geometry());
    seed(&store, &service).await.unwrap();
    let (ben, project, model) = (i("ben"), i("example-1"), i("arch-model"));
    let outside = "wall-brick-veneer-90";
    let listed = service
        .instances(&ben, &project, &model, &i("wall"), &i(outside))
        .await
        .unwrap();
    let mut want: Vec<String> = listed.pieces.keys().cloned().collect();
    want.sort();
    assert!(want.len() > 1, "the seed has outside walls: {want:?}");

    let token = "a-session-of-bens";
    let session = Place::Session(i(&kit_ops::sha256_hex(token.as_bytes())));
    let row = json!({ "person": "ben", "until_ms": u64::MAX });
    let mut txn = store.begin().await.unwrap();
    txn.put(session.key(), to_row(&row).unwrap()).await.unwrap();
    txn.commit().await.unwrap();

    let app = Arc::new(App { service, settings });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, routes(app)).await });
    let kind = format!("http://{at}/api/projects/example-1/models/arch-model/kind/wall/type");
    let asked = reqwest::get(format!("{kind}/{outside}")).await.unwrap();
    assert_eq!(asked.status(), StatusCode::UNAUTHORIZED);
    let ask = |ty: &str| {
        reqwest::Client::new()
            .get(format!("{kind}/{ty}"))
            .header("cookie", format!("spare_session={token}"))
            .send()
    };
    let signed_in = ask(outside).await.unwrap();
    assert_eq!(signed_in.status(), StatusCode::OK);
    let answer: Value = serde_json::from_str(&signed_in.text().await.unwrap()).unwrap();
    assert_eq!(ids(&answer), want);
    let none = ask("wall-none").await.unwrap();
    assert_eq!(none.status(), StatusCode::OK);
    let answer: Value = serde_json::from_str(&none.text().await.unwrap()).unwrap();
    assert!(ids(&answer).is_empty(), "{answer}");
}
