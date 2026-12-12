//! `.github/workflows/kernel-certificates.yml`'s HOL Light shards restore only a saved state their
//! own run made, and only after checking its digest; every shard of a problem, of whole terms
//! or of a cut term's pieces, is one job of the same run; and the one cache the workflow keeps,
//! Gappa's pinned tarball, is kept by an action that checks the file's sha256 first. The workflow
//! and the action are read as YAML (yaml-rust2), so a check sees the structure GitHub sees, not a
//! line that looks right:
//!
//! - **Made by this run.** The job `hol-light-states` saves the loaded states (fptaylor.sh's
//!   `FPTAYLOR_STATE_OUT`) and the job `hol-light-cut-states` the second states, which hold a cut
//!   term's Taylor theorems (`FPTAYLOR_CUT_STATE_OUT`). Each gives its states' sha256 as its
//!   output `sha256`, and hands them on as the artifact of its own name, kept a day at most. No
//!   job of the workflow uses a cache, the job `gappa` included, directly or through another local
//!   action that wraps one: the one cache, of Gappa's pinned tarball, is inside the action of its
//!   own (the last rules below). A saving step fails when a container
//!   fails (`set -o
//!   pipefail`: the default shell has none) or when a problem it kept has no state.
//! - **Restored from this run only.** Every job that restores a state (`FPTAYLOR_STATE=`) is one
//!   of three: `fptaylor-shards` and `hol-light-cut-states` restore the loaded state, and
//!   `fptaylor-pieces` the second. Each needs the job that saved its state, starts only once that
//!   job has passed, so never without the state, and downloads that job's artifact by its name
//!   alone: a download that names another run, repository or token could fetch a state this run
//!   did not make.
//! - **Checked before it is restored.** The step that restores a state is given the sha256 from
//!   its saving job's output and passes it into the container, and fptaylor.sh refuses a state
//!   without a full sha256, and compares the file's digest with it before it unpacks or restores
//!   anything. The run that saves a second state fails unless it built each cut term's theorems
//!   and proved nothing.
//! - **Every shard is one job of the run.** `fptaylor-problems` sends a shard whose line names a
//!   piece to `fptaylor-pieces` and any other to `fptaylor-shards`, each job runs every shard of
//!   its list, on every event the workflow runs on, and neither can fail without failing the
//!   run or skip its check for a problem the base did not prove. In the committed problems every
//!   piece of a cut term is in exactly one shard, and no shard has pieces and whole terms. So
//!   what one shard's theorem assumes, another job of the same run proves.
//! - **A restored HOL Light is known by its output alone.** The run that saves a second state
//!   restarts HOL Light in the background and waits on it. fptaylor.sh never takes
//!   `dmtcp_restart`'s process for HOL Light's: DMTCP restores a process whose parent was process
//!   1 when it was saved, as HOL Light's is where the script is its container's first process, in
//!   a grandchild of `dmtcp_restart`, which ends at once with success (run 44076902825: the saving
//!   run watched that process and gave up within seconds of a good restore). What the script
//!   holds instead reads HOL Light's output from a pipe, so it ends when HOL Light does; and a
//!   saving run that gives up shows the end of that output and of DMTCP's coordinator's log.
//! - **Gappa's tarball is put on the runner by the one action that caches, and checked.** The
//!   job `gappa` fetches it before any container runs, in one step of the local action
//!   pinned-download with a time limit (#1574: the release host answered 503, its error page was
//!   taken for the tarball, and the failure showed only as trip's missed-violation line), so a
//!   host that is down fails that step with the download's own message and nothing after it
//!   runs. The action's five steps are the pin (read from gappa.pin, which gappa.sh sources too,
//!   so one file states it), the restore, the fetch, a check of the sha256 of the file in the
//!   folder, and the save, in that order: the save only after the check and only when the
//!   restore found nothing, as an entry cannot be replaced. Both cache steps are keyed by the
//!   pin's name and sha256, over the one folder the containers mount read-only, and run at the
//!   commit kernel-bench.yml runs them at. fetch-pinned.sh's one curl fails on an HTTP error
//!   status, asks again and bounds its time (a server that asks for a longer wait is not waited
//!   for); it uses a cached file, and keeps a downloaded one, only after checking its sha256.
//!   gappa.sh checks the sha256 again before it unpacks. A check is a line that runs: one
//!   disarmed by `|| true` or a comment, any line that names the file before its check (whatever
//!   command it runs), a second curl, or any curl or wget in another script of the folder is
//!   refused. The step that fetches has no `if` or `continue-on-error`, and no step that runs
//!   gappa.sh runs after a failed step or a cancelled run (`always()`, `failure()`, any
//!   `cancelled()`, `!success()`). The workflow also runs by hand (which fills main's cache) and
//!   on a change to the action. So a cache another run wrote can
//!   change whether the host is asked, never what is unpacked.
//!
//! Each rule is also shown to fail on a planted violation.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests: a failure stops the test"
)]

use std::path::{Path, PathBuf};

use yaml_rust2::{Yaml, YamlLoader};

const WORKFLOW: &str = ".github/workflows/kernel-certificates.yml";
const SCRIPT: &str = "projects/engines/geometry/crates/geom-gen/certificates/fptaylor.sh";
const PROBLEMS: &str = "projects/engines/geometry/crates/geom-gen/generated";
const LIST_JOB: &str = "fptaylor-problems";
const SHARDS_JOB: &str = "fptaylor-shards";
const PIECES_JOB: &str = "fptaylor-pieces";
const GAPPA_JOB: &str = "gappa";
const GAPPA_SCRIPT: &str = "projects/engines/geometry/crates/geom-gen/certificates/gappa.sh";
const FETCH_SCRIPT: &str = "projects/engines/geometry/crates/geom-gen/certificates/fetch-pinned.sh";
const GAPPA_PIN: &str = "projects/engines/geometry/crates/geom-gen/certificates/gappa.pin";

/// A saved state: the job that saves it, whose name its artifact has; how its saving step is
/// known; and the line that fails that step when a problem it kept has no state.
struct State {
    job: &'static str,
    saves: &'static str,
    missing: &'static str,
}

/// HOL Light loaded with its verifier.
const LOADED: State = State {
    job: "hol-light-states",
    saves: "-e FPTAYLOR_STATE_OUT=",
    missing: r#"echo "$problem: no saved state"; exit 1"#,
};
/// The loaded state with each cut term's Taylor theorems built.
const CUT: State = State {
    job: "hol-light-cut-states",
    saves: "-e FPTAYLOR_CUT_STATE_OUT=",
    missing: r#"echo "$problem: no saved cut state"; exit 1"#,
};
const STATES: [&State; 2] = [&LOADED, &CUT];
/// The jobs that restore a state, each with the one it restores.
const RESTORING: [(&str, &State); 3] = [
    ("hol-light-cut-states", &LOADED),
    (SHARDS_JOB, &LOADED),
    (PIECES_JOB, &CUT),
];

/// A saving step fails when a container fails.
const PIPEFAIL: &str = "set -o pipefail\n";
/// fptaylor.sh's checks: a state needs a full sha256, and the file's digest must be it.
const SHA256_REQUIRED: &str = "[[ $state_sha256 =~ ^[0-9a-f]{64}$ ]]";
const DIGEST_COMPARED: &str = r#"[ "$digest" = "$state_sha256" ] ||"#;
/// What fptaylor.sh does with a state once it is checked.
const UNPACKED: &str = r#"tar -C "$work" -xf "$state/"#;
const RESTORED: &str = r#""$work/dmtcp/bin/dmtcp_restart""#;
/// fptaylor.sh's checks of the run that saves a second state: each cut term's theorems built,
/// and nothing proved.
const CUT_BUILT: &str = r#"[ "$built" = "$cut_terms" ] ||"#;
const CUT_PROVED_NOTHING: &str = r#"! grep -q '^\(# \)*Proved: ' "$work/hol.log" ||"#;
/// fptaylor.sh's restart that saves again: HOL Light's output goes into a pipe, and the process
/// the script holds, `hol_ends`, is the pipe's last reader.
const HELD_BY_ITS_OUTPUT: &str = "\"$work/hol.dmtcp\") <\"$work/input\" 2>&1 |\n    tee \"$work/hol.log\" | grep --line-buffered -v '^val \\|^- : ' &\n  hol_ends=$!\n";
/// How a saving run of fptaylor.sh gives up: through `stopped`, which shows the end of HOL
/// Light's output and of the DMTCP coordinator's log, which the restart is told to write.
const STOP_SHOWS: &str = r#"tail -n 40 "$log" | cut -c 1-1000;"#;
const STOP_LOGS: &str = r#"for log in "$work/hol.log" "$work/coordinator.log"; do"#;
const COORDINATOR_LOG: &str = r#"--coord-logfile "$work/coordinator.log""#;
const STOPS: [&str; 4] = [
    r#"kill -0 "$hol_ends" 2>/dev/null || stopped "HOL Light stopped before it was loaded""#,
    r#"kill -0 "$hol_ends" 2>/dev/null || stopped "HOL Light stopped before the cut terms were built""#,
    r#"stopped "DMTCP wrote no restart script: the state was not saved""#,
    r#"stopped "DMTCP saved no single image""#,
];

/// How `fptaylor-problems` sends each shard to one of its two lists, and fails otherwise.
const ROUTING: [&str; 5] = [
    r#"if grep -q "^// hol-light-shard $shard: .*\." "$problem"; then pieces=true; else pieces=false; fi"#,
    r#"shards=$(jq -c '{include: map(select(.pieces == false) | del(.pieces))}' <<<"$legs")"#,
    r#"pieces=$(jq -c '{include: map(select(.pieces == true) | del(.pieces))}' <<<"$legs")"#,
    r#"{ echo "a shard is in neither list"; exit 1; }"#,
    r#"{ echo "the problems with shards of pieces are not those that cut a term"; exit 1; }"#,
];
/// The one rule that sets a shard aside: its problem, the scripts and the workflow are the base's.
const SAME_AS_BASE: &str = r#"if git diff --quiet "$BASE" HEAD -- "$PROBLEMS/$PROBLEM" "$SCRIPTS" .github/workflows/kernel-certificates.yml; then"#;
const NOT_SET_ASIDE: &str = "steps.base.outputs.same != 'true'";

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

fn text(y: &Yaml) -> String {
    match y {
        Yaml::String(s) => s.clone(),
        Yaml::Integer(i) => i.to_string(),
        Yaml::Boolean(b) => b.to_string(),
        _ => String::new(),
    }
}

