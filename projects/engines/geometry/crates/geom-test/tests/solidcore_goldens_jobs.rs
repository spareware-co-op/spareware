//! The jobs that run solidcore's own goldens crate's tests (#1538): `kernel.yml`'s
//! `solidcore-goldens-build` packs `cargo test -p goldens --lib` of solidcore, at the commit
//! geom-solidcore pins, into a nextest archive, and `solidcore-goldens` runs it in parts. The
//! workflow is read as YAML (yaml-rust2), so a check sees the structure GitHub sees:
//!
//! - `the_goldens_crate_s_tests_run_at_the_pin_each_in_one_part`: both jobs run when the job
//!   `solidcore` runs, on Linux within the owner's 15 minutes; each says first whether the change
//!   can reach the tests, and every later step runs only when it can; each checks out the
//!   project's solidcore at the commit `changes` read, with upstream's test files (solidcore's
//!   own action), and builds with the kernel's toolchain; the build packs the goldens crate's
//!   library tests in solidcore's goldens profile, `--locked`, into the archive it hands to the
//!   parts, which wait for it; the parts require the upstream files and run every test in
//!   exactly one part: a part of named tests names each `test(=...)` once and no other part
//!   names it, and runs them one at a time, the rest leave out exactly the named ones (`APART`)
//!   and are `count:k/n` for k = 1 to n, the parts are numbered 1 to their count, and a part
//!   that finds no test fails.
//!
//! - `the_change_reaches_the_goldens_crate_s_tests_through_the_pin_or_the_workflow`: `changes`
//!   says the change reaches the tests when it touches a file of `SOLIDCORE_PATHS`, which are
//!   exactly geom-solidcore's Cargo.toml (the pin) and `kernel.yml` (the jobs and the
//!   toolchain), and gives the commit from the line of that Cargo.toml that pins solidcore; with
//!   no base it says the change reaches them.
//!
//! Each check is also shown to fail on a seeded violation.

// Tests may use native arithmetic.
#![allow(
    clippy::arithmetic_side_effects,
    reason = "indices; the rules are for kernel code"
)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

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

/// The build job and the parts' job.
const BUILD: &str = "solidcore-goldens-build";
const PARTS: &str = "solidcore-goldens";

/// The archive the build hands to the parts, by its name and its file.
const ARCHIVE: &str = "solidcore-goldens";
const ARCHIVE_FILE: &str = "\"$RUNNER_TEMP/solidcore-goldens.tar.zst\"";

/// When a later step of either job runs: only when the change can reach the tests.
const REACHED: &str = "env.REACHED == 'true'";

/// The text of a YAML scalar, or empty.
fn text(y: &Yaml) -> String {
    match y {
        Yaml::String(s) | Yaml::Real(s) => s.clone(),
        Yaml::Integer(i) => i.to_string(),
        Yaml::Boolean(b) => b.to_string(),
        _ => String::new(),
    }
}

/// The steps of a job.
fn steps(job: &Yaml) -> Vec<Yaml> {
    job["steps"].as_vec().cloned().unwrap_or_default()
}

/// The names a filterset of `test(=name)` terms joined by `|` names, in order; `None` for any
/// other filterset.
fn named(filterset: &str) -> Option<Vec<String>> {
    filterset
        .split('|')
        .map(|t| {
            t.trim()
                .strip_prefix("test(=")
                .and_then(|t| t.strip_suffix(')'))
                .filter(|n| !n.is_empty() && !n.contains(['(', ')', '|', ' ']))
                .map(str::to_owned)
        })
        .collect()
}

