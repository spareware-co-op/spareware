//! The display index (piece A119): the rows the regenerator keeps with the built rows, which the
//! display route reads instead of the model's built rows. The one promise is that the index is
//! exactly what a full scan of a model's built rows gives, so each step here compares the two,
//! pair by pair (a display and an element that names it), on every model of the seed: after the
//! builds, after an edit that changes what is drawn, after one that does not, after elements share
//! a display and after one of them goes, after a build that fails, after undo and redo, after a
//! project is rebuilt from its log, and on a server opened on the same store. The route's answer
//! is held to the scan too: it serves each display the scan finds and refuses every other.
//!
//! In-process on the test store, on the stand-in builder and, with `--features kernel`, the
//! kernel's too.

// The server denies these outside tests (Cargo.toml). Tests may use them, as the other tests do.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::too_many_lines,
    reason = "tests; the rules are for the server's own code"
)]

mod support;

use construct_model::keys::{Place, list};
use construct_model::rows::{BuiltElement, BuiltResult};
use construct_regen::regenerator::Regenerator;
use kit_core::Id;
use kit_store::memory::{Memory, MemoryFiles};
use kit_store::{Kv, Reader, from_row};
use serde_json::{Value, json};
use spare_server::geometry::{Builder, geometry};
use spare_server::seed::seed;
use spare_server::service::{Refusal, Service};
use std::collections::{BTreeMap, BTreeSet};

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

/// Every model of the seed that has shapes, with a person who may read it.
const MODELS: [(&str, &str, &str); 3] = [
    ("anna", "example-1", "arch-model"),
    ("anna", "example-1", "interiors-model"),
    ("ben", "example-1", "site-setout"),
];

/// A display and an element whose built row names it.
type Pairs = BTreeSet<(String, String)>;

struct Stack {
    store: Memory,
    files: MemoryFiles,
    builder: Builder,
    service: Service<Memory, MemoryFiles>,
}

async fn seeded(builder: Builder) -> Stack {
    let store = Memory::new();
    let files = MemoryFiles::default();
    let service = support::build(&store, &files, geometry(builder).unwrap());
    seed(&store, &service).await.unwrap();
    service.regenerate(&i("example-1")).await.unwrap();
    Stack {
        store,
        files,
        builder,
        service,
    }
}

/// What a full scan of a model's built rows gives, and what the index holds, each as pairs; the
/// two must be the same, and each index row must carry the record the element was built from.
async fn scanned_and_indexed<R: Reader>(
    snapshot: &mut R,
    project: &Id,
    model: &Id,
) -> (Pairs, Pairs) {
    let mut scanned = Pairs::new();
    let mut inputs = BTreeMap::new();
    for (key, value) in snapshot.scan(&list::built(project, model)).await.unwrap() {
        let Some(Place::Built { element, .. }) = Place::parse(&key) else {
            panic!("{key} is not a built row");
        };
        let row: BuiltElement = from_row(&value).unwrap();
        if let BuiltResult::Shape { displays, .. } = &row.result {
            for display in displays {
                scanned.insert((display.id.to_string(), element.to_string()));
            }
        }
        inputs.insert(element.to_string(), row.input.to_string());
    }
    let mut indexed = Pairs::new();
    for (key, value) in snapshot
        .scan(&list::shown_in(project, model))
        .await
        .unwrap()
    {
        let Some(Place::Shown {
            display, element, ..
        }) = Place::parse(&key)
        else {
            panic!("{key} is not a display index row");
        };
        let input: String = from_row(&value).unwrap();
        assert_eq!(
            inputs.get(element.as_str()),
            Some(&input),
            "{key} names the record {element} was built from"
        );
        indexed.insert((display.to_string(), element.to_string()));
    }
    (scanned, indexed)
}

/// Every model of the seed: the index is a full scan's pairs, exactly. Returns the arch model's
/// pairs and every model's displays.
async fn agree(stack: &Stack, step: &str) -> (Pairs, BTreeMap<&'static str, BTreeSet<String>>) {
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let mut shown = BTreeMap::new();
    let mut arch = Pairs::new();
    for (_, project, model) in MODELS {
        let (scanned, indexed) = scanned_and_indexed(&mut snapshot, &i(project), &i(model)).await;
        assert_eq!(indexed, scanned, "{step}: {model}");
        assert!(!scanned.is_empty(), "{step}: {model} has displays");
        shown.insert(
            model,
            scanned
                .iter()
                .map(|(display, _)| display.clone())
                .collect::<BTreeSet<_>>(),
        );
        if model == "arch-model" {
            arch = scanned;
        }
    }
    (arch, shown)
}

