//! A writer killed in the middle of a write loses nothing it committed and leaves nothing half
//! written, and the file it leaves opens again without the database reading all of it. The test
//! starts a second process, the writer, which commits transaction after transaction into one file
//! and puts a file after each, saying so before and after each; it kills that process the moment
//! it says it has begun a commit, or a file put, opens the file, and reads every row and file back.
//! Again and again on the same file, so each opening also follows a kill, until kills have landed
//! inside a commit in flight and inside a file put in flight (one that had begun and did not land),
//! at least once each; it fails if they have not after 40 kills.
//!
//! A kill leaves what the writer had handed the computer in the computer's cache, so it cannot
//! show that a commit reaches the disk before it returns: `src/tests.rs` shows that, by counting
//! the database's syncs.
//!
//! Each transaction `n` writes `head` = n, the rows `n/0` to `n/63` of 16 KiB each (1 MiB in all,
//! so a commit is long enough to be killed inside), and deletes `n-1/0`; then a file `files/n` of
//! 512 KiB is put. So after any kill, for the last transaction to land, `head`:
//! - every row of every transaction up to `head` is there and whole, but the `0` of each one
//!   before `head`, which the next deleted;
//! - no row of a later transaction is there: a commit lands whole or not at all;
//! - `head` is no lower than the last commit the writer said had returned;
//! - every file the writer said it put, in this run or an earlier one, is there and whole, every
//!   file there is whole, and none is of a transaction after `head` (a transaction whose writer
//!   was killed between its commit and its file put has no file);
//! - the file opens without the database's full repair, which reads the whole file: every write
//!   records what spares it (`begin_write` in src/lib.rs).
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

use kit_core::Id;
use kit_store::{FileStore, Key, Kv, Reader, Scope, Txn};
use kit_store_local::Local;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Where the writer writes; the test sets it, and without it the writer does nothing.
const FILE: &str = "KIT_STORE_LOCAL_CRASH_FILE";
/// Set, the writer opens the file, says so, and holds it, writing nothing, until it is killed.
const HOLD: &str = "KIT_STORE_LOCAL_CRASH_HOLD";
const ROWS: u64 = 64;
const ROW_BYTES: usize = 16 * 1024;
const FILE_BYTES: usize = 512 * 1024;
/// Kills at least this many times, half inside commits and half inside file puts...
const LEAST_KILLS: u64 = 4;
/// ...and on until one of each has landed in flight, but no more than this many times.
const MOST_KILLS: u64 = 40;

fn scope() -> Scope {
    Scope::Project(Id::parse("crash").unwrap())
}

fn row(n: u64, part: u64) -> Key {
    scope().table("row", &[&n.to_string(), &part.to_string()])
}

/// Bytes no other row or file has: its numbers, then a run that starts from them.
fn bytes(n: u64, part: u64, len: usize) -> Vec<u8> {
    let seed = n.wrapping_mul(1_000_003).wrapping_add(part);
    let mut out = format!("{n}/{part}:").into_bytes();
    out.extend((0..len - out.len()).map(|i| (seed.wrapping_add(i as u64) % 251) as u8));
    out
}

/// The writer the test starts and kills. Run on its own (the test runner's `--ignored`), with no
/// file named, it does nothing.
#[tokio::test]
#[ignore = "the writer the tests below start and kill"]
async fn writer_to_be_killed() {
    let Ok(path) = std::env::var(FILE) else {
        return;
    };
    let store = Local::open(path).await.unwrap();
    println!("opened");
    if std::env::var_os(HOLD).is_some() {
        std::future::pending::<()>().await;
    }
    let files = store.files();
    let head = store
        .snapshot()
        .await
        .unwrap()
        .get(&scope().head())
        .await
        .unwrap();
    let mut n: u64 = head.map_or(0, |h| String::from_utf8(h).unwrap().parse().unwrap());
    loop {
        n += 1;
        let mut txn = store.begin().await.unwrap();
        txn.put(scope().head(), n.to_string().into_bytes())
            .await
            .unwrap();
        for part in 0..ROWS {
            txn.put(row(n, part), bytes(n, part, ROW_BYTES))
                .await
                .unwrap();
        }
        if n > 1 {
            txn.delete(row(n - 1, 0)).await.unwrap();
        }
        println!("committing {n}");
        txn.commit().await.unwrap();
        println!("committed {n}");
        println!("filing {n}");
        files
            .put(&format!("files/{n}"), bytes(n, ROWS, FILE_BYTES))
            .await
            .unwrap();
        println!("filed {n}");
    }
}

/// Where to kill the writer: once it says it has opened the file (and holds it, writing nothing),
/// or once it says it has begun the commit, or the file put, of transaction `n` or later.
#[derive(Clone, Copy, Debug)]
enum At {
    Opened,
    Commit(u64),
    File(u64),
}

/// What the writer said, up to the moment it was killed.
#[derive(Default)]
struct Said {
    committed: u64,
    /// The transactions whose file it said it had put.
    filed: Vec<u64>,
    /// The transaction whose commit or file put it had begun when it was killed.
    begun: u64,
}

