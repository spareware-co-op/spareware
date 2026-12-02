//! Versions through the edit log, on the test store: naming one, a model's two settings,
//! the automatic versions the log makes at a quiet gap and at a count of edits, the index that
//! lists them (a function of the log, never behind it), and that none of it can be undone, moved
//! or erased by what comes after.

// The crate denies these outside tests (Cargo.toml); clippy.toml's allow-*-in-tests settings don't
// reach helpers outside `#[test]` functions, and a broken helper must stop the test loudly.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::too_many_lines,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_api::cloud::versions::{
    DEFAULT_PAGE, MAX_PAGE, Page, Reach, ReadError, catch_up, catch_up_by, catch_up_within, find,
    find_within, index_key, list, list_within, point_key, points,
};
use construct_api::cloud::{Access, ProjectCommands, Tools};
use construct_model::geometry::Geometry;
use construct_model::keys::Place;
use construct_model::rows::{Project, Team};
use construct_regen::stand_in::Boxes;
use construct_versions::{Fold, Kind, Settings, Version, Why};
use kit_core::Id;
use kit_ops::{Decider, Edit, Question};
use kit_store::memory::{Fault, Memory};
use kit_store::{Kv, Prefix, Reader, Scope, StoreError, Txn, read_row, to_row};
use kit_sync::{Clock, Orderers, Reply, read_log, verify_log};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const MODEL: &str = "doc";
const MINUTE: u64 = 60_000;
/// What a refusal says of a comment that holds a character that moves the text or shows nothing.
const HIDDEN: &str = "A version's comment can't hold a line break, a control character, or a character that shows nothing (such as a zero-width space or a text-direction mark).";

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

/// Says yes to everyone but Dan, who may work on the model "doc" and on no other: a person of one
/// team's one model. Access has tests of its own, in the server, against the real rules; this
/// stands in for what they say of a person whose reach is one model.
struct Rules;

impl Decider for Rules {
    fn decide(&self, question: &Question) -> Result<bool, String> {
        // The action is Cedar's own spelling: Spare::Action::"model.edit".
        let confined = question.principal.1 == "dan" && question.action.contains("::\"model.");
        Ok(!confined || question.resource.1 == format!("p/{MODEL}"))
    }
}

/// The orderer's time, set by the test: every entry's time is one the test chose.
struct Fixed(AtomicU64);

impl Clock for Fixed {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

struct Stack {
    store: Memory,
    orderers: Orderers<Memory, ProjectCommands<Memory, Rules>>,
    clock: Arc<Fixed>,
    next: AtomicU64,
}

impl Stack {
    /// A store with a project and a model "doc", made by Anna at 1,000,000 ms.
    async fn new() -> Self {
        let geometry: Arc<dyn Geometry> = Arc::new(Boxes);
        let store = Memory::new();
        let access = Arc::new(Access::new(store.clone(), Rules));
        let commands = ProjectCommands::new(store.clone(), access, 30_000, geometry.edition());
        let clock = Arc::new(Fixed(AtomicU64::new(1_000_000)));
        let orderers = Orderers::new(store.clone(), Arc::new(commands), clock.clone(), 50);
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
            clock,
            next: AtomicU64::new(0),
        };
        let args = json!({ "team": "t", "name": "Doc", "package": "Doc package" });
        stack
            .run_as("anna", MODEL, "model.add", args)
            .await
            .unwrap();
        stack
    }

    /// Moves the log's time on.
    fn later(&self, ms: u64) {
        self.clock.0.fetch_add(ms, Ordering::SeqCst);
    }

    fn now(&self) -> u64 {
        self.clock.0.load(Ordering::SeqCst)
    }

