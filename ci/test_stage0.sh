#!/usr/bin/env bash
set -euo pipefail
test "$(uname -s):$(uname -m)" = Linux:x86_64
compiler="$(realpath target/release/atto-mini)"
python3 -m unittest discover -s ci -p test_guest_audit.py
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

run_contract_case() {
  local fixture="$1" expected="$2"
  "$compiler" emit-object < "$fixture" > "$tmp/contract.o"
  cc -c runtime/linux_x86_64_start.S -o "$tmp/contract_start.o"
  ld -static -z noexecstack -o "$tmp/contract_guest" "$tmp/contract_start.o" "$tmp/contract.o"
  python3 ci/audit_guest.py "$tmp/contract_guest" entry
  set +e; "$tmp/contract_guest"; local actual=$?; set -e
  test "$actual" = "$expected"
}

# Runtime-variable checked addition: success, overflow, output publication.
printf 'fnc main(a:int,b:int)->int{return a+b;}\n' > "$tmp/add.atto"
"$compiler" emit-object < "$tmp/add.atto" > "$tmp/add.o"
cc -c runtime/linux_x86_64_test_add.S -o "$tmp/add_start.o"
ld -static -z noexecstack -o "$tmp/add_guest" "$tmp/add_start.o" "$tmp/add.o"
python3 ci/audit_guest.py "$tmp/add_guest" entry
test -z "$(nm -u "$tmp/add_guest")"
set +e; "$tmp/add_guest"; actual=$?; set -e
test "$actual" = 0

# Runtime-variable division by zero returns a distinct status and leaves output unchanged.
printf 'fnc main(a:int,b:int)->int{return a/b;}\n' > "$tmp/div.atto"
"$compiler" emit-object < "$tmp/div.atto" > "$tmp/div.o"
cc -c runtime/linux_x86_64_test_div.S -o "$tmp/div_start.o"
ld -static -z noexecstack -o "$tmp/div_guest" "$tmp/div_start.o" "$tmp/div.o"
python3 ci/audit_guest.py "$tmp/div_guest" entry
test -z "$(nm -u "$tmp/div_guest")"
set +e; "$tmp/div_guest"; actual=$?; set -e
test "$actual" = 0


# Successful runtime subtraction and multiplication.
printf 'fnc main(a:int,b:int)->int{return a-b*2;}\n' > "$tmp/submul.atto"
"$compiler" emit-object < "$tmp/submul.atto" > "$tmp/submul.o"
cc -c runtime/linux_x86_64_test_submul.S -o "$tmp/submul_start.o"
ld -static -z noexecstack -o "$tmp/submul_guest" "$tmp/submul_start.o" "$tmp/submul.o"
python3 ci/audit_guest.py "$tmp/submul_guest" entry
set +e; "$tmp/submul_guest"; actual=$?; set -e
test "$actual" = 0

# Successful runtime signed division.
printf 'fnc main(a:int,b:int)->int{return a/b;}\n' > "$tmp/divsuccess.atto"
"$compiler" emit-object < "$tmp/divsuccess.atto" > "$tmp/divsuccess.o"
cc -c runtime/linux_x86_64_test_div_success.S -o "$tmp/divsuccess_start.o"
ld -static -z noexecstack -o "$tmp/divsuccess_guest" "$tmp/divsuccess_start.o" "$tmp/divsuccess.o"
python3 ci/audit_guest.py "$tmp/divsuccess_guest" entry
set +e; "$tmp/divsuccess_guest"; actual=$?; set -e
test "$actual" = 0

# Runtime-variable multiplication overflow must not publish a partial result.
printf 'fnc main(a:int,b:int)->int{return a*b;}\n' > "$tmp/mul.atto"
"$compiler" emit-object < "$tmp/mul.atto" > "$tmp/mul.o"
cc -c runtime/linux_x86_64_test_mul.S -o "$tmp/mul_start.o"
ld -static -z noexecstack -o "$tmp/mul_guest" "$tmp/mul_start.o" "$tmp/mul.o"
python3 ci/audit_guest.py "$tmp/mul_guest" entry
set +e; "$tmp/mul_guest"; actual=$?; set -e
test "$actual" = 0

