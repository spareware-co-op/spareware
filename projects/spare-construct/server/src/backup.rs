//! Backup and restore: every key from one snapshot, plus every file, written somewhere else.
//! The format is plain gzip'd JSON lines, readable without this program. A real cloud would use
//! TiKV's own `br` tool for speed; this is enough to prove a server can be lost and rebuilt.
//!
//! These are operators' tools, run on the server with the store's own credentials, so they go
//! round the edit log by design (note K08).
//!
//! A restore puts every file before any row, the order the server keeps everywhere else (a file,
//! then the row naming it: construct-regen's `place_bytes`, the service's `publish`). So a restore
//! stopped at any point, killed or failed, leaves no row naming a file the store does not have.
//! It restores into a store that holds nothing, or only part of the same backup: what a restore of
//! it stopped part way put there. Run again, it puts what is missing, files first, and leaves what
//! is there; run again after it finished, it changes nothing. A store that holds anything else, a
//! key or a file the backup does not hold, or one it holds with other bytes, is refused before
//! anything is written. So is a backup that doesn't match itself: its manifest, its key file and
//! every file the store lacks are read and checked before the first write. `tests/restore.rs`
//! kills one after each write, on the shared store and on the local store, and runs it again.
//!
//! Part of the same backup is all a restore can tell from the store, so a store that lost some of
//! the backup's keys or files to work done since a restore finished, and gained or changed
//! nothing, is taken for part of the backup: run again, the restore puts them back.
//!
//! A restore never overwrites a key or a file written beside it with other bytes, even with a
//! server running beside it (the shared store's commands run beside one), though reading the store
//! and writing it are not one transaction:
//! - Each commit of rows first reads, in its own transaction, the keys it writes, and writes only
//!   those the store lacks. A key written meanwhile with other bytes than the backup's stops the
//!   restore, and one written after that read makes the commit conflict. A key the store lacked at
//!   the restore's first read, written meanwhile and taken away again before its commit, is lacked
//!   once more, and put back.
//! - Each file is read just before it is put, and put only if the store lacks it: one written
//!   meanwhile with other bytes stops the restore. Files have no transactions, so one written
//!   between that read and the put would be overwritten, but the server names its files by their
//!   content (`place_bytes`, `publish`), so such a file holds the backup's bytes. The stores answer
//!   a file they lack and a read that failed alike, so a file that can't be read is put.
//! - Before it says it is done, it reads the whole store again, every file's bytes included, and
//!   fails unless the store is the backup, byte for byte: a row or file added, changed or taken
//!   away meanwhile is kept, and named, a file the backup lacks as "the store holds the file
//!   `<path>`, which the backup does not". Run again, the restore refuses such a store, unless all
//!   that changed was taken away, which it puts back.
//!
//! `tests/restore.rs` lands a write between the restore's first read and its writes, forced by its
//! count of the restore's writes, on the test store and on the local store; not on the shared one.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use kit_ops::sha256_hex;
use kit_store::{FileStore, Key, Kv, Pair, Prefix, Reader, StoreError, Txn};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Write};

/// The most rows a restore commits at once.
const RESTORE_BATCH: usize = 256;

#[derive(Serialize, Deserialize)]
struct Line {
    k: String,
    v: String,
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    pairs: usize,
    kv_sha256: String,
    files: Vec<(String, String)>,
}

fn damaged(e: impl std::fmt::Display) -> StoreError {
    StoreError::Damaged(e.to_string())
}