fn keys(y: &Yaml) -> Vec<String> {
    y.as_hash()
        .into_iter()
        .flat_map(|h| h.keys())
        .map(text)
        .collect()
}

fn steps(job: &Yaml) -> Vec<Yaml> {
    job["steps"].as_vec().cloned().unwrap_or_default()
}

fn needs(job: &Yaml) -> Vec<String> {
    match &job["needs"] {
        Yaml::Array(a) => a.iter().map(text).collect(),
        y => vec![text(y)],
    }
}

fn uses(step: &Yaml, action: &str) -> bool {
    text(&step["uses"]).starts_with(action)
}

/// What is wrong with the workflow `workflow` and the script `script`, the local actions it uses
/// read from the repository.
fn problems(workflow: &str, script: &str) -> Vec<String> {
    problems_with(workflow, script, &|dir| {
        std::fs::read_to_string(root().join(dir).join("action.yml")).ok()
    })
}

/// Whether the local action in the folder `dir` (as `uses: ./<dir>` names it) has a cache step of
/// its own, or uses a local action that has: `action_of` gives an action's text by its folder. The
/// pinned-download action's own cache steps are the one cache, so that action is not looked into;
/// an action that cannot be read counts as one that caches, as nothing shows it does not.
fn local_action_caches(
    dir: &str,
    action_of: &dyn Fn(&str) -> Option<String>,
    seen: &mut Vec<String>,
) -> bool {
    let dir = dir.trim_end_matches('/');
    if dir == ACTION_DIR || seen.iter().any(|s| s == dir) {
        return false;
    }
    seen.push(dir.to_owned());
    let Some(action) = action_of(dir) else {
        return true;
    };
    let Ok(docs) = YamlLoader::load_from_str(&action) else {
        return true;
    };
    steps(&docs[0]["runs"]).iter().any(|s| {
        uses(s, "actions/cache")
            || text(&s["uses"])
                .strip_prefix("./")
                .is_some_and(|inner| local_action_caches(inner, action_of, seen))
    })
}

/// [`problems`], with the text of a local action given by `action_of` from its folder.
fn problems_with(
    workflow: &str,
    script: &str,
    action_of: &dyn Fn(&str) -> Option<String>,
) -> Vec<String> {
    let mut found = Vec::new();
    let docs = YamlLoader::load_from_str(workflow).unwrap();
    let jobs = &docs[0]["jobs"];
    let names = keys(jobs);

    for name in &names {
        let all = steps(&jobs[name.as_str()]);
        if all.iter().any(|s| uses(s, "actions/cache")) {
            found.push(format!(
                "{name} uses a cache, which another run could have written"
            ));
        }
        // A cache inside another local action is a cache of the job all the same.
        for step in &all {
            let used = text(&step["uses"]);
            if let Some(dir) = used.strip_prefix("./") {
                if local_action_caches(dir, action_of, &mut Vec::new()) {
                    found.push(format!(
                        "{name} uses a local action ({dir}) that uses a cache, or cannot be read, which another run could have written"
                    ));
                }
            }
        }
    }

    for state in STATES {
        found.extend(states_problems(&jobs[state.job], state));
    }

    let mut restoring = Vec::new();
    for name in &names {
        let job = &jobs[name.as_str()];
        if !restores(job) {
            continue;
        }
        restoring.push(name.clone());
        match RESTORING.iter().find(|(n, _)| n == name) {
            Some((_, state)) => found.extend(restoring_problems(name, job, state)),
            None => found.push(format!(
                "{name} restores a state, and no rule here says which"
            )),
        }
    }
    for (name, _) in RESTORING {
        if !restoring.iter().any(|n| n == name) {
            found.push(format!("{name} restores no state"));
        }
    }

    found.extend(shard_problems(jobs));

    if !script.contains(SHA256_REQUIRED) {
        found.push("fptaylor.sh restores a state without a full sha256".to_owned());
    }
    let restarts: Vec<usize> = script.match_indices(RESTORED).map(|(at, _)| at).collect();
    match (script.find(DIGEST_COMPARED), script.find(UNPACKED)) {
        (Some(check), Some(unpack))
            if check < unpack && !restarts.is_empty() && restarts.iter().all(|r| check < *r) => {}
        _ => found.push(
            "fptaylor.sh skips the digest check before it unpacks and restores the state"
                .to_owned(),
        ),
    }
    if !script.contains(CUT_BUILT) || !script.contains(CUT_PROVED_NOTHING) {
        found.push(
            "fptaylor.sh can save a cut state without each cut term's theorems, or one that proved a term"
                .to_owned(),
        );
    }
    found.extend(held_problems(script));
    found
}

/// What is wrong with how the script `script` knows that a HOL Light it restored in the
/// background runs, and with what it shows when a saving run gives up.
fn held_problems(script: &str) -> Vec<String> {
    let mut found = Vec::new();
    let lines: Vec<&str> = script.lines().collect();
    for (at, line) in lines.iter().enumerate() {
        if !line.trim_end().ends_with("=$!") {
            continue;
        }
        // The command put in the background before it: back over comments to its last line,
        // then over each line a backslash or a pipe continues.
        let mut before = lines[..at]
            .iter()
            .rev()
            .skip_while(|l| l.trim_start().starts_with('#'));
        let mut command: Vec<&str> = before.next().into_iter().copied().collect();
        command.extend(
            before
                .take_while(|l| [" \\", " |"].iter().any(|more| l.ends_with(more)))
                .copied(),
        );
        command.reverse();
        // `$!` is the last process of that command's pipeline.
        let command = command.join("\n");
        let last = command
            .rsplit_once(" |")
            .map_or(command.as_str(), |(_, last)| last);
        if last.contains("dmtcp_restart") {
            found.push("fptaylor.sh takes dmtcp_restart's process for HOL Light's".to_owned());
        }
    }
    if !script.contains(HELD_BY_ITS_OUTPUT) {
        found.push(
            "fptaylor.sh does not hold the HOL Light it restores to save again by its output"
                .to_owned(),
        );
    }
    if !script.contains(STOP_SHOWS)
        || !script.contains(STOP_LOGS)
        || !script.contains(COORDINATOR_LOG)
        || !STOPS.iter().all(|stop| script.contains(stop))
    {
        found.push(
            "fptaylor.sh's saving run can give up without showing the end of HOL Light's output and of DMTCP's log"
                .to_owned(),
        );
    }
    found
}

/// What is wrong with the job `saving`, which saves `state`.
fn states_problems(saving: &Yaml, state: &State) -> Vec<String> {
    let job = state.job;
    let mut found = Vec::new();
    if saving.is_badvalue() {
        found.push(format!("no job {job}"));
    } else {
        let all = steps(saving);
        if !all.iter().any(|s| text(&s["run"]).contains(state.saves)) {
            found.push(format!("{job} saves no state"));
        }
        let held = all.iter().any(|s| {
            let run = text(&s["run"]);
            run.contains(state.saves) && run.starts_with(PIPEFAIL) && run.contains(state.missing)
        });
        if !held {
            found.push(format!(
                "{job} can pass without a state for every problem it kept"
            ));
        }
        let output = text(&saving["outputs"]["sha256"]);
        let from_a_step = all.iter().any(|s| {
            let id = text(&s["id"]);
            !id.is_empty()
                && output == format!("${{{{ steps.{id}.outputs.sha256 }}}}")
                && text(&s["run"]).contains(state.saves)
        });
        if !from_a_step {
            found.push(format!("{job} gives no sha256 of its states"));
        }
        let uploads: Vec<&Yaml> = all
            .iter()
            .filter(|s| uses(s, "actions/upload-artifact") && text(&s["with"]["name"]) == job)
            .collect();
        if uploads.is_empty() {
            found.push(format!("{job} uploads no artifact {job}"));
        }
        for upload in uploads {
            if text(&upload["with"]["retention-days"]) != "1" {
                found.push(format!("{job} is kept longer than a day"));
            }
        }
    }
    found
}

/// Whether the job `job` restores a state.
fn restores(job: &Yaml) -> bool {
    steps(job)
        .iter()
        .any(|s| text(&s["run"]).contains("FPTAYLOR_STATE="))
}

/// What is wrong with the job `name`, `job`, which restores `state`.
fn restoring_problems(name: &str, job: &Yaml, state: &State) -> Vec<String> {
    let saved_by = state.job;
    let mut found = Vec::new();
    let all = steps(job);
    if !needs(job).iter().any(|n| n == saved_by) {
        found.push(format!(
            "{name} restores a state without needing {saved_by}"
        ));
    }
    if !text(&job["if"]).contains(&format!("needs.{saved_by}.result == 'success'")) {
        found.push(format!(
            "{name} can start without the state: it does not wait for {saved_by} to pass"
        ));
    }
    let downloads: Vec<&Yaml> = all
        .iter()
        .filter(|s| uses(s, "actions/download-artifact"))
        .collect();
    if !downloads
        .iter()
        .any(|s| text(&s["with"]["name"]) == saved_by)
    {
        found.push(format!("{name} does not download {saved_by}"));
    }
    for download in downloads {
        let artifact = text(&download["with"]["name"]);
        if STATES
            .iter()
            .any(|other| other.job == artifact && other.job != saved_by)
        {
            found.push(format!(
                "{name} downloads {artifact}, a state it does not restore"
            ));
        }
        let extra: Vec<String> = keys(&download["with"])
            .into_iter()
            .filter(|k| k != "name" && k != "path")
            .collect();
        if !extra.is_empty() {
            found.push(format!(
                "{name} downloads with {extra:?}: from another run or repository"
            ));
        }
    }
    for step in all
        .iter()
        .filter(|s| text(&s["run"]).contains("FPTAYLOR_STATE="))
    {
        if !text(&step["env"]["FPTAYLOR_STATE_SHA256"])
            .contains(&format!("needs.{saved_by}.outputs.sha256"))
        {
            found.push(format!(
                "{name}'s FPTAYLOR_STATE_SHA256 is not {saved_by}'s output"
            ));
        }
        if !text(&step["run"]).contains("-e FPTAYLOR_STATE_SHA256 ") {
            found.push(format!(
                "{name} skips the digest check: no FPTAYLOR_STATE_SHA256 in the container"
            ));
        }
    }
    found
}

