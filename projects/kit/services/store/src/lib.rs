//! The `kit-store` traits on TiKV, reached directly through `tikv-client`, and on `object_store`.
//!
//! Lessons from the direct route, which is less travelled than going through TiDB:
//!
//! - `tikv-client` panics when a transaction is dropped unfinished unless told otherwise. A dropped
//!   transaction is normal here, so `begin` turns that off.
//! - TiDB is what normally tells TiKV when old versions can go. There is no TiDB here, so without
//!   [`Tikv::collect_garbage`] every rewrite of a key stays on disk forever.
//! - A write conflict comes back nested inside key errors, and a commit whose outcome is unknown
//!   comes back as `UndeterminedError`. [`classify`] turns those into `kit-store`'s errors, which
//!   the orderer needs to tell apart.
//! - `tikv-client` 0.4.0 can't get past a dead TiKV. It keeps asking the leader it has cached, and
//!   a connection that fails gives it no answer to learn from, so a server could stay down for
//!   good while the two machines left had already elected new leaders. tikv/client-rust#562 tries
//!   the other copies, and Spare Construct's checklist now kills the node holding every leader.
//! - PD and TiKV stop on a hang-up signal even under `nohup`: run them under a service manager.
//! - `tikv-client` gives a read up after ten tries over 1.5 s. TiKV takes longer than that to get
//!   past a process or a machine that died, so a read in that time failed and the server passed
//!   the failure on to a person: a page answered "Something went wrong.", and a live channel
//!   closed (issue #762). A snapshot now waits until TiKV is past it: see [`READ_WAIT`].
//! - Two writers of the same rows at once can cross. `tikv-client` prewrites a transaction in
//!   16 KiB batches side by side, so one writer can lock a row of the other's while the other
//!   locks the primary (the first key written) that both name, as two passes of one project's
//!   regeneration do: a server's own and a page read's catching up. One then meets a lock whose
//!   primary holds no lock of its writer, and `tikv-client` gives up on such a lock with
//!   `TxnNotFound` after 1.5 s, before the lock's time to live has run out. That went on to a
//!   person as "Something went wrong." when the computer was busy enough for the batches to
//!   cross. The other writer meets the first one's lock on the primary, alive, and gives up on
//!   it when its own 1.5 s wait for a live lock runs out (`ResolveLockError`, "Failed to resolve
//!   lock"), which a slower computer reached first. A read that meets either now reads again
//!   ([`LOCK_WAIT`]), and a commit that meets either is rolled back and reported as a conflict,
//!   which every caller runs again.

use futures::TryStreamExt;
use kit_store::{FileStore, Key, Kv, Pair, Prefix, Reader, StoreError, Txn};
use object_store::path::Path;
use object_store::prefix::PrefixStore;
use object_store::{ObjectStore, ObjectStoreExt};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tikv_client::{
    Backoff, CheckLevel, Error, RetryOptions, Snapshot, Timestamp, TimestampExt, Transaction,
    TransactionClient, TransactionOptions,
};
use url::Url;

/// The most pairs a page of a range asks TiKV for. A page too large for one reply is asked for
/// again in halves: see [`too_large`].
const PAGE: u32 = 2048;

/// How long a snapshot's read waits for TiKV to answer, for a region with no leader and for a
/// lock alike: 2 ms doubling to 0.5 s, then every 0.5 s, 67 tries and 30 s in all. Each try asks
/// again, so a read goes on as soon as TiKV can answer it.
///
/// What it waits out:
/// - A writer that died between the two phases of its commit leaves its locks until their time
///   to live runs out: 3 s for a small transaction, 20 s at most (`DEFAULT_LOCK_TTL` and
///   `MAX_TTL` in `tikv-client`).
/// - The regions a dead machine led have no leader until the machines left elect one. A
///   follower calls an election after 10 to 20 s without word from its leader (TiKV's
///   `raft-election-timeout-ticks` of 10 one-second ticks, randomised up to twice that), and the
///   reads came back 15 and 18 s after a kill on three nodes on a development machine.
///
/// client-go, the client TiDB uses, gives a get or a scan 20 s, which an election near its
/// longest can outlast. 30 s covers the longest election with room for the client to learn the
/// new leader.
///
/// Only snapshots: writes go through the orderer, which tries again for itself and then hands
/// the edit back to its client to send again.
const READ_WAIT: RetryOptions = RetryOptions {
    region_backoff: Backoff::no_jitter_backoff(2, 500, 67),
    lock_backoff: Backoff::no_jitter_backoff(2, 500, 67),
};

