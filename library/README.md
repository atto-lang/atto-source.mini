# Standard library

Reuse shared Atto portable APIs where possible. Keep OS-specific implementation behind target modules and capabilities. Link only referenced components.

## Filtered shared-source adoption

Mini consumes canonical modules selected from the shared profile; it does not
shadow actor, distributed, scientific, time-series or hot-load modules. The
current bootstrap intentionally ships no Atto library sources. CI rejects
unlocked library files, stale inventory, legacy sources, and unreviewed variants.

Once actual module resolution is implemented, select a dependency-closed subset
using the shared profile resolver (atto-common-source PR #408/#411), vendor with
the existing lock and sync tool, and run `check-profile --backend mini` from a
separately trusted, clean, immutable tool checkout. The Mini CI inventory guard
requires `ATTO_COMMON_TOOL_ROOT` and `ATTO_COMMON_TOOL_COMMIT` once a lock exists.
The CI workflow must supply a reviewed tool revision before enabling adoption;
this draft does not pin an unmerged upstream PR or claim guest import support.

Distribution admission is independent of Deno-style I/O permissions. Build
permissions are ceilings; runtime flags narrow authority and cannot expand the
sealed executable or introduce excluded modules. Actual host I/O authorization
and flags-2-env parity remain separate implementation and conformance gates.

The source lock must use the independently approved tool/profile revision; the lock cannot choose an alternate policy snapshot. Mini outputs use the canonical `library/<layer>/...` mapping, never an alias or shadow root.

## First scalar import (candidate; stacked on inventory guard)

The compiler admits the single v2 typed import `import fnc identity from core.identity;`. It parses the exact pinned public shared source with its existing scalar frontend, resolves the call in HIR and emits through the existing MIR/native object path. All other import forms remain unsupported, including actor/scientific paths, aliases and packages; no filesystem fallback. The guest fixture must link and return 42, and negative fixtures must emit no object. The candidate now pins the merged shared-profile revision on common-source main; native execution is still required. No native execution is claimed until real CI runs. The scalar MIR now performs direct-call reachability elimination after validating all functions.

The scalar MIR now verifies every function before pruning, retains the transitive direct-call closure of the single exported entry, remaps function indices and re-verifies stack/arity metadata. It must not be generalized to hosted providers until initialization, cleanup, callback and indirect-edge roots are modeled. Native symbol inspection is required for the unused import optimization. These candidate tests are not yet executed.

Native codegen uses the active Cranelift FunctionBuilder's mutable function reborrow when declaring a callee; directly borrowing the original context while the builder owns that borrow is invalid. Exact native compilation remains required.
