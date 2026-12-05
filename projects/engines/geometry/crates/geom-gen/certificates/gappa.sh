#!/usr/bin/env bash
# The Gappa pipeline of the filter certificates (chapter 28.6; pieces G35 and G40), run inside the
# pinned Rocq container by kernel-certificates.yml: builds Gappa from its release tarball (held to
# its sha256, and kept in the Actions cache between runs), installs
# the Gappa support library for Rocq from opam, then for each problem has Gappa prove its goal,
# writes Gappa's Rocq proof of it, and checks that proof with Rocq, printing every axiom it rests
# on. Usage: gappa.sh <problem.g>...  (geom-gen writes the problems: generated/gappa-*.g)
set -euo pipefail

# Gappa 1.8.3 (2026-09-09; CeCILL or GPL, run as a separate program, never linked).
GAPPA_VERSION=1.8.3
GAPPA_SHA256=9b3e14e95a5b6aa0ee909b1d1e5c1fac04042024f29b66377cfb9e1923b25f5c
# The Gappa support library for Rocq (LGPL-3.0-or-later, used only to check proofs).
COQ_GAPPA_VERSION=1.9.0

work=$(mktemp -d)
# The image's user installs system packages through sudo; a root user needs none.
SUDO=$(command -v sudo || true)
$SUDO apt-get update -qq
$SUDO env DEBIAN_FRONTEND=noninteractive apt-get install -y -qq \
  curl g++ make flex bison libboost-dev libgmp-dev libmpfr-dev >/dev/null

# The tarball comes from the release host, asked again when the host fails and never taking an
# error page for it (curl --fail), or from GAPPA_CACHE, the folder the workflow keeps in the
# Actions cache under the sha256 above, so a host that is down stops no run once one run has
# fetched the file (fetch-pinned.sh; #1574). What it hands back is checked against the pin below
# whichever way it came: nothing is unpacked unchecked.
bash "$(dirname "$0")/fetch-pinned.sh" \
  "https://gappa.gitlabpages.inria.fr/releases/gappa-$GAPPA_VERSION.tar.gz" \
  "$GAPPA_SHA256" "$work/gappa.tar.gz" "${GAPPA_CACHE:-}"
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
