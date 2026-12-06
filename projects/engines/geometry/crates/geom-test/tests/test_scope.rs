//! The selection of crates whose tests a pull request runs (`geom_test::test_scope`; chapter
//! 28.17), held to the crate graph, read here independently, and to the workflows that apply it.
//! Each check is a function of what it reads, and each is shown to fail on planted mistakes:
//!
//! - `a_change_runs_every_crate_whose_tests_build_it`: for every workspace crate X, a change to its
//!   code runs exactly the tests of every crate whose test binaries link X (itself, its normal and
//!   build dependencies' closure, its development dependencies' closure) and of every crate that
//!   reads files outside its folder; a change to X's tests runs X's and the readers'.
//! - `a_file_outside_every_crate_runs_everything`: a workflow, `Cargo.lock`, `.cargo/`, the toolchain
//!   file and an architecture chapter each run every crate's tests, and so does no change list.
//! - `a_file_no_crate_builds_runs_only_the_readers`: a file of geom-solidcore, the one folder the
//!   root Cargo.toml excludes, runs only the crates that read outside their folder, and reaches
//!   nothing `geom-bench` builds. Planted: no folder set apart (every crate runs), and an excluded
//!   folder that holds a workspace crate (it is not set apart).
//! - `a_crate_that_reads_outside_its_folder_is_found`: the words that mark a read outside a
//!   crate's folder are found in planted sources, and the repository's readers include
//!   `geom-test`.
//! - `the_suites_run_the_selection`: `kernel.yml`'s job `scope` runs `kernel-quality test-scope`
//!   on a pull request's changed files, and its suites test only the crates it names, keeping
//!   their job names, with nextest told that a part with no test passes (`NEXTEST_NO_TESTS`); `kernel-bench.yml`'s count
//!   gates measure only when the change reaches what `geom-bench` builds.
//! - `a_changed_map_row_or_ledger_entry_runs_the_crates_it_names`: a change to one crate's row of
//!   the repository's `MAP.json`, or to one survivor of its quality ledger, read against the
//!   unchanged file, runs exactly that crate's tests, the readers' and the tests of the crates that
//!   read the file whole; a change that cannot be placed runs everything; the count gates measure
//!   only when `geom-bench` is named or reads the file; and the Kani proofs run only where their
//!   code reads the file. Planted: the changed entries dropped, so the named crate does not run.
//! - `the_crates_that_read_a_shared_file_whole_are_found`: every crate whose Rust sources hold a
//!   string naming `MAP.json` or `quality-ledger.json`, found here by plain text, is among the
//!   readers `geom_test::shared` finds, and `geom-test` reads both.
//! - `the_release_suite_shares_run_every_crate_once`: the release suite's shares of every crate
//!   (`Selection::parts`, by `suite-times.tsv`) hold each crate but those set apart in exactly one
//!   share, for any number of shares, and the step output `parts` is those shares numbered from 1;
//!   `suite-times.tsv` names only workspace crates. Planted: a crate dropped, a crate in two shares,
//!   the crate set apart left in.
//! - `the_selections_read_the_shared_files_against_the_base`: `kernel.yml`'s scope, the Kani
//!   selection and the count gates' reach each pass the change's base (`--base`). Planted: each
//!   `--base` taken out.
//! - `the_count_gates_measure_only_a_file_that_reaches_geom_bench`: `kernel-bench.yml`'s step
//!   "Decide what to measure" is run, as the runner runs it, on planted changes in a scratch
//!   repository, with the real `kernel-quality` on the real crate graph: a change to
//!   geom-solidcore's `tests/interim.json` alone, or beside a Construct document, measures
//!   nothing; a file geom-bench builds (its own, a crate it links, among them the crates outside
//!   the kernel's folder, `engine-geometry` and `kit-core`, `Cargo.lock`, the workflow) measures,
//!   alone or among files that do not, and a file of a crate it does not build does not. The merge
//!   queue asks the same, and a push to main measures whenever a kernel file changed. Planted: the
//!   tool not told which files in no crate count, the two folders left out of the list of files
//!   that can change a count, the answer unused, the merge queue not asked.
//! - `every_crate_geom_bench_builds_on_is_in_both_path_filters`: from `cargo metadata`, the folder
//!   of every path dependency in geom-bench's whole closure (not only the direct ones) is matched
//!   by the `pull_request` and the `push` path filters of `kernel-bench.yml`, so a new dependency
//!   cannot fall out of them. Planted: a folder out of one filter, out of the other, out of both,
//!   and a new folder.
//! - `the_fuel_compare_runs_when_the_merge_base_has_the_guest`: the step's `base_fuel` output is
//!   `true` when the merge base has the fuel host and `geom-bench-guest.rs`, and `false` without
//!   either or with the guest's first name; the fuel job's "Compare the fuel with the merge base"
//!   step runs on it. Planted: the line continuation written as the two characters `\n`, as it was,
//!   which made `git cat-file` ask for an object `n` too and the comparison never run.
//! - `a_toolchain_bump_is_refused_beside_a_change_to_any_crate_that_geom_bench_builds_on`: the step
//!   refuses a pinned-toolchain bump beside a change in the kernel, `engine-geometry` or
//!   `kit-core`. Planted: only the kernel's folder looked at.
//! - `a_file_in_no_crate_counts_only_when_the_caller_lists_it`: `Scope::without_unlisted_outsiders`
//!   keeps the files in a crate or in the folder the workspace excludes, and of those in no crate
//!   only the listed ones.
//! - `the_wasm_dev_parts_run_every_unit_once`: `kernel-dev.yml`'s `wasm` job's matrix is exactly
//!   what `wasm_dev_matrix` writes for the development crates' test units (from `cargo metadata`)
//!   by `wasm-dev-times.tsv`, every unit is in exactly one part, the table lists exactly those
//!   units, and the job's step runs each part's arguments under wasmtime. Planted: a unit dropped
//!   from a part, a unit in two parts, a flag of no unit's form.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "counts; the rules are for kernel code"
)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use geom_test::coverage::parse_times;
use geom_test::coverage::plan_problems;
use geom_test::deps::cargo_metadata;
use geom_test::shared::{self, Changes, Reach};
use geom_test::test_scope::{
    SUITE_TIMES, Scope, Selection, WASM_DEV_CRATES, WASM_DEV_TIMES, apart, text_reads_outside,
    wasm_dev_matrix, wasm_dev_parts, wasm_dev_units,
};
use serde_json::Value;
use yaml_rust2::{Yaml, YamlLoader};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(5)
        .unwrap()
        .to_path_buf()
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel))
        .unwrap()
        .replace("\r\n", "\n")
}

fn parse(text: &str) -> Yaml {
    let mut docs = YamlLoader::load_from_str(text).unwrap();
    assert_eq!(docs.len(), 1, "one document");
    docs.remove(0)
}

fn metadata() -> Value {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    cargo_metadata(&cargo, &root().join("Cargo.toml")).unwrap()
}

/// The workspace's members, by name, with their folder from the root (ending in `/`).
fn members(metadata: &Value) -> BTreeMap<String, String> {
    let root = format!(
        "{}/",
        metadata["workspace_root"]
            .as_str()
            .unwrap()
            .replace('\\', "/")
            .trim_end_matches('/')
    );
    let ids: BTreeSet<&str> = metadata["workspace_members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    metadata["packages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| ids.contains(p["id"].as_str().unwrap()))
        .map(|p| {
            let manifest = p["manifest_path"].as_str().unwrap().replace('\\', "/");
            let folder = manifest
                .strip_prefix(&root)
                .unwrap()
                .strip_suffix("Cargo.toml")
                .unwrap()
                .to_owned();
            (p["name"].as_str().unwrap().to_owned(), folder)
        })
        .collect()
}

