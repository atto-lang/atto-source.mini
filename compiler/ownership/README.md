# Ownership ledger (stage 5 groundwork)

`src/ownership.rs` provides a bounded straight-line ownership/loan event verifier for non-Copy owner identities. It models available, moved and dropped owner states; shared and exclusive mutable loans; direct and loan-mediated access; and the restriction that move/drop require no outstanding loans. It has explicit limits (64 owners, 128 loans, 1,024 events) and rejects invalid IDs and repeated transitions.

The current frontend only admits signed-i64 expressions, which are Copy. This ledger is an independently tested ownership core, **not yet wired to source-level `rt take` / `rt borrow` syntax, typed reference values, branch joins, lifetimes or drop glue**. The language parser must continue to reject unsupported ownership syntax. Before the ledger is used for source admission, add a typed non-Copy value path, lexical region identities, CFG dataflow joins and source-to-MIR refinement tests.

Tests cover multiple shared readers, one exclusive mutable loan, read/write permissions, use-after-move, double move, move/drop while borrowed, alias conflicts and loan-owner identity. The SMT-LIB and TLA+ files state corresponding abstract invariants; no solver execution is claimed in this commit.