/// How long a read goes on trying, from when it began, while `tikv-client` gives it up at another
/// writer's lock (see [`stopped_at_a_lock`]): 30 s, as [`READ_WAIT`].
///
/// `tikv-client` waits for such a lock for 1.51 s and no more (its `OPTIMISTIC_BACKOFF`, ten
/// waits from 2 ms to 0.5 s): for a lock whose primary holds none, whatever a transaction's
/// options say; for a live lock, in a transaction, whose options keep that wait for its prewrite
/// (a snapshot has [`READ_WAIT`] and gives up only after its 30 s). Yet a lock lives for 3 s, or
/// up to 20 s for a large transaction (`DEFAULT_LOCK_TTL` and `MAX_TTL`), unless its writer
/// finishes first, and the first try after that gets past it. So each try takes at least 1.51 s,
/// and 30 s outlasts the longest lock with room to spare. Reading again is always safe: a read
/// changes nothing.
const LOCK_WAIT: Duration = Duration::from_secs(30);

/// A connection to TiKV. Cheap to clone.
#[derive(Clone)]
pub struct Tikv {
    client: TransactionClient,
}

fn is_conflict(error: &Error) -> bool {
    match error {
        Error::KeyError(key_error) => key_error.conflict.is_some(),
        Error::MultipleKeyErrors(errors) => errors.iter().any(is_conflict),
        _ => false,
    }
}

/// `tikv-client` gave up at another writer's lock, still there when its own wait ran out: one
/// naming a primary that holds no lock of its writer and no record of it (TiKV's `TxnNotFound`),
/// or one whose writer is alive (`ResolveLockError`, "Failed to resolve lock"). Two writers whose
/// prewrite batches cross meet one each (see the lessons above), and so does anyone who reads
/// what either holds; a writer killed between its batches leaves the first kind.
fn stopped_at_a_lock(error: &Error) -> bool {
    match error {
        Error::TxnNotFound(_) | Error::ResolveLockError(_) => true,
        Error::KeyError(key_error) => key_error.txn_not_found.is_some(),
        Error::MultipleKeyErrors(errors) => errors.iter().any(stopped_at_a_lock),
        _ => false,
    }
}

/// TiKV's reply was over the client's limit on one message, 4 MiB
/// (`DEFAULT_GRPC_MAX_DECODING_MESSAGE_SIZE` in `tikv-client`), which gRPC reports as
/// `OutOfRange` ("decoded message length too large"). A page of [`PAGE`] pairs passes it when
/// they average over 2 KiB. A backup's scan of every key passed it after the two-browser test's
/// last section on the kernel engine, whose rows are larger: a page of 4.29 MB, where the default
/// engine's largest page was 2.34 MB (issue #1473). Any scan of a large range of large rows would
/// have. `range` then asks for that page again in halves.
///
/// The limit stays as it is: whatever it were raised to, a page of large enough rows would pass
/// it again, and smaller pages read the same pairs in a few more round trips. A single pair over
/// it is still an error, as TiKV cannot send it in one reply.
fn too_large(error: &Error) -> bool {
    matches!(error, Error::GrpcAPI(status) if status.code() == tonic::Code::OutOfRange)
}

/// Sorts TiKV's errors into the three cases that call for different handling.
fn classify(error: Error) -> StoreError {
    match &error {
        Error::UndeterminedError(_) => StoreError::Undetermined(error.to_string()),
        _ if is_conflict(&error) => StoreError::Conflict,
        _ => StoreError::Unavailable(error.to_string()),
    }
}

impl Tikv {
    pub async fn connect(pd: &[String]) -> Result<Self, StoreError> {
        let client = TransactionClient::new(pd.to_vec())
            .await
            .map_err(classify)?;
        Ok(Self { client })
    }

    /// Lets TiKV drop versions older than this many milliseconds. The server calls it on a timer.
    pub async fn collect_garbage(&self, keep_ms: u64) -> Result<(), StoreError> {
        let now = self.client.current_timestamp().await.map_err(classify)?;
        let safepoint = Timestamp::from_version(now.version() - (keep_ms << 18));
        self.client.gc(safepoint).await.map_err(classify)?;
        Ok(())
    }
}

/// A read-only view at one moment.
pub struct TikvSnapshot(Snapshot);

/// A transaction.
pub struct TikvTxn(Transaction);

