//! TiKV keeps the promises `kit-store` asks of a store: the one suite every store runs on itself
//! (`kit_store::promises`), here on the real thing, plus what only the real thing can show. They
//! need a running TiKV at STACK_PD, and each uses a project of its own, so they leave the rest
//! alone. The file store's promises run on a folder, and need nothing running.

use kit_core::Id;
use kit_store::key::list;
use kit_store::promises::{delete_rows, put_rows};
use kit_store::{Kv, Reader, Scope, StoreError, Txn};
use kit_store_tikv::{Files, Tikv};
use std::time::Duration;

async fn tikv() -> Tikv {
    let pd = std::env::var("STACK_PD").unwrap_or_else(|_| "127.0.0.1:2379".to_owned());
    let endpoints: Vec<String> = pd.split(',').map(str::to_owned).collect();
    Tikv::connect(&endpoints)
        .await
        .expect("TiKV should be running")
}

/// A scope no earlier run has used.
fn fresh(name: &str) -> Scope {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    Scope::Project(Id::parse(&format!("promise-{name}-{}", now.as_nanos())).unwrap())
}

kit_store::store_promises!(
    #[ignore = "needs a running TiKV"]
    store: (tikv().await, ()),
    fresh: fresh,
);

/// A folder of its own, as the file store's address names it, and the folder, which is removed
/// when the test ends.
fn folder() -> (Files, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let address = url::Url::from_directory_path(dir.path()).unwrap();
    (Files::open(address.as_str()).unwrap(), dir)
}

kit_store::file_promises!(files: folder());

/// A writer that dies between the two phases of its commit leaves its locks behind until their
/// time to live runs out: three seconds in tikv-client for a small transaction. A read that meets
/// one waits for that and reads past it. Issue #762: a server killed mid-commit left its locks on
/// a project's `head`, and the next page read gave up after tikv-client's default 1.5 s.
#[tokio::test]
#[ignore = "needs a running TiKV"]
async fn a_read_waits_out_the_locks_of_a_writer_that_died() {
    let store = tikv().await;
    let scope = fresh("dead-writer");
    let scenario = fail::FailScenario::setup();
    // Stops each commit after its locks are written, as killing the writer there would, and
    // stops the rollback a failed commit is given, which a dead writer never sends.
    fail::cfg("after-prewrite", "return").unwrap();
    fail::cfg("before-rollback", "return").unwrap();
    let mut txn = store.begin().await.unwrap();
    txn.put(scope.head(), b"1".to_vec()).await.unwrap();
    txn.put(scope.log(1), b"a".to_vec()).await.unwrap();
    let died = txn.commit().await;
    fail::remove("after-prewrite");
    fail::remove("before-rollback");
    assert!(died.is_err(), "the commit should stop after its prewrite");

    let mut snapshot = store.snapshot().await.unwrap();
    assert_eq!(snapshot.get(&scope.head()).await, Ok(None));
    assert_eq!(snapshot.scan(&list::log(&scope)).await, Ok(vec![]));
    scenario.teardown();
}

/// Leaves `log(1)` locked by a writer whose primary, `head`, holds no lock of that writer: the
/// state two writers of the same keys put each other in when their prewrite batches cross (each
/// holds a lock the other's other batch needs, and one holds the primary both name), and the
/// state a writer killed between its batches leaves. It is made here as the conflict test above
/// makes it, with the loser stopped before the rollback its failed commit is given, so the lock
/// stays until its time to live, three seconds, runs out.
async fn strand_a_lock_with_no_primary(store: &Tikv, scope: &Scope) {
    let mut loser = store.begin().await.unwrap();
    loser
        .put(scope.head(), vec![b'x'; 20 * 1024])
        .await
        .unwrap();
    loser.put(scope.log(1), b"a".to_vec()).await.unwrap();
    let mut winner = store.begin().await.unwrap();
    winner.put(scope.head(), b"1".to_vec()).await.unwrap();
    winner.commit().await.unwrap();
    fail::cfg("before-rollback", "return").unwrap();
    let lost = loser.commit().await;
    fail::remove("before-rollback");
    assert_eq!(lost, Err(StoreError::Conflict));
}

/// A read that meets a lock whose primary holds no lock of its writer waits until the lock can
/// be cleared, and reads past it. `tikv-client` asks after such a primary for 1.5 s and then
/// gives the read up with `TxnNotFound`, half the lock's three seconds, so a page's read that met
/// one failed: "Something went wrong."
#[tokio::test]
#[ignore = "needs a running TiKV"]
async fn a_read_waits_out_a_lock_whose_primary_holds_none() {
    let store = tikv().await;
    let scope = fresh("no-primary-read");
    let scenario = fail::FailScenario::setup();
    strand_a_lock_with_no_primary(&store, &scope).await;

    let mut snapshot = store.snapshot().await.unwrap();
    assert_eq!(snapshot.get(&scope.log(1)).await, Ok(None));
    assert_eq!(snapshot.scan(&list::log(&scope)).await, Ok(vec![]));
    let mut txn = store.begin().await.unwrap();
    assert_eq!(txn.get(&scope.log(1)).await, Ok(None));
    txn.rollback().await.unwrap();
    scenario.teardown();
}

