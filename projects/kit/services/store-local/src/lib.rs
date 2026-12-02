//! The `kit-store` traits in one file on one computer: the store for one person working alone, or
//! for an office with no internet, which needs no store cluster (plan job 22.1, piece A125). The
//! shared store (`kit-store-tikv`) stays the default; a server runs on this one only when its
//! settings name a file.
//!
//! What it promises: everything `kit_store::promises` holds every store to, which its tests run on
//! it, and that a process killed in the middle of a write leaves every commit that returned whole
//! and no part of one that did not (`tests/crash.rs` kills one and looks). FORMAT.md describes
//! what the file holds.
//!
//! What it depends on: an embedded database in one file (Cargo.toml names it), for the file's
//! pages, transactions, lock and crash safety; and the async runtime, to run the database's reads
//! and writes on the threads meant for blocking work, so a slow disk never holds up the server's
//! other work.
//!
//! How a transaction works here. `Kv` promises transactions that run side by side and are told at
//! commit that another writer got there first, as the shared store's are. The database has one
//! writer at a time, and its write transactions wait for one another. So a transaction here is one
//! of the database's read transactions (its snapshot) and the writes it holds itself ([`txn`]), and
//! its commit is one short write transaction of the database that first looks at every key it
//! writes: if a commit after this transaction's snapshot wrote one of them, nothing lands and the
//! answer is [`StoreError::Conflict`], as on the shared store. To know that, every key carries a
//! stamp, the number of the last commit that wrote it, and a deleted key keeps its stamp until no
//! open transaction began before the delete.

mod files;
mod read;
mod txn;

pub use files::LocalFiles;
pub use read::LocalSnapshot;
pub use txn::LocalTxn;

use kit_store::{Kv, StoreError};
use redb::{Database, MultimapTableDefinition, ReadableDatabase, ReadableTable, TableDefinition};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The version of the file's layout, FORMAT.md. It is stored in the file, at `format` in `meta`.
pub const FORMAT: u32 = 1;

/// Every row of the store: its key, as `kit-store` spells it, and its value.
const ROWS: TableDefinition<&[u8], &[u8]> = TableDefinition::new("rows");
/// The number of the last commit that wrote each key, a put or a delete.
const STAMPS: TableDefinition<&[u8], u64> = TableDefinition::new("stamps");
/// The keys each commit deleted, by the commit's number: the stamps to drop once no open
/// transaction began before that commit.
const DEAD: MultimapTableDefinition<u64, &[u8]> = MultimapTableDefinition::new("dead");
/// The files of [`LocalFiles`], by path.
const FILES: TableDefinition<&str, &[u8]> = TableDefinition::new("files");
/// The layout's version, at `format`, and the number of the last commit, at `commit`.
const META: TableDefinition<&str, u64> = TableDefinition::new("meta");
const FORMAT_ROW: &str = "format";
const COMMIT_ROW: &str = "commit";

/// The store in one file. Cheap to clone: clones share the open file, which only one program may
/// have open at a time.
#[derive(Clone)]
pub struct Local {
    shared: Arc<Shared>,
}

struct Shared {
    db: Database,
    /// The transactions open now, by the commit number their snapshot is at, each with how many
    /// began there. A deleted key's stamp is kept while any of them began before the delete.
    open: Mutex<BTreeMap<u64, usize>>,
}

impl Shared {
    fn open(&self) -> MutexGuard<'_, BTreeMap<u64, usize>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A failure of the file, as `kit-store` names it.
fn failed(error: impl Into<redb::Error>) -> StoreError {
    StoreError::Unavailable(error.into().to_string())
}

/// Runs `work` on the runtime's threads for blocking work: everything that reads or writes the file
/// goes through here. Needs the async runtime, as the server and every test have.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, StoreError> + Send + 'static,
) -> Result<T, StoreError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| StoreError::Unavailable(format!("the store's work stopped: {e}")))?
}

impl Local {
    /// Opens the store in the file at `path`, making the file if there is none. A file another
    /// program has open, or one that is no store, is refused; a file a newer version of this layout
    /// wrote is [`StoreError::TooNew`]. After a crash, opening puts the file back as its last
    /// commit left it.
    ///
    /// # Errors
    /// [`StoreError::Unavailable`] with the file's path and the reason, or [`StoreError::TooNew`].
    pub async fn open(path: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let path = path.into();
        blocking(move || Self::open_now(&path)).await
    }

    fn open_now(path: &Path) -> Result<Self, StoreError> {
        let db = Database::create(path)
            .map_err(|e| StoreError::Unavailable(format!("{}: {e}", path.display())))?;
        let write = db.begin_write().map_err(failed)?;
        {
            let mut meta = write.open_table(META).map_err(failed)?;
            let format = meta.get(FORMAT_ROW).map_err(failed)?.map(|v| v.value());
            match format {
                Some(found) if found > u64::from(FORMAT) => {
                    return Err(StoreError::TooNew {
                        found: u32::try_from(found).unwrap_or(u32::MAX),
                        known: FORMAT,
                    });
                }
                Some(_) => {}
                None => {
                    meta.insert(FORMAT_ROW, u64::from(FORMAT)).map_err(failed)?;
                    meta.insert(COMMIT_ROW, 0).map_err(failed)?;
                }
            }
            write.open_table(ROWS).map_err(failed)?;
            write.open_table(STAMPS).map_err(failed)?;
            write.open_table(FILES).map_err(failed)?;
            write.open_multimap_table(DEAD).map_err(failed)?;
        }
        write.commit().map_err(failed)?;
        Ok(Self {
            shared: Arc::new(Shared {
                db,
                open: Mutex::new(BTreeMap::new()),
            }),
        })
    }

    /// The files kept in the same file as the rows.
    #[must_use]
    pub fn files(&self) -> LocalFiles {
        LocalFiles::new(self.shared.clone())
    }
}

/// The number of the last commit, as `read` sees the file.
fn last_commit(read: &redb::ReadTransaction) -> Result<u64, StoreError> {
    read.open_table(META)
        .map_err(failed)?
        .get(COMMIT_ROW)
        .map_err(failed)?
        .map(|v| v.value())
        .ok_or_else(|| StoreError::Damaged("the file has no commit number".to_owned()))
}

impl Kv for Local {
    type Snapshot = LocalSnapshot;
    type Txn = LocalTxn;

    async fn snapshot(&self) -> Result<LocalSnapshot, StoreError> {
        let shared = self.shared.clone();
        blocking(move || {
            let read = shared.db.begin_read().map_err(failed)?;
            LocalSnapshot::new(&read)
        })
        .await
    }

    async fn begin(&self) -> Result<LocalTxn, StoreError> {
        let shared = self.shared.clone();
        blocking(move || LocalTxn::begin(shared)).await
    }
}
