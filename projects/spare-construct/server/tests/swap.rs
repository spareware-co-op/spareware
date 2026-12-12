//! The geometry interface really is the only join. The whole server runs here on a second, different
//! shape generator: the same seed through the same doors, every rule, packages and bridges, in a
//! few lines more than the normal setup. Then the stores are compared: the data layout and the edit
//! log are identical, and only the shapes differ.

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

mod support;

use construct_model::geometry::{
    Bounds, Built, Display, Edition, FaceName, Geometry, GeometryError, Mesh, Recipe,
};
use construct_model::rows::{BuiltElement, BuiltResult};
use construct_regen::regenerator::Regenerator;
use kit_core::Id;
use kit_store::memory::{Memory, MemoryFiles};
use kit_store::{Kv, Prefix, Reader, Scope, from_row};
use kit_sync::read_log;
use serde_json::Value;
use spare_server::seed::seed;
use spare_server::service::View;
use std::collections::BTreeSet;
use std::sync::Arc;
use support::build;

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

/// Every shape is a three-sided prism, in a format nothing else has seen.
struct Prisms;

impl Geometry for Prisms {
    fn edition(&self) -> Edition {
        Edition {
            engine: "test.prisms".to_owned(),
            version: 9,
            name_scheme: 4,
            report: None,
        }
    }

    fn build(&self, recipe: &Recipe) -> Result<Built, GeometryError> {
        let arg = |name: &str| recipe.args.get(name).and_then(Value::as_i64);
        // A layered wall holds its line as stored lengths, so it is a prism of a metre's side.
        let line = recipe.args.contains_key("start").then_some(1000);
        let side = arg("length")
            .or(arg("width"))
            .or(line)
            .ok_or(GeometryError {
                code: "NoSide".to_owned(),
                message: "a prism needs a side".to_owned(),
            })?;
        let height = arg("height").unwrap_or(1);
        let mesh = Mesh {
            positions: vec![0, 0, 0, side, 0, 0, 0, side, 0, 0, 0, height],
            indices: vec![0, 1, 2, 0, 1, 3, 1, 2, 3, 2, 0, 3],
        };
        let display = |lod| Display {
            lod,
            deviation: i64::from(lod),
            mesh: mesh.clone(),
            outline: vec![[0, 0], [side, 0], [0, side]],
            top: Vec::new(),
            parts: Vec::new(),
            plan: Vec::new(),
            lines: Vec::new(),
        };
        Ok(Built {
            body: format!("prism/{side}/{height}").into_bytes(),
            bounds: Bounds {
                min: [0, 0, 0],
                max: [side, side, height],
            },
            names: vec![
                FaceName {
                    name: "p.a".to_owned(),
                    role: "exterior".to_owned(),
                },
                FaceName {
                    name: "p.b".to_owned(),
                    role: "interior".to_owned(),
                },
                FaceName {
                    name: "p.c".to_owned(),
                    role: "top".to_owned(),
                },
            ],
            displays: (0..4).map(display).collect(),
        })
    }
}

/// The store's keys with what can't match taken out: hashes of shapes, the cells they cover, random
/// client IDs and log
/// numbers, which move with when a checkpoint happened to land. The display index keeps its
/// document and element and loses only the display's hash, so the two stores must index the same
/// elements, except those in `unbuilt`, which a generator may fail to build and so name no display.
fn layout(store: &Memory, unbuilt: &BTreeSet<String>) -> BTreeSet<String> {
    let mut tables = BTreeSet::new();
    for key in store.keys() {
        let parts: Vec<&str> = key.split('/').collect();
        if let [project, "shown", document, _display, element] = parts[..] {
            if !unbuilt.contains(&format!("{project}/{document}/{element}")) {
                tables.insert(format!("{project}/shown/{document}/{element}"));
            }
            continue;
        }
        let keep = match parts.get(1) {
            Some(&"body" | &"display" | &"area" | &"client" | &"log") => 2,
            _ => parts.len(),
        };
        tables.insert(parts[..keep].join("/"));
    }
    tables
}

/// The elements (as `project/document/element`) whose built row says the build failed.
async fn unbuilt_in(store: &Memory) -> BTreeSet<String> {
    let mut snapshot = store.snapshot().await.unwrap();
    let mut failed = BTreeSet::new();
    for (key, value) in snapshot.scan(&Prefix::everything()).await.unwrap() {
        let parts: Vec<&str> = key.as_str().split('/').collect();
        if let [project, "built", document, element] = parts[..] {
            let row: BuiltElement = from_row(&value).unwrap();
            if matches!(row.result, BuiltResult::Failed { .. }) {
                failed.insert(format!("{project}/{document}/{element}"));
            }
        }
    }
    failed
}

