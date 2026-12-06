//! Lists the kinds of snap and the shapes built into the crate: every file in `src/kinds/` is one
//! kind (a constant `KIND`), and every file in `src/shapes/` one shape (a constant `SHAPE`, and a
//! type named as the file in upper camel case: `segment.rs` holds `Segment`). Adding a kind or a
//! shape is adding a file, which touches no list or other file (the golden rule of expanding by
//! files that register themselves). The generated lists, in the order of the files' names, are
//! included by `src/kinds/mod.rs` and `src/shapes/mod.rs`. Their order decides nothing: each kind
//! carries its own rank, and the crate's tests refuse two kinds with one id, one pair of keys or
//! one rank, and two shapes with one name.
//!
//! It stops the build on a file whose name is not a Rust module's name (lower case letters, digits
//! and `_`, starting with a letter), by name, so no file is left out without a word.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::{env, fs};

/// The modules of a folder: its `.rs` files other than `mod.rs`, by their names without `.rs`,
/// sorted.
fn modules(folder: &Path) -> Result<Vec<String>, String> {
    let entries =
        fs::read_dir(folder).map_err(|e| format!("cannot read {}: {e}", folder.display()))?;
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("cannot read {}: {e}", folder.display()))?;
        let Ok(name) = entry.file_name().into_string() else {
            return Err(format!("{}: a file's name is not text", folder.display()));
        };
        let Some(stem) = name.strip_suffix(".rs") else {
            continue;
        };
        if stem == "mod" {
            continue;
        }
        let good = stem.starts_with(|c: char| c.is_ascii_lowercase())
            && stem
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        if !good {
            return Err(format!(
                "{}: {name} is not a module's name (lower case letters, digits and _)",
                folder.display()
            ));
        }
        names.push(stem.to_owned());
    }
    names.sort();
    Ok(names)
}

/// A module's name in upper camel case: `reference_plane` is `ReferencePlane`.
fn camel(stem: &str) -> String {
    let mut out = String::new();
    for word in stem.split('_') {
        let mut letters = word.chars();
        if let Some(first) = letters.next() {
            out.push(first.to_ascii_uppercase());
            out.extend(letters);
        }
    }
    out
}

/// The `mod` line of each module, by its file's whole path, so the list can be included from the
/// build's own folder.
fn mod_lines(folder: &Path, names: &[String], source: &mut String) -> Result<(), String> {
    for name in names {
        let path = folder.join(format!("{name}.rs"));
        writeln!(
            source,
            "#[path = {:?}]\nmod {name};",
            path.display().to_string()
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn run() -> Result<(), String> {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").map_err(|e| e.to_string())?);
    let out = PathBuf::from(env::var("OUT_DIR").map_err(|e| e.to_string())?);

    let folder = manifest.join("src").join("kinds");
    let names = modules(&folder)?;
    let mut source = String::new();
    mod_lines(&folder, &names, &mut source)?;
    source.push_str(
        "/// Every kind of snap built into the crate, one to a file under `src/kinds/`, in the order \
         of their files' names; each carries its own rank.\npub const KINDS: &[crate::Kind] = &[\n",
    );
    for name in &names {
        writeln!(source, "    {name}::KIND,").map_err(|e| e.to_string())?;
    }
    source.push_str("];\n");
    fs::write(out.join("kinds.rs"), source).map_err(|e| e.to_string())?;

    let folder = manifest.join("src").join("shapes");
    let names = modules(&folder)?;
    let mut source = String::new();
    mod_lines(&folder, &names, &mut source)?;
    for name in &names {
        writeln!(source, "pub use {name}::{};", camel(name)).map_err(|e| e.to_string())?;
    }
    source.push_str(
        "/// Every shape built into the crate, one to a file under `src/shapes/`, in the order of \
         their files' names: how each is read from the page's JSON.\npub(crate) const SHAPES: \
         &[crate::shape::Reader] = &[\n",
    );
    for name in &names {
        writeln!(source, "    {name}::SHAPE,").map_err(|e| e.to_string())?;
    }
    source.push_str("];\n");
    fs::write(out.join("shapes.rs"), source).map_err(|e| e.to_string())?;

    println!("cargo::rerun-if-changed=src/kinds");
    println!("cargo::rerun-if-changed=src/shapes");
    println!("cargo::rerun-if-changed=build.rs");
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("construct-snap build: {why}");
            ExitCode::FAILURE
        }
    }
}
