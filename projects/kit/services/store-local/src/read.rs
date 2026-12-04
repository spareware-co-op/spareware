//! Reading: a snapshot is the view of the rows one of the database's read transactions has, which
//! stays at its moment however many commits follow, as the database's read transactions do.

use crate::{ROWS, blocking, failed};
use kit_store::{Key, Pair, Prefix, Reader, StoreError};
use redb::{ReadOnlyTable, ReadableTable};
use std::sync::Arc;

/// A read-only view of the store at one moment.
pub struct LocalSnapshot {
    rows: Arc<ReadOnlyTable<&'static [u8], &'static [u8]>>,
}

impl LocalSnapshot {
    /// The rows as `read` sees them. The table keeps the read transaction alive.
    pub(crate) fn new(read: &redb::ReadTransaction) -> Result<Self, StoreError> {
        Ok(Self {
            rows: Arc::new(read.open_table(ROWS).map_err(failed)?),
        })
    }

    /// The value at `key`, as this snapshot sees it.
    pub(crate) async fn value(&self, key: Vec<u8>) -> Result<Option<Vec<u8>>, StoreError> {
        let rows = self.rows.clone();
        blocking(move || {
            Ok(rows
                .get(key.as_slice())
                .map_err(failed)?
                .map(|value| value.value().to_vec()))
        })
        .await
    }

    /// At most `limit` pairs from `from` up to, and not including, `to`, in key order. Reading
    /// stops at the limit, so a page of a big range costs a page.
    pub(crate) async fn range(
        &self,
        from: Vec<u8>,
        to: Vec<u8>,
        limit: usize,
    ) -> Result<Vec<Pair>, StoreError> {
        if to <= from {
            return Ok(Vec::new());
        }
        let rows = self.rows.clone();
        blocking(move || {
            let mut pairs = Vec::new();
            for row in rows
                .range(from.as_slice()..to.as_slice())
                .map_err(failed)?
                .take(limit)
            {
                let (key, value) = row.map_err(failed)?;
                let key = String::from_utf8(key.value().to_vec())
                    .map_err(|e| StoreError::Damaged(e.to_string()))?;
                pairs.push((Key::from_stored(key), value.value().to_vec()));
            }
            Ok(pairs)
        })
        .await
    }
}

impl Reader for LocalSnapshot {
    async fn get(&mut self, key: &Key) -> Result<Option<Vec<u8>>, StoreError> {
        self.value(key.as_bytes().to_vec()).await
    }

    async fn scan(&mut self, prefix: &Prefix) -> Result<Vec<Pair>, StoreError> {
        let (from, to) = prefix.bounds();
        self.range(from, to, usize::MAX).await
    }

    async fn scan_between(&mut self, from: &Key, to: &Key) -> Result<Vec<Pair>, StoreError> {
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
