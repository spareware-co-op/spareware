#!/usr/bin/env bash
# The saved states of the two-browser test's sections (tests/browser/sections.mjs), for the
# workflow's section jobs, which run a section alone on the state saved after the one before it:
#   browser-state.sh start <state>   wipes the stack and starts the server on that state: the one
#                                    saved in $SECTION_STATES/<state>/backup, put back with the
#                                    server's own restore, or a fresh seed when <state> is "none"
#   browser-state.sh save <state>    the server's own backup, into $SECTION_STATES/<state>/backup
#                                    (the test's STACK_SAVE, which names the state last)
# Needs the server and examples/mock_oidc built (in CARGO_TARGET_DIR or ./target), and the stack's
# programs installed (install-binaries.sh).
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$here"
. config/local.env
target="${CARGO_TARGET_DIR:-$here/target}"
backups="${STACK_BACKUP_URL#file://}"
state="${2:?which state: browser-state.sh start|save <state>}"

case "${1:-}" in
  start)
    pkill -u "$(id -u)" -x spare-server || true
    bash scripts/stack-wipe.sh
    if ! pgrep -u "$(id -u)" -x mock_oidc >/dev/null; then
      setsid nohup "$target/release/examples/mock_oidc" >/dev/null 2>&1 &
    fi
    sleep 1
    if [ "$state" = none ]; then
      "$target/release/spare-server" seed
      bash scripts/browser-administrator.sh
    else
      test -f "$SECTION_STATES/$state/backup/manifest.json"
      rm -rf "${backups:?}/$state"
      mkdir -p "$backups"
      cp -r "$SECTION_STATES/$state/backup" "$backups/$state"
      "$target/release/spare-server" restore "$state"
    fi
    setsid nohup "$target/release/spare-server" serve >>"${STACK_HOME:-$HOME/spare-stack}/log/server.log" 2>&1 &
    for _ in $(seq 1 120); do
      if curl -fsS http://127.0.0.1:8080/health >/dev/null 2>&1; then exit 0; fi
      sleep 0.5
    done
    echo "the server did not answer on the state $state" >&2
    exit 1
    ;;
  save)
    rm -rf "${backups:?}/$state"
    "$target/release/spare-server" backup "$state"
    rm -rf "${SECTION_STATES:?}/$state/backup"
    mkdir -p "$SECTION_STATES/$state"
    cp -r "$backups/$state" "$SECTION_STATES/$state/backup"
    ;;
  *)
    echo "usage: browser-state.sh start|save <state>" >&2
    exit 2
    ;;
esac