/// Writes every key from one snapshot, and every file, under `name` in `target`, with a manifest
/// of what it wrote and their hashes.
///
/// # Errors
///
/// A [`StoreError`] when either store fails.
pub async fn backup<K: Kv, F: FileStore, T: FileStore>(
    kv: &K,
    files: &F,
    target: &T,
    name: &str,
) -> Result<(), StoreError> {
    let mut snapshot = kv.snapshot().await?;
    let pairs = snapshot.scan(&Prefix::everything()).await?;
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    for (key, value) in &pairs {
        let line = Line {
            k: key.as_str().to_owned(),
            v: STANDARD.encode(value),
        };
        serde_json::to_writer(&mut gz, &line).map_err(damaged)?;
        gz.write_all(b"\n").map_err(damaged)?;
    }
    let bytes = gz.finish().map_err(damaged)?;
    let kv_sha256 = sha256_hex(&bytes);
    target.put(&format!("{name}/kv.jsonl.gz"), bytes).await?;

    let mut copied = Vec::new();
    for path in files.list().await? {
        let bytes = files.get(&path).await?;
        copied.push((path.clone(), sha256_hex(&bytes)));
        target.put(&format!("{name}/files/{path}"), bytes).await?;
    }

    let manifest = Manifest {
        pairs: pairs.len(),
        kv_sha256,
        files: copied,
    };
    let body = serde_json::to_vec_pretty(&manifest).map_err(damaged)?;
    target.put(&format!("{name}/manifest.json"), body).await?;
    println!(
        "backup {name}: {} keys, {} files",
        manifest.pairs,
        manifest.files.len()
    );
    Ok(())
}

/// Restores a backup into a store that holds nothing, or only part of the same backup (what a
/// restore of it stopped part way put there): every file first, then the rows, so the store never
/// holds a row naming a file it does not have. Run again after it was stopped, it finishes what the
/// first began; run again after it finished, it changes nothing. It never overwrites a key or a
/// file written beside it with other bytes, even with a server writing beside it; the top of this
/// file says how, and what it puts back.
///
/// # Errors
///
/// A [`StoreError`] when the store holds a key or a file the backup does not, or one of the
/// backup's with other bytes, or the backup doesn't match its manifest, before anything is
/// written; when a key or a file the restore is to write was written with other bytes meanwhile,
/// or a commit conflicts with a write beside it; when the store is not the backup at the end; or
/// when either store fails.
pub async fn restore<K: Kv, F: FileStore, S: FileStore>(
    kv: &K,
    files: &F,
    source: &S,
    name: &str,
) -> Result<(), StoreError> {
    let manifest = source.get(&format!("{name}/manifest.json")).await?;
    let manifest: Manifest = serde_json::from_slice(&manifest)
        .map_err(|e| damaged(format!("backup {name}: its manifest can't be read: {e}")))?;
    let bytes = source.get(&format!("{name}/kv.jsonl.gz")).await?;
    if sha256_hex(&bytes) != manifest.kv_sha256 {
        return Err(damaged(format!(
            "backup {name}: its key file doesn't match the manifest"
        )));
    }
    let backup = read_rows(name, manifest.pairs, &bytes)?;

    let refuse = |what: &str| not_only_the_backup(name, what);
    let held = kv.snapshot().await?.scan(&Prefix::everything()).await?;
    let rows = rows_lacking(&backup, held, refuse)?;
    let to_put = files_lacking(&manifest.files, files, &refuse).await?;
    let rows_held = backup.len().saturating_sub(rows.len());
    let files_held = manifest.files.len().saturating_sub(to_put.len());

    // Every file the store lacks is read from the backup and checked before the first is put, so
    // a damaged or missing one writes nothing. They are read again to be put, one at a time, so no
    // more than one is held at once.
    for (path, sha256) in &to_put {
        backup_file(source, name, path, sha256).await?;
    }
    // Every file before any row: any row may name any file.
    for (path, sha256) in to_put {
        let bytes = backup_file(source, name, path, sha256).await?;
        put_lacking(files, name, path, bytes).await?;
    }
    let mut rest = rows.as_slice();
    while let [(first, _), ..] = rest {
        let (batch, after) = rest.split_at(RESTORE_BATCH.min(rest.len()));
        write_batch(kv, name, first, batch).await?;
        rest = after;
    }
    finished(kv, files, name, &backup, &manifest.files).await?;
    println!(
        "restored {name}: {} keys, {} files ({rows_held} keys and {files_held} files were \
         there already)",
        manifest.pairs,
        manifest.files.len()
    );
    Ok(())
}

