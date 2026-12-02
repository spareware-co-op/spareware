//! A model's versions on the server, in-process on the test store, so these run without TiKV: the
//! list (who, when, the comment, named or automatic, the log number), saving a version, the
//! automatic versions at a quiet gap and at a count of edits, a version opened read-only (the
//! model as it stood, matching what the model was when it stood so, exactly), and who may do any
//! of it.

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

use construct_api::cloud::spaces::folders;
use construct_api::cloud::versions::{Page, index_key, point_key, points};
use construct_api::cloud::{POLICY, ProjectCommands, SCHEMA};
use construct_model::geometry::Geometry;
use construct_model::keys::Place as ModelPlace;
use construct_model::rows::Model;
use kit_accounts::{Accounts, Cedar, SignInSettings};
use kit_core::Id;
use kit_store::memory::{Memory, MemoryFiles};
use kit_store::{
    Key, Kv, Place as KitPlace, Prefix, Reader, Scope, StoreError, Txn, read_row, to_row,
};
use kit_sync::{Clock, Orderers, read_log};
use serde_json::{Value, json};
use spare_server::as_of::{AsOf, Weighed};
use spare_server::backup;
use spare_server::directory::DirectoryCommands;
use spare_server::http::Served;
use spare_server::seed::seed;
use spare_server::service::{Access, Refusal, Service};
use spare_server::shapes::VersionSteps;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const PROJECT: &str = "example-1";
const ARCH: &str = "arch-model";
const MINUTE: u64 = 60_000;
/// The log's time between one edit and the next: longer than a claim lasts (30 s), so that one person
/// is never turned away from what another touched a moment ago.
const STEP: u64 = 31_000;
/// What a refusal says of a comment that holds a character that moves the text or shows nothing.
const HIDDEN: &str = "A version's comment can't hold a line break, a control character, or a character that shows nothing (such as a zero-width space or a text-direction mark).";

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

/// The orderer's time, set by the test: what the log says about when is what the test chose.
struct Manual(AtomicU64);

impl Clock for Manual {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// A whole server over `store`, on the log's time `clock`, with `extra` rules added to the access
/// policy and the keepers writing the versions `steps` at a time.
fn build<K: Kv>(
    store: &K,
    files: &MemoryFiles,
    clock: &Arc<Manual>,
    extra: &str,
    steps: VersionSteps,
) -> Service<K, MemoryFiles> {
    let geometry: Arc<dyn Geometry> = construct_regen::geometry();
    let clock: Arc<dyn Clock> = clock.clone();
    let cedar = Cedar::new(
        &format!(
            "{POLICY}
{extra}"
        ),
        SCHEMA,
    )
    .unwrap();
    let access = Arc::new(Access::new(store.clone(), cedar));
    let commands = Arc::new(DirectoryCommands::new(access.clone()));
    let directory = Orderers::new(store.clone(), commands, clock.clone(), 50);
    let settings = SignInSettings {
        issuer: "http://localhost:9".to_owned(),
        client_id: String::new(),
        client_secret: String::new(),
        public_url: "http://localhost:8".to_owned(),
    };
    let accounts = Accounts::new(store.clone(), clock.clone(), settings, directory);
    let commands = ProjectCommands::new(store.clone(), access.clone(), 30_000, geometry.edition());
    let orderers = Orderers::new(store.clone(), Arc::new(commands), clock.clone(), 50);
    Service::new(
        store.clone(),
        access,
        accounts,
        orderers,
        clock,
        files.clone(),
        geometry,
    )
    .with_version_steps(steps)
}

/// A rule that lets everyone on a project read the models of its teams, which the policy does not:
/// there, whoever may read a model may edit it. With it a person can read a model and not edit it.
const READERS: &str = r#"permit (principal, action == Spare::Action::"model.read", resource)
when { principal in resource.folder.team.project };"#;

struct Stack {
    store: Memory,
    files: MemoryFiles,
    clock: Arc<Manual>,
    service: Service<Memory, MemoryFiles>,
    extra: &'static str,
    steps: VersionSteps,
}

impl Stack {
    /// The example data, made at 5,000,000 ms of the log's time.
    async fn seeded() -> Self {
        Self::seeded_with("", VersionSteps::default()).await
    }

    /// The example data on a server whose policy has `extra` rules, and whose keepers write the
    /// versions `steps` at a time.
    async fn seeded_with(extra: &'static str, steps: VersionSteps) -> Self {
        let store = Memory::new();
        let files = MemoryFiles::default();
        let clock = Arc::new(Manual(AtomicU64::new(5_000_000)));
        let service = build(&store, &files, &clock, extra, steps);
        seed(&store, &service).await.unwrap();
        Self {
            store,
            files,
            clock,
            service,
            extra,
            steps,
        }
    }

    /// A second server over the same store, which has opened nothing yet.
    fn another(&self) -> Service<Memory, MemoryFiles> {
        build(
            &self.store,
            &self.files,
            &self.clock,
            self.extra,
            self.steps,
        )
    }

    /// A second server over the same store that counts what it reads.
    fn counted(&self) -> (Service<Counting, MemoryFiles>, Counting) {
        let counting = Counting::over(&self.store);
        let service = build(&counting, &self.files, &self.clock, self.extra, self.steps);
        (service, counting)
    }

    fn later(&self, ms: u64) {
        self.clock.0.fetch_add(ms, Ordering::SeqCst);
    }

    fn now(&self) -> u64 {
        self.clock.0.load(Ordering::SeqCst)
    }

    /// An edit of `model`, [`STEP`] of the log's time after the last.
    async fn edit(&self, who: &str, model: &str, cmd: &str, args: Value) -> Result<u64, Refusal> {
        self.later(STEP);
        self.service
            .edit(&i(who), &i(PROJECT), &i(model), cmd, args)
            .await
    }

    async fn save(&self, who: &str, model: &str, comment: &str) -> Result<u64, Refusal> {
        self.edit(who, model, "version.save", json!({ "comment": comment }))
            .await
    }

    async fn settings(&self, gap: u32, count: u32) -> u64 {
        let args = json!({ "gap_minutes": gap, "count": count });
        self.edit("anna", ARCH, "version.settings", args)
            .await
            .unwrap()
    }

    async fn move_door(&self, who: &str, door: &str, x: i64) -> u64 {
        let args = json!({ "element": door, "placement": { "x": x, "y": -50, "z": 0 } });
        self.edit(who, ARCH, "element.move", args).await.unwrap()
    }

    async fn versions(&self, who: &str, model: &str) -> Value {
        let list = self
            .service
            .versions(&i(who), &i(PROJECT), &i(model), Page::widest())
            .await
            .unwrap();
        serde_json::to_value(list).unwrap()
    }

