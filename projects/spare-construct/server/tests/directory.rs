//! The directory: its log is the only way in, and Cedar answers for every change.

// The server denies these outside tests (Cargo.toml). Tests may use them, as the geometry kernel's
// do: clippy.toml's allow-*-in-tests settings don't reach helpers outside `#[test]` functions, and
// a broken helper must stop the test loudly.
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

use construct_api::cloud::{POLICY, SCHEMA, Target};
use construct_model::keys::Place as ConstructPlace;
use construct_model::rows::{Binned, Project};
use kit_accounts::Cedar;
use kit_core::Id;
use kit_ops::Edit;
use kit_store::memory::Memory;
use kit_store::{Kv, Place, Reader, Scope};
use kit_sync::{Orderers, Reply, SystemClock, verify_log};
use serde_json::{Value, json};
use spare_server::directory::DirectoryCommands;
use spare_server::service::Access;
use std::sync::Arc;

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

struct Directory {
    store: Memory,
    access: Arc<Access<Memory>>,
    orderers: Orderers<Memory, DirectoryCommands<Memory>>,
    counter: std::sync::atomic::AtomicU64,
}

impl Directory {
    fn new() -> Self {
        let store = Memory::new();
        let access = Arc::new(Access::new(
            store.clone(),
            Cedar::new(POLICY, SCHEMA).unwrap(),
        ));
        let commands = Arc::new(DirectoryCommands::new(access.clone()));
        let orderers = Orderers::new(store.clone(), commands, Arc::new(SystemClock), 50);
        Self {
            store,
            access,
            orderers,
            counter: 0.into(),
        }
    }

    async fn edit(&self, person: &str, cmd: &str, args: Value) -> Reply {
        let n = self
            .counter
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let edit = Edit {
            person: i(person),
            client: i(&format!("c{n}")),
            counter: 1,
            base: 0,
            target: i(person),
            cmd: cmd.to_owned(),
            args,
            author_ms: 0,
        };
        self.orderers.run(&Scope::Directory, edit).await.unwrap()
    }

    /// Starts a directory with one hub, Anna at home in it, and Dan outside it.
    async fn started() -> Self {
        let directory = Self::new();
        assert!(matches!(
            directory.edit("system", "directory.start", json!({})).await,
            Reply::Ack { .. }
        ));
        for (cmd, args) in [
            ("hub.add", json!({ "id": "one", "name": "One" })),
            ("hub.add", json!({ "id": "two", "name": "Two" })),
            (
                "person.add",
                json!({ "id": "anna", "name": "Anna", "email_hash": "aa" }),
            ),
            ("hub.user", json!({ "hub": "one", "person": "anna" })),
            (
                "person.add",
                json!({ "id": "dan", "name": "Dan", "email_hash": "dd" }),
            ),
            ("hub.user", json!({ "hub": "two", "person": "dan" })),
            (
                "project.add",
                json!({ "id": "p", "name": "P", "hub": "one" }),
            ),
            (
                "team.add",
                json!({ "project": "p", "id": "arch", "name": "Arch" }),
            ),
        ] {
            assert!(
                matches!(directory.edit("system", cmd, args).await, Reply::Ack { .. }),
                "{cmd}"
            );
        }
        directory
    }
}

fn turned_back(reply: &Reply, words: &str) -> bool {
    matches!(reply, Reply::Rejected { reason, .. } if reason.contains(words))
}

#[tokio::test]
async fn nobody_can_change_an_empty_directory_but_by_starting_it() {
    let directory = Directory::new();
    let reply = directory
        .edit("mallory", "hub.add", json!({ "id": "x", "name": "X" }))
        .await;
    assert!(turned_back(&reply, "can't change the directory"));
    assert!(
        directory
            .store
            .keys()
            .iter()
            .all(|key| !key.starts_with("dir/hub"))
    );
}

#[tokio::test]
async fn the_directory_can_be_started_only_once() {
    let directory = Directory::started().await;
    let reply = directory
        .edit("mallory", "directory.start", json!({}))
        .await;
    assert!(turned_back(&reply, "already been started"));
    let mallory = Place::Admin(i("mallory")).key();
    assert_eq!(
        directory
            .store
            .snapshot()
            .await
            .unwrap()
            .get(&mallory)
            .await
            .unwrap(),
        None
    );
}

#[tokio::test]
async fn starting_records_the_store_format() {
    let directory = Directory::started().await;
    let bytes = directory
        .store
        .snapshot()
        .await
        .unwrap()
        .get(&Place::Format.key())
        .await
        .unwrap();
    assert_eq!(
        kit_store::from_row::<u32>(&bytes.unwrap()),
        Ok(kit_store::FORMAT)
    );
}

