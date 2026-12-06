#!/usr/bin/env bash
set -euo pipefail
test "$(uname -s):$(uname -m)" = Linux:x86_64
compiler="$(realpath target/release/atto-mini)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

# Runtime-variable checked addition: success, overflow, output publication.
printf 'fnc main(a:int,b:int)->int{return a+b;}\n' > "$tmp/add.atto"
"$compiler" emit-object < "$tmp/add.atto" > "$tmp/add.o"
cc -c runtime/linux_x86_64_test_add.S -o "$tmp/add_start.o"
ld -static -z noexecstack -o "$tmp/add_guest" "$tmp/add_start.o" "$tmp/add.o"
test -z "$(nm -u "$tmp/add_guest")"
set +e; "$tmp/add_guest"; actual=$?; set -e
test "$actual" = 0

# Runtime-variable division by zero returns a distinct status and leaves output unchanged.
printf 'fnc main(a:int,b:int)->int{return a/b;}\n' > "$tmp/div.atto"
"$compiler" emit-object < "$tmp/div.atto" > "$tmp/div.o"
cc -c runtime/linux_x86_64_test_div.S -o "$tmp/div_start.o"
ld -static -z noexecstack -o "$tmp/div_guest" "$tmp/div_start.o" "$tmp/div.o"
test -z "$(nm -u "$tmp/div_guest")"
set +e; "$tmp/div_guest"; actual=$?; set -e
test "$actual" = 0


# Successful runtime subtraction and multiplication.
printf 'fnc main(a:int,b:int)->int{return a-b*2;}\n' > "$tmp/submul.atto"
"$compiler" emit-object < "$tmp/submul.atto" > "$tmp/submul.o"
cc -c runtime/linux_x86_64_test_submul.S -o "$tmp/submul_start.o"
ld -static -z noexecstack -o "$tmp/submul_guest" "$tmp/submul_start.o" "$tmp/submul.o"
set +e; "$tmp/submul_guest"; actual=$?; set -e
test "$actual" = 0

# Successful runtime signed division and remainder.
printf 'fnc main(a:int,b:int)->int{return a/b+a%%b;}\n' > "$tmp/divrem.atto"
"$compiler" emit-object < "$tmp/divrem.atto" > "$tmp/divrem.o"
cc -c runtime/linux_x86_64_test_divrem.S -o "$tmp/divrem_start.o"
ld -static -z noexecstack -o "$tmp/divrem_guest" "$tmp/divrem_start.o" "$tmp/divrem.o"
set +e; "$tmp/divrem_guest"; actual=$?; set -e
test "$actual" = 0

# Runtime-variable multiplication overflow must not publish a partial result.
printf 'fnc main(a:int,b:int)->int{return a*b;}\n' > "$tmp/mul.atto"
"$compiler" emit-object < "$tmp/mul.atto" > "$tmp/mul.o"
cc -c runtime/linux_x86_64_test_mul.S -o "$tmp/mul_start.o"
ld -static -z noexecstack -o "$tmp/mul_guest" "$tmp/mul_start.o" "$tmp/mul.o"
set +e; "$tmp/mul_guest"; actual=$?; set -e
test "$actual" = 0

# MIN % -1 is the defined zero remainder and must not execute trapping srem.
printf 'fnc main(a:int,b:int)->int{return a%%b;}\n' > "$tmp/rem.atto"
"$compiler" emit-object < "$tmp/rem.atto" > "$tmp/rem.o"
cc -c runtime/linux_x86_64_test_rem.S -o "$tmp/rem_start.o"
ld -static -z noexecstack -o "$tmp/rem_guest" "$tmp/rem_start.o" "$tmp/rem.o"
set +e; "$tmp/rem_guest"; actual=$?; set -e
test "$actual" = 0

# Zero-parameter source still uses the checked-result ABI and is a real native process.
printf 'fnc main()->int{return 2+3*4;}\n' > "$tmp/const.atto"
"$compiler" emit-object < "$tmp/const.atto" > "$tmp/const.o"
cc -c runtime/linux_x86_64_start.S -o "$tmp/const_start.o"
ld -static -z noexecstack -o "$tmp/const_guest" "$tmp/const_start.o" "$tmp/const.o"
test -z "$(nm -u "$tmp/const_guest")"
set +e; "$tmp/const_guest"; actual=$?; set -e
test "$actual" = 14

# Fail closed: malformed, unsupported or oversized input emits no object.
for source in \
  'define actor A as end' \
  'fnc main(a:int)->int{return missing+a;}' \
  'fnc main(a:int,a:int)->int{return a;}' \
  'fnc main(a:int,b:int,c:int,d:int,e:int)->int{return a;}' \
  'fnc main(a:int,b:int)->int{return a/0;}' \
  'fnc main()->int{return 9223372036854775807+1;}'; do
  if printf '%s\n' "$source" | "$compiler" emit-object > "$tmp/rejected.o" 2> "$tmp/error"; then
    echo "unexpected acceptance: $source" >&2; exit 1
  fi
  test ! -s "$tmp/rejected.o"
done
echo 'STAGE2_RUNTIME_CHECKED_ARITHMETIC_AOT_PASS'
