//! One regeneration pass of a project at a time on one regenerator (piece A114).
//!
//! A server runs two passes over a project's log: its shape keeper's, after each entry
//! ([`Regenerator::catch_up_alone`], the server's `shapes`), and the one a page read runs to catch
//! up before it reads ([`Regenerator::caught_up`]: a view, a sheet, a plan, a package). Here one is
//! started and held at its commit, as a busy store keeps a commit waiting, and the other is then
//! driven as far as it can go without waiting: one poll. The test store answers at once, so a
//! pass that does not wait for the first runs to its end in that one poll. Before this piece it
//! did: it built the same entries again beside the first, and one of the two lost at the cursor
//! and began again. Now it waits for its turn, and then finds built what the first built.
//!
//! Nothing here waits on a clock: the hold is let go by the test, and each wait is on something
//! the test itself makes happen.

#![cfg(feature = "server")]
// The crate denies these outside tests (Cargo.toml); clippy.toml's allow-*-in-tests settings don't
// reach helpers outside `#[test]` functions, and a broken helper must stop the test loudly.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_model::element::{Element, Placement};
use construct_model::geometry::{Built, Edition, Geometry, GeometryError, Hosted, Recipe};
use construct_model::keys::{Place, list};
use construct_model::rows::{BuiltElement, BuiltResult, Model};
use construct_regen::regenerator::{Pass, Regenerator};
use construct_regen::stand_in::Boxes;
use kit_core::Id;
use kit_ops::{Change, Edit};
use kit_store::memory::{Memory, MemoryFiles};
use kit_store::{Key, Kv, Pair, Prefix, Reader, Scope, StoreError, Txn, read_row, to_row};
use kit_sync::{Applied, Clock, Commands, Context as Moment, Orderers, Outcome, Reply};
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::{Pin, pin};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

const PROJECT: &str = "p";
const DOCUMENT: &str = "doc";

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

/// The project's regeneration cursor.
fn cursor_key() -> Key {
    Place::Regenerated {
        project: i(PROJECT),
    }
    .key()
}

/// Drives `future` as far as it goes without waiting: one poll. The test store answers every call
/// at once, so only a wait that is not the store's (a pass's turn) leaves it pending.
fn once<F: Future>(future: Pin<&mut F>) -> Poll<F::Output> {
    future.poll(&mut Context::from_waker(Waker::noop()))
}

/// The stand-in, counting every shape it builds.
struct Counted(Arc<AtomicUsize>);

impl Geometry for Counted {
    fn edition(&self) -> Edition {
        Boxes.edition()
    }

    fn build(&self, recipe: &Recipe) -> Result<Built, GeometryError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Boxes.build(recipe)
    }

    fn build_hosting(&self, host: &Recipe, hosted: &[Hosted<'_>]) -> Result<Built, GeometryError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Boxes.build_hosting(host, hosted)
    }
}

/// A commit kept waiting: it says so on `held`, and lands when `go` is sent.
struct Hold {
    held: oneshot::Sender<()>,
    go: oneshot::Receiver<()>,
}

/// The test store, which once armed keeps the next commit that moves the project's cursor (a
/// regeneration step's) waiting until the test lets it go.
#[derive(Clone, Default)]
struct Held {
    store: Memory,
    armed: Arc<Mutex<Option<Hold>>>,
}

impl Held {
    /// Arms the hold: the answer says when the next step's commit is held, and the sender lets it
    /// land.
    fn hold_next(&self) -> (oneshot::Receiver<()>, oneshot::Sender<()>) {
        let (held, is_held) = oneshot::channel();
        let (let_go, go) = oneshot::channel();
        *self.armed.lock().unwrap() = Some(Hold { held, go });
        (is_held, let_go)
    }
}