/// What is wrong with what both jobs share: when they run, where, how long, the first step that
/// says whether the change reaches the tests, every later step's condition, the checkout at the
/// pin with upstream's files, and the kernel's toolchain.
fn shared_problems(w: &Yaml, id: &str) -> Vec<String> {
    let mut found = Vec::new();
    let job = &w["jobs"][id];
    let native = &w["jobs"]["solidcore"];
    if job["if"].as_str().is_none() || job["if"].as_str() != native["if"].as_str() {
        found.push(format!("{id} does not run when solidcore runs"));
    }
    if job["runs-on"].as_str() != Some("ubuntu-latest") {
        found.push(format!("{id} does not run on ubuntu-latest"));
    }
    if job["timeout-minutes"].as_i64().is_none_or(|m| m > 15) {
        found.push(format!("{id} may run over 15 minutes"));
    }
    if text(&job["env"]["REACHED"]) != "${{ needs.changes.outputs.solidcore-goldens }}" {
        found.push(format!(
            "{id} does not read whether the change reaches the tests"
        ));
    }
    let steps = steps(job);
    let Some((first, later)) = steps.split_first() else {
        return vec![format!("{id} has no steps")];
    };
    if !first["if"].is_badvalue() || !text(&first["run"]).contains("SOLIDCORE_PATHS") {
        found.push(format!(
            "{id}'s first step does not say whether the change reaches the tests"
        ));
    }
    for (i, step) in later.iter().enumerate() {
        if text(&step["if"]) != REACHED {
            found.push(format!(
                "{id}'s step {} runs on another condition than {REACHED}",
                i + 2
            ));
        }
    }
    let at = |pred: &dyn Fn(&Yaml) -> bool| steps.iter().position(pred);
    let checkout = at(&|s| text(&s["uses"]).starts_with("actions/checkout@"));
    match checkout {
        None => found.push(format!("{id} checks out nothing")),
        Some(i) => {
            let with = &steps[i]["with"];
            if text(&with["repository"]) != "spareware-co-op/solidcore"
                || text(&with["ref"]) != "${{ needs.changes.outputs.solidcore-pin }}"
            {
                found.push(format!(
                    "{id} does not check out the project's solidcore at the pinned commit"
                ));
            }
            if !text(&with["path"]).is_empty() {
                found.push(format!("{id} checks solidcore out beside the workspace"));
            }
        }
    }
    let upstream = at(&|s| text(&s["uses"]) == "./.github/actions/upstream");
    if upstream.is_none() || upstream < checkout {
        found.push(format!(
            "{id} does not fetch upstream's test files by solidcore's action"
        ));
    }
    let pinned = at(&|s| {
        text(&s["run"]).trim() == "echo \"RUSTUP_TOOLCHAIN=$RUST_TOOLCHAIN\" >> \"$GITHUB_ENV\""
    });
    let installed = at(&|s| {
        text(&s["uses"]).starts_with("dtolnay/rust-toolchain@")
            && text(&s["with"]["toolchain"]) == "${{ env.RUST_TOOLCHAIN }}"
    });
    if pinned.is_none() || installed.is_none() || pinned > installed {
        found.push(format!(
            "{id} does not build with the kernel's toolchain over solidcore's own"
        ));
    }
    found
}

