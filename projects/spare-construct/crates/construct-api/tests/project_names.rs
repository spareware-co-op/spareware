//! A project's name and number, kept by the directory's own commands (plan job 26.1, piece A142):
//! `project.create` makes a project with its number, its maker on it, and its first team with its
//! maker on it, in one entry; it, `project.rename` and `project.restore` refuse a name that is blank
//! or too long, a number that is too long, and a name or a number another project of the hub has,
//! in the bin too. Each checks everything before it writes anything, in its own transaction: run
//! one after the other in one transaction, as the orderer runs a batch, two asks can't both take
//! one name, and the one refused leaves nothing behind. `project.add` stays as it was, so the logs
//! already written replay as they did. Who may do any of it is Cedar's, tested in the server
//! (`server/tests/directory.rs`).

// The crate denies these outside tests (Cargo.toml); clippy.toml's allow-*-in-tests settings don't
// reach helpers outside `#[test]` functions, and a broken helper must stop the test loudly.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_api::cloud::directory::{apply, handles};
use construct_api::cloud::names::{LONGEST_NAME, LONGEST_NUMBER};
use construct_model::keys::Place;
use construct_model::rows::{Project, Team};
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

/// Runs directory commands, each in its author's name, one after the other in one transaction, as
/// the orderer runs a batch, and keeps the transaction: their answers, in order.
async fn batch(store: &Memory, edits: &[(&str, &str, Value)]) -> Vec<Result<(), String>> {
    let mut txn = store.begin().await.unwrap();
    let scope = Scope::Directory;
    let context = Context {
        scope: &scope,
        now_ms: 0,
        head: 0,
    };
    let mut said = Vec::new();
    for (person, cmd, args) in edits {
        let edit = Edit {
            person: i(person),
            client: i("c"),
            counter: 1,
            base: 0,
            target: i(person),
            cmd: (*cmd).to_owned(),
            args: args.clone(),
            author_ms: 0,
        };
        said.push(apply(&mut txn, &context, &edit).await.unwrap().map(|_| ()));
    }
    txn.commit().await.unwrap();
    said
}

/// Runs one directory command in the server's name; its answer.
async fn one(store: &Memory, cmd: &str, args: Value) -> Result<(), String> {
    batch(store, &[("system", cmd, args)]).await.pop().unwrap()
}

/// A store with hubs h and g, Anna in h, Dan in g, and h's project p, Harbour, numbered 24-017,
/// made by the commands the logs already hold.
async fn office() -> Memory {
    let store = Memory::new();
    let mut txn = store.begin().await.unwrap();
    for person in ["anna", "dan"] {
        let row = to_row(&json!({ "id": person, "name": person })).unwrap();
        txn.put(KitPlace::Person(i(person)).key(), row)
            .await
            .unwrap();
    }
    txn.commit().await.unwrap();
    for (cmd, args) in [
        ("hub.add", json!({ "id": "h", "name": "Office" })),
        ("hub.add", json!({ "id": "g", "name": "Other" })),
        ("hub.user", json!({ "hub": "h", "person": "anna" })),
        ("hub.user", json!({ "hub": "g", "person": "dan" })),
        (
            "project.add",
            json!({ "id": "p", "hub": "h", "name": "Harbour", "number": "24-017" }),
        ),
    ] {
        one(&store, cmd, args).await.unwrap();
    }
    store
}

async fn row<T: DeserializeOwned>(store: &Memory, place: Place) -> Option<T> {
    let mut snapshot = store.snapshot().await.unwrap();
    read_row(&mut snapshot, &place.key()).await.unwrap()
}

/// Every row that names `id`.
fn traces(store: &Memory, id: &str) -> Vec<String> {
    store
        .keys()
        .into_iter()
        .filter(|key| key.contains(id))
        .collect()
}

/// A project's name and number, as its rows hold them.
async fn named(store: &Memory, project: &str) -> (String, Option<String>) {
    let number = row(store, Place::ProjectNumber(i(project))).await;
    let held: Project = row(store, Place::Project(i(project))).await.unwrap();
    (held.name, number)
}

fn harbour() -> (String, Option<String>) {
    ("Harbour".to_owned(), Some("24-017".to_owned()))
}

/// `project.create`'s arguments for project quay in h: Quay, numbered 7, made by Anna, with her
/// first team, Studio; `change` changes them.
fn quay(change: impl FnOnce(&mut Value)) -> Value {
    let mut args = json!({
        "id": "quay", "hub": "h", "name": " Quay ", "number": " 7 ", "maker": "anna",
        "team": { "id": "studio", "name": " Studio " },
    });
    change(&mut args);
    args
}