    /// The log numbers of a model's versions, newest first.
    async fn seqs(&self, model: &str) -> Vec<u64> {
        self.versions("anna", model).await["versions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["seq"].as_u64().unwrap())
            .collect()
    }

    /// A version opened, as the page reads it, as JSON.
    async fn open(&self, service: &Service<Memory, MemoryFiles>, seq: u64) -> Value {
        let file = service
            .version_file(&i("anna"), &i(PROJECT), &i(ARCH), seq)
            .await
            .unwrap();
        serde_json::to_value(file).unwrap()
    }

    /// Waits for the shape keeper's checkpoints to stop landing.
    async fn quiet(&self) -> String {
        let mut last = backup::digest(&self.store, &self.files).await.unwrap();
        loop {
            tokio::time::sleep(Duration::from_millis(1600)).await;
            let now = backup::digest(&self.store, &self.files).await.unwrap();
            if now == last {
                return now;
            }
            last = now;
        }
    }
}

fn refused<T: std::fmt::Debug>(answer: Result<T, Refusal>) -> bool {
    answer
        .err()
        .is_some_and(|refusal| matches!(refusal, Refusal::Refused(_)))
}

fn not_found<T: std::fmt::Debug>(answer: Result<T, Refusal>) -> bool {
    answer
        .err()
        .is_some_and(|refusal| matches!(refusal, Refusal::NotFound))
}

/// The elements of an opened version by ID.
fn elements(file: &Value) -> std::collections::BTreeMap<String, Value> {
    file["elements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (e["element"]["id"].as_str().unwrap().to_owned(), e.clone()))
        .collect()
}

/// A parameter of the project that Anna defines and binds to doors, so an element's parameters
/// are something that changes through the log.
async fn define_sill(stack: &Stack) {
    let sill = json!({ "definition": { "id": "P-sill", "name": "Sill height", "kind": "length",
                                       "holder": "instance", "choices": [] } });
    stack
        .edit("anna", ARCH, "parameter.define", sill)
        .await
        .unwrap();
    let bind = json!({ "parameter": "P-sill", "categories": [300], "default": "0" });
    stack
        .edit("anna", ARCH, "parameter.bind", bind)
        .await
        .unwrap();
}

async fn set_sill(stack: &Stack, who: &str, door: &str, value: &str) -> u64 {
    let args = json!({ "element": door, "parameter": "P-sill", "value": value });
    stack.edit(who, ARCH, "element.param", args).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_model_with_no_versions_lists_none_and_the_default_settings() {
    let stack = Stack::seeded().await;
    let list = stack.versions("anna", ARCH).await;
    assert_eq!(list["settings"], json!({ "gap_minutes": 15, "count": 200 }));
    assert_eq!(list["versions"], json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_saved_version_is_listed_with_who_when_and_its_comment() {
    let stack = Stack::seeded().await;
    stack.move_door("anna", "D-101", 2600).await;
    stack.later(30_000);
    let at = stack.now() + STEP;
    let seq = stack
        .save("ben", ARCH, "  For the consent set  ")
        .await
        .unwrap();
    stack.move_door("anna", "D-101", 2700).await;

    let list = stack.versions("anna", ARCH).await;
    assert_eq!(
        list["versions"],
        json!([{
            "seq": seq, "model": ARCH, "by": "ben", "by_name": "Ben", "at_ms": at,
            "kind": "named", "comment": "  For the consent set  "
        }])
    );
    // The time is the log's, so it is the same in every list, however many are made and when.
    stack.later(10 * MINUTE);
    assert_eq!(
        stack.versions("ben", ARCH).await["versions"],
        list["versions"]
    );
    // Another model of the project has its own.
    assert_eq!(
        stack.versions("anna", "interiors-model").await["versions"],
        json!([])
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn versions_come_newest_first_and_each_model_keeps_its_own() {
    let stack = Stack::seeded().await;
    let first = stack.save("anna", ARCH, "First").await.unwrap();
    let other = stack
        .save("ben", "interiors-model", "Joinery")
        .await
        .unwrap();
    stack.move_door("anna", "D-101", 2650).await;
    let second = stack.save("ben", ARCH, "Second").await.unwrap();
    assert_eq!(stack.seqs(ARCH).await, [second, first]);
    assert_eq!(stack.seqs("interiors-model").await, [other]);
}

#[tokio::test(flavor = "multi_thread")]
async fn who_may_list_open_and_save() {
    let stack = Stack::seeded().await;
    let seq = stack.save("anna", ARCH, "Kept").await.unwrap();
    let (project, model) = (i(PROJECT), i(ARCH));
    // Dan and Eve have no part in the Architecture team's model.
    for outsider in ["dan", "eve"] {
        let who = i(outsider);
        assert!(
            refused(
                stack
                    .service
                    .versions(&who, &project, &model, Page::default())
                    .await
            ),
            "{outsider}"
        );
        assert!(
            refused(
                stack
                    .service
                    .version_file(&who, &project, &model, seq)
                    .await
            ),
            "{outsider}"
        );
        assert!(
            refused(
                stack
                    .service
                    .version_parameters(&who, &project, &model, seq, &i("D-101"))
                    .await
            ),
            "{outsider}"
        );
        assert!(
            refused(stack.save(outsider, ARCH, "Mine").await),
            "{outsider} saved a version"
        );
        // Dan is on the project (he reads what its teams share) and has no part in this team's
        // model: he cannot change when its versions are made either.
        let settings = json!({ "gap_minutes": 1, "count": 2 });
        assert!(
            refused(
                stack
                    .edit(outsider, ARCH, "version.settings", settings)
                    .await
            ),
            "{outsider} set the automatic versions"
        );
    }
    assert_eq!(stack.seqs(ARCH).await, [seq], "nothing was saved");
    let list = stack.versions("anna", ARCH).await;
    assert_eq!(
        list["settings"],
        json!({ "gap_minutes": 15, "count": 200 }),
        "the settings were not changed"
    );
    // A teammate does all of it.
    assert!(stack.save("ben", ARCH, "Ben's").await.is_ok());
    stack.settings(20, 100).await;
    assert_eq!(
        stack.versions("ben", ARCH).await["settings"],
        json!({ "gap_minutes": 20, "count": 100 })
    );
    // The settings are the model's own: another model of the project keeps the defaults.
    assert_eq!(
        stack.versions("anna", "interiors-model").await["settings"],
        json!({ "gap_minutes": 15, "count": 200 })
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_version_that_is_not_one_is_not_found() {
    let stack = Stack::seeded().await;
    let moved = stack.move_door("anna", "D-101", 2600).await;
    let named = stack.save("anna", ARCH, "Kept").await.unwrap();
    let elsewhere = stack
        .save("anna", "interiors-model", "Joinery")
        .await
        .unwrap();
    let (anna, project, arch) = (i("anna"), i(PROJECT), i(ARCH));
    // An ordinary edit's number, nothing, past the end of the log, and another model's version.
    for seq in [moved, 0, named + 1_000_000, elsewhere] {
        assert!(
            not_found(
                stack
                    .service
                    .version_file(&anna, &project, &arch, seq)
                    .await
            ),
            "{seq}"
        );
        assert!(
            not_found(
                stack
                    .service
                    .version_parameters(&anna, &project, &arch, seq, &i("D-101"))
                    .await
            ),
            "{seq}"
        );
    }
    assert!(
        stack
            .service
            .version_file(&anna, &project, &arch, named)
            .await
            .is_ok()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_comment_that_says_nothing_is_turned_back_and_nothing_is_saved() {
    let stack = Stack::seeded().await;
    for (comment, words) in [
        ("   ", "Say what this version is for: type a comment."),
        (
            &"x".repeat(201),
            "A version's comment can be at most 200 characters.",
        ),
        ("two\nlines", HIDDEN),
        ("two\u{2028}lines", HIDDEN),
        ("gnp.exe\u{202e}fdp", HIDDEN),
        ("a\u{200b}b", HIDDEN),
        (
            "\u{200b}\u{200b}",
            "Say what this version is for: type a comment.",
        ),
    ] {
        match stack.save("anna", ARCH, comment).await {
            Err(Refusal::Refused(reason)) => assert_eq!(reason, words),
            other => panic!("expected a refusal, got {other:?}"),
        }
    }
    assert_eq!(stack.seqs(ARCH).await, Vec::<u64>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_count_of_edits_makes_an_automatic_version() {
    let stack = Stack::seeded().await;
    stack.settings(0, 3).await;
    stack.save("anna", ARCH, "Start").await.unwrap(); // the count starts here
    let mut made = Vec::new();
    for n in 0..7_i64 {
        let who = if n % 2 == 0 { "anna" } else { "ben" };
        let seq = stack.move_door(who, "D-101", 2000 + n * 10).await;
        // The log's time of the entry: what a version made by it must carry.
        made.push((who, seq, stack.now()));
    }
    let list = stack.versions("anna", ARCH).await;
    let automatic: Vec<&Value> = list["versions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["kind"] == "automatic")
        .collect();
    // The third and sixth edits since the name complete a count of three.
    assert_eq!(automatic.len(), 2, "{list}");
    assert_eq!(automatic[0]["seq"], made[5].1);
    assert_eq!(automatic[1]["seq"], made[2].1);
    for (version, edit) in [(automatic[0], made[5]), (automatic[1], made[2])] {
        assert_eq!(version["why"], "count");
        assert_eq!(
            version["by"], edit.0,
            "the person is the author of the edit it stands at"
        );
        assert_eq!(version["comment"], "");
        assert_eq!(
            version["at_ms"], edit.2,
            "its time is the log's time of the edit it stands at"
        );
    }
    assert_eq!(list["settings"], json!({ "gap_minutes": 0, "count": 3 }));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_quiet_gap_makes_an_automatic_version_of_the_model_as_it_was_left() {
    let stack = Stack::seeded().await;
    stack.settings(10, 0).await;
    stack.save("anna", ARCH, "Start").await.unwrap();
    stack.move_door("anna", "D-101", 2100).await;
    let left = stack.move_door("ben", "D-101", 2200).await;
    // Nine minutes is not a quiet gap; a further ten is.
    stack.later(9 * MINUTE);
    let last_edit = stack.move_door("anna", "D-101", 2300).await;
    let at_last = stack.now();
    assert_eq!(stack.seqs(ARCH).await.len(), 1, "only the name");
    stack.later(10 * MINUTE);
    stack.move_door("anna", "D-101", 2400).await;
    let list = stack.versions("anna", ARCH).await;
    let versions = list["versions"].as_array().unwrap();
    assert_eq!(versions.len(), 2);
    let gap = &versions[0];
    assert_eq!(gap["kind"], "automatic");
    assert_eq!(gap["why"], "gap");
    assert_eq!(
        gap["seq"].as_u64().unwrap(),
        last_edit,
        "the edit before the one that broke the quiet"
    );
    assert_eq!(gap["by"], "anna");
    assert_eq!(
        gap["at_ms"], at_last,
        "its time is that edit's, from the log"
    );
    assert!(last_edit > left);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_version_opened_is_the_model_as_it_was_and_not_as_it_is() {
    let stack = Stack::seeded().await;
    define_sill(&stack).await;
    stack.move_door("anna", "D-101", 2600).await;
    set_sill(&stack, "ben", "D-101", "0.15 m").await;
    let seq = stack
        .save("anna", ARCH, "Before the changes")
        .await
        .unwrap();
    // After it: a door moved again, another deleted, a value changed.
    stack.move_door("ben", "D-101", 2900).await;
    stack
        .edit("ben", ARCH, "element.delete", json!({ "element": "D-102" }))
        .await
        .unwrap();
    set_sill(&stack, "anna", "D-101", "0.30 m").await;
    stack.service.regenerate(&i(PROJECT)).await.unwrap();

    let then = stack.open(&stack.service, seq).await;
    let now = stack
        .service
        .version_file(
            &i("anna"),
            &i(PROJECT),
            &i(ARCH),
            stack.save("ben", ARCH, "Now").await.unwrap(),
        )
        .await
        .map(|f| serde_json::to_value(f).unwrap())
        .unwrap();
    assert_eq!(then["seq"], seq);
    assert_eq!(then["document"], ARCH);
    assert_eq!(then["version"]["seq"], seq);
    assert_eq!(then["version"]["by_name"], "Anna");
    assert_eq!(then["version"]["comment"], "Before the changes");
    let (then_els, now_els) = (elements(&then), elements(&now));
    assert!(
        then_els.contains_key("D-102"),
        "the door deleted later was there"
    );
    assert!(!now_els.contains_key("D-102"));
    assert_eq!(then_els.len(), now_els.len() + 1);
    assert_eq!(then_els["D-101"]["element"]["placement"]["x"], 2600);
    assert_eq!(now_els["D-101"]["element"]["placement"]["x"], 2900);
    assert_ne!(
        then_els["D-101"]["built"], now_els["D-101"]["built"],
        "its shape moved with it"
    );

    // Its parameters, as they were.
    let (anna, project, arch) = (i("anna"), i(PROJECT), i(ARCH));
    let view = stack
        .service
        .version_parameters(&anna, &project, &arch, seq, &i("D-101"))
        .await
        .unwrap();
    let view = serde_json::to_value(view).unwrap();
    let sill = view["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "Sill height")
        .unwrap();
    assert_eq!(sill["shown"], "150 mm");
    let live = serde_json::to_value(
        stack
            .service
            .parameters(&anna, &project, &arch, &i("D-101"))
            .await
            .unwrap(),
    )
    .unwrap();
    let live_sill = live["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "Sill height")
        .unwrap();
    assert_eq!(live_sill["shown"], "300 mm");
    // An element that was not there then is not found.
    stack
        .edit(
            "ben",
            ARCH,
            "element.create",
            json!({ "element": "D-NEW", "kind": "door", "level": 1,
                    "placement": { "x": 100, "y": 0, "z": 0 },
                    "recipe": { "owner": "construct", "schema": 1, "op": "door.single", "op_version": 1,
                                "args": { "width": 900, "thickness": 100, "height": 2100, "axis": "x" } },
                    "props": { "category": "Doors" } }),
        )
        .await
        .unwrap();
    assert!(not_found(
        stack
            .service
            .version_parameters(&anna, &project, &arch, seq, &i("D-NEW"))
            .await
    ));
}

/// The model rebuilt at a version's point is what the model was when it stood there, exactly: the
/// same edits, run on a second server that stops at that point, give the same file. The version
/// comes out of the first server's log with later edits on top of it.
#[tokio::test(flavor = "multi_thread")]
async fn a_version_matches_the_model_as_it_stood_exactly() {
    async fn story(stack: &Stack, save: bool) -> Option<u64> {
        define_sill(stack).await;
        stack.move_door("anna", "D-101", 2600).await;
        set_sill(stack, "ben", "D-101", "0.15 m").await;
        stack
            .edit("ben", ARCH, "element.delete", json!({ "element": "D-103" }))
            .await
            .unwrap();
        stack.move_door("anna", "D-102", 5800).await;
        if save {
            Some(stack.save("anna", ARCH, "The moment").await.unwrap())
        } else {
            None
        }
    }
    let first = Stack::seeded().await;
    let seq = story(&first, true).await.unwrap();
    // After the version: edits that change what the model is.
    first.move_door("ben", "D-101", 9999).await;
    first
        .edit("ben", ARCH, "element.delete", json!({ "element": "D-101" }))
        .await
        .unwrap();
    set_sill(&first, "anna", "D-102", "0.4 m").await;
    first.service.regenerate(&i(PROJECT)).await.unwrap();

    let second = Stack::seeded().await;
    story(&second, false).await;
    second.service.regenerate(&i(PROJECT)).await.unwrap();
    let published = second
        .service
        .publish(&i("anna"), &i(PROJECT), &i("arch"), &i(ARCH))
        .await
        .unwrap();
    let file = second
        .service
        .package_file(
            &i("anna"),
            &i(PROJECT),
            &i("arch"),
            &folders::shared(),
            &published.id,
        )
        .await
        .unwrap();
    let as_it_stood: Value = serde_json::from_slice(&file).unwrap();

    let opened = first.open(&first.service, seq).await;
    assert!(!elements(&opened).is_empty());
    assert_eq!(
        opened["elements"], as_it_stood["elements"],
        "every element, record, built row and display"
    );
    assert_eq!(opened["edition"], as_it_stood["edition"]);
    assert_eq!(opened["document"], as_it_stood["document"]);
    assert_eq!(opened["project"], as_it_stood["project"]);
    assert_eq!(opened["seq"], seq);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_version_is_the_same_bytes_every_time_and_from_any_server() {
    let stack = Stack::seeded().await;
    stack.move_door("anna", "D-101", 2600).await;
    let seq = stack.save("anna", ARCH, "Kept").await.unwrap();
    let once = stack.open(&stack.service, seq).await;
    stack.move_door("ben", "D-101", 2800).await;
    stack
        .edit("ben", ARCH, "element.delete", json!({ "element": "W-101" }))
        .await
        .unwrap();
    stack.service.regenerate(&i(PROJECT)).await.unwrap();
    // From the first server's kept rebuild, from another server with nothing kept, and after a
    // rebuild of every derived row of the project, which the log makes again.
    assert_eq!(stack.open(&stack.service, seq).await, once);
    let other = stack.another();
    assert_eq!(stack.open(&other, seq).await, once);
    let regen = construct_regen::regenerator::Regenerator::new(
        stack.store.clone(),
        stack.files.clone(),
        construct_regen::geometry(),
    )
    .with_bounds(construct_api::cloud::Tools::bounds());
    regen.rebuild(&i(PROJECT)).await.unwrap();
    let after_rebuild = stack.another();
    assert_eq!(stack.open(&after_rebuild, seq).await, once);
}

impl Stack {
    /// Forgets every row of versions the shape keeper wrote: a project whose rows were never
    /// written, which is what the first reader of a list used to write them for.
    async fn forget_versions(&self) {
        let mut snapshot = self.store.snapshot().await.unwrap();
        let mut txn = self.store.begin().await.unwrap();
        for model in [ARCH, "interiors-model", "site-setout"] {
            for (key, _) in snapshot
                .scan(&points(&i(PROJECT), &i(model)))
                .await
                .unwrap()
            {
                txn.delete(key).await.unwrap();
            }
        }
        txn.delete(index_key(&i(PROJECT))).await.unwrap();
        txn.commit().await.unwrap();
    }
}

/// Reading a version, or the list of them, writes nothing to the project. It starts from a project
/// whose rows of versions were never written (the case the first reader used to write them in),
/// so a reader that wrote them would show.
#[tokio::test(flavor = "multi_thread")]
async fn opening_a_version_writes_nothing_to_the_project() {
    let stack = Stack::seeded().await;
    stack.move_door("anna", "D-101", 2600).await;
    let seq = stack.save("anna", ARCH, "Kept").await.unwrap();
    stack.move_door("ben", "D-101", 2800).await;
    // The shape keeper settles, then every row it wrote of the versions is forgotten.
    stack.quiet().await;
    stack.forget_versions().await;
    let before = backup::digest(&stack.store, &stack.files).await.unwrap();
    assert_eq!(
        stack.seqs(ARCH).await,
        [seq],
        "listed from the log, with no row written"
    );
    let opened = stack.open(&stack.service, seq).await;
    let anna = i("anna");
    stack
        .service
        .version_parameters(&anna, &i(PROJECT), &i(ARCH), seq, &i("D-101"))
        .await
        .unwrap();
    stack.seqs(ARCH).await;
    stack.seqs("interiors-model").await;
    assert!(!elements(&opened).is_empty());
    assert_eq!(
        backup::digest(&stack.store, &stack.files).await.unwrap(),
        before,
        "no key and no file of the project changed"
    );
}

/// The rows of versions are written by the shape keeper as entries are ordered: a list that is
/// asked for later finds them written, and a read does not have to.
#[tokio::test(flavor = "multi_thread")]
async fn the_shape_keeper_writes_the_versions_down_as_entries_are_ordered() {
    let stack = Stack::seeded().await;
    stack.settings(0, 2).await;
    let start = stack.save("anna", ARCH, "Start").await.unwrap();
    stack.move_door("anna", "D-101", 2600).await;
    let counted = stack.move_door("ben", "D-101", 2700).await;
    let kept = stack.save("anna", ARCH, "Kept").await.unwrap();
    stack.quiet().await;
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let rows = snapshot.scan(&points(&i(PROJECT), &i(ARCH))).await.unwrap();
    let keys: Vec<String> = rows
        .iter()
        .map(|(key, _)| key.as_str().to_owned())
        .collect();
    let expected: Vec<String> = [start, counted, kept]
        .iter()
        .map(|seq| point_key(&i(PROJECT), &i(ARCH), *seq).as_str().to_owned())
        .collect();
    assert_eq!(keys, expected, "the named versions and the counted one");
    assert!(
        snapshot
            .get(&index_key(&i(PROJECT)))
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(stack.seqs(ARCH).await, [kept, counted, start]);
}

/// A list is a page, newest first, and says what it left out: a row that is not a version does
/// not fail the list.
#[tokio::test(flavor = "multi_thread")]
async fn a_list_is_paged_and_says_how_many_rows_it_skipped() {
    let stack = Stack::seeded().await;
    let mut made = Vec::new();
    for n in 1..=5 {
        made.push(
            stack
                .save("anna", ARCH, &format!("Version {n}"))
                .await
                .unwrap(),
        );
    }
    stack.quiet().await;
    // The second version's row is damaged.
    stack.store.tamper(
        &point_key(&i(PROJECT), &i(ARCH), made[1]),
        Some(b"not a row".to_vec()),
    );
    let page = |before: Option<u64>| {
        let service = &stack.service;
        async move {
            let page = Page { before, limit: 2 };
            let list = service
                .versions(&i("anna"), &i(PROJECT), &i(ARCH), page)
                .await
                .unwrap();
            serde_json::to_value(list).unwrap()
        }
    };
    let seqs = |list: &Value| -> Vec<u64> {
        list["versions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["seq"].as_u64().unwrap())
            .collect()
    };
    let first = page(None).await;
    assert_eq!(seqs(&first), [made[4], made[3]]);
    assert_eq!(first["next"], made[3]);
    assert_eq!(
        first["skipped"], 0,
        "the damaged row lies below this page's range, and is not its to count"
    );
    let second = page(first["next"].as_u64()).await;
    assert_eq!(seqs(&second), [made[2], made[0]]);
    assert!(second.get("next").is_none(), "the oldest is the last page");
    assert_eq!(
        second["skipped"], 1,
        "the page the damaged row lies in counts it, once"
    );
    assert_eq!(first["settings"], second["settings"]);
}

/// A model upgraded to an edition this server does not build cannot have a version built exactly,
/// because the log does not keep the edition it had at the point (issue 1479): it is turned back
/// by name, and the project is left as it was.
#[tokio::test(flavor = "multi_thread")]
async fn a_version_of_a_model_on_another_edition_is_turned_back_by_name() {
    let stack = Stack::seeded().await;
    let seq = stack.save("anna", ARCH, "Kept").await.unwrap();
    stack.quiet().await;
    let key = ModelPlace::Model {
        project: i(PROJECT),
        model: i(ARCH),
    }
    .key();
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let row: Model = read_row(&mut snapshot, &key).await.unwrap().unwrap();
    let builds = row.edition.clone();
    let mut upgraded = row.clone();
    upgraded.edition.version += 1;
    stack.store.tamper(&key, Some(to_row(&upgraded).unwrap()));
    let before = backup::digest(&stack.store, &stack.files).await.unwrap();
    let (anna, project, arch) = (i("anna"), i(PROJECT), i(ARCH));
    let words = match stack
        .service
        .version_file(&anna, &project, &arch, seq)
        .await
    {
        Err(Refusal::Bad(words)) => words,
        other => panic!("expected a refusal by name, got {other:?}"),
    };
    let said = format!(
        "This model is on {} {} and this server builds {} {}, and the log does not keep which edition a model had at an earlier point, so a version of it can't be opened exactly.",
        upgraded.edition.engine, upgraded.edition.version, builds.engine, builds.version
    );
    assert_eq!(words, said, "it names both editions, in these words");
    let parameters = stack
        .service
        .version_parameters(&anna, &project, &arch, seq, &i("D-101"))
        .await;
    assert!(
        matches!(&parameters, Err(Refusal::Bad(words)) if *words == said),
        "{parameters:?}"
    );
    assert_eq!(stack.seqs(ARCH).await, [seq], "it is still listed");
    assert_eq!(
        backup::digest(&stack.store, &stack.files).await.unwrap(),
        before,
        "turning it back wrote nothing"
    );
    // On the edition this server builds, it opens, and the refusal was not kept.
    stack.store.tamper(&key, Some(to_row(&row).unwrap()));
    assert!(!elements(&stack.open(&stack.service, seq).await).is_empty());
}

/// A rebuild that fails writes nothing to the project, is not kept, and is tried again by the next
/// to ask: a record the log names that the store has lost, then found again.
#[tokio::test(flavor = "multi_thread")]
async fn a_rebuild_that_fails_leaves_the_project_untouched_and_is_tried_again() {
    let stack = Stack::seeded().await;
    stack.move_door("anna", "D-101", 2600).await;
    let seq = stack.save("anna", ARCH, "Kept").await.unwrap();
    stack.quiet().await;
    let scope = Scope::Project(i(PROJECT));
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let entries = read_log(&mut snapshot, &scope, 0, seq).await.unwrap();
    let hash = entries
        .iter()
        .filter(|entry| entry.target == i(ARCH))
        .flat_map(|entry| entry.changes.iter())
        .filter_map(|change| change.after.clone())
        .next_back()
        .unwrap();
    let key = KitPlace::Record {
        project: i(PROJECT),
        hash,
    }
    .key();
    let record = snapshot.get(&key).await.unwrap().unwrap();
    stack.store.tamper(&key, None);
    let before = backup::digest(&stack.store, &stack.files).await.unwrap();
    let (anna, project, arch) = (i("anna"), i(PROJECT), i(ARCH));
    for _ in 0..2 {
        let failed = stack
            .service
            .version_file(&anna, &project, &arch, seq)
            .await;
        assert!(matches!(failed, Err(Refusal::Failed(_))), "{failed:?}");
    }
    let failed = stack
        .service
        .version_parameters(&anna, &project, &arch, seq, &i("D-101"))
        .await;
    assert!(matches!(failed, Err(Refusal::Failed(_))));
    assert_eq!(
        backup::digest(&stack.store, &stack.files).await.unwrap(),
        before,
        "a failed rebuild wrote nothing"
    );
    assert_eq!(stack.service.version_rebuilds(), 0, "and none was kept");
    stack.store.tamper(&key, Some(record));
    assert!(!elements(&stack.open(&stack.service, seq).await).is_empty());
    assert_eq!(stack.service.version_rebuilds(), 1);
}

/// A list that cannot read the log fails, and writes nothing on the way.
#[tokio::test(flavor = "multi_thread")]
async fn a_list_that_cannot_read_the_log_fails_and_writes_nothing() {
    let stack = Stack::seeded().await;
    stack.move_door("anna", "D-101", 2600).await;
    let seq = stack.save("anna", ARCH, "Kept").await.unwrap();
    stack.quiet().await;
    stack.forget_versions().await;
    let scope = Scope::Project(i(PROJECT));
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let entry = scope.log(seq);
    let saved = snapshot.get(&entry).await.unwrap().unwrap();
    stack.store.tamper(&entry, Some(b"not an entry".to_vec()));
    let before = backup::digest(&stack.store, &stack.files).await.unwrap();
    let failed = stack
        .service
        .versions(&i("anna"), &i(PROJECT), &i(ARCH), Page::default())
        .await;
    assert!(matches!(failed, Err(Refusal::Failed(_))), "{failed:?}");
    assert_eq!(
        backup::digest(&stack.store, &stack.files).await.unwrap(),
        before,
        "nothing was written"
    );
    stack.store.tamper(&entry, Some(saved));
    assert_eq!(stack.seqs(ARCH).await, [seq]);
}

/// A version asked for by many at once is rebuilt once, whoever asks and for whatever (the file or
/// an element's parameters), and another version is another rebuild.
#[tokio::test(flavor = "multi_thread")]
async fn a_version_asked_for_by_many_at_once_is_rebuilt_once() {
    let stack = Stack::seeded().await;
    stack.move_door("anna", "D-101", 2600).await;
    let seq = stack.save("anna", ARCH, "Kept").await.unwrap();
    let other = Arc::new(stack.another());
    let mut asking = Vec::new();
    for n in 0..6 {
        let other = other.clone();
        asking.push(tokio::spawn(async move {
            let (anna, project, arch) = (i("anna"), i(PROJECT), i(ARCH));
            if n % 2 == 0 {
                let file = other.version_file(&anna, &project, &arch, seq).await;
                serde_json::to_value(file.unwrap()).unwrap()
            } else {
                let view = other
                    .version_parameters(&anna, &project, &arch, seq, &i("D-101"))
                    .await;
                serde_json::to_value(view.unwrap()).unwrap()
            }
        }));
    }
    let mut files = Vec::new();
    for task in asking {
        files.push(task.await.unwrap());
    }
    assert_eq!(other.version_rebuilds(), 1, "one rebuild, six answers");
    assert_eq!(files[0], files[2]);
    assert_eq!(files[0], files[4]);
    let later = stack.save("ben", ARCH, "Later").await.unwrap();
    other
        .version_file(&i("anna"), &i(PROJECT), &i(ARCH), later)
        .await
        .unwrap();
    assert_eq!(other.version_rebuilds(), 2, "another version is another");
    other
        .version_file(&i("anna"), &i(PROJECT), &i(ARCH), seq)
        .await
        .unwrap();
    assert_eq!(other.version_rebuilds(), 2, "and a kept one is not again");
}

/// A rebuild runs off the runtime's workers: with one worker, other tasks go on while it builds.
/// A rebuild that held the worker (its store never waits) would leave every other task, a
/// person's edit or the keeper among them, waiting until it was done. Only the rebuild itself is
/// timed (`build_off_workers`, and nothing of the reading of the file after it), and the same
/// rebuild made on the worker is the control: it leaves the ticker no turn, so the test can tell.
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_rebuild_does_not_hold_the_runtimes_worker() {
    let stack = Stack::seeded().await;
    stack.move_door("anna", "D-101", 2600).await;
    let seq = stack.save("anna", ARCH, "Kept").await.unwrap();
    let ticks = Arc::new(AtomicUsize::new(0));
    let ticker = {
        let ticks = ticks.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(2)).await;
                ticks.fetch_add(1, Ordering::SeqCst);
            }
        })
    };
    tokio::time::sleep(Duration::from_millis(30)).await;
    // Both rebuilds are tasks, which run on the one worker; only the first leaves it.
    let off = {
        let (store, ticks) = (stack.store.clone(), ticks.clone());
        tokio::spawn(async move {
            let (started, at) = (ticks.load(Ordering::SeqCst), Instant::now());
            let built = AsOf::build_off_workers(
                store,
                construct_regen::geometry(),
                i(PROJECT),
                i(ARCH),
                seq,
            )
            .await
            .unwrap();
            (ticks.load(Ordering::SeqCst) - started, at.elapsed(), built)
        })
    };
    let (during, took, built) = off.await.unwrap();
    assert!(built.bytes() > 0);
    let on = {
        let (store, ticks) = (stack.store.clone(), ticks.clone());
        tokio::spawn(async move {
            let (started, at) = (ticks.load(Ordering::SeqCst), Instant::now());
            let built = AsOf::build(
                &store,
                construct_regen::geometry(),
                &i(PROJECT),
                &i(ARCH),
                seq,
            )
            .await
            .unwrap();
            (ticks.load(Ordering::SeqCst) - started, at.elapsed(), built)
        })
    };
    let (held, took_on, _) = on.await.unwrap();
    ticker.abort();
    assert!(
        took >= Duration::from_millis(20) && took_on >= Duration::from_millis(20),
        "a rebuild long enough to tell by: {took:?} and {took_on:?}"
    );
    // Every 2 ms the ticker turns once if it is given the worker: at least one turn in six.
    assert!(
        (during as u128) * 6 >= took.as_millis(),
        "other tasks ran {during} times in the {took:?} the rebuild took off the worker"
    );
    assert!(
        held <= 2,
        "the same rebuild on the worker left the other tasks {held} turns in {took_on:?}"
    );
}

/// Reading a rebuilt version (its file, an element's parameters) is work on the same kind of store,
/// which never waits either, so it runs on a thread of its own too: with one worker, other tasks go
/// on while it is read. Read inline, it would keep the worker for each read, and the other tasks
/// would not run between them (the reads are one after another, so nothing is left for the
/// ticker but the moments the work is off the worker).
async fn ticks_while<Fut: std::future::Future<Output = ()> + Send + 'static>(
    work: Fut,
) -> (usize, Duration) {
    let ticks = Arc::new(AtomicUsize::new(0));
    let ticker = {
        let ticks = ticks.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(2)).await;
                ticks.fetch_add(1, Ordering::SeqCst);
            }
        })
    };
    tokio::time::sleep(Duration::from_millis(30)).await;
    let counted = ticks.clone();
    let (during, took) = tokio::spawn(async move {
        let (started, at) = (counted.load(Ordering::SeqCst), Instant::now());
        work.await;
        (counted.load(Ordering::SeqCst) - started, at.elapsed())
    })
    .await
    .unwrap();
    ticker.abort();
    (during, took)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_rebuilt_versions_file_is_read_on_a_thread_of_its_own() {
    let stack = Stack::seeded().await;
    let seq = stack.save("anna", ARCH, "Kept").await.unwrap();
    let built = Arc::new(
        AsOf::build(
            &stack.store,
            construct_regen::geometry(),
            &i(PROJECT),
            &i(ARCH),
            seq,
        )
        .await
        .unwrap(),
    );
    let (during, took) = ticks_while(async move {
        for _ in 0..40 {
            assert_ne!(built.package().await.unwrap().elements.len(), 0);
        }
    })
    .await;
    assert!(
        took >= Duration::from_millis(40),
        "reads long enough to tell by: {took:?}"
    );
    assert!(
        (during as u128) * 6 >= took.as_millis(),
        "other tasks ran {during} times in the {took:?} the file was read"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_rebuilt_versions_element_is_read_on_a_thread_of_its_own() {
    let stack = Stack::seeded().await;
    let seq = stack.save("anna", ARCH, "Kept").await.unwrap();
    let built = Arc::new(
        AsOf::build(
            &stack.store,
            construct_regen::geometry(),
            &i(PROJECT),
            &i(ARCH),
            seq,
        )
        .await
        .unwrap(),
    );
    let (during, took) = ticks_while(async move {
        for _ in 0..200 {
            let view = built.element(&i("D-101")).await.unwrap();
            assert_eq!(serde_json::to_value(view).unwrap()["element"], "D-101");
        }
    })
    .await;
    assert!(
        took >= Duration::from_millis(40),
        "reads long enough to tell by: {took:?}"
    );
    assert!(
        (during as u128) * 6 >= took.as_millis(),
        "other tasks ran {during} times in the {took:?} the element was read"
    );
}

/// Edits that undo, redo and interleave two people's work, then a version at the end of them. The
/// same story runs on a second server that stops there, to see that the rebuilt version is the
/// model as it stood.
async fn tell(stack: &Stack, model: &str) {
    if model == ARCH {
        define_sill(stack).await;
        stack.move_door("anna", "D-101", 2600).await;
        set_sill(stack, "ben", "D-101", "0.15 m").await;
        stack.move_door("anna", "D-102", 5800).await;
        stack
            .edit("anna", ARCH, "edit.undo", json!({}))
            .await
            .unwrap();
        stack.move_door("ben", "D-103", 4100).await;
        stack
            .edit("anna", ARCH, "edit.redo", json!({}))
            .await
            .unwrap();
        stack
            .edit("ben", ARCH, "edit.undo", json!({}))
            .await
            .unwrap();
        set_sill(stack, "anna", "D-102", "0.2 m").await;
        stack
            .edit("ben", ARCH, "element.delete", json!({ "element": "D-104" }))
            .await
            .unwrap();
    } else {
        let go = |who: &'static str, thing: &'static str, x: i64, y: i64| {
            let args = json!({ "element": thing, "placement": { "x": x, "y": y, "z": 0 } });
            async move {
                stack.edit(who, model, "element.move", args).await.unwrap();
            }
        };
        go("anna", "B-101", 900, 800).await;
        go("ben", "B-102", 7100, 6400).await;
        stack
            .edit("anna", model, "edit.undo", json!({}))
            .await
            .unwrap();
        go("ben", "B-201", 800, 900).await;
        stack
            .edit("anna", model, "edit.redo", json!({}))
            .await
            .unwrap();
        stack
            .edit("ben", model, "edit.undo", json!({}))
            .await
            .unwrap();
        stack
            .edit(
                "anna",
                model,
                "element.delete",
                json!({ "element": "B-202" }),
            )
            .await
            .unwrap();
    }
}

/// What the model goes on to do after the version.
async fn then(stack: &Stack, model: &str) {
    if model == ARCH {
        stack.move_door("ben", "D-101", 9999).await;
        stack
            .edit("ben", ARCH, "element.delete", json!({ "element": "D-101" }))
            .await
            .unwrap();
    } else {
        let args = json!({ "element": "B-101", "placement": { "x": 4000, "y": 4000, "z": 0 } });
        stack
            .edit("ben", model, "element.move", args)
            .await
            .unwrap();
        stack
            .edit(
                "ben",
                model,
                "element.delete",
                json!({ "element": "B-102" }),
            )
            .await
            .unwrap();
    }
}

/// The version opened is the model as it stood, to the byte, for each model of the example project
/// that people edit: through undo and redo, and edits of two people that interleave inside the
/// range that is rebuilt.
async fn is_exact(model: &str) {
    let first = Stack::seeded().await;
    tell(&first, model).await;
    let seq = first.save("anna", model, "The moment").await.unwrap();
    then(&first, model).await;
    first.service.regenerate(&i(PROJECT)).await.unwrap();

    let second = Stack::seeded().await;
    tell(&second, model).await;
    second.service.regenerate(&i(PROJECT)).await.unwrap();
    let published = second
        .service
        .publish(&i("anna"), &i(PROJECT), &i("arch"), &i(model))
        .await
        .unwrap();
    let file = second
        .service
        .package_file(
            &i("anna"),
            &i(PROJECT),
            &i("arch"),
            &folders::shared(),
            &published.id,
        )
        .await
        .unwrap();
    let as_it_stood: Value = serde_json::from_slice(&file).unwrap();

    let opened = serde_json::to_value(
        first
            .service
            .version_file(&i("anna"), &i(PROJECT), &i(model), seq)
            .await
            .unwrap(),
    )
    .unwrap();
    assert!(!elements(&opened).is_empty(), "{model}");
    assert_eq!(
        opened["elements"], as_it_stood["elements"],
        "{model}: every element, record, built row and display"
    );
    assert_eq!(opened["edition"], as_it_stood["edition"], "{model}");
    assert_eq!(opened["document"], as_it_stood["document"], "{model}");
    assert_eq!(opened["seq"], seq, "{model}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_version_is_exact_through_undo_redo_and_interleaved_authors_in_the_arch_model() {
    Box::pin(is_exact(ARCH)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_version_is_exact_through_undo_redo_and_interleaved_authors_in_the_interiors_model() {
    Box::pin(is_exact("interiors-model")).await;
}

/// A layered wall's parameters at a version are its own as they were, quantities worked out of
/// the model as it stood then (a wall's read-only rows read the walls it meets and the types it
/// is made of, which the rebuilt store holds as the model did).
#[tokio::test(flavor = "multi_thread")]
async fn a_walls_parameters_at_a_version_are_read_from_the_model_as_it_was() {
    let stack = Stack::seeded().await;
    let seq = stack.save("anna", ARCH, "Walls as drawn").await.unwrap();
    // After the version: the wall is moved, which changes its length.
    let args = json!({ "element": "W-101", "placement": { "x": 500, "y": 0, "z": 0 } });
    stack.edit("ben", ARCH, "element.move", args).await.unwrap();
    // And a parameter of walls is defined and given a value on this one, which the wall did not
    // have then.
    let define = json!({ "definition": { "id": "P-wnote", "name": "Wall note", "kind": "text",
                                         "holder": "instance", "choices": [] } });
    stack
        .edit("anna", ARCH, "parameter.define", define)
        .await
        .unwrap();
    let bind = json!({ "parameter": "P-wnote", "categories": [100] });
    stack
        .edit("anna", ARCH, "parameter.bind", bind)
        .await
        .unwrap();
    let set = json!({ "element": "W-101", "parameter": "P-wnote", "value": "later" });
    stack.edit("ben", ARCH, "element.param", set).await.unwrap();
    let (anna, project, arch) = (i("anna"), i(PROJECT), i(ARCH));
    let then = stack
        .service
        .version_parameters(&anna, &project, &arch, seq, &i("W-101"))
        .await
        .unwrap();
    let then = serde_json::to_value(then).unwrap();
    assert_eq!(then["element"], "W-101");
    assert_eq!(then["category"]["name"], "Walls");
    let live = stack
        .service
        .parameters(&anna, &project, &arch, &i("W-101"))
        .await
        .unwrap();
    let live = serde_json::to_value(live).unwrap();
    assert_eq!(live["element"], "W-101");
    // What differs is where the wall is, not what it is: the rows the page shows are the same
    // kinds of row, and the version's are the ones the model had.
    let rows = |view: &Value| -> Vec<String> {
        view["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap().to_owned())
            .collect()
    };
    let (rows_then, rows_live) = (rows(&then), rows(&live));
    assert!(
        !rows_then.contains(&"Wall note".to_owned()),
        "{rows_then:?}"
    );
    assert!(rows_live.contains(&"Wall note".to_owned()), "{rows_live:?}");
    // The whole of it, row by row: a second server that stops at the version's point (the same
    // edits as far as it, and no more) gives the same answer to a request for the live wall. So
    // the version is the model as it stood, and not what the live store holds now.
    let second = Stack::seeded().await;
    second.save("anna", ARCH, "Walls as drawn").await.unwrap();
    let as_it_stood = second
        .service
        .parameters(&anna, &project, &arch, &i("W-101"))
        .await
        .unwrap();
    assert_eq!(
        then,
        serde_json::to_value(as_it_stood).unwrap(),
        "every row, with its value and the text it is shown as"
    );
    assert_ne!(then, live, "and the wall as it is now is not the same");
}

/// A wall drawn as the page draws one, with a value of a parameter on it, reads as it was.
#[tokio::test(flavor = "multi_thread")]
async fn a_drawn_walls_value_at_a_version_is_the_value_it_had_then() {
    let stack = Stack::seeded().await;
    let draw = json!({ "element": "VS-W1", "type": "wall-brick-veneer-90", "level": "1",
                       "start": ["14000", "-4000"], "end": ["18000", "-4000"], "height": "2700 mm" });
    stack.edit("ben", ARCH, "wall.draw", draw).await.unwrap();
    let define = json!({ "definition": { "id": "P-vsnote", "name": "Version note", "kind": "text",
                                         "holder": "instance", "choices": [] } });
    stack
        .edit("anna", ARCH, "parameter.define", define)
        .await
        .unwrap();
    let bind = json!({ "parameter": "P-vsnote", "categories": [100] });
    stack
        .edit("anna", ARCH, "parameter.bind", bind)
        .await
        .unwrap();
    let set = |value: &str| json!({ "element": "VS-W1", "parameter": "P-vsnote", "value": value });
    stack
        .edit("ben", ARCH, "element.param", set("first"))
        .await
        .unwrap();
    let seq = stack
        .save("anna", ARCH, "Before the extension")
        .await
        .unwrap();
    stack
        .edit("ben", ARCH, "element.param", set("second"))
        .await
        .unwrap();
    let (anna, project, arch) = (i("anna"), i(PROJECT), i(ARCH));
    let read = |view: Result<construct_regen::parameters::ElementView, Refusal>| {
        let view = serde_json::to_value(view.unwrap()).unwrap();
        let row = view["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == "Version note")
            .unwrap()
            .clone();
        row["shown"].as_str().unwrap().to_owned()
    };
    let then = stack
        .service
        .version_parameters(&anna, &project, &arch, seq, &i("VS-W1"))
        .await;
    assert_eq!(read(then), "first");
    let now = stack
        .service
        .parameters(&anna, &project, &arch, &i("VS-W1"))
        .await;
    assert_eq!(read(now), "second");
}

/// A store that counts what is read of it: the scans of the log, and the reads of records. A
/// stand-in for the real one, which holds the same rows.
#[derive(Clone)]
struct Counting {
    inner: Memory,
    log: Arc<AtomicUsize>,
    records: Arc<AtomicUsize>,
}

impl Counting {
    fn over(inner: &Memory) -> Self {
        Self {
            inner: inner.clone(),
            log: Arc::new(AtomicUsize::new(0)),
            records: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn log_reads(&self) -> usize {
        self.log.load(Ordering::SeqCst)
    }

    fn record_reads(&self) -> usize {
        self.records.load(Ordering::SeqCst)
    }
}

struct CountingView {
    inner: <Memory as Kv>::Snapshot,
    log: Arc<AtomicUsize>,
    records: Arc<AtomicUsize>,
}

impl Reader for CountingView {
    async fn get(&mut self, key: &Key) -> Result<Option<Vec<u8>>, StoreError> {
        if key.as_str().contains("/record/") {
            self.records.fetch_add(1, Ordering::SeqCst);
        }
        self.inner.get(key).await
    }

    async fn scan(&mut self, prefix: &Prefix) -> Result<Vec<(Key, Vec<u8>)>, StoreError> {
        if prefix.as_str().contains("/log/") {
            self.log.fetch_add(1, Ordering::SeqCst);
        }
        self.inner.scan(prefix).await
    }

    async fn scan_between(
        &mut self,
        from: &Key,
        to: &Key,
    ) -> Result<Vec<(Key, Vec<u8>)>, StoreError> {
        if from.as_str().contains("/log/") {
            self.log.fetch_add(1, Ordering::SeqCst);
        }
        self.inner.scan_between(from, to).await
    }
}

impl Kv for Counting {
    type Snapshot = CountingView;
    type Txn = <Memory as Kv>::Txn;

    async fn snapshot(&self) -> Result<CountingView, StoreError> {
        Ok(CountingView {
            inner: self.inner.snapshot().await?,
            log: self.log.clone(),
            records: self.records.clone(),
        })
    }

    async fn begin(&self) -> Result<Self::Txn, StoreError> {
        self.inner.begin().await
    }
}

fn model_key() -> Key {
    ModelPlace::Model {
        project: i(PROJECT),
        model: i(ARCH),
    }
    .key()
}

/// A model on another edition is turned back before the log is read: one row is read to say so,
/// and not every entry of the project's log (which a rebuild reads whole, and a failed rebuild is
/// not kept, so each ask would read it again).
#[tokio::test(flavor = "multi_thread")]
async fn a_version_of_another_edition_is_turned_back_before_the_log_is_read() {
    let stack = Stack::seeded().await;
    stack.move_door("anna", "D-101", 2600).await;
    let seq = stack.save("anna", ARCH, "Kept").await.unwrap();
    stack.quiet().await;
    let key = model_key();
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let row: Model = read_row(&mut snapshot, &key).await.unwrap().unwrap();
    let mut upgraded = row.clone();
    upgraded.edition.version += 1;
    stack.store.tamper(&key, Some(to_row(&upgraded).unwrap()));
    let counting = Counting::over(&stack.store);
    for _ in 0..3 {
        let turned = AsOf::build(
            &counting,
            construct_regen::geometry(),
            &i(PROJECT),
            &i(ARCH),
            seq,
        )
        .await;
        assert!(matches!(turned.err(), Some(Refusal::Bad(_))));
    }
    assert_eq!(counting.log_reads(), 0, "no entry of the log was read");
    assert_eq!(counting.record_reads(), 0, "and no record");
    // On the edition this server builds, the log is read.
    stack.store.tamper(&key, Some(to_row(&row).unwrap()));
    AsOf::build(
        &counting,
        construct_regen::geometry(),
        &i(PROJECT),
        &i(ARCH),
        seq,
    )
    .await
    .unwrap();
    assert!(counting.log_reads() > 0);
}

/// A rebuild keeps the entries of the model it is for, and reads only the records those name: another
/// model's entries change nothing it is built from, so its records are not read, copied or held.
#[tokio::test(flavor = "multi_thread")]
async fn a_rebuild_reads_only_the_records_its_own_models_entries_name() {
    let stack = Stack::seeded().await;
    stack.move_door("anna", "D-101", 2600).await;
    let other = "interiors-model";
    let args = json!({ "element": "B-101", "placement": { "x": 900, "y": 800, "z": 0 } });
    stack
        .edit("anna", other, "element.move", args)
        .await
        .unwrap();
    let seq = stack.save("anna", other, "Joinery").await.unwrap();
    let scope = Scope::Project(i(PROJECT));
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let entries = read_log(&mut snapshot, &scope, 0, seq).await.unwrap();
    let named = |wanted: &dyn Fn(&kit_ops::Entry) -> bool| -> usize {
        let mut hashes = std::collections::BTreeSet::new();
        for entry in entries.iter().filter(|entry| wanted(entry)) {
            for change in &entry.changes {
                hashes.extend(change.before.iter().chain(&change.after).cloned());
            }
        }
        hashes.len()
    };
    let theirs = named(&|entry| entry.target == i(other));
    let everyones = named(&|_| true);
    assert!(
        theirs > 0 && everyones > theirs,
        "the log has records of other models: {theirs} of {everyones}"
    );
    let counting = Counting::over(&stack.store);
    AsOf::build(
        &counting,
        construct_regen::geometry(),
        &i(PROJECT),
        &i(other),
        seq,
    )
    .await
    .unwrap();
    assert_eq!(counting.record_reads(), theirs);
}

/// What a rebuilt point says it holds: more than nothing, more for a model that has done more, and
/// the same through the trait the cache weighs it by.
#[tokio::test(flavor = "multi_thread")]
async fn a_rebuilt_point_weighs_what_it_holds() {
    let stack = Stack::seeded().await;
    let first = stack.save("anna", ARCH, "First").await.unwrap();
    for n in 0..5 {
        stack.move_door("anna", "D-101", 2000 + n * 100).await;
    }
    let later = stack.save("anna", ARCH, "Later").await.unwrap();
    let build = |seq| {
        let store = stack.store.clone();
        async move {
            AsOf::build(
                &store,
                construct_regen::geometry(),
                &i(PROJECT),
                &i(ARCH),
                seq,
            )
            .await
            .unwrap()
        }
    };
    let (small, big) = (build(first).await, build(later).await);
    assert!(small.bytes() > 1_000, "{}", small.bytes());
    assert!(
        big.bytes() > small.bytes(),
        "a model that has done more holds more: {} and {}",
        big.bytes(),
        small.bytes()
    );
    assert_eq!(Weighed::bytes(&big), big.bytes());
    assert_eq!(Weighed::bytes(&small), small.bytes());
}

/// An element's parameters at a version are asked for at every element a page picks in it: once the
/// point is kept, an ask reads nothing of the log (not even to find that it is a version).
#[tokio::test(flavor = "multi_thread")]
async fn parameters_at_a_kept_version_read_nothing_of_the_log() {
    let stack = Stack::seeded().await;
    stack.move_door("anna", "D-101", 2600).await;
    let seq = stack.save("anna", ARCH, "Kept").await.unwrap();
    stack.quiet().await;
    // A project whose rows of versions were never written: finding a version folds the log.
    stack.forget_versions().await;
    let (counted, counting) = stack.counted();
    let (anna, project, arch) = (i("anna"), i(PROJECT), i(ARCH));
    counted
        .version_parameters(&anna, &project, &arch, seq, &i("D-101"))
        .await
        .unwrap();
    assert!(counting.log_reads() > 0, "the first ask reads the log");
    let before = counting.log_reads();
    for door in ["D-101", "D-102", "D-103", "D-101"] {
        counted
            .version_parameters(&anna, &project, &arch, seq, &i(door))
            .await
            .unwrap();
    }
    assert_eq!(counting.log_reads(), before, "the others read none of it");
    assert_eq!(counted.version_rebuilds(), 1);
    // Another point is found in the log and built, as before; and what is no version is still not
    // found, kept or not.
    let moved = stack.move_door("ben", "D-101", 2800).await;
    assert!(not_found(
        counted
            .version_parameters(&anna, &project, &arch, moved, &i("D-101"))
            .await
    ));
    assert!(not_found(
        counted
            .version_parameters(&anna, &project, &arch, seq + 1_000_000, &i("D-101"))
            .await
    ));
}

/// Whoever may read a model and may not edit it (the policy does not make one, so the server here
/// is given a rule that does) lists, opens and reads its versions, and saves none and changes no
/// setting. A person with no part in the project does none of it. So the checks for reading and
/// for editing are each made.
#[tokio::test(flavor = "multi_thread")]
async fn a_person_who_may_read_the_model_and_not_edit_it_reads_its_versions_and_saves_none() {
    let stack = Stack::seeded_with(READERS, VersionSteps::default()).await;
    let seq = stack.save("anna", ARCH, "Kept").await.unwrap();
    let (project, arch) = (i(PROJECT), i(ARCH));
    let dan = i("dan");
    let listed = stack
        .service
        .versions(&dan, &project, &arch, Page::default())
        .await
        .unwrap();
    assert_eq!(listed.versions.len(), 1);
    assert_eq!(listed.versions[0].version.seq, seq);
    let opened = stack
        .service
        .version_file(&dan, &project, &arch, seq)
        .await
        .unwrap();
    assert_ne!(opened.file.elements.len(), 0);
    stack
        .service
        .version_parameters(&dan, &project, &arch, seq, &i("D-101"))
        .await
        .unwrap();
    assert!(refused(stack.save("dan", ARCH, "Mine").await), "dan saved");
    let settings = json!({ "gap_minutes": 1, "count": 2 });
    assert!(
        refused(stack.edit("dan", ARCH, "version.settings", settings).await),
        "dan set the automatic versions"
    );
    assert_eq!(stack.seqs(ARCH).await, [seq]);
    assert_eq!(
        stack.versions("anna", ARCH).await["settings"],
        json!({ "gap_minutes": 15, "count": 200 })
    );
    // Eve is on another project: she reads none of it.
    let eve = i("eve");
    assert!(refused(
        stack
            .service
            .versions(&eve, &project, &arch, Page::default())
            .await
    ));
    assert!(refused(
        stack.service.version_file(&eve, &project, &arch, seq).await
    ));
    assert!(refused(
        stack
            .service
            .version_parameters(&eve, &project, &arch, seq, &i("D-101"))
            .await
    ));
}

/// The rows of versions are written a part at a time (`VersionSteps`: here two entries a turn) and
/// the keeper goes on with the next part itself, with no new entry to wake it: a project whose
/// log is long and has none of them written (every project that was in use before versions) is
/// brought up, in the end, to the last entry.
#[tokio::test(flavor = "multi_thread")]
async fn the_keeper_writes_a_long_unwritten_log_a_part_at_a_time_and_goes_on_by_itself() {
    let steps = VersionSteps {
        batch: 2,
        batches: 1,
    };
    let stack = Stack::seeded_with("", steps).await;
    stack.settings(0, 2).await;
    stack.save("anna", ARCH, "Start").await.unwrap();
    for n in 0..9 {
        stack.move_door("anna", "D-101", 2000 + n * 10).await;
    }
    stack.quiet().await;
    stack.forget_versions().await;
    // One entry wakes the keeper of this server: the rest of the work is its own.
    let last = stack.save("anna", ARCH, "End").await.unwrap();
    let expected = stack.seqs(ARCH).await;
    assert!(expected.len() >= 5, "{expected:?}");
    let rows_written = || async {
        let mut snapshot = stack.store.snapshot().await.unwrap();
        snapshot
            .scan(&points(&i(PROJECT), &i(ARCH)))
            .await
            .unwrap()
            .len()
    };
    let mut waited = 0;
    while rows_written().await < expected.len() && waited < 200 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        waited += 1;
    }
    assert_eq!(
        rows_written().await,
        expected.len(),
        "every version is written"
    );
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let index: Value = read_row(&mut snapshot, &index_key(&i(PROJECT)))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(index["through"], last, "and the index is at the last entry");
}

/// The versions are made of the log alone: while the shapes cannot be rebuilt (the regenerator's
/// row is damaged, so every turn of the keeper fails), the rows of versions are still written.
#[tokio::test(flavor = "multi_thread")]
async fn the_keeper_writes_the_versions_while_the_shapes_cannot_be_rebuilt() {
    let stack = Stack::seeded().await;
    stack.quiet().await;
    let cursor = ModelPlace::Regenerated {
        project: i(PROJECT),
    }
    .key();
    stack.store.tamper(&cursor, Some(b"not a row".to_vec()));
    let seq = stack
        .save("anna", ARCH, "While it is broken")
        .await
        .unwrap();
    let key = point_key(&i(PROJECT), &i(ARCH), seq);
    let mut waited = 0;
    loop {
        let mut snapshot = stack.store.snapshot().await.unwrap();
        if snapshot.get(&key).await.unwrap().is_some() || waited >= 100 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        waited += 1;
    }
    let mut snapshot = stack.store.snapshot().await.unwrap();
    assert!(
        snapshot.get(&key).await.unwrap().is_some(),
        "the version is written though the keeper cannot rebuild shapes"
    );
}

/// What the routes answer, over a socket, with the service of the tests behind them: each is
/// wired to its own path and its own call, takes the page it is asked for, and says what a person
/// not signed in, a log number that is not one and a version that is none are told.
#[derive(Clone)]
struct TestApp(Arc<Stack>);

impl Served for TestApp {
    type K = Memory;
    type F = MemoryFiles;

    fn service(&self) -> &Service<Memory, MemoryFiles> {
        &self.0.service
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_routes_of_the_versions_answer_what_the_service_answers() {
    use sha2::{Digest, Sha256};
    let stack = Arc::new(Stack::seeded().await);
    // A session for Anna: its row is what signing in writes.
    let token = "anna's session";
    let hash = hex::encode(Sha256::digest(token.as_bytes()));
    let session = KitPlace::Session(i(&hash)).key();
    let row = json!({ "person": "anna", "until_ms": 9_000_000_000_000_u64 });
    stack.store.tamper(&session, Some(to_row(&row).unwrap()));
    // More versions than a page: fifty-two.
    let mut made = Vec::new();
    for n in 0..52 {
        made.push(
            stack
                .save("anna", ARCH, &format!("Version {n}"))
                .await
                .unwrap(),
        );
    }
    let app = spare_server::version_routes::routes::<TestApp>().with_state(TestApp(stack.clone()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!(
        "http://{}/api/projects/{PROJECT}/models/{ARCH}",
        listener.local_addr().unwrap()
    );
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::new();
    let get = |path: String, cookie: bool| {
        let client = client.clone();
        let url = format!("{base}{path}");
        async move {
            let mut request = client.get(url);
            if cookie {
                request = request.header("cookie", format!("spare_session={token}"));
            }
            let answer = request.send().await.unwrap();
            let status = answer.status().as_u16();
            (status, answer.json::<Value>().await.unwrap_or(Value::Null))
        }
    };
    let (anna, project, arch) = (i("anna"), i(PROJECT), i(ARCH));
    let service = &stack.service;
    // The list: the newest fifty when it says no more, and the page it asks for.
    let (status, listed) = get("/versions".to_owned(), true).await;
    assert_eq!(status, 200);
    let page = service
        .versions(&anna, &project, &arch, Page::default())
        .await
        .unwrap();
    assert_eq!(listed, serde_json::to_value(&page).unwrap());
    assert_eq!(listed["versions"].as_array().unwrap().len(), 50);
    assert_eq!(listed["next"], made[2]);
    let (status, listed) = get(format!("/versions?before={}&limit=3", made[10]), true).await;
    assert_eq!(status, 200);
    let seqs: Vec<u64> = listed["versions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["seq"].as_u64().unwrap())
        .collect();
    assert_eq!(seqs, [made[9], made[8], made[7]]);
    // A version opened, and an element's parameters in it.
    let seq = made[5];
    let (status, file) = get(format!("/versions/{seq}/file"), true).await;
    assert_eq!(status, 200);
    let opened = service
        .version_file(&anna, &project, &arch, seq)
        .await
        .unwrap();
    assert_eq!(file, serde_json::to_value(opened).unwrap());
    let (status, view) = get(format!("/versions/{seq}/parameters/D-101"), true).await;
    assert_eq!(status, 200);
    let read = service
        .version_parameters(&anna, &project, &arch, seq, &i("D-101"))
        .await
        .unwrap();
    assert_eq!(view, serde_json::to_value(read).unwrap());
    // What is turned back, and how.
    let not_found = json!({ "error": "Not found." });
    // (A path of no route is the router's own 404, with no body.)
    assert_eq!(
        get(format!("/versions/{seq}/nothing"), true).await,
        (404, Value::Null)
    );
    for path in [
        "/versions/not-a-number/file".to_owned(),
        "/versions/-1/file".to_owned(),
        "/versions/not-a-number/parameters/D-101".to_owned(),
        format!("/versions/{}/file", made[5] + 1_000_000),
        format!("/versions/{seq}/parameters/NO-SUCH-ELEMENT"),
    ] {
        assert_eq!(
            get(path.clone(), true).await,
            (404, not_found.clone()),
            "{path}"
        );
    }
    for path in [
        "/versions".to_owned(),
        format!("/versions/{seq}/file"),
        format!("/versions/{seq}/parameters/D-101"),
    ] {
        assert_eq!(
            get(path.clone(), false).await,
            (401, json!({ "error": "Please sign in." })),
            "{path}"
        );
    }
}
