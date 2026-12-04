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

use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use construct_api::cloud::{POLICY, ProjectCommands, SCHEMA};
use construct_model::keys::{Place, list};
use construct_model::rows::{BuiltElement, BuiltResult};
use construct_regen::display_index::{self, Between, Limit, Phase};
use construct_regen::regenerator::Regenerator;
use kit_accounts::Cedar;
use kit_core::Id;
use kit_ops::Edit;
use kit_store::memory::Fault;
use kit_store::memory::{Memory, MemoryFiles};
use kit_store::{Kv, Prefix, Reader, Scope, StoreError, Txn, from_row, scan_rows};
use kit_sync::{Orderers, Reply, SystemClock};
use serde_json::{Value, json};
use spare_server::backup;
use spare_server::geometry::{Builder, geometry};
use spare_server::scene_display::{Waits, Within, display_response, supervise};
use spare_server::seed::seed;
use spare_server::service::{Access, Refusal, Service};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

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

/// The route as the handler answers it: the status and the body, for a person, a model and a hash.
async fn answer(
    stack: &Stack,
    person: &str,
    project: &str,
    model: &str,
    display: &str,
) -> (StatusCode, Vec<u8>, Option<String>) {
    let reply = display_response(
        &stack.service,
        &i(person),
        &i(project),
        &i(model),
        &i(display),
    )
    .await;
    match reply {
        Ok(response) => {
            let status = response.status();
            let cache = response
                .headers()
                .get(header::CACHE_CONTROL)
                .map(|value| value.to_str().unwrap().to_owned());
            let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap();
            (status, bytes.to_vec(), cache)
        }
        Err(e) => (e.into_response().status(), Vec::new(), None),
    }
}

/// What a scan of each seeded model's built rows names, by display, with no index in it.
async fn scan_shown(stack: &Stack) -> BTreeMap<&'static str, BTreeSet<String>> {
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let mut shown = BTreeMap::new();
    for (_, project, model) in MODELS {
        let rows: Vec<BuiltElement> =
            scan_rows(&mut snapshot, &list::built(&i(project), &i(model)))
                .await
                .unwrap();
        let mut displays = BTreeSet::new();
        for row in rows {
            if let BuiltResult::Shape {
                displays: named, ..
            } = row.result
            {
                displays.extend(named.into_iter().map(|display| display.id.to_string()));
            }
        }
        shown.insert(model, displays);
    }
    shown
}

/// The route, through the handler's own answer, gives what a scan of the built rows gives, whether
/// or not the project's index is ready: 200 and the stored bytes, kept for ever, for each display
/// a model's built rows name; 404 for every display only another model names and for a hash
/// nothing is stored under.
async fn route_follows_scan(stack: &Stack, step: &str) {
    let shown = scan_shown(stack).await;
    let nothing = "0".repeat(64);
    for (person, project, model) in MODELS {
        for display in &shown[model] {
            let (status, bytes, cache) = answer(stack, person, project, model, display).await;
            assert_eq!(status, StatusCode::OK, "{step}: {model} serves {display}");
            let kept = stack
                .service
                .scene_display(&i(person), &i(project), &i(model), &i(display))
                .await
                .unwrap();
            assert_eq!(bytes, kept, "{step}: {model} {display}");
            assert_eq!(
                cache.as_deref(),
                Some("private, max-age=31536000, immutable")
            );
        }
        for (other, displays) in &shown {
            if *other == model {
                continue;
            }
            for display in displays.difference(&shown[model]) {
                let (status, _, cache) = answer(stack, person, project, model, display).await;
                assert_eq!(
                    status,
                    StatusCode::NOT_FOUND,
                    "{step}: {model} does not name {display}"
                );
                assert_eq!(cache, None);
            }
        }
        let (status, _, _) = answer(stack, person, project, model, &nothing).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{step}: {model} {nothing}");
    }
}

