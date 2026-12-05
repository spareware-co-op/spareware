//! What the local store does beyond the promises every store keeps: it is one file that keeps
//! everything when it is closed and opened again, and it refuses a file it cannot or must not open,
//! leaving it as it was.
#![allow(clippy::unwrap_used, clippy::panic, clippy::arithmetic_side_effects)]

use kit_core::Id;
use kit_store::{FileStore, Key, Kv, Reader, Scope, StoreError, Txn};
use kit_store_local::{FORMAT, Local};
use redb::{
    Database, MultimapTableDefinition, MultimapTableHandle, ReadableDatabase, ReadableTable,
    TableDefinition, TableHandle, WriteTransaction,
};
use std::path::{Path, PathBuf};

const META: TableDefinition<&str, u64> = TableDefinition::new("meta");
const ROWS: TableDefinition<&[u8], &[u8]> = TableDefinition::new("rows");
const STAMPS: TableDefinition<&[u8], u64> = TableDefinition::new("stamps");
const FILES: TableDefinition<&str, &[u8]> = TableDefinition::new("files");
const DEAD: MultimapTableDefinition<u64, &[u8]> = MultimapTableDefinition::new("dead");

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

/// Writes straight into the file with the database, as a damaged file, a newer program or some
/// other program would have.
fn tamper(path: &Path, change: impl FnOnce(&WriteTransaction)) {
    let db = Database::create(path).unwrap();
    let write = db.begin_write().unwrap();
    change(&write);
    write.commit().unwrap();
}

/// A change written straight into the file, as `tamper` makes it.
type Change = fn(&WriteTransaction);

/// The rows of the file's `meta` table, read straight from the database.
fn meta(path: &Path) -> Vec<(String, u64)> {
    let db = Database::create(path).unwrap();
    let read = db.begin_read().unwrap();
    let meta = read.open_table(META).unwrap();
    meta.range(..)
        .unwrap()
        .map(|row| {
            let (key, value) = row.unwrap();
            (key.value().to_owned(), value.value())
        })
        .collect()
}

/// The names of the file's tables and of its multimap tables, read straight from the database.
fn tables(path: &Path) -> (Vec<String>, Vec<String>) {
    let db = Database::create(path).unwrap();
    let read = db.begin_read().unwrap();
    let tables = read
        .list_tables()
        .unwrap()
        .map(|table| table.name().to_owned())
        .collect();
    let lists = read
        .list_multimap_tables()
        .unwrap()
        .map(|table| table.name().to_owned())
        .collect();
    (tables, lists)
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

/// The file is its owner's alone, made so when it is new and when it was found otherwise: no one
/// else on the computer may read what it keeps, such as password hashes.
#[cfg(unix)]
#[tokio::test]
async fn the_file_is_its_owners_alone_new_or_found_open_to_others() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let dir = tempfile::tempdir().unwrap();
    let store = Local::open(file(&dir)).await.unwrap();
    assert_eq!(mode(&file(&dir)), 0o600);
    put(&store, &["a"], &[]).await.unwrap();
    drop(store);
    std::fs::set_permissions(file(&dir), std::fs::Permissions::from_mode(0o644)).unwrap();
    let store = Local::open(file(&dir)).await.unwrap();
    assert_eq!(mode(&file(&dir)), 0o600);
    assert_eq!(names(&mut store.snapshot().await.unwrap()).await, ["a"]);
}

/// One program at a time: a file another opening holds (a server running on it, say) is refused,
/// with its path and in words that say so, and opens once that one is closed.
#[tokio::test]
async fn a_file_open_elsewhere_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let first = Local::open(file(&dir)).await.unwrap();
    let Err(StoreError::Unavailable(why)) = Local::open(file(&dir)).await else {
        panic!("a second opening of the file should be refused");
    };
    assert!(why.contains(&file(&dir).display().to_string()), "{why}");
    assert!(why.contains("is open in another program"), "{why}");
    drop(first);
    Local::open(file(&dir)).await.unwrap();
}

/// A file that is no file of the database's is refused, with its path, and left as it was.
#[tokio::test]
async fn a_file_that_is_no_store_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let words = b"not a store, but a person's own file".repeat(200);
    std::fs::write(file(&dir), &words).unwrap();
    let Err(StoreError::Unavailable(why)) = Local::open(file(&dir)).await else {
        panic!("a file that is no store should be refused");
    };
    assert!(why.contains(&file(&dir).display().to_string()), "{why}");
    assert_eq!(std::fs::read(file(&dir)).unwrap(), words);
}