    async fn run_as(
        &self,
        person: &str,
        model: &str,
        cmd: &str,
        args: Value,
    ) -> Result<u64, String> {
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

    async fn edit_as(&self, person: &str, cmd: &str, args: Value) -> Result<u64, String> {
        self.run_as(person, MODEL, cmd, args).await
    }

    /// An edit that changes the model: a grid line, the nth, 10 ms after the last entry.
    async fn grid(&self, person: &str, n: u64) -> u64 {
        self.grid_in(MODEL, person, n).await
    }

    /// As [`Stack::grid`], in the model `model`.
    async fn grid_in(&self, model: &str, person: &str, n: u64) -> u64 {
        self.later(10);
        let args = json!({ "grid": format!("G-{n}"), "name": format!("N{n}"),
                           "x0": (n * 1000).to_string(), "y0": "0",
                           "x1": (n * 1000).to_string(), "y1": "5000" });
        self.run_as(person, model, "grid.create", args)
            .await
            .unwrap()
    }

    /// A second model, "other", in the same team.
    async fn add_other(&self) {
        let args = json!({ "team": "t", "name": "Other", "package": "Other package" });
        self.run_as("anna", "other", "model.add", args)
            .await
            .unwrap();
    }

    async fn save(&self, person: &str, comment: &str) -> Result<u64, String> {
        self.later(10);
        self.edit_as(person, "version.save", json!({ "comment": comment }))
            .await
    }

    async fn settings(&self, gap: u32, count: u32) -> Result<u64, String> {
        self.later(10);
        let args = json!({ "gap_minutes": gap, "count": count });
        self.edit_as("anna", "version.settings", args).await
    }

    async fn versions(&self) -> Vec<Version> {
        list(&self.store, &i("p"), &i(MODEL), Page::widest())
            .await
            .unwrap()
            .versions
    }

    /// Every key and value the store holds, to see that something wrote nothing.
    async fn everything(&self) -> Vec<(String, Vec<u8>)> {
        let mut snapshot = self.store.snapshot().await.unwrap();
        snapshot
            .scan(&Prefix::everything())
            .await
            .unwrap()
            .into_iter()
            .map(|(key, value)| (key.as_str().to_owned(), value))
            .collect()
    }

    async fn head(&self) -> u64 {
        let mut snapshot = self.store.snapshot().await.unwrap();
        kit_store::read_row(&mut snapshot, &Scope::Project(i("p")).head())
            .await
            .unwrap()
            .unwrap_or(0)
    }

    /// Every row of the index's two tables, as bytes.
    async fn rows(&self) -> BTreeMap<String, Vec<u8>> {
        let mut snapshot = self.store.snapshot().await.unwrap();
        let mut rows = BTreeMap::new();
        for table in ["versionpoint", "versionindex"] {
            let prefix = Scope::Project(i("p")).table_prefix(table, &[]);
            rows.extend(
                snapshot
                    .scan(&prefix)
                    .await
                    .unwrap()
                    .into_iter()
                    .map(|(key, value)| (key.as_str().to_owned(), value)),
            );
            if let Some(value) = snapshot
                .get(&Scope::Project(i("p")).table(table, &[]))
                .await
                .unwrap()
            {
                rows.insert(table.to_owned(), value);
            }
        }
        rows
    }
}

fn seqs(versions: &[Version]) -> Vec<u64> {
    versions.iter().map(|v| v.seq).collect()
}

#[test]
fn the_tool_is_listed_with_its_two_commands_and_no_undo_step() {
    let listed = Tools::LISTED
        .iter()
        .find(|tool| tool.name == "version")
        .unwrap();
    assert_eq!(listed.commands, ["version.save", "version.settings"]);
    assert!(
        listed.steps.is_empty(),
        "a saved version is not a step a person can undo"
    );
    assert!(Tools::is_command("version.save"));
    assert!(!Tools::is_step("version.save"));
    assert!(!Tools::is_step("version.settings"));
}

#[tokio::test]
async fn a_new_model_has_no_versions_and_the_default_settings() {
    let stack = Stack::new().await;
    let listing = list(&stack.store, &i("p"), &i(MODEL), Page::default())
        .await
        .unwrap();
    assert_eq!(listing.settings, Settings::DEFAULT);
    assert_eq!(listing.versions, Vec::new());
    assert_eq!(listing.skipped, 0);
    assert_eq!(listing.next, None);
}

#[tokio::test]
async fn a_saved_version_is_the_entry_that_saved_it() {
    let stack = Stack::new().await;
    stack.grid("anna", 1).await;
    stack.grid("ben", 2).await;
    stack.later(5_000);
    let at = stack.now() + 10;
    let seq = stack
        .save("ben", "  Ready for the architect  ")
        .await
        .unwrap();
    stack.grid("anna", 3).await;

    let versions = stack.versions().await;
    assert_eq!(
        versions,
        [Version::named(
            seq,
            MODEL,
            "ben",
            at,
            "  Ready for the architect  ".to_owned()
        )],
        "the comment is the entry's own words, as written"
    );
    assert_eq!(versions[0].kind, Kind::Named);
    // The point is the saving entry's own number, so it is in the log, and the log still follows
    // from itself.
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let entries = read_log(&mut snapshot, &Scope::Project(i("p")), seq - 1, seq)
        .await
        .unwrap();
    assert_eq!(entries[0].cmd, "version.save");
    assert_eq!(entries[0].orderer_ms, at, "its time is the log's");
    assert!(
        entries[0].changes.is_empty(),
        "saving a version changes no record"
    );
    verify_log(&mut snapshot, &Scope::Project(i("p")))
        .await
        .unwrap();
    // Found by its number, and nothing else is a version.
    assert_eq!(
        find(&stack.store, &i("p"), &i(MODEL), seq)
            .await
            .unwrap()
            .unwrap()
            .by,
        "ben"
    );
    assert_eq!(
        find(&stack.store, &i("p"), &i(MODEL), seq - 1)
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        find(&stack.store, &i("p"), &i(MODEL), seq + 1)
            .await
            .unwrap(),
        None
    );
}

#[tokio::test]
async fn versions_are_listed_newest_first_and_per_model() {
    let stack = Stack::new().await;
    stack.add_other().await;
    stack.grid("anna", 1).await;
    let first = stack.save("anna", "First").await.unwrap();
    stack.later(10);
    let elsewhere = stack
        .run_as(
            "anna",
            "other",
            "version.save",
            json!({ "comment": "Not this model's" }),
        )
        .await
        .unwrap();
    stack.grid("ben", 2).await;
    let second = stack.save("ben", "Second").await.unwrap();
    assert_eq!(seqs(&stack.versions().await), [second, first]);
    let other = list(&stack.store, &i("p"), &i("other"), Page::widest())
        .await
        .unwrap()
        .versions;
    assert_eq!(seqs(&other), [elsewhere]);
}

#[tokio::test]
async fn a_version_that_cannot_be_saved_is_turned_back_in_words_and_leaves_nothing() {
    let stack = Stack::new().await;
    let head = stack.head().await;
    let refused = |what: Result<u64, String>, words: &str| {
        assert_eq!(what.unwrap_err(), words);
    };
    refused(
        stack.save("anna", "   ").await,
        "Say what this version is for: type a comment.",
    );
    refused(
        stack.save("anna", &"x".repeat(201)).await,
        "A version's comment can be at most 200 characters.",
    );
    refused(stack.save("anna", "two\nlines").await, HIDDEN);
    // The classes a control-character check alone lets through: a line separator, a text-direction
    // override, a zero-width space; and a comment of nothing but those says nothing.
    refused(stack.save("anna", "two\u{2028}lines").await, HIDDEN);
    refused(stack.save("anna", "gnp.exe\u{202e}fdp").await, HIDDEN);
    refused(stack.save("anna", "a\u{200b}b").await, HIDDEN);
    refused(stack.save("anna", "a\u{378}b").await, HIDDEN);
    refused(
        stack.save("anna", "\u{200b}\u{200b}").await,
        "Say what this version is for: type a comment.",
    );
    refused(
        stack.edit_as("anna", "version.save", json!({})).await,
        "A version is saved with a comment: the words that say what it is for.",
    );
    refused(
        stack
            .edit_as("anna", "version.save", json!({ "comment": "x", "more": 1 }))
            .await,
        "A version is saved with a comment: the words that say what it is for.",
    );
    // A model that is not there is nobody's to edit: access turns it back before the command runs.
    refused(
        stack
            .run_as(
                "anna",
                "nowhere",
                "version.save",
                json!({ "comment": "Kept" }),
            )
            .await,
        "You don't have access to this.",
    );
    assert_eq!(stack.versions().await, Vec::new());
    // The refusals are entries of the log (turned back, as every refused edit is), and the log
    // still follows from itself.
    assert!(stack.head().await > head);
    let mut snapshot = stack.store.snapshot().await.unwrap();
    verify_log(&mut snapshot, &Scope::Project(i("p")))
        .await
        .unwrap();
}

#[tokio::test]
async fn the_settings_are_checked_when_they_are_sent_and_read_from_the_log_in_order() {
    let stack = Stack::new().await;
    for (gap, count, words) in [
        (
            1_441,
            5,
            "The quiet gap is a whole number of minutes from 0 to 1440; 0 turns it off.",
        ),
        (
            5,
            10_001,
            "The number of edits is a whole number from 0 to 10000; 0 turns it off.",
        ),
    ] {
        assert_eq!(stack.settings(gap, count).await.unwrap_err(), words);
    }
    assert_eq!(
        stack
            .edit_as("anna", "version.settings", json!({ "gap_minutes": 5 }))
            .await
            .unwrap_err(),
        "Automatic versions are set by two whole numbers: the quiet gap in minutes (0 to 1440) and the number of edits (0 to 10000). 0 turns a rule off."
    );
    assert_eq!(
        list(&stack.store, &i("p"), &i(MODEL), Page::default())
            .await
            .unwrap()
            .settings,
        Settings::DEFAULT
    );
    stack.settings(7, 30).await.unwrap();
    assert_eq!(
        list(&stack.store, &i("p"), &i(MODEL), Page::default())
            .await
            .unwrap()
            .settings,
        Settings {
            gap_minutes: 7,
            count: 30
        }
    );
    stack.settings(0, 0).await.unwrap();
    assert_eq!(
        list(&stack.store, &i("p"), &i(MODEL), Page::default())
            .await
            .unwrap()
            .settings,
        Settings {
            gap_minutes: 0,
            count: 0
        },
        "the last setting in the log is the one in force"
    );
}

#[tokio::test]
async fn a_count_of_edits_makes_a_version_at_the_last_of_them() {
    let stack = Stack::new().await;
    stack.settings(0, 3).await.unwrap();
    let mut made = Vec::new();
    for n in 1..=7 {
        made.push(stack.grid(if n % 2 == 0 { "ben" } else { "anna" }, n).await);
    }
    let versions = stack.versions().await;
    // Edits 3 and 6 complete a count of three.
    assert_eq!(seqs(&versions), [made[5], made[2]]);
    for version in &versions {
        assert_eq!(version.kind, Kind::Automatic);
        assert_eq!(version.why, Some(Why::Count));
        assert_eq!(version.comment, "");
    }
    assert_eq!(
        versions[1].by, "anna",
        "the person is the author of the edit it stands at"
    );
    assert_eq!(versions[0].by, "ben");
}

#[tokio::test]
async fn a_quiet_gap_makes_a_version_of_the_model_as_the_last_edit_left_it() {
    let stack = Stack::new().await;
    stack.settings(10, 0).await.unwrap();
    stack.grid("anna", 1).await;
    let last = stack.grid("ben", 2).await;
    let at = stack.now();
    // Nine minutes is not a gap; ten is.
    stack.later(9 * MINUTE);
    stack.grid("anna", 3).await;
    assert_eq!(stack.versions().await, Vec::new());
    stack.later(10 * MINUTE);
    let after = stack.grid("anna", 4).await;
    let versions = stack.versions().await;
    assert_eq!(seqs(&versions), [after - 1]);
    assert_eq!(versions[0].why, Some(Why::Gap));
    assert_eq!(versions[0].by, "anna");
    assert!(versions[0].at_ms > at && versions[0].seq > last);
}

#[tokio::test]
async fn the_log_decides_and_a_later_setting_moves_nothing() {
    let stack = Stack::new().await;
    stack.settings(5, 0).await.unwrap();
    stack.grid("anna", 1).await;
    stack.later(6 * MINUTE);
    let marked = stack.grid("anna", 2).await - 1;
    stack.settings(0, 0).await.unwrap();
    stack.later(60 * MINUTE);
    stack.grid("anna", 3).await;
    assert_eq!(
        seqs(&stack.versions().await),
        [marked],
        "off now, and the earlier version stays"
    );
    stack.settings(5, 0).await.unwrap();
    stack.later(60 * MINUTE);
    stack.grid("anna", 4).await;
    assert_eq!(seqs(&stack.versions().await).len(), 2);
    assert_eq!(seqs(&stack.versions().await)[1], marked);
}

#[tokio::test]
async fn the_index_is_what_the_fold_makes_of_the_log_and_comes_back_the_same() {
    let stack = Stack::new().await;
    stack.settings(5, 4).await.unwrap();
    for n in 1..=30_u64 {
        if n % 8 == 0 {
            stack.later(20 * MINUTE);
        }
        stack.grid(if n % 3 == 0 { "ben" } else { "anna" }, n).await;
        if n == 11 {
            stack.save("ben", "Eleven").await.unwrap();
        }
    }
    catch_up(&stack.store, &i("p")).await.unwrap();
    let listed = stack.versions().await;
    assert!(listed.len() >= 6, "{} versions", listed.len());

    // The same fold, over the whole log from the start, by hand: every version, named ones too.
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let head = stack.head().await;
    let entries = read_log(&mut snapshot, &Scope::Project(i("p")), 0, head)
        .await
        .unwrap();
    let mut fold = Fold::new();
    let mut by_hand: Vec<Version> = entries.iter().flat_map(|entry| fold.see(entry)).collect();
    by_hand.sort_by_key(|v| std::cmp::Reverse(v.seq));
    assert_eq!(listed, by_hand);
    let named: Vec<&Version> = listed.iter().filter(|v| v.kind == Kind::Named).collect();
    assert_eq!(named.len(), 1);
    assert_eq!(named[0].comment, "Eleven");
    assert_eq!(named[0].by, "ben");

    // Delete every row, the named version's too, and the index: a read still gives every version
    // from the log alone, and writes nothing; the writing side makes the same rows again.
    let before = stack.rows().await;
    let mut txn = stack.store.begin().await.unwrap();
    for version in &listed {
        txn.delete(point_key(&i("p"), &i(MODEL), version.seq))
            .await
            .unwrap();
    }
    txn.delete(index_key(&i("p"))).await.unwrap();
    txn.commit().await.unwrap();
    assert_ne!(stack.rows().await, before);
    assert_eq!(
        stack.versions().await,
        listed,
        "a replayed log keeps every version, named ones too"
    );
    assert!(stack.rows().await.is_empty(), "a read writes nothing");
    catch_up(&stack.store, &i("p")).await.unwrap();
    assert_eq!(
        stack.rows().await,
        before,
        "the index is a function of the log"
    );
}

#[tokio::test]
async fn catching_up_twice_or_at_once_writes_the_same_rows() {
    let stack = Stack::new().await;
    stack.settings(0, 2).await.unwrap();
    for n in 1..=9 {
        stack.grid("anna", n).await;
    }
    let project = i("p");
    let (first_run, second_run) = tokio::join!(
        catch_up(&stack.store, &project),
        catch_up(&stack.store, &project)
    );
    first_run.unwrap();
    second_run.unwrap();
    let once = stack.rows().await;
    catch_up(&stack.store, &i("p")).await.unwrap();
    assert_eq!(
        stack.rows().await,
        once,
        "a catch-up with nothing new writes nothing"
    );
    assert_eq!(stack.versions().await.len(), 4);
}

#[tokio::test]
async fn a_log_read_in_many_batches_gives_the_versions_it_gives_whole() {
    let stack = Stack::new().await;
    stack.settings(3, 5).await.unwrap();
    for n in 1..=60_u64 {
        if n % 9 == 0 {
            stack.later(4 * MINUTE);
        }
        stack.grid("anna", n).await;
    }
    catch_up(&stack.store, &i("p")).await.unwrap();
    let whole = stack.versions().await;
    assert!(whole.len() >= 10, "{} versions", whole.len());
    let rows = stack.rows().await;
    let mut txn = stack.store.begin().await.unwrap();
    for version in &whole {
        txn.delete(point_key(&i("p"), &i(MODEL), version.seq))
            .await
            .unwrap();
    }
    txn.delete(index_key(&i("p"))).await.unwrap();
    txn.commit().await.unwrap();
    assert!(stack.rows().await.is_empty());
    // Seven entries to a transaction, so the log is read in many steps.
    catch_up_by(&stack.store, &i("p"), 7).await.unwrap();
    assert_eq!(stack.rows().await, rows);
    assert_eq!(stack.versions().await, whole);
}

#[tokio::test]
async fn a_version_is_not_a_step_of_undo_and_undo_does_not_touch_it() {
    let stack = Stack::new().await;
    stack.grid("anna", 1).await;
    let seq = stack.save("anna", "Kept").await.unwrap();
    // The last thing Anna did that can be undone is the grid, not the version.
    stack.later(10);
    stack.edit_as("anna", "edit.undo", json!({})).await.unwrap();
    assert_eq!(seqs(&stack.versions().await), [seq]);
    stack.later(10);
    stack.edit_as("anna", "edit.redo", json!({})).await.unwrap();
    assert_eq!(seqs(&stack.versions().await), [seq]);
    catch_up(&stack.store, &i("p")).await.unwrap();
    let mut snapshot = stack.store.snapshot().await.unwrap();
    verify_log(&mut snapshot, &Scope::Project(i("p")))
        .await
        .unwrap();
    // Its row is where the model's versions are kept, and nowhere among the pieces.
    assert_eq!(
        snapshot
            .scan(&points(&i("p"), &i(MODEL)))
            .await
            .unwrap()
            .len(),
        1
    );
}

/// A reader never writes to the project, whatever the index has or has not read: not to list, not
/// to find a version, not for a model that has none. Here nothing was ever written, the case a
/// reader meets first on a project whose index has not been kept.
#[tokio::test]
async fn reading_writes_nothing_even_when_no_index_was_ever_written() {
    let stack = Stack::new().await;
    stack.settings(0, 2).await.unwrap();
    for n in 1..=6 {
        stack.grid("anna", n).await;
    }
    let at = stack.now() + 10;
    let saved = stack.save("ben", "Kept").await.unwrap();
    assert!(
        stack.rows().await.is_empty(),
        "no row of versions has been written"
    );
    let before = stack.everything().await;
    let listed = stack.versions().await;
    assert_eq!(listed.len(), 4, "three by the count and the named one");
    assert_eq!(
        find(&stack.store, &i("p"), &i(MODEL), saved).await.unwrap(),
        Some(Version::named(saved, MODEL, "ben", at, "Kept".to_owned())),
        "the named one, whole"
    );
    assert_eq!(
        find(&stack.store, &i("p"), &i(MODEL), listed[1].seq)
            .await
            .unwrap(),
        Some(listed[1].clone()),
        "one the count made, whole"
    );
    assert_eq!(
        find(&stack.store, &i("p"), &i(MODEL), 1).await.unwrap(),
        None
    );
    let elsewhere = list(&stack.store, &i("p"), &i("another"), Page::default())
        .await
        .unwrap();
    assert_eq!(elsewhere.versions, Vec::new());
    assert_eq!(
        stack.everything().await,
        before,
        "no key of the project changed"
    );
}

/// What the log holds past what is written down is still listed and found: a version the first
/// unwritten entry makes can stand at a number the index has already read past (the quiet gap
/// names the edit before the one that broke it).
#[tokio::test]
async fn versions_the_log_makes_past_what_is_written_are_listed_and_found() {
    let stack = Stack::new().await;
    stack.settings(10, 0).await.unwrap();
    stack.grid("anna", 1).await;
    let last = stack.grid("ben", 2).await;
    catch_up(&stack.store, &i("p")).await.unwrap();
    assert_eq!(stack.versions().await, Vec::new());
    let written = stack.rows().await;
    stack.later(11 * MINUTE);
    stack.grid("anna", 3).await;
    stack.later(11 * MINUTE);
    let saved = stack.save("ben", "After the quiet").await.unwrap();
    let versions = stack.versions().await;
    assert_eq!(seqs(&versions), [saved, last]);
    assert_eq!(versions[1].why, Some(Why::Gap));
    assert_eq!(versions[1].by, "ben");
    let found = find(&stack.store, &i("p"), &i(MODEL), last)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found, versions[1]);
    assert_eq!(stack.rows().await, written, "none of it was written");
    // Written down later, the same versions are listed.
    catch_up(&stack.store, &i("p")).await.unwrap();
    assert_eq!(stack.versions().await, versions);
}

