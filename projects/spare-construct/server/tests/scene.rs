//! The model by cell for the 3D view (piece A112): the two routes' service calls, in-process on
//! the test store, on the stand-in builder and, with `--features kernel`, on the kernel's too.
//! The seed's arch model has walls on two levels and doors; a door is hosted on a wall here, the
//! cases at the edge are cells with nothing, a hash not stored, a person off the team, and a row
//! written before the seat was kept.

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

use axum::http::header;
use construct_model::geometry::Display;
use construct_model::keys::{Place, list};
use construct_model::rows::{BuiltElement, BuiltResult};
use kit_core::Id;
use kit_store::memory::{Memory, MemoryFiles};
use kit_store::{Kv, Txn, read_row, scan_rows, to_row};
use serde_json::{Value, json};
use spare_server::geometry::{Builder, geometry};
use spare_server::scene_cells::{CellsView, MOST_CELLS, SceneElement, parse_cells};
use spare_server::scene_display::kept_for_ever;
use spare_server::seed::seed;
use spare_server::service::{Refusal, Service};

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

/// Every cell the arch model's walls and doors stand in (5 m cells, from -25 mm to 12 025 mm along
/// x and up to 7 900 mm along y).
fn arch_cells() -> Vec<(i64, i64)> {
    (-1..=2)
        .flat_map(|x| (0..=1).map(move |y| (x, y)))
        .collect()
}

fn refused<T: std::fmt::Debug>(answer: Result<T, Refusal>) -> bool {
    answer
        .err()
        .is_some_and(|refusal| matches!(refusal, Refusal::Refused(_)))
}

fn find<'a>(view: &'a CellsView, id: &str) -> &'a SceneElement {
    view.elements
        .iter()
        .find(|element| element.id == id)
        .unwrap_or_else(|| panic!("{id} is not listed"))
}

async fn arch(stack: &Stack, cells: &[(i64, i64)]) -> CellsView {
    stack
        .service
        .scene_cells(&i("anna"), &i("example-1"), &i("arch-model"), cells)
        .await
        .unwrap()
}

/// Walls on two levels and a door come back with their levels and heights, their seats, their
/// bodies and their displays by hash; a door hosted on a wall is listed where its wall seats it;
/// each display is served by its hash and is the one `/shape/<id>` gives; the list is in ID order
/// with each element once.
#[tokio::test(flavor = "multi_thread")]
async fn the_model_by_cell_lists_every_level_with_its_seats_and_displays() {
    for builder in builders() {
        let stack = seeded(builder).await;
        let s = &stack.service;
        let (anna, project, model) = (i("anna"), i("example-1"), i("arch-model"));
        let wall = s
            .shape(&anna, &project, &model, &i("W-101"), None)
            .await
            .unwrap();
        let BuiltResult::Shape { names, .. } = &wall.built.result else {
            panic!("a wall builds");
        };
        let face = names.iter().find(|n| n.role == "exterior").unwrap();
        let door = json!({ "element": "D-900", "host": "W-101", "face": face.name,
                           "along": "1200 mm",
                           "recipe": { "owner": "construct", "schema": 1, "op": "door.single",
                                       "op_version": 1,
                                       "args": { "width": 900, "thickness": 300,
                                                 "height": 2100, "axis": "x" } } });
        s.edit(&anna, &project, &model, "hosted.place", door)
            .await
            .unwrap();
        s.regenerate(&project).await.unwrap();

        let view = arch(&stack, &arch_cells()).await;
        let ids: Vec<&str> = view.elements.iter().map(|e| e.id.as_str()).collect();
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(ids, sorted, "in ID order, each once");

        let (low, high) = (find(&view, "W-101"), find(&view, "W-201"));
        assert_eq!((low.kind.as_str(), high.kind.as_str()), ("wall", "wall"));
        assert_eq!(low.level.as_deref(), Some("1"));
        assert_eq!(high.level.as_deref(), Some("2"));
        assert!(low.elevation.is_some() && high.elevation.is_some());
        assert_ne!(low.elevation, high.elevation, "Level 2 stands higher");
        assert_eq!(find(&view, "D-102").kind, "door");
        assert_eq!(find(&view, "D-202").level.as_deref(), Some("2"));
        assert!(view.elements.iter().all(|e| e.seated));
        assert!(view.through > 0);

        // The hosted door sits where its wall and its offset seat it.
        let hosted = find(&view, "D-900");
        assert_eq!(hosted.kind, "door");
        assert_ne!(hosted.placement, find(&view, "D-102").placement);
        assert!(
            (-25..=12_025).contains(&hosted.placement.whole_mm().unwrap()[0]),
            "{:?}",
            hosted.placement
        );
        // The door's own record keeps where it was placed; moving its wall moves its seat and
        // writes no door.
        let placed = hosted.placement;
        let moved = json!({ "element": "W-101", "placement": { "x": 100, "y": 0, "z": 0 } });
        s.edit(&anna, &project, &model, "element.move", moved)
            .await
            .unwrap();
        s.regenerate(&project).await.unwrap();
        let later = arch(&stack, &arch_cells()).await;
        let door = find(&later, "D-900");
        assert!(door.seated);
        let [x, y, z] = placed.whole_mm().unwrap();
        assert_eq!(door.placement.whole_mm(), Some([x + 100, y, z]));
        let pieces = s
            .kind(&anna, &project, &model, &i("door"))
            .await
            .unwrap()
            .pieces;
        let record = s
            .record(&anna, &project, &model, &i(&pieces["D-900"]))
            .await
            .unwrap();
        assert_eq!(record.placement, placed, "no door was written");
        let view = later;

        // What the row holds is what the route says, and what /shape says of the displays.
        for element in &view.elements {
            let shown = s
                .shape(&anna, &project, &model, &i(&element.id), None)
                .await
                .unwrap();
            let BuiltResult::Shape {
                body,
                bounds,
                displays,
                ..
            } = shown.built.result
            else {
                panic!("{} builds", element.id);
            };
            assert_eq!(element.body, body.to_string());
            assert_eq!(element.bounds, bounds);
            assert_eq!(element.displays, displays);
            assert_eq!(Some(element.placement), shown.built.placement);
            assert_ne!(element.displays.len(), 0);
        }
        for shown in &find(&view, "W-101").displays {
            let bytes = s
                .scene_display(&anna, &project, &model, &shown.id)
                .await
                .unwrap();
            let display: Display = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(display.lod, shown.lod);
            assert_eq!(display.deviation, shown.deviation);
            let stored = s
                .shape(&anna, &project, &model, &i("W-101"), Some(shown.lod))
                .await
                .unwrap();
            assert_eq!(stored.display, Some(display));
        }
    }
}

