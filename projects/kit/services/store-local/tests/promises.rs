//! The local store keeps the promises `kit-store` asks of a store: the one suite every store runs
//! on itself (`kit_store::promises`), here on a file of its own for each test.
#![allow(clippy::unwrap_used)]

use kit_core::Id;
use kit_store::Scope;
use kit_store_local::Local;

/// A store in a file of its own, and the folder that holds it, removed when the test ends.
async fn local() -> (Local, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = Local::open(dir.path().join("store")).await.unwrap();
    (store, dir)
}

/// A store made new for each test, so every test may name the same scope.
fn fresh(name: &str) -> Scope {
    Scope::Project(Id::parse(name).unwrap())
}

kit_store::store_promises!(store: local().await, fresh: fresh);

kit_store::file_promises!(files: {
    let (store, dir) = local().await;
    (store.files(), (store, dir))
});
