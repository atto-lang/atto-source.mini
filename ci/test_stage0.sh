#!/usr/bin/env bash
set -euo pipefail
test "$(uname -s):$(uname -m)" = Linux:x86_64
compiler="$(realpath "${1:-target/release/atto-mini}")"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
cc -c runtime/linux_x86_64_start.S -o "$tmp/start.o"
for n in 0 7 42 125 -1 -9223372036854775808 9223372036854775807; do
  printf 'fnc main() -> int { return %s; }\n' "$n" > "$tmp/main.atto"
  "$compiler" emit-object < "$tmp/main.atto" > "$tmp/guest.o"
  test -s "$tmp/guest.o"
  ld -static -z noexecstack -o "$tmp/guest" "$tmp/start.o" "$tmp/guest.o"
  test -z "$(nm -u "$tmp/guest")"
  readelf -lW "$tmp/guest" > "$tmp/segments"
  ! grep -q 'INTERP\|DYNAMIC' "$tmp/segments"
  readelf -dW "$tmp/guest" > "$tmp/dynamic"
  ! grep -q NEEDED "$tmp/dynamic"
  nm -g --defined-only "$tmp/guest" > "$tmp/symbols"
  ! grep -Eiq 'actor|supervisor|mailbox|scheduler|garbage|(^|_)gc($|_)|jit|interpreter|eval' "$tmp/symbols"
  set +e
  "$tmp/guest"
  actual=$?
  set -e
  expected=$(( n & 255 ))
  test "$actual" = "$expected"
  sha256sum "$tmp/main.atto" "$tmp/guest"
  printf 'native guest exit %s expected %s\n' "$actual" "$expected"
done
for source in \
  'define actor A as end' \
  'fnc main()->int{return eval(1);}' \
  'fnc main()->int{return 9223372036854775808;}' \
  'fnc main()->int{return -9223372036854775809;}' \
  'fnc main()->int{return 1;} trailing' \
  'fnc main()->int{return 1+2;}' \
  'fncmain()->int{return 1;}' \
  'fnc main()->int{return1;}'; do
  if printf '%s\n' "$source" | "$compiler" emit-object > "$tmp/rejected.o" 2> "$tmp/error"; then
    echo "unexpected acceptance: $source" >&2
    exit 1
  fi
  test ! -s "$tmp/rejected.o"
  grep -Eq 'E_MINI_STAGE0|E_MINI_TARGET' "$tmp/error"
done
if head -c 4097 /dev/zero | tr '\0' ' ' | "$compiler" emit-object > "$tmp/long.o" 2> "$tmp/error"; then exit 1; fi
test ! -s "$tmp/long.o"
if printf '\377' | "$compiler" emit-object > "$tmp/utf8.o" 2> "$tmp/error"; then exit 1; fi
test ! -s "$tmp/utf8.o"
echo 'STAGE0_NATIVE_EXECUTION_AND_LINKAGE_PASS (literal-only; not process zero-GC certification)'
