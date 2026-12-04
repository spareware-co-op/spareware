//! A restore stopped part way leaves no row naming a file the store does not have, and run again it
//! finishes what the first began, to the whole backup; a store that holds anything but part of
//! that backup is refused, with nothing written. `src/backup.rs` says the order that keeps this:
//! every file, then the rows.
//!
//! The backup is made here: files `files/<n>`, each named by the row `<n>/file`, which sorts after
//! the rows `<n>/<part>` beside it, so the rows naming files are spread through the restore's
//! commits. A restore is stopped at a chosen write, a file put or a commit of rows: the stores it
//! writes to are wrapped so that the write it is to stop at never starts. The stop is forced, so
//! a restore that commits a row before the file it names fails here every time, whatever the timing.
//! - In memory, the stand-in for the shared store in the tests that need no database: stopped (its
//!   task dropped where it stands, as a kill stops it) before each write in turn, each time on a
//!   new store, then run again; and on one store, stopped after every write until a run finishes.
//! - On the local store, opened through `Store::open` as the program opens it: a second process,
//!   this test binary on its ignored `restorer_to_be_killed`, restores into the file and is killed
//!   the moment it has made one write, again and again until a run finishes. The test opens the
//!   file after each kill.
//! - On the shared store, the same, through `Store::open` on a running TiKV at `STACK_PD` that holds
//!   nothing, with its files in a folder of their own: `scripts/run-checklist.sh` runs it last,
//!   after a wipe.
//!
//! After each stop, every key and file the store holds is the backup's, byte for byte, and every
//! file a row there names is there and whole. After the run that finishes, the store's digest is
//! the source's, and a restore run again writes nothing.

// The server denies these outside tests (Cargo.toml). Tests may use them, as the geometry kernel's
// do: clippy.toml's allow-*-in-tests settings don't reach helpers outside `#[test]` functions, and
// a broken helper must stop the test loudly.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    reason = "tests; the rules are for the server's own code"
)]

use clap::Parser;
use flate2::Compression;
use flate2::write::GzEncoder;
use futures::future::BoxFuture;
use kit_core::Id;
use kit_ops::sha256_hex;
use kit_store::memory::{Fault, Memory, MemoryFiles};
use kit_store::{FileStore, Key, Kv, Pair, Prefix, Reader, Scope, StoreError, Txn};
use kit_store_tikv::Files;
use spare_server::backup;
use spare_server::settings::Settings;
use spare_server::store::{Store, StoreFiles};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;

/// The backup's name.
const NAME: &str = "kept";
/// How many files the backup holds, each named by one row.
const FILES: u64 = 6;
/// How many rows sit beside each row naming a file: 906 rows in all, four commits of a restore.
const PARTS: u64 = 150;
/// The restorer's backup folder, as an address; without it the restorer does nothing.
const BACKUP: &str = "SPARE_RESTORE_KILL_BACKUP";
/// The local store's file the restorer restores into...
const LOCAL: &str = "SPARE_RESTORE_KILL_LOCAL";
/// ...or, when that is unset, the folder of the shared store's files, as an address.
const SHARED_FILES: &str = "SPARE_RESTORE_KILL_SHARED_FILES";
/// The longest the test waits for the restorer's next words; past it, the restorer hangs.
const SILENCE: Duration = Duration::from_secs(120);

fn scope() -> Scope {
    Scope::Project(Id::parse("restore").unwrap())
}

fn part(n: u64, part: u64) -> Key {
    scope().table("r", &[&format!("{n:02}"), &format!("{part:03}")])
}

/// The row naming file `n`.
fn naming(n: u64) -> Key {
    scope().table("r", &[&format!("{n:02}"), "file"])
}

/// Bytes no other row or file has: its numbers, then a run that starts from them.
fn bytes(n: u64, part: u64, len: usize) -> Vec<u8> {
    let seed = n.wrapping_mul(1_000_003).wrapping_add(part);
    let mut out = format!("{n}/{part}:").into_bytes();
    out.extend((0..len - out.len()).map(|i| (seed.wrapping_add(i as u64) % 251) as u8));
    out
}

/// The server's settings, read from a command line, and from the environment, as the program
/// reads its own.
#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    settings: Settings,
}

fn url_of(folder: &Path) -> String {
    std::fs::create_dir_all(folder).unwrap();
    format!("file://{}", folder.to_str().unwrap())
}

/// The source store, what it holds, and its backup in a folder of its own.
struct Made {
    pairs: BTreeMap<Key, Vec<u8>>,
    files: BTreeMap<String, Vec<u8>>,
    digest: String,
    /// The backup's folder, as an address, and the folder's files.
    url: String,
    backups: Files,
    _dir: tempfile::TempDir,
}

