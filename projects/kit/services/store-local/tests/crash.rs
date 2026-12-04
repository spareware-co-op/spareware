//! A writer killed in the middle of a write loses nothing it committed and leaves nothing half
//! written, and the file it leaves opens again without the database reading all of it. The test
//! starts a second process, the writer, which writes into one file transaction after transaction,
//! in the order the server writes: it puts a file, then commits the rows that name it (as the
//! server puts a package file before the edit that names it). It says so before and after each
//! write. The test kills it the moment it announces a commit, or a file put, opens the file, and
//! reads every row and file back. Again and again on the same file, so each opening also follows
//! a kill, until at least one kill has come after a commit was announced that then did not land,
//! and one after a file put was announced that then did not land; it fails if that has not
//! happened in 40 kills. A kill does not stop the writer at once: it may finish the write it
//! announced first, so only the writes that did not land are counted.
//!
//! A kill leaves what the writer had handed the computer in the computer's cache, so it cannot
//! show that a commit reaches the disk before it returns: `src/tests.rs` shows that, by counting
//! the database's syncs.
//!
//! Transaction `n` first puts a file `files/n` of 512 KiB, then commits `head` = n, the row
//! `file/n` naming that file, the rows `n/0` to `n/63` of 16 KiB each (1 MiB in all, so a commit
//! is long enough to be killed inside), and a delete of `n-1/0`. A writer starts after the `head`
//! it finds, so a transaction whose commit did not land is written again, its file put again. So
//! after any kill, for the last transaction to land, `head`:
//! - every row of every transaction up to `head` is there and whole, but the `0` of each one
//!   before `head`, which the next deleted;
//! - no row of a later transaction is there: a commit lands whole or not at all;
//! - `head` is no lower than the last commit the writer said had returned;
//! - every file a landed commit names is there and whole: a file and the commit that names it
//!   never come apart;
//! - every file the writer said it put, in this run or an earlier one, is there and whole, every
//!   file there is whole, and none is of a transaction after `head + 1` (the one whose file was
//!   put and whose commit did not land);
//! - the file opens without the database's full repair, which reads the whole file: every write
//!   records what spares it (`begin_write` in src/lib.rs). A file written without that record and
//!   killed in a commit does need the full repair, which shows the check can see one.
//!
//! The writer is this file's own test binary, run on its one ignored test with `-q`: in its
//! default output the test runner, on one test thread, prints the test's name at the start of the
//! line the writer's first words then land on. And each wait for the writer's next words has a
//! deadline, so a writer that never says what the test waits for fails the test by name instead
//! of hanging it.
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
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

/// Where the writer writes; the test sets it, and without it the writer does nothing.
const FILE: &str = "KIT_STORE_LOCAL_CRASH_FILE";
/// Set, the writer opens the file, says so, and holds it, writing nothing, until it is killed.
const HOLD: &str = "KIT_STORE_LOCAL_CRASH_HOLD";
/// Set, the writer commits straight into the database, without the record that spares the full
/// repair, until it is killed.
const PLAIN: &str = "KIT_STORE_LOCAL_CRASH_PLAIN";
const ROWS: u64 = 64;
const ROW_BYTES: usize = 16 * 1024;
const FILE_BYTES: usize = 512 * 1024;
/// Kills at least this many times, half after a commit is announced and half after a file put
/// is...
const LEAST_KILLS: u64 = 4;
/// ...and on until one of each was announced and did not land, but no more than this many times.
const MOST_KILLS: u64 = 40;
/// The longest the test waits for the writer's next words; past it, the writer hangs.
const SILENCE: Duration = Duration::from_secs(120);

fn scope() -> Scope {
    Scope::Project(Id::parse("crash").unwrap())
}

fn row(n: u64, part: u64) -> Key {
    scope().table("row", &[&n.to_string(), &part.to_string()])
}

/// The row of transaction `n` that names its file.
fn naming(n: u64) -> Key {
    scope().table("file", &[&n.to_string()])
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
    if std::env::var_os(PLAIN).is_some() {
        commit_without_the_record(Path::new(&path));
    }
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
        let stored_as = format!("files/{n}");
        println!("filing {n}");
        files
            .put(&stored_as, bytes(n, ROWS, FILE_BYTES))
            .await
            .unwrap();
        println!("filed {n}");
        let mut txn = store.begin().await.unwrap();
        txn.put(scope().head(), n.to_string().into_bytes())
            .await
            .unwrap();
        txn.put(naming(n), stored_as.into_bytes()).await.unwrap();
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
    }
}

/// The writer as the database alone writes, for the check's negative control: commits of the
/// same size as the store's, without the record that spares the full repair, until it is killed.
fn commit_without_the_record(path: &Path) -> ! {
    let table: redb::TableDefinition<u64, &[u8]> = redb::TableDefinition::new("rows");
    let db = redb::Database::create(path).unwrap();
    println!("opened");
    let mut n: u64 = 0;
    loop {
        n += 1;
        let write = db.begin_write().unwrap();
        {
            let mut rows = write.open_table(table).unwrap();
            for part in 0..ROWS {
                rows.insert(n * ROWS + part, bytes(n, part, ROW_BYTES).as_slice())
                    .unwrap();
            }
        }
        println!("committing {n}");
        write.commit().unwrap();
        println!("committed {n}");
    }
}