/// A list is a page, newest first, and says where the next begins; no page is ever longer than
/// the most a list holds.
#[tokio::test]
async fn a_list_is_paged_newest_first() {
    let stack = Stack::new().await;
    let mut made = Vec::new();
    for n in 1..=7 {
        made.push(stack.save("anna", &format!("Version {n}")).await.unwrap());
    }
    made.reverse();
    let ask = |before: Option<u64>, limit: usize| {
        let store = stack.store.clone();
        async move {
            list(&store, &i("p"), &i(MODEL), Page { before, limit })
                .await
                .unwrap()
        }
    };
    let first = ask(None, 3).await;
    assert_eq!(seqs(&first.versions), made[..3]);
    assert_eq!(first.next, Some(made[2]));
    let second = ask(first.next, 3).await;
    assert_eq!(seqs(&second.versions), made[3..6]);
    assert_eq!(second.next, Some(made[5]));
    let third = ask(second.next, 3).await;
    assert_eq!(seqs(&third.versions), made[6..]);
    assert_eq!(third.next, None, "the oldest is the last page");
    let exact = ask(None, 7).await;
    assert_eq!(seqs(&exact.versions), made);
    assert_eq!(exact.next, None, "a page that holds them all has no next");
    assert_eq!(ask(None, 0).await.versions.len(), 1, "at least one");
    assert_eq!(
        ask(Some(made[6]), 5).await.versions,
        Vec::new(),
        "nothing is older than the oldest"
    );
    assert_eq!(
        first.settings,
        Settings::DEFAULT,
        "the settings come with each page"
    );
}