# Zero-parameter source still uses the checked-result ABI and is a real native process.
printf 'fnc main()->int{return 2+3*4;}\n' > "$tmp/const.atto"
"$compiler" emit-object < "$tmp/const.atto" > "$tmp/const.o"
cc -c runtime/linux_x86_64_start.S -o "$tmp/const_start.o"
ld -static -z noexecstack -o "$tmp/const_guest" "$tmp/const_start.o" "$tmp/const.o"
python3 ci/audit_guest.py "$tmp/const_guest" entry
test -z "$(nm -u "$tmp/const_guest")"
set +e; "$tmp/const_guest"; actual=$?; set -e
test "$actual" = 14

# Native local bindings preserve declaration order and SSA local identity.
printf 'pub fnc main(): int { int x = 7; const int y = x * 6; return y; }\n' > "$tmp/locals.atto"
"$compiler" emit-object < "$tmp/locals.atto" > "$tmp/locals.o"
cc -c runtime/linux_x86_64_start.S -o "$tmp/locals_start.o"
ld -static -z noexecstack -o "$tmp/locals_guest" "$tmp/locals_start.o" "$tmp/locals.o"
python3 ci/audit_guest.py "$tmp/locals_guest" entry
set +e; "$tmp/locals_guest"; actual=$?; set -e
test "$actual" = 42

run_contract_case tests/conformance/atto-scalar-v1/type-first-readonly.atto 42
run_contract_case tests/conformance/atto-scalar-v1/pure-call.atto 42
run_contract_case tests/conformance/atto-scalar-v1/type-first-parameter.atto 42

# Real two-argument native helper call.
printf 'pub fnc sum(x:int,y:int):int{return x+y;} pub fnc main():int{return sum(20,22);}\n' > "$tmp/call2.atto"
"$compiler" emit-object < "$tmp/call2.atto" > "$tmp/call2.o"
cc -c runtime/linux_x86_64_start.S -o "$tmp/call2_start.o"
ld -static -z noexecstack -o "$tmp/call2_guest" "$tmp/call2_start.o" "$tmp/call2.o"
python3 ci/audit_guest.py "$tmp/call2_guest" entry
set +e; "$tmp/call2_guest"; actual=$?; set -e
test "$actual" = 42

# A checked arithmetic failure in a callee must propagate through the caller.
printf 'pub fnc bump(x:int):int{return x+1;} pub fnc main():int{return bump(9223372036854775807);}\n' > "$tmp/callfail.atto"
"$compiler" emit-object < "$tmp/callfail.atto" > "$tmp/callfail.o"
cc -c runtime/linux_x86_64_start.S -o "$tmp/callfail_start.o"
ld -static -z noexecstack -o "$tmp/callfail_guest" "$tmp/callfail_start.o" "$tmp/callfail.o"
python3 ci/audit_guest.py "$tmp/callfail_guest" entry
set +e; "$tmp/callfail_guest"; actual=$?; set -e
test "$actual" = 99


# Hash-pinned canonical scalar subset from atto-common-source.
run_contract_case tests/conformance/atto-scalar-v1/canonical-add.atto 42
run_contract_case tests/conformance/atto-scalar-v1/precedence.atto 14
run_contract_case tests/conformance/atto-scalar-v1/parentheses.atto 20
run_contract_case tests/conformance/atto-scalar-v1/signed-minimum.atto 0
run_contract_case tests/conformance/atto-scalar-v1/signed-max-minus-one.atto 254
for fixture in checked-add-overflow checked-sub-overflow checked-mul-overflow; do
  if "$compiler" emit-object < "tests/conformance/atto-scalar-v1/$fixture.atto" > "$tmp/contract-rejected.o" 2> "$tmp/contract-error"; then
    echo "canonical overflow fixture unexpectedly compiled: $fixture" >&2; exit 1
  fi
  test ! -s "$tmp/contract-rejected.o"
done

if "$compiler" emit-object < tests/conformance/atto-scalar-v1/removed-modulo.atto > "$tmp/modulo.o" 2> "$tmp/modulo-error"; then
  echo "removed modulo operator unexpectedly compiled" >&2; exit 1
fi
test ! -s "$tmp/modulo.o"