/// Fills a store in memory with the rows and files the top of this file says, and backs it up.
async fn made() -> Made {
    let (kv, files) = (Memory::new(), MemoryFiles::default());
    let (mut pairs, mut kept) = (BTreeMap::new(), BTreeMap::new());
    let mut txn = kv.begin().await.unwrap();
    for n in 0..FILES {
        let path = format!("files/{n:02}");
        let mut rows: Vec<Pair> = (0..PARTS).map(|p| (part(n, p), bytes(n, p, 64))).collect();
        rows.push((naming(n), path.clone().into_bytes()));
        for (key, value) in rows {
            txn.put(key.clone(), value.clone()).await.unwrap();
            pairs.insert(key, value);
        }
        let file = bytes(n, PARTS, 3000);
        files.put(&path, file.clone()).await.unwrap();
        kept.insert(path, file);
    }
    txn.commit().await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let url = url_of(&dir.path().join("backups"));
    let backups = Files::open(&url).unwrap();
    backup::backup(&kv, &files, &backups, NAME).await.unwrap();
    Made {
        pairs,
        files: kept,
        digest: backup::digest(&kv, &files).await.unwrap(),
        url,
        backups,
        _dir: dir,
    }
}

/// The writes a restore makes, counted from 0; the one numbered `stop` never starts.
struct Writes {
    begun: AtomicU64,
    stop: u64,
    stopped: Notify,
    /// A write by someone else, done just before the restore's write of this number starts.
    beside: Mutex<Option<(u64, BoxFuture<'static, ()>)>>,
}

impl Writes {
    fn stopping_at(stop: u64) -> Arc<Self> {
        Arc::new(Self {
            begun: AtomicU64::new(0),
            stop,
            stopped: Notify::new(),
            beside: Mutex::new(None),
        })
    }

    /// Writes that never stop, with `beside` done just before the write numbered `at`.
    fn with_beside(at: u64, beside: BoxFuture<'static, ()>) -> Arc<Self> {
        Arc::new(Self {
            begun: AtomicU64::new(0),
            stop: u64::MAX,
            stopped: Notify::new(),
            beside: Mutex::new(Some((at, beside))),
        })
    }

    /// Lets the next write start, or, if it is the one to stop at, says so and never returns.
    async fn next(&self) {
        let n = self.begun.fetch_add(1, Ordering::SeqCst);
        let beside = self.beside.lock().unwrap().take_if(|(at, _)| *at == n);
        if let Some((_, beside)) = beside {
            beside.await;
        }
        if n == self.stop {
            println!("stopped before write {n}");
            self.stopped.notify_one();
            std::future::pending::<()>().await;
        }
    }
}

/// A store whose commits are counted by [`Writes`].
#[derive(Clone)]
struct Counted<K> {
    inner: K,
    writes: Arc<Writes>,
}

struct CountedTxn<T> {
    inner: T,
    writes: Arc<Writes>,
}

impl<K: Kv> Kv for Counted<K> {
    type Snapshot = K::Snapshot;
    type Txn = CountedTxn<K::Txn>;

    async fn snapshot(&self) -> Result<K::Snapshot, StoreError> {
        self.inner.snapshot().await
    }

    async fn begin(&self) -> Result<Self::Txn, StoreError> {
        Ok(CountedTxn {
            inner: self.inner.begin().await?,
            writes: self.writes.clone(),
        })
    }
}

impl<T: Txn> Reader for CountedTxn<T> {
    async fn get(&mut self, key: &Key) -> Result<Option<Vec<u8>>, StoreError> {
        self.inner.get(key).await
    }

    async fn scan(&mut self, prefix: &Prefix) -> Result<Vec<Pair>, StoreError> {
        self.inner.scan(prefix).await
    }

    async fn scan_between(&mut self, from: &Key, to: &Key) -> Result<Vec<Pair>, StoreError> {
        self.inner.scan_between(from, to).await
    }
}

impl<T: Txn> Txn for CountedTxn<T> {
    async fn put(&mut self, key: Key, value: Vec<u8>) -> Result<(), StoreError> {
        self.inner.put(key, value).await
    }

    async fn delete(&mut self, key: Key) -> Result<(), StoreError> {
        self.inner.delete(key).await
    }

    async fn commit(self) -> Result<(), StoreError> {
        self.writes.next().await;
        self.inner.commit().await
    }

    async fn rollback(self) -> Result<(), StoreError> {
        self.inner.rollback().await
    }
}

/// Files whose puts are counted by [`Writes`].
#[derive(Clone)]
struct CountedFiles<F> {
    inner: F,
    writes: Arc<Writes>,
}

impl<F: FileStore> FileStore for CountedFiles<F> {
    async fn put(&self, path: &str, bytes: Vec<u8>) -> Result<(), StoreError> {
        self.writes.next().await;
        self.inner.put(path, bytes).await
    }

    async fn get(&self, path: &str) -> Result<Vec<u8>, StoreError> {
        self.inner.get(path).await
    }

