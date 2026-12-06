# TLA+

`OwnershipLoans.tla` models a bounded set of owner slots and loan IDs. It has Create, shared/mutable borrow, end-borrow, move and drop transitions. The configuration uses two owner slots and two loan IDs.

Invariants:
- `TypeOK`: owner states, loan kinds and active-loan set stay in their finite domains.
- `NoMutableAlias`: an owner never has more than one active mutable loan.
- `MutableExcludesShared`: an exclusive mutable loan excludes every other shared or mutable loan on that owner.
- `MovedOrDroppedUnloaned`: moved, dropped and uninitialized owners have no live loans.

The model is intentionally small and models a straight-line ledger. It does not model source parsing, branch/loop control-flow joins, inferred lexical regions, drop glue or compiler-to-model refinement. TLC execution status for the current Mini head: NOT_EXECUTED (no TLC binary/receipt available).
