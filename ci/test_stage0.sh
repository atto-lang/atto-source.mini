#!/usr/bin/env bash
set -euo pipefail
test "$(uname -s):$(uname -m)" = Linux:x86_64
compiler="$(realpath target/release/atto-mini)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
cc -c runtime/linux_x86_64_start.S -o "$tmp/start.o"
while IFS='|' read -r expression expected; do
  printf 'fnc main() -> int { return %s; }\n' "$expression" > "$tmp/main.atto"
  "$compiler" emit-object < "$tmp/main.atto" > "$tmp/guest.o"
  test -s "$tmp/guest.o"
  ld -static -z noexecstack -o "$tmp/guest" "$tmp/start.o" "$tmp/guest.o"
  test -z "$(nm -u "$tmp/guest")"
  readelf -lW "$tmp/guest" > "$tmp/segments"
  ! grep -q 'INTERP\|DYNAMIC' "$tmp/segments"
  readelf -dW "$tmp/guest" > "$tmp/dynamic"
  ! grep -q NEEDED "$tmp/dynamic"
  set +e; "$tmp/guest"; actual=$?; set -e
  test "$actual" = "$expected"
  sha256sum "$tmp/main.atto" "$tmp/guest"
done <<'CASES'
2 + 3 * 4|14
(2 + 3) * 4|20
20 - 5 - 3|12
100 / 5 / 2|10
17 % 5|2
-2 * (3 + 1)|248
-9223372036854775808 % -1|0
CASES
for source in \
  'fnc main() -> int { return 9223372036854775807 + 1; }' \
  'fnc main() -> int { return -9223372036854775808 - 1; }' \
  'fnc main() -> int { return 3037000500 * 3037000500; }' \
  'fnc main() -> int { return 1 / 0; }' \
  'fnc main() -> int { return 1 % 0; }' \
  'fnc main() -> int { return -9223372036854775808 / -1; }' \
  'define actor A as end' \
  'fnc main() -> int { return 1 + variable; }'; do
  if printf '%s\n' "$source" | "$compiler" emit-object > "$tmp/rejected.o" 2> "$tmp/error"; then
    echo "unexpected acceptance: $source" >&2; exit 1
  fi
  test ! -s "$tmp/rejected.o"
  grep -Eq 'E_MINI_STAGE1|E_MINI_TARGET' "$tmp/error"
done
echo 'STAGE1_CHECKED_CONSTANT_AOT_PASS (compile-time constant-expression profile only)'