    async fn list(&self) -> Result<Vec<String>, StoreError> {
        self.inner.list().await
    }
}

/// Restores into `kv` and `files`, stopped before the write numbered `stop` as a kill stops it,
/// its task dropped where it stands. Whether it was stopped; if not, it finished.
async fn restore_stopped_at<K: Kv, F: FileStore>(
    kv: &K,
    files: &F,
    made: &Made,
    stop: u64,
) -> bool {
    let writes = Writes::stopping_at(stop);
    let kv = Counted {
        inner: kv.clone(),
        writes: writes.clone(),
    };
    let files = CountedFiles {
        inner: files.clone(),
        writes: writes.clone(),
    };
    tokio::select! {
        restored = backup::restore(&kv, &files, &made.backups, NAME) => {
            restored.unwrap();
            false
        }
        () = writes.stopped.notified() => true,
    }
}

/// How many writes a whole restore of the backup makes into a store that holds nothing.
async fn writes_of_a_whole_restore(made: &Made) -> u64 {
    let writes = Writes::stopping_at(u64::MAX);
    let kv = Counted {
        inner: Memory::new(),
        writes: writes.clone(),
    };
    let files = CountedFiles {
        inner: MemoryFiles::default(),
        writes: writes.clone(),
    };
    backup::restore(&kv, &files, &made.backups, NAME)
        .await
        .unwrap();
    let whole = writes.begun.load(Ordering::SeqCst);
    assert!(
        whole >= FILES + 3,
        "{whole} writes: the backup's {FILES} files and at least three commits of rows"
    );
    whole
}

/// What a restore stopped part way may leave: only the backup's keys and files, byte for byte,
/// and every file a row there names, there and whole. How many keys and files the store holds.
async fn check_part<K: Kv, F: FileStore>(kv: &K, files: &F, made: &Made) -> (usize, usize) {
    let mut snapshot = kv.snapshot().await.unwrap();
    let held = snapshot.scan(&Prefix::everything()).await.unwrap();
    for (key, value) in &held {
        assert!(
            made.pairs.get(key) == Some(value),
            "the store holds {key}, and not as the backup does"
        );
        if key.as_str().ends_with("/file") {
            let named = std::str::from_utf8(value).unwrap();
            assert!(
                files.get(named).await.ok().as_ref() == made.files.get(named),
                "{key} names {named}, which the store does not have whole"
            );
        }
    }
    let listed = files.list().await.unwrap();
    for path in &listed {
        assert!(
            files.get(path).await.ok().as_ref() == made.files.get(path),
            "the store holds the file {path}, and not as the backup does"
        );
    }
    (held.len(), listed.len())
}

/// A store that holds the whole backup: its digest is the source's, and a restore run again
/// finishes without a single write.
async fn check_whole<K: Kv, F: FileStore>(kv: &K, files: &F, made: &Made) {
    assert_eq!(
        backup::digest(kv, files).await.unwrap(),
        made.digest,
        "the store is not the whole backup"
    );
    assert!(
        !restore_stopped_at(kv, files, made, 0).await,
        "a finished restore, run again, wrote"
    );
    assert_eq!(backup::digest(kv, files).await.unwrap(), made.digest);
}

#[tokio::test]
async fn stopped_before_any_one_write_and_run_again_it_finishes() {
    let made = made().await;
    let whole = writes_of_a_whole_restore(&made).await;
    for stop in 0..whole {
        let (kv, files) = (Memory::new(), MemoryFiles::default());
        assert!(
            restore_stopped_at(&kv, &files, &made, stop).await,
            "the restore finished before write {stop}"
        );
        let (keys, put) = check_part(&kv, &files, &made).await;
        assert_eq!(
            (keys > 0, put > 0),
            (stop > FILES, stop > 0),
            "before write {stop}: {keys} keys and {put} files"
        );
        backup::restore(&kv, &files, &made.backups, NAME)
            .await
            .unwrap();
        check_whole(&kv, &files, &made).await;
    }
}

#[tokio::test]
async fn stopped_after_every_write_on_one_store_it_still_finishes() {
    let made = made().await;
    let whole = writes_of_a_whole_restore(&made).await;
    let (kv, files) = (Memory::new(), MemoryFiles::default());
    let mut stops = 0;
    let mut last = (0, 0);
    while restore_stopped_at(&kv, &files, &made, 1).await {
        stops += 1;
        assert!(stops < whole, "{stops} runs of one write each, of {whole}");
        let now = check_part(&kv, &files, &made).await;
        assert!(
            now != last && now.0 >= last.0 && now.1 >= last.1,
            "{now:?} after {last:?}"
        );
        last = now;
    }
    assert_eq!(
        stops,
        whole - 1,
        "one write a run, and the last run finished"
    );
    check_whole(&kv, &files, &made).await;
}

/// A commit that lands with its answer lost fails the restore, which, run again, finishes.
#[tokio::test]
async fn a_commit_whose_answer_was_lost_is_finished_by_running_again() {
    let made = made().await;
    let (kv, files) = (Memory::new(), MemoryFiles::default());
    kv.inject(Fault::LandsAnswerLost);
    let failed = backup::restore(&kv, &files, &made.backups, NAME).await;
    assert!(
        matches!(failed, Err(StoreError::Undetermined(_))),
        "{failed:?}"
    );
    let (keys, put) = check_part(&kv, &files, &made).await;
    assert_eq!(
        (keys, put),
        (256, FILES as usize),
        "every file, then one commit"
    );
    backup::restore(&kv, &files, &made.backups, NAME)
        .await
        .unwrap();
    check_whole(&kv, &files, &made).await;
}

/// A backup file in the middle of the manifest that doesn't match it, or is missing, stops the
/// restore before it writes anything, though the files before it are whole; with the file mended,
/// the restore run again finishes.
#[tokio::test]
async fn a_damaged_or_missing_backup_file_stops_the_restore_before_any_write() {
    let made = made().await;
    let at = format!("{NAME}/files/files/03");
    let good = made.backups.get(&at).await.unwrap();
    let on_disk = Path::new(made.url.trim_start_matches("file://")).join(&at);
    for damaged in [true, false] {
        if damaged {
            // Other bytes of the same length.
            let other = vec![9; good.len()];
            made.backups.put(&at, other).await.unwrap();
        } else {
            std::fs::remove_file(&on_disk).unwrap();
        }
        let (kv, files) = (Memory::new(), MemoryFiles::default());
        let failed = backup::restore(&kv, &files, &made.backups, NAME).await;
        if damaged {
            assert_eq!(
                failed,
                Err(StoreError::Damaged(
                    "backup kept: files/03 doesn't match the manifest".to_owned()
                ))
            );
        } else {
            assert!(
                matches!(&failed, Err(StoreError::Unavailable(said)) if said.contains("kept/files/files/03")),
                "{failed:?}"
            );
        }
        assert_eq!(
            check_part(&kv, &files, &made).await,
            (0, 0),
            "damaged {damaged}: the restore wrote"
        );
        made.backups.put(&at, good.clone()).await.unwrap();
        backup::restore(&kv, &files, &made.backups, NAME)
            .await
            .unwrap();
        check_whole(&kv, &files, &made).await;
    }
}

/// A store that holds what `meddle` puts there, beside part of the backup, is refused, saying
/// `why`, and the restore writes nothing.
async fn refused<M: std::future::Future<Output = ()>>(
    meddle: impl FnOnce(Memory, MemoryFiles) -> M,
    why: &str,
) {
    let made = made().await;
    let (kv, files) = (Memory::new(), MemoryFiles::default());
    assert!(restore_stopped_at(&kv, &files, &made, FILES + 1).await);
    meddle(kv.clone(), files.clone()).await;
    let before = backup::digest(&kv, &files).await.unwrap();
    let writes = Writes::stopping_at(u64::MAX);
    let counted = Counted {
        inner: kv.clone(),
        writes: writes.clone(),
    };
    let counted_files = CountedFiles {
        inner: files.clone(),
        writes: writes.clone(),
    };
    let restored = backup::restore(&counted, &counted_files, &made.backups, NAME).await;
    assert!(
        matches!(&restored, Err(StoreError::Damaged(said)) if said.contains(why)),
        "{restored:?}"
    );
    assert_eq!(
        writes.begun.load(Ordering::SeqCst),
        0,
        "the refused restore wrote"
    );
    assert_eq!(backup::digest(&kv, &files).await.unwrap(), before);
}

#[tokio::test]
async fn a_store_that_holds_a_key_the_backup_does_not_is_refused() {
    refused(
        |kv, _| async move {
            let mut txn = kv.begin().await.unwrap();
            txn.put(scope().head(), b"7".to_vec()).await.unwrap();
            txn.commit().await.unwrap();
        },
        "1 keys the backup does not, p:restore/head the first",
    )
    .await;
}

#[tokio::test]
async fn a_store_that_holds_a_key_of_the_backup_with_other_bytes_is_refused() {
    refused(
        |kv, _| async move {
            let mut txn = kv.begin().await.unwrap();
            // Other bytes of the same length, here and below.
            txn.put(part(0, 7), bytes(9, 9, 64)).await.unwrap();
            txn.commit().await.unwrap();
        },
        "the key p:restore/r/00/007 with other bytes than the backup's",
    )
    .await;
}

#[tokio::test]
async fn a_store_that_holds_a_key_of_the_backup_not_yet_restored_with_other_bytes_is_refused() {
    refused(
        |kv, _| async move {
            let mut txn = kv.begin().await.unwrap();
            txn.put(naming(5), b"files/09".to_vec()).await.unwrap();
            txn.commit().await.unwrap();
        },
        "the key p:restore/r/05/file with other bytes than the backup's",
    )
    .await;
}

#[tokio::test]
async fn a_store_that_holds_a_file_the_backup_does_not_is_refused() {
    refused(
        |_, files| async move {
            files.put("files/99", vec![9; 10]).await.unwrap();
        },
        "the file files/99, which the backup does not",
    )
    .await;
}

#[tokio::test]
async fn a_store_that_holds_a_file_of_the_backup_with_other_bytes_is_refused() {
    refused(
        |_, files| async move {
            files.put("files/02", vec![9; 3000]).await.unwrap();
        },
        "the file files/02 with other bytes than the backup's",
    )
    .await;
}

/// A key file of these lines, gzip'd as a backup writes it.
fn key_file(lines: &[&[u8]]) -> Vec<u8> {
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    for line in lines {
        gz.write_all(line).unwrap();
        gz.write_all(b"\n").unwrap();
    }
    gz.finish().unwrap()
}

/// A line of a key file: the key `p:restore/<key>` and its value in base64.
fn line(key: &str, value: &str) -> String {
    format!("{{\"k\":\"p:restore/{key}\",\"v\":\"{value}\"}}")
}

/// The one file of the backups below, and its bytes.
const ONE_FILE: (&str, &[u8]) = ("files/one", b"one file");

/// A manifest of the backups below: `pairs` keys, a key file of this hash, and [`ONE_FILE`].
fn manifest(pairs: usize, kv_sha256: &str) -> Vec<u8> {
    let (path, bytes) = ONE_FILE;
    format!(
        "{{\"pairs\":{pairs},\"kv_sha256\":\"{kv_sha256}\",\"files\":[[\"{path}\",\"{}\"]]}}",
        sha256_hex(bytes)
    )
    .into_bytes()
}

/// Writes the backup `bad` with this manifest and key file, and [`ONE_FILE`], into `backups`, and
/// restores it into a store that holds nothing. What the restore said; it must have written nothing.
async fn restore_bad(backups: &Files, written: Vec<u8>, keys: Vec<u8>) -> StoreError {
    let (path, bytes) = ONE_FILE;
    backups.put("bad/manifest.json", written).await.unwrap();
    backups.put("bad/kv.jsonl.gz", keys).await.unwrap();
    backups
        .put(&format!("bad/files/{path}"), bytes.to_vec())
        .await
        .unwrap();
    let (kv, files) = (Memory::new(), MemoryFiles::default());
    let refused = backup::restore(&kv, &files, backups, "bad")
        .await
        .unwrap_err();
    assert!(kv.keys().is_empty(), "{refused:?}: a key was written");
    assert_eq!(
        files.list().await.unwrap(),
        Vec::<String>::new(),
        "{refused:?}: a file was written"
    );
    refused
}

/// A backup whose own files don't add up is refused before anything is written, naming the
/// backup: a manifest that can't be read, a key file that doesn't match the manifest, and one with
/// fewer keys than the manifest says.
#[tokio::test]
async fn a_backup_that_does_not_match_its_manifest_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let backups = Files::open(&url_of(dir.path())).unwrap();
    // "Nw==" is "7" in base64.
    let whole = key_file(&[line("head", "Nw==").as_bytes()]);