struct HeldTxn {
    txn: <Memory as Kv>::Txn,
    armed: Arc<Mutex<Option<Hold>>>,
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
        if key.as_str() == cursor_key().as_str() {
            self.moves_cursor = true;
        }
        self.txn.put(key, value).await
    }

    async fn delete(&mut self, key: Key) -> Result<(), StoreError> {
        self.txn.delete(key).await
    }

    async fn commit(self) -> Result<(), StoreError> {
        let hold = if self.moves_cursor {
            self.armed.lock().unwrap().take()
        } else {
            None
        };
        if let Some(hold) = hold {
            hold.held.send(()).unwrap();
            hold.go.await.unwrap();
        }
        self.txn.commit().await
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
            armed: self.armed.clone(),
            moves_cursor: false,
        })
    }
}

/// The only commands here: `put` stores a record as it is (`{"record": ...}`), and `model`
/// makes the document on the stand-in's edition.
struct Puts;

impl Commands<Memory> for Puts {
    fn version(&self) -> u32 {
        1
    }

    fn permit(
        &self,
        _: &Scope,
        _: &Edit,
    ) -> impl Future<Output = Result<Result<(), String>, StoreError>> + Send {
        std::future::ready(Ok(Ok(())))
    }

    async fn apply(
        &self,
        txn: &mut <Memory as Kv>::Txn,
        _: &Moment<'_>,
        edit: &Edit,
    ) -> Result<Outcome, StoreError> {
        if edit.cmd == "model" {
            let place = Place::Model {
                project: i(PROJECT),
                model: edit.target.clone(),
            };
            let model = Model {
                id: edit.target.clone(),
                name: "Doc".to_owned(),
                team: i("t"),
                package: "Doc package".to_owned(),
                edition: Boxes.edition(),
            };
            txn.put(place.key(), to_row(&model)?).await?;
            return Ok(Ok(Applied::default()));
        }
        let record: Element = serde_json::from_value(edit.args["record"].clone()).unwrap();
        let bytes = to_row(&record)?;
        let hash = i(&kit_ops::sha256_hex(&bytes));
        let place = kit_store::Place::Record {
            project: i(PROJECT),
            hash: hash.clone(),
        };
        txn.put(place.key(), bytes).await?;
        let pointer = kit_store::Place::Piece {
            project: i(PROJECT),
            document: edit.target.clone(),
            piece: record.id.clone(),
        };
        let before: Option<String> = read_row(txn, &pointer.key()).await?;
        txn.put(pointer.key(), to_row(&hash.as_str())?).await?;
        Ok(Ok(Applied {
            changes: vec![Change {
                piece: record.id,
                before: before.map(|h| i(&h)),
                after: Some(hash),
            }],
            ..Applied::default()
        }))
    }
}

/// The orderer's time, fixed.
struct Fixed;

impl Clock for Fixed {
    fn now_ms(&self) -> u64 {
        1_000_000
    }
}

/// A log with two walls regenerated and a third not yet, and one regenerator that the keeper's
/// pass and a read share, as a server's do.
struct Stack {
    store: Held,
    files: MemoryFiles,
    orderers: Orderers<Memory, Puts>,
    regen: Arc<Regenerator<Held, MemoryFiles>>,
    builds: Arc<AtomicUsize>,
    next: AtomicU64,
}

impl Stack {
    async fn new() -> Self {
        let store = Held::default();
        let files = MemoryFiles::default();
        let orderers = Orderers::new(store.store.clone(), Arc::new(Puts), Arc::new(Fixed), 50);
        let builds = Arc::new(AtomicUsize::new(0));
        let regen = Regenerator::new(
            store.clone(),
            files.clone(),
            Arc::new(Counted(builds.clone())),
        );
        let stack = Self {
            store,
            files,
            orderers,
            regen: Arc::new(regen),
            builds,
            next: AtomicU64::new(0),
        };
        stack.run("model", json!({})).await;
        stack.put(&wall("W-1", 3000)).await;
        stack.put(&wall("W-2", 4000)).await;
        stack.regen.catch_up(&i(PROJECT)).await.unwrap();
        stack.put(&wall("W-3", 5000)).await;
        stack
    }

    async fn run(&self, cmd: &str, args: Json) {
        let n = self.next.fetch_add(1, Ordering::SeqCst);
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
        let reply = self
            .orderers
            .run(&Scope::Project(i(PROJECT)), edit)
            .await
            .unwrap();
        assert!(matches!(reply, Reply::Ack { .. }), "{reply:?}");
    }