/// Each member's dependencies among the members, by kind: normal and build, and development.
fn edges(
    metadata: &Value,
) -> (
    BTreeMap<String, BTreeSet<String>>,
    BTreeMap<String, BTreeSet<String>>,
) {
    let names: BTreeMap<&str, &str> = metadata["packages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["id"].as_str().unwrap(), p["name"].as_str().unwrap()))
        .collect();
    let ids: BTreeSet<&str> = metadata["workspace_members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    let mut built: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut dev: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for node in metadata["resolve"]["nodes"].as_array().unwrap() {
        let id = node["id"].as_str().unwrap();
        if !ids.contains(id) {
            continue;
        }
        for d in node["deps"].as_array().unwrap() {
            let pkg = d["pkg"].as_str().unwrap();
            if !ids.contains(pkg) {
                continue;
            }
            for k in d["dep_kinds"].as_array().unwrap() {
                let to = if k["kind"].as_str() == Some("dev") {
                    &mut dev
                } else {
                    &mut built
                };
                to.entry(names[id].to_owned())
                    .or_default()
                    .insert(names[pkg].to_owned());
            }
        }
    }
    (built, dev)
}

/// What `start`'s test binaries link: `start`, and the normal and build closure of `start` and of
/// each of its development dependencies.
fn links(
    built: &BTreeMap<String, BTreeSet<String>>,
    dev: &BTreeMap<String, BTreeSet<String>>,
    start: &str,
) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut stack: Vec<String> = vec![start.to_owned()];
    stack.extend(dev.get(start).into_iter().flatten().cloned());
    while let Some(c) = stack.pop() {
        if out.insert(c.clone()) {
            stack.extend(built.get(&c).into_iter().flatten().cloned());
        }
    }
    out
}

/// The crates a selection runs.
fn running(selection: &Selection) -> BTreeSet<String> {
    selection.running().into_iter().map(str::to_owned).collect()
}

/// What a selection gets wrong against the graph: for each crate X, a change to its code that
/// does not run (or runs beyond) the tests that link X and the readers', and a change to its tests
/// that runs any but X's and the readers'.
fn graph_problems(
    select: &dyn Fn(&[String]) -> Selection,
    metadata: &Value,
    readers: &BTreeSet<String>,
) -> Vec<String> {
    let members = members(metadata);
    let (built, dev) = edges(metadata);
    let mut found = Vec::new();
    for (x, folder) in &members {
        let mut want: BTreeSet<String> = members
            .keys()
            .filter(|y| links(&built, &dev, y).contains(x))
            .cloned()
            .collect();
        want.extend(readers.iter().cloned());
        let got = running(&select(&[format!("{folder}src/lib.rs")]));
        for y in want.difference(&got) {
            found.push(format!(
                "a change to {x} does not run {y}'s tests, though they build or read it"
            ));
        }
        for y in got.difference(&want) {
            found.push(format!(
                "a change to {x} runs {y}'s tests, which do not build it"
            ));
        }
        let mut own: BTreeSet<String> = readers.clone();
        own.insert(x.clone());
        let got = running(&select(&[format!("{folder}tests/a_test.rs")]));
        if got != own {
            found.push(format!(
                "a change to {x}'s tests runs {got:?}, not {x}'s and the readers'"
            ));
        }
    }
    found
}

#[cfg_attr(
    target_family = "wasm",
    ignore = "reads the repository and runs cargo metadata, which a WebAssembly test cannot"
)]
#[test]
fn a_change_runs_every_crate_whose_tests_build_it() {
    let metadata = metadata();
    let scope = Scope::read(&metadata).unwrap();
    let readers = scope.readers().clone();
    let select = |files: &[String]| scope.select(Some(files));
    let found = graph_problems(&select, &metadata, &readers);
    assert!(found.is_empty(), "{found:#?}");
    // The check reaches something: some crate's tests are skipped on a change to geom-num's tests.
    let num = members(&metadata)["geom-num"].clone();
    let got = running(&select(&[format!("{num}tests/x.rs")]));
    assert!(got.len() < members(&metadata).len(), "{got:?}");

    // Planted: development dependencies not followed.
    let (_, dev) = edges(&metadata);
    let mut no_dev = metadata.clone();
    for node in no_dev["resolve"]["nodes"].as_array_mut().unwrap() {
        for d in node["deps"].as_array_mut().unwrap() {
            let kinds = d["dep_kinds"].as_array_mut().unwrap();
            kinds.retain(|k| k["kind"].as_str() != Some("dev"));
        }
    }
    assert!(dev.values().any(|d| !d.is_empty()));
    let blind = Scope::new(&no_dev, readers.clone()).unwrap();
    let found = graph_problems(&|f| blind.select(Some(f)), &metadata, &readers);
    assert!(
        found.iter().any(|p| p.contains("does not run")),
        "{found:#?}"
    );
    // Planted: the readers forgotten.
    let unread = Scope::new(&metadata, BTreeSet::new()).unwrap();
    let found = graph_problems(&|f| unread.select(Some(f)), &metadata, &readers);
    assert!(
        found
            .iter()
            .any(|p| p.contains("does not run geom-test's tests")),
        "{found:#?}"
    );
    // Planted: a selection that runs only the changed crate.
    let found = graph_problems(
        &|f| {
            let all = scope.select(Some(f));
            let only: Vec<String> = f.to_vec();
            let mut s = all;
            for e in &mut s.crates {
                let folder = &members(&metadata)[&e.name];
                if !only.iter().any(|o| o.starts_with(folder.as_str())) {
                    e.why = None;
                }
            }
            s
        },
        &metadata,
        &readers,
    );
    assert!(
        found.iter().any(|p| p.contains("does not run")),
        "{found:#?}"
    );
}

/// Files in no crate's folder, of each kind the rule names.
const OUTSIDE: [&str; 6] = [
    ".github/workflows/kernel.yml",
    "Cargo.lock",
    ".cargo/config.toml",
    "rust-toolchain.toml",
    "projects/engines/geometry/architecture/28-testing.md",
    "projects/engines/geometry/MAP.json",
];

#[cfg_attr(
    target_family = "wasm",
    ignore = "reads the repository and runs cargo metadata, which a WebAssembly test cannot"
)]
#[test]
fn a_file_outside_every_crate_runs_everything() {
    let metadata = metadata();
    let scope = Scope::read(&metadata).unwrap();
    let all: BTreeSet<String> = members(&metadata).into_keys().collect();
    let outside = |select: &dyn Fn(&[String]) -> Selection| -> Vec<String> {
        OUTSIDE
            .iter()
            .filter(|f| running(&select(&[(**f).to_owned()])) != all)
            .map(|f| (*f).to_owned())
            .collect()
    };
    assert_eq!(outside(&|f| scope.select(Some(f))), Vec::<String>::new());
    assert_eq!(running(&scope.select(None)), all);
    let outputs: BTreeMap<String, String> = scope.select(None).outputs().into_iter().collect();
    assert_eq!(outputs["all"], "true");
    assert_eq!(
        outputs["crates"]
            .split(' ')
            .map(str::to_owned)
            .collect::<BTreeSet<_>>(),
        all
    );
    assert!(
        scope
            .build_reached(Some(&["Cargo.lock".to_owned()]), "geom-bench")
            .is_some()
    );
    // Planted: a selection that reads only the files under projects/.
    let found = outside(&|f| {
        let kept: Vec<String> = f
            .iter()
            .filter(|p| p.starts_with("projects/"))
            .cloned()
            .collect();
        scope.select(Some(&kept))
    });
    assert!(found.contains(&"Cargo.lock".to_owned()), "{found:?}");
}

#[cfg_attr(
    target_family = "wasm",
    ignore = "reads the repository and runs cargo metadata, which a WebAssembly test cannot"
)]
#[test]
fn a_file_no_crate_builds_runs_only_the_readers() {
    let metadata = metadata();
    let scope = Scope::read(&metadata).unwrap();
    let all: BTreeSet<String> = members(&metadata).into_keys().collect();
    let folder = "projects/engines/geometry/geom-solidcore/";
    assert_eq!(scope.apart(), [folder.to_owned()]);
    let file = [format!("{folder}tests/cases.rs")];
    let readers: BTreeSet<String> = scope.readers().iter().cloned().collect();
    assert!(
        readers.contains("geom-test") && readers != all,
        "{readers:?}"
    );
    assert_eq!(running(&scope.select(Some(&file))), readers);
    assert!(scope.build_reached(Some(&file), "geom-bench").is_none());
    // Planted: the same scope with no folder set apart runs every crate.
    let unset = scope.clone().with_apart(Vec::new());
    assert_eq!(running(&unset.select(Some(&file))), all);
    // Planted: an excluded folder that holds a workspace crate is not apart.
    let manifest = read("Cargo.toml");
    let planted = manifest.replacen(
        "exclude = [\"projects/engines/geometry/geom-solidcore\"]",
        "exclude = [\"projects/engines/geometry/geom-solidcore\", \"projects/engines/geometry/crates/geom-num\"]",
        1,
    );
    assert_ne!(planted, manifest, "the planted edit applies");
    assert_eq!(apart(&planted, &metadata).unwrap(), [folder.to_owned()]);
}