    let refused = restore_bad(&backups, b"not a manifest".to_vec(), whole.clone()).await;
    assert!(
        matches!(&refused, StoreError::Damaged(said)
            if said.starts_with("backup bad: its manifest can't be read: expected")),
        "{refused:?}"
    );
    let cases = [
        (
            manifest(1, "0000"),
            "backup bad: its key file doesn't match the manifest",
        ),
        (
            manifest(2, &sha256_hex(&whole)),
            "backup bad: 1 keys, manifest says 2",
        ),
    ];
    for (written, said) in cases {
        assert_eq!(
            restore_bad(&backups, written, whole.clone()).await,
            StoreError::Damaged(said.to_owned())
        );
    }

    // The same backup, whole and matching its manifest, restores.
    backups
        .put("bad/manifest.json", manifest(1, &sha256_hex(&whole)))
        .await
        .unwrap();
    let (kv, files) = (Memory::new(), MemoryFiles::default());
    backup::restore(&kv, &files, &backups, "bad").await.unwrap();
    let mut snapshot = kv.snapshot().await.unwrap();
    assert_eq!(snapshot.get(&scope().head()).await, Ok(Some(b"7".to_vec())));
    let (path, bytes) = ONE_FILE;
    assert_eq!(files.get(path).await.unwrap(), bytes);
}

