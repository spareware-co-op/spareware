//! Which cells of a model have something in them (piece A118): the service call, in-process on the
//! test store, on the stand-in builder and, with `--features kernel`, on the kernel's too. The
//! seed's arch model stands on two levels; the answer is judged against the built rows, which
//! carry each element's cells independently of the area index the route scans.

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

use construct_model::keys::{Place, list};
use construct_model::rows::{BuiltElement, BuiltResult};
use kit_core::Id;
use kit_store::memory::{Memory, MemoryFiles};
use kit_store::{Key, Kv, Prefix, Reader, StoreError, Txn, scan_rows};
use spare_server::geometry::{Builder, geometry};
use spare_server::scene_cells::MOST_CELLS;
use spare_server::scene_occupied::{BANDS, read_cells};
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

/// The cells every built row of a model names, by the rows themselves.
async fn built_cells(stack: &Stack, model: &Id) -> BTreeSet<(i64, i64)> {
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let rows: Vec<BuiltElement> = scan_rows(&mut snapshot, &list::built(&i("example-1"), model))
        .await
        .unwrap();
    rows.into_iter().flat_map(|row| row.cells).collect()
}

/// The cells come back sorted, each once, and are exactly the cells the model's built rows name;
/// asking `/cells` for them lists every element the model built, which is the whole model.
#[tokio::test(flavor = "multi_thread")]
async fn the_occupied_cells_are_the_cells_of_every_built_element() {
    for builder in builders() {
        let stack = seeded(builder).await;
        let s = &stack.service;
        let (anna, project) = (i("anna"), i("example-1"));
        for model in ["arch-model", "interiors-model"] {
            let model = i(model);
            let found = s.scene_occupied(&anna, &project, &model).await.unwrap();
            let expected = built_cells(&stack, &model).await;
            assert!(!expected.is_empty(), "{model} has elements in the seed");
            let mut sorted = found.cells.clone();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(found.cells, sorted, "{model}: in order, each once");
            assert_eq!(
                found.cells.iter().copied().collect::<BTreeSet<_>>(),
                expected,
                "{model}: the cells its built rows name"
            );
            assert!(found.through > 0, "regeneration has run");

            // Asked for in the groups the cells route takes, they list every built element.
            let mut listed = BTreeSet::new();
            for group in found.cells.chunks(MOST_CELLS) {
                let view = s.scene_cells(&anna, &project, &model, group).await.unwrap();
                listed.extend(view.elements.into_iter().map(|element| element.id));
            }
            let mut snapshot = stack.store.snapshot().await.unwrap();
            let rows: Vec<BuiltElement> = scan_rows(&mut snapshot, &list::built(&project, &model))
                .await
                .unwrap();
            let shapes = rows
                .iter()
                .filter(|row| matches!(row.result, BuiltResult::Shape { .. }))
                .count();
            assert_eq!(
                listed.len(),
                shapes,
                "{model}: the occupied cells reach every element"
            );
        }
    }
}

/// A person off the team is refused, as the cells route refuses them.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_off_the_team_learns_where_the_model_is() {
    let stack = seeded(Builder::StandIn).await;
    let s = &stack.service;
    let (project, model) = (i("example-1"), i("arch-model"));
    for person in ["dan", "nobody"] {
        let answer = s.scene_occupied(&i(person), &project, &model).await;
        assert!(
            matches!(answer, Err(Refusal::Refused(_))),
            "{person}: {answer:?}"
        );
    }
}

/// A reader that remembers the most rows any one read gave back.
struct Recording<R> {
    inner: R,
    reads: usize,
    biggest: usize,
}

impl<R: Reader> Recording<R> {
    fn note(&mut self, rows: usize) {
        self.reads += 1;
        self.biggest = self.biggest.max(rows);
    }
}

impl<R: Reader> Reader for Recording<R> {
    async fn get(&mut self, key: &Key) -> Result<Option<Vec<u8>>, StoreError> {
        self.inner.get(key).await
    }

    async fn scan(&mut self, prefix: &Prefix) -> Result<Vec<kit_store::Pair>, StoreError> {
        let rows = self.inner.scan(prefix).await?;
        self.note(rows.len());
        Ok(rows)
    }

    async fn scan_between(
        &mut self,
        from: &Key,
        to: &Key,
    ) -> Result<Vec<kit_store::Pair>, StoreError> {
        let rows = self.inner.scan_between(from, to).await?;
        self.note(rows.len());
        Ok(rows)
    }
}

/// The index is read in bands, not by one scan of everything: no read gives back more than a
/// band's rows (here a fraction of the index), the cells come out the same (negative and many-digit
/// x included, each element's several rows once), and a level's rows are read only for the levels
/// asked for.
#[tokio::test(flavor = "multi_thread")]
async fn the_index_is_read_in_bands_and_gives_every_cell() {
    let store = Memory::new();
    let (project, model, level) = (i("p"), i("m"), i("level-9"));
    let mut expected = BTreeSet::new();
    let mut txn = store.begin().await.unwrap();
    for x in -12_i64..=125 {
        for y in 0_i64..4 {
            expected.insert((x, y));
            for element in ["e1", "e2"] {
                let place = Place::Area {
                    project: project.clone(),
                    document: model.clone(),
                    level: level.clone(),
                    x,
                    y,
                    element: i(element),
                };
                txn.put(place.key(), b"1".to_vec()).await.unwrap();
            }
        }
    }
    // Rows of another level and of another model, which are not asked for.
    for (document, other) in [(&model, "level-8"), (&i("other"), "level-9")] {
        let place = Place::Area {
            project: project.clone(),
            document: document.clone(),
            level: i(other),
            x: 9999,
            y: 9999,
            element: i("e1"),
        };
        txn.put(place.key(), b"1".to_vec()).await.unwrap();
    }
    txn.commit().await.unwrap();

    let mut snapshot = store.snapshot().await.unwrap();
    let total = snapshot
        .scan(&list::level_area(&project, &model, &level))
        .await
        .unwrap()
        .len();
    assert_eq!(total, expected.len() * 2);
    let mut recording = Recording {
        inner: snapshot,
        reads: 0,
        biggest: 0,
    };
    let mut found = BTreeSet::new();
    read_cells(&mut recording, &project, &model, &[level], &mut found)
        .await
        .unwrap();
    assert_eq!(found, expected, "every cell, once");
    assert_eq!(
        recording.reads,
        BANDS.len(),
        "one read for each band of the level"
    );
    assert!(
        recording.biggest * 3 < total,
        "no read gave back more than a third of the index: {} of {total}",
        recording.biggest
    );
}
