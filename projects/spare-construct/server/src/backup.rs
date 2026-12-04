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
//! anything is written, so a restore never overwrites work. `tests/restore.rs` kills one after each
//! write, on the shared store and on the local store, and runs it again.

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
/// first began; run again after it finished, it changes nothing. It never overwrites work.
///
/// # Errors
///
/// A [`StoreError`] when the store holds a key or a file the backup does not, or one of the
/// backup's with other bytes; when the backup doesn't match its manifest; or when either store
/// fails. The backup's key file and the store are read through before anything is written.
pub async fn restore<K: Kv, F: FileStore, S: FileStore>(
    kv: &K,
    files: &F,
    source: &S,
    name: &str,
) -> Result<(), StoreError> {
    let manifest = source.get(&format!("{name}/manifest.json")).await?;
    let manifest: Manifest = serde_json::from_slice(&manifest).map_err(damaged)?;
    let bytes = source.get(&format!("{name}/kv.jsonl.gz")).await?;
    if sha256_hex(&bytes) != manifest.kv_sha256 {
        return Err(damaged(format!(
            "backup {name}: its key file doesn't match the manifest"
        )));
    }
    let mut pairs = Vec::new();
    for line in BufReader::new(GzDecoder::new(&bytes[..])).lines() {
        let line: Line = serde_json::from_str(&line.map_err(damaged)?).map_err(damaged)?;
        let value = STANDARD.decode(&line.v).map_err(damaged)?;
        pairs.push((Key::from_stored(line.k), value));
    }
    if pairs.len() != manifest.pairs {
        return Err(damaged(format!(
            "backup {name}: {} keys, manifest says {}",
            pairs.len(),
            manifest.pairs
        )));
    }

    let held = kv.snapshot().await?.scan(&Prefix::everything()).await?;
    let (rows, rows_held) = rows_to_write(name, pairs, held)?;
    let (to_put, files_held) = files_to_put(name, &manifest.files, files).await?;

    // Every file before any row: any row may name any file.
    for (path, sha256) in to_put {
        let bytes = source.get(&format!("{name}/files/{path}")).await?;
        if sha256_hex(&bytes) != *sha256 {
            return Err(damaged(format!(
                "backup {name}: {path} doesn't match the manifest"
            )));
        }
        files.put(path, bytes).await?;
    }
    let mut rows = rows.into_iter().peekable();
    while rows.peek().is_some() {
        let mut txn = kv.begin().await?;
        for (key, value) in rows.by_ref().take(RESTORE_BATCH) {
            txn.put(key, value).await?;
        }
        txn.commit().await?;
    }
    println!(
        "restored {name}: {} keys, {} files ({rows_held} keys and {files_held} files were \
         there already)",
        manifest.pairs,
        manifest.files.len()
    );
    Ok(())
}

/// The refusal of a store that holds something other than part of backup `name`.
fn not_only_the_backup(name: &str, held: &str) -> StoreError {
    StoreError::Damaged(format!(
        "the store holds {held}; restoring backup {name} needs a store that holds nothing, or \
         only what an earlier restore of it put there"
    ))
}

/// The backup's rows the store does not hold, in the backup's order, and how many it holds.
/// Refuses a store that holds a key the backup does not, or one of the backup's with other bytes.
fn rows_to_write(
    name: &str,
    pairs: Vec<Pair>,
    held: Vec<Pair>,
) -> Result<(Vec<Pair>, usize), StoreError> {
    let mut held: BTreeMap<Key, Vec<u8>> = held.into_iter().collect();
    let count = held.len();
    let mut missing = Vec::new();
    for (key, value) in pairs {
        match held.remove(&key) {
            None => missing.push((key, value)),
            Some(there) if there == value => {}
            Some(_) => {
                return Err(not_only_the_backup(
                    name,
                    &format!("the key {key} with other bytes than the backup's"),
                ));
            }
        }
    }
    if let Some(key) = held.keys().next() {
        return Err(not_only_the_backup(
            name,
            &format!("{} keys the backup does not, {key} the first", held.len()),
        ));
    }
    Ok((missing, count))
}

/// The backup's files the store does not hold, in the manifest's order, and how many it holds.
/// Refuses a store that holds a file the backup does not, or one of the backup's with other bytes:
/// each file the store holds is read and checked against the manifest's hash.
async fn files_to_put<'a, F: FileStore>(
    name: &str,
    manifest: &'a [(String, String)],
    files: &F,
) -> Result<(Vec<&'a (String, String)>, usize), StoreError> {
    let wanted: BTreeMap<&str, &str> = manifest
        .iter()
        .map(|(path, sha256)| (path.as_str(), sha256.as_str()))
        .collect();
    let mut held = BTreeSet::new();
    for path in files.list().await? {
        let Some(sha256) = wanted.get(path.as_str()) else {
            return Err(not_only_the_backup(
                name,
                &format!("the file {path}, which the backup does not"),
            ));
        };
        if sha256_hex(&files.get(&path).await?) != *sha256 {
            return Err(not_only_the_backup(
                name,
                &format!("the file {path} with other bytes than the backup's"),
            ));
        }
        held.insert(path);
    }
    let missing = manifest
        .iter()
        .filter(|(path, _)| !held.contains(path))
        .collect();
    Ok((missing, held.len()))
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