/// What is wrong with how the workflow's jobs `jobs` share a problem's shards out: each shard
/// one job of the run, which runs whenever the others do and cannot pass unchecked.
fn shard_problems(jobs: &Yaml) -> Vec<String> {
    let mut found = Vec::new();
    let list = &jobs[LIST_JOB];
    let routed = steps(list).iter().any(|s| {
        let run = text(&s["run"]);
        text(&s["id"]) == "list" && ROUTING.iter().all(|line| run.contains(line))
    });
    let handed = ["shards", "pieces"].iter().all(|output| {
        text(&list["outputs"][*output]) == format!("${{{{ steps.list.outputs.{output} }}}}")
    });
    if !routed || !handed {
        found.push(format!(
            "{LIST_JOB} does not send every shard to exactly one job"
        ));
    }
    for (name, output) in [(SHARDS_JOB, "shards"), (PIECES_JOB, "pieces")] {
        let job = &jobs[name];
        if text(&job["strategy"]["matrix"])
            != format!("${{{{ fromJSON(needs.{LIST_JOB}.outputs.{output}) }}}}")
        {
            found.push(format!("{name} does not run every shard of its list"));
        }
        let all = steps(job);
        if !job["continue-on-error"].is_badvalue()
            || all.iter().any(|s| !s["continue-on-error"].is_badvalue())
        {
            found.push(format!("{name} can fail without failing the run"));
        }
        let when = text(&job["if"]);
        if ["github.event", "github.ref", "inputs."]
            .iter()
            .any(|event| when.contains(*event))
        {
            found.push(format!(
                "{name} runs on fewer events than the shards that assume what it proves"
            ));
        }
        let checks: Vec<&Yaml> = all
            .iter()
            .filter(|s| text(&s["run"]).contains("-e FPTAYLOR_SHARD "))
            .collect();
        let set_aside_by_the_rule = all
            .iter()
            .filter(|s| text(&s["id"]) == "base")
            .all(|s| text(&s["run"]).contains(SAME_AS_BASE));
        if checks.len() != 1
            || checks.iter().any(|s| text(&s["if"]) != NOT_SET_ASIDE)
            || !set_aside_by_the_rule
        {
            found.push(format!(
                "{name} can skip its check for a problem the base did not prove"
            ));
        }
    }
    found
}

/// What is wrong with the shards the problem `fpt`, of the file `file`, names: every piece of a
/// term it cuts is in exactly one shard, so one job, and no shard has pieces and whole terms.
/// With them, how many pieces its cut terms have.
fn pieces_problems(file: &str, fpt: &str) -> (Vec<String>, usize) {
    let mut found = Vec::new();
    let cuts: Vec<(u32, u32)> = fpt
        .lines()
        .filter_map(|l| l.strip_prefix("// hol-light-cut "))
        .map(|l| {
            let (t, d) = l.split_once(": ").unwrap();
            (t.parse().unwrap(), d.parse().unwrap())
        })
        .collect();
    let shards: Vec<Vec<&str>> = fpt
        .lines()
        .filter_map(|l| l.strip_prefix("// hol-light-shard "))
        .map(|l| l.split_once(": ").unwrap().1.split(' ').collect())
        .collect();
    let mut every = Vec::new();
    for (k, parts) in (1..).zip(&shards) {
        let pieces: Vec<&&str> = parts.iter().filter(|p| p.contains('.')).collect();
        if !pieces.is_empty() && pieces.len() != parts.len() {
            found.push(format!(
                "{file}: shard {k} has pieces and whole terms, and is one job"
            ));
        }
        for piece in pieces {
            let (t, p) = piece.split_once('.').unwrap();
            let (t, p): (u32, u32) = (t.parse().unwrap(), p.parse().unwrap());
            if !cuts
                .iter()
                .any(|&(c, d)| c == t && (1..=1 << d).contains(&p))
            {
                found.push(format!(
                    "{file}: shard {k} names {piece}, no piece of a cut term"
                ));
            }
        }
    }
    for (t, d) in cuts {
        for p in 1..=1u32 << d {
            let piece = format!("{t}.{p}");
            let jobs = shards
                .iter()
                .filter(|parts| parts.iter().any(|part| *part == piece))
                .count();
            if jobs != 1 {
                found.push(format!("{file}: piece {piece} is in {jobs} jobs"));
            }
            every.push(piece);
        }
    }
    (found, every.len())
}

/// The pinned-download action: where it is, how a job uses it, the folder of the certificates'
/// scripts, and the workflow whose cache actions it must run at the commit of.
const ACTION: &str = ".github/actions/pinned-download/action.yml";
const ACTION_USE: &str = "./.github/actions/pinned-download";
const ACTION_DIR: &str = ".github/actions/pinned-download";
const CERTIFICATES: &str = "projects/engines/geometry/crates/geom-gen/certificates";
const BENCH_WORKFLOW: &str = ".github/workflows/kernel-bench.yml";
/// The key and folder of both of the action's cache steps, and when its save runs.
const ACTION_KEY: &str = "pinned-download-${{ inputs.name }}-${{ steps.pin.outputs.sha256 }}";
const ACTION_FOLDER: &str = "${{ inputs.folder }}";
const ACTION_SAVE_IF: &str = "steps.cache.outputs.cache-hit != 'true'";
/// The order of the action's steps, by id: the pin, the restore, the fetch, the check, the save.
const ACTION_ORDER: [&str; 5] = ["pin", "cache", "fetch", "check", "keep"];
/// What the action's steps run: the pin sourced and its sha256 insisted on, the fetch, the check.
const PIN_SOURCED: &str = r#". "$PIN""#;
const PIN_CHECKED: &str =
    r#"[[ $sha256 =~ ^[0-9a-f]{64}$ ]] || { echo "$PIN pins no sha256 as $sha256_of"; exit 1; }"#;
const ACTION_FETCH: &str =
    r#"bash "$FETCH" "$URL" "$SHA256" "$RUNNER_TEMP/pinned-download.$SHA256" "$FOLDER""#;
const ACTION_CHECK: &str = r#"echo "$SHA256  $FOLDER/$SHA256" | sha256sum --check -"#;
/// What the job `gappa` gives the action, and how its containers mount the folder it fills.
const GAPPA_WITH: [(&str, &str); 4] = [
    ("pin", "${{ env.SCRIPTS }}/gappa.pin"),
    ("name", "GAPPA"),
    ("fetch", "${{ env.SCRIPTS }}/fetch-pinned.sh"),
    ("folder", "${{ runner.temp }}/gappa-cache"),
];
const GAPPA_MOUNT: &str = r#"-v "$RUNNER_TEMP/gappa-cache:/gappa-cache:ro""#;
const GAPPA_ENV: &str = "-e GAPPA_CACHE=/gappa-cache";
/// The longest the step that puts the tarball on the runner may take, in minutes: curl's retries
/// end after ten minutes, and one more try takes two.
const GAPPA_FETCH_MINUTES: i64 = 15;
/// gappa.sh: its pin, its call of fetch-pinned.sh, its own check of the sha256, its unpacking.
const GAPPA_PIN_SOURCED: &str = r#". "$(dirname "$0")/gappa.pin""#;
const GAPPA_CALL: &str = r#"bash "$(dirname "$0")/fetch-pinned.sh" "$GAPPA_URL" "$GAPPA_SHA256" "$work/gappa.tar.gz" "${GAPPA_CACHE:-}""#;
const GAPPA_CHECK: &str = r#"echo "$GAPPA_SHA256  $work/gappa.tar.gz" | sha256sum -c -"#;
/// The file gappa.sh asks for, which it must not use before its check.
const GAPPA_FILE: &str = "gappa.tar.gz";
/// fetch-pinned.sh: the flags of its one curl, its check of a sha256, and where it uses or keeps a
/// file.
const FETCH_CURL: &str = "curl --fail ";
const FETCH_FLAGS: [&str; 5] = [
    "--retry 5 ",
    "--retry-all-errors ",
    "--connect-timeout 30 ",
    "--max-time 120 ",
    "--retry-max-time 600 ",
];
const FETCH_HELD: &str = r#"held() { echo "$sha256  $1" | sha256sum --check --status -; }"#;
const FETCH_USES_CACHED: &str = r#"if held "$kept"; then"#;
const FETCH_TAKES_CACHED: &str = r#"cp "$kept" "$out""#;
const FETCH_CHECKS_DOWNLOAD: &str = r#"if ! held "$part"; then"#;
const FETCH_TAKES_DOWNLOAD: &str = r#"mv "$part" "$out""#;
const FETCH_KEEPS: &str = r#"cp "$out" "$kept.part""#;
/// The lines that stand before those checks and may name the file: the script's first line that
/// stops at a failure and the one that begins the download's path, the test that the cached file
/// exists, the last line of the curl (the only one that names the download's file) and the removal
/// of that file when the curl fails.
const FETCH_STOPS: &str = "set -euo pipefail";
const FETCH_PART: &str = r#"part="$out.part""#;
const FETCH_EXISTS: &str = r#"if [ -f "$kept" ]; then"#;
const FETCH_ASKS_LINE: &str = r#"--retry 5 --retry-all-errors --retry-delay 10 --retry-max-time 600 --output "$part" "$url"; then"#;
const FETCH_DROPS_PART: &str = r#"rm -f "$part""#;

/// The lines of `script` that run, not the comments: trimmed, one to a line.
fn active(script: &str) -> String {
    let lines: Vec<&str> = script
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .collect();
    lines.join("\n")
}

/// Whether `lines`, from `active`, has `line` as a whole line: a check with `|| true` after it, or
/// commented out, is not that line.
fn has_line(lines: &str, line: &str) -> bool {
    lines.lines().any(|l| l == line)
}

/// Whether the first `first` in `text` comes before the first `second`: the first of each, so an
/// unchecked use that stands before the checked one is seen. Only for a `second` that is no
/// check of a file; a check is held by [`used_before_check`].
fn before(text: &str, first: &str, second: &str) -> bool {
    matches!((text.find(first), text.find(second)), (Some(a), Some(b)) if a < b)
}

/// Whether `lines`, from `active`, has the line `check` after the line `start` and no line between
/// the check that names one of `names`, whatever command it runs, but the lines `allowed`: the
/// file is not used before its check. The check is the first line EQUAL to `check`, so a copy of
/// it that `|| true` disarms, which names the file too, stands before it and is refused.
fn unused_before_check(
    lines: &str,
    start: &str,
    check: &str,
    names: &[&str],
    allowed: &[&str],
) -> bool {
    let all: Vec<&str> = lines.lines().collect();
    let (Some(from), Some(at)) = (
        all.iter().position(|l| *l == start),
        all.iter().position(|l| *l == check),
    ) else {
        return false;
    };
    from < at
        && !all[from..at]
            .iter()
            .skip(1)
            .any(|l| !allowed.contains(l) && names.iter().any(|name| l.contains(name)))
}

