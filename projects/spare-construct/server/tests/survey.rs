//! The survey read as the service answers it and as the page asks it (job 14.16, `src/survey.rs`):
//! a file's kept groups placed through the document's survey point as it is now, read behind the
//! same access as the model, a choice that cannot be followed refused in words; and the route the
//! page posts a file to, served behind sign-in, taking a file larger than the server's other
//! requests.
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

use axum::body::Bytes;
use clap::Parser;
use construct_api::cloud::survey::Choices;
use kit_core::Id;
use kit_store::memory::{Memory, MemoryFiles};
use kit_store::{Kv, Place, Txn, to_row};
use reqwest::StatusCode;
use serde_json::{Map, Value, json};
use spare_server::http::{App, routes};
use spare_server::seed::seed;
use spare_server::service::{Refusal, Service};
use spare_server::settings::Settings;
use spare_server::store::Store;
use std::fmt::Write as _;
use std::sync::Arc;

/// Grid steps in a metre.
const M: i64 = 6_400_000;

/// North, east and elevation in metres.
const CSV: &str = "N,E,Z\n100,200,10\n110,200,11\n";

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

/// The choices `pairs` name, as the page sends them.
fn choices(pairs: &[(&str, &str)]) -> Choices {
    let map: Map<String, Value> = pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), Value::String((*value).to_owned())))
        .collect();
    serde_json::from_value(Value::Object(map)).unwrap()
}

const KEPT: [(&str, &str); 5] = [
    ("east", "2"),
    ("north", "1"),
    ("elevation", "3"),
    ("unit", "m"),
    ("keep", "0"),
];

/// The points land at their east along x and their north along y from the survey point; set to
/// read north 100 m and east 200 m at 1 m, 2 m in plan, the same file's points land round there,
/// read again as the document is now. Read behind the model's access; a unit that is not one is
/// refused in words.
#[tokio::test(flavor = "multi_thread")]
async fn a_survey_is_placed_through_the_documents_survey_point() {
    let s = seeded().await;
    let (anna, project, model) = (i("anna"), i("example-1"), i("arch-model"));
    let file = || Bytes::from_static(CSV.as_bytes());
    let read = s
        .survey(&anna, &project, &model, file(), choices(&KEPT))
        .await
        .unwrap();
    assert_eq!(read.kind, "columns");
    assert!(!read.survey_set);
    assert_eq!(
        read.placed.unwrap().points,
        [[200 * M, 100 * M, 10 * M], [200 * M, 110 * M, 11 * M]]
    );
    s.edit(
        &anna,
        &project,
        &model,
        "spot.survey",
        json!({ "at": { "x": "1 m", "y": "2 m" }, "north": "100 m", "east": "200 m",
                "angle": "0" }),
    )
    .await
    .unwrap();
    let moved = s
        .survey(&anna, &project, &model, file(), choices(&KEPT))
        .await
        .unwrap();
    assert!(moved.survey_set);
    assert_eq!(
        moved.placed.unwrap().points,
        [[M, 2 * M, 10 * M], [M, 12 * M, 11 * M]]
    );

    assert!(matches!(
        s.survey(&i("dan"), &project, &model, file(), choices(&KEPT))
            .await,
        Err(Refusal::Refused(_))
    ));
    let yards = s
        .survey(
            &anna,
            &project,
            &model,
            file(),
            choices(&[("unit", "yards")]),
        )
        .await;
    assert!(
        matches!(&yards, Err(Refusal::Bad(words))
            if words == "There is no unit yards for the lengths: name mm, cm, m, km, in, ft, usft or mi."),
        "{yards:?}"
    );
}

/// The server's settings, read from a command line as the program reads its own.
#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    settings: Settings,
}

/// The route is the server's own and behind sign-in: posted with no session it answers 401; with
/// Anna's session cookie it answers what the file holds as the service reads it, the choices in
/// the query, and a refusal as 400 with the words. A file of over 3 MB, beyond the 2 MB the
/// server's other requests may carry, is read. On the local store, as the spots route's test.
#[tokio::test(flavor = "multi_thread")]
async fn the_survey_route_is_served_behind_sign_in() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("store");
    let settings = Cli::try_parse_from(["spare-server", "--local-store", file.to_str().unwrap()])
        .unwrap()
        .settings;
    let (store, files) = Store::open(&settings).await.unwrap();
    let service = support::build(&store, &files, construct_regen::geometry());
    seed(&store, &service).await.unwrap();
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
    let url = format!("http://{at}/api/projects/example-1/models/arch-model/survey");
    let client = reqwest::Client::new();
    let post = |query: &'static str, body: Vec<u8>, signed_in: bool| {
        let mut ask = client.post(format!("{url}{query}")).body(body);
        if signed_in {
            ask = ask.header("cookie", format!("spare_session={token}"));
        }
        ask.send()
    };
    let unsigned = post("", CSV.into(), false).await.unwrap();
    assert_eq!(unsigned.status(), StatusCode::UNAUTHORIZED);

    let query = "?east=2&north=1&elevation=3&unit=m&keep=0";
    let read = post(query, CSV.into(), true).await.unwrap();
    assert_eq!(read.status(), StatusCode::OK);
    let read: Value = serde_json::from_str(&read.text().await.unwrap()).unwrap();
    assert_eq!(read["kind"], "columns");
    assert_eq!(
        read["groups"],
        json!([{ "name": "Points", "points": 2, "lines": 0 }])
    );
    assert_eq!(
        read["placed"]["points"],
        json!([[200 * M, 100 * M, 10 * M], [200 * M, 110 * M, 11 * M]])
    );

    let refused = post("?unit=yards", CSV.into(), true).await.unwrap();
    assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
    let refused: Value = serde_json::from_str(&refused.text().await.unwrap()).unwrap();
    assert_eq!(
        refused["error"],
        "There is no unit yards for the lengths: name mm, cm, m, km, in, ft, usft or mi."
    );

    let mut big = String::from("N,E,Z\n");
    for n in 0..210_000 {
        writeln!(big, "{}.000,{}.000,0.000", n / 700, n % 700).unwrap();
    }
    assert!(big.len() > 3_000_000);
    let read = post("?east=2&north=1&elevation=3&unit=m", big.into(), true)
        .await
        .unwrap();
    assert_eq!(read.status(), StatusCode::OK);
    let read: Value = serde_json::from_str(&read.text().await.unwrap()).unwrap();
    assert_eq!(read["groups"][0]["points"], 210_000);
}
