#!/usr/bin/env bash
# Makes the two-browser test's administrator, Ada (ada@example.test), on a freshly seeded store, the
# way an office install makes its first one: with the operator's `account add` (the server's
# src/local_accounts.rs). The seed keeps no administrator. That command adds accounts on a server
# that keeps passwords, so it runs with the `sign_in` setting at `password` for this one command;
# the test's server signs people in through its provider, and Ada signs in there by her address, as
# anyone the directory knows by address does. Her password is made here at random and kept nowhere:
# no one signs in with it. Run after `spare-server seed`, with the stack's store up
# (browser-state.sh, run-browser-test.sh).
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$here"
. config/local.env
target="${CARGO_TARGET_DIR:-$here/target}"
printf '%s\n' "$(head -c 32 /dev/urandom | base64 -w 0)" |
  STACK_SIGN_IN=password "$target/release/spare-server" account add ada@example.test --name Ada --role administrator
