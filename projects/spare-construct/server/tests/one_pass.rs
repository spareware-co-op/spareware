//! The server's shape keeper and a page read regenerating one project at once (piece A114).
//!
//! After an edit the keeper's pass over it is held at its commit, as a busy store keeps a commit
//! waiting, and a page read (a view) is then driven as far as it can go without waiting: one poll.
//! The test store answers at once, so a read that does not wait for the keeper runs a pass of its
//! own to the end of the log in that one poll and lands it beside the keeper's, building the edit
//! again. The keeper and the read share the server's one regenerator, which runs one pass of a
//! project at a time: the read waits, and reads what the keeper's pass built.
//!
//! Nothing here waits on a clock but the guard on the keeper's pass coming at all.

// The server denies these outside tests (Cargo.toml). Tests may use them, as the geometry kernel's
// do: clippy.toml's allow-*-in-tests settings don't reach helpers outside `#[test]` functions, and
// a broken helper must stop the test loudly.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "tests; the rules are for the server's own code"
)]

mod support;

use construct_model::keys::Place;
use kit_core::Id;
use kit_store::memory::{Memory, MemoryFiles};
use kit_store::{Key, Kv, Pair, Prefix, Reader, StoreError, Txn};
use serde_json::json;
use spare_server::seed::seed;
use std::future::Future;
use std::pin::{Pin, pin};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use std::time::Duration;
use tokio::sync::oneshot;

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

/// Drives `future` as far as it goes without waiting: one poll. The test store answers every call
/// at once, so only a wait that is not the store's (a pass's turn) leaves it pending.
fn once<F: Future>(future: Pin<&mut F>) -> Poll<F::Output> {
    future.poll(&mut Context::from_waker(Waker::noop()))
}

/// A commit kept waiting: it says so on `held`, and lands when `go` is sent.
struct Hold {
    held: oneshot::Sender<()>,
    go: oneshot::Receiver<()>,
}

/// The test store, counting the regeneration steps that land for one project (each moves its
/// cursor), and once armed keeping the next of them waiting until the test lets it go.
#[derive(Clone)]
struct Held {
    store: Memory,
    cursor: Key,
    armed: Arc<Mutex<Option<Hold>>>,
    landed: Arc<AtomicUsize>,
}

impl Held {
    fn new(project: &Id) -> Self {
        Self {
            store: Memory::new(),
            cursor: Place::Regenerated {
                project: project.clone(),
            }
            .key(),
            armed: Arc::default(),
            landed: Arc::default(),
        }
    }

    /// Arms the hold: the answer says when the project's next step is held, and the sender lets
    /// it land.
    fn hold_next(&self) -> (oneshot::Receiver<()>, oneshot::Sender<()>) {
        let (held, is_held) = oneshot::channel();
        let (let_go, go) = oneshot::channel();
        *self.armed.lock().unwrap() = Some(Hold { held, go });
        (is_held, let_go)
    }

    /// How many of the project's regeneration steps have landed.
    fn landed(&self) -> usize {
        self.landed.load(Ordering::SeqCst)
    }
}

struct HeldTxn {
    txn: <Memory as Kv>::Txn,
    store: Held,
    moves_cursor: bool,
}

impl Reader for HeldTxn {
    async fn get(&mut self, key: &Key) -> Result<Option<Vec<u8>>, StoreError> {
        self.txn.get(key).await
    }

    async fn scan(&mut self, prefix: &Prefix) -> Result<Vec<Pair>, StoreError> {
        self.txn.scan(prefix).await
    }

    async fn scan_between(&mut self, from: &Key, to: &Key) -> Result<Vec<Pair>, StoreError> {
        self.txn.scan_between(from, to).await
    }
}

impl Txn for HeldTxn {
    async fn put(&mut self, key: Key, value: Vec<u8>) -> Result<(), StoreError> {
        if key.as_str() == self.store.cursor.as_str() {
            self.moves_cursor = true;
        }
        self.txn.put(key, value).await
    }

    async fn delete(&mut self, key: Key) -> Result<(), StoreError> {
        self.txn.delete(key).await
    }

    async fn commit(self) -> Result<(), StoreError> {
        if !self.moves_cursor {
            return self.txn.commit().await;
        }
        let hold = self.store.armed.lock().unwrap().take();
        if let Some(hold) = hold {
            hold.held.send(()).unwrap();
            hold.go.await.unwrap();
        }
        let landed = self.txn.commit().await;
        if landed.is_ok() {
            self.store.landed.fetch_add(1, Ordering::SeqCst);
        }
        landed
    }

    async fn rollback(self) -> Result<(), StoreError> {
        self.txn.rollback().await
    }
}

impl Kv for Held {
    type Snapshot = <Memory as Kv>::Snapshot;
    type Txn = HeldTxn;

    async fn snapshot(&self) -> Result<Self::Snapshot, StoreError> {
        self.store.snapshot().await
    }

    async fn begin(&self) -> Result<HeldTxn, StoreError> {
        Ok(HeldTxn {
            txn: self.store.begin().await?,
            store: self.clone(),
            moves_cursor: false,
        })
    }
}

/// A door moved while the keeper keeps the project's shapes: a view read made while the keeper's
/// pass over the move is held waits for that pass, lands no pass of its own beside it, and shows
/// what a read made afterwards shows.
#[tokio::test(flavor = "multi_thread")]
async fn a_view_read_waits_for_the_keepers_pass_and_shows_what_it_built() {
    let (anna, project, model, view) = (i("anna"), i("example-1"), i("arch-model"), i("VP-1"));
    let store = Held::new(&project);
    let files = MemoryFiles::default();
    let service = support::build(&store, &files, construct_regen::geometry());
    seed(&store, &service).await.unwrap();
    service.regenerate(&project).await.unwrap();

    // Held from here: the first step of the project to land after this is the keeper's (nothing
    // else regenerates it), and the move comes after it, so no step that lands before the hold
    // is let go has regenerated the move.
    let (held, go) = store.hold_next();
    let before = store.landed();
    let args = json!({ "element": "D-101", "placement": { "x": 3000, "y": 100, "z": 0 } });
    service
        .edit(&anna, &project, &model, "element.move", args)
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(120), held)
        .await
        .expect("the keeper took the move up")
        .unwrap();

    let mut read = pin!(service.view(&anna, &project, &model, &view));
    let first = once(read.as_mut());
    assert_eq!(
        store.landed(),
        before,
        "the read landed a pass of its own beside the keeper's"
    );
    assert!(
        first.is_pending(),
        "the read caught up beside the keeper's pass"
    );

    go.send(()).unwrap();
    let seen = read.await.unwrap();
    let again = service.view(&anna, &project, &model, &view).await.unwrap();
    assert_eq!(
        seen, again,
        "the read shows what a read made afterwards shows"
    );
}
