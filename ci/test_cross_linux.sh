#!/usr/bin/env bash
# Execute statically linked Mini guests. No guest libc or sysroot required.
set -euo pipefail
export LC_ALL=C
compiler=${1:-target/debug/atto-mini}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

for bad in armv7-unknown-linux-gnueabihf aarch64-apple-darwin x86_64-unknown-linux-gnu-extra ''; do
  if "$compiler" emit-object --target="$bad" <<< 'pub fnc main():int{return 42;}' > "$tmp/out" 2> "$tmp/error"; then
    exit 1
  fi
  test ! -s "$tmp/out"
  grep -q '^E_MINI_TARGET' "$tmp/error"
done

run_guest() {
  local source=$1 start=$2 expected=$3 actual=0
  "$compiler" emit-object --target="$arch-unknown-linux-gnu" <<< "$source" > "$tmp/guest.o"
  "$cc" -nostdlib -static -fno-stack-protector -ffreestanding -Wl,-z,noexecstack \
    "$start" "$tmp/guest.o" -o "$tmp/guest"
  readelf -h "$tmp/guest" | grep -F "$machine" >/dev/null
  readelf -h "$tmp/guest.o" > "$tmp/header"
  grep -q 'Class:.*ELF64' "$tmp/header"
  grep -q 'Data:.*little endian' "$tmp/header"
  grep -Fq "$machine" "$tmp/header"
  nm -u "$tmp/guest" > "$tmp/undefined"
  test ! -s "$tmp/undefined"
  local kind=entry
  if [[ $start == ci/checked_abi.c ]]; then kind=probe; fi
  python3 ci/audit_guest.py "$tmp/guest" "$kind"
  timeout 10 "${runner[@]}" "$tmp/guest" || actual=$?
  if [[ $actual != "$expected" ]]; then
    echo "$arch expected $expected, got $actual for $source" >&2
    exit 1
  fi
}

for arch in x86_64 aarch64; do
  cc=$arch-linux-gnu-gcc
  runner=()
  machine='Advanced Micro Devices X86-64'
  if [[ $arch == aarch64 ]]; then
    machine=AArch64
    runner=(qemu-aarch64)
  fi
  start=runtime/linux_${arch}_start.S
  run_guest 'fnc main():int{int x=41;int y=x;drop! x;return y+1;}' "$start" 42
  run_guest "$(<tests/conformance/atto-scalar-v1/canonical-add.atto)" "$start" 42
  run_guest 'import fnc identity from core.identity; fnc bridge(int x):int{return identity(x);} pub fnc main():int{return bridge(42);}' "$start" 42
  run_guest 'pub fnc bump(x:int):int{return x+1;} pub fnc main():int{return bump(9223372036854775807);}' "$start" 99
  run_guest 'fnc divide(x:int,y:int):int{return x/y;} pub fnc main(a:int,b:int,c:int,d:int):int{return divide(a+b,c)*d;}' ci/checked_abi.c 0
  echo "$arch linked guests passed"
done