    async fn put(&self, record: &Element) {
        self.run("put", json!({ "record": record })).await;
    }

    /// How many shapes the shared regenerator has built.
    fn built(&self) -> usize {
        self.builds.load(Ordering::SeqCst)
    }

    /// Where regeneration stands now, read without regenerating anything.
    async fn cursor(&self) -> u64 {
        let mut snapshot = self.store.store.snapshot().await.unwrap();
        read_row(&mut snapshot, &cursor_key())
            .await
            .unwrap()
            .unwrap_or(0)
    }

    /// Another server's regenerator, on the same store without the hold.
    fn other(&self) -> Regenerator<Memory, MemoryFiles> {
        Regenerator::new(
            self.store.store.clone(),
            self.files.clone(),
            Arc::new(Boxes),
        )
    }

    /// Every derived row of the project and its cursor.
    async fn derived(&self) -> BTreeMap<String, Vec<u8>> {
        let mut snapshot = self.store.store.snapshot().await.unwrap();
        let mut rows = BTreeMap::new();
        for table in list::derived(&i(PROJECT)) {
            for (key, value) in snapshot.scan(&table).await.unwrap() {
                rows.insert(key.as_str().to_owned(), value);
            }
        }
        let at = snapshot
            .get(&cursor_key())
            .await
            .unwrap()
            .unwrap_or_default();
        rows.insert(cursor_key().as_str().to_owned(), at);
        rows
    }

    /// What the two passes left is what a rebuild alone makes, and `verify` finds it right.
    async fn settled(&self) {
        let left = self.derived().await;
        self.other().rebuild(&i(PROJECT)).await.unwrap();
        assert_eq!(left, self.derived().await, "the rows a rebuild alone makes");
        assert_eq!(self.other().verify(&i(PROJECT)).await, Ok(3));
    }

    /// Starts the shape keeper's pass, as the server's keeper does after an entry, and waits
    /// until it has built what it found and its commit is held.
    async fn keeper_held(&self) -> (JoinHandle<Pass>, oneshot::Sender<()>) {
        let (held, go) = self.store.hold_next();
        let regen = self.regen.clone();
        let keeper = tokio::spawn(async move { regen.catch_up_alone(&i(PROJECT)).await.unwrap() });
        held.await.unwrap();
        (keeper, go)
    }
}

fn wall(id: &str, length: i64) -> Element {
    let mut args = BTreeMap::new();
    args.insert("length".to_owned(), json!(length));
    args.insert("thickness".to_owned(), json!(200));
    args.insert("height".to_owned(), json!(2700));
    Element {
        id: i(id),
        document: i(DOCUMENT),
        kind: "wall".to_owned(),
        name: id.to_owned(),
        level: 0,
        placement: Placement {
            x: length,
            y: 0,
            z: 0,
        },
        recipe: Recipe::construct("wall.straight", args),
        props: BTreeMap::new(),
        references: Vec::new(),
    }
}

/// The body `element` is built to in `reader`, from its built row.
async fn body_in<R: Reader>(reader: &mut R, element: &str) -> Id {
    let place = Place::Built {
        project: i(PROJECT),
        document: i(DOCUMENT),
        element: i(element),
    };
    let row: BuiltElement = read_row(reader, &place.key()).await.unwrap().unwrap();
    let BuiltResult::Shape { body, .. } = row.result else {
        panic!("{element} builds");
    };
    i(body.as_str())
}