#[cfg_attr(
    target_family = "wasm",
    ignore = "reads the repository and runs cargo metadata, which a WebAssembly test cannot"
)]
#[test]
fn a_crate_that_reads_outside_its_folder_is_found() {
    for text in [
        "let p = Path::new(env!(\"CARGO_MANIFEST_DIR\")).join(\"../geom-num/src\");",
        "let root = here.ancestors().nth(4);",
        "let up = dir.parent().unwrap();",
        "let m = cargo_metadata(&cargo, &manifest);",
        "const X: &str = include_str!(\"../../MAP.json\");",
    ] {
        assert!(text_reads_outside(text), "{text}");
    }
    assert!(!text_reads_outside(
        "let p = Path::new(env!(\"CARGO_MANIFEST_DIR\")).join(\"tests/data\");"
    ));
    let scope = Scope::read(&metadata()).unwrap();
    assert!(
        scope.readers().contains("geom-test"),
        "{:?}",
        scope.readers()
    );
    let missing: Vec<&String> = scope
        .folders()
        .keys()
        .filter(|c| !scope.readers().contains(*c))
        .collect();
    assert!(!missing.is_empty(), "every crate reads outside its folder");
}

/// What is wrong with the workflows against the selection.
fn workflow_problems(kernel: &str, bench: &str) -> Vec<String> {
    let mut found = Vec::new();
    let k = parse(kernel);
    let text = |y: &Yaml| y.as_str().unwrap_or_default().replace('\n', " ");
    let scope = &k["jobs"]["scope"];
    let runs: Vec<String> = scope["steps"]
        .as_vec()
        .into_iter()
        .flatten()
        .map(|s| text(&s["run"]))
        .collect();
    if !runs.iter().any(|r| {
        r.contains("kernel-quality -- test-scope $SCOPE")
            && r.contains("--github-output \"$GITHUB_OUTPUT\"")
    }) {
        found.push("kernel.yml's job scope does not run `kernel-quality test-scope`".to_owned());
    }
    if !runs
        .iter()
        .any(|r| r.contains("git diff --no-ext-diff --no-renames --name-only \"$BASE\" HEAD"))
        || text(&scope["steps"][3]["env"]["BASE"]) != "${{ needs.changes.outputs.base }}"
    {
        found.push("kernel.yml's job scope does not read the change's files".to_owned());
    }
    if text(&scope["outputs"]["crates"]) != "${{ steps.scope.outputs.crates }}" {
        found.push("kernel.yml's job scope does not hand on its crates".to_owned());
    }
    for job in [
        "linux",
        "suite",
        "suite-cross-build",
        "suite-cross",
        "suite-cross-doc",
        "wasm-build",
        "wasm-suite",
    ] {
        let y = &k["jobs"][job];
        let needs: Vec<String> = y["needs"]
            .as_vec()
            .into_iter()
            .flatten()
            .filter_map(|n| n.as_str().map(str::to_owned))
            .collect();
        if !needs.iter().any(|n| n == "scope") {
            found.push(format!("{job} does not need the job scope"));
        }
        // A job is skipped by its event, never by the selection as a whole, so each part reports.
        if text(&y["if"]).contains("scope") {
            found.push(format!(
                "{job} is skipped on the selection as a whole, so its parts would not report"
            ));
        }
        let steps: Vec<&Yaml> = y["steps"].as_vec().into_iter().flatten().collect();
        let lists = steps.iter().any(|s| {
            text(&s["env"]["SELECTED"]) == "${{ needs.scope.outputs.crates }}"
                && text(&s["run"]).contains("case \" $SELECTED \" in")
        });
        if !lists {
            found.push(format!("{job} does not narrow its crates to the selection"));
        }
        for s in steps.iter().filter(|s| {
            let r = text(&s["run"]);
            r.contains("$KERNEL_CRATES") && !r.contains("KERNEL_CRATES=")
        }) {
            if !text(&s["if"]).contains("env.KERNEL_CRATES != ''") {
                found.push(format!(
                    "{job}'s step {:?} runs with no crate selected",
                    s["name"].as_str().unwrap_or_default()
                ));
            }
        }
        let nextest = steps
            .iter()
            .any(|s| text(&s["run"]).contains("cargo nextest run"));
        if nextest && text(&y["env"]["NEXTEST_NO_TESTS"]) != "pass" {
            found.push(format!(
                "{job} fails a part the selection left without a test"
            ));
        }
    }
    let b = parse(bench);
    let decide = b["jobs"]["scope"]["steps"]
        .as_vec()
        .into_iter()
        .flatten()
        .map(|s| text(&s["run"]))
        .collect::<Vec<_>>()
        .join("\n");
    if !decide.contains("kernel-quality -- test-scope --changed")
        || !decide.contains("--build-of geom-bench")
    {
        found.push(
            "kernel-bench.yml's scope does not ask whether the change reaches geom-bench's build"
                .to_owned(),
        );
    }
    found
}

#[cfg_attr(
    target_family = "wasm",
    ignore = "reads the repository's files, which a WebAssembly test run cannot"
)]
#[test]
fn the_suites_run_the_selection() {
    let kernel = read(".github/workflows/kernel.yml");
    let bench = read(".github/workflows/kernel-bench.yml");
    let found = workflow_problems(&kernel, &bench);
    assert!(found.is_empty(), "{found:#?}");
    for (from, to, said) in [
        (
            "kernel-quality -- test-scope $SCOPE",
            "kernel-quality -- fuzz-scope $SCOPE",
            "does not run `kernel-quality test-scope`",
        ),
        (
            "NEXTEST_NO_TESTS: pass",
            "NEXTEST_NO_TESTS: fail",
            "fails a part the selection left",
        ),
        (
            "case \" $SELECTED \" in",
            "case \" $OTHER \" in",
            "does not narrow its crates",
        ),
        (
            "&& env.KERNEL_CRATES != ''",
            "",
            "runs with no crate selected",
        ),
        (
            "--name-only \"$BASE\" HEAD > \"$RUNNER_TEMP/changed.txt\"\n            echo \"SCOPE=--changed",
            "--name-only HEAD^1 HEAD > \"$RUNNER_TEMP/changed.txt\"\n            echo \"SCOPE=--changed",
            "does not read the change's files",
        ),
        (
            "debug run on Linux x86-64.\n    if: github.event_name",
            "debug run on Linux x86-64.\n    if: needs.scope.outputs.crates != '' && github.event_name",
            "skipped on the selection as a whole",
        ),
        (
            "--base \"$merge_base\" --build-of geom-bench",
            "--base \"$merge_base\" --build-of geom-num",
            "reaches geom-bench's build",
        ),
        // The cross-built part's archive made with no crate selected (decision 32.82).
        (
            "        if: ${{ env.KERNEL_CRATES != '' }}\n        env:\n          RUSTFLAGS: -C overflow-checks=on\n          CARGO_PROFILE_RELEASE_BUILD_OVERRIDE",
            "        env:\n          RUSTFLAGS: -C overflow-checks=on\n          CARGO_PROFILE_RELEASE_BUILD_OVERRIDE",
            "suite-cross-build's step \"Build the suite's tests for macOS x86-64",
        ),
        // The cross-built part's run failing a part the selection left without a test.
        (
            "      NEXTEST_NO_TESTS: pass\n    defaults:\n      run:\n        shell: bash\n    steps:\n      # The checkout is the archive's",
            "    defaults:\n      run:\n        shell: bash\n    steps:\n      # The checkout is the archive's",
            "suite-cross fails a part the selection left",
        ),
    ] {
        let (k, b) = (kernel.replacen(from, to, 1), bench.replacen(from, to, 1));
        assert!(
            k != kernel || b != bench,
            "the planted edit {from:?} applies"
        );
        let found = workflow_problems(&k, &b);
        assert!(found.iter().any(|p| p.contains(said)), "{said}: {found:#?}");
    }
}

const MAP: &str = "projects/engines/geometry/MAP.json";
const LEDGER: &str = "projects/engines/geometry/quality-ledger.json";

/// The repository's text of a shared file, and the same file with `edit` applied to its JSON.
fn edited(file: &str, edit: &dyn Fn(&mut Value)) -> (String, String) {
    let base = read(file);
    let mut v: Value = serde_json::from_str(&base).unwrap();
    edit(&mut v);
    let head = serde_json::to_string_pretty(&v).unwrap();
    assert_ne!(base, head, "the planted edit of {file} changes it");
    (base, head)
}

