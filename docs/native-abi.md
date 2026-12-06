# Mini stage-2 native object ABI (Linux x86_64 bootstrap)

This document describes the temporary stage-2 test ABI, not a stable public ABI.

## Export

Every emitted object defines:

    i32 atto_mini_eval(i64 p0, ..., i64 pN, i64* output)

There are zero to four signed-i64 source parameters. The output pointer is the final ABI argument. On initial Linux x86_64 this follows the platform native C calling convention.

## Status

| Value | Meaning |
|---:|---|
| 0 | Success; output slot has been written exactly once |
| 1 | Signed overflow, including i64::MIN / -1 |
| 2 | Division or remainder by zero |

On nonzero status, generated code does not write the output slot. i64::MIN % -1 is defined as zero and bypasses the trapping machine remainder instruction.

## Caller preconditions

The caller MUST pass a non-null, writable, naturally aligned pointer to at least 8 bytes of storage. The storage must remain valid for the duration of the call and must not alias inaccessible or concurrently-mutated memory. The current bootstrap does not dynamically validate pointer provenance, bounds or writability; violating these preconditions can fault or cause undefined behavior at the process level.

Assembly tests use stack-local, 16-byte-aligned output slots and sentinel values to check that error returns do not publish partial results.

## Security and compatibility boundary

This is a trusted native ABI, not a sandbox, capability boundary or portable FFI contract. The object contains native machine code and must only be linked/executed as trusted compiler output. No stable ABI or cross-platform compatibility promise is made.
