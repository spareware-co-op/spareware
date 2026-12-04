#!/usr/bin/env bash
# Runs everything that needs a real TiKV, from a clean start: wipes the local test data, seeds it,
# holds TiKV to the store's promises, runs the load test, holds the server's own store type to the
# same promises on its shared arm (tests/store.rs), then the acceptance checklist, then wipes the
# data again for a restore killed after every write on the shared store (tests/restore.rs).
# Set CARGO_TARGET_DIR to build outside this folder, and LOAD_EDITS to change the load test's size.
# STORE_TESTS=0 leaves out the store's promises and load test, for a change that doesn't reach the
# store (the workflow's job `rust-plan` says which); by default they run.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$here"
. config/local.env
target="${CARGO_TARGET_DIR:-$here/target}"
# A server on the geometry kernel (STACK_GEOMETRY=kernel) is built with its kernel feature.
features=()
if [ "${STACK_GEOMETRY:-}" = kernel ]; then features=(--features kernel); fi

services="$here/../../kit/services/Cargo.toml"

cargo build --release -p spare-server --bins --examples "${features[@]}"
pkill -u "$(id -u)" -x spare-server || true
bash scripts/stack-wipe.sh
# Pass or fail, end with how long TiKV took to sync its Raft log, to tell a slow disk from a slow
# server.
trap 'bash scripts/store-sync-times.sh' EXIT
if ! pgrep -u "$(id -u)" -x mock_oidc >/dev/null; then
  setsid nohup "$target/release/examples/mock_oidc" >/dev/null 2>&1 &
fi
sleep 1
"$target/release/spare-server" seed
if [ "${STORE_TESTS:-1}" != 0 ]; then
  cargo test --release --manifest-path "$services" -p kit-store-tikv --test promises -- --ignored --test-threads=1
  cargo test --release --manifest-path "$services" -p kit-store-tikv --test load -- --ignored --nocapture
fi
# Whenever the server is tested: a change to the server alone can break its store's shared arm.
cargo test --release -p spare-server --test store "${features[@]}" -- --ignored --test-threads=1
cargo test --release -p spare-server --test checklist "${features[@]}" -- --ignored --nocapture --test-threads=1
# A restore needs a store that holds nothing, so this comes last, after a wipe.
bash scripts/stack-wipe.sh
cargo test --release -p spare-server --test restore "${features[@]}" -- --ignored --test-threads=1
