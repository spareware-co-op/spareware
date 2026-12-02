//! Several displays in one request, for the 3D view of a whole model (piece A118): the service call
//! and the route's whole work (`answer`), in-process on the test store, on the stand-in builder and,
//! with `--features kernel`, on the kernel's too. The answer is judged against the single-display
//! route's, which A112 pinned.

// The server denies these outside tests (Cargo.toml). Tests may use them, as the other tests do.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::too_many_lines,
    reason = "tests; the rules are for the server's own code"
)]

mod support;

use axum::body::to_bytes;
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use construct_model::keys::list;
use construct_model::rows::{BuiltElement, BuiltResult};
use kit_core::Id;
use kit_store::memory::{Memory, MemoryFiles};
use kit_store::{Kv, scan_rows};
use serde_json::Value;
use spare_server::geometry::{Builder, geometry};
use spare_server::scene_displays::{MOST_DISPLAYS, answer, joined, parse_hashes};
use spare_server::seed::seed;
use spare_server::service::{Refusal, Service};
use std::collections::BTreeSet;

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

/// The builders this build can run: the stand-in always, the kernel's with its feature.
fn builders() -> Vec<Builder> {
    let mut found = vec![Builder::StandIn];
    if cfg!(feature = "kernel") {
        found.push(Builder::Kernel);
    }
    found
}

struct Stack {
    store: Memory,
    service: Service<Memory, MemoryFiles>,
}

async fn seeded(builder: Builder) -> Stack {
    let store = Memory::new();
    let files = MemoryFiles::default();
    let service = support::build(&store, &files, geometry(builder).unwrap());
    seed(&store, &service).await.unwrap();
    service.regenerate(&i("example-1")).await.unwrap();
    Stack { store, service }
}