#[tokio::test]
async fn a_list_holds_a_default_number_of_versions_and_never_more_than_the_most() {
    let stack = Stack::new().await;
    let total = MAX_PAGE + 5;
    let mut made = Vec::new();
    for n in 1..=total {
        made.push(stack.save("anna", &format!("Version {n}")).await.unwrap());
    }
    made.reverse();
    let asked = list(&stack.store, &i("p"), &i(MODEL), Page::default())
        .await
        .unwrap();
    assert_eq!(asked.versions.len(), DEFAULT_PAGE);
    assert_eq!(asked.next, Some(made[DEFAULT_PAGE - 1]));
    let widest = list(
        &stack.store,
        &i("p"),
        &i(MODEL),
        Page {
            before: None,
            limit: 100_000,
        },
    )
    .await
    .unwrap();
    assert_eq!(widest.versions.len(), MAX_PAGE, "however much is asked for");
    assert_eq!(widest.next, Some(made[MAX_PAGE - 1]));
    let rest = list(
        &stack.store,
        &i("p"),
        &i(MODEL),
        Page {
            before: widest.next,
            limit: MAX_PAGE,
        },
    )
    .await
    .unwrap();
    assert_eq!(seqs(&rest.versions), made[MAX_PAGE..]);
    assert_eq!(rest.next, None);
}

