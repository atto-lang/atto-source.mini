#!/usr/bin/env bash
set -euo pipefail
deps="$(cargo tree -e normal)"
if grep -Eiq 'cranelift-jit|wasmtime|llvm-sys|inkwell|^.*(gc|garbage.collect|boehm|mmtk|gchandle).*v[0-9]' <<<"$deps"; then
  echo "forbidden JIT/LLVM/managed-GC dependency detected" >&2
  exit 1
fi
# Mini bootstrap deliberately has no unsafe Rust. Native platform assembly is
# separately audited and is not part of the compiler's Rust source.
if grep -R -nE '\bunsafe\b' src --include='*.rs'; then
  echo "unsafe Rust requires an explicit reviewed exception" >&2
  exit 1
fi
echo "PROFILE_DEPENDENCY_AUDIT_PASS (dependency-name heuristic; not proof of process zero-GC)"
