//! Lists the standard fill patterns: every `*.json` file in `fill-patterns/` is one pattern and is
//! built into the crate, so adding a pattern is adding a file and touches no list or other file
//! (the golden rule of expanding by files that register themselves). The files are read in the
//! order of their names, and the generated list holds each file's name and text; the crate reads
//! and checks them (`src/fills/standard.rs`, and its tests that every file is a valid pattern with
//! an ID and name of its own).
//!
//! Dependency-free on purpose: it only lists a folder and writes one source file into Cargo's
//! output folder.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;
use std::{env, fs};

const FOLDER: &str = "fill-patterns";

fn run() -> Result<(), String> {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").map_err(|e| e.to_string())?);
    let out = PathBuf::from(env::var("OUT_DIR").map_err(|e| e.to_string())?);
    let folder = manifest.join(FOLDER);
    let mut names: Vec<String> = fs::read_dir(&folder)
        .map_err(|e| format!("cannot read {}: {e}", folder.display()))?
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| {
            std::path::Path::new(name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        })
        .collect();
    names.sort();
    let mut source = String::from(
        "/// Each standard fill pattern's file name and text, in the order of the names.\n",
    );
    source.push_str("pub(crate) const STANDARD_FILES: &[(&str, &str)] = &[\n");
    for name in &names {
        writeln!(
            source,
            "    ({name:?}, include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/{FOLDER}/{name}\"))),"
        )
        .map_err(|e| e.to_string())?;
    }
    source.push_str("];\n");
    fs::write(out.join("standard_fills.rs"), source).map_err(|e| e.to_string())?;
    println!("cargo::rerun-if-changed={FOLDER}");
    println!("cargo::rerun-if-changed=build.rs");
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("construct-styles build: {why}");
            ExitCode::FAILURE
        }
    }
}
