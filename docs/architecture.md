# Atto Mini architecture

Mini is the actor-free native AOT distribution of AttoLang. Rust implements the compiler; Cranelift emits native objects. Semantics remain aligned with atto-spec and shared compiler components.

## Trust boundaries
1. Source is untrusted: enforce byte/token/nesting/path budgets.
2. Validate typed HIR/MIR.
3. Ownership/lifetime and capability rules are compile-time gates.
4. Verify Cranelift IR before object emission.
5. Link only explicit objects/runtime components.
6. Manifest source/compiler/target/linked dependencies.

## Exclusions
**No actors, no supervisors, no Atto Theatre, and no tenant VMs.**

This is a permanent distribution boundary across the frontend, generated objects, linked runtime and standard library. Mini excludes actor spawning, mailboxes, supervision trees, Theatre orchestration and per-tenant virtual machines. Reject code requiring those services before object emission. A build option, library dependency or host adapter must never supply them implicitly.

Mini also excludes JIT compilation, interpreters, eval, runtime source compilation, hidden dynamic loading and tracing GC. Future optional non-actor concurrency must respect the same boundary.

## Zero-GC terminology
Zero guest tracing-GC means no tracing collector for guest objects. Process zero-GC is stronger: no tracing collector/hidden managed allocator across compiler, runtime and linked libraries. Native OS services and FFI dependencies must be disclosed. Deterministic ownership alone proves neither memory safety nor absence of leaks.
