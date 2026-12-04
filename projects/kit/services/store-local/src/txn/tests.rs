//! What the file holds as transactions come and go: the commit number, and the stamps a deleted key
//! keeps until no open transaction can need them. The promises themselves are tested through the
//! traits, in `tests/`.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::{oldest_open, undetermined};
use crate::{COMMIT_ROW, DEAD, Local, META, STAMPS, last_commit};
use kit_core::Id;
use kit_store::{Kv, Scope, StoreError, Txn};
use redb::{CommitError, ReadableDatabase, ReadableMultimapTable, ReadableTable, StorageError};

async fn store() -> (Local, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = Local::open(dir.path().join("store")).await.unwrap();
    (store, dir)
}

fn key(name: &str) -> kit_store::Key {
    Scope::Project(Id::parse("p").unwrap()).table("t", &[name])
}

/// The number of the last commit, and every stamp the file holds, by key.
fn file(store: &Local) -> (u64, Vec<(String, u64)>, Vec<u64>) {
    let read = store.shared.db.begin_read().unwrap();
    let stamps = read.open_table(STAMPS).unwrap();
    let stamps = stamps
        .range(..)
        .unwrap()
        .map(|row| {
            let (key, stamp) = row.unwrap();
            (
                String::from_utf8(key.value().to_vec()).unwrap(),
                stamp.value(),
            )
        })
        .collect();
    let dead = read.open_multimap_table(DEAD).unwrap();
    let dead = dead
        .range(..)
        .unwrap()
        .map(|row| row.unwrap().0.value())
        .collect();
    (last_commit(&read).unwrap(), stamps, dead)
}

async fn commit(store: &Local, puts: &[&str], deletes: &[&str]) {
    let mut txn = store.begin().await.unwrap();
    for name in puts {
        txn.put(key(name), name.as_bytes().to_vec()).await.unwrap();
    }
    for name in deletes {
        txn.delete(key(name)).await.unwrap();
    }
    txn.commit().await.unwrap();
}

fn stamp(name: &str, at: u64) -> (String, u64) {
    (key(name).as_str().to_owned(), at)
}

/// A new file starts at commit 0, and each commit that writes adds one; a transaction that wrote
/// nothing, committed, leaves the number as it was.
#[tokio::test]
async fn only_a_commit_that_writes_takes_a_number() {
    let (store, _dir) = store().await;
    assert_eq!(file(&store).0, 0);
    commit(&store, &["a"], &[]).await;
    assert_eq!(file(&store).0, 1);
    store.begin().await.unwrap().commit().await.unwrap();
    assert_eq!(file(&store).0, 1);
    commit(&store, &["b"], &["a"]).await;
    assert_eq!(file(&store).0, 2);
}

/// Each key written carries the number of the commit that last wrote it, a delete too, and a
/// deleted key is listed under its delete's commit until it is dropped.
#[tokio::test]
async fn a_key_carries_the_number_of_its_last_commit() {
    let (store, _dir) = store().await;
    commit(&store, &["a", "b"], &[]).await;
    commit(&store, &["b"], &[]).await;
    let (_, stamps, dead) = file(&store);
    assert_eq!(stamps, [stamp("a", 1), stamp("b", 2)]);
    assert_eq!(dead, Vec::<u64>::new());
    let older = store.begin().await.unwrap();
    commit(&store, &[], &["a"]).await;
    let (_, stamps, dead) = file(&store);
    assert_eq!(stamps, [stamp("a", 3), stamp("b", 2)]);
    assert_eq!(dead, [3]);
    drop(older);
}