/// The route serves each display a model's built rows name and refuses every display only another
/// model names, and a hash nothing is stored under.
async fn route_matches(stack: &Stack, step: &str) {
    let (_, shown) = agree(stack, step).await;
    let s = &stack.service;
    let nothing = i(&"0".repeat(64));
    for (person, project, model) in MODELS {
        let (person, project, model_id) = (i(person), i(project), i(model));
        for display in &shown[model] {
            let served = s
                .scene_display(&person, &project, &model_id, &i(display))
                .await;
            assert!(
                served.is_ok(),
                "{step}: {model} serves {display}: {served:?}"
            );
        }
        for (other, displays) in &shown {
            if *other == model {
                continue;
            }
            for display in displays.difference(&shown[model]) {
                let refused = s
                    .scene_display(&person, &project, &model_id, &i(display))
                    .await;
                assert!(
                    matches!(refused, Err(Refusal::NotFound)),
                    "{step}: {model} does not name {display}: {refused:?}"
                );
            }
        }
        let none = s
            .scene_display(&person, &project, &model_id, &nothing)
            .await;
        assert!(matches!(none, Err(Refusal::NotFound)), "{step}: {none:?}");
    }
}

/// A box of the arch model's, as an edit makes one.
fn block(id: &str, x: i64, width: i64) -> Value {
    json!({ "element": id, "kind": "joinery", "level": 1,
            "placement": { "x": x, "y": 0, "z": 0 },
            "recipe": block_recipe(width),
            "props": { "category": "joinery" } })
}

fn block_recipe(width: i64) -> Value {
    json!({ "owner": "construct", "schema": 1, "op": "block", "op_version": 1,
            "args": { "width": width, "depth": 400, "height": 900 } })
}

async fn edit(stack: &Stack, cmd: &str, args: Value) {
    let (anna, project, model) = (i("anna"), i("example-1"), i("arch-model"));
    let done = stack.service.edit(&anna, &project, &model, cmd, args).await;
    assert!(done.is_ok(), "{cmd}: {done:?}");
    stack.service.regenerate(&project).await.unwrap();
}

/// The displays only these elements name, among the arch model's pairs.
fn displays_of(pairs: &Pairs, element: &str) -> BTreeSet<String> {
    pairs
        .iter()
        .filter(|(_, named)| named == element)
        .map(|(display, _)| display.clone())
        .collect()
}

