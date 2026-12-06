# Verification strategy

Combine executable tests, static invariants, Kani, SMT, TLA+ and sanitizer-backed native stress. State assumptions, bounds and source revision. A model proof is not automatically an implementation proof; connect obligations to code-level tests and review.

## Current ownership milestone

`src/ownership.rs` contains a bounded straight-line event verifier for owner creation, move, shared/mutable borrowing, access through loans, end-borrow and drop. It is not yet source-language ownership checking. Current scalar `i64` values remain Copy; references, move syntax, lexical lifetimes, CFG joins and drop glue are not admitted.

The corresponding SMT-LIB and TLA+ models are at `verification/smt/ownership_exclusivity.smt2` and `verification/tla/OwnershipLoans.tla`. Both are authored but NOT_EXECUTED on the recorded head. Do not report a solver proof until a pinned solver run records the exact source revision, version, configuration and complete transcript.