/// The commits the workflow text `workflow` runs the action `action` at.
fn pins_of(workflow: &str, action: &str) -> Vec<String> {
    let prefix = format!("uses: {action}@");
    let mut found = Vec::new();
    for line in workflow.lines() {
        let line = line.trim().trim_start_matches("- ");
        if let Some(pin) = line.strip_prefix(prefix.as_str()) {
            found.push(pin.split_whitespace().next().unwrap_or_default().to_owned());
        }
    }
    found
}

/// What is wrong with the pinned-download action `doc`: it is a composite action of five steps in
/// order (the pin, the restore, the fetch, the check, the save), its cache actions run at the
/// commit of `bench`'s (kernel-bench.yml), and the save runs only after the check, only when the
/// restore found nothing.
fn action_problems(doc: &Yaml, bench: &str) -> Vec<String> {
    let mut found = Vec::new();
    if text(&doc["runs"]["using"]) != "composite" {
        found.push("the pinned-download action is not a composite action".to_owned());
    }
    let all = steps(&doc["runs"]);
    let cache: Vec<&Yaml> = all.iter().filter(|s| uses(s, "actions/cache")).collect();
    let used: Vec<String> = cache.iter().map(|s| text(&s["uses"])).collect();
    let actions: Vec<&str> = used
        .iter()
        .map(|u| u.split('@').next().unwrap_or_default())
        .collect();
    if actions != ["actions/cache/restore", "actions/cache/save"] {
        found.push(format!(
            "the action keeps its cache with {actions:?}, not actions/cache/restore, then actions/cache/save"
        ));
    }
    for (step, used) in cache.iter().zip(&used) {
        let (action, commit) = used.split_once('@').unwrap_or((used.as_str(), ""));
        let benches = pins_of(bench, action);
        if benches.is_empty() || benches.iter().any(|c| c != commit) {
            found.push(format!(
                "the action runs {action} at another commit than kernel-bench.yml"
            ));
        }
        if text(&step["with"]["key"]) != ACTION_KEY {
            found.push(
                "the action keys its cache by something but the pin's name and sha256".to_owned(),
            );
        }
        if text(&step["with"]["path"]) != ACTION_FOLDER {
            found.push("the action caches more or less than the folder it fills".to_owned());
        }
    }
    let ids: Vec<String> = all.iter().map(|s| text(&s["id"])).collect();
    if ids != ACTION_ORDER {
        found.push(format!(
            "the action's steps are {ids:?}, not {ACTION_ORDER:?}: the file would be kept before it is checked"
        ));
    }
    if all.iter().any(|s| !s["continue-on-error"].is_badvalue()) {
        found.push("a step of the action may fail without stopping it".to_owned());
    }
    let step = |id: &str| {
        all.iter()
            .find(|s| text(&s["id"]) == id)
            .cloned()
            .unwrap_or(Yaml::BadValue)
    };
    let pin = active(&text(&step("pin")["run"]));
    if !has_line(&pin, PIN_SOURCED) || !has_line(&pin, PIN_CHECKED) {
        found.push(
            "the action does not read the pin from its file, and insist on a full sha256"
                .to_owned(),
        );
    }
    if !has_line(&active(&text(&step("fetch")["run"])), ACTION_FETCH) {
        found.push(
            "the action does not fetch with the script it is given, into the folder".to_owned(),
        );
    }
    if !has_line(&active(&text(&step("check")["run"])), ACTION_CHECK) {
        found.push(
            "the action does not check the sha256 of the file in the folder before it keeps it"
                .to_owned(),
        );
    }
    if text(&step("keep")["if"]) != ACTION_SAVE_IF {
        found.push(
            "the action can save after a failed step, or over an entry the cache gave".to_owned(),
        );
    }
    found
}

/// What a step's `if` may not hold if it runs gappa.sh, whitespace and case ignored: each makes the
/// step run after the fetch failed or the run was cancelled (`cancelled()` negated or not, and
/// `!success()`; a plain `success()` is the default and stays allowed).
const SKIPPING_CONDITIONS: [&str; 4] = ["always()", "failure()", "cancelled()", "!success()"];

