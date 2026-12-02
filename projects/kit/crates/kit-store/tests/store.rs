//! The promises of the store trait, on the in-memory store: every backend must keep these. The
//! same promises are checked on TiKV by the backend's own tests.

use kit_core::Id;
use kit_store::key::list;
use kit_store::memory::{Fault, Memory};
use kit_store::{Key, Kv, Reader, Scope, StoreError, Txn};

fn scope() -> Scope {
    Scope::Project(Id::parse("x").unwrap())
}

#[tokio::test]
async fn a_snapshot_stays_at_its_moment() {
    let store = Memory::new();
    let key = scope().head();
    let mut txn = store.begin().await.unwrap();
    txn.put(key.clone(), b"1".to_vec()).await.unwrap();
    txn.commit().await.unwrap();

    let mut snapshot = store.snapshot().await.unwrap();
    let mut txn = store.begin().await.unwrap();
    txn.put(key.clone(), b"2".to_vec()).await.unwrap();
    txn.commit().await.unwrap();
    assert_eq!(snapshot.get(&key).await.unwrap(), Some(b"1".to_vec()));
}

#[tokio::test]
async fn two_writers_of_one_key_cant_both_win() {
    let store = Memory::new();
    let key = scope().head();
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
async fn a_transaction_sees_its_own_writes() {
    let store = Memory::new();
    let scope = scope();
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
async fn a_lost_answer_still_landed() {
    let store = Memory::new();
    let key = scope().head();
    store.inject(Fault::LandsAnswerLost);
    let mut txn = store.begin().await.unwrap();
    txn.put(key.clone(), b"1".to_vec()).await.unwrap();
    assert!(matches!(
        txn.commit().await,
        Err(StoreError::Undetermined(_))
    ));
    assert_eq!(
        store.snapshot().await.unwrap().get(&key).await.unwrap(),
        Some(b"1".to_vec())
    );
}

#[tokio::test]
async fn a_failed_commit_leaves_nothing() {
    let store = Memory::new();
    let key = scope().head();
    store.inject(Fault::Fails);
    let mut txn = store.begin().await.unwrap();
    txn.put(key.clone(), b"1".to_vec()).await.unwrap();
    assert!(txn.commit().await.is_err());
    assert_eq!(
        store.snapshot().await.unwrap().get(&key).await.unwrap(),
        None
    );
}

#[tokio::test]
async fn a_range_can_be_read_a_page_at_a_time() {
    let store = Memory::new();
    let scope = scope();
    let mut txn = store.begin().await.unwrap();
    for n in 1..=10 {
        txn.put(scope.log(n), vec![u8::try_from(n).unwrap()])
            .await
            .unwrap();
    }
    txn.commit().await.unwrap();

    // Pages of three, each starting after the last key of the one before (that key and a zero
    // byte), together are the range in order, each page no bigger than asked.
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
            next = kit_store::Key::from_stored(format!("{}\0", last.as_str()));
            seen.extend(page.into_iter().map(|(key, _)| key));
        }
        let all = snapshot.scan_between(&from, &to).await.unwrap();
        assert_eq!(
            seen,
            all.into_iter().map(|(key, _)| key).collect::<Vec<_>>()
        );
        assert_eq!(seen.len(), 8);
        assert_eq!(sizes, [3, 3, 2, 0]);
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

#[tokio::test]
async fn a_page_of_a_range_has_the_right_edges() {
    let store = Memory::new();
    let (mine, other) = (scope(), Scope::Project(Id::parse("y").unwrap()));
    let mut txn = store.begin().await.unwrap();
    page_rows(&mut txn, &mine, &other).await;
    txn.commit().await.unwrap();
    // The default `scan_page`, on a snapshot and on a transaction.
    let mut snapshot = store.snapshot().await.unwrap();
    page_edges(&mut snapshot, &mine, &other).await;
    let mut txn = store.begin().await.unwrap();
    page_edges(&mut txn, &mine, &other).await;
}