#[tokio::test]
async fn only_an_administrator_changes_the_directory() {
    let directory = Directory::started().await;
    let reply = directory
        .edit("anna", "hub.add", json!({ "id": "three", "name": "Three" }))
        .await;
    assert!(turned_back(&reply, "can't change the directory"));
    let log_head = directory
        .store
        .snapshot()
        .await
        .unwrap()
        .get(&Scope::Directory.head())
        .await;
    assert!(log_head.unwrap().is_some(), "the refusal is on the record");
}

#[tokio::test]
async fn people_join_a_project_only_from_its_hub() {
    let directory = Directory::started().await;
    let args = json!({ "project": "p", "person": "dan" });
    let reply = directory
        .edit("system", "project.person", args.clone())
        .await;
    assert!(turned_back(&reply, "isn't in the project's hub"));
    directory
        .edit(
            "system",
            "hub.external",
            json!({ "hub": "one", "person": "dan" }),
        )
        .await;
    assert!(matches!(
        directory.edit("system", "project.person", args).await,
        Reply::Ack { .. }
    ));
}

#[tokio::test]
async fn someones_first_hub_is_their_home() {
    let directory = Directory::started().await;
    let args = json!({ "hub": "two", "person": "anna" });
    assert!(matches!(
        directory.edit("system", "hub.user", args).await,
        Reply::Ack { .. }
    ));
    let mut snapshot = directory.store.snapshot().await.unwrap();
    let home = snapshot
        .get(&ConstructPlace::Home(i("anna")).key())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(kit_store::from_row::<String>(&home), Ok("one".to_owned()));
}

#[tokio::test]
async fn nobody_joins_a_hub_who_doesnt_exist() {
    let directory = Directory::started().await;
    let args = json!({ "hub": "one", "person": "nobody" });
    let reply = directory.edit("system", "hub.user", args).await;
    assert!(turned_back(&reply, "no such person"));
}