/// What is wrong with how the workflow `doc` and the steps `all` of its job `gappa` use the action:
/// one step, before any container runs, with the pin of gappa.sh and a time limit; both containers
/// mount the folder it fills read-only; a change to the action runs the workflow and un-sets-aside
/// the Gappa problems; and the workflow can be run by hand, which fills main's cache.
fn gappa_job_problems(doc: &Yaml, all: &[Yaml]) -> Vec<String> {
    let mut found = Vec::new();
    let fetches: Vec<usize> = (0..all.len())
        .filter(|&i| text(&all[i]["uses"]) == ACTION_USE)
        .collect();
    let Some(&fetch) = fetches.first().filter(|_| fetches.len() == 1) else {
        found.push(format!(
            "{GAPPA_JOB} does not fetch Gappa's tarball with the pinned-download action, once"
        ));
        return found;
    };
    for (key, want) in GAPPA_WITH {
        if text(&all[fetch]["with"][key]) != want {
            found.push(format!(
                "{GAPPA_JOB} gives the action another {key} than gappa.sh's"
            ));
        }
    }
    if !all[fetch]["timeout-minutes"]
        .as_i64()
        .is_some_and(|m| (1..=GAPPA_FETCH_MINUTES).contains(&m))
    {
        found.push(format!("{GAPPA_JOB}'s fetch of the tarball has no time limit of {GAPPA_FETCH_MINUTES} minutes or less"));
    }
    // The step may not be skipped or allowed to fail: either brings back #1574's failure, a run
    // that goes on without the tarball and shows only trip's missed-violation line.
    for key in ["if", "continue-on-error"] {
        if !all[fetch][key].is_badvalue() {
            found.push(format!(
                "{GAPPA_JOB}'s fetch of the tarball has a `{key}`, so it can be skipped or fail without stopping the job"
            ));
        }
    }
    let runs: Vec<usize> = (0..all.len())
        .filter(|&i| text(&all[i]["run"]).contains(r#"gappa.sh" "#))
        .collect();
    if runs.len() != 2 {
        found.push(format!(
            "{GAPPA_JOB} runs gappa.sh in {} steps, not the planted run and the proving run",
            runs.len()
        ));
    }
    for &at in &runs {
        let run = text(&all[at]["run"]);
        if !run.contains(GAPPA_MOUNT) || !run.contains(GAPPA_ENV) {
            found.push(format!(
                "{GAPPA_JOB} runs gappa.sh in a container with no read-only cache folder"
            ));
        }
        if at < fetch {
            found.push(format!(
                "{GAPPA_JOB} runs gappa.sh before the tarball is on the runner"
            ));
        }
        // A step that runs after the fetch failed would run gappa.sh with no tarball on the runner.
        let condition: String = text(&all[at]["if"])
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_lowercase();
        if SKIPPING_CONDITIONS.iter().any(|f| condition.contains(f)) {
            found.push(format!(
                "{GAPPA_JOB} runs gappa.sh in a step that runs after a step failed"
            ));
        }
        if !all[at]["continue-on-error"].is_badvalue() {
            found.push(format!(
                "{GAPPA_JOB} runs gappa.sh in a step that may fail without stopping the job"
            ));
        }
    }
    let aside = all
        .iter()
        .find(|s| text(&s["id"]) == "base")
        .map(|s| text(&s["run"]))
        .unwrap_or_default();
    if !aside.contains(ACTION_DIR) {
        found.push(format!(
            "{GAPPA_JOB} sets a problem aside though the pinned-download action changed"
        ));
    }
    let on = &doc["on"];
    for event in ["pull_request", "push"] {
        let wanted = format!("{ACTION_DIR}/**");
        if !on[event]["paths"]
            .as_vec()
            .is_some_and(|p| p.iter().any(|p| text(p) == wanted))
        {
            found.push(format!(
                "a change to the action does not run the workflow on a {event}"
            ));
        }
    }
    if !keys(on).iter().any(|k| k == "workflow_dispatch") {
        found.push(
            "the workflow cannot be run by hand, which is how main's cache is filled".to_owned(),
        );
    }
    found
}

/// What is wrong with gappa.pin, `pin`: lines of NAME=value, and nothing a shell would run; the
/// version, a URL of https that names it, and a full sha256.
fn pin_problems(pin: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut set = Vec::new();
    for line in pin
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let Some((name, value)) = line.split_once('=') else {
            found.push(format!(
                "gappa.pin has a line that is not NAME=value: {line}"
            ));
            continue;
        };
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        {
            found.push(format!(
                "gappa.pin has a line that is not NAME=value: {line}"
            ));
        }
        if value.chars().any(|c| "`();|&<>\\\"' ".contains(c)) {
            found.push(format!(
                "gappa.pin has a value a shell would run or split: {line}"
            ));
        }
        set.push((name.to_owned(), value.to_owned()));
    }
    let value = |name: &str| set.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone());
    let names: Vec<&str> = set.iter().map(|(n, _)| n.as_str()).collect();
    if names != ["GAPPA_VERSION", "GAPPA_URL", "GAPPA_SHA256"] {
        found.push(format!(
            "gappa.pin sets {names:?}, not GAPPA_VERSION, GAPPA_URL and GAPPA_SHA256"
        ));
    }
    if !value("GAPPA_SHA256")
        .is_some_and(|v| v.len() == 64 && v.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')))
    {
        found.push("gappa.pin pins no full sha256".to_owned());
    }
    if !value("GAPPA_URL")
        .is_some_and(|v| v.starts_with("https://") && v.contains("$GAPPA_VERSION"))
    {
        found.push("gappa.pin pins no https URL that names the version".to_owned());
    }
    found
}

/// What is wrong with gappa.sh, `gappa`: it takes the pin from gappa.pin and has none of its own,
/// asks fetch-pinned.sh for the tarball, and checks the sha256, as a line of its own that runs,
/// after the fetch and before the first unpacking.
fn gappa_script_problems(gappa: &str) -> Vec<String> {
    let mut found = Vec::new();
    let lines = active(gappa);
    if !has_line(&lines, GAPPA_PIN_SOURCED) {
        found.push("gappa.sh does not take its pin from gappa.pin".to_owned());
    }
    if lines
        .lines()
        .any(|l| l.starts_with("GAPPA_SHA256=") || l.starts_with("GAPPA_URL="))
    {
        found.push("gappa.sh pins a URL or a sha256 of its own".to_owned());
    }
    if !has_line(&lines, GAPPA_CALL) {
        found.push("gappa.sh does not ask fetch-pinned.sh for the tarball, with the pin and the cache folder".to_owned());
    }
    // The first line that is the check, after the call, and no line between them that names the
    // file, whatever it runs: a disarmed copy of the check, an unpacking, a copy.
    if !unused_before_check(&lines, GAPPA_CALL, GAPPA_CHECK, &[GAPPA_FILE], &[]) {
        found.push(
            "gappa.sh unpacks the tarball without a check of its sha256 that runs after the fetch"
                .to_owned(),
        );
    }
    found
}

/// What is wrong with fetch-pinned.sh, `fetch`: one curl, which fails on an HTTP error status, asks
/// again and bounds its time, and a file is used from the cache, or kept in it, only after its
/// sha256 is checked, in lines that run.
fn fetch_script_problems(fetch: &str) -> Vec<String> {
    let mut found = Vec::new();
    let lines = active(fetch);
    let curls: Vec<&str> = lines.lines().filter(|l| l.contains("curl -")).collect();
    if curls.len() != 1 || !curls[0].contains(FETCH_CURL) {
        found.push(format!(
            "fetch-pinned.sh runs {} curl commands, not the one that fails on an HTTP error status",
            curls.len()
        ));
    }
    if !lines.contains("--retry 5 ") || !lines.contains("--retry-all-errors ") {
        found.push("fetch-pinned.sh does not ask again when the host fails".to_owned());
    }
    if !FETCH_FLAGS.iter().all(|flag| lines.contains(flag)) {
        found.push(
            "fetch-pinned.sh does not bound the time of one try and of all of them".to_owned(),
        );
    }
    if !has_line(&lines, FETCH_STOPS) {
        found.push("fetch-pinned.sh does not stop at a command that fails".to_owned());
    }
    // The cached file's check is the first line that is it, and no line before it names the file
    // but the one that tests that it exists; the same for the download's.
    if !has_line(&lines, FETCH_HELD)
        || !unused_before_check(
            &lines,
            FETCH_STOPS,
            FETCH_USES_CACHED,
            &["$kept", "${kept}"],
            &[FETCH_EXISTS],
        )
        || !before(&lines, FETCH_USES_CACHED, FETCH_TAKES_CACHED)
    {
        found.push("fetch-pinned.sh takes a cached file without checking its sha256".to_owned());
    }
    if !unused_before_check(
        &lines,
        FETCH_PART,
        FETCH_CHECKS_DOWNLOAD,
        &["$part", "${part}"],
        &[FETCH_ASKS_LINE, FETCH_DROPS_PART],
    ) || !before(&lines, FETCH_CHECKS_DOWNLOAD, FETCH_TAKES_DOWNLOAD)
        || !before(&lines, FETCH_TAKES_DOWNLOAD, FETCH_KEEPS)
    {
        found.push(
            "fetch-pinned.sh keeps a downloaded file in the cache without checking its sha256"
                .to_owned(),
        );
    }
    found
}

/// Whether a line of a script fetches by itself: any wget, or a curl given a flag, a quoted or
/// variable URL, or a URL (a package named curl in an install line is none of these).
fn downloads(line: &str) -> bool {
    line.contains("wget")
        || ["curl -", "curl \"", "curl $", "curl http"]
            .iter()
            .any(|p| line.contains(p))
}

/// What is wrong with the scripts `scripts` (name, text) of the certificates folder but
/// fetch-pinned.sh: none fetches by itself.
fn downloader_problems(scripts: &[(String, String)]) -> Vec<String> {
    let mut found = Vec::new();
    for (name, script) in scripts {
        for line in active(script).lines().filter(|l| downloads(l)) {
            found.push(format!(
                "{name} fetches by itself ({line}), which only fetch-pinned.sh does"
            ));
        }
    }
    found
}

/// `text` with `from` replaced by `to` once, which must apply.
fn planted(text: &str, from: &str, to: &str) -> String {
    let out = text.replacen(from, to, 1);
    assert_ne!(out, text, "the planted edit {from:?} applies");
    out
}

fn finds(workflow: &str, script: &str, what: &str) {
    let found = problems(workflow, script);
    assert!(found.iter().any(|p| p.contains(what)), "{what}: {found:#?}");
}

#[cfg_attr(
    target_family = "wasm",
    ignore = "reads the repository's files, which a WebAssembly test run cannot"
)]
#[test]
fn the_shards_restore_only_a_state_their_run_made_and_checked() {
    let workflow = read(WORKFLOW);
    let script = read(SCRIPT);
    let found = problems(&workflow, &script);
    assert!(found.is_empty(), "{found:#?}");

    // Planted: a state from another run or a cache.
    let download = "        if: steps.base.outputs.same != 'true'\n        with:\n          name: hol-light-states\n          path: ${{ runner.temp }}/states\n      #";
    finds(
        &planted(
            &workflow,
            download,
            "        if: steps.base.outputs.same != 'true'\n        with:\n          name: hol-light-states\n          path: ${{ runner.temp }}/states\n          run-id: 1\n          github-token: ${{ github.token }}\n      #",
        ),
        &script,
        "fptaylor-shards downloads with [\"run-id\", \"github-token\"]: from another run or repository",
    );
    finds(
        &planted(
            &workflow,
            "      - uses: actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333 # v8.0.2\n        if: steps.base.outputs.same != 'true'\n        with:\n          name: hol-light-states\n          path: ${{ runner.temp }}/states\n",
            "      - uses: actions/cache@0057852bfaa89a56745cba8c7296529d2fc39830 # v4.3.0\n        with:\n          key: hol-light-states\n          path: ${{ runner.temp }}/states\n",
        ),
        &script,
        "fptaylor-shards uses a cache",
    );
    finds(
        &planted(
            &workflow,
            "    needs: [fptaylor-problems, fptaylor-certificates, hol-light-states]\n    if: ${{ !cancelled() && needs.fptaylor-problems.result == 'success' && needs.fptaylor-problems.outputs.sharded != ''",
            "    needs: [fptaylor-problems, fptaylor-certificates]\n    if: ${{ !cancelled() && needs.fptaylor-problems.result == 'success' && needs.fptaylor-problems.outputs.sharded != ''",
        ),
        &script,
        "fptaylor-shards restores a state without needing hol-light-states",
    );
    finds(
        &planted(
            &workflow,
            "          path: ${{ runner.temp }}/states\n          retention-days: 1\n",
            "          path: ${{ runner.temp }}/states\n          retention-days: 30\n",
        ),
        &script,
        "hol-light-states is kept longer than a day",
    );
    finds(
        &planted(
            &workflow,
            "      sha256: ${{ steps.save.outputs.sha256 }}",
            "      sha256: ${{ steps.other.outputs.sha256 }}",
        ),
        &script,
        "hol-light-states gives no sha256",
    );

    // Planted: the digest check skipped, in the workflow or in the script.
    finds(
        &planted(
            &workflow,
            "-e FPTAYLOR_SHARD -e FPTAYLOR_CERTIFICATES=/certificates -e FPTAYLOR_STATE=/state \\\n            -e FPTAYLOR_STATE_SHA256 ",
            "-e FPTAYLOR_SHARD -e FPTAYLOR_CERTIFICATES=/certificates -e FPTAYLOR_STATE=/state \\\n            ",
        ),
        &script,
        "fptaylor-shards skips the digest check",
    );
    finds(
        &planted(
            &workflow,
            "FPTAYLOR_STATE_SHA256: ${{ fromJSON(needs.hol-light-states.outputs.sha256 || '{}')[matrix.problem] }}",
            "FPTAYLOR_STATE_SHA256: ${{ matrix.sha256 }}",
        ),
        &script,
        "fptaylor-shards's FPTAYLOR_STATE_SHA256 is not hol-light-states's output",
    );
    finds(
        &workflow,
        &planted(&script, DIGEST_COMPARED, r#"[ -n "$digest" ] ||"#),
        "skips the digest check before",
    );
    finds(
        &workflow,
        &planted(
            &script,
            SHA256_REQUIRED,
            r"[[ $state_sha256 =~ ^[0-9a-f]*$ ]]",
        ),
        "without a full sha256",
    );
    // The comparison moved after the unpacking.
    let after = planted(&script, DIGEST_COMPARED, "true ||");
    let after = planted(
        &after,
        "  for want in ",
        &format!("  {DIGEST_COMPARED} exit 1\n  for want in "),
    );
    finds(&workflow, &after, "skips the digest check before");
}

#[cfg_attr(
    target_family = "wasm",
    ignore = "reads the repository's files, which a WebAssembly test run cannot"
)]
#[test]
fn a_shard_never_starts_without_its_state() {
    let workflow = read(WORKFLOW);
    let script = read(SCRIPT);
    let found = problems(&workflow, &script);
    assert!(found.is_empty(), "{found:#?}");

    // Planted: a shard that can start without the state (run 44012975257: the states job passed
    // with no state, and every shard then failed to find the artifact).
    finds(
        &planted(
            &workflow,
            "needs.fptaylor-problems.outputs.sharded != '' && needs.hol-light-states.result == 'success' }}",
            "needs.fptaylor-problems.outputs.sharded != '' }}",
        ),
        &script,
        "fptaylor-shards can start without the state",
    );
    finds(
        &planted(
            &workflow,
            "          set -o pipefail\n          mkdir -m 777 \"$RUNNER_TEMP/states\"\n",
            "          mkdir -m 777 \"$RUNNER_TEMP/states\"\n",
        ),
        &script,
        "hol-light-states can pass without a state",
    );
    finds(
        &planted(
            &workflow,
            LOADED.missing,
            r#"echo "$problem: no saved state""#,
        ),
        &script,
        "hol-light-states can pass without a state",
    );
}

