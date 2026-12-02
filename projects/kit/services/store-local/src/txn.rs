//! Writing: a transaction holds its own writes over its snapshot, and commits them in one of the
//! database's write transactions once it has found that no commit since its snapshot wrote any of
//! its keys.
//!
//! Every key carries a stamp in the file: the number of the last commit that wrote it. A commit
//! whose key has a stamp newer than its snapshot is a conflict, and nothing of it lands. A deleted
//! key keeps its stamp (a transaction that began before the delete must still meet it), and the
//! commit's number lists it among the dead; each commit then drops the stamps of the keys deleted
//! no later than the oldest open transaction's snapshot, which no open or later transaction can
//! need, so the file does not keep a stamp for every key ever deleted.

use crate::{
    COMMIT_ROW, DEAD, META, ROWS, STAMPS, Shared, blocking, failed, last_commit,
    read::LocalSnapshot,
};
use kit_store::{Key, Pair, Prefix, Reader, StoreError, Txn};
use redb::{
    CommitError, MultimapTable, ReadableDatabase, ReadableMultimapTable, ReadableTable, Table,
};
use std::collections::BTreeMap;
use std::sync::Arc;

/// One of a transaction's own writes, by its key's bytes.
enum Write {
    Put(Key, Vec<u8>),
    Delete,
}

/// A transaction: a snapshot, and its own writes over it.
pub struct LocalTxn {
    shared: Arc<Shared>,
    snapshot: LocalSnapshot,
    /// The number of the last commit its snapshot sees.
    start: u64,
    writes: BTreeMap<Vec<u8>, Write>,
    opened: Opened,
}

/// Holds a transaction's snapshot number among the open transactions until it ends, however it
/// ends: committed, rolled back or dropped.
struct Opened {
    shared: Arc<Shared>,
    start: u64,
}

impl Drop for Opened {
    fn drop(&mut self) {
        let mut open = self.shared.open();
        let left = open
            .get(&self.start)
            .map_or(0, |count| count.saturating_sub(1));
        if left == 0 {
            open.remove(&self.start);
        } else {
            open.insert(self.start, left);
        }
    }
}

impl LocalTxn {
    /// Takes a snapshot and holds its number among the open transactions, under the one lock a
    /// commit takes to find the oldest of them: so no commit can drop a stamp this transaction
    /// needs between the two.
    pub(crate) fn begin(shared: Arc<Shared>) -> Result<Self, StoreError> {
        let mut open = shared.open();
        let read = shared.db.begin_read().map_err(failed)?;
        let start = last_commit(&read)?;
        let snapshot = LocalSnapshot::new(&read)?;
        let count = open.get(&start).copied().unwrap_or(0).saturating_add(1);
        open.insert(start, count);
        drop(open);
        Ok(Self {
            opened: Opened {
                shared: shared.clone(),
                start,
            },
            shared,
            snapshot,
            start,
            writes: BTreeMap::new(),
        })
    }

    /// At most `limit` pairs from `from` up to, and not including, `to`: the snapshot's, with this
    /// transaction's own writes over them.
    async fn range(
        &self,
        from: Vec<u8>,
        to: Vec<u8>,
        limit: usize,
    ) -> Result<Vec<Pair>, StoreError> {
        if to <= from {
            return Ok(Vec::new());
        }
        let mine = self.writes.range(from.clone()..to.clone());
        // Each of its own deletes may hide one stored pair, so the snapshot is read that much
        // further: the first `limit` pairs left are then the first `limit` of the whole.
        let deletes = mine
            .clone()
            .filter(|(_, write)| matches!(write, Write::Delete))
            .count();
        let stored = self
            .snapshot
            .range(from, to, limit.saturating_add(deletes))
            .await?;
        let mut pairs: BTreeMap<Vec<u8>, Pair> = stored
            .into_iter()
            .map(|(key, value)| (key.as_bytes().to_vec(), (key, value)))
            .collect();
        for (bytes, write) in mine {
            match write {
                Write::Put(key, value) => {
                    pairs.insert(bytes.clone(), (key.clone(), value.clone()));
                }
                Write::Delete => {
                    pairs.remove(bytes);
                }
            }
        }
        Ok(pairs.into_values().take(limit).collect())
    }
}

impl Reader for LocalTxn {
    async fn get(&mut self, key: &Key) -> Result<Option<Vec<u8>>, StoreError> {
        match self.writes.get(key.as_bytes()) {
            Some(Write::Put(_, value)) => Ok(Some(value.clone())),
            Some(Write::Delete) => Ok(None),
            None => self.snapshot.value(key.as_bytes().to_vec()).await,
        }
    }

    async fn scan(&mut self, prefix: &Prefix) -> Result<Vec<Pair>, StoreError> {
        let (from, to) = prefix.bounds();
        self.range(from, to, usize::MAX).await
    }

    async fn scan_between(&mut self, from: &Key, to: &Key) -> Result<Vec<Pair>, StoreError> {
        self.range(from.as_bytes().to_vec(), to.as_bytes().to_vec(), usize::MAX)
            .await
    }

    /// Stops reading the snapshot once it has enough pairs for `limit`, so a page of a big range
    /// costs a page.
    async fn scan_page(
        &mut self,
        from: &Key,
        to: &Key,
        limit: usize,
    ) -> Result<Vec<Pair>, StoreError> {
        self.range(from.as_bytes().to_vec(), to.as_bytes().to_vec(), limit)
            .await
    }
}

