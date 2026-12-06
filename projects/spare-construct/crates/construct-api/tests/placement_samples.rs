//! Placements stored before grid steps, read for ever (piece A149). `samples/placements-v1.jsonl`
//! is every key of a store written by the code before a placement held grid steps: a wall drawn
//! and moved, a desk stood on a level and moved, through the edit log. Today's code reads it:
//! each record is still named by the SHA-256 of its bytes, reads, and writes back to the same
//! bytes; the log's chain holds; and a desk moved to a point off the millimetre grid is written in
//! grid steps, exactly, the chain holding after it and every older key as it was.
//!
//! The samples were recorded once, on main at 3c6cfb6e8 (the code before grid steps, where this
//! piece left from), by `record` below:
//! `cargo test -p construct-api --test placement_samples -- --ignored record`. Never record them
//! again over these: a new spelling gets samples of its own (kit-ops' samples are kept the same
//! way).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_api::cloud::{Access, ProjectCommands, walls};
use construct_model::element::Element;
use construct_model::geometry::Geometry;
use construct_model::keys::Place;
use construct_model::rows::{Project, Team};
use construct_regen::stand_in::Boxes;
use kit_core::Id;
use kit_ops::{Decider, Edit, Question, sha256_hex};
use kit_store::memory::Memory;
use kit_store::{Key, Kv, Pair, Prefix, Reader, Scope, Txn, read_row, to_row};
use kit_sync::{Clock, Orderers, Reply, verify_log};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const DOCUMENT: &str = "doc";
const DESK: &str = "library.furniture.desk";
const SAMPLES: &str = include_str!("samples/placements-v1.jsonl");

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

/// The orderer's time, set by the test.
struct Fixed(AtomicU64);

impl Clock for Fixed {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// One key of the store as a sample line: the row's bytes as text (every row is JSON).
#[derive(Serialize, Deserialize)]
struct Line {
    k: String,
    v: String,
}

struct Stack {
    store: Memory,
    orderers: Orderers<Memory, ProjectCommands<Memory, Yes>>,
    clock: Arc<Fixed>,
    next: AtomicU64,
}

impl Stack {
    /// The commands over `store`, the orderer's time at `ms` and its clients numbered from
    /// `first`, so an edit made here is never taken for one the store's log holds already.
    fn over(store: Memory, ms: u64, first: u64) -> Self {
        let access = Arc::new(Access::new(store.clone(), Yes));
        let commands = ProjectCommands::new(store.clone(), access, 30_000, Boxes.edition());
        let clock = Arc::new(Fixed(AtomicU64::new(ms)));
        let orderers = Orderers::new(store.clone(), Arc::new(commands), clock.clone(), 50);
        Self {
            store,
            orderers,
            clock,
            next: AtomicU64::new(first),
        }
    }

    /// A project, a team and a document, and nothing else.
    async fn new() -> Self {
        let store = Memory::new();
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
        let stack = Self::over(store, 1_000_000, 0);
        let args = json!({ "team": "t", "name": "Doc", "package": "Doc package" });
        stack.edit("model.add", args).await.unwrap();
        stack
    }

    /// The store the samples hold, every key as it was.
    async fn from_samples() -> Self {
        let store = Memory::new();
        let mut txn = store.begin().await.unwrap();
        for line in SAMPLES.lines() {
            let Line { k, v } = serde_json::from_str(line).unwrap();
            txn.put(Key::from_stored(k), v.into_bytes()).await.unwrap();
        }
        txn.commit().await.unwrap();
        Self::over(store, 2_000_000, 1_000)
    }