/// Everything wrong with the two jobs, given the workflow's text.
#[allow(clippy::too_many_lines, reason = "the rules are written out in full")]
fn job_problems(kernel: &str) -> Vec<String> {
    let docs = YamlLoader::load_from_str(kernel).unwrap();
    let w = &docs[0];
    let mut found = Vec::new();
    for id in [BUILD, PARTS] {
        if w["jobs"][id].is_badvalue() {
            return vec![format!("kernel.yml has no job {id}")];
        }
        found.extend(shared_problems(w, id));
    }

    // The build: the goldens crate's library tests in the goldens profile, locked, into the
    // archive, which it hands over.
    let build = steps(&w["jobs"][BUILD]);
    let archive = format!(
        "cargo nextest archive --cargo-profile goldens -p goldens --lib --locked --archive-file {ARCHIVE_FILE}"
    );
    if !build.iter().any(|s| text(&s["run"]).trim() == archive) {
        found.push(
            "the build does not pack the goldens crate's library tests in the goldens profile"
                .to_owned(),
        );
    }
    if !build.iter().any(|s| {
        text(&s["uses"]).starts_with("actions/upload-artifact@")
            && text(&s["with"]["name"]) == ARCHIVE
            && text(&s["with"]["path"]) == "${{ runner.temp }}/solidcore-goldens.tar.zst"
    }) {
        found.push("the build does not hand its archive over".to_owned());
    }

    // The parts: after the build, from its archive, the upstream files required.
    let parts_job = &w["jobs"][PARTS];
    let needs: Vec<String> = parts_job["needs"]
        .as_vec()
        .map(|v| v.iter().map(text).collect())
        .unwrap_or_default();
    if !needs.iter().any(|n| n == BUILD) {
        found.push("the parts do not wait for the build".to_owned());
    }
    if text(&parts_job["env"]["SOLIDCORE_REQUIRE_UPSTREAM"]) != "1" {
        found.push("the parts do not require upstream's test files".to_owned());
    }
    let parts = steps(parts_job);
    if !parts.iter().any(|s| {
        text(&s["uses"]).starts_with("actions/download-artifact@")
            && text(&s["with"]["name"]) == ARCHIVE
    }) {
        found.push("the parts do not download the build's archive".to_owned());
    }
    let run = parts
        .iter()
        .map(|s| text(&s["run"]))
        .find(|r| r.contains("cargo nextest run"))
        .unwrap_or_default();
    for (needle, why) in [
        (
            format!(
                "cargo nextest run --archive-file {ARCHIVE_FILE} --workspace-remap . --no-fail-fast --no-tests fail -E \"$filter\" \"${{share[@]}}\""
            ),
            "the parts do not run the archive, every test of their filter, failing when they find none",
        ),
        (
            "filter=$TESTS; share=(--test-threads 1)".to_owned(),
            "a part of named tests does not run exactly them, one at a time",
        ),
        (
            "filter=\"not ($APART)\"; share=(--partition \"$REST\")".to_owned(),
            "a part of the rest does not run its share of every test not named",
        ),
    ] {
        if !run.contains(&needle) {
            found.push(why.to_owned());
        }
    }
    let step = parts
        .iter()
        .find(|s| text(&s["run"]).contains("cargo nextest run"));
    if step.is_none_or(|s| {
        text(&s["env"]["TESTS"]) != "${{ matrix.part.tests }}"
            || text(&s["env"]["REST"]) != "${{ matrix.part.rest }}"
    }) {
        found.push("the parts' run does not read its part's tests and share".to_owned());
    }

    // Every test in exactly one part.
    let entries = parts_job["strategy"]["matrix"]["part"]
        .as_vec()
        .cloned()
        .unwrap_or_default();
    let ks: Vec<i64> = entries.iter().filter_map(|e| e["k"].as_i64()).collect();
    let count = i64::try_from(entries.len()).unwrap();
    if ks.len() != entries.len() || ks != (1..=count).collect::<Vec<_>>() {
        found.push(format!("the parts are not numbered 1 to {count}: {ks:?}"));
    }
    if !text(&parts_job["name"]).contains(&format!("(part ${{{{ matrix.part.k }}}} of {count})")) {
        found.push(format!("the parts' name does not say they are {count}"));
    }
    let mut named_apart: Vec<String> = Vec::new();
    let mut shares: Vec<String> = Vec::new();
    for e in &entries {
        let k = text(&e["k"]);
        match (e["tests"].as_str(), e["rest"].as_str()) {
            (Some(tests), None) => match named(tests) {
                Some(names) => named_apart.extend(names),
                None => found.push(format!(
                    "part {k} names its tests otherwise than test(=...)"
                )),
            },
            (None, Some(rest)) => shares.push(rest.to_owned()),
            _ => found.push(format!(
                "part {k} is neither named tests nor a share of the rest"
            )),
        }
    }
    let unique: BTreeSet<&String> = named_apart.iter().collect();
    if unique.len() != named_apart.len() {
        found.push("a test is named by two parts".to_owned());
    }
    match named(&text(&parts_job["env"]["APART"])) {
        Some(apart) if apart == named_apart => {}
        _ => found
            .push("the rest does not leave out exactly the tests the named parts run".to_owned()),
    }
    let n = shares.len();
    let expected: Vec<String> = (1..=n).map(|k| format!("count:{k}/{n}")).collect();
    if n == 0 || shares != expected {
        found.push(format!(
            "the rest's shares are not count:1/{n} to count:{n}/{n}: {shares:?}"
        ));
    }
    found
}

