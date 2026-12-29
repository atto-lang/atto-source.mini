#!/usr/bin/env bash
set -euo pipefail
for path in Cargo.toml src/main.rs compiler/frontend/README.md compiler/ownership/README.md compiler/codegen/cranelift/README.md verification/smt/checked_add_i64.smt2 verification/tla/ResourceLifecycle.tla; do test -f "$path"; done
# Keep the distribution boundary visible before any feature descriptions.
head -n 5 README.md | grep -Fxq '**No actors, no supervisors, no Atto Theatre, and no tenant VMs.**' || {
  echo "Mini README must open with all four runtime exclusions" >&2
  exit 1
}
python3 -m unittest discover -s ci -p 'test_library_profile.py'
python3 ci/audit_library_profile.py
packages="$(cargo tree -e normal --prefix none --format '{p}')"
if grep -E '^(cranelift-jit|wasmtime|wasmtime-runtime|llvm-sys|inkwell|gc|gc-arena|bacon_rajan_cc|mmtk|boehm-gc|bdwgc|java_gc|dotnet-gc) v' <<<"$packages"; then
  echo "forbidden JIT/LLVM/managed-GC package in normal dependency graph" >&2
  exit 1
fi
for crate in cranelift-codegen cranelift-frontend cranelift-module cranelift-native cranelift-object; do
  grep -Eq "^${crate} v" <<<"$packages" || { echo "required Cranelift component missing: $crate" >&2; exit 1; }
done
if grep -R -nE '(^|[^[:alnum:]_])unsafe[[:space:]]*\{' src --include='*.rs'; then
  echo "unsafe Rust block requires a reviewed exception" >&2
  exit 1
fi
echo "PROFILE_DEPENDENCY_AUDIT_PASS (not a process zero-GC certification)"
