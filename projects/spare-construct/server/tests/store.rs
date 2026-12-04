//! The server's own store type keeps every promise of a store (`kit_store::promises`, the suite
//! each store runs on itself) on both its arms: on a local store, which needs nothing running, and
//! on the shared store, which needs a running TiKV at `STACK_PD` (`scripts/run-checklist.sh` runs
//! those, beside the shared store's own). Each arm goes through `Store::open`, as the program does.
//! The shared arm also shows the two calls only that store can tell apart reach it: collecting
//! garbage, and a rollback.

// The server denies these outside tests (Cargo.toml). Tests may use them, as the geometry kernel's
// do: clippy.toml's allow-*-in-tests settings don't reach helpers outside `#[test]` functions, and
// a broken helper must stop the test loudly.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests; the rules are for the server's own code"
)]

use clap::Parser;
use spare_server::settings::Settings;
use spare_server::store::{Store, StoreFiles};
use std::path::Path;

/// The server's settings, read from a command line, and from the environment, as the program
/// reads its own.
#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    settings: Settings,
}

fn settings(args: &[&str]) -> Settings {
    Cli::try_parse_from(std::iter::once("spare-server").chain(args.iter().copied()))
        .unwrap()
        .settings
}

fn url_of(folder: &Path) -> String {
    format!("file://{}", folder.to_str().unwrap())
}

/// The local arm: a store in a file of its own for each test, made new each time, so every test
/// may name the same scope.
mod local {
    use super::{Store, StoreFiles, settings};
    use kit_core::Id;
    use kit_store::Scope;

    async fn local() -> (Store, StoreFiles, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("store");
        let (store, files) = Store::open(&settings(&["--local-store", path.to_str().unwrap()]))
            .await
            .unwrap();
        assert!(matches!(store, Store::Local(_)), "the local arm");
        (store, files, dir)
    }

    fn fresh(name: &str) -> Scope {
        Scope::Project(Id::parse(name).unwrap())
    }

    kit_store::store_promises!(
        store: {
            let (store, _files, dir) = local().await;
            (store, dir)
        },
        fresh: fresh,
    );

    kit_store::file_promises!(files: {
        let (store, files, dir) = local().await;
        (files, (store, dir))
    });
}

/// The shared arm: the shared store the settings name (`STACK_PD`, as the program reads it), with
/// its files in a folder of their own for each test, and a scope no earlier run has used.
mod shared {
    use super::{Store, StoreFiles, settings, url_of};
    use kit_core::Id;
    use kit_store::{Kv, Reader, Scope, StoreError, Txn};

    async fn shared() -> (Store, StoreFiles, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let (store, files) = Store::open(&settings(&["--files-url", &url_of(dir.path())]))
            .await
            .expect("TiKV should be running");
        assert!(
            matches!(store, Store::Shared(_)),
            "the shared arm: STACK_LOCAL_STORE must be unset"
        );
        (store, files, dir)
    }

    fn fresh(name: &str) -> Scope {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap();
        Scope::Project(Id::parse(&format!("server-{name}-{}", now.as_nanos())).unwrap())
    }

    kit_store::store_promises!(
        #[ignore = "needs a running TiKV"]
        store: {
            let (store, _files, dir) = shared().await;
            (store, dir)
        },
        fresh: fresh,
    );

    kit_store::file_promises!(
        #[ignore = "needs a running TiKV"]
        files: {
            let (store, files, dir) = shared().await;
            (files, (store, dir))
        }
    );

    /// The moment before which the shared store may drop old versions of keys, as its placement
    /// service holds it (TiKV's garbage collection safe point, read from PD's own interface).
    async fn kept_from(pd: &str) -> u64 {
        let reply: serde_json::Value = reqwest::get(format!("http://{pd}/pd/api/v1/gc/safepoint"))
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        reply
            .get("gc_safe_point")
            .and_then(serde_json::Value::as_u64)
            .ok_or_else(|| format!("no safe point in {reply}"))
            .unwrap()
    }

    /// Collecting garbage reaches the shared store: the moment before which it may drop old
    /// versions moves up to the time asked, here the call's own (nothing kept), where before it
    /// was earlier. A moment's high bits are its milliseconds since 1970; a second is allowed for
    /// the store's clock.
    #[tokio::test]
    #[ignore = "needs a running TiKV"]
    async fn collecting_garbage_moves_the_oldest_kept_moment_up_to_the_time_asked() {
        let (store, _files, dir) = shared().await;
        let pd = settings(&["--files-url", &url_of(dir.path())])
            .pd
            .first()
            .cloned()
            .unwrap();
        let before = kept_from(&pd).await;
        let asked = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis();
        store.collect_garbage(0).await.unwrap();
        let after = kept_from(&pd).await;
        assert!(
            after > before,
            "kept from {after}, and before the call {before}"
        );
        let after_ms = u128::from(after.checked_shr(18).unwrap());
        assert!(
            after_ms >= asked.saturating_sub(1000),
            "kept from {after_ms} ms, asked at {asked} ms"
        );
    }

    /// A rollback reaches the shared store, and one the store fails comes back failed: the store's
    /// client is made to fail it at its own fail point, and nothing of the transaction landed.
    #[tokio::test]
    #[ignore = "needs a running TiKV"]
    async fn a_rollback_the_store_fails_comes_back_failed() {
        let (store, _files, _dir) = shared().await;
        let scope = fresh("rollback");
        let scenario = fail::FailScenario::setup();
        let mut txn = store.begin().await.unwrap();
        txn.put(scope.head(), b"1".to_vec()).await.unwrap();
        fail::cfg("before-rollback", "return").unwrap();
        let rolled = txn.rollback().await;
        fail::remove("before-rollback");
        scenario.teardown();
        assert!(
            matches!(rolled, Err(StoreError::Unavailable(_))),
            "{rolled:?}"
        );
        let mut snapshot = store.snapshot().await.unwrap();
        assert_eq!(snapshot.get(&scope.head()).await, Ok(None));
    }
}