/// A row that is not a version (damaged, from a program that writes what this one does not read,
/// or another model's) is not read as one: the list leaves it out and says how many it left out,
/// where it used to fail whole for one bad row.
#[tokio::test]
async fn a_row_that_is_not_a_version_is_skipped_and_counted() {
    let stack = Stack::new().await;
    let mut made = Vec::new();
    for n in 1..=5 {
        made.push(stack.save("anna", &format!("Version {n}")).await.unwrap());
    }
    catch_up(&stack.store, &i("p")).await.unwrap();
    let key = |n: usize| point_key(&i("p"), &i(MODEL), made[n]);
    let good = |n: usize, model: &str| {
        to_row(&Version::named(
            made[n],
            model,
            "anna",
            1,
            "Elsewhere".to_owned(),
        ))
        .unwrap()
    };
    // Bytes that are no row; a row of a kind that does not exist; a field that is not one; and a
    // version of another model under this model's key.
    stack.store.tamper(&key(0), Some(b"{ not a row".to_vec()));
    stack.store.tamper(
        &key(1),
        Some(
            br#"{"v":1,"row":{"seq":0,"model":"doc","by":"anna","at_ms":1,"kind":"loud","comment":""}}"#
                .to_vec(),
        ),
    );
    stack.store.tamper(
        &key(2),
        Some(
            br#"{"v":1,"row":{"seq":0,"model":"doc","by":"anna","at_ms":1,"kind":"named","comment":"","extra":1}}"#
                .to_vec(),
        ),
    );
    stack.store.tamper(&key(3), Some(good(3, "another")));
    let listing = list(&stack.store, &i("p"), &i(MODEL), Page::widest())
        .await
        .unwrap();
    assert_eq!(seqs(&listing.versions), [made[4]]);
    assert_eq!(listing.skipped, 4);
    assert_eq!(listing.versions[0].comment, "Version 5");
    // None of the four is a version to open.
    for (n, seq) in made.iter().take(4).enumerate() {
        assert_eq!(
            find(&stack.store, &i("p"), &i(MODEL), *seq).await.unwrap(),
            None,
            "{n}"
        );
    }
    assert_eq!(
        find(&stack.store, &i("p"), &i(MODEL), made[4])
            .await
            .unwrap(),
        Some(listing.versions[0].clone())
    );
}

/// An index that cannot be read is an index that has read nothing: the list is still right, from
/// the log, and the writing side puts it right.
#[tokio::test]
async fn an_index_that_cannot_be_read_is_made_again_from_the_log() {
    let stack = Stack::new().await;
    stack.settings(0, 3).await.unwrap();
    for n in 1..=9 {
        stack.grid("anna", n).await;
    }
    catch_up(&stack.store, &i("p")).await.unwrap();
    let rows = stack.rows().await;
    let listed = stack.versions().await;
    assert_eq!(listed.len(), 3);
    stack
        .store
        .tamper(&index_key(&i("p")), Some(b"garbage".to_vec()));
    assert_eq!(stack.versions().await, listed);
    catch_up(&stack.store, &i("p")).await.unwrap();
    assert_eq!(stack.rows().await, rows, "made again, the same bytes");
}

