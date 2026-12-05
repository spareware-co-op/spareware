#!/usr/bin/env bash
# The Gappa pipeline of the filter certificates (chapter 28.6; pieces G35 and G40), run inside the
# pinned Rocq container by kernel-certificates.yml: builds Gappa from its release tarball (pinned
# by gappa.pin, and checked against that sha256 before it is unpacked), installs the Gappa support
# library for Rocq from opam, then for each problem has Gappa prove its goal, writes Gappa's Rocq
# proof of it, and checks that proof with Rocq, printing every axiom it rests on.
# Usage: gappa.sh <problem.g>...  (geom-gen writes the problems: generated/gappa-*.g)
set -euo pipefail

# Gappa's pin: its version, the URL of its release tarball and the tarball's sha256. The workflow's
# pinned-download action reads the same file, so the pin is stated once (#1574).
. "$(dirname "$0")/gappa.pin"
# The Gappa support library for Rocq (LGPL-3.0-or-later, used only to check proofs).
COQ_GAPPA_VERSION=1.9.0

work=$(mktemp -d)
# The image's user installs system packages through sudo; a root user needs none.
SUDO=$(command -v sudo || true)
$SUDO apt-get update -qq
$SUDO env DEBIAN_FRONTEND=noninteractive apt-get install -y -qq \
  curl g++ make flex bison libboost-dev libgmp-dev libmpfr-dev >/dev/null

# The tarball. In the workflow it is already on the runner, fetched and checked by the
# pinned-download action, and the container mounts its folder read-only as GAPPA_CACHE, so no run
# in a container asks the release host. A run by hand has no such folder and fetches the tarball
# here (fetch-pinned.sh: curl fails on an HTTP error status, never taking an error page for the
# file). Either way the file is checked against the pin below: nothing is unpacked unchecked. The
# action keeps a file it fetched in the Actions cache: an entry a pull request's run saves serves
# that pull request's runs only, one a run on main saves serves every run, and an entry goes after
# 7 days unused or, oldest first, when the repository's caches pass 10 GB.
bash "$(dirname "$0")/fetch-pinned.sh" "$GAPPA_URL" "$GAPPA_SHA256" "$work/gappa.tar.gz" "${GAPPA_CACHE:-}"
echo "$GAPPA_SHA256  $work/gappa.tar.gz" | sha256sum -c -
tar xzf "$work/gappa.tar.gz" -C "$work"
(cd "$work/gappa-$GAPPA_VERSION" && ./configure >/dev/null && ./remake -j"$(nproc)" >/dev/null)
gappa="$work/gappa-$GAPPA_VERSION/src/gappa"

eval "$(opam env)"
opam repo add rocq-released https://rocq-prover.org/opam/released >/dev/null 2>&1 || true
opam install -y "coq-gappa.$COQ_GAPPA_VERSION" >/dev/null
opam list --installed | grep -E 'rocq|coq|flocq|gappa'

status=0
for problem in "$@"; do
  # A Rocq module name has no hyphens.
  name=$(basename "$problem" .g | tr - _)
  echo "::group::Gappa on $name"
  # The enclosures Gappa proves, as it reports them.
  "$gappa" "$problem" || status=1
  # Its Rocq proof of the same, checked by Rocq.
  "$gappa" -Bcoq "$problem" >"$work/${name}_gappa.v" || status=1
  # Every axiom and assumption the final theorem rests on, as Rocq reports it.
  echo 'Print Assumptions l1.' >>"$work/${name}_gappa.v"
  (cd "$work" && coqc "${name}_gappa.v") && echo "Rocq checked Gappa's proof of $name" || status=1
  if [ -n "${OUT:-}" ]; then cp "$work/${name}_gappa.v" "$OUT/"; fi
  echo "::endgroup::"
done
exit "$status"