/// A file of the database's that some other program made, holding tables of its own and none of
/// this layout's, is refused, and nothing of this layout is added to it: only a file with no
/// tables at all is new.
#[tokio::test]
async fn another_programs_file_of_the_database_is_refused_and_left_alone() {
    const THEIRS: TableDefinition<&str, u64> = TableDefinition::new("theirs");
    const THEIR_LISTS: MultimapTableDefinition<u64, u64> =
        MultimapTableDefinition::new("their lists");
    for lists_only in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        tamper(&file(&dir), |write| {
            if lists_only {
                write
                    .open_multimap_table(THEIR_LISTS)
                    .unwrap()
                    .insert(1, 2)
                    .unwrap();
            } else {
                write.open_table(THEIRS).unwrap().insert("k", 1).unwrap();
            }
        });
        let Err(StoreError::Damaged(why)) = Local::open(file(&dir)).await else {
            panic!("another program's file should be refused (lists only: {lists_only})");
        };
        assert!(why.contains("no `meta` table"), "{why}");
        let (tables, lists) = tables(&file(&dir));
        if lists_only {
            assert_eq!((tables, lists), (vec![], vec!["their lists".to_owned()]));
        } else {
            assert_eq!((tables, lists), (vec!["theirs".to_owned()], vec![]));
        }
    }
}

/// A file that holds rows but has lost its layout's version is damaged, refused and left as it
/// is. Taken for a new file, it would be laid out again over its rows with its commit number back
/// at 0, and every transaction would then meet keys stamped by commits after its own snapshot: a
/// write of any key written before would come back as a conflict, every time.
#[tokio::test]
async fn a_file_that_has_lost_its_layout_version_is_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let store = Local::open(file(&dir)).await.unwrap();
    put(&store, &["a", "b"], &[]).await.unwrap();
    put(&store, &["a"], &[]).await.unwrap();
    drop(store);
    tamper(&file(&dir), |write| {
        write.open_table(META).unwrap().remove("format").unwrap();
    });
    let Err(StoreError::Damaged(why)) = Local::open(file(&dir)).await else {
        panic!("a file with rows and no layout version should be refused");
    };
    assert!(why.contains("no layout version"), "{why}");
    assert_eq!(meta(&file(&dir)), [("commit".to_owned(), 2)]);
}

/// A file laid out but missing any other part of its layout is damaged and refused, and says
/// which part: its commit number, its version (one that never was), or any of its tables.
#[tokio::test]
async fn a_file_missing_part_of_its_layout_is_damaged() {
    let cases: [(&str, Change); 6] = [
        ("no commit number", |write| {
            write.open_table(META).unwrap().remove("commit").unwrap();
        }),
        ("layout version is 0", |write| {
            write.open_table(META).unwrap().insert("format", 0).unwrap();
        }),
        ("no `rows` table", |write| {
            assert!(write.delete_table(ROWS).unwrap());
        }),
        ("no `stamps` table", |write| {
            assert!(write.delete_table(STAMPS).unwrap());
        }),
        ("no `files` table", |write| {
            assert!(write.delete_table(FILES).unwrap());
        }),
        ("no `dead` table", |write| {
            assert!(write.delete_multimap_table(DEAD).unwrap());
        }),
    ];
    for (named, change) in cases {
        let dir = tempfile::tempdir().unwrap();
        drop(Local::open(file(&dir)).await.unwrap());
        tamper(&file(&dir), change);
        let Err(StoreError::Damaged(why)) = Local::open(file(&dir)).await else {
            panic!("a file with {named} should be refused");
        };
        assert!(why.contains(named), "{named}: {why}");
    }
}

/// A file a newer layout wrote is refused, saying that it is the file's layout that is newer;
/// one of this layout opens.
#[tokio::test]
async fn a_file_of_a_newer_layout_is_refused() {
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
        StoreError::LayoutTooNew {
            found: FORMAT + 1,
            known: FORMAT
        }
    );
    let said = error.to_string();
    assert!(
        said.contains(&format!("file is layout version {}", FORMAT + 1)),
        "{said}"
    );
    assert!(!said.contains("row"), "{said}");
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