/// A line of the key file that can't be read is refused, naming the backup and the line, before
/// anything is written: a value that is no base64 ("!"), a line that is no JSON, and one that is no
/// UTF-8, each in a key file that matches its manifest.
#[tokio::test]
async fn a_key_file_line_that_cannot_be_read_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let backups = Files::open(&url_of(dir.path())).unwrap();
    let no_base64 = line("tail", "!");
    let cases: [(&[u8], &str); 3] = [
        (no_base64.as_bytes(), "Invalid symbol 33, offset 0."),
        (b"not a line of a backup", "expected"),
        (b"\xff\xfe", "stream did not contain valid UTF-8"),
    ];
    for (second, why) in cases {
        let head = line("head", "Nw==");
        let last = line("z", "Nw==");
        let lines = key_file(&[head.as_bytes(), second, last.as_bytes()]);
        let kv_sha256 = sha256_hex(&lines);
        let refused = restore_bad(&backups, manifest(3, &kv_sha256), lines).await;
        let named = "backup bad: line 2 of its key file can't be read: ";
        assert!(
            matches!(&refused, StoreError::Damaged(said)
                if said.starts_with(named) && said.contains(why)),
            "{refused:?}"
        );
    }
}

/// A write by someone else, as a server beside the restore makes one: `key` set to `value`, or
/// taken away when there is none.
fn row_beside<K: Kv>(kv: &K, key: Key, value: Option<&[u8]>) -> BoxFuture<'static, ()> {
    let (kv, value) = (kv.clone(), value.map(<[u8]>::to_vec));
    Box::pin(async move {
        let mut txn = kv.begin().await.unwrap();
        match value {
            Some(value) => txn.put(key, value).await.unwrap(),
            None => txn.delete(key).await.unwrap(),
        }
        txn.commit().await.unwrap();
    })
}

/// A file put by someone else beside the restore.
fn file_beside<F: FileStore>(files: &F, path: &str, bytes: &[u8]) -> BoxFuture<'static, ()> {
    let (files, path, bytes) = (files.clone(), path.to_owned(), bytes.to_vec());
    Box::pin(async move { files.put(&path, bytes).await.unwrap() })
}

