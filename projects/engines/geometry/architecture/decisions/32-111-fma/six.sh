#!/usr/bin/env bash
# The six tests of decision 32.111's item 10, run in a checkout of spareware-co-op/solidcore (or of
# the original) at the commit to test, with the original C++ project's test files in upstream/
# (usd-brep at the commit scripts/upstream-pin.env names): `six.sh <checkout>`. Each run prints
# glibc's active hardware capabilities, then the six tests' results, first as the processor gives
# them and then with FMA and AVX2 masked from glibc's choice of its own functions.
set -euo pipefail
cd "$1"
export RUSTUP_TOOLCHAIN=1.99.1 RUST_MIN_STACK=8388608 SOLIDCORE_REQUIRE_UPSTREAM=1
grep -m1 'model name' /proc/cpuinfo
for T in "" "glibc.cpu.hwcaps=-AVX2,-FMA"; do
  echo "-- GLIBC_TUNABLES='$T': $(GLIBC_TUNABLES=$T /lib64/ld-linux-x86-64.so.2 --list-diagnostics | grep dl_hwcaps_subdirs_active)"
  GLIBC_TUNABLES=$T cargo test --profile goldens -p goldens --lib -- certify::trim_tolerance::brep_mirror \
    certify::trim_tolerance::fillet_executive_p3 issue_21421_round_ends_on_the_sphere_seam 2>&1 | grep -E '^test .*(ok|FAILED)$' || true
  GLIBC_TUNABLES=$T cargo test --profile goldens -p solidcore-ops --test ops -- \
    opposite_axial_twists_cut_a_profile_touching_the_cylinder 2>&1 | grep -E '^test .*(ok|FAILED)$|panicked at|^assertion' || true
done