# Profile probes vary only the module of the supported identity import.
# They do not define new library APIs. Require frontend rejection, not a crash.
for module in actor supervisor theatre tenant_vm; do
  source="import fnc identity from core.$module; pub fnc main():int{return identity(42);}"
  status=0
  "$compiler" emit-object <<< "$source" > "$tmp/profile.o" 2> "$tmp/profile.err" || status=$?
  test "$status" = 1
  grep -Eq '^E_MINI_(PARSE|IMPORT|PROFILE):' "$tmp/profile.err"
  test ! -s "$tmp/profile.o"
done

# Fail closed: malformed, unsupported or oversized input emits no object.
for source in \
  'define actor A as end' \
  'fnc main(a:int)->int{return missing+a;}' \
  'fnc main(a:int,a:int)->int{return a;}' \
  'fnc main(a:int,b:int,c:int,d:int,e:int)->int{return a;}' \
  'fnc main(a:int,b:int)->int{return a/0;}' \
  'fnc inc(x:int):int{return x;} fnc main():int{return missing(1);}' \
  'fnc inc(x:int):int{return x;} fnc main():int{return inc();}' \
  'fnc f():int{return g();} fnc g():int{return f();} fnc main():int{return f();}' \
  'pub fnc main(): int { int x = y; int y = 2; return x; }' \
  'pub fnc main(): int { int x = x + 1; return x; }' \
  'pub fnc main(): int { int x = 1; const int x = 2; return x; }' \
  'fnc main()->int{return 9223372036854775807+1;}'; do
  if printf '%s\n' "$source" | "$compiler" emit-object > "$tmp/rejected.o" 2> "$tmp/error"; then
    echo "unexpected acceptance: $source" >&2; exit 1
  fi
  test ! -s "$tmp/rejected.o"
done
# Local v2 const is a fixed root, not a constexpr requirement.
printf '%s\n' 'fnc pick(int n):int{const int x=n;return x;} pub fnc main():int{return pick(42);}' > "$tmp/runtime_const.atto"
run_contract_case "$tmp/runtime_const.atto" 42
printf '%s\n' 'fnc pick(int n):int{const int x=n+1;return 42;} pub fnc main():int{return pick(9223372036854775807);}' > "$tmp/runtime_const_trap.atto"
run_contract_case "$tmp/runtime_const_trap.atto" 99
echo 'STAGE4_PURE_CALL_AOT_PASS'

# First actual builtin import: canonical source is compiled through HIR/MIR.
printf 'import fnc identity from core.identity; pub fnc main():int{return identity(42);}\n' > "$tmp/core-import.atto"
run_contract_case "$tmp/core-import.atto" 42
for source in \
  'fnc main():int{return identity(42);}' \
  'import fnc identity from core.deploy_route; fnc main():int{return 0;}' \
  'import fnc identity from core.timeseries_bounds; fnc main():int{return 0;}' \
  'import fnc identity from std.deployment; fnc main():int{return 0;}' \
  'import fnc identity from core.identity; fnc identity(x:int):int{return 0;} fnc main():int{return identity(42);}' \
  'import fnc identity from core.identity; fnc main():int{return identity();}'; do
  if printf '%s\n' "$source" | "$compiler" emit-object > "$tmp/import-denied.o" 2> "$tmp/import-denied.err"; then
    echo "unexpected builtin import success" >&2; exit 1
  fi
  test ! -s "$tmp/import-denied.o"
done

# Reachable imports retain their symbol; unused imports resolve but emit no body.
nm --defined-only "$tmp/contract.o" | grep -Eq '[[:space:]]atto_mini_fn_[0-9]+_identity$'
printf 'import fnc identity from core.identity; pub fnc main():int{return 42;}\n' > "$tmp/core-unused.atto"
run_contract_case "$tmp/core-unused.atto" 42
nm --defined-only "$tmp/contract.o" > "$tmp/symbols"
if grep -Eq '[[:space:]]atto_mini_fn_[0-9]+_identity$' "$tmp/symbols"; then
  echo "unused builtin body survived AOT pruning" >&2; exit 1
