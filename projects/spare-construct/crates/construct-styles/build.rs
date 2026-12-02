//! Lists the standard fill patterns: every `*.json` file in `fill-patterns/` is one pattern and is
//! built into the crate, so adding a pattern is adding a file and touches no list or other file
//! (the golden rule of expanding by files that register themselves). The files are read in the
//! order of their names, and the generated list holds each file's name and text; the crate reads
//! and checks them (`src/fills/standard.rs`, and its tests that every file is a valid pattern with
//! an ID and name of its own).
//!
//! It also stops the build on a file that is not JSON, has no whole `id` from 1 to 999 or no
//! `name`, or whose `id` or `name` another file has: a file that would otherwise be left out of
//! the set when the program runs is a fault found here, by name. (The rest of what makes a
//! pattern sound, its pen and its families, is the crate's reader's, which refuses the whole
//! table at start: `FillPatternTable::check`.) The one dependency is `serde_json`, the crate's own,
//! so no JSON is read by hand.

use serde_json::Value;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;
use std::{env, fs};

const FOLDER: &str = "fill-patterns";

/// A standard pattern's ID is from 1 to this (`src/fills/standard.rs`: `LAST_STANDARD_ID`).
const LAST_ID: u64 = 999;

/// Reads each file, and says in words what is wrong with the set: a file that is not JSON, has no
/// usable `id` or `name`, or repeats another's.
fn check(folder: &std::path::Path, names: &[String]) -> Result<(), String> {
    let mut seen: Vec<(u64, String, &str)> = Vec::new();
    let mut faults: Vec<String> = Vec::new();
    for file in names {
        let path = folder.join(file);
        let text = fs::read_to_string(&path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let value: Value = match serde_json::from_str(&text) {
            Ok(value) => value,
            Err(why) => {
                faults.push(format!("{file}: not JSON: {why}"));
                continue;
            }
        };
        let id = value.get("id").and_then(Value::as_u64);
        let name = value.get("name").and_then(Value::as_str);
        let (Some(id), Some(name)) = (id, name) else {
            faults.push(format!("{file}: needs a whole \"id\" and a \"name\" text"));
            continue;
        };
        if !(1..=LAST_ID).contains(&id) {
            faults.push(format!("{file}: the id {id} is not from 1 to {LAST_ID}"));
        }
        if let Some((_, _, other)) = seen.iter().find(|(seen_id, _, _)| *seen_id == id) {
            faults.push(format!("{file}: the id {id} is also in {other}"));
        }
        if let Some((_, _, other)) = seen.iter().find(|(_, seen_name, _)| seen_name == name) {
            faults.push(format!("{file}: the name {name:?} is also in {other}"));
        }
        seen.push((id, name.to_owned(), file));
    }
    if faults.is_empty() {
        Ok(())
    } else {
        Err(faults.join("; "))
    }
}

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
    check(&folder, &names)?;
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