/// The second state, which holds a cut term's Taylor theorems, is made by this run from the
/// first, handed on within the run only, and checked before a shard of pieces restores it.
#[cfg_attr(
    target_family = "wasm",
    ignore = "reads the repository's files, which a WebAssembly test run cannot"
)]
#[test]
fn the_second_state_is_made_and_handed_on_within_its_run_only() {
    let workflow = read(WORKFLOW);
    let script = read(SCRIPT);
    let found = problems(&workflow, &script);
    assert!(found.is_empty(), "{found:#?}");

    // Planted: a second state from another run, or the first state in its place.
    let download = "          name: hol-light-cut-states\n          path: ${{ runner.temp }}/cut-states\n      #";
    finds(
        &planted(
            &workflow,
            download,
            "          name: hol-light-cut-states\n          path: ${{ runner.temp }}/cut-states\n          run-id: 1\n      #",
        ),
        &script,
        "fptaylor-pieces downloads with [\"run-id\"]: from another run or repository",
    );
    finds(
        &planted(
            &workflow,
            download,
            "          name: hol-light-states\n          path: ${{ runner.temp }}/cut-states\n      #",
        ),
        &script,
        "fptaylor-pieces downloads hol-light-states, a state it does not restore",
    );
    finds(
        &planted(
            &workflow,
            "    needs: [fptaylor-problems, fptaylor-certificates, hol-light-cut-states]",
            "    needs: [fptaylor-problems, fptaylor-certificates, hol-light-states]",
        ),
        &script,
        "fptaylor-pieces restores a state without needing hol-light-cut-states",
    );
    finds(
        &planted(
            &workflow,
            " && needs.hol-light-cut-states.result == 'success' }}",
            " }}",
        ),
        &script,
        "fptaylor-pieces can start without the state",
    );
    finds(
        &planted(
            &workflow,
            "          path: ${{ runner.temp }}/cut-states\n          retention-days: 1\n",
            "          path: ${{ runner.temp }}/cut-states\n          retention-days: 30\n",
        ),
        &script,
        "hol-light-cut-states is kept longer than a day",
    );

    // Planted: the second state's digest from somewhere other than its saving job's output, or
    // the first state's, for the job that makes the second.
    finds(
        &planted(
            &workflow,
            "FPTAYLOR_STATE_SHA256: ${{ fromJSON(needs.hol-light-cut-states.outputs.sha256 || '{}')[matrix.problem] }}",
            "FPTAYLOR_STATE_SHA256: ${{ fromJSON(needs.hol-light-states.outputs.sha256 || '{}')[matrix.problem] }}",
        ),
        &script,
        "fptaylor-pieces's FPTAYLOR_STATE_SHA256 is not hol-light-cut-states's output",
    );
    finds(
        &planted(
            &workflow,
            "          FPTAYLOR_STATE_SHA256: ${{ needs.hol-light-states.outputs.sha256 }}",
            "          FPTAYLOR_STATE_SHA256: ${{ vars.HOL_LIGHT_STATE_SHA256 }}",
        ),
        &script,
        "hol-light-cut-states's FPTAYLOR_STATE_SHA256 is not hol-light-states's output",
    );
    finds(
        &planted(
            &workflow,
            "-e FPTAYLOR_CUT_STATE_OUT=/cut-state -e FPTAYLOR_CERTIFICATES=/certificates -e FPTAYLOR_STATE=/state \\\n                -e FPTAYLOR_STATE_SHA256 ",
            "-e FPTAYLOR_CUT_STATE_OUT=/cut-state -e FPTAYLOR_CERTIFICATES=/certificates -e FPTAYLOR_STATE=/state \\\n                ",
        ),
        &script,
        "hol-light-cut-states skips the digest check",
    );
}

/// The job that saves the second state cannot pass without one for every problem it kept, and
/// fptaylor.sh saves one only from a run that built each cut term's theorems and proved nothing.
#[cfg_attr(
    target_family = "wasm",
    ignore = "reads the repository's files, which a WebAssembly test run cannot"
)]
#[test]
fn a_shard_of_pieces_never_starts_without_its_state() {
    let workflow = read(WORKFLOW);
    let script = read(SCRIPT);
    let found = problems(&workflow, &script);
    assert!(found.is_empty(), "{found:#?}");

    // Planted: a saving job that can pass with no second state, so that the shards of pieces
    // would start without one.
    finds(
        &planted(
            &workflow,
            "          set -o pipefail\n          mkdir -m 777 \"$RUNNER_TEMP/cut-states\"\n",
            "          mkdir -m 777 \"$RUNNER_TEMP/cut-states\"\n",
        ),
        &script,
        "hol-light-cut-states can pass without a state",
    );
    finds(
        &planted(
            &workflow,
            CUT.missing,
            r#"echo "$problem: no saved cut state""#,
        ),
        &script,
        "hol-light-cut-states can pass without a state",
    );

    // Planted: a second state saved by a run that proved a term, or built no theorems.
    finds(
        &workflow,
        &planted(&script, CUT_PROVED_NOTHING, "true ||"),
        "can save a cut state",
    );
    finds(
        &workflow,
        &planted(&script, CUT_BUILT, r#"[ -n "$built" ] ||"#),
        "can save a cut state",
    );
}

/// The run that saves a second state knows the HOL Light it restored by its output, never by
/// `dmtcp_restart`'s process, and shows what HOL Light and DMTCP last said when it gives up.
#[cfg_attr(
    target_family = "wasm",
    ignore = "reads the repository's files, which a WebAssembly test run cannot"
)]
#[test]
fn a_restored_hol_light_is_known_by_its_output_alone() {
    let workflow = read(WORKFLOW);
    let script = read(SCRIPT);
    let found = problems(&workflow, &script);
    assert!(found.is_empty(), "{found:#?}");

    // Planted: the restart as run 44076902825 had it, its output in a file and `dmtcp_restart`'s
    // process watched. In a container that process ends at once, HOL Light restored and running
    // in another, and the saving run gave up after five seconds.
    let piped = "\"$work/hol.dmtcp\") <\"$work/input\" 2>&1 |\n    tee \"$work/hol.log\" | grep --line-buffered -v '^val \\|^- : ' &\n";
    finds(
        &workflow,
        &planted(
            &script,
            piped,
            "\"$work/hol.dmtcp\") \\\n    <\"$work/input\" >\"$work/hol.log\" 2>&1 &\n",
        ),
        "takes dmtcp_restart's process for HOL Light's",
    );
    // Planted: the output still read by `tee`, but `$!` again `dmtcp_restart`'s; and HOL Light
    // looked for by name instead of held by its output.
    finds(
        &workflow,
        &planted(
            &script,
            piped,
            "\"$work/hol.dmtcp\") <\"$work/input\" > >(tee \"$work/hol.log\" | grep --line-buffered -v '^val \\|^- : ') 2>&1 &\n",
        ),
        "does not hold the HOL Light it restores to save again by its output",
    );
    finds(
        &workflow,
        &planted(
            &script,
            "'^val \\|^- : ' &\n  hol_ends=$!\n  exec 3>\"$work/input\"\n  cat \"$session\" >&3\n",
            "'^val \\|^- : ' &\n  hol_ends=$(pgrep -n ocaml-hol)\n  exec 3>\"$work/input\"\n  cat \"$session\" >&3\n",
        ),
        "does not hold the HOL Light it restores to save again by its output",
    );

    // Planted: a saving run that gives up and shows nothing of HOL Light or DMTCP, as that run did.
    let silent = "can give up without showing the end of HOL Light's output and of DMTCP's log";
    finds(
        &workflow,
        &planted(
            &script,
            STOPS[1],
            r#"kill -0 "$hol_ends" 2>/dev/null || { echo "HOL Light stopped before the cut terms were built"; exit 1; }"#,
        ),
        silent,
    );
    finds(&workflow, &planted(&script, STOP_SHOWS, "true;"), silent);
    finds(
        &workflow,
        &planted(
            &script,
            "--coord-logfile \"$work/coordinator.log\" \\\n    ",
            "",
        ),
        silent,
    );
}

/// Every shard is one job of the run, so nothing one shard assumes goes unchecked in it: each
/// piece of a cut term is in exactly one shard of the committed problem, and the workflow runs
/// every shard, of pieces or of whole terms, whenever it runs any.
#[cfg_attr(
    target_family = "wasm",
    ignore = "reads the repository's files, which a WebAssembly test run cannot"
)]
#[test]
fn every_piece_is_checked_in_exactly_one_job_of_the_same_run() {
    let workflow = read(WORKFLOW);
    let script = read(SCRIPT);
    let found = problems(&workflow, &script);
    assert!(found.is_empty(), "{found:#?}");

    // The committed problems: line_cone's term 38 in 64 pieces, each in one shard.
    let mut pieces = 0;
    for entry in std::fs::read_dir(root().join(PROBLEMS)).unwrap() {
        let file = entry.unwrap().file_name().into_string().unwrap();
        if file.starts_with("fptaylor-")
            && Path::new(&file)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("fpt"))
        {
            let (found, count) = pieces_problems(&file, &read(&format!("{PROBLEMS}/{file}")));
            assert!(found.is_empty(), "{found:#?}");
            pieces += count;
        }
    }
    assert_eq!(pieces, 64, "the pieces of the cut terms");

    // Planted, in line_cone's problem: a piece in no job, in two, and beside whole terms.
    let file = "fptaylor-line-cone.fpt";
    let fpt = read(&format!("{PROBLEMS}/{file}"));
    let finds_in = |fpt: &str, what: &str| {
        let (found, _) = pieces_problems(file, fpt);
        assert!(found.iter().any(|p| p.contains(what)), "{what}: {found:#?}");
    };
    finds_in(
        &planted(&fpt, "\n// hol-light-shard 65: 38.5\n", "\n"),
        "piece 38.5 is in 0 jobs",
    );
    finds_in(
        &planted(&fpt, ": 38.5\n", ": 38.5 38.7\n"),
        "piece 38.7 is in 2 jobs",
    );
    finds_in(
        &planted(&fpt, ": 38.5\n", ": 37 38.5\n"),
        "has pieces and whole terms",
    );
    finds_in(
        &planted(&fpt, ": 38.5\n", ": 38.5 38.65\n"),
        "names 38.65, no piece of a cut term",
    );

    // Planted, in the workflow: a shard of pieces sent to no job, a job that runs only some of
    // its shards or only on some events, and one that can fail or skip its check and pass.
    finds(
        &planted(
            &workflow,
            "select(.pieces == true)",
            "select(.pieces == true and .shard < 100)",
        ),
        &script,
        "fptaylor-problems does not send every shard to exactly one job",
    );
    finds(
        &planted(
            &workflow,
            "{ echo \"a shard is in neither list\"; exit 1; }",
            "echo \"a shard is in neither list\"",
        ),
        &script,
        "fptaylor-problems does not send every shard to exactly one job",
    );
    finds(
        &planted(
            &workflow,
            "matrix: ${{ fromJSON(needs.fptaylor-problems.outputs.pieces) }}",
            "matrix: ${{ fromJSON(needs.fptaylor-problems.outputs.shards) }}",
        ),
        &script,
        "fptaylor-pieces does not run every shard of its list",
    );
    finds(
        &planted(
            &workflow,
            "needs.fptaylor-problems.outputs.cut != '' && needs.hol-light-cut-states.result == 'success' }}",
            "needs.fptaylor-problems.outputs.cut != '' && github.event_name == 'workflow_dispatch' && needs.hol-light-cut-states.result == 'success' }}",
        ),
        &script,
        "fptaylor-pieces runs on fewer events",
    );
    finds(
        &planted(
            &workflow,
            "  fptaylor-pieces:\n",
            "  fptaylor-pieces:\n    continue-on-error: true\n",
        ),
        &script,
        "fptaylor-pieces can fail without failing the run",
    );
    finds(
        &planted(
            &workflow,
            "      - name: Check this shard's pieces of the certificate\n        if: steps.base.outputs.same != 'true'\n",
            "      - name: Check this shard's pieces of the certificate\n        if: steps.base.outputs.same != 'true' && matrix.shard < 100\n",
        ),
        &script,
        "fptaylor-pieces can skip its check",
    );
}