async fn edits(store: &Memory, project: &str) -> Vec<Value> {
    let mut snapshot = store.snapshot().await.unwrap();
    let scope = Scope::Project(i(project));
    let log = read_log(&mut snapshot, &scope, 0, u64::MAX - 1)
        .await
        .unwrap();
    log.iter()
        .filter(|entry| entry.cmd != "document.checkpoint")
        .map(|entry| {
            let mut args = entry.args.clone();
            // A package's bytes hold the shapes, so its hash differs. That's the file, not the edit.
            if entry.cmd == "package.publish" {
                args["file"] = Value::Null;
                args["sha256"] = Value::Null;
                args["seq"] = Value::Null;
            }
            serde_json::json!({
                "cmd": entry.cmd, "target": entry.target.as_str(), "args": args,
                "changes": entry.changes, "author": entry.author.as_str(),
            })
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_generator_runs_the_whole_server_and_changes_only_the_shapes() {
    let (plain, plain_files) = (Memory::new(), MemoryFiles::default());
    let service = build(&plain, &plain_files, construct_regen::geometry());
    seed(&plain, &service).await.unwrap();

    let (store, files) = (Memory::new(), MemoryFiles::default());
    let prisms: Arc<dyn Geometry> = Arc::new(Prisms);
    let service = build(&store, &files, prisms.clone());
    seed(&store, &service).await.unwrap();

    let (anna, project, model) = (i("anna"), i("example-1"), i("arch-model"));
    let view = View {
        level: i("1"),
        x0: 0,
        y0: 0,
        x1: 9000,
        y1: 9000,
    };
    let area = service.area(&anna, &project, &model, &view).await.unwrap();
    assert!(
        !area.pieces.is_empty(),
        "the area index needs nothing but bounds"
    );

    let shown = service
        .shape(&anna, &project, &model, &i("W-101"), Some(3))
        .await
        .unwrap();
    assert_eq!(shown.display.as_ref().unwrap().outline.len(), 3);
    let BuiltResult::Shape {
        names, displays, ..
    } = &shown.built.result
    else {
        panic!("it builds");
    };
    assert_eq!(names.len(), 3);
    assert_eq!(displays.len(), 4);
    assert_eq!(shown.built.edition, prisms.edition());

    let regen = Regenerator::new(store.clone(), files.clone(), prisms)
        .with_bounds(construct_api::cloud::Tools::bounds());
    assert_eq!(regen.verify(&project).await.unwrap(), 26);

    for project in [
        "example-1",
        "example-1-bridged",
        "riverside",
        "riverside-bridged",
    ] {
        assert_eq!(
            edits(&store, project).await,
            edits(&plain, project).await,
            "{project}"
        );
    }
    // The second generator cannot build a grid line (it needs a side), so those five elements,
    // exactly, fail in it and build in the other; any other element that fails in one generator
    // and builds in the other, or fails in both, fails this test.
    let grid_lines: BTreeSet<String> = ["GL-1", "GL-2", "GL-A", "GL-B", "GL-C"]
        .iter()
        .map(|element| format!("p:example-1/site-setout/{element}"))
        .collect();
    assert_eq!(unbuilt_in(&store).await, grid_lines);
    assert_eq!(unbuilt_in(&plain).await, BTreeSet::new());
    assert_eq!(layout(&store, &grid_lines), layout(&plain, &grid_lines));
    let plain_bodies = plain.keys().iter().filter(|k| k.contains("/body/")).count();
    let bodies = store.keys().iter().filter(|k| k.contains("/body/")).count();
    assert_ne!((plain_bodies, bodies), (0, 0));
}

/// Every file under `folder`, in its folders too, so that a module split into a folder of its own
/// is read like any other file.
fn files_under(folder: &std::path::Path, files: &mut Vec<String>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files_under(&path, files);
        } else {
            files.push(path.display().to_string());
        }
    }
}

/// Nothing above the interface names the stand-in, so swapping it is the one line in
/// `construct_regen::geometry`.
#[test]
fn only_the_regen_crate_knows_the_stand_in() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    let mut files = vec![
        format!("{root}/app/connect.js"),
        format!("{root}/app/view3d.js"),
    ];
    // The page's core and its tools, every module in their folders (note A96).
    let mut folders = vec![format!("{root}/app/core"), format!("{root}/app/tools")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path.display().to_string());
            } else {
                files.push(path.display().to_string());
            }
        }
    }
    assert!(
        files.len() > 2,
        "the page's modules are not where this test looks"
    );
    for folder in [
        "server/src",
        "crates/construct-api/src/cloud",
        "crates/construct-model/src",
    ] {
        files_under(
            std::path::Path::new(&format!("{root}/{folder}")),
            &mut files,
        );
    }
    // The folders are read whole: a module's own folder (construct-api's `cloud/dimensions/`)
    // is among them.
    assert!(
        files
            .iter()
            .any(|file| file.ends_with("cloud/dimensions/equalize.rs")),
        "the files in a module's folder are read too"
    );
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for word in ["stand_in", "Boxes", "BoxGeometry", "shape.w", "BoxBody"] {
            assert!(!text.contains(word), "{file} knows about {word}");
        }
    }
}
