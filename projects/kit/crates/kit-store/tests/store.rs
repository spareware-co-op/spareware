//! The promises of the store trait, on the in-memory store: every backend keeps these
//! (`kit_store::promises`, the one suite each store runs on itself), and the in-memory store's
//! injected faults below.

use kit_core::Id;
use kit_store::memory::{Fault, Memory, MemoryFiles};
use kit_store::{Kv, Reader, Scope, StoreError, Txn};

fn scope() -> Scope {
    Scope::Project(Id::parse("x").unwrap())
}

/// A store made new for each test, so every test may name the same scope.
fn fresh(name: &str) -> Scope {
    Scope::Project(Id::parse(name).unwrap())
}

kit_store::store_promises!(store: (Memory::new(), ()), fresh: fresh);

kit_store::file_promises!(files: (MemoryFiles::default(), ()));

#[tokio::test]
async fn a_lost_answer_still_landed() {
    let store = Memory::new();
    let key = scope().head();
    store.inject(Fault::LandsAnswerLost);
    let mut txn = store.begin().await.unwrap();
    txn.put(key.clone(), b"1".to_vec()).await.unwrap();
    assert!(matches!(
        txn.commit().await,
        Err(StoreError::Undetermined(_))
    ));
    assert_eq!(
        store.snapshot().await.unwrap().get(&key).await.unwrap(),
        Some(b"1".to_vec())
    );
}

#[tokio::test]
async fn a_failed_commit_leaves_nothing() {
    let store = Memory::new();
    let key = scope().head();
    store.inject(Fault::Fails);
    let mut txn = store.begin().await.unwrap();
    txn.put(key.clone(), b"1".to_vec()).await.unwrap();
    assert!(txn.commit().await.is_err());
    assert_eq!(
        store.snapshot().await.unwrap().get(&key).await.unwrap(),
        None
    );
}
