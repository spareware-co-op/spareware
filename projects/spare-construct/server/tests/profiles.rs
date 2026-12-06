//! A model's profiles as the service lists them for the page's profile editor (job 14.1d,
//! `src/profiles.rs`): the kinds with their sizes and the document's profiles, read behind the
//! same access as the model; and the route the page asks, served behind sign-in and answering a
//! signed-in person the listing.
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

/// `profile.create`'s arguments: a tee 60 mm by 120 mm.
fn tee() -> Value {
    json!({ "profile": "PF-tee", "name": "Tee 60", "shape": { "shape": "tee", "width": "60 mm",
            "depth": "120 mm", "flange": "10 mm", "web": "8 mm" } })
}

/// A seeded model has no profiles, and is listed the kinds there are; a profile made through the
/// log is listed with its shape as the commands take it, and one changed is listed as changed.
/// The listing is read behind the model's access: a person of another company is refused.
#[tokio::test(flavor = "multi_thread")]
async fn a_models_profiles_are_listed_behind_its_access() {
    let s = seeded().await;
    let (anna, project, model) = (i("anna"), i("example-1"), i("arch-model"));
    let empty = s.profiles(&anna, &project, &model).await.unwrap();
    assert_eq!(empty.profiles.len(), 0);
    let kinds: Vec<&str> = empty.kinds.iter().map(|kind| kind.shape).collect();
    assert_eq!(
        kinds,
        [
            "rectangle",
            "circle",
            "angle",
            "tee",
            "i",
            "box",
            "own",
            "corner-angle",
            "corner-v",
            "corner-trapezoid",
            "corner-round"
        ]
    );

    s.edit(&anna, &project, &model, "profile.create", tee())
        .await
        .unwrap();
    let listed = s.profiles(&anna, &project, &model).await.unwrap();
    assert_eq!(listed.profiles.len(), 1);
    let profile = &listed.profiles[0];
    assert_eq!(
        (profile.id.as_str(), profile.name.as_str()),
        ("PF-tee", "Tee 60")
    );
    assert_eq!(profile.refusal, None);
    let read = profile.read.as_ref().unwrap();
    assert_eq!(read.shape, tee()["shape"]);
    assert_eq!(
        (read.width.as_str(), read.depth.as_str()),
        ("60 mm", "120 mm")
    );
    assert!(!read.corner);
    assert_eq!(read.outline.len(), 1);

    let deeper = json!({ "profile": "PF-tee", "shape": { "shape": "tee", "width": "60 mm",
                         "depth": "200 mm", "flange": "10 mm", "web": "8 mm" } });
    s.edit(&anna, &project, &model, "profile.change", deeper)
        .await
        .unwrap();
    let changed = s.profiles(&anna, &project, &model).await.unwrap();
    assert_eq!(changed.profiles[0].read.as_ref().unwrap().depth, "200 mm");

    assert!(matches!(
        s.profiles(&i("dan"), &project, &model).await,
        Err(Refusal::Refused(_))
    ));
    let typed = s
        .profile_length(&anna, &project, &model, "0.1 m")
        .await
        .unwrap();
    assert_eq!((typed.length.as_str(), typed.steps), ("100 mm", 640_000));
    assert!(matches!(
        s.profile_length(&anna, &project, &model, "a long way")
            .await,
        Err(Refusal::Bad(_))
    ));
    assert!(matches!(
        s.profile_length(&i("dan"), &project, &model, "0.1 m").await,
        Err(Refusal::Refused(_))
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
/// cookie it answers the model's profiles as the service lists them. On the local store, which
/// needs no store cluster; her session is the row a sign-in leaves (the accounts service's: who
/// and until when, under the hash of the cookie), written here because signing in itself needs an
/// identity provider.
#[tokio::test(flavor = "multi_thread")]
async fn the_profiles_route_is_served_behind_sign_in() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("store");
    let settings = Cli::try_parse_from(["spare-server", "--local-store", file.to_str().unwrap()])
        .unwrap()
        .settings;
    let (store, files) = Store::open(&settings).await.unwrap();
    let service = support::build(&store, &files, construct_regen::geometry());
    seed(&store, &service).await.unwrap();
    let (anna, project, model) = (i("anna"), i("example-1"), i("arch-model"));
    service
        .edit(&anna, &project, &model, "profile.create", tee())
        .await
        .unwrap();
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
    let of_model = format!("http://{at}/api/projects/example-1/models/arch-model");
    let profiles = reqwest::get(format!("{of_model}/profiles")).await.unwrap();
    assert_eq!(profiles.status(), StatusCode::UNAUTHORIZED);
    let other = reqwest::get(format!("{of_model}/profiles/nothing"))
        .await
        .unwrap();
    assert_eq!(other.status(), StatusCode::NOT_FOUND);
    let signed_in = reqwest::Client::new()
        .get(format!("{of_model}/profiles"))
        .header("cookie", format!("spare_session={token}"))
        .send()
        .await
        .unwrap();
    assert_eq!(signed_in.status(), StatusCode::OK);
    let listed: Value = serde_json::from_str(&signed_in.text().await.unwrap()).unwrap();
    assert_eq!(listed["kinds"][0]["shape"], "rectangle");
    assert_eq!(
        listed["kinds"][0]["sizes"],
        json!([{ "name": "width", "holds": "length" }, { "name": "depth", "holds": "length" }])
    );
    assert_eq!(listed["least"], "1 mm");
    assert_eq!(listed["most"], "2000 mm");
    assert_eq!(listed["most_corners"], 256);
    assert_eq!(listed["profiles"].as_array().map(Vec::len), Some(1));
    assert_eq!(listed["profiles"][0]["id"], "PF-tee");
    assert_eq!(listed["profiles"][0]["name"], "Tee 60");
    assert_eq!(listed["profiles"][0]["shape"], tee()["shape"]);
    assert_eq!(listed["profiles"][0]["width"], "60 mm");
    assert_eq!(listed["profiles"][0]["refusal"], Value::Null);

    // A length typed for a profile, read as the commands read a size: behind sign-in, its spelling
    // and steps, or the reader's words.
    let length = |typed: &str| format!("{of_model}/profiles/length?typed={typed}");
    let unsigned = reqwest::get(length("0.1%20m")).await.unwrap();
    assert_eq!(unsigned.status(), StatusCode::UNAUTHORIZED);
    let asked = |typed: &str| {
        reqwest::Client::new()
            .get(length(typed))
            .header("cookie", format!("spare_session={token}"))
            .send()
    };
    let read = asked("0.1%20m").await.unwrap();
    assert_eq!(read.status(), StatusCode::OK);
    let read: Value = serde_json::from_str(&read.text().await.unwrap()).unwrap();
    assert_eq!(read, json!({ "length": "100 mm", "steps": 640_000 }));
    let refused = asked("a%20long%20way").await.unwrap();
    assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
    let refused: Value = serde_json::from_str(&refused.text().await.unwrap()).unwrap();
    assert_eq!(
        refused["error"],
        construct_api::cloud::profiles::read_length("a long way").unwrap_err()
    );
}