#[tokio::test]
async fn access_follows_the_rows_at_once() {
    let directory = Directory::started().await;
    let anna = i("anna");
    let project = i("p");
    let target = Target::Project(&project);
    assert!(
        !directory
            .access
            .allowed(&anna, "project.open", target, None)
            .await
            .unwrap()
    );
    let args = json!({ "project": "p", "team": "arch", "person": "anna" });
    directory.edit("system", "team.person", args).await;
    assert!(
        directory
            .access
            .allowed(&anna, "project.open", target, None)
            .await
            .unwrap()
    );
    let team = i("arch");
    let wip = i("wip");
    let folder = Target::Folder(&project, &team, &wip);
    assert!(
        directory
            .access
            .allowed(&anna, "folder.open", folder, None)
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn a_login_binds_only_to_the_address_of_the_person_binding_it() {
    let directory = Directory::started().await;
    let stolen = json!({ "login": "l1", "email_hash": "aa" });
    let reply = directory.edit("dan", "login.bind", stolen).await;
    assert!(turned_back(&reply, "belongs to someone else"));
    let own = json!({ "login": "l2", "email_hash": "dd" });
    assert!(matches!(
        directory.edit("dan", "login.bind", own).await,
        Reply::Ack { .. }
    ));
}

#[tokio::test]
async fn nonsense_arguments_are_turned_back_not_crashed_on() {
    let directory = Directory::started().await;
    for args in [
        json!({}),
        json!({ "id": "a/b", "name": "x" }),
        json!("text"),
        Value::Null,
    ] {
        let reply = directory.edit("system", "hub.add", args).await;
        assert!(turned_back(&reply, "isn't valid"), "{reply:?}");
    }
}

#[tokio::test]
async fn the_directory_log_replays() {
    let directory = Directory::started().await;
    let mut snapshot = directory.store.snapshot().await.unwrap();
    let check = verify_log(&mut snapshot, &Scope::Directory).await.unwrap();
    assert_eq!(check.entries, 9);
}

/// A row of the directory, read as `T`, if it is there.
async fn row<T: serde::de::DeserializeOwned>(
    directory: &Directory,
    place: ConstructPlace,
) -> Option<T> {
    let mut snapshot = directory.store.snapshot().await.unwrap();
    let bytes = snapshot.get(&place.key()).await.unwrap()?;
    Some(kit_store::from_row(&bytes).unwrap())
}

/// Whether Anna may open project P, open her team's WIP folder in it, and make a model there.
async fn anna_may(directory: &Directory) -> [bool; 3] {
    let (anna, project, team, wip) = (i("anna"), i("p"), i("arch"), i("wip"));
    let mut may = [false; 3];
    let asked = [
        ("project.open", Target::Project(&project)),
        ("folder.open", Target::Folder(&project, &team, &wip)),
        ("model.add", Target::Team(&project, &team)),
    ];
    for (answer, (action, target)) in may.iter_mut().zip(asked) {
        *answer = directory
            .access
            .allowed(&anna, action, target, None)
            .await
            .unwrap();
    }
    may
}

fn acked(reply: &Reply) -> bool {
    matches!(reply, Reply::Ack { .. })
}

#[tokio::test]
async fn a_project_keeps_its_number_and_is_renamed_and_renumbered_by_its_commands() {
    let directory = Directory::started().await;
    let number = |project: &str| ConstructPlace::ProjectNumber(i(project));
    let add = json!({ "id": "q", "name": "Q", "hub": "one", "number": " 24-017 " });
    assert!(acked(&directory.edit("system", "project.add", add).await));
    assert_eq!(
        row::<String>(&directory, number("q")).await.as_deref(),
        Some("24-017")
    );
    // One made without a number has none.
    assert_eq!(row::<String>(&directory, number("p")).await, None);

    let rename = |project: &str, name: &str, number: &str| json!({ "project": project, "name": name, "number": number });
    let reply = directory
        .edit("system", "project.rename", rename("p", " Pier ", " 7 "))
        .await;
    assert!(acked(&reply));
    let project: Project = row(&directory, ConstructPlace::Project(i("p")))
        .await
        .unwrap();
    assert_eq!(
        (project.name.as_str(), project.hub.as_str()),
        ("Pier", "one")
    );
    assert_eq!(
        row::<String>(&directory, number("p")).await.as_deref(),
        Some("7")
    );
    // An empty number takes it away.
    let reply = directory
        .edit("system", "project.rename", rename("p", "Pier", " "))
        .await;
    assert!(acked(&reply));
    assert_eq!(row::<String>(&directory, number("p")).await, None);

    for (args, words) in [
        (rename("nothing", "N", ""), "There's no such project."),
        (rename("p", " ", "9"), "A project needs a name."),
    ] {
        let reply = directory.edit("system", "project.rename", args).await;
        assert!(turned_back(&reply, words), "{reply:?}");
    }
    let reply = directory
        .edit("anna", "project.rename", rename("p", "Mine", ""))
        .await;
    assert!(turned_back(&reply, "can't change the directory"));
    let project: Project = row(&directory, ConstructPlace::Project(i("p")))
        .await
        .unwrap();
    assert_eq!(project.name, "Pier");
    assert_eq!(row::<String>(&directory, number("p")).await, None);
}

#[tokio::test]
async fn a_project_in_the_bin_opens_for_nobody_and_nothing_in_it_does_until_it_is_restored() {
    let directory = Directory::started().await;
    let args = json!({ "project": "p", "team": "arch", "person": "anna" });
    assert!(acked(&directory.edit("system", "team.person", args).await));
    assert_eq!(anna_may(&directory).await, [true; 3]);

    let bin = |project: &str| json!({ "project": project });
    let reply = directory
        .edit("system", "project.bin", bin("nothing"))
        .await;
    assert!(turned_back(&reply, "There's no such project."));
    assert!(acked(
        &directory.edit("system", "project.bin", bin("p")).await
    ));
    let binned: Binned = row(&directory, ConstructPlace::ProjectBinned(i("p")))
        .await
        .unwrap();
    assert_eq!(binned.by, i("system"));
    assert!(binned.at_ms > 1_700_000_000_000);
    let reply = directory.edit("system", "project.bin", bin("p")).await;
    assert!(turned_back(&reply, "That project is in the bin already."));
    assert_eq!(anna_may(&directory).await, [false; 3]);
    // Anna, no administrator, can't take it out.
    let reply = directory.edit("anna", "project.restore", bin("p")).await;
    assert!(turned_back(&reply, "can't change the directory"));

    assert!(acked(
        &directory.edit("system", "project.restore", bin("p")).await
    ));
    assert_eq!(
        row::<Binned>(&directory, ConstructPlace::ProjectBinned(i("p"))).await,
        None
    );
    assert_eq!(anna_may(&directory).await, [true; 3]);
    let reply = directory.edit("system", "project.restore", bin("p")).await;
    assert!(turned_back(&reply, "That project isn't in the bin."));
}
