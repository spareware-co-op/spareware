//! What the local store does beyond the promises every store keeps: it is one file that keeps
//! everything when it is closed and opened again, it refuses a file it cannot or must not open,
//! and its transactions meet deletes and their own writes as the shared store's do.
#![allow(clippy::unwrap_used, clippy::panic, clippy::arithmetic_side_effects)]

use kit_core::Id;
use kit_store::key::list;
use kit_store::{FileStore, Key, Kv, Reader, Scope, StoreError, Txn};
use kit_store_local::{FORMAT, Local};
use redb::{Database, ReadableTable, TableDefinition};
use std::path::{Path, PathBuf};

fn scope() -> Scope {
    Scope::Project(Id::parse("p").unwrap())
}

fn key(name: &str) -> Key {
    scope().table("t", &[name])
}

fn file(dir: &tempfile::TempDir) -> PathBuf {
    dir.path().join("store")
}

async fn put(store: &Local, puts: &[&str], deletes: &[&str]) -> Result<(), StoreError> {
    let mut txn = store.begin().await.unwrap();
    for name in puts {
        txn.put(key(name), name.as_bytes().to_vec()).await.unwrap();
    }
    for name in deletes {
        txn.delete(key(name)).await.unwrap();
    }
    txn.commit().await
}

async fn names<R: Reader>(reader: &mut R) -> Vec<String> {
    reader
        .scan(&scope().table_prefix("t", &[]))
        .await
        .unwrap()
        .into_iter()
        .map(|(key, value)| {
            assert_eq!(key.as_str().rsplit('/').next().unwrap().as_bytes(), value);
            String::from_utf8(value).unwrap()
        })
        .collect()
}

/// Writes straight into the file with the database, as a damaged file or a newer program would
/// have.
fn tamper(path: &Path, change: impl FnOnce(&redb::WriteTransaction)) {
    let db = Database::create(path).unwrap();
    let write = db.begin_write().unwrap();
    change(&write);
    write.commit().unwrap();
}

/// Everything committed is there when the file is opened again, rows and files alike, and the
/// commits go on from where they were: a transaction begun before the close, by another opening of
/// the file, is in conflict with a key written since.
#[tokio::test]
async fn a_closed_store_opens_again_with_everything_in_it() {
    let dir = tempfile::tempdir().unwrap();
    let store = Local::open(file(&dir)).await.unwrap();
    put(&store, &["a", "b", "c"], &[]).await.unwrap();
    put(&store, &["d"], &["b"]).await.unwrap();
    store.files().put("files/one", vec![7; 3000]).await.unwrap();
    drop(store);

    let store = Local::open(file(&dir)).await.unwrap();
    assert_eq!(
        names(&mut store.snapshot().await.unwrap()).await,
        ["a", "c", "d"]
    );
    assert_eq!(store.files().get("files/one").await.unwrap(), vec![7; 3000]);
    assert_eq!(store.files().list().await.unwrap(), ["files/one"]);
    let mut older = store.begin().await.unwrap();
    put(&store, &["a"], &[]).await.unwrap();
    older.put(key("a"), b"a".to_vec()).await.unwrap();
    assert_eq!(older.commit().await, Err(StoreError::Conflict));
}

/// One program at a time: a file another opening holds is refused, with its path, and opens once
/// that one is closed.
#[tokio::test]
async fn a_file_open_elsewhere_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let first = Local::open(file(&dir)).await.unwrap();
    let Err(StoreError::Unavailable(why)) = Local::open(file(&dir)).await else {
        panic!("a second opening of the file should be refused");
    };
    assert!(why.contains(&file(&dir).display().to_string()), "{why}");
    drop(first);
    Local::open(file(&dir)).await.unwrap();
}

/// A file that is no store is refused, and left as it was.
#[tokio::test]
async fn a_file_that_is_no_store_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let words = b"not a store, but a person's own file".repeat(200);
    std::fs::write(file(&dir), &words).unwrap();
    let opened = Local::open(file(&dir)).await;
    assert!(matches!(opened, Err(StoreError::Unavailable(_))));
    assert_eq!(std::fs::read(file(&dir)).unwrap(), words);
}

/// A file a newer layout wrote is refused by name; one of this layout opens.
#[tokio::test]
async fn a_file_of_a_newer_layout_is_refused() {
    const META: TableDefinition<&str, u64> = TableDefinition::new("meta");
    let dir = tempfile::tempdir().unwrap();
    drop(Local::open(file(&dir)).await.unwrap());
    tamper(&file(&dir), |write| {
        let mut meta = write.open_table(META).unwrap();
        assert_eq!(
            meta.get("format").unwrap().unwrap().value(),
            u64::from(FORMAT)
        );
        meta.insert("format", u64::from(FORMAT) + 1).unwrap();
    });
    let Err(error) = Local::open(file(&dir)).await else {
        panic!("a newer layout should be refused");
    };
    assert_eq!(
        error,
        StoreError::TooNew {
            found: FORMAT + 1,
            known: FORMAT
        }
    );
    tamper(&file(&dir), |write| {
        write
            .open_table(META)
            .unwrap()
            .insert("format", u64::from(FORMAT))
            .unwrap();
    });
    Local::open(file(&dir)).await.unwrap();
}

