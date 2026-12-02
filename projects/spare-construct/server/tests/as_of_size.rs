//! What a rebuilt point says it weighs ([`AsOf::bytes`]) covers what it holds in memory, measured
//! against a real rebuild: the cache of rebuilt points keeps them within a size, and a size that
//! counted only the keys and values would let the cache hold several times what it says.
//!
//! The allocator of this test program counts what is allocated (the `cap` crate, MIT OR Apache-2.0:
//! the server forbids unsafe code, which an allocator of our own would need). This file holds one
//! test, so nothing else allocates while it measures; the rebuild is made on the test's own task
//! (the runtime has one thread), and nothing it builds is dropped before it is measured.

// The server denies these outside tests (Cargo.toml). Tests may use them, as the geometry kernel's
// do: clippy.toml's allow-*-in-tests settings don't reach helpers outside `#[test]` functions, and
// a broken helper must stop the test loudly.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::too_many_lines,
    reason = "tests; the rules are for the server's own code"
)]

use cap::Cap;
use construct_api::cloud::{POLICY, ProjectCommands, SCHEMA};
use construct_model::geometry::Geometry;
use kit_accounts::{Accounts, Cedar, SignInSettings};
use kit_core::Id;
use kit_store::memory::{Memory, MemoryFiles};
use kit_sync::{Clock, Orderers};
use serde_json::json;
use spare_server::as_of::AsOf;
use spare_server::directory::DirectoryCommands;
use spare_server::seed::seed;
use spare_server::service::{Access, Service};
use std::alloc::System;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

#[global_allocator]
static ALLOCATOR: Cap<System> = Cap::new(System, usize::MAX);

struct Manual(AtomicU64);

impl Clock for Manual {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

#[tokio::test]
async fn a_rebuilt_points_weight_covers_what_it_holds() {
    let store = Memory::new();
    let files = MemoryFiles::default();
    let clock = Arc::new(Manual(AtomicU64::new(5_000_000)));
    let geometry: Arc<dyn Geometry> = construct_regen::geometry();
    let as_clock: Arc<dyn Clock> = clock.clone();
    let cedar = Cedar::new(POLICY, SCHEMA).unwrap();
    let access = Arc::new(Access::new(store.clone(), cedar));
    let commands = Arc::new(DirectoryCommands::new(access.clone()));
    let directory = Orderers::new(store.clone(), commands, as_clock.clone(), 50);
    let settings = SignInSettings {
        issuer: "http://localhost:9".to_owned(),
        client_id: String::new(),
        client_secret: String::new(),
        public_url: "http://localhost:8".to_owned(),
    };
    let accounts = Accounts::new(store.clone(), as_clock.clone(), settings, directory);
    let commands = ProjectCommands::new(store.clone(), access.clone(), 30_000, geometry.edition());
    let orderers = Orderers::new(store.clone(), Arc::new(commands), as_clock.clone(), 50);
    let service = Service::new(
        store.clone(),
        access,
        accounts,
        orderers,
        as_clock,
        files,
        geometry.clone(),
    );
    seed(&store, &service).await.unwrap();
    let mut seq = 0;
    for n in 0..6_i64 {
        clock.0.fetch_add(31_000, Ordering::SeqCst);
        let args =
            json!({ "element": "D-101", "placement": { "x": 2000 + n * 100, "y": -50, "z": 0 } });
        seq = service
            .edit(
                &i("anna"),
                &i("example-1"),
                &i("arch-model"),
                "element.move",
                args,
            )
            .await
            .unwrap();
    }
    // The shape keeper has done its work, and nothing of it is left to run while this measures.
    tokio::time::sleep(Duration::from_secs(4)).await;
    let (project, model) = (i("example-1"), i("arch-model"));
    let before = ALLOCATOR.allocated();
    let built = AsOf::build(&store, geometry, &project, &model, seq)
        .await
        .unwrap();
    let held = ALLOCATOR.allocated().saturating_sub(before);
    let said = built.bytes();
    println!("a rebuilt point holds {held} bytes in memory and says it holds {said}");
    assert!(held > 100_000, "a rebuild with something in it: {held}");
    assert!(
        said >= held,
        "it says {said}, and holds {held}: the cache would hold more than it keeps within"
    );
    assert!(
        said <= held.saturating_mul(2),
        "it says {said}, and holds {held}: a count so far above what is held keeps too little"
    );
}
