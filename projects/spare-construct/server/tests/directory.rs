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
use construct_model::rows::{Binned, HubRole, Project};
use kit_accounts::Cedar;
use kit_core::Id;
use kit_ops::Edit;
use kit_store::memory::Memory;
use kit_store::{Kv, Place, Reader, Scope};
use kit_sync::{Orderers, Reply, Submit, SystemClock, verify_log};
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

    /// An edit from a client of its own.
    fn edit_of(&self, person: &str, cmd: &str, args: Value) -> Edit {
        let n = self
            .counter
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Edit {
            person: i(person),
            client: i(&format!("c{n}")),
            counter: 1,
            base: 0,
            target: i(person),
            cmd: cmd.to_owned(),
            args,
            author_ms: 0,
        }
    }

    async fn edit(&self, person: &str, cmd: &str, args: Value) -> Reply {
        let edit = self.edit_of(person, cmd, args);
        self.orderers.run(&Scope::Directory, edit).await.unwrap()
    }

    /// Edits handed in together, before the orderer runs, so they are ordered in one batch; and
    /// their answers, in the same order.
    async fn batch(&self, edits: Vec<Edit>) -> Vec<Reply> {
        let orderer = self.orderers.get(&Scope::Directory).await;
        let mut answers = Vec::new();
        for edit in edits {
            let (reply, answer) = tokio::sync::mpsc::unbounded_channel();
            orderer.submit(Submit { edit, reply }).await.unwrap();
            answers.push(answer);
        }
        let mut replies = Vec::new();
        for mut answer in answers {
            replies.push(answer.recv().await.unwrap());
        }
        replies
    }

    /// A directory row, read as `T`.
    async fn row<T: serde::de::DeserializeOwned>(&self, place: ConstructPlace) -> Option<T> {
        let mut snapshot = self.store.snapshot().await.unwrap();
        let bytes = snapshot.get(&place.key()).await.unwrap()?;
        Some(kit_store::from_row(&bytes).unwrap())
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

/// Two asks to put one person in a hub, ordered in one batch: the first joins, and the second is
/// refused by the command in the log's own order, not by a look taken before either was ordered,
/// so the first one's place stands.
#[tokio::test]
async fn two_joins_of_one_person_in_one_batch_put_them_in_once() {
    let directory = Directory::started().await;
    let joins = ["user", "external"].map(|role| {
        let args = json!({ "hub": "one", "person": "dan", "role": role });
        directory.edit_of("system", "hub.join", args)
    });
    let replies = directory.batch(joins.into()).await;
    assert!(matches!(replies[0], Reply::Ack { .. }), "{:?}", replies[0]);
    assert!(
        turned_back(&replies[1], "That person is already in this hub."),
        "{:?}",
        replies[1]
    );
    let member = ConstructPlace::MemberOfHub {
        person: i("dan"),
        hub: i("one"),
    };
    assert_eq!(directory.row(member).await, Some(HubRole::User));
    let hub_side = ConstructPlace::HubUser {
        hub: i("one"),
        person: i("dan"),
    };
    assert_eq!(directory.row(hub_side).await, Some(HubRole::User));
    // His home is still the first hub he joined.
    let home = ConstructPlace::Home(i("dan"));
    assert_eq!(directory.row(home).await, Some("two".to_owned()));
}

/// `hub.join` takes only a hub and a person that are there; someone joining as one of a hub's own
/// people makes it their home if they have none, and as an external one never does.
#[tokio::test]
async fn a_join_needs_the_hub_and_the_person_and_only_ones_own_hub_is_home() {
    let directory = Directory::started().await;
    let reply = directory
        .edit(
            "system",
            "hub.join",
            json!({ "hub": "nowhere", "person": "nobody", "role": "user" }),
        )
        .await;
    assert!(turned_back(&reply, "There's no such hub."), "{reply:?}");
    let reply = directory
        .edit(
            "system",
            "hub.join",
            json!({ "hub": "one", "person": "nobody", "role": "user" }),
        )
        .await;
    assert!(turned_back(&reply, "There's no such person."), "{reply:?}");
    let reply = directory
        .edit(
            "system",
            "hub.join",
            json!({ "hub": "one", "person": "dan", "role": "owner" }),
        )
        .await;
    assert!(turned_back(&reply, "isn't valid"), "{reply:?}");
    let eve = json!({ "id": "eve", "name": "Eve", "email_hash": "ee" });
    let reply = directory.edit("system", "person.add", eve).await;
    assert!(matches!(reply, Reply::Ack { .. }), "{reply:?}");
    let home = || ConstructPlace::Home(i("eve"));
    let join = |hub: &str, role: &str| json!({ "hub": hub, "person": "eve", "role": role });
    let reply = directory
        .edit("system", "hub.join", join("one", "external"))
        .await;
    assert!(matches!(reply, Reply::Ack { .. }), "{reply:?}");
    assert_eq!(directory.row::<String>(home()).await, None);
    let reply = directory
        .edit("system", "hub.join", join("two", "user"))
        .await;
    assert!(matches!(reply, Reply::Ack { .. }), "{reply:?}");
    assert_eq!(directory.row(home()).await, Some("two".to_owned()));
    let member = ConstructPlace::MemberOfHub {
        person: i("eve"),
        hub: i("one"),
    };
    assert_eq!(directory.row(member).await, Some(HubRole::External));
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
        directory.row::<String>(number("q")).await.as_deref(),
        Some("24-017")
    );
    // One made without a number has none.
    assert_eq!(directory.row::<String>(number("p")).await, None);

    let rename = |project: &str, name: &str, number: &str| json!({ "project": project, "name": name, "number": number });
    let reply = directory
        .edit("system", "project.rename", rename("p", " Pier ", " 7 "))
        .await;
    assert!(acked(&reply));
    let project: Project = directory
        .row(ConstructPlace::Project(i("p")))
        .await
        .unwrap();
    assert_eq!(
        (project.name.as_str(), project.hub.as_str()),
        ("Pier", "one")
    );
    assert_eq!(
        directory.row::<String>(number("p")).await.as_deref(),
        Some("7")
    );
    // An empty number takes it away.
    let reply = directory
        .edit("system", "project.rename", rename("p", "Pier", " "))
        .await;
    assert!(acked(&reply));
    assert_eq!(directory.row::<String>(number("p")).await, None);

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
    let project: Project = directory
        .row(ConstructPlace::Project(i("p")))
        .await
        .unwrap();
    assert_eq!(project.name, "Pier");
    assert_eq!(directory.row::<String>(number("p")).await, None);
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
    let binned: Binned = directory
        .row(ConstructPlace::ProjectBinned(i("p")))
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
        directory
            .row::<Binned>(ConstructPlace::ProjectBinned(i("p")))
            .await,
        None
    );
    assert_eq!(anna_may(&directory).await, [true; 3]);
    let reply = directory.edit("system", "project.restore", bin("p")).await;
    assert!(turned_back(&reply, "That project isn't in the bin."));
}