/// The index equals a full scan after the seed's builds, a new element, a second element that
/// shares the first's display, an edit that changes what is drawn, an edit that does not, the
/// removal of each in turn, a build that fails, undo and redo; and the route follows it.
#[tokio::test(flavor = "multi_thread")]
async fn the_index_equals_a_full_scan_after_builds_edits_undo_and_removal() {
    for builder in builders() {
        let stack = seeded(builder).await;
        route_matches(&stack, "built").await;
        let (start, _) = agree(&stack, "built").await;

        // A new element adds its display, and no other pair changes.
        edit(&stack, "element.create", block("T-1", 1000, 500)).await;
        route_matches(&stack, "created").await;
        let (made, _) = agree(&stack, "created").await;
        let first = displays_of(&made, "T-1");
        assert!(!first.is_empty(), "the new element has displays");
        assert_eq!(made.len(), start.len() + first.len());

        // A second element of the same shape shares the display: one display, two elements.
        edit(&stack, "element.create", block("T-2", 3000, 500)).await;
        route_matches(&stack, "shared").await;
        let (shared, _) = agree(&stack, "shared").await;
        assert_eq!(displays_of(&shared, "T-2"), first, "one shape, one display");

        // Taking one away leaves the display to the other; taking the other away leaves it to
        // nothing, and the route stops serving it though its bytes are still stored.
        edit(&stack, "element.delete", json!({ "element": "T-1" })).await;
        route_matches(&stack, "one removed").await;
        let (one, _) = agree(&stack, "one removed").await;
        assert!(displays_of(&one, "T-1").is_empty());
        assert_eq!(displays_of(&one, "T-2"), first);
        let first_display = i(first.iter().next().unwrap());
        let (anna, project, model) = (i("anna"), i("example-1"), i("arch-model"));
        assert!(
            stack
                .service
                .scene_display(&anna, &project, &model, &first_display)
                .await
                .is_ok()
        );
        edit(&stack, "element.delete", json!({ "element": "T-2" })).await;
        route_matches(&stack, "both removed").await;
        let (none, _) = agree(&stack, "both removed").await;
        assert_eq!(none, start);
        assert!(
            matches!(
                stack
                    .service
                    .scene_display(&anna, &project, &model, &first_display)
                    .await,
                Err(Refusal::NotFound)
            ),
            "a display no element names is not served"
        );

        // Undo puts the last one back, and redo takes it away again.
        edit(&stack, "edit.undo", json!({})).await;
        route_matches(&stack, "undone").await;
        let (undone, _) = agree(&stack, "undone").await;
        assert_eq!(displays_of(&undone, "T-2"), first);
        edit(&stack, "edit.redo", json!({})).await;
        route_matches(&stack, "redone").await;
        let (redone, _) = agree(&stack, "redone").await;
        assert_eq!(redone, start);

        // An edit that changes what is drawn swaps the display; the old one is no longer named.
        edit(&stack, "element.create", block("T-3", 1000, 500)).await;
        edit(
            &stack,
            "element.set",
            json!({ "element": "T-3", "recipe": block_recipe(700) }),
        )
        .await;
        route_matches(&stack, "reshaped").await;
        let (reshaped, _) = agree(&stack, "reshaped").await;
        let wider = displays_of(&reshaped, "T-3");
        assert!(!wider.is_empty() && wider.is_disjoint(&first), "{wider:?}");
        assert!(matches!(
            stack
                .service
                .scene_display(&anna, &project, &model, &first_display)
                .await,
            Err(Refusal::NotFound)
        ));
        // Undoing it names the old display again.
        edit(&stack, "edit.undo", json!({})).await;
        route_matches(&stack, "reshape undone").await;
        let (back, _) = agree(&stack, "reshape undone").await;
        assert_eq!(displays_of(&back, "T-3"), first);

        // A move rebuilds the row and draws the same: the pairs do not change.
        let moved = json!({ "element": "T-3", "placement": { "x": 2000, "y": 100, "z": 0 } });
        edit(&stack, "element.move", moved).await;
        route_matches(&stack, "moved").await;
        let (moved, _) = agree(&stack, "moved").await;
        assert_eq!(moved, back);

        // A door hosted on a wall is built with it, and the wall is built again with the door
        // though no edit named the wall: the index follows each row as it is rewritten.
        let before = displays_of(&back, "W-101");
        let shown = stack
            .service
            .shape(&anna, &project, &model, &i("W-101"), None)
            .await
            .unwrap();
        let BuiltResult::Shape { names, .. } = &shown.built.result else {
            panic!("a wall builds");
        };
        let face = names.iter().find(|n| n.role == "exterior").unwrap();
        let door = json!({ "element": "D-900", "host": "W-101", "face": face.name,
                           "along": "1200 mm",
                           "recipe": { "owner": "construct", "schema": 1, "op": "door.single",
                                       "op_version": 1,
                                       "args": { "width": 900, "thickness": 300,
                                                 "height": 2100, "axis": "x" } } });
        edit(&stack, "hosted.place", door).await;
        route_matches(&stack, "door hosted").await;
        let (hosted, _) = agree(&stack, "door hosted").await;
        assert!(!displays_of(&hosted, "D-900").is_empty());
        assert!(!displays_of(&hosted, "W-101").is_empty());
        edit(&stack, "edit.undo", json!({})).await;
        route_matches(&stack, "door unhosted").await;
        let (unhosted, _) = agree(&stack, "door unhosted").await;
        assert_eq!(displays_of(&unhosted, "W-101"), before);
        assert!(displays_of(&unhosted, "D-900").is_empty());

        // The seed's own walls, moved, removed and brought back.
        let wall = json!({ "element": "W-101", "placement": { "x": 100, "y": 0, "z": 0 } });
        edit(&stack, "element.move", wall).await;
        route_matches(&stack, "wall moved").await;
        edit(&stack, "element.delete", json!({ "element": "W-201" })).await;
        route_matches(&stack, "wall removed").await;
        let (walls, _) = agree(&stack, "wall removed").await;
        assert!(displays_of(&walls, "W-201").is_empty());
        edit(&stack, "edit.undo", json!({})).await;
        route_matches(&stack, "wall back").await;
        let (walls, _) = agree(&stack, "wall back").await;
        assert!(!displays_of(&walls, "W-201").is_empty());
    }
}

