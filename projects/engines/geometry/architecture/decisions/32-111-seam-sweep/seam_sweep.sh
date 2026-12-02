#!/usr/bin/env bash
# Runs seam_sweep.rs (beside this script) in a checkout of spareware-co-op/solidcore or of the
# original (tangency-labs/solidcore), for decision 32.111: `seam_sweep.sh <checkout>`. It adds
# the file to solidcore-ops' tests in the checkout (as a test target of its own), runs it in the
# goldens profile (the profile the fork's CI tests in), prints the commit, the compiler and the
# processor, then one SWEEP line per distance and sweep, and puts the checkout back.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
repo="$1"
cd "$repo"
echo "commit $(git rev-parse HEAD)"
echo "compiler $(rustc --version)"
echo "processor $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2- | sed 's/^ //')"
echo "fma $(grep -m1 -o -w fma /proc/cpuinfo || echo none)"
cp "$here/seam_sweep.rs" crates/solidcore-ops/tests/seam_sweep.rs
printf '\n[[test]]\nname = "seam_sweep"\npath = "tests/seam_sweep.rs"\n' >> crates/solidcore-ops/Cargo.toml
trap 'git checkout -q -- crates/solidcore-ops/Cargo.toml; rm -f crates/solidcore-ops/tests/seam_sweep.rs' EXIT
RUST_MIN_STACK=8388608 cargo test --profile goldens -p solidcore-ops --test seam_sweep -- --nocapture --test-threads 1 2>/dev/null | grep -o 'SWEEP.*'