fi
nm -u "$tmp/contract_guest" > "$tmp/undefined"
test ! -s "$tmp/undefined"
printf 'import fnc identity from core.identity; fnc bridge(int x):int{return identity(x);} pub fnc main():int{int n=bridge(42);return n;}\n' > "$tmp/core-transitive.atto"
run_contract_case "$tmp/core-transitive.atto" 42
nm --defined-only "$tmp/contract.o" | grep -Eq '[[:space:]]atto_mini_fn_[0-9]+_identity$'
nm --defined-only "$tmp/contract.o" | grep -Eq '[[:space:]]atto_mini_fn_[0-9]+_bridge$'
echo 'MINI_CANONICAL_IMPORT_REACHABILITY_PASS'

# A named canonical module binds only its four public probe-ID functions.
printf '%s\n' 'import module PerfIds as probes from core.perf_ids; pub fnc main():int{return probes.map_set()+15;}' > "$tmp/probe-ids.atto"
run_contract_case "$tmp/probe-ids.atto" 42
nm --defined-only "$tmp/contract.o" > "$tmp/probe-symbols"
grep -Eq '[[:space:]]atto_mini_fn_[0-9]+_map_set$' "$tmp/probe-symbols"
if grep -Eq '[[:space:]]atto_mini_fn_[0-9]+_(map_get_optional|map_delete|future_waiter_notify)$' "$tmp/probe-symbols"; then
  echo 'unused probe ID member survived AOT pruning' >&2; exit 1
fi
for source in \
  'import module PerfIds as probes from core.perf_ids; fnc main():int{return map_set();}' \
  'import module PerfIds as probes from core.perf_ids; fnc main():int{return probes.actor_user_mail_queue();}' \
  'import module PerfIds as probes from core.perf_ids; fnc main():int{return probes.map_set(1);}'; do
  if printf '%s\n' "$source" | "$compiler" emit-object > "$tmp/probe-denied.o" 2> "$tmp/probe-denied.err"; then
    echo "unexpected probe import success" >&2; exit 1
  fi
  test ! -s "$tmp/probe-denied.o"
done
echo 'MINI_CANONICAL_PROBE_IDS_PASS'

# Pure canonical sizing runs through the registered module and transitive helper.
cat > "$tmp/html-width.atto" <<'ATTO'
import module html_text_width_v1 as width from core.html_text_width_v1;
fnc quotient(int a,int b):int{return a/b;}
pub fnc main():int{
    let base: int = 36;
    if width.octet_width(60) != 4 || width.octet_width(62) != 4 do return 1; fi
    if width.checked_step(0,5,34) != -1 do return 2; fi
    if base eq 36 || quotient(1,0) > 0 do return width.checked_step(base,42,34); fi
    return 3;
}
ATTO
run_contract_case "$tmp/html-width.atto" 42
nm --defined-only "$tmp/contract.o" | grep -Eq '[[:space:]]atto_mini_fn_[0-9]+_checked_step$'
nm --defined-only "$tmp/contract.o" | grep -Eq '[[:space:]]atto_mini_fn_[0-9]+_octet_width$'
echo 'MINI_CANONICAL_HTML_WIDTH_PASS'

# The entry ABI remains unchanged while the canonical capacity helper takes five arguments.
cat > "$tmp/budget-growth.atto" <<'ATTO'
import module budget_growth_v2 as growth from core.budget_growth_v2;
pub fnc main():int{
    if growth.plan(4,4,1,5,8) != -1 do return 1; fi
    if growth.plan(9223372036854775807,9223372036854775807,1,9223372036854775807,9223372036854775807) != -1 do return 2; fi
    return growth.plan(4,4,1,8,12)+34;
}
ATTO
run_contract_case "$tmp/budget-growth.atto" 42
nm --defined-only "$tmp/contract.o" | grep -Eq '[[:space:]]atto_mini_fn_[0-9]+_plan$'
echo 'MINI_CANONICAL_BUDGET_GROWTH_PASS'

