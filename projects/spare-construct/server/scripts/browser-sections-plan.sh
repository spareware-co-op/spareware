#!/usr/bin/env bash
# The plan of the workflow's browser sections (construct-server.yml, job `sections-plan`, which says
# what they are for): for each engine, the saved states its run starts from and the run itself, from
# the sections this change reaches, targeted (tests/browser/select.mjs chooses; its TARGETED_STACK
# says why): each stretch of them from the state saved before it through its last section, `stop`,
# in turn, on a push as on a pull request. Run by hand, or with no states saved, every section from
# the seed.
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
# tests/browser/states.mjs chooses the states (its chooseStates says how; states.test.mjs tests it).
# Reads EVENT (the event's name), LANDS_ON (the branch the change lands on: a pull request's base, or
# the branch pushed to), REPO, GH_TOKEN, GITHUB_RUN_ID, and METADATA (the crates' cargo metadata,
# which the job writes with select.mjs --write-metadata). The commit tested is the one checked out:
# on a pull request, its merge with the branch it lands on.
set -euo pipefail

root="$(git rev-parse --show-toplevel)"
browser="$root/projects/spare-construct/server/tests/browser"
work="${RUNNER_TEMP:-/tmp}/sections-plan"
rm -rf "$work"
mkdir -p "$work"
head="$(git rev-parse HEAD)"
echo "The commit tested: $head ($EVENT, landing on $LANDS_ON)."
save=false
if [ "$EVENT" = push ] || [ "$EVENT" = workflow_dispatch ]; then save=true; fi

test -s "${METADATA:-}" || { echo "FAILED: no cargo metadata in METADATA (${METADATA:-unset})" >&2; exit 1; }

all='[]'
for engine in default kernel; do
  # The saved states this engine's run starts from: "<run> <commit>", or "none".
  found="$(node "$browser/states.mjs" --choose --engine "$engine" --repo "$REPO" --lands-on "$LANDS_ON" --run "${GITHUB_RUN_ID:-}")"
  run=none
  commit=none
  if [ "$found" != none ]; then read -r run commit <<<"$found"; fi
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
      --metadata "$METADATA" --states "$states" --targeted)"
  fi

  # What the runs start from, for their jobs: nothing on the seed; else each run's start state, or,
  # when it saves, every state.
  start="$RUNNER_TEMP/start-$engine"
  rm -rf "$start"
  mkdir -p "$start"
  if [ "$save" = true ] && [ -n "$(jq -r '.[0].state // empty' <<<"$list")" ]; then
    cp -r "$states"/. "$start/"
  else
    for state in $(jq -r '.[].state // empty' <<<"$list"); do cp -r "$states/$state" "$start/"; done
  fi

  # One job of the engine, which runs the stretches in turn (the workflow's job `sections`).
  all="$(jq -c --arg engine "$engine" --arg base "$base" --argjson list "$list" 'if ($list | length) == 0 then . else . + [{
      engine: $engine,
      base: $base,
      runs: $list,
      states: ([$list[] | select(.state)] | length > 0),
      name: (if ($list | length) == 1 and ($list[0].stop | not) then "Browser sections from \($list[0].start) to the end (\($engine))"
        else "Browser sections: \($list | map(.sections) | add) in \($list | length) stretch(es) from \($list[0].start) (\($engine))" end)
    }] end' <<<"$all")"
  echo "states-commit-$engine=$commit" >>"$GITHUB_OUTPUT"
done

{
  echo "jobs=$all"
  echo "count=$(jq length <<<"$all")"
  echo "save=$save"
} >>"$GITHUB_OUTPUT"
echo "Runs: $(jq -r '.[] | .name, (.runs[] | "  \(.start) through \(.stop // "the end")")' <<<"$all")"
