//! A model renamed, put in its team's bin and restored, through the edit log on the test store
//! (plan job 26.1): `model.rename` takes the name and the packages' name without the spaces around
//! them and refuses a blank one; `model.delete` writes who put the model in the bin and when, once;
//! `model.restore` takes it out, once; a model there isn't is refused; `model.add`, `model.rename`
//! and `model.restore` hold the names to their rules themselves, in the log's order, so two asks at
//! once never give one name twice; and the commands that change what a project's folders hold are
//! the ones a page is told of. Who may do each is Cedar's, tested against the real rules in the
//! server (`server/tests/projects_and_models.rs`).

// The crate denies these outside tests (Cargo.toml); clippy.toml's allow-*-in-tests settings don't
// reach helpers outside `#[test]` functions, and a broken helper must stop the test loudly.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_api::cloud::names::LONGEST_NAME;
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
use kit_sync::{Clock, Orderers, Reply, Submit};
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

    /// Another team in the project, named as its id in capitals.
    async fn team(&self, id: &str) {
        let team = Team {
            id: i(id),
            name: id.to_uppercase(),
        };
        let place = Place::Team {
            project: i("p"),
            team: i(id),
        };
        let mut txn = self.store.begin().await.unwrap();
        txn.put(place.key(), to_row(&team).unwrap()).await.unwrap();
        txn.commit().await.unwrap();
    }

    /// An edit of `model` from a client of its own.
    fn edit_of(&self, person: &str, model: &str, cmd: &str, args: Value) -> Edit {
        let n = self.next.fetch_add(1, Ordering::SeqCst);
        Edit {
            person: i(person),
            client: i(&format!("c{n}")),
            counter: 1,
            base: 0,
            target: i(model),
            cmd: cmd.to_owned(),
            args,
            author_ms: 0,
        }
    }

    async fn edit(&self, person: &str, model: &str, cmd: &str, args: Value) -> Result<u64, String> {
        let edit = self.edit_of(person, model, cmd, args);
        let scope = Scope::Project(i("p"));
        answer(self.orderers.run(&scope, edit).await.unwrap())
    }

    /// Edits handed in together, before the orderer runs, so they are ordered in one batch; and
    /// their answers, in the same order.
    async fn batch(&self, edits: Vec<Edit>) -> Vec<Result<u64, String>> {
        let orderer = self.orderers.get(&Scope::Project(i("p"))).await;
        let mut waiting = Vec::new();
        for edit in edits {
            let (reply, answers) = tokio::sync::mpsc::unbounded_channel();
            orderer.submit(Submit { edit, reply }).await.unwrap();
            waiting.push(answers);
        }
        let mut said = Vec::new();
        for mut answers in waiting {
            said.push(answer(answers.recv().await.unwrap()));
        }
        said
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

/// An edit's answer: its place in the log, or why it was turned back.
fn answer(reply: Reply) -> Result<u64, String> {
    match reply {
        Reply::Ack { seq, .. } => Ok(seq),
        Reply::Rejected { reason, .. } => Err(reason),
        Reply::Retry { .. } => Err("retry".to_owned()),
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
            "A package needs a name.",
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

/// Two models given one name in one batch, and a rename onto a name in the batch that gives it:
/// the log orders them and each command reads the folder in its own transaction, so the second of
/// each is turned back and the folder never holds two of one name.
#[tokio::test]
async fn one_name_asked_for_twice_at_once_is_given_once() {
    let stack = Stack::new().await;
    let add = |model: &str, name: &str| {
        let args = json!({ "team": "t", "name": name, "package": "P" });
        stack.edit_of("anna", model, "model.add", args)
    };
    let said = stack
        .batch(vec![add("spire", "Spire"), add("steeple", " SPIRE ")])
        .await;
    assert!(said[0].is_ok(), "{said:?}");
    let taken = |name: &str| -> Result<u64, String> {
        Err(format!(
            "This team's WIP folder has a model named {name} already."
        ))
    };
    assert_eq!(said[1], taken("Spire"));
    let args = json!({ "name": "annex", "package": "P" });
    let rename = stack.edit_of("bo", "tower", "model.rename", args);
    let said = stack.batch(vec![add("annex", "Annex"), rename]).await;
    assert!(said[0].is_ok(), "{said:?}");
    assert_eq!(said[1], taken("Annex"));
    assert_eq!(stack.header("tower").await.name, "Tower");
    // Nothing is left of the one turned back.
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let steeple = Place::Model {
        project: i("p"),
        model: i("steeple"),
    };
    assert_eq!(snapshot.get(&steeple.key()).await.unwrap(), None);
}

/// A model's name and its packages' are what was typed without the spaces around them, and at most
/// 200 characters, counted in characters, however the edit was sent; a model's own name, another
/// team's model's, and one in the bin are no clash, and a model comes back from the bin only
/// while no other model of its folder has its name.
#[tokio::test]
async fn the_commands_hold_a_models_names_to_the_rules_whoever_sends_them() {
    let stack = Stack::new().await;
    let longest = "\u{e9}".repeat(LONGEST_NAME);
    let too_long = format!("{longest}x");
    for (name, package, why) in [
        (
            too_long.as_str(),
            "P",
            "A model's name can have at most 200 characters.",
        ),
        (
            "N",
            too_long.as_str(),
            "A package's name can have at most 200 characters.",
        ),
        (" ", "P", "A model needs a name."),
        ("N", "\t", "A package needs a name."),
    ] {
        let args = json!({ "team": "t", "name": name, "package": package });
        let made = stack.edit("anna", "other", "model.add", args).await;
        assert_eq!(made, Err(why.to_owned()));
        let args = json!({ "name": name, "package": package });
        let renamed = stack.edit("anna", "tower", "model.rename", args).await;
        assert_eq!(renamed, Err(why.to_owned()));
    }
    let args = json!({ "team": "t", "name": format!(" {longest} "), "package": longest });
    stack
        .edit("anna", "other", "model.add", args)
        .await
        .unwrap();
    assert_eq!(stack.header("other").await.name, longest);
    let args = json!({ "name": "TOWER", "package": "P" });
    stack
        .edit("anna", "tower", "model.rename", args)
        .await
        .unwrap();
    stack.team("u").await;
    let args = json!({ "team": "u", "name": "Tower", "package": "P" });
    stack
        .edit("anna", "elsewhere", "model.add", args)
        .await
        .unwrap();
    // In the bin, Tower is in no folder, so its name is free; it comes back once it is again.
    stack
        .edit("bo", "tower", "model.delete", json!({}))
        .await
        .unwrap();
    let args = json!({ "team": "t", "name": "tower", "package": "P" });
    stack
        .edit("anna", "second", "model.add", args)
        .await
        .unwrap();
    let restored = stack.edit("bo", "tower", "model.restore", json!({})).await;
    let why = "This team's WIP folder has a model named tower now. Rename one of them, then \
               restore this one.";
    assert_eq!(restored, Err(why.to_owned()));
    assert_eq!(stack.bin().await.len(), 1);
    let args = json!({ "name": "Second", "package": "P" });
    stack
        .edit("anna", "second", "model.rename", args)
        .await
        .unwrap();
    stack
        .edit("bo", "tower", "model.restore", json!({}))
        .await
        .unwrap();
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
