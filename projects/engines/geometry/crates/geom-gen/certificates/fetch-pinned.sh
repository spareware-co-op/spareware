#!/usr/bin/env bash
# Fetches one pinned file for the filter certificates' scripts (chapter 28.6; pieces G35 and G40):
#   fetch-pinned.sh <url> <sha256> <output> [<cache folder>]
# Writes <output> from <url>, or from the cache folder when that holds the file for this sha256.
# It exits 0 only when <output> has the sha256 it was given. Exit 1: the download failed, and
# <output> does not exist (curl fails on every HTTP error status, so an error page is never taken
# for the file; it asks again 5 times, 10 s apart, on a timeout, a refused connection or any
# failed answer). Exit 2: the arguments are wrong. Exit 3: the download came, but its sha256 is
# another one; <output> does not exist and the cache folder is left as it was.
#
# The cache folder (gappa.sh's GAPPA_CACHE, which kernel-certificates.yml keeps in the Actions
# cache under the same sha256) holds one file, named by its sha256, and only a file whose sha256
# was just checked is put there. A cached file whose digest is not its name is not used, and is
# fetched again: a cache another run could have written decides nothing here. The caller still
# checks <output> before it uses it (gappa.sh's own check, unchanged).
set -euo pipefail

[ "$#" -ge 3 ] && [ "$#" -le 4 ] || { echo "usage: fetch-pinned.sh <url> <sha256> <output> [<cache folder>]" >&2; exit 2; }
url=$1
sha256=$2
out=$3
cache=${4:-}
[[ $sha256 =~ ^[0-9a-f]{64}$ ]] || { echo "fetch-pinned: '$sha256' is not a sha256" >&2; exit 2; }

# Does the file $1 have the pinned sha256?
held() { echo "$sha256  $1" | sha256sum --check --status -; }

rm -f "$out"
kept=""
if [ -n "$cache" ]; then
  kept="$cache/$sha256"
  if [ -f "$kept" ]; then
    if held "$kept"; then
      cp "$kept" "$out"
      echo "fetch-pinned: $sha256 taken from the cache; $url was not asked"
      exit 0
    fi
    echo "fetch-pinned: the cached file for $sha256 has another sha256 and is not used" >&2
  fi
fi

part="$out.part"
if ! curl --fail --silent --show-error --location --connect-timeout 30 --max-time 300 \
  --retry 5 --retry-all-errors --retry-delay 10 --output "$part" "$url"; then
  rm -f "$part"
  echo "fetch-pinned: the download of $url failed (curl's message is above); no file was taken, and no cache held one for $sha256" >&2
  exit 1
fi
if ! held "$part"; then
  echo "fetch-pinned: the file from $url does not have the sha256 $sha256: it has $(sha256sum "$part" | cut -d' ' -f1)" >&2
  rm -f "$part"
  exit 3
fi
mv "$part" "$out"
if [ -n "$kept" ]; then
  # A cache that cannot be written costs the next run a download, never this one its file.
  if mkdir -p "$cache" && cp "$out" "$kept.part" && mv "$kept.part" "$kept"; then
    echo "fetch-pinned: $sha256 fetched from $url and kept in the cache"
  else
    echo "fetch-pinned: $sha256 fetched from $url; the cache folder could not keep it" >&2
  fi
else
  echo "fetch-pinned: $sha256 fetched from $url"
fi
