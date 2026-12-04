//! Files, in the same file as the rows: package files and anything else a program keeps whole. A
//! file is put in a commit of its own, so it is there whole or not at all. That commit holds the
//! database's one writer while the whole file is written and reaches the disk, so the store's
//! commits wait behind a large file put.

use crate::{FILES, Shared, begin_write, blocking, failed, txn::undetermined};
use kit_store::{FileStore, StoreError};
use redb::{ReadableDatabase, ReadableTable};
use std::sync::Arc;

/// The files of a [`Local`](crate::Local) store. Cheap to clone.
#[derive(Clone)]
pub struct LocalFiles {
    shared: Arc<Shared>,
}

impl LocalFiles {
    pub(crate) fn new(shared: Arc<Shared>) -> Self {
        Self { shared }
    }
}

impl FileStore for LocalFiles {
    async fn put(&self, path: &str, bytes: Vec<u8>) -> Result<(), StoreError> {
        let (shared, path) = (self.shared.clone(), path.to_owned());
        blocking(move || {
            let write = begin_write(&shared.db)?;
            write
                .open_table(FILES)
                .map_err(failed)?
                .insert(path.as_str(), bytes.as_slice())
                .map_err(failed)?;
            write.commit().map_err(undetermined)
        })
        .await
    }

    async fn get(&self, path: &str) -> Result<Vec<u8>, StoreError> {
        let (shared, path) = (self.shared.clone(), path.to_owned());
        blocking(move || {
            let read = shared.db.begin_read().map_err(failed)?;
            let files = read.open_table(FILES).map_err(failed)?;
            let file = files.get(path.as_str()).map_err(failed)?;
            file.map(|bytes| bytes.value().to_vec())
                .ok_or_else(|| StoreError::Unavailable(format!("no file {path}")))
        })
        .await
    }

    async fn list(&self) -> Result<Vec<String>, StoreError> {
        let shared = self.shared.clone();
        blocking(move || {
            let read = shared.db.begin_read().map_err(failed)?;
            let files = read.open_table(FILES).map_err(failed)?;
            let mut paths = Vec::new();
            for file in files.range(..).map_err(failed)? {
                paths.push(file.map_err(failed)?.0.value().to_owned());
            }
            Ok(paths)
        })
        .await
    }
}
