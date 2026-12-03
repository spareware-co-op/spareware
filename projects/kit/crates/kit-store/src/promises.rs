//! What every store promises, as one suite of tests that every store runs on itself: kit-store's
//! own tests run it on [`Memory`](crate::memory::Memory), the shared store's on a running one, and
//! the local store's on its single file. A store that passes it keeps the promises [`Kv`] and
//! [`FileStore`] ask of it, and nothing above can tell which store it is on.
//!
//! Test code only: nothing that ships turns on the `promises` feature. A store's tests call
//! [`store_promises!`](crate::store_promises) and [`file_promises!`](crate::file_promises) once
//! each, and every promise below becomes a test of its own in that crate, named as it is here.
//!
//! Each promise takes the store and a function that names a scope no other test uses: the shared
//! store keeps what earlier runs wrote, so its scopes are new each run, while a store made new for
//! each test may name the same one every time.

use crate::key::list;
use crate::{FileStore, Key, Kv, Reader, Scope, StoreError, Txn};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Barrier;

/// Names a scope no other test uses, from a word that says which test it is for.
pub type Fresh = fn(&str) -> Scope;

/// A snapshot reads the store as it was when it was taken, whatever is committed after.
pub async fn a_snapshot_stays_at_its_moment<K: Kv>(store: &K, fresh: Fresh) {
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
pub async fn two_writers_of_one_key_cant_both_win<K: Kv>(store: &K, fresh: Fresh) {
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

/// A transaction reads its own puts and deletes, by key and in a scan, and a rollback leaves
/// nothing of them.
pub async fn a_transaction_sees_its_own_writes<K: Kv>(store: &K, fresh: Fresh) {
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

/// Commits one transaction that puts each of `puts` at the row of that name in the table `t` of
/// `scope`, with its name as its value, and deletes each of `deletes`.
async fn write_names<K: Kv>(store: &K, scope: &Scope, puts: &[&str], deletes: &[&str]) {
    let mut txn = store.begin().await.unwrap();
    for name in puts {
        txn.put(scope.table("t", &[*name]), name.as_bytes().to_vec())
            .await
            .unwrap();
    }
    for name in deletes {
        txn.delete(scope.table("t", &[*name])).await.unwrap();
    }
    txn.commit().await.unwrap();
}

/// The names in the table `t` of `scope`, as `reader` reads them, in order, each one's value
/// checked against its key.
async fn names<R: Reader>(reader: &mut R, scope: &Scope) -> Vec<String> {
    reader
        .scan(&scope.table_prefix("t", &[]))
        .await
        .unwrap()
        .into_iter()
        .map(|(key, value)| {
            let name = String::from_utf8(value).unwrap();
            assert_eq!(key, scope.table("t", &[name.as_str()]), "{name}");
            name
        })
        .collect()
}

/// A delete is a write like any other: a transaction that began before another's delete of a key,
/// and writes that key, is in conflict, as one that writes a key another put is; and so is one that
/// began before a key was put and deleted again, commits ago. One begun after the delete lands.
pub async fn a_delete_since_the_snapshot_is_a_conflict<K: Kv>(store: &K, fresh: Fresh) {
    let scope = fresh("deleted");
    write_names(store, &scope, &["a"], &[]).await;
    let mut older = store.begin().await.unwrap();
    write_names(store, &scope, &[], &["a"]).await;
    older
        .put(scope.table("t", &["a"]), b"a".to_vec())
        .await
        .unwrap();
    assert_eq!(older.commit().await, Err(StoreError::Conflict));

    let mut older = store.begin().await.unwrap();
    write_names(store, &scope, &["n"], &[]).await;
    write_names(store, &scope, &[], &["n"]).await;
    for _ in 0..3 {
        write_names(store, &scope, &["x"], &[]).await;
    }
    older
        .put(scope.table("t", &["n"]), b"n".to_vec())
        .await
        .unwrap();
    assert_eq!(older.commit().await, Err(StoreError::Conflict));

    write_names(store, &scope, &["n"], &[]).await;
    let mut snapshot = store.snapshot().await.unwrap();
    assert_eq!(names(&mut snapshot, &scope).await, ["n", "x"]);
}

/// Transactions that write different keys both land, whichever commits first.
pub async fn writers_of_different_keys_both_land<K: Kv>(store: &K, fresh: Fresh) {
    let scope = fresh("different-keys");
    let mut first = store.begin().await.unwrap();
    let mut second = store.begin().await.unwrap();
    first
        .put(scope.table("t", &["a"]), b"a".to_vec())
        .await
        .unwrap();
    second
        .put(scope.table("t", &["b"]), b"b".to_vec())
        .await
        .unwrap();
    second.commit().await.unwrap();
    first.commit().await.unwrap();
    let mut snapshot = store.snapshot().await.unwrap();
    assert_eq!(names(&mut snapshot, &scope).await, ["a", "b"]);
}

/// A page read in a transaction is its snapshot's rows with its own puts and deletes over them,
/// cut at the limit after they are, however many stored rows its deletes hide; the snapshot under
/// it, and the store, are as they were until it commits.
pub async fn a_transactions_page_has_its_own_writes_over_the_stored_rows<K: Kv>(
    store: &K,
    fresh: Fresh,
) {
    let scope = fresh("own-page");
    let key = |name: &str| scope.table("t", &[name]);
    write_names(store, &scope, &["a", "b", "c", "d", "e", "f"], &[]).await;
    let mut txn = store.begin().await.unwrap();
    for name in ["b", "c", "d"] {
        txn.delete(key(name)).await.unwrap();
    }
    txn.put(key("bb"), b"bb".to_vec()).await.unwrap();
    txn.put(key("g"), b"g".to_vec()).await.unwrap();
    let (from, to) = (key("a"), key("z"));
    let page = |pairs: Vec<(Key, Vec<u8>)>| {
        pairs
            .into_iter()
            .map(|(_, value)| String::from_utf8(value).unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        page(txn.scan_page(&from, &to, 3).await.unwrap()),
        ["a", "bb", "e"]
    );
    assert_eq!(
        page(txn.scan_page(&from, &to, 2).await.unwrap()),
        ["a", "bb"]
    );
    assert_eq!(
        page(txn.scan_page(&from, &to, 10).await.unwrap()),
        ["a", "bb", "e", "f", "g"]
    );
    assert_eq!(names(&mut txn, &scope).await, ["a", "bb", "e", "f", "g"]);
    assert_eq!(txn.get(&key("b")).await.unwrap(), None);
    assert_eq!(txn.get(&key("bb")).await.unwrap(), Some(b"bb".to_vec()));
    assert_eq!(txn.get(&key("e")).await.unwrap(), Some(b"e".to_vec()));
    let mut snapshot = store.snapshot().await.unwrap();
    assert_eq!(
        names(&mut snapshot, &scope).await,
        ["a", "b", "c", "d", "e", "f"]
    );
    txn.commit().await.unwrap();
    let mut snapshot = store.snapshot().await.unwrap();
    assert_eq!(
        names(&mut snapshot, &scope).await,
        ["a", "bb", "e", "f", "g"]
    );
}

/// Keys of the log read back in log order, whatever order they were written in: every store holds
/// keys as their bytes, and byte order is the order the kit's keys are made to sort in.
pub async fn keys_are_read_in_byte_order<K: Kv>(store: &K, fresh: Fresh) {
    let scope = fresh("byte-order");
    let mut txn = store.begin().await.unwrap();
    for n in [10_u64, 9, 100, 1] {
        txn.put(scope.log(n), n.to_string().into_bytes())
            .await
            .unwrap();
    }
    txn.commit().await.unwrap();
    let rows = store
        .snapshot()
        .await
        .unwrap()
        .scan(&list::log(&scope))
        .await
        .unwrap();
    let values: Vec<_> = rows.into_iter().map(|(_, value)| value).collect();
    assert_eq!(
        values,
        [
            b"1".to_vec(),
            b"9".to_vec(),
            b"10".to_vec(),
            b"100".to_vec()
        ]
    );
}

/// A scan reads a range of thousands of rows whole and in order, written by several commits, and
/// a range stops short of its end key.
pub async fn a_scan_reads_past_a_full_page<K: Kv>(store: &K, fresh: Fresh) {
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

/// A transaction dropped without a commit leaves nothing behind.
pub async fn a_dropped_transaction_leaves_nothing_and_does_no_harm<K: Kv>(store: &K, fresh: Fresh) {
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

/// A commit that loses a write conflict on one key leaves nothing of itself on any other key it
/// wrote. On the shared store the loser's first key is written big enough (over its client's 16 KiB
/// batch) to go alone, so its other key is locked in a batch of its own: two servers regenerating
/// one project met exactly this, a lock left behind on a key no one else wrote.
pub async fn a_commit_that_loses_a_conflict_leaves_no_locks<K: Kv>(store: &K, fresh: Fresh) {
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

/// Two writers of the same rows at once, each naming the same first row, as two passes of one
/// project's regeneration are: each commit lands or is told another writer got there first, at most
/// one lands, a read made meanwhile reads, and the rows are the winner's or nobody's. On the shared
/// store each row goes in a prewrite batch of its own, so the batches cross in about half of such
/// pairs (the shared store's lessons, in its `src/lib.rs`, say what that did before).
pub async fn two_writers_of_the_same_rows_at_once_end_in_one_win_or_conflicts<K: Kv>(
    store: &K,
    fresh: Fresh,
) {
    const PAIRS: usize = 20;
    const ROWS: u64 = 6;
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

/// Pages of three, each starting after the last key of the one before (that key and a zero byte),
/// together are the range in order, each page no bigger than asked, on a snapshot and on a
/// transaction alike.
pub async fn a_range_can_be_read_a_page_at_a_time<K: Kv>(store: &K, fresh: Fresh) {
    let scope = fresh("paged");
    let mut txn = store.begin().await.unwrap();
    for n in 1..=10 {
        txn.put(scope.log(n), vec![u8::try_from(n).unwrap()])
            .await
            .unwrap();
    }
    txn.commit().await.unwrap();

    for reader in 0..2 {
        let mut snapshot = store.snapshot().await.unwrap();
        let mut txn = store.begin().await.unwrap();
        let (from, to) = (scope.log(2), scope.log(10));
        let mut next = from.clone();
        let mut seen = Vec::new();
        let mut sizes = Vec::new();
        loop {
            let page = if reader == 0 {
                snapshot.scan_page(&next, &to, 3).await.unwrap()
            } else {
                txn.scan_page(&next, &to, 3).await.unwrap()
            };
            sizes.push(page.len());
            let Some((last, _)) = page.last() else { break };
            next = Key::from_stored(format!("{}\0", last.as_str()));
            seen.extend(page.into_iter().map(|(key, _)| key));
        }
        let all = snapshot.scan_between(&from, &to).await.unwrap();
        assert_eq!(
            seen,
            all.into_iter().map(|(key, _)| key).collect::<Vec<_>>()
        );
        assert_eq!(seen.len(), 8);
        assert_eq!(sizes, [3, 3, 2, 0]);
        txn.rollback().await.unwrap();
    }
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

/// The edges of a page of a range, on either kind of reader. `scope`'s log holds the keys 1 to 10,
/// and `other`'s holds 1 to 9 and a key that sorts straight after its 5 (5's key and a zero byte),
/// so that the next page after one that ends at 5 starts there.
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

/// What `scan_page` promises at its edges, on a snapshot and on a transaction: it stops at the
/// limit, and returns an empty page, a full last page, a range that ends before the limit does, and
/// the page that follows a last key. A store that stops reading at the limit (the shared store's
/// and the local store's do) is held to the same as the default, which reads the range and cuts it.
pub async fn a_page_of_a_range_has_the_right_edges<K: Kv>(store: &K, fresh: Fresh) {
    let (scope, other) = (fresh("page-edges"), fresh("page-next"));
    let mut txn = store.begin().await.unwrap();
    for n in 1..=10 {
        txn.put(scope.log(n), vec![1]).await.unwrap();
    }
    for n in 1..=9 {
        txn.put(other.log(n), vec![1]).await.unwrap();
    }
    let after_five = Key::from_stored(format!("{}\0", other.log(5).as_str()));
    txn.put(after_five, vec![1]).await.unwrap();
    txn.commit().await.unwrap();
    let mut snapshot = store.snapshot().await.unwrap();
    page_edges(&mut snapshot, &scope, &other).await;
    let mut txn = store.begin().await.unwrap();
    page_edges(&mut txn, &scope, &other).await;
    txn.rollback().await.unwrap();
}

/// Puts `count` copies of `value` at the log rows 1 to `count` of `scope`, 500 a transaction.
pub async fn put_rows<K: Kv>(store: &K, scope: &Scope, count: u64, value: &[u8]) {
    for chunk in (1..=count).collect::<Vec<_>>().chunks(500) {
        let mut txn = store.begin().await.unwrap();
        for n in chunk {
            txn.put(scope.log(*n), value.to_vec()).await.unwrap();
        }
        txn.commit().await.unwrap();
    }
}

/// Takes the log rows 1 to `count` of `scope` out again, 500 a transaction, so the backup that the
/// acceptance checklist makes of the whole shared store after its tests stays small.
pub async fn delete_rows<K: Kv>(store: &K, scope: &Scope, count: u64) {
    for chunk in (1..=count).collect::<Vec<_>>().chunks(500) {
        let mut txn = store.begin().await.unwrap();
        for n in chunk {
            txn.delete(scope.log(*n)).await.unwrap();
        }
        txn.commit().await.unwrap();
    }
}

/// A page is cut at its limit where the limit is not a multiple of a store's own page (the shared
/// store is asked for 2,048 pairs at a time: one asked for 2,100 of 2,500 rows reads two pages and
/// keeps 2,100), where it is that size exactly (the next page then has the one row left), and a
/// range of exactly that many rows is read to its end and no further.
pub async fn a_page_is_cut_at_its_limit_across_a_stores_own_pages<K: Kv>(store: &K, fresh: Fresh) {
    let scope = fresh("page-limits");
    put_rows(store, &scope, 2500, &[1]).await;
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

/// A range of large rows (3,000 of 4 KiB, a page of 2,048 of them is 8 MiB, twice the shared
/// store's client's limit on one reply) is read whole, in order, by a snapshot and by a
/// transaction alike, and a page of it is cut at its limit. A backup's scan of every key reads such
/// a range (issue #1473: a backup met a page of 4.6 MB and failed).
pub async fn a_range_of_rows_too_large_for_one_reply_is_read_whole<K: Kv>(store: &K, fresh: Fresh) {
    const ROWS: u64 = 3000;
    let scope = fresh("large-rows");
    let value: Vec<u8> = (0..4096_u32).map(|n| (n % 251) as u8).collect();
    put_rows(store, &scope, ROWS, &value).await;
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

    delete_rows(store, &scope, ROWS).await;
}

/// A file reads back as it was put: an empty one, a small one and one of 5 MiB, under paths with
/// folders in them.
pub async fn a_file_reads_back_whole<F: FileStore>(files: &F) {
    let big: Vec<u8> = (0..5 * 1024 * 1024_u32).map(|n| (n % 253) as u8).collect();
    for (path, bytes) in [
        ("whole/empty", Vec::new()),
        ("whole/small.json", b"{\"a\":1}".to_vec()),
        ("whole/deeper/big.bin", big),
    ] {
        files.put(path, bytes.clone()).await.unwrap();
        assert_eq!(files.get(path).await.unwrap(), bytes, "{path}");
    }
}

/// A file put again under the same path is replaced whole, by a shorter one as by a longer one.
pub async fn a_file_put_again_is_replaced<F: FileStore>(files: &F) {
    files.put("again/one", vec![1; 100]).await.unwrap();
    files.put("again/one", vec![2; 10]).await.unwrap();
    assert_eq!(files.get("again/one").await.unwrap(), vec![2; 10]);
    files.put("again/one", vec![3; 1000]).await.unwrap();
    assert_eq!(files.get("again/one").await.unwrap(), vec![3; 1000]);
}

/// The list has every path put, each once, however often it was put.
pub async fn the_list_has_every_file_once<F: FileStore>(files: &F) {
    for path in ["list/b", "list/a", "list/c/d", "list/a"] {
        files.put(path, path.as_bytes().to_vec()).await.unwrap();
    }
    let mut listed = files.list().await.unwrap();
    listed.sort();
    assert_eq!(listed, ["list/a", "list/b", "list/c/d"]);
}

/// Reading a file that was never put is an error, not an empty file.
pub async fn a_missing_file_is_an_error<F: FileStore>(files: &F) {
    files.put("missing/there", vec![1]).await.unwrap();
    assert!(matches!(
        files.get("missing/not-there").await,
        Err(StoreError::Unavailable(_))
    ));
}

/// Runs every promise of [`Kv`] on a store, each as a test of its own, named as its function in
/// [`promises`](crate::promises) is.
///
/// `store` is an expression, run in each test (it may `.await`), giving the store and anything that
/// must live as long as the test does (a folder that holds it, or `()`); `fresh` is a
/// [`Fresh`](crate::promises::Fresh). Attributes written before `store` go on every test, such as
/// `#[ignore = "needs a running store"]`. The calling crate needs `tokio` with its `macros`, `rt`
/// and `rt-multi-thread` features among its dev-dependencies.
#[macro_export]
macro_rules! store_promises {
    ($(#[$attr:meta])* store: $store:expr, fresh: $fresh:expr $(,)?) => {
        $crate::store_promises!(@one [$(#[$attr])*] [::tokio::test]
            a_snapshot_stays_at_its_moment, $store, $fresh);
        $crate::store_promises!(@one [$(#[$attr])*] [::tokio::test]
            two_writers_of_one_key_cant_both_win, $store, $fresh);
        $crate::store_promises!(@one [$(#[$attr])*] [::tokio::test]
            a_transaction_sees_its_own_writes, $store, $fresh);
        $crate::store_promises!(@one [$(#[$attr])*] [::tokio::test]
            a_delete_since_the_snapshot_is_a_conflict, $store, $fresh);
        $crate::store_promises!(@one [$(#[$attr])*] [::tokio::test]
            writers_of_different_keys_both_land, $store, $fresh);
        $crate::store_promises!(@one [$(#[$attr])*] [::tokio::test]
            a_transactions_page_has_its_own_writes_over_the_stored_rows, $store, $fresh);
        $crate::store_promises!(@one [$(#[$attr])*] [::tokio::test]
            keys_are_read_in_byte_order, $store, $fresh);
        $crate::store_promises!(@one [$(#[$attr])*] [::tokio::test]
            a_scan_reads_past_a_full_page, $store, $fresh);
        $crate::store_promises!(@one [$(#[$attr])*] [::tokio::test]
            a_dropped_transaction_leaves_nothing_and_does_no_harm, $store, $fresh);
        $crate::store_promises!(@one [$(#[$attr])*] [::tokio::test]
            a_commit_that_loses_a_conflict_leaves_no_locks, $store, $fresh);
        $crate::store_promises!(@one [$(#[$attr])*]
            [::tokio::test(flavor = "multi_thread", worker_threads = 4)]
            two_writers_of_the_same_rows_at_once_end_in_one_win_or_conflicts, $store, $fresh);
        $crate::store_promises!(@one [$(#[$attr])*] [::tokio::test]
            a_range_can_be_read_a_page_at_a_time, $store, $fresh);
        $crate::store_promises!(@one [$(#[$attr])*] [::tokio::test]
            a_page_of_a_range_has_the_right_edges, $store, $fresh);
        $crate::store_promises!(@one [$(#[$attr])*] [::tokio::test]
            a_page_is_cut_at_its_limit_across_a_stores_own_pages, $store, $fresh);
        $crate::store_promises!(@one [$(#[$attr])*] [::tokio::test]
            a_range_of_rows_too_large_for_one_reply_is_read_whole, $store, $fresh);
    };
    (@one [$($attr:tt)*] [$($runtime:tt)*] $name:ident, $store:expr, $fresh:expr) => {
        #[$($runtime)*]
        $($attr)*
        async fn $name() {
            let (store, _keep) = $store;
            $crate::promises::$name(&store, $fresh).await;
        }
    };
}

/// Runs every promise of [`FileStore`] on a file store, each as a test of its own, as
/// [`store_promises!`](crate::store_promises) does: `files` gives a file store holding nothing yet,
/// and anything that must live as long as the test does.
#[macro_export]
macro_rules! file_promises {
    ($(#[$attr:meta])* files: $files:expr $(,)?) => {
        $crate::file_promises!(@one [$(#[$attr])*] a_file_reads_back_whole, $files);
        $crate::file_promises!(@one [$(#[$attr])*] a_file_put_again_is_replaced, $files);
        $crate::file_promises!(@one [$(#[$attr])*] the_list_has_every_file_once, $files);
        $crate::file_promises!(@one [$(#[$attr])*] a_missing_file_is_an_error, $files);
    };
    (@one [$($attr:tt)*] $name:ident, $files:expr) => {
        #[::tokio::test]
        $($attr)*
        async fn $name() {
            let (files, _keep) = $files;
            $crate::promises::$name(&files).await;
        }
    };
}