/// Files that lose one, once told to: a file taken away from the store by someone else.
#[derive(Clone)]
struct Losing<F> {
    inner: F,
    lost: Arc<Mutex<Option<String>>>,
}

impl<F: FileStore> FileStore for Losing<F> {
    async fn put(&self, path: &str, bytes: Vec<u8>) -> Result<(), StoreError> {
        self.inner.put(path, bytes).await
    }

    async fn get(&self, path: &str) -> Result<Vec<u8>, StoreError> {
        if self.lost.lock().unwrap().as_deref() == Some(path) {
            return Err(StoreError::Unavailable(format!("no file {path}")));
        }
        self.inner.get(path).await
    }

    async fn list(&self) -> Result<Vec<String>, StoreError> {
        let lost = self.lost.lock().unwrap().clone();
        let mut listed = self.inner.list().await?;
        listed.retain(|path| Some(path) != lost.as_ref());
        Ok(listed)
    }
}

/// Restores with `beside` done just before the restore's write numbered `at` starts.
async fn restore_beside<K: Kv, F: FileStore>(
    kv: &K,
    files: &F,
    made: &Made,
    at: u64,
    beside: BoxFuture<'static, ()>,
) -> Result<(), StoreError> {
    let writes = Writes::with_beside(at, beside);
    let kv = Counted {
        inner: kv.clone(),
        writes: writes.clone(),
    };
    let files = CountedFiles {
        inner: files.clone(),
        writes,
    };
    backup::restore(&kv, &files, &made.backups, NAME).await
}

async fn value_of<K: Kv>(kv: &K, key: &Key) -> Option<Vec<u8>> {
    kv.snapshot().await.unwrap().get(key).await.unwrap()
}

/// Whether `result` is the failure of a restore whose store was written beside it, saying `what`.
fn changed(result: &Result<(), StoreError>, what: &str) -> bool {
    let said = format!(
        "the store changed while backup {NAME} was restored, so the restore is not done: the \
         store {what}"
    );
    matches!(result, Err(StoreError::Damaged(text)) if *text == said)
}

