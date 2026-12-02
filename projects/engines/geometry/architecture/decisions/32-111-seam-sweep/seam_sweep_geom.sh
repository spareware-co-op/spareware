#!/usr/bin/env bash
# Runs seam_sweep.rs (beside this script) inside geom-solidcore, at its pin of
# spareware-co-op/solidcore, built as kernel.yml's jobs `solidcore` and `solidcore-wasm` build its
# tests (unoptimised): natively and, given a wasmtime, for wasm32-wasip1 under it. For decision
# 32.111: `seam_sweep_geom.sh <geom-solidcore folder> [wasmtime]`. It prints the pin, the
# compiler, the processor and the runtime, then one SWEEP line per distance and sweep, each
# marked `native` or `wasm32`, and takes the file out again. Natively, a processor's maths
# functions are the C library's, whose FMA and plain variants round differently (issue #1481); in
# WebAssembly they come with the module.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
crate="$1"
wasmtime="${2:-}"
cd "$crate"
echo "pin $(grep -m1 -o 'rev = "[0-9a-f]*"' Cargo.toml)"
echo "compiler $(rustc --version)"
echo "processor $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2- | sed 's/^ //')"
echo "fma $(grep -m1 -o -w fma /proc/cpuinfo || echo none)"
cp "$here/seam_sweep.rs" tests/seam_sweep.rs
trap 'rm -f tests/seam_sweep.rs' EXIT
RUST_MIN_STACK=8388608 cargo test --locked --test seam_sweep -- --nocapture --test-threads 1 2>/dev/null |
  grep -o 'SWEEP.*' | sed 's/^/native /'
if [ -n "$wasmtime" ]; then
  echo "runtime $("$wasmtime" --version)"
  module=$(cargo test --locked --target wasm32-wasip1 --test seam_sweep --no-run --message-format=json 2>/dev/null |
    sed -n 's/.*"executable":"\([^"]*\)".*/\1/p')
  "$wasmtime" run "$module" --nocapture --test-threads 1 | grep -o 'SWEEP.*' | sed 's/^/wasm32 /'
fi
