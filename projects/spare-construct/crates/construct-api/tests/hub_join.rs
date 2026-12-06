//! Joining a hub, through the directory's commands on the test store (piece A139): `hub.join` puts
//! someone in a hub once, in the place asked, and makes their first hub as one of its own people
//! their home; a hub or a person that isn't there, a place that isn't one, and someone in the hub
//! already, in either place, are refused; and two joins of one person in one batch, run one after
//! the other in one transaction as the orderer runs a batch, put them in once. `hub.user` and
//! `hub.external` still put someone in whatever they were, for the logs already written. Who may
//! do any of it is Cedar's, tested in the server (`server/tests/directory.rs`).

// The crate denies these outside tests (Cargo.toml); clippy.toml's allow-*-in-tests settings don't
// reach helpers outside `#[test]` functions, and a broken helper must stop the test loudly.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_api::cloud::directory::{apply, handles};
use construct_model::keys::Place;
use construct_model::rows::HubRole;
use kit_core::Id;
use kit_ops::Edit;
use kit_store::memory::Memory;
use kit_store::{Kv, Place as KitPlace, Scope, Txn, read_row, to_row};
use kit_sync::Context;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

/// Runs directory commands in the server's name one after the other in one transaction, as the
/// orderer runs a batch, and keeps the transaction: their answers, in order.
async fn batch(store: &Memory, edits: &[(&str, Value)]) -> Vec<Result<(), String>> {
    let mut txn = store.begin().await.unwrap();
    let scope = Scope::Directory;
    let context = Context {
        scope: &scope,
        now_ms: 0,
        head: 0,
    };
    let mut said = Vec::new();
    for (cmd, args) in edits {
        let edit = Edit {
            person: i("system"),
            client: i("c"),
            counter: 1,
            base: 0,
            target: i("system"),
            cmd: (*cmd).to_owned(),
            args: args.clone(),
            author_ms: 0,
        };
        said.push(apply(&mut txn, &context, &edit).await.unwrap().map(|_| ()));
    }
    txn.commit().await.unwrap();
    said
}

/// Runs one directory command; its answer.
async fn one(store: &Memory, cmd: &str, args: Value) -> Result<(), String> {
    batch(store, &[(cmd, args)]).await.pop().unwrap()
}

fn join(hub: &str, person: &str, role: &str) -> (&'static str, Value) {
    let args = json!({ "hub": hub, "person": person, "role": role });
    ("hub.join", args)
}

/// A store with hubs one and two, and Anna and Dan, in neither.
async fn office() -> Memory {
    let store = Memory::new();
    for (id, name) in [("one", "One"), ("two", "Two")] {
        let args = json!({ "id": id, "name": name });
        one(&store, "hub.add", args).await.unwrap();
    }
    let mut txn = store.begin().await.unwrap();
    for person in ["anna", "dan"] {
        let row = to_row(&json!({ "id": person, "name": person })).unwrap();
        txn.put(KitPlace::Person(i(person)).key(), row)
            .await
            .unwrap();
    }
    txn.commit().await.unwrap();
    store
}

async fn row<T: DeserializeOwned>(store: &Memory, place: Place) -> Option<T> {
    let mut snapshot = store.snapshot().await.unwrap();
    read_row(&mut snapshot, &place.key()).await.unwrap()
}

/// Someone's place in a hub, as both rows of it say.
async fn place_in(store: &Memory, hub: &str, person: &str) -> Option<HubRole> {
    let member = Place::MemberOfHub {
        person: i(person),
        hub: i(hub),
    };
    let hub_side = Place::HubUser {
        hub: i(hub),
        person: i(person),
    };
    let place = row(store, member).await;
    assert_eq!(row(store, hub_side).await, place, "{hub} {person}");
    place
}

async fn home(store: &Memory, person: &str) -> Option<String> {
    row(store, Place::Home(i(person))).await
}

const ALREADY: &str = "That person is already in this hub.";