/// A build that fails names no display and has no index row, and one that was good and now fails
/// leaves none behind.
#[tokio::test(flavor = "multi_thread")]
async fn a_build_that_fails_leaves_no_index_row() {
    for builder in builders() {
        let stack = seeded(builder).await;
        let (project, model) = (i("example-1"), i("arch-model"));
        edit(&stack, "element.create", block("T-1", 1000, 500)).await;
        let (before, _) = agree(&stack, "good").await;
        assert!(!displays_of(&before, "T-1").is_empty());
        // A box with no width cannot be built.
        edit(
            &stack,
            "element.set",
            json!({ "element": "T-1", "recipe": block_recipe(0) }),
        )
        .await;
        let mut snapshot = stack.store.snapshot().await.unwrap();
        let place = Place::Built {
            project: project.clone(),
            document: model.clone(),
            element: i("T-1"),
        };
        let row: BuiltElement = kit_store::read_row(&mut snapshot, &place.key())
            .await
            .unwrap()
            .unwrap();
        assert!(
            matches!(row.result, BuiltResult::Failed { .. }),
            "the box did not build"
        );
        route_matches(&stack, "failed").await;
        let (after, _) = agree(&stack, "failed").await;
        assert!(displays_of(&after, "T-1").is_empty());
    }
}

/// What the index holds is the same whichever way the project was reached: a server opened on the
/// same store reads the same rows, and a project rebuilt from its log writes the same bytes.
#[tokio::test(flavor = "multi_thread")]
async fn a_reopened_store_and_a_rebuild_hold_the_same_index() {
    for builder in builders() {
        let stack = seeded(builder).await;
        edit(&stack, "element.create", block("T-1", 1000, 500)).await;
        edit(&stack, "element.create", block("T-2", 3000, 500)).await;
        edit(&stack, "element.delete", json!({ "element": "T-1" })).await;
        let project = i("example-1");
        let before = index_bytes(&stack).await;
        assert!(!before.is_empty());

        // A model reopened: a new server on the same store and files.
        let reopened = Stack {
            store: stack.store.clone(),
            files: stack.files.clone(),
            builder: stack.builder,
            service: support::build(&stack.store, &stack.files, geometry(builder).unwrap()),
        };
        reopened.service.regenerate(&project).await.unwrap();
        route_matches(&reopened, "reopened").await;
        assert_eq!(index_bytes(&reopened).await, before);
        // It goes on keeping the index: an edit on the reopened server is in step too.
        edit(&reopened, "element.delete", json!({ "element": "T-2" })).await;
        route_matches(&reopened, "reopened, then edited").await;
        let (pairs, _) = agree(&reopened, "reopened, then edited").await;
        assert!(displays_of(&pairs, "T-2").is_empty());
        edit(&reopened, "edit.undo", json!({})).await;
        let kept = index_bytes(&reopened).await;
        assert_eq!(kept, before);

        // The project rebuilt from its log, as `spare-server regenerate` does it.
        let regen = Regenerator::new(
            stack.store.clone(),
            stack.files.clone(),
            geometry(builder).unwrap(),
        )
        .with_bounds(construct_api::cloud::Tools::bounds());
        regen.rebuild(&project).await.unwrap();
        route_matches(&reopened, "rebuilt").await;
        assert_eq!(index_bytes(&reopened).await, kept);
        let (pairs, _) = agree(&reopened, "rebuilt").await;
        assert!(!displays_of(&pairs, "T-2").is_empty());
        assert!(displays_of(&pairs, "T-1").is_empty());
    }
}

/// Every row of the index in the store, by key, as bytes.
async fn index_bytes(stack: &Stack) -> BTreeMap<String, Vec<u8>> {
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let mut rows = BTreeMap::new();
    for (_, project, model) in MODELS {
        for (key, value) in snapshot
            .scan(&list::shown_in(&i(project), &i(model)))
            .await
            .unwrap()
        {
            rows.insert(key.as_str().to_owned(), value);
        }
    }
    rows
}
