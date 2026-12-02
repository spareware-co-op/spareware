//! A writer killed in the middle of a write loses nothing it committed and leaves nothing half
//! written. The test starts a second process, the writer, which commits transaction after
//! transaction into one file and says so after each commit returns; it kills that process while a
//! commit is under way, opens the file, and reads every row and file back. Five times over on the
//! same file, so each opening also follows a kill.
//!
//! Each transaction `n` writes `head` = n, the rows `n/0` to `n/63` of 16 KiB each (1 MiB in all,
//! so a commit is long enough to be killed inside), and deletes `n-1/0`; then a file `files/n` of
//! 256 KiB is put. So after any kill, for the last transaction to land, `head`:
//! - every row of every transaction up to `head` is there and whole, but the `0` of each one
//!   before `head`, which the next deleted;
//! - no row of a later transaction is there: a commit lands whole or not at all;
//! - `head` is no lower than the last commit the writer said had returned;
//! - every file the writer said it put is there and whole, and every file there is whole.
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
use std::process::{Command, Stdio};

/// Where the writer writes; the test sets it, and without it the writer does nothing.
const FILE: &str = "KIT_STORE_LOCAL_CRASH_FILE";
const ROWS: u64 = 64;
const ROW_BYTES: usize = 16 * 1024;
const FILE_BYTES: usize = 256 * 1024;
const KILLS: u64 = 5;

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
#[ignore = "the writer a_writer_killed_mid_write_loses_nothing_committed starts and kills"]
async fn writer_to_be_killed() {
    let Ok(path) = std::env::var(FILE) else {
        return;
    };
    let store = Local::open(path).await.unwrap();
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
        files
            .put(&format!("files/{n}"), bytes(n, ROWS, FILE_BYTES))
            .await
            .unwrap();
        println!("filed {n}");
    }
}

/// What the writer said, up to the moment it was killed.
#[derive(Default)]
struct Said {
    committed: u64,
    filed: u64,
}

/// Starts the writer on `path`, waits until it says it is committing transaction `at` or later,
/// and kills it there.
fn kill_mid_commit(path: &std::path::Path, at: u64) -> Said {
    let mut writer = Command::new(std::env::current_exe().unwrap())
        .args(["writer_to_be_killed", "--exact", "--ignored", "--nocapture"])
        .env(FILE, path)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut said = Said::default();
    let mut killed = false;
    let lines = BufReader::new(writer.stdout.take().unwrap()).lines();
    for line in lines {
        let line = line.unwrap();
        let mut words = line.split(' ');
        let (word, number) = (words.next(), words.next().and_then(|n| n.parse().ok()));
        match (word, number) {
            (Some("committing"), Some(n)) if n >= at => {
                writer.kill().unwrap();
                killed = true;
                break;
            }
            (Some("committed"), Some(n)) => said.committed = n,
            (Some("filed"), Some(n)) => said.filed = n,
            _ => {}
        }
    }
    let status = writer.wait().unwrap();
    assert!(killed, "the writer stopped by itself before {at}: {status}");
    said
}

/// Opens the file and checks everything the head of this file says, as the top of this file sets
/// out. Returns the head.
async fn check(path: &std::path::Path, said: &Said) -> u64 {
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
    assert!(rows == wanted, "a row is missing, extra or not whole at head {head}");

    let files = store.files();
    let listed = files.list().await.unwrap();
    for n in 1..=said.filed {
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
    head
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_writer_killed_mid_write_loses_nothing_committed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    let mut head = 0;
    for kill in 1..=KILLS {
        // Further each time: the next kill comes a few commits after the last one landed.
        let said = kill_mid_commit(&path, head + 3 + kill);
        let now = check(&path, &said).await;
        assert!(now >= head, "the head went back from {head} to {now}");
        head = now;
    }
    assert!(head >= KILLS * 3, "the writer got only to {head}");
}
