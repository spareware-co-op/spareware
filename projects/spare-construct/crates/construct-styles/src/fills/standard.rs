//! The standard fill patterns: one JSON file each in `fill-patterns/`, built in by `build.rs`.
//!
//! Adding a pattern is adding a file there (an ID below 1,000 that no other file has, a name no
//! other has, the families); no list, no other file and no code changes. A file is read with the
//! same reader and the same checks as a project's own pattern.
//!
//! The files are written by hand in a readable spelling; they are read, never compared byte for
//! byte. A file that cannot be read is left out of the set, and [`failures`] says which and why
//! (the crate's tests fail on any), so a faulty file never stops a program.

use crate::fills::pattern::FillPattern;
use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/standard_fills.rs"));

/// The largest ID a standard pattern may have; a project's own start above it.
pub const LAST_STANDARD_ID: u32 = 999;

struct Loaded {
    patterns: Vec<FillPattern>,
    failures: Vec<String>,
}

fn load() -> Loaded {
    let mut patterns: Vec<FillPattern> = Vec::new();
    let mut failures = Vec::new();
    for (file, text) in STANDARD_FILES {
        match serde_json::from_str::<FillPattern>(text) {
            Ok(pattern) if pattern.id.0 > LAST_STANDARD_ID || pattern.id.0 == 0 => {
                failures.push(format!(
                    "{file}: the ID {} is not from 1 to 999",
                    pattern.id.0
                ));
            }
            Ok(pattern) if patterns.iter().any(|seen| seen.id == pattern.id) => {
                failures.push(format!(
                    "{file}: the ID {} is used by another file",
                    pattern.id.0
                ));
            }
            Ok(pattern) if patterns.iter().any(|seen| seen.name == pattern.name) => {
                failures.push(format!(
                    "{file}: the name {:?} is used by another file",
                    pattern.name
                ));
            }
            Ok(pattern) => patterns.push(pattern),
            Err(why) => failures.push(format!("{file}: {why}")),
        }
    }
    patterns.sort_by_key(|pattern| pattern.id);
    Loaded { patterns, failures }
}

fn loaded() -> &'static Loaded {
    static LOADED: OnceLock<Loaded> = OnceLock::new();
    LOADED.get_or_init(load)
}

/// The standard patterns, in order of ID.
pub(crate) fn patterns() -> &'static [FillPattern] {
    &loaded().patterns
}

/// The files that could not be read as a standard pattern, each with why. Empty when the set is
/// sound.
#[must_use]
pub fn failures() -> &'static [String] {
    &loaded().failures
}
