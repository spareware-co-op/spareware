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
use construct_regen::display_index;
use construct_regen::regenerator::Regenerator;
use kit_core::Id;
use kit_store::memory::{Memory, MemoryFiles};
use kit_store::{Kv, Prefix, Reader, StoreError, Txn, from_row};
use serde_json::{Value, json};
use spare_server::backup;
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
    edit_in(stack, "arch-model", cmd, args).await;
}

async fn edit_in(stack: &Stack, model: &str, cmd: &str, args: Value) {
    let (anna, project) = (i("anna"), i("example-1"));
    let done = stack
        .service
        .edit(&anna, &project, &i(model), cmd, args)
        .await;
    assert!(done.is_ok(), "{model} {cmd}: {done:?}");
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

/// A store as it was before the index existed: built rows, and no index rows and no version row.
async fn age(store: &Memory) {
    let mut snapshot = store.snapshot().await.unwrap();
    let mut txn = store.begin().await.unwrap();
    for (key, _) in snapshot.scan(&Prefix::everything()).await.unwrap() {
        if matches!(
            key.as_str().split('/').nth(1),
            Some("shown" | "shownversion")
        ) {
            txn.delete(key).await.unwrap();
        }
    }
    txn.commit().await.unwrap();
}

/// The projects `build_missing` made an index for, none having failed.
async fn sweep(store: &Memory) -> Vec<Id> {
    let made = display_index::build_missing(store, &display_index::Indexing::default())
        .await
        .unwrap();
    let mut built = Vec::new();
    for (project, did) in made {
        match did {
            display_index::Made::Built => built.push(project),
            display_index::Made::AlreadyBuilt => {}
            other => panic!("{project}: {other:?}"),
        }
    }
    built
}

/// The route's answer while the index is not built: an error that says so, never "not found".
fn says_not_built<T: std::fmt::Debug>(answer: &Result<T, Refusal>) -> bool {
    matches!(answer, Err(Refusal::Failed(StoreError::Unavailable(why))) if why.contains("not built"))
}

fn regenerator(stack: &Stack) -> Regenerator<Memory, MemoryFiles> {
    Regenerator::new(
        stack.store.clone(),
        stack.files.clone(),
        geometry(stack.builder).unwrap(),
    )
    .with_bounds(construct_api::cloud::Tools::bounds())
}

/// A display the arch model's built rows name.
async fn a_display(stack: &Stack) -> Id {
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let (scanned, _) = scanned_and_indexed(&mut snapshot, &i("example-1"), &i("arch-model")).await;
    i(&scanned.iter().next().unwrap().0)
}

/// A store with built rows and no index (an old store, as a server upgraded in place finds it)
/// is never answered from the index: every display, the ones there and the ones not, gets the
/// error that says the index is not built, also after an edit has written some of its rows;
/// `verify` fails on it; the server's build at start makes the index exactly what a scan gives,
/// once; and then the route and `verify` agree.
#[tokio::test(flavor = "multi_thread")]
async fn an_old_store_is_built_at_start_and_never_answers_not_found_before() {
    for builder in builders() {
        let stack = seeded(builder).await;
        let (anna, project, model) = (i("anna"), i("example-1"), i("arch-model"));
        let s = &stack.service;
        let shown = a_display(&stack).await;
        let nothing = i(&"0".repeat(64));
        route_matches(&stack, "new").await;
        assert!(regenerator(&stack).verify(&project).await.is_ok());

        age(&stack.store).await;
        for hash in [&shown, &nothing] {
            let answer = s.scene_display(&anna, &project, &model, hash).await;
            assert!(says_not_built(&answer), "{answer:?}");
        }
        let checked = regenerator(&stack).verify(&project).await;
        assert!(
            checked.as_ref().is_err_and(|why| why.contains("not built")),
            "{checked:?}"
        );

        // An edit after the upgrade writes the rows of what it rebuilds, and that does not make
        // the index whole: the answers do not change, and are not random.
        edit(&stack, "element.create", block("T-1", 1000, 500)).await;
        for hash in [&shown, &nothing] {
            let answer = s.scene_display(&anna, &project, &model, hash).await;
            assert!(says_not_built(&answer), "{answer:?}");
        }
        assert!(regenerator(&stack).verify(&project).await.is_err());

        // The start of a server builds it, once.
        let made = sweep(&stack.store).await;
        assert!(made.contains(&project), "{made:?}");
        let again = sweep(&stack.store).await;
        assert_eq!(again.len(), 0, "built once: {again:?}");
        route_matches(&stack, "built at start").await;
        let (pairs, _) = agree(&stack, "built at start").await;
        assert!(!displays_of(&pairs, "T-1").is_empty());
        assert!(regenerator(&stack).verify(&project).await.is_ok());
        assert!(
            s.scene_display(&anna, &project, &model, &shown)
                .await
                .is_ok()
        );
        // And it goes on being kept.
        edit(&stack, "element.delete", json!({ "element": "T-1" })).await;
        route_matches(&stack, "then edited").await;
        assert!(regenerator(&stack).verify(&project).await.is_ok());
    }
}

/// `verify` finds an index that disagrees with the built rows: a row missing, a row no built row
/// names, and a row naming another record.
#[tokio::test(flavor = "multi_thread")]
async fn verify_finds_an_index_that_differs_from_the_built_rows() {
    let stack = seeded(Builder::StandIn).await;
    let project = i("example-1");
    assert!(regenerator(&stack).verify(&project).await.is_ok());
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let rows = snapshot
        .scan(&list::shown_in(&project, &i("arch-model")))
        .await
        .unwrap();
    let (first, value) = rows.first().unwrap().clone();

    // A row missing.
    let mut txn = stack.store.begin().await.unwrap();
    txn.delete(first.clone()).await.unwrap();
    txn.commit().await.unwrap();
    let why = regenerator(&stack).verify(&project).await.unwrap_err();
    assert!(why.contains("lacks it"), "{why}");

    // A row that no built row names.
    let other = Place::Shown {
        project: project.clone(),
        document: i("arch-model"),
        display: i(&"1".repeat(64)),
        element: i("W-101"),
    };
    let mut txn = stack.store.begin().await.unwrap();
    txn.put(first.clone(), value).await.unwrap();
    txn.put(other.key(), kit_store::to_row(&"x").unwrap())
        .await
        .unwrap();
    txn.commit().await.unwrap();
    let why = regenerator(&stack).verify(&project).await.unwrap_err();
    assert!(why.contains("no built row names it"), "{why}");

    // A row naming another record.
    let mut txn = stack.store.begin().await.unwrap();
    txn.delete(other.key()).await.unwrap();
    txn.put(first, kit_store::to_row(&"x").unwrap())
        .await
        .unwrap();
    txn.commit().await.unwrap();
    let why = regenerator(&stack).verify(&project).await.unwrap_err();
    assert!(why.contains("another record"), "{why}");
}

/// An edit that commits while the index is being made from the built rows makes one of the two
/// start again, and what is left is whole: the index made first by hand in a transaction that is
/// still open is refused at commit because the edit moved the regeneration cursor, and the build
/// that follows lists the element the edit made.
#[tokio::test(flavor = "multi_thread")]
async fn an_edit_arriving_while_the_index_is_built_does_not_leave_it_half_made() {
    for builder in builders() {
        let stack = seeded(builder).await;
        let project = i("example-1");
        age(&stack.store).await;

        let mut txn = stack.store.begin().await.unwrap();
        let listed = display_index::build_in(&mut txn, &project).await.unwrap();
        assert!(listed > 0);
        // The edit lands, and is regenerated, before the build commits.
        edit(&stack, "element.create", block("T-1", 1000, 500)).await;
        let refused = txn.commit().await;
        assert!(matches!(refused, Err(StoreError::Conflict)), "{refused:?}");
        let mut snapshot = stack.store.snapshot().await.unwrap();
        assert!(
            !display_index::ready(&mut snapshot, &project).await.unwrap(),
            "the refused build left no version row"
        );

        assert!(display_index::build(&stack.store, &project).await.unwrap());
        route_matches(&stack, "built after the edit").await;
        let (pairs, _) = agree(&stack, "built after the edit").await;
        assert!(!displays_of(&pairs, "T-1").is_empty());
        assert!(regenerator(&stack).verify(&project).await.is_ok());
        // Already built: nothing to do.
        assert!(!display_index::build(&stack.store, &project).await.unwrap());
    }
}

/// A backup taken before the index existed, restored into an empty store, is an old store: the
/// route says the index is not built until the start's build has made it.
#[tokio::test(flavor = "multi_thread")]
async fn a_restore_from_a_backup_taken_before_the_index_is_built_at_start() {
    for builder in builders() {
        let stack = seeded(builder).await;
        age(&stack.store).await;
        let target = MemoryFiles::default();
        backup::backup(&stack.store, &stack.files, &target, "before")
            .await
            .unwrap();

        let (store, files) = (Memory::new(), MemoryFiles::default());
        backup::restore(&store, &files, &target, "before")
            .await
            .unwrap();
        let restored = Stack {
            service: support::build(&store, &files, geometry(builder).unwrap()),
            store,
            files,
            builder,
        };
        let (anna, project, model) = (i("anna"), i("example-1"), i("arch-model"));
        let shown = a_display(&restored).await;
        let answer = restored
            .service
            .scene_display(&anna, &project, &model, &shown)
            .await;
        assert!(says_not_built(&answer), "{answer:?}");
        assert!(regenerator(&restored).verify(&project).await.is_err());

        let made = sweep(&restored.store).await;
        assert!(made.contains(&project), "{made:?}");
        route_matches(&restored, "restored").await;
        assert!(regenerator(&restored).verify(&project).await.is_ok());
        // The restored project goes on being edited with the index kept.
        edit(&restored, "element.create", block("T-1", 1000, 500)).await;
        route_matches(&restored, "restored, then edited").await;
        assert!(regenerator(&restored).verify(&project).await.is_ok());
    }
}

/// The index pairs of each of `models` of the seeded project, each checked against a full scan.
async fn pairs_of(stack: &Stack, models: &[&str], step: &str) -> Vec<Pairs> {
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let mut found = Vec::new();
    for model in models {
        let (scanned, indexed) =
            scanned_and_indexed(&mut snapshot, &i("example-1"), &i(model)).await;
        assert_eq!(indexed, scanned, "{step}: {model}");
        found.push(scanned);
    }
    found
}

async fn serves(stack: &Stack, model: &str, display: &str) -> bool {
    stack
        .service
        .scene_display(&i("anna"), &i("example-1"), &i(model), &i(display))
        .await
        .is_ok()
}

/// One display in three documents, and element IDs that begin alike (`T-1`, `T-10`), and
/// document IDs that begin alike (`arch-model`, `arch-model-2`): taking an element out of one
/// document takes only its own pair, and a document serves a display exactly while one of its own
/// elements names it.
#[tokio::test(flavor = "multi_thread")]
async fn one_display_in_two_documents_and_ids_that_begin_alike() {
    const MODELS: [&str; 3] = ["arch-model", "interiors-model", "arch-model-2"];
    for builder in builders() {
        let stack = seeded(builder).await;
        let (anna, project) = (i("anna"), i("example-1"));
        let args = json!({ "team": "arch", "name": "Arch 2", "package": "Arch 2 package" });
        stack
            .service
            .edit(&anna, &project, &i("arch-model-2"), "model.add", args)
            .await
            .unwrap();
        let level_free = json!({ "element": "T-10", "kind": "joinery",
                                 "placement": { "x": 0, "y": 0, "z": 0 },
                                 "recipe": block_recipe(500),
                                 "props": { "category": "joinery" } });
        let one = block("T-1", 1000, 500);
        let ten = block("T-10", 3000, 500);
        edit_in(&stack, "arch-model", "element.create", one.clone()).await;
        edit_in(&stack, "arch-model", "element.create", ten).await;
        edit_in(&stack, "interiors-model", "element.create", one).await;
        edit_in(&stack, "arch-model-2", "element.create", level_free).await;

        let found = pairs_of(&stack, &MODELS, "made").await;
        let shared = displays_of(&found[0], "T-1");
        assert!(!shared.is_empty());
        assert_eq!(displays_of(&found[0], "T-10"), shared);
        assert_eq!(displays_of(&found[1], "T-1"), shared);
        assert_eq!(displays_of(&found[2], "T-10"), shared);
        // The document that begins like the arch model's holds only its own element's pairs.
        assert_eq!(found[2].len(), shared.len(), "{:?}", found[2]);
        for display in &shared {
            for model in MODELS {
                assert!(serves(&stack, model, display).await, "{model} {display}");
            }
        }

        // T-1 leaves the arch model: T-10 still holds the display there, T-1's pair alone goes.
        let gone = json!({ "element": "T-1" });
        edit_in(&stack, "arch-model", "element.delete", gone).await;
        let found = pairs_of(&stack, &MODELS, "T-1 removed").await;
        assert!(displays_of(&found[0], "T-1").is_empty());
        assert_eq!(displays_of(&found[0], "T-10"), shared);
        assert_eq!(displays_of(&found[1], "T-1"), shared);
        assert_eq!(displays_of(&found[2], "T-10"), shared);
        for display in &shared {
            for model in MODELS {
                assert!(serves(&stack, model, display).await, "{model} {display}");
            }
        }

        // T-10 leaves it too: the arch model stops serving the display; the others still do.
        let gone = json!({ "element": "T-10" });
        edit_in(&stack, "arch-model", "element.delete", gone).await;
        let found = pairs_of(&stack, &MODELS, "T-10 removed").await;
        assert!(displays_of(&found[0], "T-10").is_empty());
        assert_eq!(displays_of(&found[1], "T-1"), shared);
        assert_eq!(displays_of(&found[2], "T-10"), shared);
        for display in &shared {
            assert!(!serves(&stack, "arch-model", display).await);
            assert!(serves(&stack, "interiors-model", display).await);
            assert!(serves(&stack, "arch-model-2", display).await);
        }
        assert!(regenerator(&stack).verify(&project).await.is_ok());
    }
}

const PROJECTS: [&str; 4] = [
    "example-1",
    "example-1-bridged",
    "riverside",
    "riverside-bridged",
];

/// A copy of the seeded store as an old one: every project regenerated, the index and its
/// version row taken away, and the whole put through a backup into a store of its own, which
/// no server of this process is regenerating (so a fault injected into it lands where the test
/// says). Returns the new store, its files and the builder.
async fn old_store(builder: Builder) -> Stack {
    let stack = seeded(builder).await;
    for project in PROJECTS {
        stack.service.regenerate(&i(project)).await.unwrap();
    }
    age(&stack.store).await;
    let target = MemoryFiles::default();
    backup::backup(&stack.store, &stack.files, &target, "old")
        .await
        .unwrap();
    let (store, files) = (Memory::new(), MemoryFiles::default());
    backup::restore(&store, &files, &target, "old")
        .await
        .unwrap();
    Stack {
        service: support::build(&store, &files, geometry(builder).unwrap()),
        store,
        files,
        builder,
    }
}

async fn is_ready(store: &Memory, project: &str) -> bool {
    let mut snapshot = store.snapshot().await.unwrap();
    display_index::ready(&mut snapshot, &i(project))
        .await
        .unwrap()
}

/// One project that cannot be built does not stop the others: a project the store keeps
/// conflicting on (every try refused) and a project with a built row that cannot be read are each
/// reported, the two others are built, and each of the failed answers that its index is not
/// built on its own route only. The server's sweep says some remain, builds the one it can the
/// next time, and goes on saying so for the one that is damaged.
#[tokio::test(flavor = "multi_thread")]
async fn one_project_that_cannot_be_built_does_not_stop_the_others() {
    for builder in builders() {
        let old = Box::pin(old_store(builder)).await;
        // A built row of riverside that is not a row.
        let mut snapshot = old.store.snapshot().await.unwrap();
        let rows = snapshot
            .scan(&list::built_all(&i("riverside")))
            .await
            .unwrap();
        assert_ne!(rows.len(), 0);
        old.store.tamper(&rows[0].0, Some(b"junk".to_vec()));
        // Every try at example-1 (the first project) meets a conflict.
        for _ in 0..8 {
            old.store.inject(kit_store::memory::Fault::Conflict);
        }

        let made = display_index::build_missing(&old.store, &display_index::Indexing::default())
            .await
            .unwrap();
        let by: BTreeMap<String, &display_index::Made> = made
            .iter()
            .map(|(project, did)| (project.to_string(), did))
            .collect();
        assert!(
            matches!(
                by["example-1"],
                display_index::Made::Failed(StoreError::Unavailable(_))
            ),
            "{by:?}"
        );
        assert!(matches!(
            by["riverside"],
            display_index::Made::Failed(StoreError::Damaged(_))
        ));
        assert!(matches!(
            by["example-1-bridged"],
            display_index::Made::Built
        ));
        assert!(matches!(
            by["riverside-bridged"],
            display_index::Made::Built
        ));
        for (project, ready) in [
            ("example-1", false),
            ("riverside", false),
            ("example-1-bridged", true),
            ("riverside-bridged", true),
        ] {
            assert_eq!(is_ready(&old.store, project).await, ready, "{project}");
        }
        // The failed project's own route says so; the built one's route answers.
        let (anna, cara) = (i("anna"), i("cara"));
        let answer = old
            .service
            .scene_display(
                &anna,
                &i("example-1"),
                &i("arch-model"),
                &i(&"0".repeat(64)),
            )
            .await;
        assert!(says_not_built(&answer), "{answer:?}");
        let answer = old
            .service
            .scene_display(
                &cara,
                &i("riverside"),
                &i("riverside-model"),
                &i(&"0".repeat(64)),
            )
            .await;
        assert!(says_not_built(&answer), "{answer:?}");
        let answer = old
            .service
            .scene_display(
                &i("dan"),
                &i("example-1-bridged"),
                &i("structure-model"),
                &i(&"0".repeat(64)),
            )
            .await;
        assert!(matches!(answer, Err(Refusal::NotFound)), "{answer:?}");

        // The server's sweep: example-1 builds now (the faults are used up), riverside stays
        // damaged, so it says some remain.
        assert!(old.service.build_display_indexes().await);
        assert!(is_ready(&old.store, "example-1").await);
        assert!(!is_ready(&old.store, "riverside").await);
        assert!(old.service.build_display_indexes().await);
    }
}

/// The server's start returns at once and builds in the background: after `keep_display_indexes`
/// every project's index is whole, equal to a scan, and the route answers.
#[tokio::test(flavor = "multi_thread")]
async fn the_server_builds_the_indexes_in_the_background_after_it_starts() {
    for builder in builders() {
        let old = Box::pin(old_store(builder)).await;
        assert!(!is_ready(&old.store, "example-1").await);
        old.service.keep_display_indexes();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
        loop {
            let mut all = true;
            for project in PROJECTS {
                all &= is_ready(&old.store, project).await;
            }
            if all {
                break;
            }
            assert!(
                std::time::Instant::now() < until,
                "the indexes were not built"
            );
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        route_matches(&old, "built in the background").await;
        assert!(regenerator(&old).verify(&i("example-1")).await.is_ok());
    }
}

/// A project found without a usable index is built when a request finds it (not only at start):
/// `index_displays` starts one build in the background.
/// The cases it is for: a store whose regeneration was begun by a server that does not keep the
/// index (a cursor above 0 and no version row), and a pass by such a server after the version row
/// was set (the cursor moved on, the row did not, and a built row it changed is not indexed).
#[tokio::test(flavor = "multi_thread")]
async fn a_project_found_without_a_usable_index_is_built_when_it_is_found() {
    for builder in builders() {
        let old = Box::pin(old_store(builder)).await;
        let project = i("example-1");
        // No version row, cursor above 0.
        assert!(!is_ready(&old.store, "example-1").await);
        assert!(old.service.index_displays(&project));
        wait_ready(&old.store, "example-1").await;
        route_matches(&old, "built when found").await;

        // A server that does not keep the index runs a pass: it moves the cursor and rewrites a
        // built row (here: removes one), and writes no index row and no marker.
        let mut snapshot = old.store.snapshot().await.unwrap();
        let cursor = Place::Regenerated {
            project: project.clone(),
        }
        .key();
        let through: u64 = kit_store::read_row(&mut snapshot, &cursor)
            .await
            .unwrap()
            .unwrap();
        let built = Place::Built {
            project: project.clone(),
            document: i("arch-model"),
            element: i("W-101"),
        };
        let mut txn = old.store.begin().await.unwrap();
        txn.delete(built.key()).await.unwrap();
        txn.put(cursor, kit_store::to_row(&(through + 1)).unwrap())
            .await
            .unwrap();
        txn.commit().await.unwrap();
        assert!(
            !is_ready(&old.store, "example-1").await,
            "the marker is behind the cursor"
        );
        let (anna, model) = (i("anna"), i("arch-model"));
        let answer = old
            .service
            .scene_display(&anna, &project, &model, &i(&"0".repeat(64)))
            .await;
        assert!(says_not_built(&answer), "{answer:?}");
        assert!(regenerator(&old).verify(&project).await.is_err());

        assert!(old.service.index_displays(&project));
        wait_ready(&old.store, "example-1").await;
        let mut snapshot = old.store.snapshot().await.unwrap();
        let (scanned, indexed) = scanned_and_indexed(&mut snapshot, &project, &model).await;
        assert_eq!(indexed, scanned);
        assert!(
            displays_of(&scanned, "W-101").is_empty(),
            "the removed wall is not indexed"
        );
        assert!(!scanned.is_empty());
    }
}

async fn wait_ready(store: &Memory, project: &str) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !is_ready(store, project).await {
        assert!(std::time::Instant::now() < until, "{project}: not built");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

/// One builder of a project at a time: a second is refused while the first holds it, and gets it
/// when the first lets go; another project's is its own.
#[test]
fn one_builder_of_a_project_at_a_time() {
    let indexing = display_index::Indexing::default();
    let first = indexing.begin(&i("p")).unwrap();
    assert!(indexing.begin(&i("p")).is_none());
    assert!(indexing.begin(&i("q")).is_some());
    drop(first);
    assert!(indexing.begin(&i("p")).is_some());
}

/// Builders of one project that run together (servers starting at once) leave one whole index:
/// each ends without error, at least one built it, and what is stored is what a scan gives.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_builds_racing_leave_one_whole_index() {
    for builder in builders() {
        let old = Box::pin(old_store(builder)).await;
        let project = i("example-1");
        let mut racers = Vec::new();
        for _ in 0..4 {
            let (store, project) = (old.store.clone(), project.clone());
            racers.push(tokio::spawn(async move {
                display_index::build(&store, &project).await
            }));
        }
        let mut built = 0;
        for racer in racers {
            if racer.await.unwrap().unwrap() {
                built += 1;
            }
        }
        assert!(built >= 1, "someone built it");
        assert!(is_ready(&old.store, "example-1").await);
        route_matches(&old, "after the race").await;
        assert!(regenerator(&old).verify(&project).await.is_ok());
    }
}

/// A rebuild of a project from its log clears the version row with the cursor: a version row left
/// over, here on a project with no log, is gone after `rebuild`.
#[tokio::test(flavor = "multi_thread")]
async fn a_rebuild_clears_the_version_row() {
    let (store, files) = (Memory::new(), MemoryFiles::default());
    let regen = Regenerator::new(store.clone(), files, geometry(Builder::StandIn).unwrap())
        .with_bounds(construct_api::cloud::Tools::bounds());
    let key = Place::ShownVersion {
        project: i("empty-1"),
    }
    .key();
    let mut txn = store.begin().await.unwrap();
    let left = display_index::Marker {
        version: display_index::VERSION,
        through: 7,
    };
    txn.put(key.clone(), kit_store::to_row(&left).unwrap())
        .await
        .unwrap();
    txn.commit().await.unwrap();
    regen.rebuild(&i("empty-1")).await.unwrap();
    let mut snapshot = store.snapshot().await.unwrap();
    assert!(snapshot.get(&key).await.unwrap().is_none());
}
