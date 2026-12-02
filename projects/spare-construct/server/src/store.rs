//! The store the server keeps everything in. By default the shared store: the cluster the `pd`
//! setting names, with its files where `files_url` says, which any number of servers share. With
//! the `local_store` setting, the local store instead: one file on the computer the server runs
//! on, its files kept in the same file, for one person on one computer or an office with no
//! internet (`kit-store-local`). Both keep every promise `kit-store` asks of a store (its
//! `promises` suite, run on both), and the rest of the server meets only `Kv` and `FileStore`:
//! these types pass each call to the store the settings chose, and change nothing on its way.

use crate::settings::Settings;
use kit_store::{FileStore, Key, Kv, Pair, Prefix, Reader, StoreError, Txn};
use kit_store_local::{Local, LocalFiles, LocalSnapshot, LocalTxn};
use kit_store_tikv::{Files, Tikv, TikvSnapshot, TikvTxn};

/// The store the settings chose.
#[derive(Clone)]
pub enum Store {
    /// The shared store, the default.
    Shared(Tikv),
    /// The local store: one file on this computer.
    Local(Local),
}

/// The files beside the store: the shared store's, where `files_url` says, or those the local
/// store keeps in its file.
#[derive(Clone)]
pub enum StoreFiles {
    /// The shared store's files.
    Shared(Files),
    /// The local store's files, in its file.
    Local(LocalFiles),
}

/// A snapshot of the store the settings chose.
pub enum StoreSnapshot {
    /// A snapshot of the shared store, boxed: it is far larger than the local store's, and every
    /// snapshot of either would otherwise take its size.
    Shared(Box<TikvSnapshot>),
    /// A snapshot of the local store.
    Local(LocalSnapshot),
}

/// A transaction on the store the settings chose.
pub enum StoreTxn {
    /// A transaction on the shared store.
    Shared(TikvTxn),
    /// A transaction on the local store.
    Local(LocalTxn),
}

impl Store {
    /// The store and files the settings name: the local store in the file `local_store` names,
    /// or, when it names none, the shared store at `pd` with its files at `files_url`.
    ///
    /// # Errors
    ///
    /// The store's own, when it can't be reached or opened.
    pub async fn open(settings: &Settings) -> Result<(Self, StoreFiles), StoreError> {
        if let Some(path) = &settings.local_store {
            let local = Local::open(path.clone()).await?;
            let files = local.files();
            return Ok((Self::Local(local), StoreFiles::Local(files)));
        }
        let kv = Tikv::connect(&settings.pd).await?;
        let files = Files::open(&settings.files_url)?;
        Ok((Self::Shared(kv), StoreFiles::Shared(files)))
    }

    /// Lets the shared store drop versions of keys older than this many milliseconds; the server
    /// calls it on a timer. The local store keeps no old versions past the commits that need them,
    /// so there is nothing to do.
    ///
    /// # Errors
    ///
    /// The shared store's, when it can't be reached.
    pub async fn collect_garbage(&self, keep_ms: u64) -> Result<(), StoreError> {
        match self {
            Self::Shared(kv) => kv.collect_garbage(keep_ms).await,
            Self::Local(_) => Ok(()),
        }
    }
}

impl Kv for Store {
    type Snapshot = StoreSnapshot;
    type Txn = StoreTxn;

    async fn snapshot(&self) -> Result<StoreSnapshot, StoreError> {
        Ok(match self {
            Self::Shared(kv) => StoreSnapshot::Shared(Box::new(kv.snapshot().await?)),
            Self::Local(kv) => StoreSnapshot::Local(kv.snapshot().await?),
        })
    }

    async fn begin(&self) -> Result<StoreTxn, StoreError> {
        Ok(match self {
            Self::Shared(kv) => StoreTxn::Shared(kv.begin().await?),
            Self::Local(kv) => StoreTxn::Local(kv.begin().await?),
        })
    }
}

/// Passes a call to whichever store's value `$on` holds, as `$inner`.
macro_rules! each {
    ($on:expr, $inner:ident => $call:expr) => {
        match $on {
            Self::Shared($inner) => $call,
            Self::Local($inner) => $call,
        }
    };
}

/// A reader passes every read on, its page included, so each store stops a page where it can.
macro_rules! reader {
    ($name:ident) => {
        impl Reader for $name {
            async fn get(&mut self, key: &Key) -> Result<Option<Vec<u8>>, StoreError> {
                each!(self, inner => inner.get(key).await)
            }

            async fn scan(&mut self, prefix: &Prefix) -> Result<Vec<Pair>, StoreError> {
                each!(self, inner => inner.scan(prefix).await)
            }

            async fn scan_between(
                &mut self,
                from: &Key,
                to: &Key,
            ) -> Result<Vec<Pair>, StoreError> {
                each!(self, inner => inner.scan_between(from, to).await)
            }

            async fn scan_page(
                &mut self,
                from: &Key,
                to: &Key,
                limit: usize,
            ) -> Result<Vec<Pair>, StoreError> {
                each!(self, inner => inner.scan_page(from, to, limit).await)
            }
        }
    };
}

reader!(StoreSnapshot);
reader!(StoreTxn);

impl Txn for StoreTxn {
    async fn put(&mut self, key: Key, value: Vec<u8>) -> Result<(), StoreError> {
        each!(self, inner => inner.put(key, value).await)
    }

    async fn delete(&mut self, key: Key) -> Result<(), StoreError> {
        each!(self, inner => inner.delete(key).await)
    }

    async fn commit(self) -> Result<(), StoreError> {
        each!(self, inner => inner.commit().await)
    }

    async fn rollback(self) -> Result<(), StoreError> {
        each!(self, inner => inner.rollback().await)
    }
}

impl FileStore for StoreFiles {
    async fn put(&self, path: &str, bytes: Vec<u8>) -> Result<(), StoreError> {
        each!(self, inner => inner.put(path, bytes).await)
    }

    async fn get(&self, path: &str) -> Result<Vec<u8>, StoreError> {
        each!(self, inner => inner.get(path).await)
    }

    async fn list(&self) -> Result<Vec<String>, StoreError> {
        each!(self, inner => inner.list().await)
    }
}