impl Txn for LocalTxn {
    /// Held by the transaction until it commits: nothing touches the file.
    fn put(
        &mut self,
        key: Key,
        value: Vec<u8>,
    ) -> impl Future<Output = Result<(), StoreError>> + Send {
        self.writes
            .insert(key.as_bytes().to_vec(), Write::Put(key, value));
        std::future::ready(Ok(()))
    }

    /// Held by the transaction until it commits: nothing touches the file.
    fn delete(&mut self, key: Key) -> impl Future<Output = Result<(), StoreError>> + Send {
        self.writes.insert(key.as_bytes().to_vec(), Write::Delete);
        std::future::ready(Ok(()))
    }

    /// Lands every write or none. A transaction that wrote nothing has nothing to land and leaves
    /// the file alone. A commit that fails after it began to write may have landed, as the database
    /// says of its own: [`StoreError::Undetermined`].
    async fn commit(self) -> Result<(), StoreError> {
        let Self {
            shared,
            start,
            writes,
            opened,
            ..
        } = self;
        if writes.is_empty() {
            return Ok(());
        }
        blocking(move || {
            let landed = land(&shared, start, &writes);
            // Still held while it landed: no commit meanwhile could drop a stamp it needed.
            drop(opened);
            landed
        })
        .await
    }

    /// Its writes were only ever its own, and its place among the open transactions goes with it.
    fn rollback(self) -> impl Future<Output = Result<(), StoreError>> + Send {
        drop(self);
        std::future::ready(Ok(()))
    }
}

/// The oldest snapshot an open transaction holds, or `held` if it is the oldest: a commit's own
/// transaction is still open while it lands.
fn oldest_open(shared: &Shared, held: u64) -> u64 {
    shared
        .open()
        .keys()
        .next()
        .map_or(held, |oldest| (*oldest).min(held))
}

/// Writes `writes` in one write transaction of the database, unless a commit after `start` wrote
/// one of their keys.
fn land(shared: &Shared, start: u64, writes: &BTreeMap<Vec<u8>, Write>) -> Result<(), StoreError> {
    let mut write = shared.db.begin_write().map_err(failed)?;
    // Each commit records what the database would otherwise rebuild by reading the whole file when
    // it is opened after a crash: a commit costs a little more, and opening after a crash is quick
    // however large the file has grown.
    write.set_quick_repair(true);
    {
        let mut stamps = write.open_table(STAMPS).map_err(failed)?;
        for key in writes.keys() {
            let stamp = stamps
                .get(key.as_slice())
                .map_err(failed)?
                .map(|s| s.value());
            if stamp.is_some_and(|stamp| stamp > start) {
                return Err(StoreError::Conflict);
            }
        }
        let mut meta = write.open_table(META).map_err(failed)?;
        let last = meta
            .get(COMMIT_ROW)
            .map_err(failed)?
            .map(|v| v.value())
            .ok_or_else(|| StoreError::Damaged("the file has no commit number".to_owned()))?;
        let now = last
            .checked_add(1)
            .ok_or_else(|| StoreError::Unavailable("the commit numbers have run out".to_owned()))?;
        let mut rows = write.open_table(ROWS).map_err(failed)?;
        let mut dead = write.open_multimap_table(DEAD).map_err(failed)?;
        for (key, change) in writes {
            match change {
                Write::Put(_, value) => {
                    rows.insert(key.as_slice(), value.as_slice())
                        .map_err(failed)?;
                }
                Write::Delete => {
                    rows.remove(key.as_slice()).map_err(failed)?;
                    dead.insert(now, key.as_slice()).map_err(failed)?;
                }
            }
            stamps.insert(key.as_slice(), now).map_err(failed)?;
        }
        meta.insert(COMMIT_ROW, now).map_err(failed)?;
        drop_stamps(&mut stamps, &mut dead, oldest_open(shared, start))?;
    }
    write.commit().map_err(undetermined)
}

/// Drops the stamps of the keys deleted by a commit no later than `oldest`, unless a later commit
/// wrote the key again. A transaction is in conflict only with a stamp newer than its snapshot,
/// and no open or later transaction's snapshot is older than `oldest`.
fn drop_stamps(
    stamps: &mut Table<&[u8], u64>,
    dead: &mut MultimapTable<u64, &[u8]>,
    oldest: u64,
) -> Result<(), StoreError> {
    let mut expired = Vec::new();
    for entry in dead.range(..=oldest).map_err(failed)? {
        let (stamp, keys) = entry.map_err(failed)?;
        let mut deleted = Vec::new();
        for key in keys {
            deleted.push(key.map_err(failed)?.value().to_vec());
        }
        expired.push((stamp.value(), deleted));
    }
    for (stamp, keys) in expired {
        for key in keys {
            let now = stamps
                .get(key.as_slice())
                .map_err(failed)?
                .map(|s| s.value());
            if now == Some(stamp) {
                stamps.remove(key.as_slice()).map_err(failed)?;
            }
        }
        dead.remove_all(stamp).map_err(failed)?;
    }
    Ok(())
}

/// The database's commit failed. Poisoned, it was rolled back and nothing landed; any other
/// failure came after it began to write, and the database says its writes may already be on disk.
pub(crate) fn undetermined(error: CommitError) -> StoreError {
    match error {
        CommitError::TransactionPoisoned => StoreError::Unavailable(error.to_string()),
        other => StoreError::Undetermined(other.to_string()),
    }
}

#[cfg(test)]
mod tests;