#[cfg_attr(
    target_family = "wasm",
    ignore = "reads the repository's files, which a WebAssembly test run cannot"
)]
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "the planted edits are written out in full"
)]
fn the_goldens_crate_s_tests_run_at_the_pin_each_in_one_part() {
    let kernel = read(".github/workflows/kernel.yml");
    assert_eq!(job_problems(&kernel), Vec::<String>::new());
    let docs = YamlLoader::load_from_str(&kernel).unwrap();
    let parts = docs[0]["jobs"][PARTS]["strategy"]["matrix"]["part"]
        .as_vec()
        .unwrap();
    let first_named = parts
        .iter()
        .find_map(|e| e["tests"].as_str())
        .and_then(named)
        .unwrap();
    let last = parts.len();
    for (from, to, said) in [
        (
            "\n  solidcore-goldens-build:\n".to_owned(),
            "\n  solidcore-goldens-built:\n".to_owned(),
            "no job solidcore-goldens-build".to_owned(),
        ),
        (
            "    name: solidcore's goldens crate's tests, built\n    needs: changes\n    if: github.event_name != 'merge_group' && ".to_owned(),
            "    name: solidcore's goldens crate's tests, built\n    needs: changes\n    if: github.event_name == 'push' && ".to_owned(),
            "solidcore-goldens-build does not run when solidcore runs".to_owned(),
        ),
        (
            "    timeout-minutes: 15\n    strategy:".to_owned(),
            "    timeout-minutes: 30\n    strategy:".to_owned(),
            "solidcore-goldens may run over 15 minutes".to_owned(),
        ),
        (
            "      REACHED: ${{ needs.changes.outputs.solidcore-goldens }}\n".to_owned(),
            "      REACHED: \"true\"\n".to_owned(),
            "does not read whether the change reaches the tests".to_owned(),
        ),
        (
            "        if: env.REACHED == 'true'\n        uses: ./.github/actions/upstream".to_owned(),
            "        uses: ./.github/actions/upstream".to_owned(),
            "solidcore-goldens-build's step 3 runs on another condition".to_owned(),
        ),
        (
            "          ref: ${{ needs.changes.outputs.solidcore-pin }}\n".to_owned(),
            "          ref: main\n".to_owned(),
            "solidcore-goldens-build does not check out the project's solidcore at the pinned commit"
                .to_owned(),
        ),
        (
            "          repository: spareware-co-op/solidcore\n".to_owned(),
            "          repository: spareware-co-op/solidcore\n          path: solidcore\n"
                .to_owned(),
            "checks solidcore out beside the workspace".to_owned(),
        ),
        (
            "        uses: ./.github/actions/upstream\n".to_owned(),
            "        run: mkdir -p upstream\n".to_owned(),
            "solidcore-goldens-build does not fetch upstream's test files".to_owned(),
        ),
        (
            "        run: echo \"RUSTUP_TOOLCHAIN=$RUST_TOOLCHAIN\" >> \"$GITHUB_ENV\"\n".to_owned(),
            "        run: rustup show\n".to_owned(),
            "solidcore-goldens-build does not build with the kernel's toolchain".to_owned(),
        ),
        (
            "--cargo-profile goldens -p goldens --lib --locked".to_owned(),
            "--release -p goldens --lib --locked".to_owned(),
            "does not pack the goldens crate's library tests".to_owned(),
        ),
        (
            "          name: solidcore-goldens\n          path: ${{ runner.temp }}/solidcore-goldens.tar.zst\n".to_owned(),
            "          name: solidcore-goldens-archive\n          path: ${{ runner.temp }}/solidcore-goldens.tar.zst\n".to_owned(),
            "the build does not hand its archive over".to_owned(),
        ),
        (
            "    needs: [changes, solidcore-goldens-build]\n".to_owned(),
            "    needs: [changes]\n".to_owned(),
            "the parts do not wait for the build".to_owned(),
        ),
        (
            "      SOLIDCORE_REQUIRE_UPSTREAM: \"1\"\n".to_owned(),
            "      SOLIDCORE_REQUIRE_UPSTREAM: \"0\"\n".to_owned(),
            "the parts do not require upstream's test files".to_owned(),
        ),
        (
            "          name: solidcore-goldens\n          path: ${{ runner.temp }}\n".to_owned(),
            "          name: solidcore-goldens-archive\n          path: ${{ runner.temp }}\n".to_owned(),
            "the parts do not download the build's archive".to_owned(),
        ),
        (
            "--no-fail-fast --no-tests fail -E".to_owned(),
            "--no-fail-fast --no-tests pass -E".to_owned(),
            "failing when they find none".to_owned(),
        ),
        (
            "filter=$TESTS; share=(--test-threads 1)".to_owned(),
            "filter=$TESTS; share=()".to_owned(),
            "a part of named tests does not run exactly them, one at a time".to_owned(),
        ),
        (
            "filter=\"not ($APART)\"; share=(--partition \"$REST\")".to_owned(),
            "filter=all; share=(--partition \"$REST\")".to_owned(),
            "a part of the rest does not run its share".to_owned(),
        ),
        (
            "          TESTS: ${{ matrix.part.tests }}\n".to_owned(),
            "          TESTS: ${{ matrix.part.rest }}\n".to_owned(),
            "does not read its part's tests and share".to_owned(),
        ),
        (
            format!("      APART: >-\n        test(={})", first_named[0]),
            "      APART: >-\n        test(=a_test_no_part_runs)".to_owned(),
            "the rest does not leave out exactly the tests the named parts run".to_owned(),
        ),
        (
            "rest: \"count:1/".to_owned(),
            "rest: \"count:9/".to_owned(),
            "the rest's shares are not".to_owned(),
        ),
        (
            format!("          - {{ k: {last}, "),
            format!("          - {{ k: {}, ", last + 1),
            format!("the parts are not numbered 1 to {last}"),
        ),
        (
            format!("(part ${{{{ matrix.part.k }}}} of {last})"),
            format!("(part ${{{{ matrix.part.k }}}} of {})", last + 1),
            format!("the parts' name does not say they are {last}"),
        ),
    ] {
        let k = planted(&kernel, &from, &to);
        assert_ne!(k, kernel, "the planted edit {from:?} applies");
        let found = job_problems(&k);
        assert!(found.iter().any(|p| p.contains(&said)), "{said}: {found:#?}");
    }
    // A named test given a second part of its own.
    let twice = planted(
        &kernel,
        "        part:\n",
        &format!(
            "        part:\n          - {{ k: 0, tests: \"test(={})\" }}\n",
            first_named[0]
        ),
    );
    assert_ne!(twice, kernel);
    assert!(
        job_problems(&twice)
            .iter()
            .any(|p| p.contains("named by two parts")),
        "{:#?}",
        job_problems(&twice)
    );
}