/// The index equals a scan, pair by pair, and the route follows the scan.
async fn route_matches(stack: &Stack, step: &str) {
    agree(stack, step).await;
    route_follows_scan(stack, step).await;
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
/// Only for a store nothing else writes to: a server that has been used keeps its shapes up in the
/// background (`shapes::keep_up`: a checkpoint to the log a second after a build, and the pass that
/// follows it moves the cursor and the index's marker), and a commit of these deletes that meets
/// one of its passes is a conflict. That happens when the build is slow (the kernel's engine) and
/// never otherwise, so no test ages a store that has a used server on it: see [`copy_of`].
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

fn regenerator(stack: &Stack) -> Regenerator<Memory, MemoryFiles> {
    regenerator_of(&stack.store, &stack.files, stack.builder)
}

fn regenerator_of(
    store: &Memory,
    files: &MemoryFiles,
    builder: Builder,
) -> Regenerator<Memory, MemoryFiles> {
    Regenerator::new(store.clone(), files.clone(), geometry(builder).unwrap())
        .with_bounds(construct_api::cloud::Tools::bounds())
}

/// Every key and value in the store, to see that nothing moved.
async fn everything(store: &Memory) -> BTreeMap<String, Vec<u8>> {
    let mut snapshot = store.snapshot().await.unwrap();
    snapshot
        .scan(&Prefix::everything())
        .await
        .unwrap()
        .into_iter()
        .map(|(key, value)| (key.as_str().to_owned(), value))
        .collect()
}

const PROJECTS: [&str; 4] = [
    "example-1",
    "example-1-bridged",
    "riverside",
    "riverside-bridged",
];

/// A copy of a stack's store, put through a backup into a store of its own with a server on it
/// that has not been used, every project regenerated to the end of its own log: nothing writes to
/// the copy until a test does. The stack it came from has a shape keeper running for each project
/// it used (started by the seed's edits, writing on its own clock: a checkpoint to the log a second
/// after a build, then the pass that regenerates it), which a test that writes rows of that store
/// directly can meet in a conflict; the copy has none, so such a test is the same on a slow engine
/// and a fast one, and a fault injected into the copy lands where the test says. The backup is one
/// snapshot of a store a keeper may be writing to, so the log it holds can end in an entry its
/// regeneration had not reached then (a checkpoint taken and not yet regenerated). So the copy
/// itself is regenerated, not the stack before the backup, which a keeper's checkpoint could follow
/// (issue #1525: the first catch-up on such a copy, a test's own `verify`, moved its cursor under
/// the test). With `aged` the copy is an old store: the index and its version row are taken away,
/// after it is regenerated and before its server is built.
async fn copy_of(stack: &Stack, aged: bool) -> Stack {
    copy_after(stack, aged, async {}).await
}

/// [`copy_of`], with `meanwhile` done to the stack's store just before the backup is taken: what a
/// shape keeper may write there at any moment.
async fn copy_after(stack: &Stack, aged: bool, meanwhile: impl Future<Output = ()>) -> Stack {
    meanwhile.await;
    let target = MemoryFiles::default();
    backup::backup(&stack.store, &stack.files, &target, "old")
        .await
        .unwrap();
    let (store, files) = (Memory::new(), MemoryFiles::default());
    backup::restore(&store, &files, &target, "old")
        .await
        .unwrap();
    let regen = regenerator_of(&store, &files, stack.builder);
    for project in PROJECTS {
        regen.catch_up_to_head(&i(project)).await.unwrap();
    }
    if aged {
        age(&store).await;
    }
    Stack {
        service: support::build(&store, &files, geometry(stack.builder).unwrap()),
        store,
        files,
        builder: stack.builder,
    }
}

/// How far regeneration of `project` stands in `store`, and how long its log is.
async fn standing(store: &Memory, project: &str) -> (u64, u64) {
    let mut snapshot = store.snapshot().await.unwrap();
    let cursor = Place::Regenerated {
        project: i(project),
    };
    let through: u64 = kit_store::read_row(&mut snapshot, &cursor.key())
        .await
        .unwrap()
        .unwrap_or(0);
    let head: u64 = kit_store::read_row(&mut snapshot, &Scope::Project(i(project)).head())
        .await
        .unwrap()
        .unwrap_or(0);
    (through, head)
}

/// An entry the log of the seeded project takes and its regeneration has not reached, as a store
/// holds one from the moment a shape keeper's checkpoint is taken to the end of the pass that
/// regenerates it (`shapes::keep_up`): Anna's box `element` in the arch model, taken by an orderer
/// of the project's log alone, which starts no keeper and regenerates nothing. `counter` is this
/// writer's own, one more each time.
async fn taken_not_regenerated(stack: &Stack, element: &str, counter: u64) {
    let access = Arc::new(Access::new(
        stack.store.clone(),
        Cedar::new(POLICY, SCHEMA).unwrap(),
    ));
    let edition = geometry(stack.builder).unwrap().edition();
    let commands = ProjectCommands::new(stack.store.clone(), access, 30_000, edition);
    let log = Orderers::new(
        stack.store.clone(),
        Arc::new(commands),
        Arc::new(SystemClock),
        50,
    );
    let edit = Edit {
        person: i("anna"),
        client: i("a-writer-of-the-log"),
        counter,
        base: 0,
        target: i("arch-model"),
        cmd: "element.create".to_owned(),
        args: block(element, 6000, 500),
        author_ms: 0,
    };
    let scope = Scope::Project(i("example-1"));
    loop {
        match log.run(&scope, edit.clone()).await.unwrap() {
            Reply::Ack { .. } => return,
            Reply::Retry { .. } => {}
            Reply::Rejected { reason, .. } => panic!("{element}: {reason}"),
        }
    }
}

/// The copy `copy_of` hands over is regenerated to the end of its own log, though the store it was
/// copied from had an entry its regeneration had not reached when the backup was taken (made so
/// here, on a stack no keeper writes to, so that it is so every time): every project's cursor is at
/// its head, and a catch-up on the copy (`verify` begins with one) writes nothing, so what a test
/// reads of the copy stays true until the test writes. Issue #1525: the test of a marker behind the
/// cursor read the cursor of a copy that came one entry short, its own `verify` then regenerated
/// that entry, and the cursor it put one past what it had read was where the cursor already stood.
#[tokio::test(flavor = "multi_thread")]
async fn a_copy_is_regenerated_to_its_own_head_though_its_store_was_behind() {
    for builder in builders() {
        let quiet = Box::pin(copy_of(&seeded(builder).await, false)).await;
        for (aged, element, counter) in [(false, "T-7", 1), (true, "T-8", 2)] {
            let behind = taken_not_regenerated(&quiet, element, counter);
            let copy = Box::pin(copy_after(&quiet, aged, behind)).await;
            let (through, head) = standing(&quiet.store, "example-1").await;
            assert!(
                through < head,
                "aged {aged}: the store copied was behind its log"
            );
            for project in PROJECTS {
                let (through, head) = standing(&copy.store, project).await;
                assert_eq!(
                    through, head,
                    "aged {aged}: {project} regenerated to its head"
                );
            }
            let before = everything(&copy.store).await;
            for project in PROJECTS {
                let checked = regenerator(&copy).verify(&i(project)).await;
                if project == "example-1" {
                    assert_eq!(checked.is_ok(), !aged, "aged {aged}: {checked:?}");
                }
            }
            assert_eq!(
                everything(&copy.store).await,
                before,
                "aged {aged}: a catch-up on the copy writes nothing"
            );
            if !aged {
                let (pairs, _) = agree(&copy, "copied").await;
                assert!(
                    !displays_of(&pairs, element).is_empty(),
                    "{element} is built in the copy"
                );
            }
        }
    }
}

/// The seeded store as an old one (see [`copy_of`]).
async fn old_store(builder: Builder) -> Stack {
    let stack = seeded(builder).await;
    Box::pin(copy_of(&stack, true)).await
}

async fn is_ready(store: &Memory, project: &str) -> bool {
    let mut snapshot = store.snapshot().await.unwrap();
    display_index::ready(&mut snapshot, &i(project))
        .await
        .unwrap()
}

async fn wait_ready(store: &Memory, projects: &[&str]) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        let mut all = true;
        for project in projects {
            all &= is_ready(store, project).await;
        }
        if all {
            return;
        }
        assert!(std::time::Instant::now() < until, "not built: {projects:?}");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

/// A store with built rows and no index (an old store, as a server upgraded in place finds it)
/// answers the display route from the built rows, the same answers the index gives, also after an
/// edit has written some index rows (which are not trusted); `verify` fails on it; a build makes
/// the index exactly what a scan gives; and then the route and `verify` agree.
#[tokio::test(flavor = "multi_thread")]
async fn an_old_store_answers_from_the_built_rows_until_its_index_is_built() {
    for builder in builders() {
        let stack = seeded(builder).await;
        let project = i("example-1");
        route_matches(&stack, "new").await;
        assert!(regenerator(&stack).verify(&project).await.is_ok());

        // The same store as an old one, on a server of its own.
        let stack = Box::pin(copy_of(&stack, true)).await;
        assert!(!is_ready(&stack.store, "example-1").await);
        route_follows_scan(&stack, "old").await;
        let checked = regenerator(&stack).verify(&project).await;
        assert!(
            checked.as_ref().is_err_and(|why| why.contains("not built")),
            "{checked:?}"
        );

        // An edit after the upgrade writes the index rows of what it rebuilds, and that does not
        // make the index trusted: the displays of every other element are still served.
        edit(&stack, "element.create", block("T-1", 1000, 500)).await;
        assert!(!is_ready(&stack.store, "example-1").await);
        route_follows_scan(&stack, "old, edited").await;
        assert!(regenerator(&stack).verify(&project).await.is_err());

        let built = display_index::build(&stack.store, &project).await.unwrap();
        assert!(built.is_some());
        assert!(
            display_index::build(&stack.store, &project)
                .await
                .unwrap()
                .is_none(),
            "built once"
        );
        route_matches(&stack, "built").await;
        let (pairs, _) = agree(&stack, "built").await;
        assert!(!displays_of(&pairs, "T-1").is_empty());
        assert!(regenerator(&stack).verify(&project).await.is_ok());
        // And it goes on being kept.
        edit(&stack, "element.delete", json!({ "element": "T-1" })).await;
        route_matches(&stack, "then edited").await;
        assert!(regenerator(&stack).verify(&project).await.is_ok());
    }
}

/// No request starts a build: many requests for displays that are there and that are not, on a
/// store with no index, leave every key and value of the store as it was, and the index not built.
#[tokio::test(flavor = "multi_thread")]
async fn no_request_starts_a_build() {
    for builder in builders() {
        let old = Box::pin(old_store(builder)).await;
        let before = everything(&old.store).await;
        let shown = scan_shown(&old).await;
        for _ in 0..3 {
            for (person, project, model) in MODELS {
                for display in &shown[model] {
                    let (status, _, _) = answer(&old, person, project, model, display).await;
                    assert_eq!(status, StatusCode::OK);
                }
                let (status, _, _) = answer(&old, person, project, model, &"0".repeat(64)).await;
                assert_eq!(status, StatusCode::NOT_FOUND);
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert_eq!(everything(&old.store).await, before);
        assert!(!is_ready(&old.store, "example-1").await);
    }
}

/// `verify` finds an index that disagrees with the built rows: a row missing, a row no built row
/// names, and a row naming another record.
#[tokio::test(flavor = "multi_thread")]
async fn verify_finds_an_index_that_differs_from_the_built_rows() {
    // On a copy, which no shape keeper writes to while the test rewrites its rows (see `copy_of`).
    let stack = seeded(Builder::StandIn).await;
    let stack = Box::pin(copy_of(&stack, false)).await;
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

/// A build is chunks and a last transaction, and a conflict makes the one that met it start
/// again, not the build: with small chunks and two conflicts injected, the build finishes with
/// exactly two retries, as many chunks as the rows need, and a whole index. Too many conflicts at
/// one chunk give up with an error and leave the index not trusted. A project with no built rows
/// has no chunks, and a conflict in its last transaction is run again.
#[tokio::test(flavor = "multi_thread")]
async fn a_conflict_makes_one_chunk_start_again_and_not_the_build() {
    for builder in builders() {
        let old = Box::pin(old_store(builder)).await;
        let project = i("example-1");
        let mut snapshot = old.store.snapshot().await.unwrap();
        let rows = snapshot
            .scan(&list::built_all(&project))
            .await
            .unwrap()
            .len();
        assert!(rows > 7);

        for _ in 0..2 {
            old.store.inject(Fault::Conflict);
        }
        let stats = display_index::build_with(&old.store, &project, 7)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stats.rows, rows);
        assert_eq!(stats.chunks, rows.div_ceil(7));
        assert_eq!(stats.retries, 2);
        assert!(is_ready(&old.store, "example-1").await);
        route_matches(&old, "built in chunks").await;
        assert!(regenerator(&old).verify(&project).await.is_ok());

        // Eight conflicts at one chunk: an error, and nothing trusted.
        let again = i("riverside");
        for _ in 0..8 {
            old.store.inject(Fault::Conflict);
        }
        let gave_up = display_index::build_with(&old.store, &again, 7).await;
        assert!(
            matches!(gave_up, Err(StoreError::Unavailable(_))),
            "{gave_up:?}"
        );
        assert!(!is_ready(&old.store, "riverside").await);
        assert!(
            display_index::build_with(&old.store, &again, 7)
                .await
                .unwrap()
                .is_some()
        );
        assert!(is_ready(&old.store, "riverside").await);
    }

    // No built rows, a cursor, and a conflict in the last transaction.
    let store = Memory::new();
    let cursor = Place::Regenerated {
        project: i("empty-2"),
    };
    let mut txn = store.begin().await.unwrap();
    txn.put(cursor.key(), kit_store::to_row(&5_u64).unwrap())
        .await
        .unwrap();
    txn.commit().await.unwrap();
    store.inject(Fault::Conflict);
    let stats = display_index::build(&store, &i("empty-2"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (stats.rows, stats.chunks, stats.retries),
        (0, 0, 1),
        "{stats:?}"
    );
    let mut snapshot = store.snapshot().await.unwrap();
    assert!(
        display_index::ready(&mut snapshot, &i("empty-2"))
            .await
            .unwrap()
    );
}

/// A project that cannot be built waits longer each time (30 s, then double, to an hour), is
/// reported once when it starts failing and not again while the reason is the same, and the
/// projects that can be built are built the first time and never wait. Mended, it is built at its
/// next turn and reported once.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_that_fails_waits_longer_and_is_reported_once() {
    use display_index::Change;
    use std::time::Duration;
    for builder in builders() {
        let old = Box::pin(old_store(builder)).await;
        let riverside = i("riverside");
        let mut snapshot = old.store.snapshot().await.unwrap();
        let rows = snapshot.scan(&list::built_all(&riverside)).await.unwrap();
        let (damaged, good) = rows[0].clone();
        old.store.tamper(&damaged, Some(b"junk".to_vec()));

        let mut sweeper = display_index::Sweeper::new();
        let mut now = Duration::ZERO;
        let first = sweeper.sweep(&old.store, now).await.unwrap();
        let failing: Vec<&Change> = first
            .iter()
            .filter(|change| matches!(change, Change::Failing(..)))
            .collect();
        assert_eq!(failing.len(), 1, "{first:?}");
        assert!(matches!(failing[0], Change::Failing(id, _) if *id == riverside));
        let built = first
            .iter()
            .filter(|change| matches!(change, Change::Built(_)))
            .count();
        assert_eq!(built, 3, "{first:?}");
        assert_eq!(sweeper.attempts_of(&riverside), 1);
        assert_eq!(sweeper.wait_of(&riverside), Some(Duration::from_secs(30)));
        for project in ["example-1", "example-1-bridged", "riverside-bridged"] {
            assert!(is_ready(&old.store, project).await);
            assert_eq!(sweeper.wait_of(&i(project)), None);
        }
        // Before its time it is not tried; at its time it is, fails the same way, says nothing,
        // and waits twice as long.
        let mut waits = vec![30_u64];
        let early = sweeper
            .sweep(&old.store, now + Duration::from_secs(29))
            .await
            .unwrap();
        assert_eq!(early, []);
        assert_eq!(sweeper.attempts_of(&riverside), 1, "not tried early");
        for _ in 0..10 {
            now += sweeper.wait_of(&riverside).unwrap();
            let changes = sweeper.sweep(&old.store, now).await.unwrap();
            assert_eq!(changes, [], "the same reason is not reported again");
            waits.push(sweeper.wait_of(&riverside).unwrap().as_secs());
        }
        assert_eq!(
            waits,
            [30, 60, 120, 240, 480, 960, 1920, 3600, 3600, 3600, 3600]
        );
        assert_eq!(sweeper.attempts_of(&riverside), 11);

        // Mended, it is built when its turn comes, and reported once.
        old.store.tamper(&damaged, Some(good));
        now += sweeper.wait_of(&riverside).unwrap();
        let changes = sweeper.sweep(&old.store, now).await.unwrap();
        assert_eq!(changes, [Change::Built(riverside.clone())]);
        assert_eq!(sweeper.wait_of(&riverside), None);
        assert!(is_ready(&old.store, "riverside").await);
        assert_eq!(sweeper.sweep(&old.store, now).await.unwrap(), []);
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
        wait_ready(&old.store, &PROJECTS).await;
        route_matches(&old, "built in the background").await;
        assert!(regenerator(&old).verify(&i("example-1")).await.is_ok());
    }
}

/// A marker the index cannot trust is not trusted, and the route answers from the built rows: one
/// of another index version (as a different server wrote it) at the cursor, and one behind the
/// cursor (a server that does not keep the index ran a pass and rewrote a built row, which the
/// index does not have). A build makes it whole again.
#[tokio::test(flavor = "multi_thread")]
async fn a_marker_of_another_version_or_behind_the_cursor_is_not_trusted() {
    for builder in builders() {
        let stack = Box::pin(old_store(builder)).await;
        let project = i("example-1");
        assert!(
            display_index::build(&stack.store, &project)
                .await
                .unwrap()
                .is_some()
        );
        let marker_key = Place::ShownVersion {
            project: project.clone(),
        }
        .key();
        let cursor = Place::Regenerated {
            project: project.clone(),
        }
        .key();
        let mut snapshot = stack.store.snapshot().await.unwrap();
        let through: u64 = kit_store::read_row(&mut snapshot, &cursor)
            .await
            .unwrap()
            .unwrap();
        let held: display_index::Marker = kit_store::read_row(&mut snapshot, &marker_key)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            held,
            display_index::Marker {
                version: display_index::VERSION,
                through
            }
        );
        route_matches(&stack, "trusted").await;

        // Another version, at the cursor.
        let other = display_index::Marker {
            version: display_index::VERSION + 1,
            through,
        };
        let mut txn = stack.store.begin().await.unwrap();
        txn.put(marker_key.clone(), kit_store::to_row(&other).unwrap())
            .await
            .unwrap();
        txn.commit().await.unwrap();
        assert!(!is_ready(&stack.store, "example-1").await);
        route_follows_scan(&stack, "another version").await;
        assert!(regenerator(&stack).verify(&project).await.is_err());
        assert!(
            display_index::build(&stack.store, &project)
                .await
                .unwrap()
                .is_some()
        );
        route_matches(&stack, "rebuilt").await;

        // A pass by a server that does not keep the index: it removes a built row and moves
        // the cursor on, and writes no marker.
        let built = Place::Built {
            project: project.clone(),
            document: i("arch-model"),
            element: i("W-101"),
        };
        let mut txn = stack.store.begin().await.unwrap();
        txn.delete(built.key()).await.unwrap();
        txn.put(cursor, kit_store::to_row(&(through + 1)).unwrap())
            .await
            .unwrap();
        txn.commit().await.unwrap();
        assert!(!is_ready(&stack.store, "example-1").await);
        route_follows_scan(&stack, "behind the cursor").await;
        let stats = display_index::build(&stack.store, &project)
            .await
            .unwrap()
            .unwrap();
        assert!(
            stats.stale >= 1,
            "the removed wall's index rows went: {stats:?}"
        );
        let (pairs, _) = agree(&stack, "after the pass").await;
        assert!(
            displays_of(&pairs, "W-101").is_empty(),
            "its stale rows went"
        );
        route_follows_scan(&stack, "after the pass").await;
    }
}

/// A backup taken before the index existed, restored into an empty store, is an old store: the
/// route answers from the built rows until the index is built.
#[tokio::test(flavor = "multi_thread")]
async fn a_restore_from_a_backup_taken_before_the_index_answers_from_the_built_rows() {
    for builder in builders() {
        let restored = Box::pin(old_store(builder)).await;
        let project = i("example-1");
        route_follows_scan(&restored, "restored").await;
        assert!(regenerator(&restored).verify(&project).await.is_err());

        let mut sweeper = display_index::Sweeper::new();
        let changes = sweeper
            .sweep(&restored.store, std::time::Duration::ZERO)
            .await
            .unwrap();
        assert!(changes.contains(&display_index::Change::Built(project.clone())));
        route_matches(&restored, "built").await;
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

/// Builders of one project that run together (servers starting at once) leave one whole index:
/// each ends without error and what is stored is what a scan gives.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn builds_racing_leave_one_whole_index() {
    for builder in builders() {
        let old = Box::pin(old_store(builder)).await;
        let project = i("example-1");
        let mut racers = Vec::new();
        for _ in 0..4 {
            let (store, project) = (old.store.clone(), project.clone());
            racers.push(tokio::spawn(async move {
                // Builders of one project conflict on its build row, and one that is refused
                // eight times gives up with an error, to be tried again later, as a sweep does.
                for _ in 0..50 {
                    match display_index::build_with(&store, &project, 5).await {
                        Err(StoreError::Unavailable(_)) => {}
                        done => return done,
                    }
                }
                panic!("never built");
            }));
        }
        let mut built = 0;
        for racer in racers {
            if racer.await.unwrap().unwrap().is_some() {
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

/// What a test lands at one point of a build.
enum Act {
    /// An edit by Anna to a model.
    Edit(&'static str, &'static str, Value),
    /// The project rebuilt from its log, as `spare-server regenerate` does it.
    Rebuild,
}

/// Lands each of its acts, once, at its phase of a build.
struct Script {
    stack: Arc<Stack>,
    acts: Mutex<Vec<(Phase, Act)>>,
}

impl Script {
    fn new(stack: &Arc<Stack>, acts: Vec<(Phase, Act)>) -> Self {
        Self {
            stack: stack.clone(),
            acts: Mutex::new(acts),
        }
    }
}

impl Between for Script {
    async fn at(&self, phase: Phase) {
        {
            let due: Vec<Act> = {
                let mut acts = self.acts.lock().unwrap();
                let (due, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut *acts)
                    .into_iter()
                    .partition(|(at, _)| *at == phase);
                *acts = kept;
                due.into_iter().map(|(_, act)| act).collect()
            };
            for act in due {
                match act {
                    Act::Edit(model, cmd, args) => edit_in(&self.stack, model, cmd, args).await,
                    Act::Rebuild => {
                        regenerator(&self.stack)
                            .rebuild(&i("example-1"))
                            .await
                            .unwrap();
                    }
                }
            }
        }
    }
}

/// After a build that an edit landed in, the index is whole: ready, equal to a scan, the route
/// follows the scan, `verify` agrees.
async fn whole_after(stack: &Stack, step: &str) -> Pairs {
    assert!(is_ready(&stack.store, "example-1").await, "{step}: ready");
    route_matches(stack, step).await;
    assert!(regenerator(stack).verify(&i("example-1")).await.is_ok());
    agree(stack, step).await.0
}

/// An edit that lands between the steps of a build (after the first chunk, after the last, after
/// the stale rows are pruned, and inside the last transaction after it read the cursor) is in the
/// index when the build ends: an element it makes is indexed, one it removes is not. Inside the
/// last transaction it makes that transaction run again, because the cursor it read moved: the
/// build ends with the marker at the new cursor, and not behind it.
#[tokio::test(flavor = "multi_thread")]
async fn an_edit_landing_between_the_steps_of_a_build_leaves_it_whole() {
    for builder in builders() {
        for phase in [
            Phase::ChunkDone(1),
            Phase::Chunked,
            Phase::Pruned,
            Phase::MarkRead,
        ] {
            let old = Arc::new(Box::pin(old_store(builder)).await);
            let project = i("example-1");
            let script = Script::new(
                &old,
                vec![
                    (
                        phase,
                        Act::Edit("arch-model", "element.create", block("T-9", 1000, 500)),
                    ),
                    (
                        phase,
                        Act::Edit(
                            "arch-model",
                            "element.delete",
                            json!({ "element": "W-201" }),
                        ),
                    ),
                ],
            );
            let stats = display_index::build_between(
                &old.store,
                &project,
                7,
                &display_index::Unlimited,
                &script,
            )
            .await
            .unwrap()
            .unwrap();
            let step = format!("{phase:?}");
            let pairs = whole_after(&old, &step).await;
            assert!(!displays_of(&pairs, "T-9").is_empty(), "{step}");
            assert!(displays_of(&pairs, "W-201").is_empty(), "{step}");
            if phase == Phase::MarkRead {
                assert!(stats.retries >= 1, "{step}: {stats:?}");
            }
        }
    }
}

/// A rebuild of the project that commits while a chunk has read built rows and not yet committed
/// makes that chunk run again, and the build ends whole. The rebuild writes the very index rows the
/// chunk does here (it builds what the chunk read), so this does not show that the build row is
/// what the two collide on; `a_rebuild_that_names_other_displays_still_makes_the_chunk_start_again`
/// does.
#[tokio::test(flavor = "multi_thread")]
async fn a_rebuild_during_a_build_makes_the_chunk_start_again() {
    for builder in builders() {
        let old = Arc::new(Box::pin(old_store(builder)).await);
        let project = i("example-1");
        let script = Script::new(&old, vec![(Phase::ChunkRead(1), Act::Rebuild)]);
        let stats = display_index::build_between(
            &old.store,
            &project,
            7,
            &display_index::Unlimited,
            &script,
        )
        .await
        .unwrap()
        .unwrap();
        assert!(stats.retries >= 1, "{stats:?}");
        whole_after(&old, "rebuilt during a chunk").await;
    }
}

/// Gives every display of every built row of a project another name, as built rows would hold
/// that another builder had made: nothing a rebuild writes names one of them.
async fn rename_displays(store: &Memory, project: &Id) {
    let mut txn = store.begin().await.unwrap();
    let mut n = 0_u64;
    for (key, value) in txn.scan(&list::built_all(project)).await.unwrap() {
        let mut row: BuiltElement = from_row(&value).unwrap();
        if let BuiltResult::Shape { displays, .. } = &mut row.result {
            for display in displays {
                n += 1;
                display.id = i(&format!("{n:064x}"));
            }
        }
        txn.put(key, kit_store::to_row(&row).unwrap())
            .await
            .unwrap();
    }
    txn.commit().await.unwrap();
}

/// A rebuild of the project that commits while a chunk has read built rows, and the rows it builds
/// name other displays than the ones the chunk read, still makes that chunk run again. The chunk's
/// index rows and the rebuild's then share no key, so the only thing both write is the build row
/// (the chunk puts it, the rebuild deletes it). Take that write out of the chunk and the chunk
/// commits index rows of displays no built row names, which only the pass for stale rows finds
/// (`stale` would not be 0), and no chunk is run again (`retries` would be 0).
#[tokio::test(flavor = "multi_thread")]
async fn a_rebuild_that_names_other_displays_still_makes_the_chunk_start_again() {
    for builder in builders() {
        let old = Arc::new(Box::pin(old_store(builder)).await);
        let project = i("example-1");
        rename_displays(&old.store, &project).await;
        let script = Script::new(&old, vec![(Phase::ChunkRead(1), Act::Rebuild)]);
        let stats = display_index::build_between(
            &old.store,
            &project,
            7,
            &display_index::Unlimited,
            &script,
        )
        .await
        .unwrap()
        .unwrap();
        assert!(stats.retries >= 1, "{stats:?}");
        assert_eq!(
            stats.stale, 0,
            "nothing of the first read was committed: {stats:?}"
        );
        whole_after(&old, "rebuilt to other displays during a chunk").await;
    }
}

/// The arch model's pairs from its built rows, with no look at the index but for the record each
/// of its rows carries.
async fn scanned(stack: &Stack) -> Pairs {
    let mut snapshot = stack.store.snapshot().await.unwrap();
    scanned_and_indexed(&mut snapshot, &i("example-1"), &i("arch-model"))
        .await
        .0
}

/// Edits that land inside a chunk, after it has read built rows and written their index rows and
/// before it commits: an element moved (it is built again from another record, to the same
/// display), one reshaped (to another display), one made and one taken away. The pass writes its
/// own index rows for each, so the chunk's rows of the same keys are refused at the commit and the
/// chunk runs again from the new rows; were they not, the chunk would commit the first read's
/// record over the pass's. The index equals a full scan afterwards, record by record.
#[tokio::test(flavor = "multi_thread")]
async fn an_edit_landing_inside_a_chunk_makes_the_chunk_start_again() {
    for builder in builders() {
        let old = Box::pin(old_store(builder)).await;
        edit(&old, "element.create", block("T-3", 1000, 500)).await;
        edit(&old, "element.create", block("T-4", 3000, 500)).await;
        let before = scanned(&old).await;
        let first = displays_of(&before, "T-3");
        assert!(!first.is_empty());
        assert_eq!(displays_of(&before, "T-4"), first, "one shape, one display");
        let old = Arc::new(old);
        let moved = json!({ "element": "T-4", "placement": { "x": 2000, "y": 100, "z": 0 } });
        let reshaped = json!({ "element": "T-3", "recipe": block_recipe(700) });
        let at = Phase::ChunkRead(1);
        let script = Script::new(
            &old,
            vec![
                (at, Act::Edit("arch-model", "element.move", moved)),
                (at, Act::Edit("arch-model", "element.set", reshaped)),
                (
                    at,
                    Act::Edit("arch-model", "element.create", block("T-9", 5000, 500)),
                ),
                (
                    at,
                    Act::Edit(
                        "arch-model",
                        "element.delete",
                        json!({ "element": "W-201" }),
                    ),
                ),
            ],
        );
        // One chunk holds the whole model, so every edit lands in the chunk that read its row.
        let stats = display_index::build_between(
            &old.store,
            &i("example-1"),
            display_index::CHUNK,
            &display_index::Unlimited,
            &script,
        )
        .await
        .unwrap()
        .unwrap();
        assert!(stats.retries >= 1, "{stats:?}");
        assert_eq!(stats.chunks, 1, "{stats:?}");
        let pairs = whole_after(&old, "edited inside a chunk").await;
        assert_eq!(displays_of(&pairs, "T-4"), first, "moved: the same display");
        let wider = displays_of(&pairs, "T-3");
        assert!(!wider.is_empty() && wider.is_disjoint(&first), "{wider:?}");
        assert!(!displays_of(&pairs, "T-9").is_empty());
        assert!(displays_of(&pairs, "W-201").is_empty());
    }
}

/// A call to the store that does not answer in time is given up, and the build ends with an error
/// and nothing trusted; the limit is by the runtime's timer.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_that_never_returns_is_given_up() {
    /// Never comes back from the last transaction.
    struct Hangs;
    impl Between for Hangs {
        async fn at(&self, phase: Phase) {
            if phase == Phase::MarkRead {
                std::future::pending::<()>().await;
            }
        }
    }
    let old = Box::pin(old_store(Builder::StandIn)).await;
    let limit = Within(std::time::Duration::from_millis(200));
    let answer = display_index::build_between(&old.store, &i("example-1"), 7, &limit, &Hangs).await;
    assert!(
        matches!(&answer, Err(StoreError::Unavailable(why)) if why.contains("in time")),
        "{answer:?}"
    );
    assert!(!is_ready(&old.store, "example-1").await);
    // And a call that does come back is not touched.
    let done = limit.call(async { Ok::<_, StoreError>(5) }).await.unwrap();
    assert_eq!(done, 5);
}

/// The builder's task is supervised: when it panics it is started again after a wait that
/// doubles, and each time is told.
#[tokio::test(flavor = "multi_thread")]
async fn a_panic_in_the_builder_starts_it_again_after_a_wait() {
    let runs = Arc::new(AtomicUsize::new(0));
    let told = Arc::new(Mutex::new(Vec::new()));
    let work = {
        let runs = runs.clone();
        move || {
            let runs = runs.clone();
            async move {
                assert!(runs.fetch_add(1, Ordering::SeqCst) >= 2, "injected");
                std::future::pending::<()>().await;
            }
        }
    };
    let began = std::time::Instant::now();
    let supervisor = tokio::spawn(supervise(
        work,
        Waits {
            first: std::time::Duration::from_millis(50),
            longest: std::time::Duration::from_millis(400),
        },
        {
            let told = told.clone();
            move |how| told.lock().unwrap().push(how.to_owned())
        },
    ));
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while runs.load(Ordering::SeqCst) < 3 {
        assert!(
            std::time::Instant::now() < until,
            "it was not started again"
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    supervisor.abort();
    assert_eq!(*told.lock().unwrap(), ["panicked", "panicked"]);
    // The first wait was 50 ms and the second twice that.
    assert!(began.elapsed() >= std::time::Duration::from_millis(150));
}

/// Aborting the supervisor stops the task it is running as well: that task does not go on running
/// with nothing to say that it ended or to start it again, and nothing starts it again.
#[tokio::test(flavor = "multi_thread")]
async fn aborting_the_supervisor_stops_its_task_too() {
    /// Says when the task that holds it is gone, however it went.
    struct Gone(Arc<AtomicBool>);
    impl Drop for Gone {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }
    let runs = Arc::new(AtomicUsize::new(0));
    let gone = Arc::new(AtomicBool::new(false));
    let work = {
        let (runs, gone) = (runs.clone(), gone.clone());
        move || {
            let (runs, gone) = (runs.clone(), gone.clone());
            async move {
                let _held = Gone(gone);
                runs.fetch_add(1, Ordering::SeqCst);
                std::future::pending::<()>().await;
            }
        }
    };
    let supervisor = tokio::spawn(supervise(
        work,
        Waits {
            first: std::time::Duration::from_millis(50),
            longest: std::time::Duration::from_millis(400),
        },
        |_| {},
    ));
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while runs.load(Ordering::SeqCst) < 1 {
        assert!(std::time::Instant::now() < until, "it was not started");
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(!gone.load(Ordering::SeqCst));
    supervisor.abort();
    assert!(supervisor.await.unwrap_err().is_cancelled());
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !gone.load(Ordering::SeqCst) {
        assert!(
            std::time::Instant::now() < until,
            "the supervisor's task went on running"
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    // Nothing starts it again, though the first wait is long past.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(runs.load(Ordering::SeqCst), 1);
}

/// This server's task that builds the indexes is started once: a second call starts no second.
#[tokio::test(flavor = "multi_thread")]
async fn the_builder_is_started_once_for_a_server() {
    let old = Box::pin(old_store(Builder::StandIn)).await;
    assert!(old.service.keep_display_indexes());
    assert!(!old.service.keep_display_indexes());
    assert!(!old.service.keep_display_indexes());
    wait_ready(&old.store, &PROJECTS).await;
}

/// Index rows that no built row stands behind are deleted a page at a time, however many: thirty
/// rows of elements that do not exist, with pages of seven.
#[tokio::test(flavor = "multi_thread")]
async fn stale_index_rows_are_pruned_a_page_at_a_time() {
    for builder in builders() {
        let old = Box::pin(old_store(builder)).await;
        let project = i("example-1");
        let mut txn = old.store.begin().await.unwrap();
        for n in 0..30 {
            let stale = Place::Shown {
                project: project.clone(),
                document: i("arch-model"),
                display: i(&format!("{n:064x}")),
                element: i(&format!("gone-{n}")),
            };
            txn.put(stale.key(), kit_store::to_row(&"x").unwrap())
                .await
                .unwrap();
        }
        txn.commit().await.unwrap();
        let stats = display_index::build_with(&old.store, &project, 7)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stats.stale, 30, "{stats:?}");
        whole_after(&old, "pruned").await;
    }
}