/// What a change to `file` from `base` to `head` reaches, as the selections take it.
fn reach_of(scope: &Scope, file: &str, base: &str, head: &str) -> Changes {
    Changes::from([(
        file.to_owned(),
        shared::compare(Some(base), Some(head), scope.folders()),
    )])
}

/// What a selection from a change to `file` alone runs that it should not, or does not run that
/// it should: `named`'s tests, every reader's and every crate that reads the file whole, nothing
/// else.
fn shared_problems(scope: &Scope, file: &str, named: &str, selection: &Selection) -> Vec<String> {
    let mut want: BTreeSet<String> = scope.readers().clone();
    want.extend(scope.whole_readers().crates(file));
    want.insert(named.to_owned());
    let got = running(selection);
    let mut found = Vec::new();
    for c in want.difference(&got) {
        found.push(format!(
            "a change to {named}'s entry of {file} does not run {c}'s tests"
        ));
    }
    for c in got.difference(&want) {
        found.push(format!(
            "a change to {named}'s entry of {file} runs {c}'s tests"
        ));
    }
    found
}

#[cfg_attr(
    target_family = "wasm",
    ignore = "reads the repository and runs cargo metadata, which a WebAssembly test cannot"
)]
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "each planted change beside what it must run reads best in one place"
)]
fn a_changed_map_row_or_ledger_entry_runs_the_crates_it_names() {
    let metadata = metadata();
    let scope = Scope::read(&metadata).unwrap();
    let all: BTreeSet<String> = members(&metadata).into_keys().collect();
    let one = |file: &str| vec![file.to_owned()];
    // A crate with a row in the map whose tests run only when something names it: no reader,
    // and no reader of either shared file.
    let map: Value = serde_json::from_str(&read(MAP)).unwrap();
    let (named, named_folder) = members(&metadata)
        .into_iter()
        .find(|(c, folder)| {
            !scope.readers().contains(c)
                && !scope.whole_readers().crates(MAP).contains(c)
                && !scope.whole_readers().crates(LEDGER).contains(c)
                && map["crates"].as_array().unwrap().iter().any(|r| {
                    r["folder"]
                        .as_str()
                        .is_some_and(|f| format!("{f}/") == *folder)
                })
        })
        .expect("a crate that reads nothing outside its folder");
    let named = named.as_str();

    // A crate's row of the map: its job reworded.
    let (base, head) = edited(MAP, &|v| {
        let row = v["crates"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|r| {
                r["folder"]
                    .as_str()
                    .unwrap()
                    .ends_with(&format!("/{named}"))
            })
            .unwrap();
        row["job"] = Value::String(format!("{} (planted)", row["job"].as_str().unwrap()));
    });
    let changes = reach_of(&scope, MAP, &base, &head);
    let selection = scope.select_with(Some(&one(MAP)), &changes);
    let found = shared_problems(&scope, MAP, named, &selection);
    assert!(found.is_empty(), "{found:#?}");
    assert!(
        running(&selection).len() < all.len(),
        "a row change runs everything"
    );
    // Planted: the changed entries dropped.
    let dropped = Changes::from([(MAP.to_owned(), Reach::Crates(BTreeMap::new()))]);
    let found = shared_problems(
        &scope,
        MAP,
        named,
        &scope.select_with(Some(&one(MAP)), &dropped),
    );
    assert!(
        found
            .iter()
            .any(|p| p.contains(&format!("does not run {named}'s tests"))),
        "{found:#?}"
    );

    // The ledger, with a planted survivor of that crate at its end: the survivor's reason
    // reworded, the survivor removed, another added; each names its crate.
    let planted = serde_json::json!({
        "file": format!("{named_folder}src/planted.rs"),
        "mutant": "replace + with - in planted",
        "line_text": "a + b",
        "occurrences": 1,
        "kind": "harmless",
        "reason": "planted by the test of the selection",
    });
    let with_planted = {
        let mut v: Value = serde_json::from_str(&read(LEDGER)).unwrap();
        v["survivors"].as_array_mut().unwrap().push(planted.clone());
        v
    };
    let at = with_planted["survivors"].as_array().unwrap().len() - 1;
    for (how, edit) in [
        (
            "reworded",
            Box::new(move |v: &mut Value| {
                let s = &mut v["survivors"][at];
                s["reason"] = Value::String(format!("{} (planted)", s["reason"].as_str().unwrap()));
            }) as Box<dyn Fn(&mut Value)>,
        ),
        (
            "removed",
            Box::new(move |v: &mut Value| {
                v["survivors"].as_array_mut().unwrap().remove(at);
            }),
        ),
        (
            "added",
            Box::new(move |v: &mut Value| {
                let mut s = v["survivors"][at].clone();
                s["mutant"] = Value::String("replace + with - in planted".to_owned());
                v["survivors"].as_array_mut().unwrap().push(s);
            }),
        ),
    ] {
        let base = serde_json::to_string_pretty(&with_planted).unwrap();
        let mut v = with_planted.clone();
        edit(&mut v);
        let head = serde_json::to_string_pretty(&v).unwrap();
        assert_ne!(base, head, "{how}: the planted edit changes the ledger");
        let changes = reach_of(&scope, LEDGER, &base, &head);
        let selection = scope.select_with(Some(&one(LEDGER)), &changes);
        let found = shared_problems(&scope, LEDGER, named, &selection);
        assert!(found.is_empty(), "{how}: {found:#?}");
        // The count gates measure only when geom-bench is named or reads the ledger whole.
        let bench = scope
            .build_reached_with(Some(&one(LEDGER)), &changes, "geom-bench")
            .is_some();
        assert_eq!(
            bench,
            scope.whole_readers().crates(LEDGER).contains("geom-bench"),
            "{how}"
        );
    }

    // What cannot be placed runs everything: a change to the ledger's own description, a file
    // that is not JSON, and a shared file given without its base.
    let (base, head) = edited(LEDGER, &|v| {
        v["about"] = Value::String("planted".to_owned());
    });
    for changes in [
        reach_of(&scope, LEDGER, &base, &head),
        reach_of(&scope, LEDGER, &base, "not json"),
        Changes::new(),
    ] {
        assert_eq!(
            running(&scope.select_with(Some(&one(LEDGER)), &changes)),
            all
        );
    }
    // Another file outside every crate beside it still runs everything.
    let changes = reach_of(&scope, MAP, &read(MAP), &read(MAP));
    let files = vec![MAP.to_owned(), "Cargo.lock".to_owned()];
    assert_eq!(running(&scope.select_with(Some(&files), &changes)), all);

    // The Kani proofs: a ledger entry reaches only the proofs whose code reads the ledger whole.
    let fuzz = geom_test::fuzz_scope::Scope::read(&metadata).unwrap();
    let at = read(LEDGER).parse::<Value>().unwrap()["survivors"]
        .as_array()
        .unwrap()
        .iter()
        .position(|s| s["file"].as_str().unwrap().contains("/geom-num/"))
        .unwrap();
    let (base, head) = edited(LEDGER, &move |v| {
        let s = &mut v["survivors"][at];
        s["reason"] = Value::String(format!("{} (planted)", s["reason"].as_str().unwrap()));
    });
    let changes = Changes::from([(
        LEDGER.to_owned(),
        shared::compare(Some(&base), Some(&head), fuzz.folders()),
    )]);
    let selection = fuzz.select_with(Some(&one(LEDGER)), &changes);
    let running_jobs: Vec<&str> = selection
        .jobs
        .iter()
        .filter(|j| j.why.is_some())
        .map(|j| j.job.name)
        .collect();
    assert!(running_jobs.is_empty(), "{running_jobs:?}");
    // Planted: the ledger placed in no crate, as without its base: every proof runs.
    let every = fuzz.select(Some(&one(LEDGER)));
    assert!(every.jobs.iter().all(|j| j.why.is_some()));
}

