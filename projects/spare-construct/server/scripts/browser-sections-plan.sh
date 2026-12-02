#!/usr/bin/env bash
# The plan of the workflow's browser sections (construct-server.yml, job `sections-plan`, which says
# what they are for): for each engine, the saved states its run starts from and the run itself, from
# the first section this change reaches to the end of the test (tests/browser/select.mjs chooses).
# Writes to $GITHUB_OUTPUT: jobs (the runs as a matrix, JSON, at most one an engine), count,
# states-commit-<engine> (the commit the engine's saved states were made at, or none) and save
# (whether the runs save the states they leave: on a push, and when run by hand). Puts what each
# run starts from in $RUNNER_TEMP/start-<engine>/ for the job to hand on: the one state it starts
# on, or, when the run saves, every saved state (the new ones are laid over them).
#
# Saved states are taken only from this workflow's own runs on a push or by hand, on the branch the
# change lands on (main, for a pull request into main), in this repository, and only from a commit in
# the history of the commit tested, the nearest such commit. A call to GitHub that fails fails the
# plan: it never runs from the seed for want of an answer.
#
# Reads EVENT (the event's name), LANDS_ON (the branch the change lands on: a pull request's base, or
# the branch pushed to), REPO and GH_TOKEN. The commit tested is the one checked out: on a pull
# request, its merge with the branch it lands on.
set -euo pipefail

root="$(git rev-parse --show-toplevel)"
browser="$root/projects/spare-construct/server/tests/browser"
workflow=.github/workflows/construct-server.yml
work="${RUNNER_TEMP:-/tmp}/sections-plan"
rm -rf "$work"
mkdir -p "$work"
head="$(git rev-parse HEAD)"
echo "The commit tested: $head ($EVENT, landing on $LANDS_ON)."
save=false
if [ "$EVENT" = push ] || [ "$EVENT" = workflow_dispatch ]; then save=true; fi

# The crates and what each builds with, from each Rust workspace the server is built from, the
# repository's root workspace first, one a line (select.mjs reads them).
for manifest in Cargo.toml projects/spare-construct/server/Cargo.toml projects/kit/services/Cargo.toml \
  projects/spare-construct/server/shapes-kernel/Cargo.toml projects/engines/geometry/geom-solidcore/Cargo.toml; do
  cargo metadata --format-version 1 --no-deps --manifest-path "$root/$manifest" >>"$work/metadata.jsonl"
  echo >>"$work/metadata.jsonl"
done

all='[]'
for engine in default kernel; do
  # This engine's saved states on the branch, at commits in this commit's history, the nearest commit
  # first (fewest commits from it to this one; a run re-run later saves later than a newer commit's),
  # the newest first at one commit. This run's own are left out: re-run whole, it measures its
  # change again rather than from what an earlier try of it saved.
  artifacts="$(gh api "repos/$REPO/actions/artifacts?name=browser-states-$engine&per_page=100" \
    --jq '.artifacts | sort_by(.created_at) | reverse | .[] | select(.expired | not)
      | "\(.workflow_run.id) \(.workflow_run.head_sha) \(.workflow_run.head_branch)"')"
  near=""
  while read -r id sha branch; do
    if [ -z "$id" ] || [ "$branch" != "$LANDS_ON" ] || [ "$id" = "${GITHUB_RUN_ID:-}" ]; then continue; fi
    if ! git merge-base --is-ancestor "$sha" "$head" 2>/dev/null; then continue; fi
    near+="$(git rev-list --count "$sha..$head") $id $sha"$'\n'
  done <<<"$artifacts"
  # The first of them made by this workflow on a push or by hand, in this repository.
  run=none
  commit=none
  while read -r _ id sha; do
    if [ -z "$id" ]; then continue; fi
    made="$(gh api "repos/$REPO/actions/runs/$id" --jq '"\(.path) \(.event) \(.head_repository.full_name)"')"
    if [ "$made" = "$workflow push $REPO" ] || [ "$made" = "$workflow workflow_dispatch $REPO" ]; then
      run=$id
      commit=$sha
      break
    fi
    echo "Not taken: the states of run $id ($made)."
  done <<<"$(sort -s -n -k1,1 <<<"$near")"
  states="$work/states-$engine"
  mkdir -p "$states"
  if [ "$run" != none ]; then
    gh run download "$run" --repo "$REPO" --name "browser-states-$engine" --dir "$states"
    echo "The $engine engine's run starts from the states saved by run $run, at $commit."
  else
    echo "No states of the $engine engine are saved on $LANDS_ON in this commit's history: it starts from the seed."
  fi

  if [ "$EVENT" = workflow_dispatch ] || { [ "$EVENT" = push ] && [ "$run" = none ]; }; then
    # Every state made anew: every section, in order, from the seed.
    list="$(node "$browser/select.mjs" --every)"
    base=none
  else
    # The change is measured from the commit the states were made at, so a change since then whose
    # own run saved nothing is run too; with no states, from where the change left the branch.
    if [ "$run" != none ]; then base=$commit; else base="$(git merge-base "origin/$LANDS_ON" "$head")"; fi
    git diff --name-only --no-renames "$base" "$head" >"$work/changed-$engine.txt"
    list="$(node "$browser/select.mjs" --base "$base" --changed "$work/changed-$engine.txt" \
      --metadata "$work/metadata.jsonl" --states "$states")"
  fi

  # What the run starts from, for its job: nothing on the seed; else its start state, or, when it
  # saves, every state.
  start="$RUNNER_TEMP/start-$engine"
  rm -rf "$start"
  mkdir -p "$start"
  state="$(jq -r '.[0].state // empty' <<<"$list")"
  if [ -n "$state" ] && [ "$save" = true ]; then
    cp -r "$states"/. "$start/"
  elif [ -n "$state" ]; then
    cp -r "$states/$state" "$start/"
  fi

  all="$(jq -c --arg engine "$engine" --arg base "$base" --argjson list "$list" '. + [$list[] | . + {
      engine: $engine,
      base: $base,
      name: "Browser sections from \(.start) to the end (\($engine))"
    }]' <<<"$all")"
  echo "states-commit-$engine=$commit" >>"$GITHUB_OUTPUT"
done

{
  echo "jobs=$all"
  echo "count=$(jq length <<<"$all")"
  echo "save=$save"
} >>"$GITHUB_OUTPUT"
echo "Runs: $(jq -r '.[].name' <<<"$all")"
