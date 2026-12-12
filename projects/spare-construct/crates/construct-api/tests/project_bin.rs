//! A project renamed and renumbered, put in the bin and restored, through the directory's commands
//! on the test store (plan job 26.1): `project.rename` takes the name and the number without the
//! spaces around them, and an empty number takes the number away; `project.bin` writes who put the
//! project in the bin and when, once; `project.restore` takes it out, once; a project there isn't
//! is refused; and the access check finds no project there isn't, and tells Cedar whether one is in
//! the bin. Who may do each is Cedar's, tested against the real rules in the server
//! (`server/tests/directory.rs`).

// The crate denies these outside tests (Cargo.toml); clippy.toml's allow-*-in-tests settings don't
// reach helpers outside `#[test]` functions, and a broken helper must stop the test loudly.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_api::cloud::directory::{apply, handles};
use construct_api::cloud::{Access, Target};
use construct_model::keys::Place;
use construct_model::rows::{Binned, Project};
use kit_core::Id;
use kit_ops::{Decider, Edit, Question};
use kit_store::memory::Memory;
use kit_store::{Kv, Scope, Txn, read_row};
use kit_sync::Context;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

/// The orderer's time while the commands run.
const NOW_MS: u64 = 1_700_000_000_000;

/// Runs one directory command as Anna, in a transaction of its own, kept when the command is made
/// and let go when it is refused; the refusal's words.
async fn run(store: &Memory, cmd: &str, args: Value) -> Result<(), String> {
    let mut txn = store.begin().await.unwrap();
    let scope = Scope::Directory;
    let context = Context {
        scope: &scope,
        now_ms: NOW_MS,
        head: 0,
    };
    let edit = Edit {
        person: i("anna"),
        client: i("c"),
        counter: 1,
        base: 0,
        target: i("p"),
        cmd: cmd.to_owned(),
        args,
        author_ms: 0,
    };
    match apply(&mut txn, &context, &edit).await.unwrap() {
        Ok(_) => {
            txn.commit().await.unwrap();
            Ok(())
        }
        Err(reason) => {
            txn.rollback().await.unwrap();
            Err(reason)
        }
    }
}

/// A store holding hub h and its project p, Harbour, numbered 24-017.
async fn office() -> Memory {
    let store = Memory::new();
    run(&store, "hub.add", json!({ "id": "h", "name": "Office" }))
        .await
        .unwrap();
    let args = json!({ "id": "p", "name": "Harbour", "hub": "h", "number": "24-017" });
    run(&store, "project.add", args).await.unwrap();
    store
}

async fn project(store: &Memory) -> Project {
    let mut snapshot = store.snapshot().await.unwrap();
    read_row(&mut snapshot, &Place::Project(i("p")).key())
        .await
        .unwrap()
        .unwrap()
}

async fn number(store: &Memory) -> Option<String> {
    let mut snapshot = store.snapshot().await.unwrap();
    read_row(&mut snapshot, &Place::ProjectNumber(i("p")).key())
        .await
        .unwrap()
}

async fn binned(store: &Memory) -> Option<Binned> {
    let mut snapshot = store.snapshot().await.unwrap();
    read_row(&mut snapshot, &Place::ProjectBinned(i("p")).key())
        .await
        .unwrap()
}

#[test]
fn the_directory_runs_the_project_commands_and_not_the_models() {
    for cmd in [
        "project.add",
        "project.create",
        "project.rename",
        "project.bin",
        "project.restore",
    ] {
        assert!(handles(cmd), "{cmd}");
    }
    for cmd in ["model.rename", "model.delete", "model.restore", "wall.draw"] {
        assert!(!handles(cmd), "{cmd}");
    }
}