/// Two projects asked for with one name in one batch, and a rename onto a name in the batch that
/// gives it, behind the real rules: the log orders them and each command reads the hub's projects
/// in its own transaction, so the second of each is turned back and nothing is left of it.
#[tokio::test]
async fn one_project_name_asked_for_twice_at_once_is_given_once() {
    let directory = Directory::started().await;
    let create = |id: &str, name: &str, team: &str| {
        let args = json!({
            "id": id, "hub": "one", "name": name, "number": "", "maker": "anna",
            "team": { "id": team, "name": "Studio" },
        });
        directory.edit_of("system", "project.create", args)
    };
    let said = directory
        .batch(vec![
            create("quay", "Quay", "studio"),
            create("tower", " QUAY ", "crane"),
        ])
        .await;
    assert!(acked(&said[0]), "{said:?}");
    let taken = "This hub has a project named Quay already.";
    assert!(turned_back(&said[1], taken), "{said:?}");
    let keys = directory.store.keys();
    assert!(keys.iter().any(|key| key.contains("studio")));
    assert!(
        keys.iter()
            .all(|key| !key.contains("tower") && !key.contains("crane"))
    );

    let rename = json!({ "project": "p", "name": "pier", "number": "" });
    let rename = directory.edit_of("system", "project.rename", rename);
    let said = directory
        .batch(vec![create("pier", "Pier", "deck"), rename])
        .await;
    assert!(acked(&said[0]), "{said:?}");
    let taken = "This hub has a project named Pier already.";
    assert!(turned_back(&said[1], taken), "{said:?}");
    let project: Project = directory
        .row(ConstructPlace::Project(i("p")))
        .await
        .unwrap();
    assert_eq!(project.name, "P");

    // The log replays the same, turned back and all.
    let mut snapshot = directory.store.snapshot().await.unwrap();
    let check = verify_log(&mut snapshot, &Scope::Directory).await.unwrap();
    assert_eq!(check.entries, 13);
}
