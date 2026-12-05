//! A model renamed, put in its team's bin and restored, through the edit log on the test store
//! (plan job 26.1): `model.rename` takes the name and the packages' name without the spaces around
//! them and refuses a blank one; `model.delete` writes who put the model in the bin and when, once;
//! `model.restore` takes it out, once; a model there isn't is refused; and the commands that
//! change what a project's folders hold are the ones a page is told of. Who may do each is Cedar's,
//! tested against the real rules in the server (`server/tests/projects_and_models.rs`).

// The crate denies these outside tests (Cargo.toml); clippy.toml's allow-*-in-tests settings don't
// reach helpers outside `#[test]` functions, and a broken helper must stop the test loudly.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_api::cloud::spaces::{changes_folders, folders};
use construct_api::cloud::{Access, ProjectCommands};
use construct_model::geometry::Geometry;
use construct_model::keys::{Place, list};
use construct_model::rows::{Binned, Model, Project, Team};
use construct_regen::stand_in::Boxes;
use kit_core::Id;
use kit_ops::{Decider, Edit, Question};
use kit_store::memory::Memory;
use kit_store::{Kv, Reader, Scope, Txn, read_row, to_row};
use kit_sync::{Clock, Orderers, Reply};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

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

/// The orderer's time, which the test sets.
struct Fixed(AtomicU64);

impl Clock for Fixed {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

const NOW_MS: u64 = 1_700_000_000_000;

/// An empty bin.
const NOTHING: Vec<(String, Binned)> = Vec::new();

struct Stack {
    store: Memory,
    orderers: Orderers<Memory, ProjectCommands<Memory, Yes>>,
    next: AtomicU64,
}

impl Stack {
    /// A project with one team, and one model, Tower, in its WIP folder.
    async fn new() -> Self {
        let store = Memory::new();
        let geometry: Arc<dyn Geometry> = Arc::new(Boxes);
        let access = Arc::new(Access::new(store.clone(), Yes));
        let commands = ProjectCommands::new(store.clone(), access, 30_000, geometry.edition());
        let clock = Arc::new(Fixed(AtomicU64::new(NOW_MS)));
        let orderers = Orderers::new(store.clone(), Arc::new(commands), clock, 50);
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
        let stack = Self {
            store,
            orderers,
            next: AtomicU64::new(0),
        };
        let args = json!({ "team": "t", "name": "Tower", "package": "Tower package" });
        stack
            .edit("anna", "tower", "model.add", args)
            .await
            .unwrap();
        stack
    }

    async fn edit(&self, person: &str, model: &str, cmd: &str, args: Value) -> Result<u64, String> {
        let n = self.next.fetch_add(1, Ordering::SeqCst);
        let edit = Edit {
            person: i(person),
            client: i(&format!("c{n}")),
            counter: 1,
            base: 0,
            target: i(model),
            cmd: cmd.to_owned(),
            args,
            author_ms: 0,
        };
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

    async fn header(&self, model: &str) -> Model {
        let mut snapshot = self.store.snapshot().await.unwrap();
        let place = Place::Model {
            project: i("p"),
            model: i(model),
        };
        read_row(&mut snapshot, &place.key())
            .await
            .unwrap()
            .unwrap()
    }

    /// The models of the project's bins, with who put each there and when.
    async fn bin(&self) -> Vec<(String, Binned)> {
        let mut snapshot = self.store.snapshot().await.unwrap();
        let mut held = Vec::new();
        for (key, _) in snapshot.scan(&list::binned_models(&i("p"))).await.unwrap() {
            let Some(Place::ModelBinned { model, .. }) = Place::parse(&key) else {
                panic!("{key:?} isn't a model in the bin");
            };
            let row: Binned = read_row(&mut snapshot, &key).await.unwrap().unwrap();
            held.push((model.as_str().to_owned(), row));
        }
        held
    }
}

#[tokio::test]
async fn a_model_is_renamed_with_its_packages_name_without_the_spaces_around_them() {
    let stack = Stack::new().await;
    let args = json!({ "name": "  North tower ", "package": "\tNorth package " });
    stack
        .edit("bo", "tower", "model.rename", args)
        .await
        .unwrap();
    let header = stack.header("tower").await;
    assert_eq!(header.name, "North tower");
    assert_eq!(header.package, "North package");
    // Its team and edition are its own still.
    assert_eq!(header.team, i("t"));
}

#[tokio::test]
async fn a_rename_without_a_name_or_a_packages_name_or_of_no_model_is_turned_back() {
    let stack = Stack::new().await;
    for (args, why) in [
        (
            json!({ "name": " ", "package": "P" }),
            "A model needs a name.",
        ),
        (
            json!({ "name": "N", "package": "\t" }),
            "A model needs a name for its packages.",
        ),
    ] {
        let refused = stack.edit("bo", "tower", "model.rename", args).await;
        assert_eq!(refused, Err(why.to_owned()));
    }
    // Nothing changed.
    let header = stack.header("tower").await;
    assert_eq!(
        (header.name.as_str(), header.package.as_str()),
        ("Tower", "Tower package")
    );
}

#[tokio::test]
async fn a_model_goes_to_the_bin_once_saying_who_put_it_there_and_when_and_comes_back_once() {
    let stack = Stack::new().await;
    assert_eq!(stack.bin().await, NOTHING);
    stack
        .edit("bo", "tower", "model.delete", json!({}))
        .await
        .unwrap();
    let binned = Binned {
        by: i("bo"),
        at_ms: NOW_MS,
    };
    assert_eq!(
        stack.bin().await,
        vec![("tower".to_owned(), binned.clone())]
    );
    // Twice is turned back, and keeps who put it there first.
    let again = stack.edit("cy", "tower", "model.delete", json!({})).await;
    assert_eq!(again, Err("That model is in the bin already.".to_owned()));
    assert_eq!(stack.bin().await, vec![("tower".to_owned(), binned)]);
    // Its header stays as it was, so it comes back whole.
    assert_eq!(stack.header("tower").await.name, "Tower");

    stack
        .edit("cy", "tower", "model.restore", json!({}))
        .await
        .unwrap();
    assert_eq!(stack.bin().await, NOTHING);
    let again = stack.edit("cy", "tower", "model.restore", json!({})).await;
    assert_eq!(again, Err("That model isn't in the bin.".to_owned()));
}

/// A model there isn't is refused by the access check, which reads its header, before any of
/// these runs, even where the rules say yes to everything.
#[tokio::test]
async fn no_model_there_is_renamed_put_in_the_bin_or_restored() {
    let stack = Stack::new().await;
    for (cmd, args) in [
        ("model.rename", json!({ "name": "N", "package": "P" })),
        ("model.delete", json!({})),
        ("model.restore", json!({})),
    ] {
        let refused = stack.edit("bo", "nothing", cmd, args).await;
        assert_eq!(
            refused,
            Err("You don't have access to this.".to_owned()),
            "{cmd}"
        );
    }
    assert_eq!(stack.bin().await, NOTHING);
}

#[test]
fn the_commands_that_change_what_a_projects_folders_hold_are_the_ones_a_page_is_told_of() {
    for cmd in [
        "model.add",
        "model.rename",
        "model.delete",
        "model.restore",
        "package.publish",
        "package.bridge",
        "package.arrived",
        "package.take",
    ] {
        assert!(changes_folders(cmd), "{cmd}");
    }
    for cmd in [
        "link.add",
        "element.create",
        "wall.create",
        "document.checkpoint",
        "model",
    ] {
        assert!(!changes_folders(cmd), "{cmd}");
    }
    assert_eq!(folders::bin(), i("bin"));
}