    async fn edit(&self, cmd: &str, args: Value) -> Result<u64, String> {
        let n = self.next.fetch_add(1, Ordering::SeqCst);
        self.clock.0.fetch_add(10, Ordering::SeqCst);
        let edit = Edit {
            person: i("anna"),
            client: i(&format!("c{n}")),
            counter: 1,
            base: 0,
            target: i(DOCUMENT),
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

    /// Every key the store holds, in order.
    async fn pairs(&self) -> Vec<Pair> {
        let mut snapshot = self.store.snapshot().await.unwrap();
        snapshot.scan(&Prefix::everything()).await.unwrap()
    }

    /// The current record of piece `id`: its hash and the element.
    async fn record(&self, id: &str) -> (String, Element) {
        let mut snapshot = self.store.snapshot().await.unwrap();
        let pointer = kit_store::Place::Piece {
            project: i("p"),
            document: i(DOCUMENT),
            piece: i(id),
        };
        let hash: String = read_row(&mut snapshot, &pointer.key())
            .await
            .unwrap()
            .unwrap();
        let record = kit_store::Place::Record {
            project: i("p"),
            hash: i(&hash),
        };
        let element = read_row(&mut snapshot, &record.key())
            .await
            .unwrap()
            .unwrap();
        (hash, element)
    }

    /// The log's chain, checked from its first entry.
    async fn verify(&self) {
        let mut snapshot = self.store.snapshot().await.unwrap();
        verify_log(&mut snapshot, &Scope::Project(i("p")))
            .await
            .unwrap();
    }
}

/// What a key names when it is a record: the hash its row is named by.
fn record_hash(key: &Key) -> Option<&str> {
    let prefix = kit_store::Place::Record {
        project: i("p"),
        hash: i("h"),
    }
    .key();
    let prefix = prefix.as_str().strip_suffix('h').unwrap().to_owned();
    key.as_str().strip_prefix(prefix.as_str())
}

/// Records the samples: run once, on the code before grid steps, and never over these.
#[tokio::test]
#[ignore = "only to record the samples, on the code before placements held grid steps"]
async fn record() {
    let stack = Stack::new().await;
    let partition = walls::default_type_args().unwrap().remove(0);
    let ty = partition["type"].clone();
    stack.edit("wall.type.create", partition).await.unwrap();
    let draw = json!({ "element": "W-1", "type": ty, "start": ["1000 mm", "2000 mm"],
                       "end": ["5000 mm", "2000 mm"], "level": 1, "height": "2700 mm" });
    stack.edit("wall.draw", draw).await.unwrap();
    let moved = json!({ "element": "W-1", "placement": { "x": 250, "y": -40, "z": 0 } });
    stack.edit("element.move", moved).await.unwrap();
    let desk = json!({ "element": "D-1", "family": DESK, "type": "d1500x750", "x": "2 m",
                       "y": "3 m", "level": 1 });
    stack.edit("family.place", desk).await.unwrap();
    let moved = json!({ "element": "D-1", "x": "2500 mm", "y": "-1250 mm" });
    stack.edit("family.move", moved).await.unwrap();
    stack.verify().await;
    let mut text = String::new();
    for (key, value) in stack.pairs().await {
        let line = Line {
            k: key.as_str().to_owned(),
            v: String::from_utf8(value).unwrap(),
        };
        text.push_str(&serde_json::to_string(&line).unwrap());
        text.push('\n');
    }
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/samples/placements-v1.jsonl"
    );
    std::fs::write(path, text).unwrap();
}

/// The samples load as they were recorded; every record in them is named by its bytes' hash and
/// writes back to the same bytes; its placement reads exactly, in whole millimetres; the log's
/// chain holds.
#[tokio::test]
async fn placements_stored_in_millimetres_read_and_hash_as_they_were() {
    let stack = Stack::from_samples().await;
    let pairs = stack.pairs().await;
    assert_eq!(pairs.len(), SAMPLES.lines().count(), "every key loaded");
    let mut records = 0;
    for (key, value) in &pairs {
        let Some(hash) = record_hash(key) else {
            continue;
        };
        assert_eq!(sha256_hex(value), hash, "{key}");
        let element: Element = serde_json::from_slice(value).unwrap();
        assert_eq!(
            to_row(&element).unwrap(),
            *value,
            "{key} writes back the same"
        );
        records += 1;
    }
    assert!(
        records >= 4,
        "the wall's and the desk's records, before and after each move"
    );
    let (_, wall) = stack.record("W-1").await;
    assert_eq!(
        serde_json::to_value(wall.placement).unwrap(),
        json!({ "x": 250, "y": -40, "z": 0 })
    );
    let (_, desk) = stack.record("D-1").await;
    assert_eq!(
        serde_json::to_value(desk.placement).unwrap(),
        json!({ "x": 2500, "y": -1250, "z": 0 })
    );
    stack.verify().await;
}

/// A desk of the samples moved to a point off the millimetre grid, as a snap finds one, is placed
/// there exactly and written in grid steps; a wall moved likewise; the chain holds after both;
/// every key the samples hold is as it was.
#[tokio::test]
async fn a_move_off_the_millimetre_grid_is_written_in_grid_steps_beside_the_old_records() {
    let stack = Stack::from_samples().await;
    let before = stack.pairs().await;
    let moved = json!({ "element": "D-1", "x": "2500.5 mm", "y": "-1250.00015625 mm" });
    stack.edit("family.move", moved).await.unwrap();
    let (hash, desk) = stack.record("D-1").await;
    assert_eq!(
        serde_json::to_value(desk.placement).unwrap(),
        json!({ "q0": [16_003_200, -8_000_001, 0] })
    );
    let moved = json!({ "element": "W-1", "placement": { "q0": [1_600_001, -256_000, 0] } });
    stack.edit("element.move", moved).await.unwrap();
    let (_, wall) = stack.record("W-1").await;
    assert_eq!(
        serde_json::to_value(wall.placement).unwrap(),
        json!({ "q0": [1_600_001, -256_000, 0] })
    );
    stack.verify().await;
    let after = stack.pairs().await;
    for (key, value) in &before {
        let kept = after.iter().find(|(k, _)| k == key);
        if record_hash(key).is_some() {
            assert_eq!(
                kept.map(|(_, v)| v),
                Some(value),
                "{key} is never rewritten"
            );
        }
    }
    let row = after
        .iter()
        .find(|(key, _)| record_hash(key) == Some(hash.as_str()))
        .map(|(_, value)| value)
        .unwrap();
    assert_eq!(sha256_hex(row), hash);
}