#[tokio::test]
async fn a_project_is_made_with_its_number_its_maker_and_its_first_team_in_one_entry() {
    let store = office().await;
    assert!(handles("project.create"));
    one(&store, "project.create", quay(|_| {})).await.unwrap();
    let project: Project = row(&store, Place::Project(i("quay"))).await.unwrap();
    assert_eq!((project.name.as_str(), project.hub.as_str()), ("Quay", "h"));
    let number: Option<String> = row(&store, Place::ProjectNumber(i("quay"))).await;
    assert_eq!(number.as_deref(), Some("7"));
    let listed = Place::HubProject {
        hub: i("h"),
        project: i("quay"),
    };
    assert_eq!(row(&store, listed).await, Some(true));
    let on_it = Place::MemberOfProject {
        person: i("anna"),
        project: i("quay"),
    };
    assert_eq!(row(&store, on_it).await, Some(true));
    let team = Place::Team {
        project: i("quay"),
        team: i("studio"),
    };
    let team: Team = row(&store, team).await.unwrap();
    assert_eq!((team.id.as_str(), team.name.as_str()), ("studio", "Studio"));
    let on_team = Place::MemberOfTeam {
        person: i("anna"),
        project: i("quay"),
        team: i("studio"),
    };
    assert_eq!(row(&store, on_team).await, Some(true));
    assert_eq!(traces(&store, "quay").len(), 6);

    // No number, maker or team is none: the project and its place in the hub.
    let args = json!({ "id": "pier", "hub": "h", "name": "Pier", "number": " " });
    one(&store, "project.create", args).await.unwrap();
    assert_eq!(traces(&store, "pier").len(), 2);
    // A maker without a team is on the project; a team without a maker has nobody on it.
    let args = json!({ "id": "wharf", "hub": "h", "name": "Wharf", "maker": "anna" });
    one(&store, "project.create", args).await.unwrap();
    assert_eq!(traces(&store, "wharf").len(), 3);
    let args = json!({
        "id": "dock", "hub": "h", "name": "Dock", "team": { "id": "yard", "name": "Yard" },
    });
    one(&store, "project.create", args).await.unwrap();
    assert_eq!(traces(&store, "dock").len(), 3);
    // The longest name and number there may be, counted in characters, and another hub's name and
    // number, are no reason to refuse.
    let longest = "\u{e9}".repeat(LONGEST_NAME);
    let args = quay(|args| {
        args["id"] = json!("jetty");
        args["name"] = json!(longest);
        args["number"] = json!("\u{e9}".repeat(LONGEST_NUMBER));
        args["team"]["name"] = json!(longest);
    });
    one(&store, "project.create", args).await.unwrap();
    assert_eq!(named(&store, "jetty").await.0, longest);
    let args = json!({ "id": "mole", "hub": "g", "name": "harbour", "number": "24-017" });
    one(&store, "project.create", args).await.unwrap();
}

#[tokio::test]
async fn whatever_making_a_project_refuses_leaves_nothing_behind() {
    let store = office().await;
    let too_long = "x".repeat(LONGEST_NAME + 1);
    let dans = |args: &mut Value| args["maker"] = json!("dan");
    let cases: [(&str, Value, &str); 10] = [
        (
            "system",
            quay(|args| args["name"] = json!(" \t ")),
            "A project needs a name.",
        ),
        (
            "system",
            quay(|args| args["name"] = json!(too_long)),
            "A project's name can have at most 200 characters.",
        ),
        (
            "system",
            quay(|args| args["number"] = json!("9".repeat(LONGEST_NUMBER + 1))),
            "A project's number can have at most 50 characters.",
        ),
        (
            "system",
            quay(|args| args["team"]["name"] = json!(" ")),
            "A team needs a name.",
        ),
        (
            "system",
            quay(|args| args["team"]["name"] = json!(too_long)),
            "A team's name can have at most 200 characters.",
        ),
        (
            "system",
            quay(|args| args["hub"] = json!("nowhere")),
            "There's no such hub.",
        ),
        ("system", quay(dans), "dan isn't in the project's hub."),
        (
            "dan",
            quay(dans),
            "You can make a project only in a hub you are in.",
        ),
        (
            "system",
            quay(|args| args["name"] = json!("HARBOUR")),
            "This hub has a project named Harbour already.",
        ),
        (
            "system",
            quay(|args| args["number"] = json!(" 24-017")),
            "This hub has a project numbered 24-017 already.",
        ),
    ];
    for (person, args, why) in cases {
        let said = batch(&store, &[(person, "project.create", args)]).await;
        assert_eq!(said, [Err(why.to_owned())]);
        assert_eq!(traces(&store, "quay"), Vec::<String>::new(), "{why}");
        assert_eq!(traces(&store, "studio"), Vec::<String>::new(), "{why}");
    }
    // A project there already is never made again over itself.
    let args = quay(|args| args["id"] = json!("p"));
    let said = one(&store, "project.create", args).await;
    assert_eq!(said, Err("That project is there already.".to_owned()));
    assert_eq!(named(&store, "p").await, harbour());
    assert_eq!(traces(&store, "studio"), Vec::<String>::new());
}

