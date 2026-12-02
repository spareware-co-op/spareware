//! TiKV keeps the promises `kit-store` asks of a store. These are the same tests as kit-store's
//! `tests/store.rs`, on the real thing, plus what only the real thing can show. They need a
//! running TiKV at STACK_PD, and each uses a project of its own, so they leave the rest alone.

use kit_core::Id;
use kit_store::key::list;
use kit_store::{Key, Kv, Reader, Scope, StoreError, Txn};
use kit_store_tikv::Tikv;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Barrier;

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

#[tokio::test]
#[ignore = "needs a running TiKV"]
async fn a_snapshot_stays_at_its_moment() {
    let store = tikv().await;
    let key = fresh("snapshot").head();
    let mut txn = store.begin().await.unwrap();
    txn.put(key.clone(), b"1".to_vec()).await.unwrap();
    txn.commit().await.unwrap();

    let mut snapshot = store.snapshot().await.unwrap();
    let mut txn = store.begin().await.unwrap();
    txn.put(key.clone(), b"2".to_vec()).await.unwrap();
    txn.commit().await.unwrap();
    assert_eq!(snapshot.get(&key).await.unwrap(), Some(b"1".to_vec()));
}

/// The promise the whole log rests on, and that the conflict is recognised as one.
#[tokio::test]
#[ignore = "needs a running TiKV"]
async fn two_writers_of_one_key_cant_both_win() {
    let store = tikv().await;
    let key = fresh("conflict").head();
    let mut first = store.begin().await.unwrap();
    let mut second = store.begin().await.unwrap();
    first.put(key.clone(), b"1".to_vec()).await.unwrap();
    second.put(key.clone(), b"2".to_vec()).await.unwrap();
    first.commit().await.unwrap();
    assert_eq!(second.commit().await, Err(StoreError::Conflict));
    let mut snapshot = store.snapshot().await.unwrap();
    assert_eq!(snapshot.get(&key).await.unwrap(), Some(b"1".to_vec()));
}

#[tokio::test]
#[ignore = "needs a running TiKV"]
async fn a_transaction_sees_its_own_writes() {
    let store = tikv().await;
    let scope = fresh("own");
    let mut txn = store.begin().await.unwrap();
    txn.put(scope.log(1), b"a".to_vec()).await.unwrap();
    txn.put(scope.log(2), b"b".to_vec()).await.unwrap();
    txn.delete(scope.log(1)).await.unwrap();
    assert_eq!(txn.get(&scope.log(1)).await.unwrap(), None);
    let seen = txn.scan(&list::log(&scope)).await.unwrap();
    assert_eq!(seen, vec![(scope.log(2), b"b".to_vec())]);
    txn.rollback().await.unwrap();
    assert_eq!(
        store
            .snapshot()
            .await
            .unwrap()
            .get(&scope.log(2))
            .await
            .unwrap(),
        None
    );
}

#[tokio::test]
#[ignore = "needs a running TiKV"]
async fn a_scan_reads_past_a_full_page() {
    let store = tikv().await;
    let scope = fresh("pages");
    const ROWS: u64 = 5000;
    for chunk in (1..=ROWS).collect::<Vec<_>>().chunks(1000) {
        let mut txn = store.begin().await.unwrap();
        for n in chunk {
            txn.put(scope.log(*n), n.to_string().into_bytes())
                .await
                .unwrap();
        }
        txn.commit().await.unwrap();
    }
    let mut snapshot = store.snapshot().await.unwrap();
    let rows = snapshot.scan(&list::log(&scope)).await.unwrap();
    assert_eq!(rows.len() as u64, ROWS);
    assert!(
        rows.windows(2).all(|pair| pair[0].0 < pair[1].0),
        "in order"
    );
    let some = snapshot
        .scan_between(&scope.log(10), &scope.log(20))
        .await
        .unwrap();
    assert_eq!(some.len(), 10, "up to, and not including, the end");
}

#[tokio::test]
#[ignore = "needs a running TiKV"]
async fn a_dropped_transaction_leaves_nothing_and_does_no_harm() {
    let store = tikv().await;
    let key = fresh("dropped").head();
    {
        let mut txn = store.begin().await.unwrap();
        txn.put(key.clone(), b"1".to_vec()).await.unwrap();
    }
    assert_eq!(
        store.snapshot().await.unwrap().get(&key).await.unwrap(),
        None
    );
}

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