#[cfg_attr(
    target_family = "wasm",
    ignore = "reads the repository and runs cargo metadata, which a WebAssembly test cannot"
)]
#[test]
fn the_crates_that_read_a_shared_file_whole_are_found() {
    let metadata = metadata();
    let scope = Scope::read(&metadata).unwrap();
    let whole = scope.whole_readers();
    for (file, name) in [(MAP, "MAP.json\""), (LEDGER, "quality-ledger.json\"")] {
        let readers = whole.crates(file);
        assert!(readers.contains("geom-test"), "{file}: {readers:?}");
        for (krate, folder) in members(&metadata) {
            let mut stack: Vec<PathBuf> = ["src", "tests", "benches", "examples", "build.rs"]
                .iter()
                .map(|s| root().join(&folder).join(s))
                .collect();
            let mut names = false;
            while let Some(p) = stack.pop() {
                if p.is_dir() {
                    stack.extend(std::fs::read_dir(&p).unwrap().map(|e| e.unwrap().path()));
                } else if p.is_file() && p.extension().is_some_and(|e| e == "rs") {
                    let text = std::fs::read_to_string(&p).unwrap();
                    names |= text
                        .lines()
                        .filter(|l| !l.trim_start().starts_with("//"))
                        .any(|l| l.contains(name));
                }
            }
            if names {
                assert!(
                    readers.contains(&krate),
                    "{krate} names {file} in a string, and is not found to read it"
                );
            }
        }
    }
    assert!(
        whole.crates(MAP).contains("geom-op"),
        "geom-op's attack_g82 reads the map"
    );
}

/// What is wrong with the selections' commands: each must pass the change's base.
fn base_problems(kernel: &str, fuzz: &str, bench: &str) -> Vec<String> {
    let mut found = Vec::new();
    if !kernel.contains("echo \"SCOPE=--changed $RUNNER_TEMP/changed.txt --base $BASE\"") {
        found.push("kernel.yml's scope reads the shared files without the base".to_owned());
    }
    if !fuzz.contains(
        "echo \"SCOPE=--changed $RUNNER_TEMP/changed.txt --base $(git rev-parse HEAD^1)\"",
    ) {
        found
            .push("kernel-fuzz.yml's selection reads the shared files without the base".to_owned());
    }
    if !bench.contains(
        "--changed \"$RUNNER_TEMP/changed.txt\" --base \"$merge_base\" --build-of geom-bench",
    ) {
        found.push("kernel-bench.yml's reach reads the shared files without the base".to_owned());
    }
    found
}

#[cfg_attr(
    target_family = "wasm",
    ignore = "reads the repository's files, which a WebAssembly test run cannot"
)]
#[test]
fn the_selections_read_the_shared_files_against_the_base() {
    let kernel = read(".github/workflows/kernel.yml");
    let fuzz = read(".github/workflows/kernel-fuzz.yml");
    let bench = read(".github/workflows/kernel-bench.yml");
    let found = base_problems(&kernel, &fuzz, &bench);
    assert!(found.is_empty(), "{found:#?}");
    for (which, said) in [
        (0, "kernel.yml"),
        (1, "kernel-fuzz.yml"),
        (2, "kernel-bench.yml"),
    ] {
        let mut texts = [kernel.clone(), fuzz.clone(), bench.clone()];
        let before = texts[which].clone();
        texts[which] = before
            .replacen(" --base $BASE\"", "\"", 1)
            .replacen(" --base $(git rev-parse HEAD^1)\"", "\"", 1)
            .replacen(" --base \"$merge_base\"", "", 1);
        assert_ne!(texts[which], before, "the planted edit applies to {said}");
        let found = base_problems(&texts[0], &texts[1], &texts[2]);
        assert!(found.iter().any(|p| p.contains(said)), "{said}: {found:#?}");
    }
}

/// What is wrong with the release suite's `parts` of `crates`: a crate in no part or in two, or a
/// part with a crate not in the run.
fn share_problems(crates: &[String], parts: &[Vec<String>]) -> Vec<String> {
    let mut found = Vec::new();
    for (k, part) in parts.iter().enumerate() {
        for c in part.iter().filter(|c| !crates.contains(c)) {
            found.push(format!("part {}: {c} is not in the run", k + 1));
        }
    }
    for c in crates {
        let times = parts.iter().flatten().filter(|p| *p == c).count();
        if times != 1 {
            found.push(format!("{c}'s tests run in {times} parts"));
        }
    }
    found
}

#[cfg_attr(
    target_family = "wasm",
    ignore = "reads the repository's files, which a WebAssembly test run cannot"
)]
#[test]
fn the_release_suite_shares_run_every_crate_once() {
    let scope = Scope::read(&metadata()).unwrap();
    let folders = scope.folders();
    let selection = scope.select(None);
    // The kernel's crates, read here from their folder.
    let all: Vec<String> = selection
        .running()
        .iter()
        .filter(|c| folders[**c].starts_with("projects/engines/geometry/crates/"))
        .map(|c| (*c).to_owned())
        .collect();
    assert!(
        all.len() > 40 && all.len() < selection.running().len(),
        "{all:?}"
    );
    let times = parse_times(SUITE_TIMES).unwrap();
    for krate in times.keys() {
        assert!(
            all.contains(krate),
            "suite-times.tsv names {krate}, no kernel crate"
        );
    }
    let apart = vec!["geom-num".to_owned(), "geom-test".to_owned()];
    let want: Vec<String> = all.iter().filter(|c| !apart.contains(c)).cloned().collect();
    for n in [1, 2, 7, all.len() + 3] {
        let parts = selection.parts(n, &apart, &times, folders);
        assert_eq!(parts.len(), n);
        assert_eq!(share_problems(&want, &parts), Vec::<String>::new(), "{n}");
    }
    // The step output is the same parts, numbered from 1, each its crates separated by spaces.
    let parts = selection.parts(7, &apart, &times, folders);
    let (key, json) = selection.parts_output(7, &apart, &times, folders);
    assert_eq!(key, "parts");
    assert!(!json.contains('\n'), "one line");
    let read: BTreeMap<String, String> = serde_json::from_str(&json).unwrap();
    let wanted: BTreeMap<String, String> = parts
        .iter()
        .enumerate()
        .map(|(k, p)| ((k + 1).to_string(), p.join(" ")))
        .collect();
    assert_eq!(read, wanted);
    // Planted: a crate no part runs, a crate run twice, and the crate set apart in a share.
    let mut dropped = parts.clone();
    let gone = dropped[0].pop().unwrap();
    assert!(
        share_problems(&want, &dropped).contains(&format!("{gone}'s tests run in 0 parts")),
        "dropped"
    );
    let mut twice = parts.clone();
    twice[1].push(parts[0][0].clone());
    assert!(
        share_problems(&want, &twice).contains(&format!("{}'s tests run in 2 parts", parts[0][0])),
        "twice"
    );
    let kept = selection.parts(7, &[], &times, folders);
    assert!(
        share_problems(&want, &kept)
            .iter()
            .any(|p| p.ends_with("geom-test is not in the run")),
        "kept"
    );
}

#[cfg_attr(
    target_family = "wasm",
    ignore = "reads the repository and runs cargo metadata, which a WebAssembly test cannot"
)]
#[test]
fn the_wasm_dev_parts_run_every_unit_once() {
    let workflow = read(".github/workflows/kernel-dev.yml");
    let units = wasm_dev_units(&metadata(), &WASM_DEV_CRATES);
    assert!(
        units.iter().any(|u| u == "geom-test test laws_surfaces")
            && units.iter().any(|u| u == "geom-fuzz lib")
            && units.iter().any(|u| u == "geom-gen doc"),
        "{units:?}"
    );
    let times = parse_times(WASM_DEV_TIMES).unwrap();
    let listed: BTreeSet<&String> = times.keys().collect();
    let found: BTreeSet<&String> = units.iter().collect();
    assert_eq!(
        listed, found,
        "wasm-dev-times.tsv does not list exactly the development crates' test units"
    );

    // The matrix is the one the tool writes, and every unit is in exactly one part.
    let parts = wasm_dev_parts(&workflow).unwrap();
    assert!(parts.len() > 1, "the wasm job has no parts");
    let written = wasm_dev_matrix(&units, &times, parts.len());
    assert!(
        workflow.contains(&written),
        "kernel-dev.yml's wasm matrix is not what `kernel-quality wasm-dev-parts --parts {}`          writes:
{written}",
        parts.len()
    );
    let problems = plan_problems(&units, &parts);
    assert!(problems.is_empty(), "{problems:#?}");

    // The job runs each part's arguments under wasmtime, and nothing else of them.
    let yaml = parse(&workflow);
    let job = &yaml["jobs"]["wasm"];
    assert_eq!(
        job["strategy"]["matrix"]["part"].as_vec().map(Vec::len),
        Some(parts.len())
    );
    assert_eq!(
        job["env"]["CARGO_TARGET_WASM32_WASIP1_RUNNER"].as_str(),
        Some("wasmtime")
    );
    let steps: Vec<&Yaml> = job["steps"]
        .as_vec()
        .unwrap()
        .iter()
        .filter(|s| s["run"].as_str().is_some_and(|r| r.contains("cargo ")))
        .collect();
    assert_eq!(steps.len(), 1, "the wasm job runs cargo in one step");
    assert_eq!(
        steps[0]["env"]["RUN"].as_str(),
        Some("${{ matrix.part.run }}")
    );
    let run = steps[0]["run"].as_str().unwrap();
    for words in [
        "<<< \"$RUN\"",
        "cargo test --locked $group --target wasm32-wasip1",
        "|| status=1",
        "exit \"$status\"",
    ] {
        assert!(run.contains(words), "the wasm step lacks {words}");
    }

    // Planted: a unit dropped, a unit in two parts, a flag of no unit's form.
    let dropped = workflow.replacen(" --test laws_surfaces", "", 1);
    let problems = plan_problems(&units, &wasm_dev_parts(&dropped).unwrap());
    assert!(
        problems
            .iter()
            .any(|p| p == "geom-test test laws_surfaces is in no part"),
        "{problems:?}"
    );
    let twice = workflow.replacen(
        "--test laws_surfaces",
        "--test laws_surfaces --test laws_surfaces",
        1,
    );
    let problems = plan_problems(&units, &wasm_dev_parts(&twice).unwrap());
    assert!(
        problems
            .iter()
            .any(|p| p == "geom-test test laws_surfaces is in 2 parts"),
        "{problems:?}"
    );
    let unread = workflow.replacen("--test laws_surfaces", "--tests laws_surfaces", 1);
    assert!(wasm_dev_parts(&unread).is_err());
}