/// A commit that meets such a lock, on a key it writes, while it holds the primary that lock
/// names, is told another writer got there first, and lands when it is run again, as every
/// caller runs a conflict again. This is what two passes of one project's regeneration met when
/// their batches crossed: both write the same rows and name the same first row as their primary,
/// and the one that held it failed with `TxnNotFound`, which reached a person as a failed read.
#[tokio::test]
#[ignore = "needs a running TiKV"]
async fn a_commit_that_meets_a_lock_naming_its_own_primary_is_a_conflict() {
    let store = tikv().await;
    let scope = fresh("no-primary-commit");
    let scenario = fail::FailScenario::setup();
    strand_a_lock_with_no_primary(&store, &scope).await;

    let mut outcomes = Vec::new();
    for _ in 0..10 {
        let mut txn = store.begin().await.unwrap();
        txn.put(scope.head(), vec![b'y'; 20 * 1024]).await.unwrap();
        txn.put(scope.log(1), b"b".to_vec()).await.unwrap();
        let outcome = txn.commit().await;
        let landed = outcome.is_ok();
        outcomes.push(outcome);
        if landed {
            break;
        }
    }
    let (landed, earlier) = outcomes.split_last().unwrap();
    assert_eq!(landed, &Ok(()), "every try: {outcomes:?}");
    assert!(
        earlier.iter().all(|e| e == &Err(StoreError::Conflict)),
        "every try: {outcomes:?}"
    );
    let mut snapshot = store.snapshot().await.unwrap();
    assert_eq!(snapshot.get(&scope.log(1)).await, Ok(Some(b"b".to_vec())));
    scenario.teardown();
}

/// A writer still alive when `tikv-client`'s own 1.5 s wait for its lock runs out: a commit that
/// meets the lock is told another writer got there first and lands when it is run again, and a
/// read in a transaction waits the lock out. The other of two crossed writers meets this: the
/// first holds the primary both name, alive, while its other batch waits, and on GitHub's slower
/// runner that commit failed with "Failed to resolve lock", as a read there would have.
///
/// Made on purpose, not waited for: the holder writes 1 MiB, so its lock lives 6 s, and stops
/// for 4 s once its locks are written; the commit and the read start the moment they are.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs a running TiKV"]
async fn a_live_lock_past_the_wait_is_a_conflict_to_a_commit_and_waited_out_by_a_read() {
    let store = tikv().await;
    let scope = fresh("live-lock");
    let scenario = fail::FailScenario::setup();
    let (locked, written) = tokio::sync::oneshot::channel::<()>();
    let locked = std::sync::Mutex::new(Some(locked));
    fail::cfg_callback("after-prewrite", move || {
        if let Some(locked) = locked.lock().unwrap().take() {
            let _ = locked.send(());
            std::thread::sleep(Duration::from_secs(4));
        }
    })
    .unwrap();
    let mut holder = store.begin().await.unwrap();
    holder
        .put(scope.head(), vec![b'h'; 1024 * 1024])
        .await
        .unwrap();
    let runtime = tokio::runtime::Handle::current();
    let holder = tokio::task::spawn_blocking(move || runtime.block_on(holder.commit()));
    written.await.unwrap();

    let reader = {
        let (store, key) = (store.clone(), scope.head());
        tokio::spawn(async move {
            let mut txn = store.begin().await.unwrap();
            let read = txn.get(&key).await;
            txn.rollback().await.unwrap();
            read
        })
    };
    let mut outcomes = Vec::new();
    for _ in 0..10 {
        let mut txn = store.begin().await.unwrap();
        txn.put(scope.head(), b"w".to_vec()).await.unwrap();
        let outcome = txn.commit().await;
        let landed = outcome.is_ok();
        outcomes.push(outcome);
        if landed {
            break;
        }
    }
    fail::remove("after-prewrite");
    assert_eq!(holder.await.unwrap(), Ok(()), "the holder's own commit");
    let (landed, earlier) = outcomes.split_last().unwrap();
    assert_eq!(landed, &Ok(()), "every try: {outcomes:?}");
    assert!(
        !earlier.is_empty() && earlier.iter().all(|e| e == &Err(StoreError::Conflict)),
        "every try: {outcomes:?}"
    );
    assert_eq!(reader.await.unwrap(), Ok(None), "the read");
    let mut snapshot = store.snapshot().await.unwrap();
    assert_eq!(snapshot.get(&scope.head()).await, Ok(Some(b"w".to_vec())));
    scenario.teardown();
}

#[tokio::test]
#[ignore = "needs a running TiKV"]
async fn garbage_collection_leaves_the_live_values() {
    let store = tikv().await;
    let key = fresh("gc").head();
    for value in [b"1", b"2", b"3"] {
        let mut txn = store.begin().await.unwrap();
        txn.put(key.clone(), value.to_vec()).await.unwrap();
        txn.commit().await.unwrap();
    }
    store.collect_garbage(0).await.unwrap();
    assert_eq!(
        store.snapshot().await.unwrap().get(&key).await.unwrap(),
        Some(b"3".to_vec())
    );
}

/// One pair over the client's limit on a reply cannot be read in any page: its scan is an error,
/// not a page with that pair left out.
#[tokio::test]
#[ignore = "needs a running TiKV"]
async fn a_pair_too_large_for_one_reply_is_an_error_not_a_short_page() {
    let store = tikv().await;
    let scope = fresh("one-large-row");
    put_rows(&store, &scope, 1, &vec![7_u8; 4_300_000]).await;
    let mut snapshot = store.snapshot().await.unwrap();
    let read = snapshot.scan(&list::log(&scope)).await;
    delete_rows(&store, &scope, 1).await;
    assert!(
        matches!(read, Err(StoreError::Unavailable(_))),
        "{:?}",
        read.map(|rows| rows.len())
    );
}
