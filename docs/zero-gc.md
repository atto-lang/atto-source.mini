# Zero-GC policy

## Claims
- No tracing GC: no tracing collector manages guest objects.
- Zero guest tracing-GC: host runtimes may still allocate/collect.
- Process zero-GC: the deployed process has no tracing collector or hidden managed allocation path.

Mini targets process zero-GC for its certified native profile; the current scalar bootstrap is not certified.

## Obligations
1. No GC/managed runtime dependency in resolved graph or linked artifact.
2. Explicit allocation/deallocation with overflow-safe layout and alignment.
3. Exactly-once cleanup on normal/error/abort/cancellation paths.
4. No hidden allocator/collector through FFI or native dependencies.
5. Allocation instrumentation, leak checks and stress guest execution.
6. Bounded allocator models plus sanitizer testing.
7. Exact source/toolchain/artifact hashes in evidence.

Reference counting alone is insufficient for cycles. Prevent cycles statically, use region ownership, or define a separately verified deterministic cycle protocol.
