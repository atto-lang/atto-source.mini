# Stage 0 — uncertified native executable witness

Stage 0 admitted only a literal-return main function. Stage 1 supersedes that grammar with a bounded checked constant-expression parser. Neither is the canonical parser or a claim of whole-language AOT. Runtime-variable arithmetic, allocation, ownership, imports, effects, permissions, async, FFI and actors remain unsupported. The temporary grammar must be replaced with reusable canonical frontend components before expanding language support.

Linux x86_64 only. The compiler emits a Cranelift relocatable object to stdout; build tooling links a tiny freestanding process entry, so the resulting guest executable requires neither the compiler nor a dynamic loader. Exit status is the low eight bits of the signed literal, solely for this witness. The Linux syscall entry is not a general language panic or error ABI.

```sh
cargo generate-lockfile
cargo test --locked
cargo build --locked --release
bash ci/test_stage0.sh
printf 'fnc main() -> int { return 42; }\n' | target/release/atto-mini emit-object > guest.o
cc -c runtime/linux_x86_64_start.S -o start.o
ld -static -z noexecstack -o guest start.o guest.o
./guest
```

The CI bootstrap resolves pinned direct dependencies and records its lockfile digest. A reviewed, committed lockfile and reproducible toolchain are mandatory before release. The native checks cover checked constant-expression values and rejected/overflowing input, inspect linked dependencies, and print fixture/artifact hashes. They are not a proof of zero GC for a general runtime. No claim until exact-head jobs actually execute and pass.

Next: canonical frontend extraction, runtime checked arithmetic and callable lowering, a separately reviewed minimal allocator/ownership runtime, strict process-zero-GC evidence, and shared parity receipts. Do not add JIT or actor dependencies.
