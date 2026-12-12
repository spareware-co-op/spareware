//! The server on the local store, which needs no store cluster: the `local_store` setting chooses
//! it, a whole server seeds it and finds it all again when the file is opened anew, the program
//! itself seeds, verifies and collects on it, and its commands are refused, in words that say why,
//! while a running server holds the file. That the server's store keeps every promise of a store on
//! it is `tests/store.rs`.

// The server denies these outside tests (Cargo.toml). Tests may use them, as the geometry kernel's
// do: clippy.toml's allow-*-in-tests settings don't reach helpers outside `#[test]` functions, and
// a broken helper must stop the test loudly.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "tests; the rules are for the server's own code"
)]

mod support;

use clap::Parser;
use kit_core::Id;
use kit_store::{FileStore, Kv, Scope, Txn};
use kit_sync::verify_log;
use spare_server::backup;
use spare_server::seed::seed;
use spare_server::settings::Settings;
use spare_server::store::{Store, StoreFiles};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

/// The server's settings, read from a command line as the program reads its own.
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

fn local_settings(path: &Path) -> Settings {
    settings(&["--local-store", path.to_str().unwrap()])
}

/// A store made new for each test, so every test may name the same scope.
fn fresh(name: &str) -> Scope {
    Scope::Project(Id::parse(name).unwrap())
}

/// The setting chooses the local store, with its files in its own file, and leaves the shared
/// store's settings unread; unset, as it is unless named, the shared store is the server's.
#[tokio::test]
async fn the_setting_chooses_the_local_store() {
    assert_eq!(settings(&[]).local_store, None);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    let chosen = settings(&[
        "--pd",
        "no.such.host:1",
        "--files-url",
        "nowhere",
        "--local-store",
        path.to_str().unwrap(),
    ]);
    let (store, files) = Store::open(&chosen).await.unwrap();
    assert!(matches!(store, Store::Local(_)));
    assert!(matches!(files, StoreFiles::Local(_)));
    assert!(path.is_file(), "the store is the file the setting names");
    // The local store keeps no old versions, so there is nothing to collect, and collecting
    // changes nothing.
    files.put("a/file", vec![1, 2, 3]).await.unwrap();
    let mut txn = store.begin().await.unwrap();
    txn.put(fresh("p").head(), b"1".to_vec()).await.unwrap();
    txn.commit().await.unwrap();
    let before = backup::digest(&store, &files).await.unwrap();
    store.collect_garbage(0).await.unwrap();
    assert_eq!(backup::digest(&store, &files).await.unwrap(), before);
}

/// A runtime of its own: when it goes, every task the server started goes with it, and with them
/// the last hold on the store's file, which can then be opened anew.
fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap()
}

/// A whole server seeds the local store and every log in it checks out; opened anew, the file
/// holds all of it, to the last byte.
#[test]
fn a_seeded_local_store_opens_again_whole() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    let before = runtime().block_on(async {
        let (store, files) = Store::open(&local_settings(&path)).await.unwrap();
        let service = support::build(&store, &files, construct_regen::geometry());
        seed(&store, &service).await.unwrap();
        let mut snapshot = store.snapshot().await.unwrap();
        assert!(
            verify_log(&mut snapshot, &Scope::Directory)
                .await
                .unwrap()
                .entries
                > 20
        );
        let project = Scope::Project(Id::parse("example-1").unwrap());
        assert!(verify_log(&mut snapshot, &project).await.unwrap().pieces > 0);
        // The shape keeper writes on after the seed; wait until it stops.
        let mut last = backup::digest(&store, &files).await.unwrap();
        loop {
            tokio::time::sleep(Duration::from_millis(1600)).await;
            let now = backup::digest(&store, &files).await.unwrap();
            if now == last {
                break last;
            }
            last = now;
        }
    });
    let after = runtime().block_on(async {
        let (store, files) = Store::open(&local_settings(&path)).await.unwrap();
        backup::digest(&store, &files).await.unwrap()
    });
    assert_eq!(before, after);
}

/// The program itself, told only where the file is: it seeds it, finds every log and shape in it
/// sound, collects, and backs it up, and the backup read into a second file is the same to the
/// last byte; with no store cluster anywhere.
#[test]
fn the_program_runs_on_a_local_store() {
    let dir = tempfile::tempdir().unwrap();
    let (first, second) = (dir.path().join("first"), dir.path().join("second"));
    let backups = url_of(&dir.path().join("backups"));
    let run = |path: &Path, command: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_spare-server"))
            .args(["--local-store", path.to_str().unwrap()])
            .args(["--pd", "no.such.host:1", "--backup-url", &backups])
            .args(command)
            .output()
            .unwrap();
        let printed = String::from_utf8(output.stdout).unwrap();
        assert!(
            output.status.success(),
            "{command:?}: {printed}{}",
            String::from_utf8_lossy(&output.stderr)
        );
        printed
    };
    run(&first, &["seed"]);
    let verified = run(&first, &["verify"]);
    assert!(verified.starts_with("directory: "), "{verified}");
    assert!(verified.contains("example-1: "), "{verified}");
    assert!(!verified.contains("FAILED"), "{verified}");
    run(&first, &["collect"]);
    let digest = run(&first, &["digest"]);
    assert_eq!(digest.trim().len(), 64, "{digest}");
    run(&first, &["backup", "one"]);
    run(&second, &["restore", "one"]);
    assert_eq!(run(&second, &["digest"]), digest);
    assert_eq!(run(&first, &["digest"]), digest);
}

/// While a server holds a local store's file, every command of the program, each of which opens
/// the file itself, is refused, saying the file is open in another program; once the server stops,
/// they run. The server README says so: with a local store, stop the server first.
#[tokio::test]
async fn the_commands_are_refused_while_a_server_holds_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    let backups = url_of(&dir.path().join("backups"));
    let run = |command: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_spare-server"))
            .args(["--local-store", path.to_str().unwrap()])
            .args(["--pd", "no.such.host:1", "--backup-url", &backups])
            .args(command)
            .output()
            .unwrap()
    };
    let server = Store::open(&local_settings(&path)).await.unwrap();
    let commands: [&[&str]; 8] = [
        &["seed"],
        &["verify"],
        &["regenerate", "example-1"],
        &["backup", "one"],
        &["restore", "one"],
        &["digest"],
        &["collect"],
        &["report", "feedback"],
    ];
    for command in commands {
        let output = run(command);
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(
            !output.status.success(),
            "{command:?} ran beside the server"
        );
        assert!(
            said.contains("is open in another program"),
            "{command:?}: {said}"
        );
        assert!(said.contains(path.to_str().unwrap()), "{command:?}: {said}");
    }
    drop(server);
    let output = run(&["digest"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn url_of(folder: &Path) -> String {
    std::fs::create_dir_all(folder).unwrap();
    format!("file://{}", folder.to_str().unwrap())
}

/// A tracker named in part is refused before the server listens: the program stops with the
/// words, rather than serving without the tracker it was told to have.
#[test]
fn a_tracker_named_in_part_stops_the_server_before_it_listens() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    let backups = url_of(&dir.path().join("backups"));
    let output = Command::new(env!("CARGO_BIN_EXE_spare-server"))
        .args(["--local-store", path.to_str().unwrap()])
        .args(["--pd", "no.such.host:1", "--backup-url", &backups])
        .args(["--tracker-repository", "co-op/private", "serve"])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{said}");
    assert!(said.contains("The tracker needs all three"), "{said}");
    assert!(
        !String::from_utf8_lossy(&output.stdout).contains("listening on"),
        "{said}"
    );
}
