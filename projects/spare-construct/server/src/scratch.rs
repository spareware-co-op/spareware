//! A store held in memory for work that is never kept: the model as of a point of the log is
//! rebuilt in one ([`crate::as_of`]), read, and thrown away.
//!
//! It is the kit's [`Kv`] and [`FileStore`], written for a store with one writer at a time: a
//! rebuild writes it, and when the rebuild has ended it is only read. So it keeps one copy of
//! each key (no versions of a value), reads see what is there now (no snapshot isolation), and
//! a commit never meets a conflict. Those are the promises the kit's `Memory` store keeps for
//! the many writers of a database, and a store with one writer needs none of them. Nothing in it
//! waits, so each call is an answer already made (`std::future::ready`): work over it never yields
//! to the async runtime, which is why a rebuild runs on a thread of its own ([`crate::as_of`]).
//!
//! It is not `Memory`: that one is for tests only, it injects faults and keeps every version of
//! every key, and nothing that ships turns it on (kit-store's lib.rs).
//!
//! Depends on kit-store's traits only. Nothing here is interim.

use kit_store::{FileStore, Key, Kv, Pair, Prefix, Reader, StoreError, Txn};
use std::collections::BTreeMap;
use std::future::{Future, ready};
use std::ops::Bound;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

type Rows = BTreeMap<String, Vec<u8>>;

/// Every pair from `from` up to, and not including, `to`, in key order.
fn between(rows: &Rows, from: &str, to: &str) -> Vec<Pair> {
    if from >= to {
        return Vec::new();
    }
    rows.range::<str, _>((Bound::Included(from), Bound::Excluded(to)))
        .map(|(key, value)| (Key::from_stored(key.clone()), value.clone()))
        .collect()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The store: cheap to clone, and clones share the rows.
#[derive(Clone, Default)]
pub struct Scratch {
    rows: Arc<Mutex<Rows>>,
}

impl Scratch {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn rows(&self) -> MutexGuard<'_, Rows> {
        self.rows.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How many bytes the keys and values hold: what the store costs in memory, which the cache of
    /// rebuilt points keeps within a size ([`crate::as_of::KEEP_BYTES`]).
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.rows().iter().fold(0_usize, |total, (key, value)| {
            total.saturating_add(key.len()).saturating_add(value.len())
        })
    }
}

/// A read of the store as it stands.
pub struct ScratchView {
    store: Scratch,
}

impl Reader for ScratchView {
    fn get(
        &mut self,
        key: &Key,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, StoreError>> + Send {
        ready(Ok(self.store.rows().get(key.as_str()).cloned()))
    }

    fn scan(
        &mut self,
        prefix: &Prefix,
    ) -> impl Future<Output = Result<Vec<Pair>, StoreError>> + Send {
        let (from, to) = prefix.bounds();
        ready(Ok(between(&self.store.rows(), &text(&from), &text(&to))))
    }

    fn scan_between(
        &mut self,
        from: &Key,
        to: &Key,
    ) -> impl Future<Output = Result<Vec<Pair>, StoreError>> + Send {
        ready(Ok(between(&self.store.rows(), from.as_str(), to.as_str())))
    }
}

/// A transaction: reads see the store and its own writes, and what it writes lands at commit.
pub struct ScratchTxn {
    view: ScratchView,
    writes: BTreeMap<String, Option<Vec<u8>>>,
}

impl Reader for ScratchTxn {
    async fn get(&mut self, key: &Key) -> Result<Option<Vec<u8>>, StoreError> {
        match self.writes.get(key.as_str()) {
            Some(written) => Ok(written.clone()),
            None => self.view.get(key).await,
        }
    }

    async fn scan(&mut self, prefix: &Prefix) -> Result<Vec<Pair>, StoreError> {
        let (from, to) = prefix.bounds();
        let (from, to) = (Key::from_stored(text(&from)), Key::from_stored(text(&to)));
        self.scan_between(&from, &to).await
    }

    async fn scan_between(&mut self, from: &Key, to: &Key) -> Result<Vec<Pair>, StoreError> {
        let mut pairs: BTreeMap<String, Vec<u8>> = self
            .view
            .scan_between(from, to)
            .await?
            .into_iter()
            .map(|(key, value)| (key.as_str().to_owned(), value))
            .collect();
        if from.as_str() < to.as_str() {
            for (key, written) in self
                .writes
                .range::<str, _>((Bound::Included(from.as_str()), Bound::Excluded(to.as_str())))
            {
                match written {
                    Some(value) => pairs.insert(key.clone(), value.clone()),
                    None => pairs.remove(key),
                };
            }
        }
        Ok(pairs
            .into_iter()
            .map(|(key, value)| (Key::from_stored(key), value))
            .collect())
    }
}

impl Txn for ScratchTxn {
    fn put(
        &mut self,
        key: Key,
        value: Vec<u8>,
    ) -> impl Future<Output = Result<(), StoreError>> + Send {
        self.writes.insert(key.as_str().to_owned(), Some(value));
        ready(Ok(()))
    }

    fn delete(&mut self, key: Key) -> impl Future<Output = Result<(), StoreError>> + Send {
        self.writes.insert(key.as_str().to_owned(), None);
        ready(Ok(()))
    }

    fn commit(self) -> impl Future<Output = Result<(), StoreError>> + Send {
        let mut rows = self.view.store.rows();
        for (key, written) in self.writes {
            match written {
                Some(value) => rows.insert(key, value),
                None => rows.remove(&key),
            };
        }
        ready(Ok(()))
    }

    fn rollback(self) -> impl Future<Output = Result<(), StoreError>> + Send {
        ready(Ok(()))
    }
}

impl Kv for Scratch {
    type Snapshot = ScratchView;
    type Txn = ScratchTxn;

    fn snapshot(&self) -> impl Future<Output = Result<ScratchView, StoreError>> + Send {
        ready(Ok(ScratchView {
            store: self.clone(),
        }))
    }

    fn begin(&self) -> impl Future<Output = Result<ScratchTxn, StoreError>> + Send {
        ready(Ok(ScratchTxn {
            view: ScratchView {
                store: self.clone(),
            },
            writes: BTreeMap::new(),
        }))
    }
}

/// Files held in memory, for the same work: the regenerator puts a large display in file storage
/// by its hash, and a rebuilt store keeps its own.
#[derive(Clone, Default)]
pub struct ScratchFiles {
    files: Arc<Mutex<BTreeMap<String, Vec<u8>>>>,
}

impl ScratchFiles {
    fn files(&self) -> MutexGuard<'_, BTreeMap<String, Vec<u8>>> {
        self.files.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How many bytes the paths and files hold.
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.files().iter().fold(0_usize, |total, (path, bytes)| {
            total.saturating_add(path.len()).saturating_add(bytes.len())
        })
    }
}

impl FileStore for ScratchFiles {
    fn put(
        &self,
        path: &str,
        bytes: Vec<u8>,
    ) -> impl Future<Output = Result<(), StoreError>> + Send {
        self.files().insert(path.to_owned(), bytes);
        ready(Ok(()))
    }

    fn get(&self, path: &str) -> impl Future<Output = Result<Vec<u8>, StoreError>> + Send {
        ready(
            self.files()
                .get(path)
                .cloned()
                .ok_or_else(|| StoreError::Unavailable(format!("no file {path}"))),
        )
    }

    fn list(&self) -> impl Future<Output = Result<Vec<String>, StoreError>> + Send {
        ready(Ok(self.files().keys().cloned().collect()))
    }
}
