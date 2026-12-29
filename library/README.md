# Standard library

Reuse shared Atto portable APIs where possible. Keep OS-specific implementation behind target modules and capabilities. Link only referenced components.

## Filtered shared-source adoption

**No actors, no supervisors, no Atto Theatre, and no tenant VMs.**

The current bootstrap ships one pinned scalar unit, `core.identity`. Reject
direct or transitive dependencies on excluded services. Distributed, scientific,
time-series and hot-load modules remain outside Mini’s shared library profile.

Select a dependency-closed subset using the shared profile resolver, vendor
with the lock and sync tool, and run `check-profile --backend mini` from a
separately trusted, clean checkout. CI supplies `ATTO_COMMON_TOOL_ROOT` and
`ATTO_COMMON_TOOL_COMMIT` independently of the library lock.

Distribution admission is independent of Deno-style I/O permissions. Build
permissions are ceilings; runtime flags narrow authority and cannot expand the
sealed executable or introduce excluded modules. Actual host I/O authorization
and flags-2-env parity remain separate implementation and conformance gates.

The source lock must use the independently approved tool/profile revision; the lock cannot choose an alternate policy snapshot. Mini outputs use the canonical `library/<layer>/...` mapping, never an alias or shadow root.

## First scalar import

The compiler accepts one typed import, `import fnc identity from core.identity;`. It parses the pinned shared source through the scalar frontend. Other modules, aliases and package imports are unsupported. There is no filesystem fallback.

Before pruning, Mini validates every function. It retains direct calls reachable from the entry point and checks remapped function indices, stack depth and arity. This assumes a single root without callbacks, initialization or indirect calls. The Linux tests inspect symbols and execute direct and transitive imports. The cross-target harness executes the transitive case on AMD64 and emulated AArch64.
