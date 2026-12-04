//! That every write reaches the disk before it returns. Killing the writing program (as
//! `tests/crash.rs` does) leaves what it handed the computer in the computer's cache, so a kill
//! cannot show it; here the store runs on a disk of the database's that counts the times it is
//! told to make its writes lasting, and every write must have told it.
#![allow(clippy::unwrap_used)]

use crate::Local;
use kit_core::Id;
use kit_store::{FileStore, Kv, Reader, Scope, Txn};
use redb::backends::InMemoryBackend;
use redb::{BackendError, Builder, StorageBackend};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The database's disk in memory, counting its syncs: the calls that make every write before them
/// lasting.
#[derive(Debug)]
struct Counted {
    disk: InMemoryBackend,
    syncs: Arc<AtomicUsize>,
}

impl StorageBackend for Counted {
    fn len(&self) -> Result<u64, BackendError> {
        self.disk.len()
    }

    fn read(&self, offset: u64, out: &mut [u8]) -> Result<(), BackendError> {
        self.disk.read(offset, out)
    }

    fn set_len(&self, len: u64) -> Result<(), BackendError> {
        self.disk.set_len(len)
    }

    fn sync_data(&self) -> Result<(), BackendError> {
        self.syncs.fetch_add(1, Ordering::SeqCst);
        self.disk.sync_data()
    }

    fn write(&self, offset: u64, data: &[u8]) -> Result<(), BackendError> {
        self.disk.write(offset, data)
    }
}

/// A new file's layout, a commit that writes and a file put each sync before they return; a
/// commit with nothing to land, and reads, touch nothing.
#[tokio::test]
async fn every_write_reaches_the_disk_before_it_returns() {
    let syncs = Arc::new(AtomicUsize::new(0));
    let synced = || syncs.load(Ordering::SeqCst);
    let db = Builder::new()
        .create_with_backend(Counted {
            disk: InMemoryBackend::new(),
            syncs: syncs.clone(),
        })
        .unwrap();
    let made = synced();
    let store = Local::on(db).unwrap();
    assert!(synced() > made, "the layout of a new file");

    let laid_out = synced();
    let key = Scope::Project(Id::parse("p").unwrap()).table("t", &["a"]);
    let mut txn = store.begin().await.unwrap();
    txn.put(key.clone(), vec![1]).await.unwrap();
    txn.commit().await.unwrap();
    assert!(synced() > laid_out, "a commit");

    let committed = synced();
    store.files().put("f", vec![2]).await.unwrap();
    assert!(synced() > committed, "a file put");

    let filed = synced();
    store.begin().await.unwrap().commit().await.unwrap();
    let mut snapshot = store.snapshot().await.unwrap();
    assert_eq!(snapshot.get(&key).await.unwrap(), Some(vec![1]));
    assert_eq!(store.files().get("f").await.unwrap(), vec![2]);
    assert_eq!(synced(), filed, "nothing to land, and reads");
}