/// Where to kill the writer: once it says it has opened the file (and holds it, writing nothing),
/// or once it announces the commit, or the file put, of transaction `n` or later; or once the
/// writer without the record announces its commit `n` or later.
#[derive(Clone, Copy, Debug)]
enum At {
    Opened,
    Commit(u64),
    File(u64),
    PlainCommit(u64),
}

/// What the writer said, up to the moment it was killed.
#[derive(Default)]
struct Said {
    committed: u64,
    /// The transactions whose file it said it had put.
    filed: Vec<u64>,
    /// The transaction whose commit or file put it had announced when it was killed.
    begun: u64,
}

/// Starts the writer on `path`, and kills it where `at` says. Fails, having killed it, if the
/// writer says nothing for [`SILENCE`], or stops by itself, before it gets there.
fn kill(path: &Path, at: At) -> Said {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "writer_to_be_killed",
            "--exact",
            "--ignored",
            "--nocapture",
            "-q",
        ])
        .env(FILE, path)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    match at {
        At::Opened => {
            command.env(HOLD, "1");
        }
        At::PlainCommit(_) => {
            command.env(PLAIN, "1");
        }
        At::Commit(_) | At::File(_) => {}
    }
    let mut writer = command.spawn().unwrap();
    // The writer's lines, read on a thread of their own, so that each wait for one has a deadline.
    let (tell, heard) = mpsc::channel();
    let stdout = writer.stdout.take().unwrap();
    std::thread::spawn(move || {
        for text in BufReader::new(stdout).lines().map_while(Result::ok) {
            if tell.send(text).is_err() {
                break;
            }
        }
    });
    let mut said = Said::default();
    loop {
        let line = match heard.recv_timeout(SILENCE) {
            Ok(line) => line,
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {
                writer.kill().unwrap();
                writer.wait().unwrap();
                panic!("the writer said nothing for {SILENCE:?} while the test waited for {at:?}");
            }
        };
        let mut words = line.split(' ');
        let (word, number) = (words.next(), words.next().and_then(|n| n.parse().ok()));
        let now = match (at, word, number) {
            (At::Opened, Some("opened"), _) => true,
            (At::Commit(from) | At::PlainCommit(from), Some("committing"), Some(n))
            | (At::File(from), Some("filing"), Some(n)) => {
                said.begun = n;
                n >= from
            }
            _ => false,
        };
        if now {
            writer.kill().unwrap();
            writer.wait().unwrap();
            return said;
        }
        match (word, number) {
            (Some("committed"), Some(n)) => said.committed = n,
            (Some("filed"), Some(n)) => said.filed.push(n),
            _ => {}
        }
    }
    let status = writer.wait().unwrap();
    panic!("the writer stopped by itself before {at:?}: {status}");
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
/// out; `put` is every transaction whose file the writer said it put, in any run.
async fn check(path: &Path, said: &Said, put: &[u64]) -> Found {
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

    let naming_rows = snapshot
        .scan(&scope().table_prefix("file", &[]))
        .await
        .unwrap();
    let mut named: Vec<_> = (1..=head)
        .map(|n| (naming(n), format!("files/{n}").into_bytes()))
        .collect();
    named.sort();
    assert!(
        naming_rows == named,
        "a row naming a file is missing, extra or wrong at head {head}"
    );
    let files = store.files();
    for (_, value) in &naming_rows {
        let stored_as = std::str::from_utf8(value).unwrap();
        let n: u64 = stored_as.trim_start_matches("files/").parse().unwrap();
        assert!(
            files.get(stored_as).await.ok() == Some(bytes(n, ROWS, FILE_BYTES)),
            "{stored_as}, which a landed commit names, is gone or not whole"
        );
    }

    let listed = files.list().await.unwrap();
    for n in put {
        assert!(listed.contains(&format!("files/{n}")), "file {n} is gone");
    }
    for path in &listed {
        let n: u64 = path.trim_start_matches("files/").parse().unwrap();
        assert!(
            n <= head + 1,
            "file {n} is there, after the head {head} and the transaction after it"
        );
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
        // After a whole transaction past the last head: the commit of the one after it, or its
        // file put.
        let at = if kills % 2 == 0 {
            At::Commit(head + 2)
        } else {
            At::File(head + 2)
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
            // Announced, and not landed.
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
        "none of {kills} kills came after a commit was announced that then did not land"
    );
    assert!(
        in_files > 0,
        "none of {kills} kills came after a file put was announced that then did not land"
    );
}

/// The check's negative control: a file whose writer did not record what spares the full repair,
/// killed once it has announced a commit, does need that repair, so `needs_full_repair` sees one.
#[test]
fn a_file_written_without_the_record_needs_a_full_repair_after_a_kill() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plain");
    let said = kill(&path, At::PlainCommit(2));
    assert_eq!(said.committed, 1, "the first commit returned");
    assert!(
        needs_full_repair(&path),
        "a file written without the record, killed in a commit, needs no full repair"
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