#[tokio::test]
async fn two_joins_of_one_person_in_one_batch_put_them_in_once() {
    let store = office().await;
    let said = batch(
        &store,
        &[join("one", "anna", "external"), join("one", "anna", "user")],
    )
    .await;
    assert_eq!(said, [Ok(()), Err(ALREADY.to_owned())]);
    assert_eq!(
        place_in(&store, "one", "anna").await,
        Some(HubRole::External)
    );
    // The second, turned back, made the hub no home of hers either.
    assert_eq!(home(&store, "anna").await, None);
}

#[tokio::test]
async fn a_join_puts_someone_in_once_and_their_first_own_hub_is_their_home() {
    let store = office().await;
    assert!(handles("hub.join"));
    let (cmd, args) = join("two", "dan", "user");
    one(&store, cmd, args).await.unwrap();
    assert_eq!(place_in(&store, "two", "dan").await, Some(HubRole::User));
    assert_eq!(home(&store, "dan").await.as_deref(), Some("two"));
    let (cmd, args) = join("one", "dan", "user");
    one(&store, cmd, args).await.unwrap();
    assert_eq!(home(&store, "dan").await.as_deref(), Some("two"));
    // Joined as an external one, a hub is no one's home.
    let (cmd, args) = join("one", "anna", "external");
    one(&store, cmd, args).await.unwrap();
    assert_eq!(home(&store, "anna").await, None);
    let (cmd, args) = join("two", "anna", "user");
    one(&store, cmd, args).await.unwrap();
    assert_eq!(home(&store, "anna").await.as_deref(), Some("two"));
    // In a hub already, in either place, is turned back, and changes nothing.
    for role in ["user", "external"] {
        let (cmd, args) = join("two", "dan", role);
        assert_eq!(one(&store, cmd, args).await, Err(ALREADY.to_owned()));
    }
    assert_eq!(place_in(&store, "two", "dan").await, Some(HubRole::User));
}

#[tokio::test]
async fn a_join_needs_a_hub_a_person_and_a_place_that_are_there() {
    let store = office().await;
    for ((cmd, args), why) in [
        (join("nowhere", "nobody", "user"), "There's no such hub."),
        (join("one", "nobody", "user"), "There's no such person."),
    ] {
        assert_eq!(one(&store, cmd, args).await, Err(why.to_owned()));
    }
    let (cmd, args) = join("one", "dan", "owner");
    let said = one(&store, cmd, args).await.unwrap_err();
    assert!(said.starts_with("That edit isn't valid"), "{said}");
    assert_eq!(place_in(&store, "one", "dan").await, None);
    assert_eq!(place_in(&store, "one", "nobody").await, None);
}

/// The commands the logs already hold keep their meaning: they put someone in whatever they were.
#[tokio::test]
async fn hub_user_and_hub_external_still_put_someone_in_whatever_they_were() {
    let store = office().await;
    let (cmd, args) = join("one", "dan", "user");
    one(&store, cmd, args).await.unwrap();
    let args = json!({ "hub": "one", "person": "dan" });
    one(&store, "hub.external", args.clone()).await.unwrap();
    assert_eq!(
        place_in(&store, "one", "dan").await,
        Some(HubRole::External)
    );
    one(&store, "hub.user", args).await.unwrap();
    assert_eq!(place_in(&store, "one", "dan").await, Some(HubRole::User));
}

/// The directory takes its own commands and no others: the server asks `handles` to decide who runs
/// a command, so one that answered yes to a project's or a person's command would swallow it.
#[test]
fn handles_takes_the_directorys_commands_and_no_others() {
    for cmd in [
        "hub.add",
        "hub.user",
        "hub.external",
        "hub.join",
        "hub.permit",
        "project.add",
        "project.create",
        "project.rename",
        "project.bin",
        "project.restore",
        "project.person",
        "team.add",
        "team.person",
    ] {
        assert!(handles(cmd), "{cmd}");
    }
    for cmd in [
        "wall.add",
        "project.delete",
        "project.created",
        "person.admin",
        "hub",
        "hub.",
        "",
    ] {
        assert!(!handles(cmd), "{cmd:?}");
    }
}