macro_rules! reader {
    ($name:ident) => {
        impl $name {
            /// Every pair in a range, or the first `limit` of them, a page at a time. A page given
            /// up at another writer's lock is read again, for [`LOCK_WAIT`] in all for the whole
            /// range. A page too large for one reply (see [`too_large`]) is read again as half as
            /// many pairs, down to one, and the rest of the range in pages of that size.
            async fn range(
                &mut self,
                mut from: Vec<u8>,
                to: Vec<u8>,
                limit: usize,
            ) -> Result<Vec<Pair>, StoreError> {
                let mut pairs = Vec::new();
                let mut page = PAGE;
                let began = Instant::now();
                loop {
                    let want = u32::try_from(limit.saturating_sub(pairs.len()))
                        .unwrap_or(page)
                        .min(page);
                    if want == 0 {
                        return Ok(pairs);
                    }
                    let rows = match self.0.scan(from.clone()..to.clone(), want).await {
                        Ok(rows) => rows,
                        Err(error) if stopped_at_a_lock(&error) && began.elapsed() < LOCK_WAIT => {
                            continue;
                        }
                        Err(error) if too_large(&error) && want > 1 => {
                            page = want / 2;
                            continue;
                        }
                        Err(error) => return Err(classify(error)),
                    };
                    let rows: Vec<_> = rows.collect();
                    let last_page = rows.len() < want as usize;
                    for pair in rows {
                        let key: Vec<u8> = pair.0.into();
                        from.clone_from(&key);
                        from.push(0);
                        let text = String::from_utf8(key)
                            .map_err(|e| StoreError::Damaged(e.to_string()))?;
                        pairs.push((Key::from_stored(text), pair.1));
                    }
                    if last_page || pairs.len() >= limit {
                        return Ok(pairs);
                    }
                }
            }
        }

        impl Reader for $name {
            /// One key, read as a batch of one: `tikv-client`'s `get` keeps its own 1.5 s for a
            /// region with no leader whatever the options say, and `batch_get` follows them. A
            /// read given up at another writer's lock is read again, for [`LOCK_WAIT`] in all.
            async fn get(&mut self, key: &Key) -> Result<Option<Vec<u8>>, StoreError> {
                let began = Instant::now();
                let mut found = loop {
                    match self.0.batch_get([key.as_bytes().to_vec()]).await {
                        Ok(found) => break found,
                        Err(error) if stopped_at_a_lock(&error) && began.elapsed() < LOCK_WAIT => {}
                        Err(error) => return Err(classify(error)),
                    }
                };
                Ok(found.next().map(|pair| pair.1))
            }

            async fn scan(&mut self, prefix: &Prefix) -> Result<Vec<Pair>, StoreError> {
                let (from, to) = prefix.bounds();
                self.range(from, to, usize::MAX).await
            }

            async fn scan_between(
                &mut self,
                from: &Key,
                to: &Key,
            ) -> Result<Vec<Pair>, StoreError> {
                self.range(from.as_bytes().to_vec(), to.as_bytes().to_vec(), usize::MAX)
                    .await
            }

            /// Stops reading when it has `limit` pairs, so a page of a big range costs a page.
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
    };
}

reader!(TikvSnapshot);
reader!(TikvTxn);

impl Txn for TikvTxn {
    async fn put(&mut self, key: Key, value: Vec<u8>) -> Result<(), StoreError> {
        self.0
            .put(key.as_bytes().to_vec(), value)
            .await
            .map_err(classify)
    }

    async fn delete(&mut self, key: Key) -> Result<(), StoreError> {
        self.0
            .delete(key.as_bytes().to_vec())
            .await
            .map_err(classify)
    }

    /// A commit that fails is rolled back, unless it may have landed. `tikv-client` prewrites a
    /// transaction in batches of 16 KiB, side by side, and a batch that loses a write conflict
    /// fails the commit while the others keep the locks they wrote; it hands them back to the
    /// caller, whose `rollback` clears them (`Transaction::rollback`: "a transaction that already
    /// started committing may have placed prewrite (2PC) locks"), as client-go's committer does
    /// for itself. Left alone, a read that meets one asks after a primary that was never locked,
    /// and fails with `TxnNotFound` until the lock's time to live runs out.
    ///
    /// If the rollback fails as well, the locks are left to run out as a dead writer's are, and
    /// the commit's own error is still the one to act on, so the rollback's is not returned.
    ///
    /// A commit whose prewrite was given up at another writer's lock (see [`stopped_at_a_lock`])
    /// is a conflict: this commit's primary was never committed, so nothing of it landed, and run
    /// again it lands once that writer has finished or its lock has run out. Two passes of one
    /// project's regeneration met this when their batches crossed (see the lessons above): one
    /// failed with `TxnNotFound`, or the other with `ResolveLockError`, as if the store were down,
    /// and the page read that ran it failed.
    async fn commit(mut self) -> Result<(), StoreError> {
        let error = match self.0.commit().await {
            Ok(_) => return Ok(()),
            Err(error) => error,
        };
        if matches!(error, Error::UndeterminedError(_)) {
            return Err(classify(error));
        }
        let _ = self.0.rollback().await;
        if stopped_at_a_lock(&error) {
            return Err(StoreError::Conflict);
        }
        Err(classify(error))
    }

    async fn rollback(mut self) -> Result<(), StoreError> {
        self.0.rollback().await.map_err(classify)
    }
}

impl Kv for Tikv {
    type Snapshot = TikvSnapshot;
    type Txn = TikvTxn;

    async fn snapshot(&self) -> Result<TikvSnapshot, StoreError> {
        let at = self.client.current_timestamp().await.map_err(classify)?;
        let options = TransactionOptions::new_optimistic()
            .read_only()
            .retry_options(READ_WAIT);
        Ok(TikvSnapshot(self.client.snapshot(at, options)))
    }

    async fn begin(&self) -> Result<TikvTxn, StoreError> {
        let options = TransactionOptions::new_optimistic().drop_check(CheckLevel::None);
        Ok(TikvTxn(
            self.client
                .begin_with_options(options)
                .await
                .map_err(classify)?,
        ))
    }
}

/// Files, through `object_store`. Which provider is a matter of settings.
#[derive(Clone)]
pub struct Files {
    store: Arc<dyn ObjectStore>,
}

impl Files {
    /// Opens a store from its address: `s3://bucket`, `gs://bucket` or `file:///folder`.
    /// Credentials come from the usual `AWS_` and `GOOGLE_` settings.
    pub fn open(address: &str) -> Result<Self, StoreError> {
        let bad = |e: &dyn std::fmt::Display| StoreError::Unavailable(format!("{address}: {e}"));
        let url = Url::parse(address).map_err(|e| bad(&e))?;
        let options = std::env::vars()
            .filter(|(name, _)| name.starts_with("AWS_") || name.starts_with("GOOGLE_"))
            .map(|(name, value)| (name.to_lowercase(), value));
        let (store, prefix) = object_store::parse_url_opts(&url, options).map_err(|e| bad(&e))?;
        if prefix.as_ref().is_empty() {
            return Ok(Self {
                store: Arc::from(store),
            });
        }
        Ok(Self {
            store: Arc::new(PrefixStore::new(store, prefix)),
        })
    }
}

fn failed(error: object_store::Error) -> StoreError {
    StoreError::Unavailable(error.to_string())
}

impl FileStore for Files {
    async fn put(&self, path: &str, bytes: Vec<u8>) -> Result<(), StoreError> {
        self.store
            .put(&Path::from(path), bytes.into())
            .await
            .map_err(failed)?;
        Ok(())
    }

    async fn get(&self, path: &str) -> Result<Vec<u8>, StoreError> {
        let file = self.store.get(&Path::from(path)).await.map_err(failed)?;
        Ok(file.bytes().await.map_err(failed)?.to_vec())
    }

    async fn list(&self) -> Result<Vec<String>, StoreError> {
        let found: Vec<_> = self.store.list(None).try_collect().await.map_err(failed)?;
        Ok(found
            .into_iter()
            .map(|object| object.location.to_string())
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::{Error, too_large};
    use tonic::Status;

    /// Only a reply over the client's limit is asked for again in smaller pages: a smaller page
    /// fares no better against a TiKV that is down or a request it refuses.
    #[test]
    fn only_a_reply_over_the_limit_is_too_large() {
        let over = "Error, decoded message length too large: found 4823449 bytes, the limit is: \
                    4194304 bytes";
        assert!(too_large(&Error::GrpcAPI(Status::out_of_range(over))));
        assert!(!too_large(&Error::GrpcAPI(Status::unavailable("down"))));
        assert!(!too_large(&Error::GrpcAPI(Status::resource_exhausted(
            "limit"
        ))));
        assert!(!too_large(&Error::StringError(over.to_owned())));
    }
}