/// A planted edit of `kernel.yml`: `from` replaced by `to` once, at or after the build job's
/// header, so a line an earlier job shares is changed in these jobs alone.
fn planted(kernel: &str, from: &str, to: &str) -> String {
    let at = kernel
        .find(&format!("\n  {BUILD}:\n"))
        .unwrap_or_else(|| panic!("no job {BUILD}"));
    let (head, tail) = kernel.split_at(at);
    format!("{head}{}", tail.replacen(from, to, 1))
}

/// The paths of a block of `kernel.yml`'s `env` (`NAME: |`), in order.
fn env_block(kernel: &str, name: &str) -> Option<Vec<String>> {
    let lines: Vec<&str> = kernel.lines().collect();
    let at = lines.iter().position(|l| *l == format!("  {name}: |"))?;
    Some(
        lines[at + 1..]
            .iter()
            .map_while(|l| l.strip_prefix("    "))
            .map(str::to_owned)
            .collect(),
    )
}

/// What is wrong with how `changes` decides whether the change reaches the goldens crate's tests
/// and reads the pin, given the workflow's text.
fn change_problems(kernel: &str) -> Vec<String> {
    let mut found = Vec::new();
    let paths = env_block(kernel, "SOLIDCORE_PATHS");
    if paths
        != Some(vec![
            "projects/engines/geometry/geom-solidcore/Cargo.toml".to_owned(),
            ".github/workflows/kernel.yml".to_owned(),
        ])
    {
        found.push(format!(
            "SOLIDCORE_PATHS is not geom-solidcore's Cargo.toml and kernel.yml: {paths:?}"
        ));
    }
    let docs = YamlLoader::load_from_str(kernel).unwrap();
    let changes = &docs[0]["jobs"]["changes"];
    for (output, step) in [
        (
            "solidcore-goldens",
            "${{ steps.changes.outputs.solidcore-goldens }}",
        ),
        (
            "solidcore-pin",
            "${{ steps.changes.outputs.solidcore-pin }}",
        ),
    ] {
        if text(&changes["outputs"][output]) != step {
            found.push(format!("changes does not give {output}"));
        }
    }
    let script = steps(changes)
        .iter()
        .map(|s| text(&s["run"]))
        .find(|r| r.contains("KERNEL_PATHS"))
        .unwrap_or_default();
    for (needle, why) in [
        (
            "kernel=true\ngoldens=true\nif [ -n \"$base\" ]; then\n  kernel=false\n  goldens=false\n",
            "with no base, the change reaches the tests",
        ),
        (
            "    if grep -qxF -- \"$file\" <<< \"$SOLIDCORE_PATHS\"; then goldens=true; fi\n  done < <(git diff",
            "a changed file of SOLIDCORE_PATHS reaches the tests",
        ),
        (
            "pin=$(sed -n 's/^solidcore = .*rev = \"\\([0-9a-f]\\{40\\}\\)\".*/\\1/p' \\\n  projects/engines/geometry/geom-solidcore/Cargo.toml)",
            "the pin is read from geom-solidcore's line solidcore = ...",
        ),
        (
            "if [ \"$goldens\" = true ] && [ -z \"$pin\" ]; then",
            "a run that must test them stops without a pin",
        ),
        (
            "echo \"solidcore-goldens=$goldens\"",
            "changes gives solidcore-goldens",
        ),
        ("echo \"solidcore-pin=$pin\"", "changes gives solidcore-pin"),
    ] {
        if !script.contains(needle) {
            found.push(format!("changes does not hold: {why}"));
        }
    }
    found
}