/// The backup's rows, from its key file, which must hold as many lines as its manifest says.
fn read_rows(name: &str, pairs: usize, bytes: &[u8]) -> Result<BTreeMap<Key, Vec<u8>>, StoreError> {
    let mut rows = BTreeMap::new();
    let mut read = 0;
    for (number, line) in (1_usize..).zip(BufReader::new(GzDecoder::new(bytes)).lines()) {
        let unreadable = |error: &dyn std::fmt::Display| {
            damaged(format!(
                "backup {name}: line {number} of its key file can't be read: {error}"
            ))
        };
        let line = line.map_err(|e| unreadable(&e))?;
        let line: Line = serde_json::from_str(&line).map_err(|e| unreadable(&e))?;
        let value = STANDARD.decode(&line.v).map_err(|e| unreadable(&e))?;
        rows.insert(Key::from_stored(line.k), value);
        read = number;
    }
    if read != pairs {
        return Err(damaged(format!(
            "backup {name}: {read} keys, manifest says {pairs}"
        )));
    }
    Ok(rows)
}

/// The refusal of a store that, before the restore writes anything, holds something other than
/// part of backup `name`: `what` the store holds.
fn not_only_the_backup(name: &str, what: &str) -> StoreError {
    StoreError::Damaged(format!(
        "the store {what}; restoring backup {name} needs a store that holds nothing, or only what \
         an earlier restore of it put there"
    ))
}

/// The failure of a restore whose store was written beside it: what the store holds or lacks.
fn changed_meanwhile(name: &str, what: &str) -> StoreError {
    StoreError::Damaged(format!(
        "the store changed while backup {name} was restored, so the restore is not done: the \
         store {what}"
    ))
}

/// The backup's rows the store lacks, in key order. `differs` is the error when the store holds a
/// key the backup does not, or one of the backup's with other bytes.
fn rows_lacking(
    backup: &BTreeMap<Key, Vec<u8>>,
    held: Vec<Pair>,
    differs: impl Fn(&str) -> StoreError,
) -> Result<Vec<(&Key, &Vec<u8>)>, StoreError> {
    let mut held: BTreeMap<Key, Vec<u8>> = held.into_iter().collect();
    let mut lacking = Vec::new();
    for (key, value) in backup {
        match held.remove(key) {
            None => lacking.push((key, value)),
            Some(there) if there == *value => {}
            Some(_) => {
                return Err(differs(&format!(
                    "holds the key {key} with other bytes than the backup's"
                )));
            }
        }
    }
    if let Some(key) = held.keys().next() {
        return Err(differs(&format!(
            "holds {} keys the backup does not, {key} the first",
            held.len()
        )));
    }
    Ok(lacking)
}

/// The backup's files the store lacks, in the manifest's order. `differs` is the error when the
/// store holds a file the backup does not, or one of the backup's with other bytes: each file the
/// store holds is read and checked against the manifest's hash.
async fn files_lacking<'a, F: FileStore>(
    manifest: &'a [(String, String)],
    files: &F,
    differs: impl Fn(&str) -> StoreError + Sync,
) -> Result<Vec<&'a (String, String)>, StoreError> {
    let wanted: BTreeMap<&str, &str> = manifest
        .iter()
        .map(|(path, sha256)| (path.as_str(), sha256.as_str()))
        .collect();
    let mut held = BTreeSet::new();
    for path in files.list().await? {
        let Some(sha256) = wanted.get(path.as_str()) else {
            return Err(differs(&format!(
                "holds the file {path}, which the backup does not"
            )));
        };
        if sha256_hex(&files.get(&path).await?) != *sha256 {
            return Err(differs(&format!(
                "holds the file {path} with other bytes than the backup's"
            )));
        }
        held.insert(path);
    }
    Ok(manifest
        .iter()
        .filter(|(path, _)| !held.contains(path))
        .collect())
}