/// A stored key that is not text is a damaged row, read by a snapshot or a transaction.
#[tokio::test]
async fn a_key_that_is_not_text_is_damaged() {
    const ROWS: TableDefinition<&[u8], &[u8]> = TableDefinition::new("rows");
    let dir = tempfile::tempdir().unwrap();
    drop(Local::open(file(&dir)).await.unwrap());
    tamper(&file(&dir), |write| {
        let mut bad = key("a").as_bytes().to_vec();
        bad.push(0xff);
        write
            .open_table(ROWS)
            .unwrap()
            .insert(bad.as_slice(), b"x".as_slice())
            .unwrap();
    });
    let store = Local::open(file(&dir)).await.unwrap();
    let prefix = scope().table_prefix("t", &[]);
    let read = store.snapshot().await.unwrap().scan(&prefix).await;
    assert!(matches!(read, Err(StoreError::Damaged(_))), "{read:?}");
    let read = store.begin().await.unwrap().scan(&prefix).await;
    assert!(matches!(read, Err(StoreError::Damaged(_))), "{read:?}");
}

/// A delete is a write like any other: a transaction that began before another's delete of a key,
/// and writes that key, is in conflict, as one that writes a key another put is.
#[tokio::test]
async fn a_delete_since_the_snapshot_is_a_conflict() {
    let dir = tempfile::tempdir().unwrap();
    let store = Local::open(file(&dir)).await.unwrap();
    put(&store, &["a"], &[]).await.unwrap();
    let mut older = store.begin().await.unwrap();
    put(&store, &[], &["a"]).await.unwrap();
    older.put(key("a"), b"a".to_vec()).await.unwrap();
    assert_eq!(older.commit().await, Err(StoreError::Conflict));
    // A key that was not there when it began, put and deleted since by others, many commits ago.
    let mut older = store.begin().await.unwrap();
    put(&store, &["n"], &[]).await.unwrap();
    put(&store, &[], &["n"]).await.unwrap();
    for _ in 0..3 {
        put(&store, &["x"], &[]).await.unwrap();
    }
    older.put(key("n"), b"n".to_vec()).await.unwrap();
    assert_eq!(older.commit().await, Err(StoreError::Conflict));
    // Begun after the delete, it lands.
    put(&store, &["n"], &[]).await.unwrap();
    assert_eq!(
        names(&mut store.snapshot().await.unwrap()).await,
        ["n", "x"]
    );
}

/// Transactions that write different keys both land, whichever commits first.
#[tokio::test]
async fn writers_of_different_keys_both_land() {
    let dir = tempfile::tempdir().unwrap();
    let store = Local::open(file(&dir)).await.unwrap();
    let mut first = store.begin().await.unwrap();
    let mut second = store.begin().await.unwrap();
    first.put(key("a"), b"a".to_vec()).await.unwrap();
    second.put(key("b"), b"b".to_vec()).await.unwrap();
    second.commit().await.unwrap();
    first.commit().await.unwrap();
    assert_eq!(
        names(&mut store.snapshot().await.unwrap()).await,
        ["a", "b"]
    );
}

/// A page read in a transaction is its snapshot's rows with its own puts and deletes over them,
/// cut at the limit after they are, however many stored rows its deletes hide.
#[tokio::test]
async fn a_transactions_page_has_its_own_writes_over_the_stored_rows() {
    let dir = tempfile::tempdir().unwrap();
    let store = Local::open(file(&dir)).await.unwrap();
    put(&store, &["a", "b", "c", "d", "e", "f"], &[])
        .await
        .unwrap();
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
    assert_eq!(names(&mut txn).await, ["a", "bb", "e", "f", "g"]);
    assert_eq!(txn.get(&key("b")).await.unwrap(), None);
    assert_eq!(txn.get(&key("bb")).await.unwrap(), Some(b"bb".to_vec()));
    assert_eq!(txn.get(&key("e")).await.unwrap(), Some(b"e".to_vec()));
    // The snapshot under it, and the store, are as they were until it commits.
    assert_eq!(
        names(&mut store.snapshot().await.unwrap()).await,
        ["a", "b", "c", "d", "e", "f"]
    );
    txn.commit().await.unwrap();
    assert_eq!(
        names(&mut store.snapshot().await.unwrap()).await,
        ["a", "bb", "e", "f", "g"]
    );
}

/// A range whose end comes before its start holds nothing, on a snapshot and in a transaction
/// with writes of its own.
#[tokio::test]
async fn a_range_that_ends_before_it_starts_is_empty() {
    let dir = tempfile::tempdir().unwrap();
    let store = Local::open(file(&dir)).await.unwrap();
    put(&store, &["a", "b", "c"], &[]).await.unwrap();
    let (from, to) = (key("c"), key("a"));
    let mut snapshot = store.snapshot().await.unwrap();
    assert_eq!(snapshot.scan_between(&from, &to).await, Ok(vec![]));
    assert_eq!(snapshot.scan_page(&from, &to, 5).await, Ok(vec![]));
    let mut txn = store.begin().await.unwrap();
    txn.put(key("b"), b"b".to_vec()).await.unwrap();
    assert_eq!(txn.scan_between(&from, &to).await, Ok(vec![]));
    assert_eq!(txn.scan_page(&from, &to, 5).await, Ok(vec![]));
}

/// A key of the log reads back in log order, as every store's do: the store holds keys as their
/// bytes, and byte order is the order `kit-store` promises.
#[tokio::test]
async fn keys_are_read_in_byte_order() {
    let dir = tempfile::tempdir().unwrap();
    let store = Local::open(file(&dir)).await.unwrap();
    let mut txn = store.begin().await.unwrap();
    for n in [10_u64, 9, 100, 1] {
        txn.put(scope().log(n), n.to_string().into_bytes())
            .await
            .unwrap();
    }
    txn.commit().await.unwrap();
    let rows = store
        .snapshot()
        .await
        .unwrap()
        .scan(&list::log(&scope()))
        .await
        .unwrap();
    let values: Vec<_> = rows.into_iter().map(|(_, v)| v).collect();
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
