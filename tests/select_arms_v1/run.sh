#!/usr/bin/env bash
# run.sh FILE: compile one select-arms program with Mini, link the native
# object and print what main returned. Used by check-corpus.mjs on Linux.
#   ATTO_MINI    compiler (default target/release/atto-mini)
#   MINI_TARGET  cross target triple, for a compiler with the cross-linux feature
#   CC, RUNNER   C compiler, and a command that runs the linked program
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
"${ATTO_MINI:-$root/target/release/atto-mini}" --select-arms-v1 emit-object \
  ${MINI_TARGET:+"--target=$MINI_TARGET"} < "$1" > "$work/guest.o"
${CC:-cc} "$root/tests/select_arms_v1/host.c" "$work/guest.o" -o "$work/guest"
${RUNNER:-} "$work/guest"
