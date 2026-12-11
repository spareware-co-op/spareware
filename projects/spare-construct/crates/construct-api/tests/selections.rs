//! Saved selections through the edit log, on the test store (A234): the commands, the records they
//! write (exactly what construct-selections writes), their refusals as the commands' results, a
//! selection's delete deleting one, undo and redo, an undo that would give two one name, the log
//! replayed, and no shape built for one.

// The crate denies these outside tests (Cargo.toml); clippy.toml's allow-*-in-tests settings don't
// reach helpers outside `#[test]` functions, and a broken helper must stop the test loudly.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_api::cloud::{Access, ProjectCommands};
use construct_model::element::Element;
use construct_model::geometry::Geometry;
use construct_model::keys::Place;
use construct_model::rows::{BuiltElement, Project, Team};
use construct_regen::regenerator::Regenerator;
use construct_regen::stand_in::Boxes;
use construct_selections::SelectionSet;
use kit_core::Id;
use kit_ops::{Decider, Edit, Question};
use kit_store::memory::{Memory, MemoryFiles};
use kit_store::{Kv, Reader, Scope, Txn, read_row, to_row};
use kit_sync::{Clock, Orderers, Reply, read_log, verify_log};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const DOCUMENT: &str = "doc";

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

/// Says yes. Access has tests of its own, in the server, against the real rules.
struct Yes;

impl Decider for Yes {
    fn decide(&self, _: &Question) -> Result<bool, String> {
        Ok(true)
    }
}

/// The orderer's time, set by the test, so a replay can run every edit at its recorded time.
struct Fixed(AtomicU64);

impl Clock for Fixed {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

struct Stack {
    store: Memory,
    orderers: Orderers<Memory, ProjectCommands<Memory, Yes>>,
    regen: Regenerator<Memory, MemoryFiles>,
    clock: Arc<Fixed>,
    next: AtomicU64,
}

impl Stack {
    /// A store with the rows the directory would have written, and no model yet.
    async fn bare() -> Self {
        let geometry: Arc<dyn Geometry> = Arc::new(Boxes);
        let store = Memory::new();
        let files = MemoryFiles::default();
        let access = Arc::new(Access::new(store.clone(), Yes));
        let commands = ProjectCommands::new(store.clone(), access, 30_000, geometry.edition());
        let clock = Arc::new(Fixed(AtomicU64::new(1_000_000)));
        let orderers = Orderers::new(store.clone(), Arc::new(commands), clock.clone(), 50);
        let regen = Regenerator::new(store.clone(), files, geometry)
            .with_bounds(construct_api::cloud::Tools::bounds());
        let mut txn = store.begin().await.unwrap();
        let project = Project {
            id: i("p"),
            name: "P".to_owned(),
            hub: i("h"),
        };
        txn.put(Place::Project(i("p")).key(), to_row(&project).unwrap())
            .await
            .unwrap();
        let team = Team {
            id: i("t"),
            name: "T".to_owned(),
        };
        let place = Place::Team {
            project: i("p"),
            team: i("t"),
        };
        txn.put(place.key(), to_row(&team).unwrap()).await.unwrap();
        txn.commit().await.unwrap();
        Self {
            store,
            orderers,
            regen,
            clock,
            next: AtomicU64::new(0),
        }
    }

    /// A model with two grid lines in it, G-A and G-B, to save.
    async fn new() -> Self {
        let stack = Self::bare().await;
        let args = json!({ "team": "t", "name": "Doc", "package": "Doc package" });
        stack.edit("model.add", args).await.unwrap();
        for (grid, x) in [("G-A", "0"), ("G-B", "6000")] {
            let line = json!({ "grid": grid, "name": null, "x0": x, "y0": "-1000", "x1": x, "y1": "9000" });
            stack.edit("grid.create", line).await.unwrap();
        }
        stack
    }

    async fn run(&self, edit: Edit) -> Result<u64, String> {
        match self
            .orderers
            .run(&Scope::Project(i("p")), edit)
            .await
            .unwrap()
        {
            Reply::Ack { seq, .. } => Ok(seq),
            Reply::Rejected { reason, .. } => Err(reason),
            Reply::Retry { .. } => Err("retry".to_owned()),
        }
    }

    async fn edit_as(&self, person: &str, cmd: &str, args: Value) -> Result<u64, String> {
        let n = self.next.fetch_add(1, Ordering::SeqCst);
        self.clock.0.fetch_add(10, Ordering::SeqCst);
        let edit = Edit {
            person: i(person),
            client: i(&format!("c{n}")),
            counter: 1,
            base: 0,
            target: i(DOCUMENT),
            cmd: cmd.to_owned(),
            args,
            author_ms: 0,
        };
        self.run(edit).await
    }

