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
//! A pass is bounded too: a store that keeps refusing its commits ends it after the regenerator's
//! tries, and edits that keep coming end it at the head it first found; what must know the log is
//! regenerated (`rebuild`, `catch_up_to_head`) passes again until it is, or says where it stopped.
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
use construct_regen::regenerator::{CATCH_UP_TRIES, Pass, Regenerator};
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
/// regeneration step's) waiting until the test lets it go, and can refuse a number of such commits
/// as a store does when another writer won the cursor.
#[derive(Clone, Default)]
struct Held {
    store: Memory,
    armed: Arc<Mutex<Option<Hold>>>,
    /// How many more commits that move the cursor are refused with a conflict.
    refusals: Arc<AtomicUsize>,
    /// How many commits that move the cursor have been tried since `refuse_next`.
    tried: Arc<AtomicUsize>,
}

impl Held {
    /// Refuses the next `count` commits that move the cursor, and starts counting them.
    fn refuse_next(&self, count: usize) {
        self.tried.store(0, Ordering::SeqCst);
        self.refusals.store(count, Ordering::SeqCst);
    }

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
    refusals: Arc<AtomicUsize>,
    tried: Arc<AtomicUsize>,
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
        if self.moves_cursor {
            self.tried.fetch_add(1, Ordering::SeqCst);
            let refused = self
                .refusals
                .try_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                    left.checked_sub(1)
                });
            if refused.is_ok() {
                self.txn.rollback().await?;
                return Err(StoreError::Conflict);
            }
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
            refusals: self.refusals.clone(),
            tried: self.tried.clone(),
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

    /// How long the project's log is now.
    async fn head(&self) -> u64 {
        let mut snapshot = self.store.store.snapshot().await.unwrap();
        read_row(&mut snapshot, &Scope::Project(i(PROJECT)).head())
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
        self.settled_of(3).await;
    }

    /// As `settled`, for a project of `walls` walls.
    async fn settled_of(&self, walls: usize) {
        let left = self.derived().await;
        self.other().rebuild(&i(PROJECT)).await.unwrap();
        assert_eq!(left, self.derived().await, "the rows a rebuild alone makes");
        assert_eq!(self.other().verify(&i(PROJECT)).await, Ok(walls));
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
    let again = rebuild.await.unwrap();
    assert_eq!(again.through, pass.through);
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

/// Another server keeps winning the cursor, so every step of the pass is refused: the pass gives
/// up after the regenerator's tries, marked as overtaken so a caller asks again, and gives its
/// turn back (the next pass of the project takes it at once). The store refuses far more commits
/// than the tries, so a pass with no bound would land its step after them and the count would
/// show it, rather than the test never ending.
#[tokio::test(flavor = "multi_thread")]
async fn a_pass_the_store_keeps_refusing_gives_up_and_gives_its_turn_back() {
    let stack = Stack::new().await;
    let from = stack.cursor().await;
    stack.store.refuse_next(4 * CATCH_UP_TRIES);
    let project = i(PROJECT);

    let pass = stack.regen.catch_up(&project).await.unwrap();
    assert_eq!(
        stack.store.tried.load(Ordering::SeqCst),
        CATCH_UP_TRIES,
        "the pass kept trying after its tries"
    );
    assert!(pass.overtaken, "a pass that gave up says it was overtaken");
    assert_eq!(stack.cursor().await, from, "nothing landed");

    let mut next = pin!(stack.regen.catch_up_alone(&project));
    assert!(
        matches!(once(next.as_mut()), Poll::Ready(Ok(_))),
        "the pass that gave up kept the project's turn"
    );
    assert_eq!(stack.store.tried.load(Ordering::SeqCst), 2 * CATCH_UP_TRIES);
}

/// A page read whose passes keep being refused gives up after its own tries, as it did before the
/// passes took turns, with the error it always gave, and the project is free for the next read.
#[tokio::test(flavor = "multi_thread")]
async fn a_read_gives_up_after_its_tries_when_the_store_keeps_refusing() {
    let stack = Stack::new().await;
    stack.store.refuse_next(2 * CATCH_UP_TRIES * CATCH_UP_TRIES);
    let project = i(PROJECT);
    let read = stack.regen.caught_up(&project).await;
    assert!(
        matches!(read, Err(StoreError::Unavailable(_))),
        "a read the store kept refusing: {:?}",
        read.map(|_| ())
    );
    assert_eq!(
        stack.store.tried.load(Ordering::SeqCst),
        CATCH_UP_TRIES * CATCH_UP_TRIES
    );
    stack.store.refuse_next(0);
    assert!(stack.regen.caught_up(&project).await.is_ok());
}

/// Edits arrive faster than the pass finishes: the log is longer by more than a step each time the
/// pass looks. The pass ends at the first step that reaches the head it first found, the entries
/// added since wait for the next pass, and the turn is given back.
#[tokio::test(flavor = "multi_thread")]
async fn a_pass_ends_at_the_head_it_found_when_edits_keep_coming() {
    let stack = Stack::new().await;
    for n in 0..300 {
        stack.put(&wall(&format!("X-{n}"), 3000 + n)).await;
    }
    let first_head = stack.head().await;
    let (keeper, go) = stack.keeper_held().await;
    for n in 0..600 {
        stack.put(&wall(&format!("Y-{n}"), 3000 + n)).await;
    }
    let later_head = stack.head().await;
    go.send(()).unwrap();
    let pass = keeper.await.unwrap();
    assert!(
        pass.through >= first_head && pass.through < later_head,
        "the pass ran through {} of {later_head} (it began with {first_head})",
        pass.through
    );
    assert_eq!(stack.cursor().await, pass.through);
    assert!(!pass.overtaken);

    let project = i(PROJECT);
    let next = stack.regen.catch_up(&project).await.unwrap();
    assert_eq!(next.through, later_head, "the next pass takes the rest");
    stack.settled_of(903).await;
}

/// A rebuild never returns success short of the head: the store refuses the tries' worth of
/// commits of its first pass, which ends short, and the rebuild passes again until the log is
/// regenerated. The rows are then what a rebuild alone makes.
#[tokio::test(flavor = "multi_thread")]
async fn a_rebuild_goes_on_past_a_pass_that_ends_short() {
    let stack = Stack::new().await;
    stack.store.refuse_next(CATCH_UP_TRIES);
    let project = i(PROJECT);
    let pass = stack.regen.rebuild(&project).await.unwrap();
    assert_eq!(
        stack.store.tried.load(Ordering::SeqCst),
        CATCH_UP_TRIES + 1,
        "the refused tries of the first pass, then the commit that landed"
    );
    assert_eq!(pass.through, stack.head().await);
    assert_eq!(pass.through, stack.cursor().await);
    assert_eq!(pass.from, Some(0), "the rebuild began from nothing");
    stack.settled().await;
}

/// A rebuild the store keeps refusing says where it stopped, and the next one works.
#[tokio::test(flavor = "multi_thread")]
async fn a_rebuild_the_store_keeps_refusing_fails_saying_where_it_stopped() {
    let stack = Stack::new().await;
    stack.store.refuse_next(2 * CATCH_UP_TRIES * CATCH_UP_TRIES);
    let project = i(PROJECT);
    let head = stack.head().await;
    let Err(StoreError::Unavailable(said)) = stack.regen.rebuild(&project).await else {
        panic!("a rebuild the store kept refusing came back as a success");
    };
    assert!(said.contains(&format!("stopped at 0 of {head}")), "{said}");
    assert_eq!(
        stack.store.tried.load(Ordering::SeqCst),
        CATCH_UP_TRIES * CATCH_UP_TRIES
    );
    stack.store.refuse_next(0);
    stack.regen.rebuild(&project).await.unwrap();
    stack.settled().await;
}

/// `catch_up_to_head`, what the seed and the operators' tools call, goes on past a pass that ends
/// short, and fails saying where it stopped when the store keeps refusing.
#[tokio::test(flavor = "multi_thread")]
async fn catch_up_to_head_goes_on_or_says_where_it_stopped() {
    let stack = Stack::new().await;
    let project = i(PROJECT);
    stack.store.refuse_next(CATCH_UP_TRIES);
    let pass = stack.regen.catch_up_to_head(&project).await.unwrap();
    assert_eq!(pass.through, stack.head().await);
    assert_eq!(pass.through, stack.cursor().await);

    stack.put(&wall("W-4", 6000)).await;
    let (from, head) = (stack.cursor().await, stack.head().await);
    stack.store.refuse_next(2 * CATCH_UP_TRIES * CATCH_UP_TRIES);
    let Err(StoreError::Unavailable(said)) = stack.regen.catch_up_to_head(&project).await else {
        panic!("a catch-up the store kept refusing came back as a success");
    };
    assert!(
        said.contains(&format!("stopped at {from} of {head}")),
        "{said}"
    );
}

/// Edits arriving during a rebuild are not chased: it succeeds when the cursor reaches the head
/// as it stood when the rebuild's passes began, and what came later waits for the next pass.
#[tokio::test(flavor = "multi_thread")]
async fn a_rebuild_succeeds_at_the_head_it_began_with_when_edits_keep_coming() {
    let stack = Stack::new().await;
    let target = stack.head().await;
    let (held, go) = stack.store.hold_next();
    let regen = stack.regen.clone();
    let rebuild = tokio::spawn(async move { regen.rebuild(&i(PROJECT)).await });
    held.await.unwrap();
    stack.put(&wall("W-late", 7000)).await;
    assert!(stack.head().await > target);
    go.send(()).unwrap();
    let pass = rebuild.await.unwrap().unwrap();
    assert_eq!(
        pass.through, target,
        "the rebuild chased the edit made during it"
    );
    assert_eq!(stack.cursor().await, target);
    let rest = stack.regen.catch_up(&i(PROJECT)).await.unwrap();
    assert_eq!(
        rest.through,
        stack.head().await,
        "the next pass takes the rest"
    );
}

/// The same for `catch_up_to_head`.
#[tokio::test(flavor = "multi_thread")]
async fn catch_up_to_head_succeeds_at_the_head_it_began_with_when_edits_keep_coming() {
    let stack = Stack::new().await;
    let target = stack.head().await;
    let (held, go) = stack.store.hold_next();
    let regen = stack.regen.clone();
    let catching = tokio::spawn(async move { regen.catch_up_to_head(&i(PROJECT)).await });
    held.await.unwrap();
    stack.put(&wall("W-late", 7000)).await;
    go.send(()).unwrap();
    let pass = catching.await.unwrap().unwrap();
    assert_eq!(pass.through, target, "it chased the edit made during it");
    assert_eq!(stack.cursor().await, target);
}
