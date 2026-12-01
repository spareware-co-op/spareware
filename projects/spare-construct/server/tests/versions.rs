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
use construct_api::cloud::{POLICY, ProjectCommands, SCHEMA};
use construct_model::geometry::Geometry;
use kit_accounts::{Accounts, Cedar, SignInSettings};
use kit_core::Id;
use kit_store::memory::{Memory, MemoryFiles};
use kit_sync::{Clock, Orderers};
use serde_json::{Value, json};
use spare_server::backup;
use spare_server::directory::DirectoryCommands;
use spare_server::seed::seed;
use spare_server::service::{Access, Refusal, Service};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

const PROJECT: &str = "example-1";
const ARCH: &str = "arch-model";
const MINUTE: u64 = 60_000;
/// The log's time between one edit and the next: longer than a claim lasts (30 s), so that one person
/// is never turned away from what another touched a moment ago.
const STEP: u64 = 31_000;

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

/// A whole server over `store`, on the log's time `clock`.
fn build(store: &Memory, files: &MemoryFiles, clock: &Arc<Manual>) -> Service<Memory, MemoryFiles> {
    let geometry: Arc<dyn Geometry> = construct_regen::geometry();
    let clock: Arc<dyn Clock> = clock.clone();
    let cedar = Cedar::new(POLICY, SCHEMA).unwrap();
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
}

struct Stack {
    store: Memory,
    files: MemoryFiles,
    clock: Arc<Manual>,
    service: Service<Memory, MemoryFiles>,
}

impl Stack {
    /// The example data, made at 5,000,000 ms of the log's time.
    async fn seeded() -> Self {
        let store = Memory::new();
        let files = MemoryFiles::default();
        let clock = Arc::new(Manual(AtomicU64::new(5_000_000)));
        let service = build(&store, &files, &clock);
        seed(&store, &service).await.unwrap();
        Self {
            store,
            files,
            clock,
            service,
        }
    }

    /// A second server over the same store, which has opened nothing yet.
    fn another(&self) -> Service<Memory, MemoryFiles> {
        build(&self.store, &self.files, &self.clock)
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
            .versions(&i(who), &i(PROJECT), &i(model))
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
            "kind": "named", "comment": "For the consent set"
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
            refused(stack.service.versions(&who, &project, &model).await),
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
    }
    assert_eq!(stack.seqs(ARCH).await, [seq], "nothing was saved");
    // A teammate does all three.
    assert!(stack.save("ben", ARCH, "Ben's").await.is_ok());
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
        (
            "two\nlines",
            "A version's comment can't hold a line break or another control character.",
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
        made.push((who, stack.move_door(who, "D-101", 2000 + n * 10).await));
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
    let at_left = stack.now();
    // Nine minutes is not a quiet gap; a further ten is.
    stack.later(9 * MINUTE);
    let last_edit = stack.move_door("anna", "D-101", 2300).await;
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
    assert!(
        gap["at_ms"].as_u64().unwrap() > at_left,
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

#[tokio::test(flavor = "multi_thread")]
async fn opening_a_version_writes_nothing_to_the_project() {
    let stack = Stack::seeded().await;
    stack.move_door("anna", "D-101", 2600).await;
    let seq = stack.save("anna", ARCH, "Kept").await.unwrap();
    stack.move_door("ben", "D-101", 2800).await;
    // The shape keeper settles first; then the list brings the index up to the log, and after it
    // reading writes nothing more.
    stack.quiet().await;
    stack.seqs(ARCH).await;
    let before = backup::digest(&stack.store, &stack.files).await.unwrap();
    let opened = stack.open(&stack.service, seq).await;
    let anna = i("anna");
    stack
        .service
        .version_parameters(&anna, &i(PROJECT), &i(ARCH), seq, &i("D-101"))
        .await
        .unwrap();
    stack.seqs(ARCH).await;
    assert!(!elements(&opened).is_empty());
    assert_eq!(
        backup::digest(&stack.store, &stack.files).await.unwrap(),
        before,
        "no key and no file of the project changed"
    );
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
    assert_eq!(rows(&then), rows(&live));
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
    stack.edit("anna", ARCH, "parameter.define", define).await.unwrap();
    let bind = json!({ "parameter": "P-vsnote", "categories": [100] });
    stack.edit("anna", ARCH, "parameter.bind", bind).await.unwrap();
    let set = |value: &str| json!({ "element": "VS-W1", "parameter": "P-vsnote", "value": value });
    stack.edit("ben", ARCH, "element.param", set("first")).await.unwrap();
    let seq = stack.save("anna", ARCH, "Before the extension").await.unwrap();
    stack.edit("ben", ARCH, "element.param", set("second")).await.unwrap();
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
    let now = stack.service.parameters(&anna, &project, &arch, &i("VS-W1")).await;
    assert_eq!(read(now), "second");
}
