# Standard library

Reuse shared Atto portable APIs where possible. Keep OS-specific implementation behind target modules and capabilities. Link only referenced components.

## Filtered shared-source adoption

**No actors, no supervisors, no Atto Theatre, and no tenant VMs.**

The current bootstrap ships five pinned scalar units, `core.identity`,
`core.perf_ids`, `core.html_text_width_v1`, `core.budget_growth_v2`, and
`core.u32_endian`. The capacity policy returns a proposed capacity based on
length, current capacity, additional demand, limit and transient budget.
The byte-lane functions pack and unpack unsigned 32-bit values using signed
64-bit scalar representations. `PerfIds` exposes the four
general core probe IDs. Actor-only probe IDs are excluded. The HTML sizing
module provides integer octet widths and checked capacity stepping without
writer, allocator, or I/O effects.
Reject direct or transitive dependencies on excluded services. Distributed, scientific,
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

## Registered scalar imports

The scalar compiler accepts one registered import per file. Public functions come from the pinned shared source. These equivalent examples
belong in separate programs.

```atto
import fnc identity from core.identity;
import fnc identity as id from "core.identity";
import ns identity as lib from 'core.identity';
```

The last spelling exposes `lib.identity(42)`. Import the named probe-ID
module with `import module PerfIds as probes from core.perf_ids;`, then
call `probes.map_set()` or another registered member. The module binds its
members through the selected namespace, and unused members are pruned from
the native image. The same named-module form exposes
`html_text_width_v1.octet_width`, `html_text_width_v1.checked_step`, and
`budget_growth_v2.plan`. Use `import ns u32_endian as bytes from core.u32_endian;`
for functions such as `bytes.u32_pack_le(1, 2, 3, 4)`. The alias
replaces the original binding. Namespace imports accept `namespace`, `ns` or
the default kind.
The subset excludes alias paths, package lookup and filesystem fallback.

| Layer | Mini admission |
| --- | --- |
| core | Only reviewed, dependency-closed freestanding units. Currently identity, probe IDs, HTML text sizing, capacity growth policy, and u32 byte lanes. |
| alloc | Requires an explicit allocator provider. None is registered yet. |
| std | Requires a hosted target and registered units. None are shipped yet. |

The shared hosted-std profile is a target for Mini. Its catalog is not
a list of implemented units. Freestanding targets reject hosted imports.
Build and runtime permission flags cannot introduce a provider.

The native CI gate checks the layer graph and canonical source bytes,
then executes the platform v2 import corpus. See the [layer rules](https://github.com/atto-lang/atto-spec/blob/a37ca67490aa21c9ea5ccad0811dcfed49fb30c8/language/core-alloc-std-libraries-v1.md)
and [v2 selectors](https://github.com/atto-lang/atto-spec/blob/a37ca67490aa21c9ea5ccad0811dcfed49fb30c8/language/static-imports-v2.md).

Before pruning, Mini validates every function. It retains direct calls reachable from the entry point and checks remapped function indices, stack depth and arity. This assumes a single root without callbacks, initialization or indirect calls. The Linux tests inspect symbols and execute direct and transitive imports. The cross-target harness executes the transitive case on AMD64 and emulated AArch64.