#[tokio::test]
async fn a_project_is_renamed_and_renumbered_without_the_spaces_around_them() {
    let store = office().await;
    assert_eq!(number(&store).await.as_deref(), Some("24-017"));
    let args = json!({ "project": "p", "name": "  Pier ", "number": "\t24-018 " });
    run(&store, "project.rename", args).await.unwrap();
    assert_eq!(project(&store).await.name, "Pier");
    assert_eq!(project(&store).await.hub, i("h"));
    assert_eq!(number(&store).await.as_deref(), Some("24-018"));
    // An empty number takes the number away.
    let args = json!({ "project": "p", "name": "Pier", "number": " " });
    run(&store, "project.rename", args).await.unwrap();
    assert_eq!(number(&store).await, None);
}

#[tokio::test]
async fn a_blank_name_and_a_project_there_isnt_are_refused_and_change_nothing() {
    let store = office().await;
    let args = json!({ "project": "p", "name": "  ", "number": "1" });
    assert_eq!(
        run(&store, "project.rename", args).await,
        Err("A project needs a name.".to_owned())
    );
    let args = json!({ "project": "q", "name": "Quay", "number": "1" });
    assert_eq!(
        run(&store, "project.rename", args).await,
        Err("There's no such project.".to_owned())
    );
    assert_eq!(
        run(&store, "project.bin", json!({ "project": "q" })).await,
        Err("There's no such project.".to_owned())
    );
    assert_eq!(project(&store).await.name, "Harbour");
    assert_eq!(number(&store).await.as_deref(), Some("24-017"));
}

#[tokio::test]
async fn a_project_goes_to_the_bin_once_and_comes_back_once() {
    let store = office().await;
    let one = json!({ "project": "p" });
    assert_eq!(binned(&store).await, None);
    assert_eq!(
        run(&store, "project.restore", one.clone()).await,
        Err("That project isn't in the bin.".to_owned())
    );
    run(&store, "project.bin", one.clone()).await.unwrap();
    let row = Binned {
        by: i("anna"),
        at_ms: NOW_MS,
    };
    assert_eq!(binned(&store).await, Some(row));
    assert_eq!(
        run(&store, "project.bin", one.clone()).await,
        Err("That project is in the bin already.".to_owned())
    );
    run(&store, "project.restore", one.clone()).await.unwrap();
    assert_eq!(binned(&store).await, None);
    // Its row and number stay through it all.
    assert_eq!(project(&store).await.name, "Harbour");
    assert_eq!(number(&store).await.as_deref(), Some("24-017"));
}

/// Says yes, and keeps the entities of the last question; a copy shares what it keeps.
#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Option<Value>>>);

impl Decider for Recorder {
    fn decide(&self, question: &Question) -> Result<bool, String> {
        *self.0.lock().unwrap() = Some(question.entities.clone());
        Ok(true)
    }
}

impl Recorder {
    /// Whether the project Cedar was last told of is in the bin.
    fn binned(&self) -> Value {
        let entities = self.0.lock().unwrap().take().unwrap();
        let Value::Array(entities) = entities else {
            panic!("{entities} isn't a list")
        };
        let project = json!({ "type": "Spare::Project", "id": "p" });
        let found = entities.iter().find(|entity| entity["uid"] == project);
        found.unwrap().pointer("/attrs/binned").unwrap().clone()
    }
}

#[tokio::test]
async fn the_access_check_finds_no_project_there_isnt_and_tells_cedar_of_the_bin() {
    let store = office().await;
    let recorder = Recorder::default();
    let access = Access::new(store.clone(), recorder.clone());
    let anna = i("anna");
    let (p, q) = (i("p"), i("q"));
    let open = "project.open";
    assert!(
        !access
            .allowed(&anna, open, Target::Project(&q), None)
            .await
            .unwrap()
    );
    assert!(
        access
            .allowed(&anna, open, Target::Project(&p), None)
            .await
            .unwrap()
    );
    assert_eq!(recorder.binned(), json!(false));
    run(&store, "project.bin", json!({ "project": "p" }))
        .await
        .unwrap();
    assert!(
        access
            .allowed(&anna, open, Target::Project(&p), None)
            .await
            .unwrap()
    );
    assert_eq!(recorder.binned(), json!(true));
}