/// A cell with nothing in it, cells far from the model, and no cells at all give an empty list,
/// not an error; a request that is not cells, or too many, is refused in words.
#[tokio::test(flavor = "multi_thread")]
async fn cells_with_nothing_give_an_empty_list_and_bad_cells_are_refused() {
    let stack = seeded(Builder::StandIn).await;
    let none = arch(&stack, &[(500, 500), (-500, 3)]).await;
    assert_eq!(none.elements.len(), 0);
    assert!(none.through > 0);
    assert_eq!(arch(&stack, &[]).await.elements.len(), 0);
    // One cell holds only what stands in it.
    let one = arch(&stack, &[(0, 0)]).await;
    assert_ne!(one.elements.len(), 0);
    assert!(one.elements.len() < arch(&stack, &arch_cells()).await.elements.len());

    assert_eq!(parse_cells("0:0,-1:2,0:0").unwrap(), vec![(-1, 2), (0, 0)]);
    assert_eq!(parse_cells("").unwrap().len(), 0);
    for bad in ["0", "a:b", "1:", "1:2:3", "1.5:2"] {
        assert!(
            matches!(parse_cells(bad), Err(Refusal::Bad(_))),
            "{bad} is not a cell"
        );
    }
    let many: Vec<String> = (0..=MOST_CELLS).map(|x| format!("{x}:0")).collect();
    assert!(matches!(parse_cells(&many.join(",")), Err(Refusal::Bad(_))));
    assert_eq!(parse_cells(&many[1..].join(",")).unwrap().len(), MOST_CELLS);
}

/// A hash nothing is stored under is not found, and so is the hash of a body (a body is not a
/// display); what is served is kept for ever, and an error is not.
#[tokio::test(flavor = "multi_thread")]
async fn a_hash_not_stored_is_not_found_and_a_display_is_kept_for_ever() {
    let stack = seeded(Builder::StandIn).await;
    let s = &stack.service;
    let (anna, project, model) = (i("anna"), i("example-1"), i("arch-model"));
    let nothing = i(&"0".repeat(64));
    assert!(matches!(
        s.scene_display(&anna, &project, &model, &nothing).await,
        Err(Refusal::NotFound)
    ));
    let view = arch(&stack, &arch_cells()).await;
    let body = i(&find(&view, "W-101").body);
    assert!(matches!(
        s.scene_display(&anna, &project, &model, &body).await,
        Err(Refusal::NotFound)
    ));

    let shown = &find(&view, "W-101").displays[0];
    let bytes = s
        .scene_display(&anna, &project, &model, &shown.id)
        .await
        .unwrap();
    let answer = kept_for_ever(bytes.clone());
    let header = |name| answer.headers().get(name).unwrap().to_str().unwrap();
    assert_eq!(header(header::CONTENT_TYPE), "application/json");
    assert_eq!(
        header(header::CACHE_CONTROL),
        "private, max-age=31536000, immutable"
    );
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(value["mesh"].is_object());
}