/// A catch-up that fails writes nothing at all, and one made again after it gives the rows an
/// uninterrupted one gives, however the commit failed.
#[tokio::test]
async fn a_catch_up_that_fails_leaves_the_project_as_it_was() {
    let stack = Stack::new().await;
    stack.settings(0, 2).await.unwrap();
    for n in 1..=7 {
        stack.grid("anna", n).await;
    }
    let before = stack.everything().await;
    stack.store.inject(Fault::Fails);
    assert_eq!(
        catch_up(&stack.store, &i("p")).await,
        Err(StoreError::Unavailable("injected".to_owned())),
        "the commit that failed is the error told"
    );
    assert_eq!(
        stack.everything().await,
        before,
        "a failed commit left nothing behind"
    );
    // A commit refused again and again gives up, and still writes nothing.
    for _ in 0..30 {
        stack.store.inject(Fault::Conflict);
    }
    assert_eq!(
        catch_up(&stack.store, &i("p")).await,
        Err(StoreError::Conflict),
        "after its twenty tries it is the conflict that is told"
    );
    assert_eq!(stack.everything().await, before);
    // Made again after a commit that landed with its answer lost, the rows are the rows an
    // uninterrupted catch-up writes.
    let fresh = Stack::new().await;
    fresh.settings(0, 2).await.unwrap();
    for n in 1..=7 {
        fresh.grid("anna", n).await;
    }
    catch_up(&fresh.store, &i("p")).await.unwrap();
    let uninterrupted = fresh.rows().await;
    let stack = Stack::new().await;
    stack.settings(0, 2).await.unwrap();
    for n in 1..=7 {
        stack.grid("anna", n).await;
    }
    stack.store.inject(Fault::LandsAnswerLost);
    catch_up(&stack.store, &i("p")).await.unwrap();
    assert_eq!(stack.rows().await, uninterrupted);
    assert_eq!(stack.versions().await, fresh.versions().await);
}

/// A read folds in memory only so much of the log as nothing has written down: past that it is
/// turned back in words, and the keeper's writing makes it answer. A reader can't be made to read
/// a whole long log on every request.
#[tokio::test]
async fn a_read_folds_only_so_much_of_the_log_as_nothing_has_written_down() {
    let stack = Stack::new().await;
    stack.settings(0, 2).await.unwrap();
    for n in 1..=7 {
        stack.grid("anna", n).await;
    }
    let reach = Reach {
        unwritten: 5,
        window: 4,
    };
    let (project, model) = (i("p"), i(MODEL));
    let head = stack.head().await;
    let asked = Page::widest();
    // Nothing is written, so the whole log is behind: more than the reach.
    let refused = list_within(&stack.store, &project, &model, asked, reach)
        .await
        .unwrap_err();
    assert_eq!(refused, ReadError::NotWrittenYet { entries: head });
    assert_eq!(
        refused.to_string(),
        format!(
            "The versions of this project have not been written down yet ({head} entries of its log to go), and the log is too long to read them out of on the spot. They are written while a model of the project is open: try again in a moment."
        )
    );
    let found = find_within(&stack.store, &project, &model, 1, reach).await;
    assert_eq!(found, Err(ReadError::NotWrittenYet { entries: head }));
    // Written down, it answers; five entries behind is the reach and still answers; six does not.
    catch_up(&stack.store, &project).await.unwrap();
    let written = list_within(&stack.store, &project, &model, asked, reach)
        .await
        .unwrap();
    assert_eq!(written.versions.len(), 3);
    for n in 8..=12 {
        stack.grid("anna", n).await;
    }
    let five = list_within(&stack.store, &project, &model, asked, reach)
        .await
        .unwrap();
    assert_eq!(
        five.versions.len(),
        6,
        "the three written and three made by the five after"
    );
    assert_eq!(
        find_within(&stack.store, &project, &model, five.versions[0].seq, reach)
            .await
            .unwrap(),
        Some(five.versions[0].clone()),
        "one the five entries after the written ones made, found whole"
    );
    stack.grid("anna", 13).await;
    let six = list_within(&stack.store, &project, &model, asked, reach).await;
    assert_eq!(six, Err(ReadError::NotWrittenYet { entries: 6 }));
    assert_eq!(
        find_within(&stack.store, &project, &model, 1, reach).await,
        Err(ReadError::NotWrittenYet { entries: 6 })
    );
    // The default reach, a good deal wider, answers all of it.
    assert_eq!(stack.versions().await.len(), 6);
}

/// A page reads the newest rows it needs, in windows of log numbers that double, and no more: rows
/// far back that are damaged are not met by a page that does not reach them, and are counted by
/// the one that does.
#[tokio::test]
async fn a_page_reads_only_the_windows_it_needs() {
    let stack = Stack::new().await;
    stack.settings(0, 1).await.unwrap();
    let mut made = Vec::new();
    for n in 1..=30 {
        made.push(stack.grid("anna", n).await);
    }
    catch_up(&stack.store, &i("p")).await.unwrap();
    for seq in &made[..4] {
        stack.store.tamper(
            &point_key(&i("p"), &i(MODEL), *seq),
            Some(b"not a row".to_vec()),
        );
    }
    made.reverse();
    let reach = Reach {
        unwritten: 1_000,
        window: 2,
    };
    let ask = |before: Option<u64>, limit: usize| {
        let store = stack.store.clone();
        async move {
            list_within(&store, &i("p"), &i(MODEL), Page { before, limit }, reach)
                .await
                .unwrap()
        }
    };
    let first = ask(None, 3).await;
    assert_eq!(seqs(&first.versions), made[..3]);
    assert_eq!(first.next, Some(made[2]));
    assert_eq!(
        first.skipped, 0,
        "the damaged rows are far back and were not read"
    );
    // A page that ends exactly where a window ends still says there are more: the windows hold 2, 6
    // and 14 versions here, and a page of that many is full with older ones left.
    for limit in [2, 6, 14] {
        let page = ask(None, limit).await;
        assert_eq!(seqs(&page.versions), made[..limit], "limit {limit}");
        assert_eq!(
            page.next,
            Some(made[limit - 1]),
            "limit {limit}: older ones remain"
        );
    }
    // Walking the pages gives every readable version once, and the last page meets the damage.
    let mut walked = Vec::new();
    let mut before = None;
    let mut last = first;
    for _ in 0..20 {
        last = ask(before, 7).await;
        walked.extend(seqs(&last.versions));
        match last.next {
            Some(next) => before = Some(next),
            None => break,
        }
    }
    assert_eq!(
        walked,
        made[..26],
        "the 26 versions whose rows read, newest first"
    );
    assert_eq!(
        last.skipped, 4,
        "the last page reaches the four damaged rows"
    );
    assert_eq!(last.next, None);
}

