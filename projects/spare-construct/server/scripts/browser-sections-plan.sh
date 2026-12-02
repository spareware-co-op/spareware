#!/usr/bin/env bash
# The plan of the workflow's browser sections (construct-server.yml, job `sections-plan`, which says
# what they are for): for each engine, the saved states the sections start from and the jobs that
# run the sections this change touches (tests/browser/select.mjs chooses them). Writes to
# $GITHUB_OUTPUT: jobs (the section jobs, a matrix as JSON), count, count-<engine>, states-<engine>
# (the run whose artifact browser-states-<engine> the engine's jobs start from, or none) and save
# (whether the jobs save the states their sections leave: on main and when run by hand).
# Reads EVENT (the event's name), BASE_REF (a pull request's base branch), REPO and GH_TOKEN.
set -euo pipefail

root="$(git rev-parse --show-toplevel)"
browser="$root/projects/spare-construct/server/tests/browser"
work="${RUNNER_TEMP:-/tmp}/sections-plan"
rm -rf "$work"
mkdir -p "$work"
head="$(git rev-parse HEAD)"
save=false
if [ "$EVENT" = push ] || [ "$EVENT" = workflow_dispatch ]; then save=true; fi

all='[]'
for engine in default kernel; do
  # The newest saved states of this engine whose commit is in this commit's history.
  run=none
  commit=
  while read -r id sha; do
    if [ -n "$id" ] && git merge-base --is-ancestor "$sha" "$head" 2>/dev/null; then
      run=$id
      commit=$sha
      break
    fi
  done < <(gh api "repos/$REPO/actions/artifacts?name=browser-states-$engine&per_page=100" \
    --jq '.artifacts | sort_by(.created_at) | reverse | .[] | select(.expired | not)
      | "\(.workflow_run.id) \(.workflow_run.head_sha)"')
  states="$work/states-$engine"
  mkdir -p "$states"
  if [ "$run" != none ]; then
    gh run download "$run" --repo "$REPO" --name "browser-states-$engine" --dir "$states"
    echo "The $engine engine's sections start from the states saved by run $run, at $commit."
  else
    echo "No states of the $engine engine are saved in this commit's history: its sections start from the seed."
  fi

  if [ "$EVENT" = workflow_dispatch ] || { [ "$EVENT" = push ] && [ "$run" = none ]; }; then
    # Every state made anew: every section, in order, from the seed.
    list="$(node "$browser/select.mjs" --every)"
  else
    if [ "$EVENT" = pull_request ]; then
      base="$(git merge-base "origin/$BASE_REF" "$head")"
    else
      base=$commit
    fi
    git diff --name-only --no-renames "$base" "$head" >"$work/changed-$engine.txt"
    list="$(node "$browser/select.mjs" --base "$base" --changed "$work/changed-$engine.txt" --states "$states")"
  fi
  count="$(jq length <<<"$list")"
  all="$(jq -c --arg engine "$engine" --argjson list "$list" '. + [$list[] | . + {
      engine: $engine,
      name: (if .start == .stop then "Browser section: \(.start) (\($engine))"
        else "Browser sections: \(.start) to \(.stop) (\($engine))" end)
    }]' <<<"$all")"
  {
    echo "states-$engine=$run"
    echo "count-$engine=$count"
  } >>"$GITHUB_OUTPUT"
done

{
  echo "jobs=$all"
  echo "count=$(jq length <<<"$all")"
  echo "save=$save"
} >>"$GITHUB_OUTPUT"
echo "Jobs: $(jq -r '.[].name' <<<"$all" | head -200)"