cat > "$tmp/u32-endian.atto" <<'ATTO'
import ns u32_endian as bytes from core.u32_endian;
pub fnc main():int{
    if bytes.u32_low8(305419896) != 120 || bytes.u32_lane1(305419896) != 86 || bytes.u32_lane2(305419896) != 52 || bytes.u32_lane3(305419896) != 18 do return 1; fi
    if bytes.u32_pack_le(120,86,52,18) != 305419896 || bytes.u32_pack_be(18,52,86,120) != 305419896 do return 2; fi
    if bytes.u32_pack_be(-1,-1,-1,-1) != 4294967295 || bytes.u32_lane3(4294967296) != 0 do return 3; fi
    return 42;
}
ATTO
run_contract_case "$tmp/u32-endian.atto" 42
nm --defined-only "$tmp/contract.o" | grep -Eq '[[:space:]]atto_mini_fn_[0-9]+_u32_pack_le$'
echo 'MINI_CANONICAL_U32_ENDIAN_PASS'

# A dynamic invalid count reaches the checked-error path, even through a pure call.
printf '%s\n' 'fnc shift(int a,int b):int{return a <<< b;} fnc main():int{return shift(1,64);}' > "$tmp/shift-range.atto"
run_contract_case "$tmp/shift-range.atto" 99
for source in 'fnc main(int a):int{return a <<< 64;}' 'fnc main(int a):int{return a >>> -1;}'; do
  if printf '%s\n' "$source" | "$compiler" emit-object > "$tmp/shift-denied.o" 2> "$tmp/shift-denied.err"; then
    echo "unexpected constant shift success" >&2; exit 1
  fi
  test ! -s "$tmp/shift-denied.o"
  grep -F 'constant shift count outside 0..63' "$tmp/shift-denied.err"
done
echo 'MINI_CHECKED_SHIFT_RANGE_PASS'

printf '%s\n' 'fnc main():int{int x=42;int y=x;drop! x;return y;}' > "$tmp/drop.atto"
run_contract_case "$tmp/drop.atto" 42
for bad in 'fnc main():int{int x=1;drop! x;return x;}' \
           'fnc main():int{int x=1;drop! x;drop! x;return 0;}' \
           'fnc unused():int{int x=1;drop! x;return x;} fnc main():int{return 0;}'; do
  if "$compiler" emit-object <<< "$bad" > "$tmp/drop.o" 2> "$tmp/drop.err"; then exit 1; fi
  test ! -s "$tmp/drop.o"
  grep -q '^E_MINI_OWNERSHIP' "$tmp/drop.err"
done
echo MINI_SCALAR_LIFETIME_PASS

# The default bootstrap must never silently substitute the host ABI.
if "$compiler" emit-object --target=aarch64-unknown-none < "$tmp/drop.atto" > "$tmp/bare.o" 2> "$tmp/bare.err"; then
  exit 1
fi
test ! -s "$tmp/bare.o"
grep -q '^E_MINI_TARGET' "$tmp/bare.err"

printf '%s\n' 'fnc main():int{int x=21;int a=copy! x;int b=take! x;int c=move! b;return a+c;}' > "$tmp/transfer.atto"
run_contract_case "$tmp/transfer.atto" 42

# int, i64 and int64 are one type: each spelling emits the same object.
for name in int i64 int64; do
  printf 'fnc f(%s a, b: %s): %s { return a + b; }\npub fnc main(): %s { %s x = 40; const %s y = 2; return f(x, y); }\n' \
    "$name" "$name" "$name" "$name" "$name" "$name" > "$tmp/width-$name.atto"
  "$compiler" emit-object < "$tmp/width-$name.atto" > "$tmp/width-$name.o"
  cmp "$tmp/width-int.o" "$tmp/width-$name.o"
  run_contract_case "$tmp/width-$name.atto" 42
done
for name in int32 uint64 boolean; do
  if printf 'pub fnc main(): %s { return 1; }\n' "$name" | "$compiler" emit-object > "$tmp/width.o" 2> "$tmp/width.err"; then exit 1; fi
  test ! -s "$tmp/width.o"
  grep -qx ".*E_MINI_TYPE: unsupported primitive type $name" "$tmp/width.err"
done
for invalid in 'return x;' 'drop! x;return y;' 'int z=move! x;return z;'; do
  if "$compiler" emit-object <<< "fnc main():int{int x=1;int y=take! x;$invalid}" > "$tmp/move.o" 2> "$tmp/move.err"; then exit 1; fi
  test ! -s "$tmp/move.o"
  grep -q '^E_MINI_OWNERSHIP' "$tmp/move.err"
done
echo MINI_SCALAR_TRANSFER_PASS