#[cfg_attr(
    target_family = "wasm",
    ignore = "reads the repository's files, which a WebAssembly test run cannot"
)]
#[test]
fn the_change_reaches_the_goldens_crate_s_tests_through_the_pin_or_the_workflow() {
    let kernel = read(".github/workflows/kernel.yml");
    assert_eq!(change_problems(&kernel), Vec::<String>::new());
    // The pin's line, as the sed in `changes` reads it: the first line that starts
    // `solidcore = ` and gives a full commit after `rev = "`.
    let manifest = read("projects/engines/geometry/geom-solidcore/Cargo.toml");
    let line = manifest
        .lines()
        .find(|l| l.starts_with("solidcore = "))
        .unwrap();
    let rev = line
        .split("rev = \"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    assert_eq!(rev.len(), 40, "{line}");
    assert!(
        rev.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    );
    for (from, to, said) in [
        (
            "    projects/engines/geometry/geom-solidcore/Cargo.toml\n    .github/workflows/kernel.yml\n",
            "    projects/engines/geometry/geom-solidcore/Cargo.toml\n",
            "SOLIDCORE_PATHS is not",
        ),
        (
            "      solidcore-pin: ${{ steps.changes.outputs.solidcore-pin }}\n",
            "",
            "changes does not give solidcore-pin",
        ),
        (
            "          goldens=true\n          if [ -n \"$base\" ]; then",
            "          goldens=false\n          if [ -n \"$base\" ]; then",
            "with no base",
        ),
        (
            "if grep -qxF -- \"$file\" <<< \"$SOLIDCORE_PATHS\"; then goldens=true; fi",
            "if grep -qF -- \"$file\" <<< \"$SOLIDCORE_PATHS\"; then goldens=true; fi",
            "a changed file of SOLIDCORE_PATHS",
        ),
        (
            "s/^solidcore = .*rev",
            "s/^solidcore-tess = .*rev",
            "the pin is read",
        ),
        (
            "if [ \"$goldens\" = true ] && [ -z \"$pin\" ]; then",
            "if false; then",
            "stops without a pin",
        ),
    ] {
        let k = kernel.replacen(from, to, 1);
        assert_ne!(k, kernel, "the planted edit {from:?} applies");
        let found = change_problems(&k);
        assert!(found.iter().any(|p| p.contains(said)), "{said}: {found:#?}");
    }
}

/// A workflow without the jobs is reported, not passed.
#[test]
fn a_workflow_without_the_jobs_is_reported() {
    let found = job_problems("jobs:\n  lint:\n    runs-on: ubuntu-latest\n");
    assert_eq!(found, vec![format!("kernel.yml has no job {BUILD}")]);
    let found = change_problems("jobs:\n  lint:\n    runs-on: ubuntu-latest\n");
    assert!(found.iter().any(|p| p.contains("SOLIDCORE_PATHS is not")));
}