/// The `run` script of the step `name` of job `job` of a workflow's text.
fn step_script(workflow: &str, job: &str, name: &str) -> String {
    let y = parse(workflow);
    y["jobs"][job]["steps"]
        .as_vec()
        .into_iter()
        .flatten()
        .find(|s| s["name"].as_str() == Some(name))
        .and_then(|s| s["run"].as_str())
        .unwrap_or_else(|| panic!("{job} has no step {name:?} with a script"))
        .to_owned()
}

/// Writes `text` to `path`, with its folders.
fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// Runs `git` in `dir`, as a scratch committer, and returns what it printed.
fn git_in(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args([
            "-c",
            "user.name=scratch",
            "-c",
            "user.email=scratch@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// What the step "Decide what to measure" of `kernel-bench.yml`'s job `scope` (in the text
/// `workflow`) does when the runner runs it for `event`: the step's own script, in `bash -e`, in a
/// scratch repository whose base commit holds the files `base` names (the pinned toolchain `1.99.0`
/// and whatever else they hold) and whose head commit adds or edits the files `head` names, as the
/// pull request's change. The step's `cargo run ... kernel-quality` runs the repository's own
/// `kernel-quality`, which reads the real workspace, so the decision is the tool's on the real crate
/// graph; any other `cargo` call goes to the real `cargo`. It returns what the step wrote to
/// `$GITHUB_OUTPUT`, or, when the step failed, what it printed.
fn scope_step(
    case: &str,
    workflow: &str,
    event: &str,
    base: &[(&str, &str)],
    head: &[(&str, &str)],
) -> Result<String, String> {
    let scratch = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("count-gates-{case}"));
    let _ = std::fs::remove_dir_all(&scratch);
    let (repo, runner_temp, shim) = (
        scratch.join("repo"),
        scratch.join("runner-temp"),
        scratch.join("shim"),
    );
    std::fs::create_dir_all(&runner_temp).unwrap();
    let bench = parse(workflow)["env"]["BENCH"].as_str().unwrap().to_owned();
    git_in(&scratch, &["init", "-q", "repo"]);
    put(&repo.join(&bench).join("toolchain.txt"), "1.99.0\n");
    for (file, text) in base {
        put(&repo.join(file), text);
    }
    git_in(&repo, &["add", "-A"]);
    git_in(&repo, &["commit", "-q", "-m", "base"]);
    let base_commit = git_in(&repo, &["rev-parse", "HEAD"]);
    for (file, text) in head {
        put(&repo.join(file), text);
    }
    git_in(&repo, &["add", "-A"]);
    git_in(&repo, &["commit", "-q", "--allow-empty", "-m", "head"]);
    let head_commit = git_in(&repo, &["rev-parse", "HEAD"]);
    // `cargo run ... -- <arguments>` runs the tool on the real workspace; `cargo metadata` and
    // the rest are the real cargo's.
    let cargo = shim.join("cargo");
    put(
        &cargo,
        "#!/bin/sh\nif [ \"$1\" = run ]; then\n  while [ \"$1\" != -- ]; do shift; done\n  shift\n  \
         cd \"$KQ_ROOT\" || exit 1\n  exec \"$KQ_BIN\" \"$@\"\nfi\nexec \"$REAL_CARGO\" \"$@\"\n",
    );
    make_executable(&cargo);
    let script = scratch.join("step.sh");
    put(
        &script,
        &step_script(workflow, "scope", "Decide what to measure"),
    );
    let (output, summary) = (runner_temp.join("output"), runner_temp.join("summary.md"));
    let path = std::env::join_paths(
        std::iter::once(shim).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let out = std::process::Command::new("bash")
        .arg("-e")
        .arg(&script)
        .current_dir(&repo)
        .env("PATH", path)
        .env("BASE_SHA", &base_commit)
        .env("HEAD_SHA", &head_commit)
        .env("GITHUB_EVENT_NAME", event)
        .env("GITHUB_OUTPUT", &output)
        .env("GITHUB_STEP_SUMMARY", &summary)
        .env("RUNNER_TEMP", &runner_temp)
        .env("BENCH", &bench)
        .env("KQ_BIN", env!("CARGO_BIN_EXE_kernel-quality"))
        .env("KQ_ROOT", root())
        .env(
            "REAL_CARGO",
            std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()),
        )
        .output()
        .unwrap();
    let outputs = std::fs::read_to_string(&output).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&scratch);
    if out.status.success() {
        Ok(outputs)
    } else {
        Err(format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ))
    }
}

/// The value the step wrote for the output `key`, in the `outputs` [`scope_step`] returns.
fn output_of(case: &str, outputs: &str, key: &str) -> String {
    outputs
        .lines()
        .find_map(|l| l.strip_prefix(&format!("{key}=")))
        .unwrap_or_else(|| panic!("{case}: the step wrote no {key}: {outputs:?}"))
        .to_owned()
}

/// What the step outputs as `measure` when the runner runs it for `event` on a change that edits
/// `changed` (each file exists in the base, and the head edits it).
fn decided(case: &str, workflow: &str, event: &str, changed: &[&str]) -> String {
    let base: Vec<(&str, &str)> = changed.iter().map(|f| (*f, "one\n")).collect();
    let head: Vec<(&str, &str)> = changed.iter().map(|f| (*f, "two\n")).collect();
    let outputs = scope_step(case, workflow, event, &base, &head)
        .unwrap_or_else(|failed| panic!("{case}: the step failed:\n{failed}"));
    output_of(case, &outputs, "measure")
}

