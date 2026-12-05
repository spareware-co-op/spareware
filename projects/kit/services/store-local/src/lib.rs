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
use redb::{
    Database, DatabaseError, Durability, MultimapTableDefinition, ReadTransaction,
    ReadableDatabase, ReadableTable, TableDefinition, TableError, WriteTransaction,
};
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

/// Begins one of the database's write transactions as every write to the file begins: the layout
/// of a new file, each commit that writes, and each file put.
///
/// Its commit returns only once the file is on the disk, not just handed to the computer's cache
/// (the database's immediate durability, set here rather than left to its default): a commit that
/// returned survives the computer stopping, not only the program.
///
/// And it records what the database would otherwise rebuild by reading the whole file when it is
/// opened after a crash (where its free pages are): a commit costs a little more, and opening after
/// a crash is quick however large the file has grown. The database can use that record only if the
/// last commit before the crash made it, so every write here makes it, and opening a file that is
/// already laid out writes nothing.
fn begin_write(db: &Database) -> Result<WriteTransaction, StoreError> {
    let mut write = db.begin_write().map_err(failed)?;
    write
        .set_durability(Durability::Immediate)
        .map_err(|e| StoreError::Unavailable(e.to_string()))?;
    write.set_quick_repair(true);
    Ok(write)
}

/// The file at `path` could not be opened as the database's: held by another program, or no
/// file of the database's at all.
/// Makes the file at `path` readable and writable by its owner alone, before the database reads or
/// writes it: a store may keep what no one else on the computer may read, such as an office's own
/// accounts' password hashes. A new file is made so, from the first, so nothing ever opens it as
/// anyone else's; one made before this, or copied in by hand, is made so before it is opened. On
/// Windows a new file takes its folder's permissions, so keep it in a folder of the server's own.
#[cfg(unix)]
fn owners_alone(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path)?;
    file.set_permissions(std::fs::Permissions::from_mode(0o600))
}

fn refused(path: &Path, error: &DatabaseError) -> StoreError {
    match error {
        DatabaseError::DatabaseAlreadyOpen => StoreError::Unavailable(format!(
            "{} is open in another program, such as a server running on it: a local store's \
             file opens in one program at a time",
            path.display()
        )),
        other => StoreError::Unavailable(format!("{}: {other}", path.display())),
    }
}

/// A table this layout keeps is missing from a file that holds others: it is damaged, or it is
/// some other program's file of the same database.
fn missing(table: &str) -> StoreError {
    StoreError::Damaged(format!(
        "the file has no `{table}` table: it is damaged, or not a local store"
    ))
}

/// Opens `table` as `read` sees the file, naming it if it is missing.
fn existing<T>(table: &str, opened: Result<T, TableError>) -> Result<T, StoreError> {
    opened.map_err(|e| match e {
        TableError::TableDoesNotExist(_) => missing(table),
        other => failed(other),
    })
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
    /// program has open, or one that is no file of the database's, is refused and left as it is;
    /// so is one that holds tables but is not laid out as FORMAT.md says, and one a newer version
    /// of that layout wrote. After a crash, opening puts the file back as its last commit left it.
    ///
    /// # Errors
    /// [`StoreError::Unavailable`] with the file's path and the reason, [`StoreError::Damaged`]
    /// naming what the file lacks, or [`StoreError::LayoutTooNew`].
    pub async fn open(path: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let path = path.into();
        blocking(move || Self::open_now(&path)).await
    }

    fn open_now(path: &Path) -> Result<Self, StoreError> {
        #[cfg(unix)]
        owners_alone(path)
            .map_err(|e| StoreError::Unavailable(format!("{}: {e}", path.display())))?;
        let db = Database::create(path).map_err(|e| refused(path, &e))?;
        Self::on(db)
    }

    /// The store in `db`. A file with no tables at all is new (the database makes an empty file
    /// so), and is laid out in one write. Any other must already be laid out as FORMAT.md says, and
    /// is only read: nothing is written to a file until a commit or a file put asks.
    fn on(db: Database) -> Result<Self, StoreError> {
        let read = db.begin_read().map_err(failed)?;
        let new = read.list_tables().map_err(failed)?.next().is_none()
            && read
                .list_multimap_tables()
                .map_err(failed)?
                .next()
                .is_none();
        if new {
            drop(read);
            lay_out(&db)?;
        } else {
            laid_out(&read)?;
        }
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

/// Lays a new file out: its layout's version, commit number 0, and every table, empty.
fn lay_out(db: &Database) -> Result<(), StoreError> {
    let write = begin_write(db)?;
    {
        let mut meta = write.open_table(META).map_err(failed)?;
        meta.insert(FORMAT_ROW, u64::from(FORMAT)).map_err(failed)?;
        meta.insert(COMMIT_ROW, 0).map_err(failed)?;
        write.open_table(ROWS).map_err(failed)?;
        write.open_table(STAMPS).map_err(failed)?;
        write.open_table(FILES).map_err(failed)?;
        write.open_multimap_table(DEAD).map_err(failed)?;
    }
    write.commit().map_err(failed)
}

/// Checks that a file is laid out as this version of FORMAT.md says: its version, its commit
/// number and every table. A version newer than this program's is refused by name, and the file is
/// left as it is; a file with a version that never was, or with any of the rest missing, is
/// damaged.
fn laid_out(read: &ReadTransaction) -> Result<(), StoreError> {
    let meta = existing("meta", read.open_table(META))?;
    let format = meta
        .get(FORMAT_ROW)
        .map_err(failed)?
        .map(|v| v.value())
        .ok_or_else(|| StoreError::Damaged("the file has no layout version".to_owned()))?;
    if format > u64::from(FORMAT) {
        return Err(StoreError::LayoutTooNew {
            found: u32::try_from(format).unwrap_or(u32::MAX),
            known: FORMAT,
        });
    }
    if format != u64::from(FORMAT) {
        return Err(StoreError::Damaged(format!(
            "the file's layout version is {format}, which no version of this program wrote"
        )));
    }
    last_commit(read)?;
    existing("rows", read.open_table(ROWS))?;
    existing("stamps", read.open_table(STAMPS))?;
    existing("files", read.open_table(FILES))?;
    existing("dead", read.open_multimap_table(DEAD))?;
    Ok(())
}

/// The number of the last commit, as `read` sees the file.
fn last_commit(read: &ReadTransaction) -> Result<u64, StoreError> {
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

#[cfg(test)]
mod tests;