/// Every display a model's built rows name, each once, in order.
async fn displays_of(stack: &Stack, project: &str, model: &Id) -> Vec<Id> {
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let built: Vec<BuiltElement> = scan_rows(&mut snapshot, &list::built(&i(project), model))
        .await
        .unwrap();
    built
        .into_iter()
        .filter_map(|row| match row.result {
            BuiltResult::Shape { displays, .. } => Some(displays),
            BuiltResult::Failed { .. } => None,
        })
        .flatten()
        .map(|display| display.id)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// The hashes of a request are read each once, in the order each first appears (not sorted: the
/// answer is in the order asked), and one that is not a hash, or too many, is the caller's mistake
/// in words.
#[test]
fn the_hashes_of_a_request_are_read_in_the_order_given_each_once() {
    let a = "a".repeat(64);
    let b = "b".repeat(64);
    let c = "c".repeat(64);
    assert_eq!(
        parse_hashes(&format!("{b},{a},{b},")).unwrap(),
        vec![i(&b), i(&a)],
        "b before a, as asked: a sorted answer would put a first"
    );
    assert_eq!(
        parse_hashes(&format!("{c},{b},{a},{c},{a}")).unwrap(),
        vec![i(&c), i(&b), i(&a)]
    );
    assert!(
        parse_hashes("").unwrap().is_empty(),
        "no hashes is an empty list, not a mistake"
    );
    assert!(matches!(parse_hashes("not a hash!"), Err(Refusal::Bad(_))));
    let many: Vec<String> = (0..=MOST_DISPLAYS).map(|n| format!("{n:064x}")).collect();
    assert!(matches!(
        parse_hashes(&many.join(",")),
        Err(Refusal::Bad(_))
    ));
    assert_eq!(
        parse_hashes(&many[..MOST_DISPLAYS].join(","))
            .unwrap()
            .len(),
        MOST_DISPLAYS
    );
    // A hash said again does not count again towards the most.
    let again = format!("{},{}", many[..MOST_DISPLAYS].join(","), many[0]);
    assert_eq!(parse_hashes(&again).unwrap().len(), MOST_DISPLAYS);
}

/// A batch is each display's own bytes, in the order asked (the last first here), as the single
/// route serves them, and the joined answer is one JSON object of them with none missing.
#[tokio::test(flavor = "multi_thread")]
async fn a_batch_is_the_single_routes_answers_together() {
    for builder in builders() {
        let stack = seeded(builder).await;
        let s = &stack.service;
        let (anna, project, model) = (i("anna"), i("example-1"), i("arch-model"));
        let all = displays_of(&stack, "example-1", &model).await;
        assert!(all.len() > 3, "the seed's arch model has several displays");
        let asked: Vec<Id> = all.iter().take(MOST_DISPLAYS).rev().cloned().collect();
        let batch = s
            .scene_displays(&anna, &project, &model, &asked)
            .await
            .unwrap();
        assert_eq!(batch.missing, Vec::<Id>::new(), "nothing is missing");
        assert_eq!(
            batch.found.iter().map(|(hash, _)| hash).collect::<Vec<_>>(),
            asked.iter().collect::<Vec<_>>(),
            "in the order asked"
        );
        for (hash, bytes) in &batch.found {
            let single = s
                .scene_display(&anna, &project, &model, hash)
                .await
                .unwrap();
            assert_eq!(*bytes, single, "{hash}: the same bytes as the single route");
        }
        let object: Value = serde_json::from_slice(&joined(&batch)).unwrap();
        let found = object["found"].as_object().unwrap();
        assert_eq!(found.len(), asked.len());
        assert_eq!(object["missing"], Value::Array(vec![]));
        for (hash, bytes) in &batch.found {
            let one: Value = serde_json::from_slice(bytes).unwrap();
            assert_eq!(found[hash.as_str()], one, "{hash}: under its own hash");
        }
    }
}

/// One hash no built row of the model names (never stored, another model's, another project's)
/// is missing, by itself: the others of its batch are found, in either order.
#[tokio::test(flavor = "multi_thread")]
async fn one_hash_the_model_does_not_name_is_missing_and_the_rest_are_found() {
    for builder in builders() {
        let stack = seeded(builder).await;
        stack
            .service
            .regenerate(&i("example-1-bridged"))
            .await
            .unwrap();
        let s = &stack.service;
        let (anna, project) = (i("anna"), i("example-1"));
        let (arch_model, interiors) = (i("arch-model"), i("interiors-model"));
        let arch = displays_of(&stack, "example-1", &arch_model).await;
        let only_interiors: Vec<Id> = displays_of(&stack, "example-1", &interiors)
            .await
            .into_iter()
            .filter(|hash| !arch.contains(hash))
            .collect();
        assert!(
            !only_interiors.is_empty(),
            "the seed has a display the interiors model alone uses"
        );
        let other_project: Vec<Id> =
            displays_of(&stack, "example-1-bridged", &i("structure-model"))
                .await
                .into_iter()
                .filter(|hash| !arch.contains(hash))
                .collect();
        assert!(
            !other_project.is_empty(),
            "the seed's other project has a display this one lacks"
        );
        let unknown = i(&"0".repeat(64));
        for stranger in [unknown, only_interiors[0].clone(), other_project[0].clone()] {
            let mut asked = vec![arch[0].clone(), stranger.clone(), arch[1].clone()];
            for _ in 0..2 {
                let got = s
                    .scene_displays(&anna, &project, &arch_model, &asked)
                    .await
                    .unwrap();
                assert_eq!(got.missing, vec![stranger.clone()], "{stranger}");
                let found: Vec<&Id> = got.found.iter().map(|(hash, _)| hash).collect();
                let kept: Vec<&Id> = asked.iter().filter(|hash| **hash != stranger).collect();
                assert_eq!(found, kept, "the others, in the order asked");
                asked.reverse();
            }
        }
        // The model that holds it serves it.
        let got = s
            .scene_displays(&anna, &project, &interiors, &only_interiors[..1])
            .await
            .unwrap();
        assert!(got.missing.is_empty() && got.found.len() == 1);
    }
}

/// What the route answers: 400 for 65 hashes and for a word that is not a hash; 200 with the
/// stranger (another project's hash) in `missing` and not kept; 200 with all found, kept for ever;
/// 403 for a person off the team.
#[tokio::test(flavor = "multi_thread")]
async fn the_route_answers_each_case_with_its_status() {
    for builder in builders() {
        let stack = seeded(builder).await;
        stack
            .service
            .regenerate(&i("example-1-bridged"))
            .await
            .unwrap();
        let s = &stack.service;
        let (anna, project, model) = (i("anna"), i("example-1"), i("arch-model"));
        let arch = displays_of(&stack, "example-1", &model).await;
        let foreign = displays_of(&stack, "example-1-bridged", &i("structure-model"))
            .await
            .into_iter()
            .find(|hash| !arch.contains(hash))
            .unwrap();
        let ask = |person: &Id, text: String| {
            let (project, model) = (project.clone(), model.clone());
            let person = person.clone();
            async move {
                let response = match answer(s, &person, &project, &model, &text).await {
                    Ok(response) => response,
                    Err(error) => error.into_response(),
                };
                let status = response.status();
                let cache = response
                    .headers()
                    .get(header::CACHE_CONTROL)
                    .map(|value| value.to_str().unwrap().to_owned());
                let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
                (status, cache, body)
            }
        };

        let sixty_five: Vec<String> = (0..=MOST_DISPLAYS).map(|n| format!("{n:064x}")).collect();
        let (status, _, _) = ask(&anna, sixty_five.join(",")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "65 hashes");
        let (status, _, _) = ask(&anna, "not a hash!".to_owned()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "not a hash");

        let (status, cache, body) = ask(&anna, format!("{},{}", arch[0], foreign)).await;
        assert_eq!(
            status,
            StatusCode::OK,
            "another project's hash is not a refusal"
        );
        let object: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(object["missing"], serde_json::json!([foreign.as_str()]));
        assert!(object["found"].get(arch[0].as_str()).is_some());
        assert!(
            !cache.unwrap().contains("immutable"),
            "an answer with something missing is not kept for ever"
        );

        let (status, cache, body) = ask(
            &anna,
            arch[..3]
                .iter()
                .map(Id::as_str)
                .collect::<Vec<_>>()
                .join(","),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert!(
            cache.unwrap().contains("immutable"),
            "a whole answer is kept"
        );
        let object: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(object["found"].as_object().unwrap().len(), 3);

        let (status, _, _) = ask(&i("dan"), arch[0].to_string()).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "off the team");
    }
}

/// A person off the team is refused, as the single route refuses them.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_off_the_team_reaches_the_batch_route() {
    let stack = seeded(Builder::StandIn).await;
    let s = &stack.service;
    let (project, model) = (i("example-1"), i("arch-model"));
    let shown = displays_of(&stack, "example-1", &model).await;
    for person in ["dan", "nobody"] {
        let answer = s
            .scene_displays(&i(person), &project, &model, &shown[..1])
            .await;
        assert!(
            matches!(answer, Err(Refusal::Refused(_))),
            "{person}: {answer:?}"
        );
    }
}