/// Makes the script at `path` runnable.
fn make_executable(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// A source file of a workspace crate that geom-bench does not build, outside the kernel's folder
/// and so outside the path filters: the tool places it in its crate, and it reaches nothing.
fn a_file_of_a_crate_geom_bench_does_not_build() -> String {
    let graph = metadata();
    let builds = geom_bench_folders(&graph);
    let folder = members(&graph)
        .into_values()
        .map(|folder| folder.trim_end_matches('/').to_owned())
        .find(|folder| {
            !builds.contains(folder) && !folder.starts_with("projects/engines/geometry/")
        })
        .expect("a workspace crate geom-bench does not build, outside the kernel");
    format!("{folder}/src/lib.rs")
}

#[cfg_attr(
    any(target_family = "wasm", not(unix)),
    ignore = "runs the workflow's step with bash and git, on the real workspace, which a WebAssembly or Windows test run does not"
)]
#[test]
fn the_count_gates_measure_only_a_file_that_reaches_geom_bench() {
    let bench = read(".github/workflows/kernel-bench.yml");
    let solidcore = "projects/engines/geometry/geom-solidcore/tests/interim.json";
    let document = "projects/spare-construct/ARCHITECTURE.md";
    let linked = "projects/engines/geometry/crates/geom-num/src/lib.rs";
    // The two crates outside the kernel that geom-bench builds on (the second through the first).
    let facade = "projects/engines/crates/engine-geometry/src/lib.rs";
    let kit = "projects/kit/crates/kit-core/src/lib.rs";
    let workflow = ".github/workflows/kernel-bench.yml";
    let unrelated = a_file_of_a_crate_geom_bench_does_not_build();
    for (case, event, files, measures) in [
        // #1588: geom-solidcore's tests are in the path filters and in no benchmark's build.
        ("solidcore", "pull_request", vec![solidcore], "false"),
        // The same file beside a Construct document, which is in no crate (so it "may change any
        // build") and in no path filter: the pair reached everything, one file for each condition.
        (
            "solidcore-document",
            "pull_request",
            vec![solidcore, document],
            "false",
        ),
        ("document", "pull_request", vec![document], "false"),
        // What geom-bench builds, or reads, among files that do not: a crate it links (its own
        // here), and a file in no crate that can change a count (this workflow).
        (
            "linked",
            "pull_request",
            vec![solidcore, document, linked],
            "true",
        ),
        ("workflow", "pull_request", vec![workflow], "true"),
        // The crates geom-bench builds on outside the kernel's folder (the first version of the
        // fix did not hand either to the tool, nor name either folder in the path filters): the
        // facade beside geom-solidcore's file, as #1588's pull request had it, and each alone.
        (
            "facade-solidcore",
            "pull_request",
            vec![facade, solidcore],
            "true",
        ),
        ("facade", "pull_request", vec![facade], "true"),
        ("kit", "pull_request", vec![kit], "true"),
        // A crate no benchmark builds reaches nothing, even beside a file that is not in a crate.
        (
            "unrelated-crate",
            "pull_request",
            vec![unrelated.as_str(), solidcore, document],
            "false",
        ),
        // The merge queue asks the same; a push to main measures whenever a kernel file changed.
        ("queue-solidcore", "merge_group", vec![solidcore], "false"),
        (
            "queue-facade",
            "merge_group",
            vec![facade, solidcore],
            "true",
        ),
        ("push-solidcore", "push", vec![solidcore], "true"),
    ] {
        assert_eq!(decided(case, &bench, event, &files), measures, "{case}");
    }
    // Planted: the tool is not told which files in no crate count, so a Construct document makes
    // the pair reach (the pull request that measured for nothing).
    let all_files = bench.replacen(" --keep-outside \"$RUNNER_TEMP/relevant.txt\"", "", 1);
    assert_ne!(all_files, bench, "the planted edit applies");
    assert_eq!(
        decided(
            "planted-all-files",
            &all_files,
            "pull_request",
            &[solidcore, document]
        ),
        "true"
    );
    // Planted: the facade's and kit-core's folders left out of the list of the files that can
    // change a count: a change to either alone measures nothing, though the tool, given every file
    // of a crate, still finds the facade beside a file that is listed.
    let forgotten = bench
        .replacen("projects/engines/crates/engine-geometry/|", "", 1)
        .replacen("projects/kit/crates/kit-core/|", "", 1);
    assert_ne!(forgotten, bench, "the planted edit applies");
    for file in [facade, kit] {
        assert_eq!(
            decided("planted-forgotten", &forgotten, "pull_request", &[file]),
            "false",
            "{file}"
        );
    }
    assert_eq!(
        decided(
            "planted-forgotten-beside",
            &forgotten,
            "pull_request",
            &[facade, solidcore]
        ),
        "true"
    );
    // Planted: the answer is not used, so a change no benchmark builds is measured.
    let unused = bench.replacen(" || [ \"$reached\" != true ]", "", 1);
    assert_ne!(unused, bench, "the planted edit applies");
    assert_eq!(
        decided("planted-unused", &unused, "pull_request", &[solidcore]),
        "true"
    );
    // Planted: the merge queue is not asked.
    let unasked = bench.replacen(" || [ \"$GITHUB_EVENT_NAME\" = merge_group ]", "", 1);
    assert_ne!(unasked, bench, "the planted edit applies");
    assert_eq!(
        decided("planted-queue", &unasked, "merge_group", &[solidcore]),
        "true"
    );
}

/// The folders, from the repository root and without a closing `/`, of every path dependency
/// geom-bench builds on, itself included, read from `cargo metadata`: geom-bench, its development
/// dependencies, and, through the whole graph, what each of them depends on normally or at build
/// time (the crates its library, binaries, tests and benchmarks link, as `Scope` reads them).
fn geom_bench_folders(metadata: &Value) -> BTreeSet<String> {
    let packages = metadata["packages"].as_array().unwrap();
    let by_id: BTreeMap<&str, &Value> = packages
        .iter()
        .map(|p| (p["id"].as_str().unwrap(), p))
        .collect();
    let nodes: BTreeMap<&str, &Value> = metadata["resolve"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| (n["id"].as_str().unwrap(), n))
        .collect();
    // What `id` depends on through development dependencies (`dev`) or through the others.
    let edges = |id: &str, dev: bool| -> Vec<&str> {
        nodes[id]["deps"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|d| {
                d["dep_kinds"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|k| (k["kind"].as_str() == Some("dev")) == dev)
            })
            .map(|d| d["pkg"].as_str().unwrap())
            .collect()
    };
    let bench = packages
        .iter()
        .find(|p| p["name"].as_str() == Some("geom-bench"))
        .and_then(|p| p["id"].as_str())
        .unwrap();
    let mut seen = BTreeSet::new();
    let mut stack = vec![bench];
    stack.extend(edges(bench, true));
    while let Some(id) = stack.pop() {
        if seen.insert(id) {
            stack.extend(edges(id, false));
        }
    }
    let root = format!(
        "{}/",
        metadata["workspace_root"]
            .as_str()
            .unwrap()
            .replace('\\', "/")
            .trim_end_matches('/')
    );
    seen.into_iter()
        .filter_map(|id| {
            let package = by_id[id];
            // A path dependency has no source; a registry or git one is Cargo.lock's.
            if !package["source"].is_null() {
                return None;
            }
            let manifest = package["manifest_path"]
                .as_str()
                .unwrap()
                .replace('\\', "/");
            let folder = manifest.strip_suffix("/Cargo.toml")?;
            folder.strip_prefix(&root).map(str::to_owned)
        })
        .collect()
}

/// GitHub's filter-pattern match for the forms the workflows use: `**` matches any characters,
/// `*` any characters except `/`, everything else itself (the matcher `dependency_rule.rs` reads
/// `kernel-dev.yml`'s filters with).
fn glob(p: &[u8], s: &[u8]) -> bool {
    match p {
        [] => s.is_empty(),
        [b'*', b'*', rest @ ..] => (0..=s.len()).any(|i| glob(rest, &s[i..])),
        [b'*', rest @ ..] => {
            let mut i = 0;
            loop {
                if glob(rest, &s[i..]) {
                    return true;
                }
                if i == s.len() || s[i] == b'/' {
                    return false;
                }
                i += 1;
            }
        }
        [c, rest @ ..] => s.first() == Some(c) && glob(rest, &s[1..]),
    }
}

/// What is wrong with the path filters of the workflow text `workflow`: for each of `pull_request`
/// and `push`, each folder of `folders` in which neither its manifest nor its library's source is
/// matched by one of the event's filters, so that a change to it would not run the workflow.
fn filter_problems(workflow: &str, folders: &BTreeSet<String>) -> Vec<String> {
    let y = parse(workflow);
    let mut found = Vec::new();
    for event in ["pull_request", "push"] {
        let patterns: Vec<&str> = y["on"][event]["paths"]
            .as_vec()
            .into_iter()
            .flatten()
            .map(|p| p.as_str().unwrap())
            .collect();
        if patterns.is_empty() {
            found.push(format!("{event} has no path filters"));
        }
        for folder in folders {
            for file in ["Cargo.toml", "src/lib.rs"] {
                let path = format!("{folder}/{file}");
                if !patterns.iter().any(|p| glob(p.as_bytes(), path.as_bytes())) {
                    found.push(format!("{event}: no filter matches {path}"));
                }
            }
        }
    }
    found
}