    async fn edit(&self, cmd: &str, args: Value) -> Result<u64, String> {
        self.edit_as("anna", cmd, args).await
    }

    async fn undo(&self, person: &str) -> Result<u64, String> {
        self.edit_as(person, "edit.undo", json!({})).await
    }

    async fn redo(&self, person: &str) -> Result<u64, String> {
        self.edit_as(person, "edit.redo", json!({})).await
    }

    /// The current record of an element, if it has one.
    async fn maybe(&self, id: &str) -> Option<Element> {
        let mut snapshot = self.store.snapshot().await.unwrap();
        let pointer = kit_store::Place::Piece {
            project: i("p"),
            document: i(DOCUMENT),
            piece: i(id),
        };
        let hash: Option<String> = read_row(&mut snapshot, &pointer.key()).await.unwrap();
        let record = kit_store::Place::Record {
            project: i("p"),
            hash: i(&hash?),
        };
        read_row(&mut snapshot, &record.key()).await.unwrap()
    }

    async fn record(&self, id: &str) -> Element {
        self.maybe(id).await.unwrap()
    }

    /// A saved selection as construct-selections reads its record.
    async fn set(&self, id: &str) -> SelectionSet {
        SelectionSet::from_record(&self.record(id).await).unwrap()
    }

    async fn built(&self, id: &str) -> Option<BuiltElement> {
        let place = Place::Built {
            project: i("p"),
            document: i(DOCUMENT),
            element: i(id),
        };
        let mut snapshot = self.store.snapshot().await.unwrap();
        read_row(&mut snapshot, &place.key()).await.unwrap()
    }