/// A deleted key's stamp is kept while a transaction that began before the delete is open, and
/// dropped by the first commit after that transaction ends. A key deleted and then put again
/// keeps the stamp of the put.
#[tokio::test]
async fn a_deleted_keys_stamp_is_kept_while_an_older_transaction_is_open() {
    let (store, _dir) = store().await;
    commit(&store, &["a", "b", "c"], &[]).await;
    let older = store.begin().await.unwrap();
    commit(&store, &[], &["a", "b"]).await;
    commit(&store, &["x"], &[]).await;
    let (_, stamps, dead) = file(&store);
    assert!(stamps.contains(&stamp("a", 2)) && stamps.contains(&stamp("b", 2)));
    assert_eq!(dead, [2]);

    // Put again after its delete: its stamp is the put's, and is never dropped as a delete's.
    commit(&store, &["b"], &[]).await;
    drop(older);
    commit(&store, &["y"], &[]).await;
    let (_, stamps, dead) = file(&store);
    assert_eq!(
        stamps,
        [stamp("b", 4), stamp("c", 1), stamp("x", 3), stamp("y", 5)]
    );
    assert_eq!(dead, Vec::<u64>::new());
}

/// A commit drops the stamps of deletes no later than the oldest open transaction's snapshot, and
/// keeps the rest: with no other transaction open, a delete's stamp goes at the next commit.
#[tokio::test]
async fn a_commit_drops_the_stamps_no_open_transaction_can_need() {
    let (store, _dir) = store().await;
    commit(&store, &["a", "b", "c"], &[]).await;
    commit(&store, &[], &["a"]).await;
    let at_two = store.begin().await.unwrap();
    commit(&store, &[], &["b"]).await;
    commit(&store, &["x"], &[]).await;
    // `a`'s delete (2) is no later than the oldest snapshot (2), and is dropped; `b`'s (3) is
    // later, and kept.
    let (_, stamps, dead) = file(&store);
    assert_eq!(stamps, [stamp("b", 3), stamp("c", 1), stamp("x", 4)]);
    assert_eq!(dead, [3]);
    drop(at_two);
    commit(&store, &["y"], &[]).await;
    let (_, stamps, dead) = file(&store);
    assert_eq!(stamps, [stamp("c", 1), stamp("x", 4), stamp("y", 5)]);
    assert_eq!(dead, Vec::<u64>::new());
}

/// The oldest snapshot among the open transactions, or the committing one's own when it is the
/// oldest; a transaction's number is held until the last of those that began there ends.
#[tokio::test]
async fn the_oldest_open_snapshot_is_held_until_its_last_transaction_ends() {
    let (store, _dir) = store().await;
    commit(&store, &["a"], &[]).await;
    assert_eq!(oldest_open(&store.shared, 7), 7);
    let first = store.begin().await.unwrap();
    let second = store.begin().await.unwrap();
    commit(&store, &["b"], &[]).await;
    assert_eq!(oldest_open(&store.shared, 7), 1);
    assert_eq!(oldest_open(&store.shared, 0), 0);
    drop(first);
    assert_eq!(oldest_open(&store.shared, 7), 1);
    second.rollback().await.unwrap();
    assert_eq!(oldest_open(&store.shared, 7), 7);
    assert!(store.shared.open().is_empty());
}

/// A commit the database rolled back (poisoned) landed nothing; any other failure of a commit may
/// have landed, as the database says of its own.
#[test]
fn a_failed_commit_may_have_landed_unless_it_was_rolled_back() {
    assert!(matches!(
        undetermined(CommitError::TransactionPoisoned),
        StoreError::Unavailable(_)
    ));
    assert!(matches!(
        undetermined(CommitError::Storage(StorageError::Corrupted(
            "x".to_owned()
        ))),
        StoreError::Undetermined(_)
    ));
}

/// A file whose commit number is gone is damaged, and says so, to a transaction and a commit alike.
#[tokio::test]
async fn a_file_with_no_commit_number_is_damaged() {
    let (store, _dir) = store().await;
    let mut txn = store.begin().await.unwrap();
    txn.put(key("a"), vec![1]).await.unwrap();
    let write = store.shared.db.begin_write().unwrap();
    write.open_table(META).unwrap().remove(COMMIT_ROW).unwrap();
    write.commit().unwrap();
    assert!(matches!(txn.commit().await, Err(StoreError::Damaged(_))));
    assert!(matches!(store.begin().await, Err(StoreError::Damaged(_))));
}