/// A row is a version of a model only under its own key: one that is under another number's key
/// is not read as one.
#[tokio::test]
async fn a_row_under_a_key_that_is_not_its_own_is_skipped() {
    let stack = Stack::new().await;
    let mut made = Vec::new();
    for n in 1..=3 {
        made.push(stack.save("anna", &format!("Version {n}")).await.unwrap());
    }
    catch_up(&stack.store, &i("p")).await.unwrap();
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let first = snapshot
        .get(&point_key(&i("p"), &i(MODEL), made[0]))
        .await
        .unwrap()
        .unwrap();
    stack
        .store
        .tamper(&point_key(&i("p"), &i(MODEL), made[1]), Some(first));
    let listing = list(&stack.store, &i("p"), &i(MODEL), Page::widest())
        .await
        .unwrap();
    assert_eq!(seqs(&listing.versions), [made[2], made[0]]);
    assert_eq!(listing.skipped, 1);
    assert_eq!(
        find(&stack.store, &i("p"), &i(MODEL), made[1])
            .await
            .unwrap(),
        None
    );
}

#[test]
fn the_default_and_the_widest_page_are_what_they_say() {
    assert_eq!(DEFAULT_PAGE, 50);
    assert_eq!(MAX_PAGE, 200);
    let newest = |limit| Page {
        before: None,
        limit,
    };
    assert_eq!(Page::default(), newest(DEFAULT_PAGE));
    assert_eq!(Page::widest(), newest(MAX_PAGE));
}

/// What the log made after the last row was written is part of a page only when it is below the
/// page's `before`: the newer versions are left to the page before it.
#[tokio::test]
async fn versions_not_written_yet_are_paged_with_the_rest() {
    let stack = Stack::new().await;
    stack.settings(0, 1).await.unwrap();
    let mut made = Vec::new();
    for n in 1..=5 {
        made.push(stack.grid("anna", n).await);
    }
    catch_up(&stack.store, &i("p")).await.unwrap();
    for n in 6..=9 {
        made.push(stack.grid("anna", n).await);
    }
    let ask = |before: Option<u64>, limit: usize| {
        let store = stack.store.clone();
        async move {
            list(&store, &i("p"), &i(MODEL), Page { before, limit })
                .await
                .unwrap()
        }
    };
    let below = ask(Some(made[6]), 50).await;
    assert_eq!(
        seqs(&below.versions),
        [made[5], made[4], made[3], made[2], made[1], made[0]],
        "the three newer ones, written or not, are not in it"
    );
    assert_eq!(below.next, None);
    let newest = ask(None, 3).await;
    assert_eq!(seqs(&newest.versions), [made[8], made[7], made[6]]);
    assert_eq!(newest.next, Some(made[6]));
}

/// A model's settings are its own. A person whose reach is one model may set that model's versions
/// and is turned back from any other model's, and what a model's entry sets changes no other model's
/// versions or settings: so one team's editor cannot stop the automatic versions of every team.
#[tokio::test]
async fn a_models_settings_are_its_own_and_a_person_of_one_model_reaches_no_other() {
    let stack = Stack::new().await;
    stack.add_other().await;
    let other = i("other");
    // Dan, who belongs to the doc alone, is turned back from the other model's settings...
    let off = json!({ "gap_minutes": 0, "count": 0 });
    assert_eq!(
        stack
            .run_as("dan", "other", "version.settings", off)
            .await
            .unwrap_err(),
        "You don't have access to this."
    );
    // ...and sets the doc's own.
    stack
        .run_as(
            "dan",
            MODEL,
            "version.settings",
            json!({ "gap_minutes": 0, "count": 2 }),
        )
        .await
        .unwrap();
    for n in 1..=4 {
        stack.grid_in(MODEL, "anna", n).await;
        stack.grid_in("other", "anna", n).await;
    }
    let doc = list(&stack.store, &i("p"), &i(MODEL), Page::widest())
        .await
        .unwrap();
    assert_eq!(
        doc.settings,
        Settings {
            gap_minutes: 0,
            count: 2
        }
    );
    assert_eq!(doc.versions.len(), 2, "the doc's count of 2 made two");
    let elsewhere = list(&stack.store, &i("p"), &other, Page::widest())
        .await
        .unwrap();
    assert_eq!(
        elsewhere.settings,
        Settings::DEFAULT,
        "the other model's are what they were"
    );
    assert_eq!(
        elsewhere.versions,
        Vec::new(),
        "and Dan's count made no version of it"
    );
    // The same when the rows are written: the fold state keeps each model's own.
    catch_up(&stack.store, &i("p")).await.unwrap();
    assert_eq!(
        list(&stack.store, &i("p"), &other, Page::widest())
            .await
            .unwrap(),
        elsewhere
    );
    assert_eq!(
        list(&stack.store, &i("p"), &i(MODEL), Page::widest())
            .await
            .unwrap(),
        doc
    );
    // A person who may edit the other model sets it, and the doc's are as they were.
    stack
        .run_as(
            "anna",
            "other",
            "version.settings",
            json!({ "gap_minutes": 3, "count": 4 }),
        )
        .await
        .unwrap();
    let listed = |model: Id| {
        let store = stack.store.clone();
        async move {
            list(&store, &i("p"), &model, Page::widest())
                .await
                .unwrap()
                .settings
        }
    };
    assert_eq!(
        listed(other).await,
        Settings {
            gap_minutes: 3,
            count: 4
        }
    );
    assert_eq!(
        listed(i(MODEL)).await,
        Settings {
            gap_minutes: 0,
            count: 2
        }
    );
}

/// An index of an older shape (the fold kept one setting for the project) is an index that has read
/// nothing, not one read with defaults and a place in the log: the list is still right, from the
/// log, and the writing side puts it right.
#[tokio::test]
async fn an_index_of_an_older_shape_is_an_index_that_has_read_nothing() {
    let stack = Stack::new().await;
    stack.settings(0, 3).await.unwrap();
    for n in 1..=9 {
        stack.grid("anna", n).await;
    }
    catch_up(&stack.store, &i("p")).await.unwrap();
    let rows = stack.rows().await;
    let listed = stack.versions().await;
    assert_eq!(listed.len(), 3);
    let old = format!(
        r#"{{"v":1,"row":{{"through":{},"fold":{{"settings":{{"gap_minutes":15,"count":200}},"models":{{}}}}}}}}"#,
        stack.head().await
    );
    stack
        .store
        .tamper(&index_key(&i("p")), Some(old.into_bytes()));
    assert_eq!(
        stack.versions().await,
        listed,
        "read from the log, not from a place in it that the old state claims"
    );
    catch_up(&stack.store, &i("p")).await.unwrap();
    assert_eq!(stack.rows().await, rows, "made again, the same bytes");
}