/// Writes landing beside a restore, after it first read the store and before it is done, forced
/// by its count of writes, each on a new store from `fresh`. None is overwritten, and the restore
/// says it is done only when the store is the backup. The restore's writes into a store that holds
/// nothing are its files, numbered from 0, then its commits of rows. Every "other bytes" below are
/// as long as the backup's, so a store that compared lengths only would fail here.
async fn writes_beside_a_restore<K, F, Fresh>(mut fresh: impl FnMut(&'static str) -> Fresh)
where
    K: Kv,
    F: FileStore,
    Fresh: std::future::Future<Output = (K, F)>,
{
    let made = made().await;
    rows_written_beside_a_restore(&made, &mut fresh).await;
    files_written_beside_a_restore(&made, &mut fresh).await;
}

/// Rows written beside a restore, as [`writes_beside_a_restore`] says.
async fn rows_written_beside_a_restore<K, F, Fresh>(
    made: &Made,
    fresh: &mut impl FnMut(&'static str) -> Fresh,
) where
    K: Kv,
    F: FileStore,
    Fresh: std::future::Future<Output = (K, F)>,
{
    let (last_file, first_commit) = (FILES - 1, FILES);
    let other_row = bytes(9, 9, 64);

    // A row the restore is still to write, written with other bytes: its batch stops the restore,
    // having written nothing, and no later batch lands. Run again, the restore refuses the store.
    let (kv, files) = fresh("other-bytes").await;
    let beside = row_beside(&kv, naming(2), Some(b"files/09"));
    let done = restore_beside(&kv, &files, made, last_file, beside).await;
    assert!(
        changed(
            &done,
            "holds the key p:restore/r/02/file with other bytes than the backup's, written after \
             the restore first read the store"
        ),
        "{done:?}"
    );
    assert_eq!(
        value_of(&kv, &naming(2)).await,
        Some(b"files/09".to_vec()),
        "the write beside the restore was overwritten"
    );
    assert_eq!(value_of(&kv, &part(0, 0)).await, Some(bytes(0, 0, 64)));
    assert_eq!(value_of(&kv, &part(1, 140)).await, None, "its batch landed");
    assert_eq!(
        value_of(&kv, &part(4, 0)).await,
        None,
        "a later batch landed"
    );
    let before = backup::digest(&kv, &files).await.unwrap();
    let again = backup::restore(&kv, &files, &made.backups, NAME).await;
    assert!(
        matches!(&again, Err(StoreError::Damaged(said)) if said.starts_with(
            "the store holds the key p:restore/r/02/file with other bytes than the backup's; \
             restoring backup kept needs"
        )),
        "{again:?}"
    );
    assert_eq!(backup::digest(&kv, &files).await.unwrap(), before);

    // One written with the backup's own bytes is left as it is, and the restore finishes.
    let (kv, files) = fresh("same-bytes").await;
    let beside = row_beside(&kv, naming(2), Some(b"files/02"));
    restore_beside(&kv, &files, made, last_file, beside)
        .await
        .unwrap();
    check_whole(&kv, &files, made).await;

    // One written after its batch read the store makes that batch's commit conflict: nothing of
    // the batch lands.
    let (kv, files) = fresh("under-a-batch").await;
    let beside = row_beside(&kv, part(0, 7), Some(other_row.as_slice()));
    let done = restore_beside(&kv, &files, made, first_commit, beside).await;
    assert_eq!(done, Err(StoreError::Conflict));
    assert_eq!(value_of(&kv, &part(0, 7)).await, Some(other_row.clone()));
    assert_eq!(value_of(&kv, &part(0, 0)).await, None, "the batch landed");

    // A row the backup does not hold, added: kept, and the restore is not done.
    let (kv, files) = fresh("added").await;
    let beside = row_beside(&kv, scope().head(), Some(b"7"));
    let done = restore_beside(&kv, &files, made, last_file, beside).await;
    assert!(
        changed(
            &done,
            "holds 1 keys the backup does not, p:restore/head the first"
        ),
        "{done:?}"
    );
    assert_eq!(value_of(&kv, &scope().head()).await, Some(b"7".to_vec()));

    // A row changed to other bytes after its batch landed: kept, and the restore is not done.
    let (kv, files) = fresh("changed").await;
    let beside = row_beside(&kv, part(0, 7), Some(other_row.as_slice()));
    let done = restore_beside(&kv, &files, made, first_commit + 1, beside).await;
    assert!(
        changed(
            &done,
            "holds the key p:restore/r/00/007 with other bytes than the backup's"
        ),
        "{done:?}"
    );
    assert_eq!(value_of(&kv, &part(0, 7)).await, Some(other_row.clone()));

    // A row taken away after its batch landed: the restore is not done.
    let (kv, files) = fresh("taken").await;
    let beside = row_beside(&kv, part(0, 7), None);
    let done = restore_beside(&kv, &files, made, first_commit + 1, beside).await;
    assert!(
        changed(&done, "lacks the key p:restore/r/00/007"),
        "{done:?}"
    );
}

/// Files written beside a restore, as [`writes_beside_a_restore`] says.
async fn files_written_beside_a_restore<K, F, Fresh>(
    made: &Made,
    fresh: &mut impl FnMut(&'static str) -> Fresh,
) where
    K: Kv,
    F: FileStore,
    Fresh: std::future::Future<Output = (K, F)>,
{
    let first_commit = FILES;
    let other_file = vec![9; made.files["files/03"].len()];

    // A file the restore is still to put, put with other bytes: read just before its put, it stops
    // the restore, kept, and no row is written.
    let (kv, files) = fresh("file-before-its-put").await;
    let beside = file_beside(&files, "files/03", &other_file);
    let done = restore_beside(&kv, &files, made, 2, beside).await;
    assert!(
        changed(
            &done,
            "holds the file files/03 with other bytes than the backup's, written after the \
             restore first read the store"
        ),
        "{done:?}"
    );
    assert_eq!(files.get("files/03").await.unwrap(), other_file);
    assert!(files.get("files/04").await.is_err(), "a later file was put");
    assert_eq!(value_of(&kv, &part(0, 0)).await, None, "a row was written");

    // One put with the backup's own bytes is left as it is, and the restore finishes.
    let (kv, files) = fresh("file-same-bytes").await;
    let beside = file_beside(&files, "files/03", &made.files["files/03"]);
    restore_beside(&kv, &files, made, 2, beside).await.unwrap();
    check_whole(&kv, &files, made).await;

    // A file put with other bytes after the restore put it: kept, and the restore is not done.
    let (kv, files) = fresh("file").await;
    let beside = file_beside(&files, "files/03", &other_file);
    let done = restore_beside(&kv, &files, made, first_commit, beside).await;
    assert!(
        changed(
            &done,
            "holds the file files/03 with other bytes than the backup's"
        ),
        "{done:?}"
    );
    assert_eq!(files.get("files/03").await.unwrap(), other_file);

    // A file the backup does not hold, added: kept, and the restore is not done.
    let (kv, files) = fresh("file-added").await;
    let beside = file_beside(&files, "files/99", b"new");
    let done = restore_beside(&kv, &files, made, first_commit, beside).await;
    assert!(
        changed(&done, "holds the file files/99, which the backup does not"),
        "{done:?}"
    );
    assert_eq!(files.get("files/99").await.unwrap(), b"new".to_vec());

    // A file taken away after the restore put it: the restore is not done.
    let (kv, files) = fresh("file-taken").await;
    let lost = Arc::new(Mutex::new(None));
    let losing = Losing {
        inner: files,
        lost: lost.clone(),
    };
    let beside: BoxFuture<'static, ()> = Box::pin(async move {
        *lost.lock().unwrap() = Some("files/03".to_owned());
    });
    let done = restore_beside(&kv, &losing, made, first_commit, beside).await;
    assert!(changed(&done, "lacks the file files/03"), "{done:?}");
}

#[tokio::test]
async fn writes_beside_a_restore_in_memory_are_never_overwritten() {
    writes_beside_a_restore(|_| async { (Memory::new(), MemoryFiles::default()) }).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn writes_beside_a_restore_on_the_local_store_are_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    writes_beside_a_restore(|case| {
        let target = Target::Local(dir.path().join(case));
        async move { target.open().await }
    })
    .await;
}

/// Where the restorer restores: the local store's file, or the shared store with its files in a
/// folder, at this address.
enum Target {
    Local(PathBuf),
    Shared(String),
}

impl Target {
    /// The store and its files, opened as the program opens them.
    async fn open(&self) -> (Store, StoreFiles) {
        let args = match self {
            Self::Local(path) => ["--local-store", path.to_str().unwrap()],
            Self::Shared(url) => ["--files-url", url.as_str()],
        };
        let settings = Cli::try_parse_from(std::iter::once("spare-server").chain(args))
            .unwrap()
            .settings;
        let (store, files) = Store::open(&settings).await.unwrap();
        match self {
            Self::Local(_) => assert!(matches!(store, Store::Local(_)), "the local store"),
            Self::Shared(_) => assert!(
                matches!(store, Store::Shared(_)),
                "the shared store: STACK_LOCAL_STORE must be unset"
            ),
        }
        (store, files)
    }
}

/// The restorer the tests below start and kill. Run on its own (the test runner's `--ignored`),
/// with no backup named, it does nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "the restorer the tests below start and kill"]
async fn restorer_to_be_killed() {
    let Ok(url) = std::env::var(BACKUP) else {
        return;
    };
    let target = match std::env::var_os(LOCAL) {
        Some(path) => Target::Local(path.into()),
        None => Target::Shared(std::env::var(SHARED_FILES).unwrap()),
    };
    let (store, files) = target.open().await;
    let writes = Writes::stopping_at(1);
    let kv = Counted {
        inner: store,
        writes: writes.clone(),
    };
    let files = CountedFiles {
        inner: files,
        writes,
    };
    let backups = Files::open(&url).unwrap();
    backup::restore(&kv, &files, &backups, NAME).await.unwrap();
    println!("finished");
}

/// Starts the restorer on `target`, and kills it the moment it says it has stopped, having made
/// one write. Whether it was killed; if not, it finished. Fails, having killed it, if the restorer
/// says nothing for [`SILENCE`], or ends without finishing.
fn restore_killed_after_one_write(target: &Target, made: &Made) -> bool {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "restorer_to_be_killed",
            "--exact",
            "--ignored",
            "--nocapture",
            "-q",
        ])
        .env(BACKUP, &made.url)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    match target {
        Target::Local(path) => command.env(LOCAL, path),
        Target::Shared(url) => command.env_remove(LOCAL).env(SHARED_FILES, url),
    };
    let mut restorer = command.spawn().unwrap();
    // The restorer's lines, read on a thread of their own, so that each wait for one has a
    // deadline.
    let (tell, heard) = mpsc::channel();
    let stdout = restorer.stdout.take().unwrap();
    std::thread::spawn(move || {
        for text in BufReader::new(stdout).lines().map_while(Result::ok) {
            if tell.send(text).is_err() {
                break;
            }
        }
    });
    loop {
        match heard.recv_timeout(SILENCE) {
            Ok(line) if line.starts_with("stopped before write 1") => {
                restorer.kill().unwrap();
                restorer.wait().unwrap();
                return true;
            }
            Ok(line) if line == "finished" => {
                assert!(restorer.wait().unwrap().success());
                return false;
            }
            Ok(_) => {}
            Err(RecvTimeoutError::Disconnected) => {
                panic!("the restorer ended by itself: {}", restorer.wait().unwrap());
            }
            Err(RecvTimeoutError::Timeout) => {
                restorer.kill().unwrap();
                restorer.wait().unwrap();
                panic!("the restorer said nothing for {SILENCE:?}");
            }
        }
    }
}