/// Every display the built rows of a model refer to.
async fn displays_of(stack: &Stack, project: &Id, model: &Id) -> Vec<Id> {
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let built: Vec<BuiltElement> = scan_rows(&mut snapshot, &list::built(project, model))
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
        .collect()
}

/// A display is stored once for the whole project, but the route answers only a hash that one of
/// the named model's own built rows refers to, as `/record/<hash>` does: a reader of the arch
/// model who names a display that only the interiors model uses gets exactly what a hash nothing
/// is stored under gets, while the interiors model itself serves it.
#[tokio::test(flavor = "multi_thread")]
async fn another_models_display_is_answered_like_an_unknown_hash() {
    for builder in builders() {
        let stack = seeded(builder).await;
        let s = &stack.service;
        let (anna, project) = (i("anna"), i("example-1"));
        let (arch_model, interiors) = (i("arch-model"), i("interiors-model"));
        let arch_displays = displays_of(&stack, &project, &arch_model).await;
        let only_interiors: Vec<Id> = displays_of(&stack, &project, &interiors)
            .await
            .into_iter()
            .filter(|hash| !arch_displays.contains(hash))
            .collect();
        assert!(
            !only_interiors.is_empty(),
            "the seed has a display the interiors model alone uses"
        );
        let unknown = i(&"0".repeat(64));
        for hash in &only_interiors {
            // The model that holds the display serves it.
            assert!(
                s.scene_display(&anna, &project, &interiors, hash)
                    .await
                    .is_ok()
            );
            // Another model of the project does not, and says what it says of an unknown hash.
            let other = s.scene_display(&anna, &project, &arch_model, hash).await;
            let none = s
                .scene_display(&anna, &project, &arch_model, &unknown)
                .await;
            assert!(matches!(other, Err(Refusal::NotFound)), "{other:?}");
            assert!(matches!(none, Err(Refusal::NotFound)), "{none:?}");
        }
        // The arch model still serves each of its own.
        for hash in &arch_displays {
            assert!(
                s.scene_display(&anna, &project, &arch_model, hash)
                    .await
                    .is_ok()
            );
        }
    }
}

/// A person off the team gets neither route, and a person who is not signed in as anyone gets
/// nothing either.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_off_the_team_reaches_either_route() {
    let stack = seeded(Builder::StandIn).await;
    let s = &stack.service;
    let (dan, project, model) = (i("dan"), i("example-1"), i("arch-model"));
    let view = arch(&stack, &arch_cells()).await;
    let shown = find(&view, "W-101").displays[0].id.clone();
    assert!(refused(
        s.scene_cells(&dan, &project, &model, &arch_cells()).await
    ));
    assert!(refused(
        s.scene_display(&dan, &project, &model, &shown).await
    ));
    assert!(refused(
        s.scene_cells(&i("nobody"), &project, &model, &arch_cells())
            .await
    ));
    // A model of a project the person is not in is no better.
    assert!(
        s.scene_cells(&i("anna"), &i("no-such-project"), &model, &arch_cells())
            .await
            .is_err()
    );
}

/// A built row written before the seat was kept (its `placement` left out) is listed at its
/// record's own placement, with `seated` false; the rest of what it says is unchanged.
#[tokio::test(flavor = "multi_thread")]
async fn a_row_from_before_the_seat_was_kept_is_listed_at_its_records_placement() {
    let stack = seeded(Builder::StandIn).await;
    let (project, model) = (i("example-1"), i("arch-model"));
    let before = arch(&stack, &arch_cells()).await;
    let door = find(&before, "D-102");
    assert!(door.seated);

    let place = Place::Built {
        project: project.clone(),
        document: model.clone(),
        element: i("D-102"),
    };
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let mut row: BuiltElement = read_row(&mut snapshot, &place.key())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.placement, Some(door.placement));
    row.placement = None;
    let mut txn = stack.store.begin().await.unwrap();
    txn.put(place.key(), to_row(&row).unwrap()).await.unwrap();
    txn.commit().await.unwrap();

    let after = arch(&stack, &arch_cells()).await;
    let old = find(&after, "D-102");
    assert!(!old.seated);
    // The seed's doors are hosted on nothing, so the record's own placement is the seat.
    assert_eq!(old.placement, door.placement);
    assert_eq!(
        (&old.id, &old.kind, &old.body, &old.displays, &old.elevation),
        (
            &door.id,
            &door.kind,
            &door.body,
            &door.displays,
            &door.elevation
        )
    );
    assert_eq!(after.elements.len(), before.elements.len());
    assert!(find(&after, "W-101").seated);
}