/// A page counts the damaged rows of its own range and no others. With the index lost, every
/// version is made by the log and the rows are only met: a damaged row below the page is met
/// because the window the page reads reaches past it, and belongs to the page that holds it.
#[tokio::test]
async fn a_page_counts_only_the_damaged_rows_of_its_own_range() {
    let stack = Stack::new().await;
    let mut made = Vec::new();
    for n in 1..=6 {
        made.push(stack.save("anna", &format!("Version {n}")).await.unwrap());
    }
    catch_up(&stack.store, &i("p")).await.unwrap();
    stack
        .store
        .tamper(&index_key(&i("p")), Some(b"garbage".to_vec()));
    let key = |n: usize| point_key(&i("p"), &i(MODEL), made[n]);
    // Two inside the first page's range (the newest version's, and the page's last), one below it.
    for n in [5, 4, 3] {
        stack.store.tamper(&key(n), Some(b"{ not a row".to_vec()));
    }
    let page = |before: Option<u64>| {
        let store = stack.store.clone();
        async move {
            list(&store, &i("p"), &i(MODEL), Page { before, limit: 2 })
                .await
                .unwrap()
        }
    };
    let first = page(None).await;
    assert_eq!(seqs(&first.versions), [made[5], made[4]]);
    assert_eq!(first.next, Some(made[4]));
    assert_eq!(
        first.skipped, 2,
        "the rows at the newest version and at the page's oldest, and not the one below"
    );
    let second = page(first.next).await;
    assert_eq!(seqs(&second.versions), [made[3], made[2]]);
    assert_eq!(second.next, Some(made[2]));
    assert_eq!(second.skipped, 1, "the damaged row below the first page");
    let third = page(second.next).await;
    assert_eq!(seqs(&third.versions), [made[1], made[0]]);
    assert_eq!(third.next, None);
    assert_eq!(third.skipped, 0);
}

/// The last page's range runs to the start of the log: a damaged row at the oldest end is counted
/// by it, and not by the page before.
#[tokio::test]
async fn the_last_page_counts_the_damaged_rows_down_to_the_start_of_the_log() {
    let stack = Stack::new().await;
    let mut made = Vec::new();
    for n in 1..=6 {
        made.push(stack.save("anna", &format!("Version {n}")).await.unwrap());
    }
    catch_up(&stack.store, &i("p")).await.unwrap();
    for n in [0, 1] {
        stack.store.tamper(
            &point_key(&i("p"), &i(MODEL), made[n]),
            Some(b"{ not a row".to_vec()),
        );
    }
    let first = list(
        &stack.store,
        &i("p"),
        &i(MODEL),
        Page {
            before: None,
            limit: 3,
        },
    )
    .await
    .unwrap();
    assert_eq!(seqs(&first.versions), [made[5], made[4], made[3]]);
    assert_eq!(
        first.skipped, 0,
        "the damaged rows are older than this page"
    );
    let last = list(
        &stack.store,
        &i("p"),
        &i(MODEL),
        Page {
            before: first.next,
            limit: 3,
        },
    )
    .await
    .unwrap();
    assert_eq!(seqs(&last.versions), [made[2]]);
    assert_eq!(last.next, None);
    assert_eq!(last.skipped, 2, "both, down to the start of the log");
}

/// A catch-up with a bound writes a part of what is unwritten and says whether that was all: a part
/// is the transactions it is allowed, each of the entries it is asked to read, and asking again goes
/// on from where it stopped, to the same rows a whole catch-up writes.
#[tokio::test]
async fn a_catch_up_within_a_bound_writes_a_part_and_says_whether_it_is_all() {
    let stack = Stack::new().await;
    stack.settings(3, 5).await.unwrap();
    for n in 1..=60_u64 {
        if n % 9 == 0 {
            stack.later(4 * MINUTE);
        }
        stack.grid("anna", n).await;
    }
    catch_up(&stack.store, &i("p")).await.unwrap();
    let whole = stack.versions().await;
    let rows = stack.rows().await;
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let head: u64 = read_row(&mut snapshot, &Scope::Project(i("p")).head())
        .await
        .unwrap()
        .unwrap();
    let mut txn = stack.store.begin().await.unwrap();
    for version in &whole {
        txn.delete(point_key(&i("p"), &i(MODEL), version.seq))
            .await
            .unwrap();
    }
    txn.delete(index_key(&i("p"))).await.unwrap();
    txn.commit().await.unwrap();
    assert!(stack.rows().await.is_empty());
    let through = || async {
        let mut snapshot = stack.store.snapshot().await.unwrap();
        let index: Option<Value> = read_row(&mut snapshot, &index_key(&i("p"))).await.unwrap();
        index.map_or(0, |index| index["through"].as_u64().unwrap())
    };
    // One transaction of seven entries is as far as one call goes: it is not all of the log.
    assert!(!catch_up_within(&stack.store, &i("p"), 7, 1).await.unwrap());
    assert_eq!(through().await, 7);
    // Two transactions: fourteen more.
    assert!(!catch_up_within(&stack.store, &i("p"), 7, 2).await.unwrap());
    assert_eq!(through().await, 21);
    // A bound of none is a bound of one.
    assert!(!catch_up_within(&stack.store, &i("p"), 7, 0).await.unwrap());
    assert_eq!(through().await, 28);
    assert_ne!(stack.rows().await, rows, "a part is not all");
    // And on, from where it stopped, until a call finds nothing more to write.
    let mut calls = 0_u64;
    while !catch_up_within(&stack.store, &i("p"), 7, 2).await.unwrap() {
        calls += 1;
        assert!(calls < 100);
    }
    assert_eq!(through().await, head);
    assert_eq!(stack.rows().await, rows, "the rows a whole catch-up writes");
    assert_eq!(stack.versions().await, whole);
    // Nothing more: it is all, and says so.
    assert!(catch_up_within(&stack.store, &i("p"), 7, 1).await.unwrap());
    assert!(
        catch_up_within(&stack.store, &i("p"), 7, usize::MAX)
            .await
            .unwrap()
    );
}
