# SMT ownership obligations

- `ownership_exclusivity.smt2`: bounded shared/mutable loan counts and moved/dropped owner exclusion.
- Expected result: `unsat` for the asserted invariant-violation query over mathematical integers.
- Assumptions: shared loans are in [0,128], mutable/moved/dropped flags are Boolean, and mutation/drop/move state is represented by one owner.
- Scope: abstract state invariant only. This does not prove the Rust verifier refines the model, lexical lifetime inference, CFG joins or destructor correctness.
- Execution status for the current Mini head: NOT_EXECUTED (no Z3 binary/receipt available).
