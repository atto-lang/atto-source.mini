# Ownership

Implement the canonical Atto ownership contract. Track owner identity, move state, shared/mutable loans, pinning, region lifetime, closure capture, foreign handles and cleanup obligations. Reject use-after-move, overlapping mutable access, escaping borrows, invalid drop, unproven cycle reclamation and borrow-across-suspension before native IR. Kani/SMT models supplement, not replace, executable tests.