/// Two projects asked for with one name, or one number, in one batch: the log orders them and each
/// reads the hub's projects in its own transaction, so the second is turned back and leaves
/// nothing.
#[tokio::test]
async fn two_projects_asked_for_with_one_name_or_number_at_once_make_one() {
    let store = office().await;
    let tower = quay(|args| {
        args["id"] = json!("tower");
        args["name"] = json!("quay");
        args["number"] = json!("8");
        args["team"]["id"] = json!("crane");
    });
    let said = batch(
        &store,
        &[
            ("system", "project.create", quay(|_| {})),
            ("system", "project.create", tower),
        ],
    )
    .await;
    let taken = Err("This hub has a project named Quay already.".to_owned());
    assert_eq!(said, [Ok(()), taken]);
    assert_eq!(traces(&store, "tower"), Vec::<String>::new());
    assert_eq!(traces(&store, "crane"), Vec::<String>::new());

    let numbered =
        |id: &str, name: &str| json!({ "id": id, "hub": "h", "name": name, "number": "5" });
    let said = batch(
        &store,
        &[
            ("system", "project.create", numbered("aleph", "Aleph")),
            ("system", "project.create", numbered("beth", "Beth")),
        ],
    )
    .await;
    let taken = Err("This hub has a project numbered 5 already.".to_owned());
    assert_eq!(said, [Ok(()), taken]);
    assert_eq!(traces(&store, "beth"), Vec::<String>::new());
}

fn rename(project: &str, name: &str, number: &str) -> Value {
    json!({ "project": project, "name": name, "number": number })
}

#[tokio::test]
async fn a_rename_keeps_the_rules_and_never_takes_another_projects_name_or_number() {
    let store = office().await;
    let args = json!({ "id": "quay", "hub": "h", "name": "Quay", "number": "7" });
    one(&store, "project.add", args).await.unwrap();
    let too_long = "x".repeat(LONGEST_NAME + 1);
    let long_number = "9".repeat(LONGEST_NUMBER + 1);
    for (args, why) in [
        (rename("p", " ", "1"), "A project needs a name."),
        (
            rename("p", &too_long, "1"),
            "A project's name can have at most 200 characters.",
        ),
        (
            rename("p", "Pier", &long_number),
            "A project's number can have at most 50 characters.",
        ),
        (
            rename("p", "QUAY", ""),
            "This hub has a project named Quay already.",
        ),
        (
            rename("p", "Harbour", " 7 "),
            "This hub has a project numbered 7 already.",
        ),
    ] {
        assert_eq!(
            one(&store, "project.rename", args).await,
            Err(why.to_owned())
        );
        assert_eq!(named(&store, "p").await, harbour(), "{why}");
    }
    // Its own name and number are no clash, and no number never is.
    let args = rename("p", " harbour ", "24-017");
    one(&store, "project.rename", args).await.unwrap();
    assert_eq!(named(&store, "p").await.0, "harbour");
    for (project, name) in [("p", "Harbour"), ("quay", "Quay")] {
        let args = rename(project, name, "");
        one(&store, "project.rename", args).await.unwrap();
        assert_eq!(named(&store, project).await.1, None);
    }

    // Two renames onto one name in one batch: the second is turned back.
    let said = batch(
        &store,
        &[
            ("system", "project.rename", rename("p", "Tower", "")),
            ("system", "project.rename", rename("quay", "tower", "")),
        ],
    )
    .await;
    let taken = Err("This hub has a project named Tower already.".to_owned());
    assert_eq!(said, [Ok(()), taken]);
    assert_eq!(named(&store, "quay").await.0, "Quay");

    // A project in the bin keeps its name.
    one(&store, "project.bin", json!({ "project": "quay" }))
        .await
        .unwrap();
    let said = one(&store, "project.rename", rename("p", "quay", "")).await;
    assert_eq!(
        said,
        Err("This hub has a project named Quay already.".to_owned())
    );
}

/// Projects made by `project.add`, which the logs already written hold and which checks no name,
/// may share one; the one in the bin comes back only once they don't.
#[tokio::test]
async fn a_project_waits_in_the_bin_while_another_has_its_name_or_number() {
    let store = office().await;
    let p = json!({ "project": "p" });
    one(&store, "project.bin", p.clone()).await.unwrap();
    let args = json!({ "id": "quay", "hub": "h", "name": "HARBOUR" });
    one(&store, "project.add", args).await.unwrap();
    let then = "Rename one of them, then restore this one.";
    let said = one(&store, "project.restore", p.clone()).await;
    let why = format!("This hub has a project named HARBOUR already. {then}");
    assert_eq!(said, Err(why));

    one(&store, "project.rename", rename("quay", "Quay", ""))
        .await
        .unwrap();
    let args = json!({ "id": "tower", "hub": "h", "name": "Tower", "number": "24-017" });
    one(&store, "project.add", args).await.unwrap();
    let said = one(&store, "project.restore", p.clone()).await;
    let why = format!("This hub has a project numbered 24-017 already. {then}");
    assert_eq!(said, Err(why));
    let binned = Place::ProjectBinned(i("p"));
    assert!(row::<Value>(&store, binned.clone()).await.is_some());

    one(&store, "project.rename", rename("tower", "Tower", ""))
        .await
        .unwrap();
    one(&store, "project.restore", p).await.unwrap();
    assert_eq!(row::<Value>(&store, binned).await, None);
    assert_eq!(named(&store, "p").await, harbour());
}
