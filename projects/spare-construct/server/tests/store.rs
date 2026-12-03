//! The server's own store type keeps every promise of a store (`kit_store::promises`, the suite
//! each store runs on itself) on both its arms: on a local store, which needs nothing running, and
//! on the shared store, which needs a running TiKV at `STACK_PD` (`scripts/run-checklist.sh` runs
//! those, beside the shared store's own). Each arm goes through `Store::open`, as the program does.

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
    use kit_store::Scope;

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
}