fn load(text: &str) -> Yaml {
    YamlLoader::load_from_str(text).unwrap().remove(0)
}

/// Asserts that one of `found` says `what`.
fn says(found: &[String], what: &str) {
    assert!(found.iter().any(|p| p.contains(what)), "{what}: {found:#?}");
}

/// The shell scripts of the certificates folder but fetch-pinned.sh, as (name, text).
fn certificate_scripts() -> Vec<(String, String)> {
    let mut scripts = Vec::new();
    for entry in std::fs::read_dir(root().join(CERTIFICATES)).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        let script = Path::new(&name)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("sh"));
        if script && name != "fetch-pinned.sh" {
            scripts.push((name.clone(), read(&format!("{CERTIFICATES}/{name}"))));
        }
    }
    scripts.sort();
    scripts
}

/// `action` with its save step before its check step.
fn kept_before_checked(action: &str) -> String {
    let check = "    # Whatever the cache restored";
    let keep = "    # An entry under a key cannot be replaced";
    let (head, rest) = action.split_once(check).unwrap();
    let (checking, saving) = rest.split_once(keep).unwrap();
    format!("{head}{keep}{saving}{check}{checking}")
}

/// `workflow` with the planted run of the job `gappa` before the step that fetches the tarball.
fn fetched_after_the_containers(workflow: &str) -> String {
    let fetch = "      # Gappa's release tarball, pinned in";
    let trip = "      # The trip binary builds outside the checkout";
    let after = "      # After the planted run, which needs";
    let (head, rest) = workflow.split_once(fetch).unwrap();
    let (fetching, rest) = rest.split_once(trip).unwrap();
    let (running, tail) = rest.split_once(after).unwrap();
    format!("{head}{trip}{running}{fetch}{fetching}{after}{tail}")
}

#[cfg_attr(
    target_family = "wasm",
    ignore = "reads the repository's files, which a WebAssembly test run cannot"
)]
#[test]
fn the_pinned_download_action_keeps_a_file_only_after_it_checked_its_sha256() {
    let action = read(ACTION);
    let bench = read(BENCH_WORKFLOW);
    let found = action_problems(&load(&action), &bench);
    assert!(found.is_empty(), "{found:#?}");

    // Planted in the action: a cache that is not restored then saved, keyed by anything but the
    // pin's name and sha256, holding more than the folder it fills; a save that can follow a
    // failed step or run over an entry; no check of the folder's file, a check that cannot fail;
    // a pin read without insisting on a full sha256; a step allowed to fail; a save before the
    // check; a cache action at another commit than kernel-bench.yml's.
    let check = r#"echo "$SHA256  $FOLDER/$SHA256" | sha256sum --check -"#;
    for (from, to, said) in [
        (
            "actions/cache/restore@",
            "actions/cache@",
            "not actions/cache/restore, then",
        ),
        (
            "key: pinned-download-${{ inputs.name }}-${{ steps.pin.outputs.sha256 }}",
            "key: pinned-download",
            "keys its cache by something but",
        ),
        (
            "path: ${{ inputs.folder }}",
            "path: ${{ runner.temp }}",
            "caches more or less than",
        ),
        (
            "if: steps.cache.outputs.cache-hit != 'true'",
            "if: always()",
            "can save after a failed step",
        ),
        (
            check,
            format!("{check} || true").as_str(),
            "does not check the sha256 of the file",
        ),
        (check, "true", "does not check the sha256 of the file"),
        ("^[0-9a-f]{64}$", "^[0-9a-f]+$", "insist on a full sha256"),
        (
            "name: The file in the folder is the pinned one\n",
            "name: The file in the folder is the pinned one\n      continue-on-error: true\n",
            "may fail without stopping it",
        ),
        (
            "        . \"$PIN\"\n",
            "",
            "does not read the pin from its file",
        ),
        (
            "bash \"$FETCH\"",
            "echo \"$FETCH\"",
            "does not fetch with the script it is given",
        ),
    ] {
        let found = action_problems(&load(&planted(&action, from, to)), &bench);
        says(&found, said);
    }
    let found = action_problems(&load(&kept_before_checked(&action)), &bench);
    says(&found, "the file would be kept before it is checked");
    let commit = pins_of(&bench, "actions/cache/save").remove(0);
    let found = action_problems(&load(&action), &bench.replace(&commit, &"0".repeat(40)));
    says(&found, "at another commit than kernel-bench.yml");
}

#[cfg_attr(
    target_family = "wasm",
    ignore = "reads the repository's files, which a WebAssembly test run cannot"
)]
#[test]
fn the_gappa_job_puts_the_tarball_on_the_runner_before_any_container_runs() {
    let workflow = read(WORKFLOW);
    let judged = |workflow: &str| {
        let doc = load(workflow);
        gappa_job_problems(&doc, &steps(&doc["jobs"][GAPPA_JOB]))
    };
    let found = judged(&workflow);
    assert!(found.is_empty(), "{found:#?}");

    // Planted in the workflow: another action, no time limit on the step, another pin or folder
    // than gappa.sh's, a container that mounts the folder writable or not at all, a problem set
    // aside though the action changed, a change to the action that runs nothing, no run by hand.
    let trigger = "      - \".github/actions/pinned-download/**\"\n";
    let aside = "kernel-certificates.yml .github/actions/pinned-download; then";
    let fetching = "        timeout-minutes: 15\n        uses: ./.github/actions/pinned-download\n";
    let proving =
        "      - name: Prove the filter bounds\n        if: steps.base.outputs.none != 'true'\n";
    let tripping = "      - name: A filter bound halved fails Gappa's proof and Rocq's check\n";
    for (from, to, said) in [
        (
            "uses: ./.github/actions/pinned-download",
            "uses: ./.github/actions/other",
            "does not fetch Gappa's tarball with the pinned-download action",
        ),
        (
            "        timeout-minutes: 15\n        uses: ./.github/actions/pinned-download\n",
            "        uses: ./.github/actions/pinned-download\n",
            "has no time limit",
        ),
        (
            "pin: ${{ env.SCRIPTS }}/gappa.pin",
            "pin: ${{ env.SCRIPTS }}/other.pin",
            "another pin than gappa.sh's",
        ),
        (
            "folder: ${{ runner.temp }}/gappa-cache",
            "folder: ${{ runner.temp }}/other",
            "another folder than gappa.sh's",
        ),
        (
            "-v \"$RUNNER_TEMP/gappa-cache:/gappa-cache:ro\"",
            "-v \"$RUNNER_TEMP/gappa-cache:/gappa-cache\"",
            "no read-only cache folder",
        ),
        (
            "-e GAPPA_CACHE=/gappa-cache -w /work",
            "-w /work",
            "no read-only cache folder",
        ),
        (
            aside,
            "kernel-certificates.yml; then",
            "though the pinned-download action changed",
        ),
        (trigger, "", "does not run the workflow on a pull_request"),
        ("  workflow_dispatch:\n", "", "cannot be run by hand"),
        // The step that fetches may not be skipped or allowed to fail, and the steps that run
        // gappa.sh may not run after it failed (#1574 came back through any of these).
        (
            fetching,
            "        timeout-minutes: 15\n        continue-on-error: true\n        uses: ./.github/actions/pinned-download\n",
            "has a `continue-on-error`",
        ),
        (
            fetching,
            "        timeout-minutes: 15\n        if: false\n        uses: ./.github/actions/pinned-download\n",
            "has a `if`",
        ),
        (
            fetching,
            "        timeout-minutes: 15\n        if: ${{ env.BASE == '' }}\n        uses: ./.github/actions/pinned-download\n",
            "has a `if`",
        ),
        (
            proving,
            "      - name: Prove the filter bounds\n        if: always() && steps.base.outputs.none != 'true'\n",
            "runs gappa.sh in a step that runs after a step failed",
        ),
        (
            proving,
            "      - name: Prove the filter bounds\n        if: ${{ Failure() }}\n",
            "runs gappa.sh in a step that runs after a step failed",
        ),
        (
            proving,
            "      - name: Prove the filter bounds\n        if: ${{ ! cancelled() && steps.base.outputs.none != 'true' }}\n",
            "runs gappa.sh in a step that runs after a step failed",
        ),
        (
            proving,
            "      - name: Prove the filter bounds\n        if: ${{ !success() }}\n",
            "runs gappa.sh in a step that runs after a step failed",
        ),
        (
            proving,
            "      - name: Prove the filter bounds\n        if: ${{ ! Success() && steps.base.outputs.none != 'true' }}\n",
            "runs gappa.sh in a step that runs after a step failed",
        ),
        (
            proving,
            "      - name: Prove the filter bounds\n        if: cancelled()\n",
            "runs gappa.sh in a step that runs after a step failed",
        ),
        (
            tripping,
            "      - name: A filter bound halved fails Gappa's proof and Rocq's check\n        if: always()\n",
            "runs gappa.sh in a step that runs after a step failed",
        ),
        (
            tripping,
            "      - name: A filter bound halved fails Gappa's proof and Rocq's check\n        continue-on-error: true\n",
            "runs gappa.sh in a step that may fail without stopping the job",
        ),
        (
            proving,
            "      - name: Prove the filter bounds\n        continue-on-error: true\n        if: steps.base.outputs.none != 'true'\n",
            "runs gappa.sh in a step that may fail without stopping the job",
        ),
    ] {
        says(&judged(&planted(&workflow, from, to)), said);
    }
    // A plain `success()` is what a step without an `if` has: allowed.
    let found = judged(&planted(
        &workflow,
        proving,
        "      - name: Prove the filter bounds\n        if: success() && steps.base.outputs.none != 'true'\n",
    ));
    assert!(found.is_empty(), "{found:#?}");
    says(&judged(&workflow.replace(trigger, "")), "on a push");
    says(
        &judged(&fetched_after_the_containers(&workflow)),
        "before the tarball is on the runner",
    );

    // No job of the workflow uses a cache of its own, the job `gappa` included: the one cache is
    // the action's.
    let own = "      - uses: actions/cache@0057852bfaa89a56745cba8c7296529d2fc39830 # v4.3.0\n        with:\n          key: gappa\n          path: ${{ runner.temp }}/gappa-cache\n      - name: Gappa's pinned tarball\n";
    let planted_cache = planted(&workflow, "      - name: Gappa's pinned tarball\n", own);
    finds(&planted_cache, &read(SCRIPT), "gappa uses a cache");

    // Nor does a job use a cache through another local action that wraps one, however deep, or
    // one that cannot be read; the pinned-download action's own cache is the one allowed.
    let cache = "    - uses: actions/cache/save@55cc8345863c7cc4c66a329aec7e433d2d1c52a9 # v6.1.0\n      with:\n        key: k\n        path: p\n";
    let run = "    - shell: bash\n      run: echo hello\n";
    let action = |steps: &str| format!("name: wrap\nruns:\n  using: composite\n  steps:\n{steps}");
    let using = |dir: &str| format!("    - uses: ./{dir}\n");
    let wrapped = planted(
        &workflow,
        "      - name: Gappa's pinned tarball\n",
        "      - uses: ./.github/actions/wrap\n      - name: Gappa's pinned tarball\n",
    );
    let judged_with = |wrap: Option<String>, inner: Option<String>| {
        problems_with(&wrapped, &read(SCRIPT), &|dir| match dir {
            ".github/actions/wrap" => wrap.clone(),
            ".github/actions/inner" => inner.clone(),
            _ => std::fs::read_to_string(root().join(dir).join("action.yml")).ok(),
        })
    };
    let wraps = "gappa uses a local action (.github/actions/wrap) that uses a cache";
    says(&judged_with(Some(action(cache)), None), wraps);
    says(
        &judged_with(
            Some(action(&format!("{run}{}", using(".github/actions/inner")))),
            Some(action(&format!("{run}{cache}"))),
        ),
        wraps,
    );
    says(&judged_with(None, None), "or cannot be read");
    says(
        &judged_with(Some("runs: [".to_owned()), None),
        "or cannot be read",
    );
    for (wrap, inner) in [
        (action(run), None),
        (action(&format!("{run}{}", using(ACTION_DIR))), None),
        (
            action(&format!("{run}{}/", using(ACTION_DIR).trim_end())),
            None,
        ),
        (
            action(&format!("{run}{}", using(".github/actions/wrap"))),
            None,
        ),
        (
            action(&format!("{run}{}", using(".github/actions/inner"))),
            Some(action(&format!("{run}{}", using(".github/actions/wrap")))),
        ),
    ] {
        let found = judged_with(Some(wrap), inner);
        assert!(found.is_empty(), "{found:#?}");
    }
}

