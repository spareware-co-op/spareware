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

/// What one entry of a map of text to bytes costs besides the room its key and value were
/// allocated: the key's and value's own headers (24 bytes each), the map's node it sits in (a
/// node holds 11 entries and is between a half and all full), and what the allocator keeps for
/// each of the two allocations. The test in `tests/as_of_size.rs` measures a real rebuild against
/// the size it is given here, so a figure too low for it fails there.
pub const ENTRY_COST: usize = 160;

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

    /// What the store costs in memory, which the cache of rebuilt points keeps within a size
    /// ([`crate::as_of::KEEP_BYTES`]): the room each key and value was allocated, and [`ENTRY_COST`]
    /// for each entry besides.
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.rows().iter().fold(0_usize, |total, (key, value)| {
            total
                .saturating_add(key.capacity())
                .saturating_add(value.capacity())
                .saturating_add(ENTRY_COST)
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

    /// What the paths and files cost in memory, as [`Scratch::bytes`] counts it.
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.files().iter().fold(0_usize, |total, (path, bytes)| {
            total
                .saturating_add(path.capacity())
                .saturating_add(bytes.capacity())
                .saturating_add(ENTRY_COST)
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

#[cfg(test)]
mod tests {
    use super::{ENTRY_COST, Rows, Scratch, ScratchFiles, between, text};
    use kit_store::{FileStore, Key, Kv, Prefix, Reader, StoreError, Txn, table_prefix};

    fn key(text: &str) -> Key {
        Key::from_stored(text.to_owned())
    }

    fn names(pairs: &[(Key, Vec<u8>)]) -> Vec<&str> {
        pairs.iter().map(|(key, _)| key.as_str()).collect()
    }

    async fn stored(rows: &[(&str, &[u8])]) -> Scratch {
        let scratch = Scratch::new();
        let mut txn = scratch.begin().await.unwrap();
        for (name, value) in rows {
            txn.put(key(name), value.to_vec()).await.unwrap();
        }
        txn.commit().await.unwrap();
        scratch
    }

    #[test]
    fn a_range_is_the_rows_from_its_start_up_to_but_not_its_end() {
        let rows: Rows = [("a", 1_u8), ("b", 2), ("c", 3)]
            .into_iter()
            .map(|(name, value)| (name.to_owned(), vec![value]))
            .collect();
        assert_eq!(names(&between(&rows, "a", "c")), ["a", "b"]);
        assert_eq!(names(&between(&rows, "b", "z")), ["b", "c"]);
        assert_eq!(names(&between(&rows, "a", "b")), ["a"]);
        assert!(
            between(&rows, "c", "a").is_empty(),
            "a range that ends before it starts holds nothing"
        );
        assert!(
            between(&rows, "b", "b").is_empty(),
            "and so does one that is empty"
        );
    }

    #[test]
    fn a_stored_key_is_read_as_the_text_it_was() {
        assert_eq!(text(b"p:x/log/1"), "p:x/log/1");
        assert_eq!(text(b""), "");
    }

    #[tokio::test]
    async fn a_snapshot_reads_what_was_committed() {
        let scratch = stored(&[("a/t/1", b"one"), ("a/t/2", b"two"), ("a/u/1", b"other")]).await;
        let mut view = scratch.snapshot().await.unwrap();
        assert_eq!(
            view.get(&key("a/t/2")).await.unwrap(),
            Some(b"two".to_vec())
        );
        assert_eq!(view.get(&key("a/t/3")).await.unwrap(), None);
        let prefix = table_prefix("a", "t", &[]);
        let scanned = view.scan(&prefix).await.unwrap();
        assert_eq!(names(&scanned), ["a/t/1", "a/t/2"]);
        assert_eq!(scanned[1].1, b"two".to_vec());
        let all = view.scan(&Prefix::everything()).await.unwrap();
        assert_eq!(names(&all), ["a/t/1", "a/t/2", "a/u/1"]);
        let between = view
            .scan_between(&key("a/t/2"), &key("a/u/1"))
            .await
            .unwrap();
        assert_eq!(names(&between), ["a/t/2"]);
        assert_eq!(between[0].1, b"two".to_vec());
        let backwards = view
            .scan_between(&key("a/u/1"), &key("a/t/1"))
            .await
            .unwrap();
        assert_eq!(names(&backwards), Vec::<&str>::new());
    }

    #[tokio::test]
    async fn a_transaction_sees_its_own_writes_and_they_land_at_commit() {
        let scratch = stored(&[("k/1", b"old"), ("k/2", b"two"), ("k/3", b"three")]).await;
        let mut txn = scratch.begin().await.unwrap();
        txn.put(key("k/1"), b"new".to_vec()).await.unwrap();
        txn.put(key("k/4"), b"four".to_vec()).await.unwrap();
        txn.delete(key("k/2")).await.unwrap();
        assert_eq!(txn.get(&key("k/1")).await.unwrap(), Some(b"new".to_vec()));
        assert_eq!(
            txn.get(&key("k/2")).await.unwrap(),
            None,
            "a row it deleted is gone to it"
        );
        assert_eq!(txn.get(&key("k/3")).await.unwrap(), Some(b"three".to_vec()));
        let seen = txn.scan_between(&key("k/0"), &key("k/9")).await.unwrap();
        assert_eq!(names(&seen), ["k/1", "k/3", "k/4"]);
        assert_eq!(seen[0].1, b"new".to_vec());
        let by_prefix = txn.scan(&Prefix::everything()).await.unwrap();
        assert_eq!(
            names(&by_prefix),
            ["k/1", "k/3", "k/4"],
            "a scan by prefix sees them too"
        );
        let backwards = txn.scan_between(&key("k/4"), &key("k/1")).await.unwrap();
        assert_eq!(names(&backwards), Vec::<&str>::new());
        let nothing = txn.scan_between(&key("k/4"), &key("k/4")).await.unwrap();
        assert_eq!(names(&nothing), Vec::<&str>::new());
        let mut outside = scratch.snapshot().await.unwrap();
        assert_eq!(
            outside.get(&key("k/1")).await.unwrap(),
            Some(b"old".to_vec()),
            "nothing lands before the commit"
        );
        txn.commit().await.unwrap();
        assert_eq!(
            outside.get(&key("k/1")).await.unwrap(),
            Some(b"new".to_vec()),
            "and then a snapshot sees it as it stands"
        );
        assert_eq!(outside.get(&key("k/2")).await.unwrap(), None);
        assert_eq!(
            outside.get(&key("k/4")).await.unwrap(),
            Some(b"four".to_vec())
        );
    }

    #[tokio::test]
    async fn a_transaction_that_is_rolled_back_leaves_nothing() {
        let scratch = stored(&[("k/1", b"old")]).await;
        let mut txn = scratch.begin().await.unwrap();
        txn.put(key("k/1"), b"new".to_vec()).await.unwrap();
        txn.delete(key("k/9")).await.unwrap();
        txn.rollback().await.unwrap();
        let mut view = scratch.snapshot().await.unwrap();
        assert_eq!(view.get(&key("k/1")).await.unwrap(), Some(b"old".to_vec()));
    }

    #[tokio::test]
    async fn a_committed_delete_removes_the_row() {
        let scratch = stored(&[("k/1", b"one"), ("k/2", b"two")]).await;
        let mut txn = scratch.begin().await.unwrap();
        txn.delete(key("k/1")).await.unwrap();
        txn.commit().await.unwrap();
        let mut view = scratch.snapshot().await.unwrap();
        assert_eq!(view.get(&key("k/1")).await.unwrap(), None);
        assert_eq!(view.get(&key("k/2")).await.unwrap(), Some(b"two".to_vec()));
    }

    #[tokio::test]
    async fn a_store_weighs_what_it_holds_and_each_entry_besides() {
        let empty = Scratch::new();
        assert_eq!(empty.bytes(), 0);
        let scratch = stored(&[("k/1", &[0_u8; 1_000]), ("k/2", &[0_u8; 3_000])]).await;
        let held = scratch.bytes();
        assert!(
            held >= 4_000 + 6 + 2 * ENTRY_COST,
            "the keys, the values and the entries are counted: {held}"
        );
        assert!(
            held < 4_000 + 6 + 2 * ENTRY_COST + 2_000,
            "and not much more: {held}"
        );
        let more = stored(&[
            ("k/1", &[0_u8; 1_000]),
            ("k/2", &[0_u8; 3_000]),
            ("k/3", &[0_u8; 10]),
        ])
        .await;
        assert!(
            more.bytes() > held + ENTRY_COST,
            "a third entry adds its own cost"
        );
    }

    #[tokio::test]
    async fn files_are_kept_listed_weighed_and_missing_ones_say_so() {
        let files = ScratchFiles::default();
        assert_eq!(files.bytes(), 0);
        assert_eq!(files.list().await.unwrap(), Vec::<String>::new());
        files.put("b/two", vec![2; 500]).await.unwrap();
        files.put("a/one", vec![1; 1_500]).await.unwrap();
        assert_eq!(files.get("a/one").await.unwrap(), vec![1; 1_500]);
        assert_eq!(files.list().await.unwrap(), ["a/one", "b/two"]);
        let held = files.bytes();
        assert!(
            held >= 2_000 + 10 + 2 * ENTRY_COST,
            "paths, files and entries are counted: {held}"
        );
        assert!(
            held < 2_000 + 10 + 2 * ENTRY_COST + 2_000,
            "and not much more: {held}"
        );
        let missing = files.get("c/none").await;
        assert_eq!(
            missing,
            Err(StoreError::Unavailable("no file c/none".to_owned()))
        );
        files.put("a/one", vec![9; 10]).await.unwrap();
        assert_eq!(
            files.get("a/one").await.unwrap(),
            vec![9; 10],
            "a file put again is replaced"
        );
    }
}