/// On `target`, which must hold nothing: the restore killed after every write, run again each
/// time, until a run finishes; then the whole backup is there.
async fn killed_after_every_write(target: &Target) {
    let made = made().await;
    let whole = writes_of_a_whole_restore(&made).await;
    {
        let (store, files) = target.open().await;
        let mut snapshot = store.snapshot().await.unwrap();
        let keys = snapshot.scan(&Prefix::everything()).await.unwrap().len();
        let held = files.list().await.unwrap().len();
        assert_eq!(
            (keys, held),
            (0, 0),
            "this test needs a store that holds nothing"
        );
    }
    let mut kills = 0;
    let mut last = (0, 0);
    while restore_killed_after_one_write(target, &made) {
        kills += 1;
        assert!(kills < whole, "{kills} runs of one write each, of {whole}");
        let (store, files) = target.open().await;
        let now = check_part(&store, &files, &made).await;
        assert!(
            now != last && now.0 >= last.0 && now.1 >= last.1,
            "{now:?} after {last:?}"
        );
        last = now;
    }
    assert_eq!(
        kills,
        whole - 1,
        "one write a run, and the last run finished"
    );
    let (store, files) = target.open().await;
    check_whole(&store, &files, &made).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn on_the_local_store_killed_after_every_write_it_still_finishes() {
    let dir = tempfile::tempdir().unwrap();
    killed_after_every_write(&Target::Local(dir.path().join("store"))).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs a running TiKV that holds nothing: scripts/run-checklist.sh runs it after a wipe"]
async fn on_the_shared_store_killed_after_every_write_it_still_finishes() {
    let dir = tempfile::tempdir().unwrap();
    killed_after_every_write(&Target::Shared(url_of(dir.path()))).await;
}