#[cfg_attr(
    any(target_family = "wasm", not(unix)),
    ignore = "reads the repository and runs cargo metadata, which a WebAssembly test cannot"
)]
#[test]
fn every_crate_geom_bench_builds_on_is_in_both_path_filters() {
    let bench = read(".github/workflows/kernel-bench.yml");
    let folders = geom_bench_folders(&metadata());
    // The whole closure is read, not only the direct dependencies: kit-core is geom-bench's
    // dependency's dependency, and geom-num is a kernel crate.
    for folder in [
        "projects/engines/geometry/crates/geom-bench",
        "projects/engines/geometry/crates/geom-num",
        "projects/engines/crates/engine-geometry",
        "projects/kit/crates/kit-core",
    ] {
        assert!(folders.contains(folder), "{folder} is not in {folders:?}");
    }
    let found = filter_problems(&bench, &folders);
    assert!(found.is_empty(), "{found:#?}");
    // Planted: a folder out of the push filter, out of the pull request's, and out of both.
    let line = "      - \"projects/kit/crates/kit-core/**\"\n";
    assert_eq!(bench.matches(line).count(), 2, "one for each event");
    let first = bench.replacen(line, "", 1);
    let both = bench.replace(line, "");
    let last = {
        let at = bench.rfind(line).unwrap();
        format!("{}{}", &bench[..at], &bench[at + line.len()..])
    };
    for (planted, said) in [
        (
            first,
            "pull_request: no filter matches projects/kit/crates/kit-core/Cargo.toml",
        ),
        (
            last,
            "push: no filter matches projects/kit/crates/kit-core/Cargo.toml",
        ),
        (
            both,
            "push: no filter matches projects/kit/crates/kit-core/src/lib.rs",
        ),
    ] {
        let found = filter_problems(&planted, &folders);
        assert!(found.iter().any(|f| f == said), "{said}: {found:#?}");
    }
    // Planted: a dependency of geom-bench in a folder the filters do not name.
    let mut more = folders.clone();
    more.insert("projects/new-folder/crates/new-crate".to_owned());
    let found = filter_problems(&bench, &more);
    let said = "push: no filter matches projects/new-folder/crates/new-crate/Cargo.toml";
    assert!(found.iter().any(|f| f == said), "{said}: {found:#?}");
}

#[cfg_attr(
    any(target_family = "wasm", not(unix)),
    ignore = "runs the workflow's step with bash and git, on the real workspace, which a WebAssembly or Windows test run does not"
)]
#[test]
fn the_fuel_compare_runs_when_the_merge_base_has_the_guest() {
    let bench = read(".github/workflows/kernel-bench.yml");
    let dir = "projects/engines/geometry/crates/geom-bench";
    let own = format!("{dir}/src/lib.rs");
    let fuel = format!("{dir}/fuel/Cargo.toml");
    let guest = format!("{dir}/src/bin/geom-bench-guest.rs");
    let first_name = format!("{dir}/src/bin/guest.rs");
    // The base_fuel the step writes for a change whose merge base holds `has`, and whose head
    // changes geom-bench's library. The event is a push to main, which asks the tool nothing, so
    // the crate graph is not read here (the decision after it is the same for every event).
    let base_fuel = |case: &str, workflow: &str, has: &[&str]| -> String {
        let mut base: Vec<(&str, &str)> = has.iter().map(|f| (*f, "one\n")).collect();
        base.push((own.as_str(), "one\n"));
        let outputs = scope_step(case, workflow, "push", &base, &[(own.as_str(), "two\n")])
            .unwrap_or_else(|failed| panic!("{case}: the step failed:\n{failed}"));
        assert_eq!(output_of(case, &outputs, "measure"), "true", "{case}");
        output_of(case, &outputs, "base_fuel")
    };
    let (fuel, guest, first_name) = (fuel.as_str(), guest.as_str(), first_name.as_str());
    // The merge base builds `geom-bench-guest` with its fuel host: the fuel gate compares.
    assert_eq!(base_fuel("fuel-both", &bench, &[fuel, guest]), "true");
    // Without either, or with only the guest's first name (which the job's build of
    // `geom-bench-guest` cannot build), there is nothing to compare with.
    assert_eq!(base_fuel("fuel-host-only", &bench, &[fuel]), "false");
    assert_eq!(base_fuel("fuel-guest-only", &bench, &[guest]), "false");
    assert_eq!(
        base_fuel("fuel-first-name", &bench, &[fuel, first_name]),
        "false"
    );
    assert_eq!(base_fuel("fuel-none", &bench, &[]), "false");
    // Planted: the continuation is the two characters `\n`, as it was: git is asked for the
    // object `n` too, the test fails, and the comparison is never made.
    let joined = "2>/dev/null \\\n            && git cat-file -e \"$merge_base:$BENCH/src/bin/geom-bench-guest.rs\"";
    let broken = "2>/dev/null \\n            && git cat-file -e \"$merge_base:$BENCH/src/bin/geom-bench-guest.rs\"";
    assert!(bench.contains(joined), "the step holds the continuation");
    let literal = bench.replacen(joined, broken, 1);
    assert_eq!(
        base_fuel("planted-literal-n", &literal, &[fuel, guest]),
        "false"
    );
}

#[cfg_attr(
    any(target_family = "wasm", not(unix)),
    ignore = "runs the workflow's step with bash and git, on the real workspace, which a WebAssembly or Windows test run does not"
)]
#[test]
fn a_toolchain_bump_is_refused_beside_a_change_to_any_crate_that_geom_bench_builds_on() {
    let bench = read(".github/workflows/kernel-bench.yml");
    let toolchain = "projects/engines/geometry/crates/geom-bench/toolchain.txt";
    let facade = "projects/engines/crates/engine-geometry/src/lib.rs";
    let kit = "projects/kit/crates/kit-core/src/lib.rs";
    let own = "projects/engines/geometry/crates/geom-bench/src/lib.rs";
    // The bump: the head pins another release; the files beside it are edited. The event is a
    // push to main, which asks the tool nothing (the check after it is the same for every event).
    let bump = |case: &str, workflow: &str, beside: &[&str]| -> Result<String, String> {
        let base: Vec<(&str, &str)> = beside.iter().map(|f| (*f, "one\n")).collect();
        let mut head: Vec<(&str, &str)> = beside.iter().map(|f| (*f, "two\n")).collect();
        head.push((toolchain, "2.0.0\n"));
        scope_step(case, workflow, "push", &base, &head)
    };
    let refused = "in a pull request of its own";
    for (case, beside) in [
        ("bump-own", own),
        ("bump-facade", facade),
        ("bump-kit", kit),
    ] {
        let failed = bump(case, &bench, &[beside]).unwrap_err();
        assert!(failed.contains(refused), "{case}: {failed}");
    }
    // Alone, the bump is measured.
    let outputs = bump("bump-alone", &bench, &[]).unwrap();
    assert_eq!(output_of("bump-alone", &outputs, "measure"), "true");
    // Planted: the folders outside the kernel are not looked at, so the bump passes beside them.
    let narrow = bench.replacen(
        "'^(projects/engines/geometry/|projects/engines/crates/engine-geometry/|projects/kit/crates/kit-core/)'",
        "'^projects/engines/geometry/'",
        1,
    );
    assert_ne!(narrow, bench, "the planted edit applies");
    assert!(bump("planted-bump-facade", &narrow, &[facade]).is_ok());
}

#[cfg_attr(
    any(target_family = "wasm", not(unix)),
    ignore = "reads the repository and runs cargo metadata, which a WebAssembly test cannot"
)]
#[test]
fn a_file_in_no_crate_counts_only_when_the_caller_lists_it() {
    let scope = Scope::read(&metadata()).unwrap();
    let in_crate = "projects/engines/geometry/crates/geom-num/src/lib.rs".to_owned();
    let outside = "projects/spare-construct/ARCHITECTURE.md".to_owned();
    let lock = "Cargo.lock".to_owned();
    let apart = "projects/engines/geometry/geom-solidcore/tests/interim.json".to_owned();
    let files = [
        in_crate.clone(),
        outside.clone(),
        lock.clone(),
        apart.clone(),
        String::new(),
    ];
    // A listed file in no crate stays (however it is spelled), an unlisted one goes, and the files
    // in a crate or in the folder the workspace excludes stay: the decision places those.
    assert_eq!(
        scope.without_unlisted_outsiders(&files, &["./Cargo.lock".to_owned()]),
        [in_crate.clone(), lock, apart.clone()]
    );
    assert_eq!(
        scope.without_unlisted_outsiders(&files, &[]),
        [in_crate, apart]
    );
}