/// The file at `path` in backup `name`, checked against the manifest's hash.
async fn backup_file<S: FileStore>(
    source: &S,
    name: &str,
    path: &str,
    sha256: &str,
) -> Result<Vec<u8>, StoreError> {
    let bytes = source.get(&format!("{name}/files/{path}")).await?;
    if sha256_hex(&bytes) != sha256 {
        return Err(damaged(format!(
            "backup {name}: {path} doesn't match the manifest"
        )));
    }
    Ok(bytes)
}

/// Puts one of the backup's files, read just before: left as it is when the store holds it with
/// the backup's bytes, and the restore stopped when it holds other bytes, put since the restore
/// first read the store. A file that can't be read is put, as the stores answer a file they lack
/// that way.
async fn put_lacking<F: FileStore>(
    files: &F,
    name: &str,
    path: &str,
    bytes: Vec<u8>,
) -> Result<(), StoreError> {
    match files.get(path).await {
        Ok(there) if there == bytes => Ok(()),
        Ok(_) => Err(changed_meanwhile(
            name,
            &format!(
                "holds the file {path} with other bytes than the backup's, written after the \
                 restore first read the store"
            ),
        )),
        Err(_) => files.put(path, bytes).await,
    }
}

/// Commits one batch of the backup's rows, in key order from `first`. Its transaction first reads
/// the keys it writes and writes only those the store lacks: a key written with other bytes since
/// the restore first read the store stops the restore, and one written after this read makes the
/// commit conflict, so a write beside the restore is never overwritten.
async fn write_batch<K: Kv>(
    kv: &K,
    name: &str,
    first: &Key,
    batch: &[(&Key, &Vec<u8>)],
) -> Result<(), StoreError> {
    let mut txn = kv.begin().await?;
    let last = batch.iter().fold(first, |_, &(key, _)| key);
    let after_last = Key::from_stored(format!("{last}\0"));
    let there: BTreeMap<Key, Vec<u8>> = txn
        .scan_between(first, &after_last)
        .await?
        .into_iter()
        .collect();
    for (key, value) in batch {
        match there.get(*key) {
            None => txn.put((*key).clone(), (*value).clone()).await?,
            Some(held) if held == *value => {}
            Some(_) => {
                return Err(changed_meanwhile(
                    name,
                    &format!(
                        "holds the key {key} with other bytes than the backup's, written after \
                         the restore first read the store"
                    ),
                ));
            }
        }
    }
    txn.commit().await
}

/// Reads the whole store again, every file's bytes included, and fails unless it is the backup,
/// byte for byte, naming a row or file added, changed or taken away while the restore ran.
async fn finished<K: Kv, F: FileStore>(
    kv: &K,
    files: &F,
    name: &str,
    backup: &BTreeMap<Key, Vec<u8>>,
    manifest: &[(String, String)],
) -> Result<(), StoreError> {
    let changed = |what: &str| changed_meanwhile(name, what);
    let held = kv.snapshot().await?.scan(&Prefix::everything()).await?;
    if let Some((key, _)) = rows_lacking(backup, held, changed)?.first() {
        return Err(changed(&format!("lacks the key {key}")));
    }
    if let Some((path, _)) = files_lacking(manifest, files, &changed).await?.first() {
        return Err(changed(&format!("lacks the file {path}")));
    }
    Ok(())
}

/// One hash over every key, value and file, to compare two stores.
///
/// # Errors
///
/// A [`StoreError`] when the store fails.
pub async fn digest<K: Kv, F: FileStore>(kv: &K, files: &F) -> Result<String, StoreError> {
    let mut snapshot = kv.snapshot().await?;
    let mut hash = Sha256::new();
    for (key, value) in snapshot.scan(&Prefix::everything()).await? {
        hash.update((key.as_bytes().len() as u64).to_le_bytes());
        hash.update(key.as_bytes());
        hash.update((value.len() as u64).to_le_bytes());
        hash.update(&value);
    }
    let mut paths = files.list().await?;
    paths.sort();
    for path in paths {
        hash.update(path.as_bytes());
        hash.update(files.get(&path).await?);
    }
    Ok(hex::encode(hash.finalize()))
}
