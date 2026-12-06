# Atto Mini

**Minimal native engine — Just Atto. Nothing extra.**

Atto Mini is the actor-free, strict native AOT distribution of AttoLang. It uses Rust for the compiler and Cranelift for native object generation. It targets small downloads, low startup latency and deterministic ownership-based memory management.

## Non-negotiable architecture

- Sealed full guest AOT: compile, link and execute a native program without runtime source compilation, JIT, interpreter, executable patching or implicit dynamic fallback. The compiler itself is not part of the guest.
- Zero guest tracing GC, with process zero-GC as a separate mandatory release gate for the supported native distribution. Use explicit ownership, borrowing, deterministic destruction and bounded allocation; do not admit unverified managed foreign runtimes.
- No actor syntax admission, scheduler, mailbox, supervision, actor heaps, placement, actor transport or actor hot loading. Reject actor-dependent code before executable IR; do not emulate actors with threads.
- Preserve canonical non-actor Atto semantics, including checked arithmetic, ownership-bang operations, types, errors, effects and capabilities. Unsupported features fail closed.
- No mandatory event loop or worker threads; optional non-actor concurrency is a later separately verified capability, not part of the initial core.
- Keep runtime and compiler dependencies separate. Use Cranelift object emission and a native linker at build time; no Cranelift/JIT libraries in guest executables. No LLVM dependency.
- Reuse compatible frontend/lowering components with atto-source.cranelift and atto-source.rs rather than silently developing an incompatible dialect.

## Evidence and current status

Current compiler milestone: a restricted Linux x86_64 Cranelift AOT bootstrap accepts `main` with up to four signed-i64 parameters and checked runtime arithmetic (+, -, *, /). It emits an object exporting a status/output-pointer ABI. The parser accepts canonical pub fnc main(): int scalar entry syntax and selected hash-pinned scalar fixtures. Typed HIR and verified stack MIR are explicit stages; ordered single-assignment integer locals now lower through HIR/MIR; direct pure scalar calls now lower through explicit MIR Call instructions; recursive call graphs are rejected until a bounded recursion ABI exists. A bounded ownership/loan ledger is implemented and unit-tested as stage-5 groundwork; it is not yet connected to source syntax or CFG analysis. Full frontend reuse, source-level ownership/borrow checking and deterministic destruction remain future work. No zero-GC implementation, full-language AOT guest or performance result has yet been certified. The initial implementation must start with actual standalone native guest execution and negative tests, then expand capability-by-capability. See [implementation roadmap](https://github.com/atto-lang/atto-source.mini/issues).

Record compiler/source/fixture SHA, toolchain, target, artifact hash, executed guest results, linkage and memory evidence. Zero-step CI is NOT_EXECUTED. Distinguish no tracing collector from no allocations; prove deterministic cleanup, bounded failure and no managed dependency before claiming process zero-GC. Measure compressed distribution, cold compile, cold startup, RSS, binary size and throughput separately.

## Shared contracts

- [atto-spec](https://github.com/atto-lang/atto-spec)
- [atto-common-source](https://github.com/atto-lang/atto-common-source)
- [atto-target-profiles](https://github.com/atto-lang/atto-target-profiles)
- [atto-platform-conformance](https://github.com/atto-lang/atto-platform-conformance)
- [atto-compilers-parity-testing](https://github.com/atto-lang/atto-compilers-parity-testing)
- [atto-source.cranelift](https://github.com/atto-lang/atto-source.cranelift)
- [Organization governance](https://github.com/atto-lang/.github/blob/main/AGENTS.md)
- [AOT and zero-GC policy](https://github.com/atto-lang/.github/blob/main/docs/AOT_ZERO_GC_DYNAMISM_POLICY.md)

All feature and performance statements are targets until supported by exact-head evidence.