/// The keeper's pass is building when a page read comes to catch up: the read waits for the pass,
/// builds nothing again, and reads what the pass built.
#[tokio::test(flavor = "multi_thread")]
async fn a_read_waits_for_the_keepers_pass_and_builds_nothing_again() {
    let stack = Stack::new().await;
    let from = stack.cursor().await;
    let before = stack.built();
    let (keeper, go) = stack.keeper_held().await;
    assert_eq!(stack.built(), before + 1, "the keeper's pass built W-3");

    let project = i(PROJECT);
    let mut read = pin!(stack.regen.caught_up(&project));
    let first = once(read.as_mut());
    assert_eq!(
        stack.built(),
        before + 1,
        "the read built W-3 again beside the keeper's pass"
    );
    assert!(
        first.is_pending(),
        "the read caught up beside the keeper's pass"
    );

    go.send(()).unwrap();
    let pass = keeper.await.unwrap();
    assert!(!pass.overtaken, "nothing came inside the keeper's pass");
    assert_eq!(pass.from, Some(from));
    assert_eq!(pass.through, stack.cursor().await);
    let mut seen = read.await.unwrap();
    assert_eq!(
        read_row::<u64, _>(&mut seen, &cursor_key()).await.unwrap(),
        Some(pass.through),
        "the read sees the log regenerated to where the keeper's pass took it"
    );
    assert_eq!(
        body_in(&mut seen, "W-3").await,
        pass.bodies[&i(DOCUMENT)][&i("W-3")],
        "the read sees the body the keeper's pass built"
    );
    assert_eq!(stack.built(), before + 1, "W-3 was built once");
    stack.settled().await;
}

/// A page read is catching up when the keeper's pass starts: the keeper's pass waits for it,
/// begins where it ended and finds nothing left to build, so its checkpoint names nothing the
/// read built and nothing is built twice.
#[tokio::test(flavor = "multi_thread")]
async fn the_keepers_pass_waits_for_a_read_and_begins_where_it_ended() {
    let stack = Stack::new().await;
    let from = stack.cursor().await;
    let before = stack.built();
    let (held, go) = stack.store.hold_next();
    let regen = stack.regen.clone();
    let read = tokio::spawn(async move { regen.caught_up(&i(PROJECT)).await.map(|_| ()) });
    held.await.unwrap();
    assert_eq!(stack.built(), before + 1, "the read's pass built W-3");

    let project = i(PROJECT);
    let mut keeper = pin!(stack.regen.catch_up_alone(&project));
    let first = once(keeper.as_mut());
    assert_eq!(
        stack.built(),
        before + 1,
        "the keeper's pass built W-3 again beside the read's"
    );
    assert!(
        first.is_pending(),
        "the keeper's pass ran beside the read's"
    );

    go.send(()).unwrap();
    read.await.unwrap().unwrap();
    let pass = keeper.await.unwrap();
    let to = stack.cursor().await;
    assert!(to > from);
    assert_eq!(
        (pass.from, pass.through, pass.overtaken),
        (Some(to), to, false)
    );
    assert!(pass.bodies.is_empty(), "the keeper's pass built nothing");
    assert_eq!(stack.built(), before + 1, "W-3 was built once");
    stack.settled().await;
}

/// A rebuild on the same regenerator takes its turn too: it waits for the running pass rather
/// than clearing the rows under it, and then makes them all again.
#[tokio::test(flavor = "multi_thread")]
async fn a_rebuild_waits_for_the_running_pass() {
    let stack = Stack::new().await;
    let (keeper, go) = stack.keeper_held().await;
    let project = i(PROJECT);
    let mut rebuild = pin!(stack.regen.rebuild(&project));
    assert!(
        once(rebuild.as_mut()).is_pending(),
        "the rebuild cleared the rows under the keeper's pass"
    );
    go.send(()).unwrap();
    let pass = keeper.await.unwrap();
    assert!(!pass.overtaken, "nothing came inside the keeper's pass");
    let rebuilt = rebuild.await.unwrap();
    assert_eq!(rebuilt.through, pass.through);
    stack.settled().await;
}

/// A pass of one project never waits for another project's.
#[tokio::test(flavor = "multi_thread")]
async fn a_pass_of_another_project_does_not_wait() {
    let stack = Stack::new().await;
    let (keeper, go) = stack.keeper_held().await;
    let q = i("q");
    let mut other = pin!(stack.regen.catch_up(&q));
    assert!(
        matches!(once(other.as_mut()), Poll::Ready(Ok(_))),
        "a pass of another project waited for this one's"
    );
    go.send(()).unwrap();
    keeper.await.unwrap();
    stack.settled().await;
}