/// Starts the writer on `path`, and kills it where `at` says.
fn kill(path: &Path, at: At) -> Said {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["writer_to_be_killed", "--exact", "--ignored", "--nocapture"])
        .env(FILE, path)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if matches!(at, At::Opened) {
        command.env(HOLD, "1");
    }
    let mut writer = command.spawn().unwrap();
    let mut said = Said::default();
    let mut killed = false;
    let lines = BufReader::new(writer.stdout.take().unwrap()).lines();
    for line in lines {
        let line = line.unwrap();
        let mut words = line.split(' ');
        let (word, number) = (words.next(), words.next().and_then(|n| n.parse().ok()));
        let now = match (at, word, number) {
            (At::Opened, Some("opened"), _) => true,
            (At::Commit(from), Some("committing"), Some(n))
            | (At::File(from), Some("filing"), Some(n)) => {
                said.begun = n;
                n >= from
            }
            _ => false,
        };
        if now {
            writer.kill().unwrap();
            killed = true;
            break;
        }
        match (word, number) {
            (Some("committed"), Some(n)) => said.committed = n,
            (Some("filed"), Some(n)) => said.filed.push(n),
            _ => {}
        }
    }
    let status = writer.wait().unwrap();
    assert!(
        killed,
        "the writer stopped by itself before {at:?}: {status}"
    );
    said
}

/// Whether opening the file at `path` needs the database's full repair, which reads all of it.
/// Judged on a copy, so that the store itself is the next to open the file, as after any crash.
fn needs_full_repair(path: &Path) -> bool {
    let copy = path.with_extension("copy");
    std::fs::copy(path, &copy).unwrap();
    let repaired = Arc::new(AtomicBool::new(false));
    let seen = repaired.clone();
    let db = redb::Builder::new()
        .set_repair_callback(move |_| seen.store(true, Ordering::SeqCst))
        .create(&copy)
        .unwrap();
    drop(db);
    std::fs::remove_file(&copy).unwrap();
    repaired.load(Ordering::SeqCst)
}

/// What a file held after a kill: its head, and the paths of its files.
struct Found {
    head: u64,
    files: Vec<String>,
}

/// Opens the file and checks everything the head of this file says, as the top of this file sets
/// out; `filed` is every transaction whose file the writer said it put, in any run.
async fn check(path: &Path, said: &Said, filed: &[u64]) -> Found {
    assert!(!needs_full_repair(path), "the file needs a full repair");
    let store = Local::open(path).await.unwrap();
    let mut snapshot = store.snapshot().await.unwrap();
    let head: u64 = snapshot
        .get(&scope().head())
        .await
        .unwrap()
        .map_or(0, |h| String::from_utf8(h).unwrap().parse().unwrap());
    assert!(
        head >= said.committed,
        "the writer said {} had committed, and the head is {head}",
        said.committed
    );
    let rows = snapshot
        .scan(&scope().table_prefix("row", &[]))
        .await
        .unwrap();
    let mut wanted = Vec::new();
    for n in 1..=head {
        for part in 0..ROWS {
            if part == 0 && n < head {
                continue;
            }
            wanted.push((row(n, part), bytes(n, part, ROW_BYTES)));
        }
    }
    wanted.sort();
    assert_eq!(rows.len(), wanted.len(), "rows after a kill at head {head}");
    assert!(
        rows == wanted,
        "a row is missing, extra or not whole at head {head}"
    );

    let files = store.files();
    let listed = files.list().await.unwrap();
    for n in filed {
        assert!(listed.contains(&format!("files/{n}")), "file {n} is gone");
    }
    for path in &listed {
        let n: u64 = path.trim_start_matches("files/").parse().unwrap();
        assert!(n <= head, "file {n} is there, after the head {head}");
        assert!(
            files.get(path).await.unwrap() == bytes(n, ROWS, FILE_BYTES),
            "file {n} is not whole"
        );
    }
    Found {
        head,
        files: listed,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_writer_killed_mid_write_loses_nothing_committed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    let (mut head, mut kills) = (0, 0);
    let (mut in_commits, mut in_files) = (0, 0);
    let mut filed = Vec::new();
    while kills < LEAST_KILLS || ((in_commits == 0 || in_files == 0) && kills < MOST_KILLS) {
        // A commit a little past the last head, or the file put of the next transaction.
        let at = if kills % 2 == 0 {
            At::Commit(head + 2)
        } else {
            At::File(head + 1)
        };
        kills += 1;
        let said = kill(&path, at);
        filed.extend_from_slice(&said.filed);
        let found = check(&path, &said, &filed).await;
        assert!(
            found.head >= head,
            "the head went back from {head} to {}",
            found.head
        );
        match at {
            // Begun, and not landed: the kill came while the commit was in flight.
            At::Commit(_) if found.head < said.begun => in_commits += 1,
            At::File(_) if !found.files.contains(&format!("files/{}", said.begun)) => {
                in_files += 1;
            }
            _ => {}
        }
        head = found.head;
    }
    assert!(
        in_commits > 0,
        "none of {kills} kills landed inside a commit in flight"
    );
    assert!(
        in_files > 0,
        "none of {kills} kills landed inside a file put in flight"
    );
}

/// A writer killed while it holds the file, having written nothing since it opened it, leaves a
/// file that opens without the database's full repair: a new file, which the opening laid out, and
/// a file already laid out, which an opening only reads, opened after a kill or after a close.
#[tokio::test]
async fn a_writer_killed_just_after_opening_leaves_a_file_that_opens_quickly() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    kill(&path, At::Opened);
    assert!(!needs_full_repair(&path), "a new file, laid out");
    kill(&path, At::Opened);
    assert!(!needs_full_repair(&path), "a laid-out file, after a kill");
    let store = Local::open(&path).await.unwrap();
    let mut txn = store.begin().await.unwrap();
    txn.put(scope().head(), b"1".to_vec()).await.unwrap();
    txn.commit().await.unwrap();
    drop(store);
    kill(&path, At::Opened);
    assert!(!needs_full_repair(&path), "a laid-out file, after a close");
    let store = Local::open(&path).await.unwrap();
    let head = store
        .snapshot()
        .await
        .unwrap()
        .get(&scope().head())
        .await
        .unwrap();
    assert_eq!(head, Some(b"1".to_vec()));
}