/// A commit that loses a write conflict on its primary key, after another of its prewrite batches
/// has locked a key no one else wrote, leaves no lock there. Two servers regenerating one project
/// met exactly this: a transaction's first key (its primary) lost to the other server, a second
/// key in a batch of its own kept its lock, and every read of that key failed with `TxnNotFound`
/// until the lock ran out, `verify` among them.
///
/// The overlap is forced, not waited for: the loser writes its primary first and big enough
/// (over `tikv-client`'s 16 KiB batch) to go alone, the winner commits that key in between, and
/// the read comes straight after, well inside the lock's three seconds.
#[tokio::test]
#[ignore = "needs a running TiKV"]
async fn a_commit_that_loses_a_conflict_leaves_no_locks() {
    let store = tikv().await;
    let scope = fresh("lost-conflict");
    let mut loser = store.begin().await.unwrap();
    loser
        .put(scope.head(), vec![b'x'; 20 * 1024])
        .await
        .unwrap();
    loser.put(scope.log(1), b"a".to_vec()).await.unwrap();
    let mut winner = store.begin().await.unwrap();
    winner.put(scope.head(), b"1".to_vec()).await.unwrap();
    winner.commit().await.unwrap();
    assert_eq!(loser.commit().await, Err(StoreError::Conflict));

    let mut snapshot = store.snapshot().await.unwrap();
    assert_eq!(snapshot.get(&scope.log(1)).await, Ok(None));
    assert_eq!(snapshot.get(&scope.head()).await, Ok(Some(b"1".to_vec())));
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

/// Two writers of the same rows at once, each naming the same first row as its primary and each
/// row in a prewrite batch of its own, as two passes of one project's regeneration are: however
/// their batches cross, each commit lands or is told another writer got there first, at most one
/// lands, and a read made meanwhile reads. On a development machine the batches crossed in about
/// half of such pairs; before, the writer holding the primary failed with `TxnNotFound`, and so
/// did a read that met the other's lock, in 16 commits and 6 reads of 30 pairs. On GitHub's
/// slower runner the other writer failed too, with "Failed to resolve lock": the test below.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs a running TiKV"]
async fn two_writers_of_the_same_rows_at_once_end_in_one_win_or_conflicts() {
    const PAIRS: usize = 20;
    const ROWS: u64 = 6;
    let store = tikv().await;
    for _ in 0..PAIRS {
        let scope = fresh("crossed");
        let start = Arc::new(Barrier::new(3));
        let mut writers = Vec::new();
        for writer in *b"ab" {
            let (store, scope, start) = (store.clone(), scope.clone(), start.clone());
            writers.push(tokio::spawn(async move {
                let mut txn = store.begin().await.unwrap();
                txn.put(scope.head(), vec![writer; 20 * 1024])
                    .await
                    .unwrap();
                for n in 1..=ROWS {
                    txn.put(scope.log(n), vec![writer; 20 * 1024])
                        .await
                        .unwrap();
                }
                start.wait().await;
                (writer, txn.commit().await)
            }));
        }
        let reader = {
            let (store, scope, start) = (store.clone(), scope.clone(), start.clone());
            tokio::spawn(async move {
                start.wait().await;
                tokio::time::sleep(Duration::from_millis(20)).await;
                let mut snapshot = store.snapshot().await.unwrap();
                snapshot.get(&scope.log(ROWS)).await
            })
        };
        let mut won = Vec::new();
        for writer in writers {
            match writer.await.unwrap() {
                (writer, Ok(())) => won.push(writer),
                (_, Err(StoreError::Conflict)) => {}
                (writer, Err(other)) => panic!("writer {}: {other}", char::from(writer)),
            }
        }
        assert!(won.len() <= 1, "both writers landed");
        let read = reader.await.unwrap();
        assert!(read.is_ok(), "the read failed: {read:?}");
        let rows = store
            .snapshot()
            .await
            .unwrap()
            .scan(&list::log(&scope))
            .await
            .unwrap();
        let wanted: Vec<_> = won
            .iter()
            .flat_map(|writer| (1..=ROWS).map(|n| (scope.log(n), vec![*writer; 20 * 1024])))
            .collect();
        assert_eq!(rows, wanted, "the rows are the winner's, or nobody's");
    }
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

/// Every page of `from..to` read `limit` at a time, each next page starting at the last key of the
/// one before and a zero byte, as the display index's build reads the built rows; the last is the
/// empty page that says the range is done.
async fn pages<R: Reader>(reader: &mut R, from: &Key, to: &Key, limit: usize) -> Vec<Vec<Key>> {
    let mut next = from.clone();
    let mut all = Vec::new();
    loop {
        let page: Vec<Key> = reader
            .scan_page(&next, to, limit)
            .await
            .unwrap()
            .into_iter()
            .map(|(key, _)| key)
            .collect();
        let Some(last) = page.last() else {
            all.push(page);
            return all;
        };
        next = Key::from_stored(format!("{}\0", last.as_str()));
        all.push(page);
    }
}

/// The edges of a page of a range, on either kind of reader. `rows` are the keys 1 to 10 of the
/// log of `scope`, and `extra` is a key that sorts straight after the log key 5 (its zero byte
/// form), alone in `other`'s log, so that the next page after one that ends at 5 starts there.
async fn page_edges<R: Reader>(reader: &mut R, scope: &Scope, other: &Scope) {
    let (first, end) = (scope.log(1), scope.log(11));
    let whole = reader.scan_between(&first, &end).await.unwrap();
    assert_eq!(whole.len(), 10);
    let whole: Vec<Key> = whole.into_iter().map(|(key, _)| key).collect();

    // Whatever the page size and the end bound, the pages are the range, in order, and no page is
    // bigger than asked; only the last page with rows is short, and an empty page ends it.
    for limit in 1..=13 {
        for to in [scope.log(11), scope.log(6), scope.log(5), scope.log(2)] {
            let found = pages(reader, &first, &to, limit).await;
            let want: Vec<Key> = whole.iter().filter(|key| **key < to).cloned().collect();
            assert_eq!(found.concat(), want, "limit {limit}, to {to:?}");
            assert!(
                found.iter().all(|page| page.len() <= limit),
                "limit {limit}"
            );
            let (done, rest) = found.split_last().unwrap();
            assert!(done.is_empty(), "limit {limit} ends on an empty page");
            if let Some((short, full)) = rest.split_last() {
                assert!(!short.is_empty());
                assert!(full.iter().all(|page| page.len() == limit), "limit {limit}");
            }
        }
    }

    // An empty range gives one empty page, and so does one whose bounds are the same key, and a
    // limit of nothing gives nothing.
    let (far, farther) = (scope.log(20), scope.log(30));
    assert_eq!(pages(reader, &far, &farther, 4).await, [Vec::<Key>::new()]);
    assert_eq!(pages(reader, &first, &first, 4).await, [Vec::<Key>::new()]);
    assert!(reader.scan_page(&first, &end, 0).await.unwrap().is_empty());

    // Ten rows in pages of five: the last page is full, so one more read says there is no more.
    let sizes = |found: Vec<Vec<Key>>| found.iter().map(Vec::len).collect::<Vec<_>>();
    assert_eq!(sizes(pages(reader, &first, &end, 5).await), [5, 5, 0]);
    assert_eq!(sizes(pages(reader, &first, &end, 10).await), [10, 0]);
    assert_eq!(sizes(pages(reader, &first, &end, 4).await), [4, 4, 2, 0]);
    assert_eq!(sizes(pages(reader, &first, &end, 11).await), [10, 0]);

    // The end is not included, though the limit has room: a row stored under it stays out.
    let before_six = pages(reader, &first, &scope.log(6), 100).await;
    assert_eq!(sizes(before_six), [5, 0]);

    // The next page starts at a key that is the last one and a zero byte, which is read (a key
    // may be just there), and the last key is not read again.
    let (from, to) = (other.log(1), other.log(11));
    let found = pages(reader, &from, &to, 5).await;
    assert_eq!(sizes(found.clone()), [5, 5, 0]);
    let second = found.get(1).unwrap();
    assert_eq!(
        second.first().unwrap(),
        &Key::from_stored(format!("{}\0", other.log(5).as_str()))
    );
    assert!(!second.contains(&other.log(5)));
}

/// Writes the rows `page_edges` reads.
async fn page_rows<T: Txn>(txn: &mut T, scope: &Scope, other: &Scope) {
    for n in 1..=10 {
        txn.put(scope.log(n), vec![1]).await.unwrap();
    }
    // The other log holds ten as well, and a key just after its 5: with it, 5 rows are 1 to 5,
    // the next 5 begin at that key, and the rest are 6 to 9, so the second page is full and the
    // third has the last row.
    for n in 1..=9 {
        txn.put(other.log(n), vec![1]).await.unwrap();
    }
    let after_five = Key::from_stored(format!("{}\0", other.log(5).as_str()));
    txn.put(after_five, vec![1]).await.unwrap();
}

/// What `scan_page` does that the default (read the range, cut it) does not, at its edges: it
/// stops reading at the limit, and still returns an empty page, a full last page, a range that ends
/// before the limit does, and the page that follows a last key, as the in-memory store's default
/// does (kit-store's `tests/store.rs` holds it to the same).
#[tokio::test]
#[ignore = "needs a running TiKV"]
async fn a_page_of_a_range_has_the_right_edges() {
    let store = tikv().await;
    let (scope, other) = (fresh("page-edges"), fresh("page-next"));
    let mut txn = store.begin().await.unwrap();
    page_rows(&mut txn, &scope, &other).await;
    txn.commit().await.unwrap();
    let mut snapshot = store.snapshot().await.unwrap();
    page_edges(&mut snapshot, &scope, &other).await;
    let mut txn = store.begin().await.unwrap();
    page_edges(&mut txn, &scope, &other).await;
    txn.rollback().await.unwrap();
}

/// A page is cut at its limit where the limit is not a multiple of the 2,048 pairs TiKV is asked
/// for at a time (one asked for 2,100 of 2,500 rows reads two pages and keeps 2,100), where it is
/// that size exactly (the next page then has the one row left), and a range of exactly that many
/// rows is read to its end and no further.
#[tokio::test]
#[ignore = "needs a running TiKV"]
async fn a_page_is_cut_at_its_limit_across_tikvs_own_pages() {
    let store = tikv().await;
    let scope = fresh("page-limits");
    for chunk in (1..=2500_u64).collect::<Vec<_>>().chunks(1000) {
        let mut txn = store.begin().await.unwrap();
        for n in chunk {
            txn.put(scope.log(*n), vec![1]).await.unwrap();
        }
        txn.commit().await.unwrap();
    }
    let mut snapshot = store.snapshot().await.unwrap();
    let (from, to) = (scope.log(1), scope.log(2501));
    for limit in [2047_usize, 2048, 2049, 2100, 2500, 2501] {
        let page = snapshot.scan_page(&from, &to, limit).await.unwrap();
        assert_eq!(page.len(), limit.min(2500), "limit {limit}");
        assert_eq!(page.first().unwrap().0, scope.log(1));
        assert_eq!(
            page.last().unwrap().0,
            scope.log(u64::try_from(page.len()).unwrap())
        );
    }
    // A range of exactly 2,048 rows is a full page of TiKV's own, and is not read past.
    let exact = snapshot
        .scan_page(&scope.log(1), &scope.log(2049), usize::MAX)
        .await
        .unwrap();
    assert_eq!(exact.len(), 2048);
    let rest = snapshot
        .scan_page(&scope.log(2049), &to, usize::MAX)
        .await
        .unwrap();
    assert_eq!(rest.len(), 452);
}

/// Puts `count` copies of `value` at the log rows 1 to `count` of `scope`, 500 a transaction.
async fn put_rows(store: &Tikv, scope: &Scope, count: u64, value: &[u8]) {
    for chunk in (1..=count).collect::<Vec<_>>().chunks(500) {
        let mut txn = store.begin().await.unwrap();
        for n in chunk {
            txn.put(scope.log(*n), value.to_vec()).await.unwrap();
        }
        txn.commit().await.unwrap();
    }
}

/// Takes the log rows 1 to `count` of `scope` out again, 500 a transaction, so the backup that the
/// acceptance checklist makes of the whole store after these tests stays small.
async fn delete_rows(store: &Tikv, scope: &Scope, count: u64) {
    for chunk in (1..=count).collect::<Vec<_>>().chunks(500) {
        let mut txn = store.begin().await.unwrap();
        for n in chunk {
            txn.delete(scope.log(*n)).await.unwrap();
        }
        txn.commit().await.unwrap();
    }
}

/// A page of 2,048 pairs of 4 KiB each is 8 MiB, twice the client's limit on one reply of TiKV's.
/// Such a range is read whole, in order, by a snapshot and by a transaction alike, a page of it is
/// cut at its limit, and a backup's scan of every key reads it (issue #1473: a backup met a page of
/// 4.6 MB and failed).
#[tokio::test]
#[ignore = "needs a running TiKV"]
async fn a_range_of_rows_too_large_for_one_reply_is_read_whole() {
    const ROWS: u64 = 3000;
    let store = tikv().await;
    let scope = fresh("large-rows");
    let value: Vec<u8> = (0..4096_u32).map(|n| (n % 251) as u8).collect();
    put_rows(&store, &scope, ROWS, &value).await;
    let (from, to) = (scope.log(1), scope.log(ROWS + 1));

    let mut snapshot = store.snapshot().await.unwrap();
    let rows = snapshot.scan(&list::log(&scope)).await.unwrap();
    assert_eq!(rows.len() as u64, ROWS);
    assert!(
        rows.windows(2).all(|pair| pair[0].0 < pair[1].0),
        "in order"
    );
    assert!(rows.iter().all(|pair| pair.1 == value), "each value whole");
    assert_eq!(rows.last().unwrap().0, scope.log(ROWS));
    let page = snapshot.scan_page(&from, &to, 2100).await.unwrap();
    assert_eq!(page.len(), 2100);
    assert_eq!(page.last().unwrap().0, scope.log(2100));

    let mut txn = store.begin().await.unwrap();
    let rows = txn.scan_between(&from, &to).await.unwrap();
    assert_eq!(rows.len() as u64, ROWS);
    assert_eq!(rows.last().unwrap().0, scope.log(ROWS));
    txn.rollback().await.unwrap();

    delete_rows(&store, &scope, ROWS).await;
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