    /// Every row under a table of the project, as bytes.
    async fn rows(&self, table: &str) -> BTreeMap<String, Vec<u8>> {
        let mut snapshot = self.store.snapshot().await.unwrap();
        let prefix = Scope::Project(i("p")).table_prefix(table, &[]);
        snapshot
            .scan(&prefix)
            .await
            .unwrap()
            .into_iter()
            .map(|(key, value)| (key.as_str().to_owned(), value))
            .collect()
    }
}

fn save(set: &str, name: &str, members: &[&str]) -> Value {
    json!({ "selection": set, "name": name, "members": members })
}

#[tokio::test]
async fn a_saved_selection_is_made_through_the_log_as_construct_selections_writes_it() {
    let stack = Stack::new().await;
    stack
        .edit(
            "selection.save",
            save("S-1", "  Two grids ", &["G-B", "G-A", "G-B"]),
        )
        .await
        .unwrap();
    let expected = SelectionSet::new(i("S-1"), "Two grids", [i("G-A"), i("G-B")]).unwrap();
    assert_eq!(stack.record("S-1").await, expected.to_record(&i(DOCUMENT)));
    assert_eq!(stack.set("S-1").await, expected);
}

#[tokio::test]
async fn refusals_are_the_commands_result_in_construct_selections_words() {
    let stack = Stack::new().await;
    stack
        .edit("selection.save", save("S-1", "Two grids", &["G-A", "G-B"]))
        .await
        .unwrap();
    let before = stack.rows("piece").await;
    for (cmd, args, refusal) in [
        (
            "selection.save",
            save("S-2", " Two grids  ", &["G-A"]),
            "There is already a saved selection named \"Two grids\" in this model.",
        ),
        (
            "selection.save",
            save("S-2", "   ", &["G-A"]),
            "A saved selection needs a name.",
        ),
        (
            "selection.save",
            save("S-2", "Grids", &[]),
            "A saved selection needs at least one element.",
        ),
        (
            "selection.save",
            json!({ "selection": "S-2", "name": "Grids" }),
            "That edit needs the elements to save.",
        ),
        (
            "selection.save",
            json!({ "selection": "S-2", "members": ["G-A"] }),
            "That edit needs a name.",
        ),
        (
            "selection.save",
            json!({ "name": "Grids", "members": ["G-A"] }),
            "That edit needs a saved selection.",
        ),
        (
            "selection.save",
            save("S-2", "Grids", &["G-A", "G-Z"]),
            "There is no element G-Z in this model.",
        ),
        (
            "selection.save",
            save("S-2", "Grids", &["G A"]),
            "\"G A\" is not an element's ID.",
        ),
        (
            "selection.save",
            save("S-2", "Grids", &["S-1"]),
            "S-1 is not an element that can be chosen, so it can't be saved.",
        ),
        (
            "selection.save",
            save("G-A", "Grids", &["G-B"]),
            "That element already exists.",
        ),
        (
            "selection.save",
            save("S-1", "Grids", &["G-B"]),
            "That element already exists.",
        ),
        (
            "selection.rename",
            json!({ "selection": "S-9", "name": "Grids" }),
            "There is no saved selection S-9 in this model.",
        ),
        (
            "selection.set",
            json!({ "selection": "G-A", "members": ["G-B"] }),
            "There is no saved selection G-A in this model.",
        ),
        (
            "selection.delete",
            json!({ "selection": "S-9" }),
            "There is no saved selection S-9 in this model.",
        ),
        (
            "selection.rename",
            json!({ "selection": "S-1", "name": "" }),
            "A saved selection needs a name.",
        ),
        (
            "selection.set",
            json!({ "selection": "S-1", "members": ["G-Z"] }),
            "There is no element G-Z in this model.",
        ),
    ] {
        assert_eq!(
            stack.edit(cmd, args.clone()).await,
            Err(refusal.to_owned()),
            "{cmd} {args}"
        );
    }
    assert_eq!(
        stack.rows("piece").await,
        before,
        "a refusal writes nothing"
    );
}

#[tokio::test]
async fn a_saved_selection_is_renamed_replaced_and_deleted() {
    let stack = Stack::new().await;
    stack
        .edit("selection.save", save("S-1", "Two grids", &["G-A", "G-B"]))
        .await
        .unwrap();
    stack
        .edit("selection.save", save("S-2", "Grid A", &["G-A"]))
        .await
        .unwrap();
    // Its own name again is no clash; another's is.
    stack
        .edit(
            "selection.rename",
            json!({ "selection": "S-1", "name": "Two grids" }),
        )
        .await
        .unwrap();
    assert_eq!(
        stack
            .edit(
                "selection.rename",
                json!({ "selection": "S-1", "name": "Grid A" })
            )
            .await,
        Err("There is already a saved selection named \"Grid A\" in this model.".to_owned())
    );
    stack
        .edit(
            "selection.rename",
            json!({ "selection": "S-1", "name": " Both " }),
        )
        .await
        .unwrap();
    assert_eq!(stack.set("S-1").await.name(), "Both");
    // Replaced with what is chosen: the same record, by its ID, with the new members.
    stack
        .edit(
            "selection.set",
            json!({ "selection": "S-1", "members": ["G-B"] }),
        )
        .await
        .unwrap();
    let replaced = stack.set("S-1").await;
    assert_eq!(replaced.id(), &i("S-1"));
    assert_eq!(replaced.name(), "Both");
    assert_eq!(replaced.members().iter().collect::<Vec<_>>(), [&i("G-B")]);
    // Its members can all go, and it stays, as in the real program's Edit Selection Set mode.
    stack
        .edit(
            "selection.set",
            json!({ "selection": "S-1", "members": [] }),
        )
        .await
        .unwrap();
    assert!(stack.set("S-1").await.members().is_empty());
    assert_eq!(stack.set("S-1").await.name(), "Both");
    stack
        .edit("selection.delete", json!({ "selection": "S-1" }))
        .await
        .unwrap();
    assert!(stack.maybe("S-1").await.is_none());
    // A deleted member stays in the record; the page chooses only the ones still in the model.
    stack
        .edit("grid.delete", json!({ "grid": "G-A" }))
        .await
        .unwrap();
    assert_eq!(
        stack.set("S-2").await.members().iter().collect::<Vec<_>>(),
        [&i("G-A")]
    );
}

#[tokio::test]
async fn the_element_commands_leave_saved_selections_to_their_own_and_a_selections_delete_uses_them()
 {
    let stack = Stack::new().await;
    stack
        .edit("selection.save", save("S-1", "Two grids", &["G-A", "G-B"]))
        .await
        .unwrap();
    assert!(
        stack
            .edit("element.set", json!({ "element": "S-1", "name": "Z" }))
            .await
            .is_err()
    );
    assert!(
        stack
            .edit("element.delete", json!({ "element": "S-1" }))
            .await
            .is_err()
    );
    assert_eq!(stack.set("S-1").await.name(), "Two grids");
    stack
        .edit("modify.delete", json!({ "elements": ["S-1"] }))
        .await
        .unwrap();
    assert!(stack.maybe("S-1").await.is_none());
}

async fn undone_and_redone(stack: &Stack, cmd: &str, args: Value) {
    let before = stack.rows("piece").await;
    stack
        .edit(cmd, args)
        .await
        .unwrap_or_else(|why| panic!("{cmd}: {why}"));
    let after = stack.rows("piece").await;
    assert_ne!(before, after, "{cmd} changed something");
    stack
        .undo("anna")
        .await
        .unwrap_or_else(|why| panic!("undo {cmd}: {why}"));
    assert_eq!(stack.rows("piece").await, before, "undo {cmd}");
    stack
        .redo("anna")
        .await
        .unwrap_or_else(|why| panic!("redo {cmd}: {why}"));
    assert_eq!(stack.rows("piece").await, after, "redo {cmd}");
}

#[tokio::test]
async fn undo_and_redo_cover_each_command() {
    let stack = Stack::new().await;
    undone_and_redone(
        &stack,
        "selection.save",
        save("S-1", "Two grids", &["G-A", "G-B"]),
    )
    .await;
    undone_and_redone(
        &stack,
        "selection.rename",
        json!({ "selection": "S-1", "name": "Both" }),
    )
    .await;
    undone_and_redone(
        &stack,
        "selection.set",
        json!({ "selection": "S-1", "members": ["G-A"] }),
    )
    .await;
    undone_and_redone(&stack, "selection.delete", json!({ "selection": "S-1" })).await;
}

#[tokio::test]
async fn an_undo_that_would_give_two_saved_selections_one_name_is_turned_back_whole() {
    let stack = Stack::new().await;
    stack
        .edit("selection.save", save("S-1", "A", &["G-A"]))
        .await
        .unwrap();
    stack
        .edit(
            "selection.rename",
            json!({ "selection": "S-1", "name": "B" }),
        )
        .await
        .unwrap();
    // Ben takes the name while it is free.
    stack
        .edit_as("ben", "selection.save", save("S-2", "A", &["G-B"]))
        .await
        .unwrap();
    let before = stack.rows("piece").await;
    let refused = stack.undo("anna").await.unwrap_err();
    assert_eq!(
        refused,
        "That can't be undone: There is already a saved selection named \"A\" in this model."
    );
    assert_eq!(stack.rows("piece").await, before, "nothing was written");
    assert_eq!(stack.set("S-1").await.name(), "B");
}

#[tokio::test]
async fn replaying_the_log_from_empty_gives_the_same_records_and_builds_no_shape() {
    let stack = Stack::new().await;
    for (cmd, args) in [
        ("selection.save", save("S-1", "Two grids", &["G-A", "G-B"])),
        ("selection.save", save("S-2", "Two grids", &["G-A"])), // refused: a name in use
        ("selection.save", save("S-3", "Grid B", &["G-B"])),
        (
            "selection.rename",
            json!({ "selection": "S-3", "name": "B" }),
        ),
        (
            "selection.set",
            json!({ "selection": "S-1", "members": ["G-B"] }),
        ),
        ("edit.undo", json!({})),
        ("selection.delete", json!({ "selection": "S-3" })),
    ] {
        let _ = stack.edit(cmd, args).await;
    }
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let head: u64 = read_row(&mut snapshot, &Scope::Project(i("p")).head())
        .await
        .unwrap()
        .unwrap();
    let entries = read_log(&mut snapshot, &Scope::Project(i("p")), 0, head)
        .await
        .unwrap();
    assert!(entries.iter().any(|entry| entry.failed.is_some()));
    verify_log(&mut snapshot, &Scope::Project(i("p")))
        .await
        .unwrap();

    let again = Stack::bare().await;
    for entry in &entries {
        again.clock.0.store(entry.orderer_ms, Ordering::SeqCst);
        let edit = Edit {
            person: entry.author.clone(),
            client: entry.client.clone(),
            counter: entry.counter,
            base: entry.base,
            target: entry.target.clone(),
            cmd: entry.cmd.clone(),
            args: entry.args.clone(),
            author_ms: entry.author_ms,
        };
        let _ = again.run(edit).await;
    }
    for table in ["record", "piece"] {
        assert_eq!(again.rows(table).await, stack.rows(table).await, "{table}");
    }
    assert_eq!(
        stack.set("S-1").await.members().iter().collect::<Vec<_>>(),
        [&i("G-A"), &i("G-B")],
        "the undo took the change of members back"
    );
    // The regenerator passes a saved selection by: it has no shape.
    stack.regen.catch_up(&i("p")).await.unwrap();
    assert!(stack.built("S-1").await.is_none());
    assert!(stack.built("G-A").await.is_some());
}
