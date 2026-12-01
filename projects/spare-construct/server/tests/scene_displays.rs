//! Several displays in one request, for the 3D view of a whole model (piece A118): the service call,
//! in-process on the test store, on the stand-in builder and, with `--features kernel`, on the
//! kernel's too. The answer is judged against the single-display route's, which A112 pinned.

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

use construct_model::keys::list;
use construct_model::rows::{BuiltElement, BuiltResult};
use kit_core::Id;
use kit_store::memory::{Memory, MemoryFiles};
use kit_store::{Kv, scan_rows};
use serde_json::Value;
use spare_server::geometry::{Builder, geometry};
use spare_server::scene_displays::{MOST_DISPLAYS, joined, parse_hashes};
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
async fn displays_of(stack: &Stack, model: &Id) -> Vec<Id> {
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let built: Vec<BuiltElement> = scan_rows(&mut snapshot, &list::built(&i("example-1"), model))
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

/// The hashes of a request are read in order, each once; one that is not a hash, or too many, is
/// the caller's mistake in words.
#[test]
fn the_hashes_of_a_request_are_read_in_order_each_once() {
    let a = "a".repeat(64);
    let b = "b".repeat(64);
    let got = parse_hashes(&format!("{b},{a},{b},")).unwrap();
    assert_eq!(got, vec![i(&a), i(&b)]);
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
    assert!(parse_hashes(&many[..MOST_DISPLAYS].join(",")).is_ok());
}

/// A batch is each display's own bytes, in the order asked, as the single route serves them, and
/// the joined answer is one JSON object of them.
#[tokio::test(flavor = "multi_thread")]
async fn a_batch_is_the_single_routes_answers_together() {
    for builder in builders() {
        let stack = seeded(builder).await;
        let s = &stack.service;
        let (anna, project, model) = (i("anna"), i("example-1"), i("arch-model"));
        let all = displays_of(&stack, &model).await;
        assert!(all.len() > 3, "the seed's arch model has several displays");
        let asked: Vec<Id> = all.iter().take(MOST_DISPLAYS).cloned().collect();
        let batch = s
            .scene_displays(&anna, &project, &model, &asked)
            .await
            .unwrap();
        assert_eq!(
            batch.iter().map(|(hash, _)| hash).collect::<Vec<_>>(),
            asked.iter().collect::<Vec<_>>(),
            "in the order asked"
        );
        for (hash, bytes) in &batch {
            let single = s
                .scene_display(&anna, &project, &model, hash)
                .await
                .unwrap();
            assert_eq!(*bytes, single, "{hash}: the same bytes as the single route");
        }
        let object: Value = serde_json::from_slice(&joined(&batch)).unwrap();
        let object = object.as_object().unwrap();
        assert_eq!(object.len(), asked.len());
        for (hash, bytes) in &batch {
            let one: Value = serde_json::from_slice(bytes).unwrap();
            assert_eq!(object[hash.as_str()], one, "{hash}: under its own hash");
        }
        assert_eq!(joined(&[]), b"{}");
    }
}

/// One hash no built row of the model names (never stored, or another model's) is not found for
/// the whole request, and the others are not given either.
#[tokio::test(flavor = "multi_thread")]
async fn one_hash_the_model_does_not_name_refuses_the_whole_request() {
    for builder in builders() {
        let stack = seeded(builder).await;
        let s = &stack.service;
        let (anna, project) = (i("anna"), i("example-1"));
        let (arch_model, interiors) = (i("arch-model"), i("interiors-model"));
        let arch = displays_of(&stack, &arch_model).await;
        let only_interiors: Vec<Id> = displays_of(&stack, &interiors)
            .await
            .into_iter()
            .filter(|hash| !arch.contains(hash))
            .collect();
        assert!(
            !only_interiors.is_empty(),
            "the seed has a display the interiors model alone uses"
        );
        let unknown = i(&"0".repeat(64));
        for stranger in [unknown, only_interiors[0].clone()] {
            let mut asked = vec![arch[0].clone(), stranger];
            let answer = s.scene_displays(&anna, &project, &arch_model, &asked).await;
            assert!(matches!(answer, Err(Refusal::NotFound)), "{answer:?}");
            asked.reverse();
            let answer = s.scene_displays(&anna, &project, &arch_model, &asked).await;
            assert!(matches!(answer, Err(Refusal::NotFound)), "{answer:?}");
        }
        // The model that holds it serves it.
        assert!(
            s.scene_displays(&anna, &project, &interiors, &only_interiors[..1])
                .await
                .is_ok()
        );
    }
}

/// A person off the team is refused, as the single route refuses them.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_off_the_team_reaches_the_batch_route() {
    let stack = seeded(Builder::StandIn).await;
    let s = &stack.service;
    let (project, model) = (i("example-1"), i("arch-model"));
    let shown = displays_of(&stack, &model).await;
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