#[cfg_attr(
    target_family = "wasm",
    ignore = "reads the repository's files, which a WebAssembly test run cannot"
)]
#[test]
fn the_pin_is_one_file_that_gappa_sh_and_the_action_both_read() {
    let (pin, gappa) = (read(GAPPA_PIN), read(GAPPA_SCRIPT));
    let found = pin_problems(&pin);
    assert!(found.is_empty(), "{found:#?}");
    let found = gappa_script_problems(&gappa);
    assert!(found.is_empty(), "{found:#?}");

    // Planted in gappa.pin: a sha256 that is not 64 digits of 0-9a-f, a URL that is not https, a
    // line that is not an assignment, a value that runs a command.
    for (from, to, said) in [
        ("GAPPA_SHA256=", "GAPPA_SHA256=0", "pins no full sha256"),
        ("GAPPA_URL=https://", "GAPPA_URL=http://", "no https URL"),
        (
            "GAPPA_VERSION=",
            "echo hello\nGAPPA_VERSION=",
            "not NAME=value",
        ),
        (
            "GAPPA_VERSION=",
            "GAPPA_VERSION=$(id)#",
            "a shell would run or split",
        ),
    ] {
        says(&pin_problems(&planted(&pin, from, to)), said);
    }

    // Planted in gappa.sh: a check that `|| true` or a comment disarms, an unpacking before the
    // check, a fetch with no cache folder or no pin, a pin of its own.
    let unchecked = "unpacks the tarball without a check";
    let unpack = r#"tar xzf "$work/gappa.tar.gz" -C "$work""#;
    for (from, to, said) in [
        (
            GAPPA_CHECK,
            format!("{GAPPA_CHECK} || true").as_str(),
            unchecked,
        ),
        (GAPPA_CHECK, format!("# {GAPPA_CHECK}").as_str(), unchecked),
        (
            GAPPA_CHECK,
            format!("{unpack}\n{GAPPA_CHECK}").as_str(),
            unchecked,
        ),
        // A disarmed copy of the check, then an unpacking, before the real check line.
        (
            GAPPA_CHECK,
            format!("{GAPPA_CHECK} || true\n{unpack}\n{GAPPA_CHECK}").as_str(),
            unchecked,
        ),
        // Another command that unpacks, or copies, right after the fetch.
        (
            GAPPA_CALL,
            format!("{GAPPA_CALL}\ntar xf \"$work/gappa.tar.gz\" -C \"$work\"").as_str(),
            unchecked,
        ),
        (
            GAPPA_CALL,
            format!("{GAPPA_CALL}\ncp \"$work/gappa.tar.gz\" /tmp/g; true").as_str(),
            unchecked,
        ),
        // A check that stands before the fetch is no check of what the fetch gave.
        (
            GAPPA_CALL,
            format!("{GAPPA_CHECK}\n{GAPPA_CALL}").as_str(),
            unchecked,
        ),
        (
            "\"${GAPPA_CACHE:-}\"",
            "\"\"",
            "does not ask fetch-pinned.sh",
        ),
        (
            GAPPA_PIN_SOURCED,
            "true",
            "does not take its pin from gappa.pin",
        ),
        (
            GAPPA_PIN_SOURCED,
            format!("{GAPPA_PIN_SOURCED}\nGAPPA_SHA256={}", "0".repeat(64)).as_str(),
            "pins a URL or a sha256 of its own",
        ),
    ] {
        says(&gappa_script_problems(&planted(&gappa, from, to)), said);
    }
}

#[cfg_attr(
    target_family = "wasm",
    ignore = "reads the repository's files, which a WebAssembly test run cannot"
)]
#[test]
fn fetch_pinned_fails_on_a_bad_answer_in_bounded_time_and_trusts_no_file_unchecked() {
    let fetch = read(FETCH_SCRIPT);
    let found = fetch_script_problems(&fetch);
    assert!(found.is_empty(), "{found:#?}");

    // Planted in fetch-pinned.sh: a curl that takes an error page, a second plain curl beside it,
    // no retries or no bound on one try or on all of them; a cached file used before its sha256 is
    // checked, or with the check disarmed; a download kept in the cache before its check.
    let cached = r#"if held "$kept"; then"#;
    let checked = "takes a cached file without checking";
    for (from, to, said) in [
        (
            "curl --fail ",
            "curl ",
            "not the one that fails on an HTTP error status",
        ),
        (
            "part=\"$out.part\"\n",
            "part=\"$out.part\"\ncurl -sSL -o \"$part\" \"$url\"\n",
            "runs 2 curl commands",
        ),
        (
            "--retry-all-errors ",
            "",
            "does not ask again when the host fails",
        ),
        ("--retry 5 ", "", "does not ask again when the host fails"),
        ("--retry-max-time 600 ", "", "does not bound the time"),
        ("--max-time 120 ", "", "does not bound the time"),
        ("--connect-timeout 30 ", "", "does not bound the time"),
        (
            "set -euo pipefail\n",
            "set -uo pipefail\n",
            "does not stop at a command that fails",
        ),
        (cached, "if held \"$kept\" || true; then", checked),
        (
            cached,
            format!("cp \"$kept\" \"$out\"; exit 0\n    {cached}").as_str(),
            checked,
        ),
        (
            r#"if ! held "$part"; then"#,
            "cp \"$out\" \"$kept.part\"\nif ! held \"$part\"; then",
            "keeps a downloaded file in the cache without checking",
        ),
        // Any other use of a file before its check, whatever command it is: a cached file read
        // into the output above the check, as `cat` or by a name written another way; the
        // downloaded file moved or read above its check.
        (
            cached,
            format!("cat \"$kept\" > \"$out\"; exit 0\n    {cached}").as_str(),
            checked,
        ),
        (
            cached,
            format!("cat ${{kept}} > \"$out\"; exit 0\n    {cached}").as_str(),
            checked,
        ),
        (
            cached,
            format!("cat $kept > \"$out\"; exit 0\n    {cached}").as_str(),
            checked,
        ),
        (
            "if ! held \"$part\"; then",
            "cat \"$part\" > \"$out\"; exit 0\nif ! held \"$part\"; then",
            "keeps a downloaded file in the cache without checking",
        ),
        (
            "if ! held \"$part\"; then",
            "cp ${part} \"$out\"\nif ! held \"$part\"; then",
            "keeps a downloaded file in the cache without checking",
        ),
        (
            "if ! held \"$part\"; then",
            "cp $part \"$out\"\nif ! held \"$part\"; then",
            "keeps a downloaded file in the cache without checking",
        ),
    ] {
        says(&fetch_script_problems(&planted(&fetch, from, to)), said);
    }
}

#[cfg_attr(
    target_family = "wasm",
    ignore = "reads the repository's files, which a WebAssembly test run cannot"
)]
#[test]
fn no_script_but_fetch_pinned_fetches_by_itself() {
    let scripts = certificate_scripts();
    let names: Vec<&str> = scripts.iter().map(|(name, _)| name.as_str()).collect();
    assert!(
        names.contains(&"gappa.sh") && names.contains(&"fptaylor.sh"),
        "{names:?}"
    );
    let found = downloader_problems(&scripts);
    assert!(found.is_empty(), "{found:#?}");

    // Planted at the end of a script, or in a script of its own: any wget, and a curl with a flag,
    // a quoted URL, a variable or a URL; a comment that names curl is no fetch.
    for line in [
        "curl -sSL -o \"$work/x\" https://host.invalid/x",
        "wget https://host.invalid/x",
        "curl \"$url\" -o x",
        "  curl $url -o x",
        "x=$(curl https://host.invalid/x)",
    ] {
        let mut planted_scripts = scripts.clone();
        planted_scripts[0].1 = format!("{}\n{line}\n", planted_scripts[0].1);
        says(&downloader_problems(&planted_scripts), "fetches by itself");
        let alone = [("other.sh".to_owned(), format!("{line}\n"))];
        says(&downloader_problems(&alone), "other.sh fetches by itself");
    }
    let comment = [(
        "other.sh".to_owned(),
        "# curl -sSL https://host.invalid/x\n".to_owned(),
    )];
    let found = downloader_problems(&comment);
    assert!(found.is_empty(), "{found:#?}");
}
