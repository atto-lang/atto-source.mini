# CPU cache locality and single-threaded scheduler parity

The shared scheduling references are [atto-spec #603](https://github.com/atto-lang/atto-spec/pull/603), [merged threading contract #95](https://github.com/atto-lang/atto-spec/pull/95), [NUMA proposal #537](https://github.com/atto-lang/atto-spec/pull/537), [LLVM reference #1932](https://github.com/atto-lang/atto-source.llvm/pull/1932). Only the non-actor requirements below apply to Mini.

## Mini scope

**No actors, no supervisors, no Atto Theatre, and no tenant VMs.** Actor isolation, supervisor lifecycle, mailbox delivery, CONTROL progress and two-actor benchmarks belong to actor-capable distributions. Record these cases as outside Mini’s scope. They are neither successful Mini tests nor pending features.

## Current execution

The scalar AOT guest runs synchronously. Mini Core must start no workers or event loop. Reject unsupported scheduler options before guest execution. Test with scalar calls, checked arithmetic and negative import cases.

## Future non-actor concurrency

If Mini gains optional tasks, enforce at most one guest-executing thread per mutable memory space in single-threaded mode. Include callbacks and shared aliases in that limit. Preserve cancellation, cleanup, FFI pins and ownership rules. Reject conflicting policies before execution.

If implemented, normalize `--single-threaded`, `--max-threads-per-space=1` and `--mode=single-threaded` before startup. A single-threaded AOT policy cannot be relaxed at runtime. Host I/O may enqueue events without touching guest storage.

For any future parallel mode, keep placement within authorized domains, bound locality searches and maintain fair global progress. Test stale topology, pinned lanes, duplicate execution, extra threads and cancellation with non-actor tasks. Report measured placement, migrations, cache misses and latency separately from semantic correctness.

The shared reference plan prefers the last carrier, then same-core, L2, LLC, NUMA and remote peers. Build immutable plans outside the hot path and avoid allocation during scheduling. The reference alternates three locality batches with one global sweep, considers up to 63 candidates across at most 512 lanes and covers every peer within 4(n−1) valid opportunities for stable span n. This is a fairness target, not a timing guarantee. Affinity grants no ownership rights or permission to move memory.

Record the exact source revision, artifact digest, target and executed cases in [platform conformance](https://github.com/atto-lang/atto-platform-conformance). Queued, skipped and zero-step jobs remain unexecuted. Track CLI policy in [atto-cli #3](https://github.com/atto-lang/atto-cli/issues/3).
