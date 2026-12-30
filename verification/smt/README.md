# SMT ownership obligations

- `ownership_exclusivity.smt2`: bounded shared/mutable loan counts and moved/dropped owner exclusion.
- Expected result: `unsat` for the asserted invariant-violation query over mathematical integers.
- Assumptions: shared loans are in [0,128], mutable/moved/dropped flags are Boolean, and mutation/drop/move state is represented by one owner.
- Scope: abstract state invariant only. This does not prove the Rust verifier refines the model, lexical lifetime inference, CFG joins or destructor correctness.

## RV64 checked arithmetic

Run `z3 verification/smt/rv64_overflow_i64.smt2` from the repository root.
An `unsat` result excludes disagreement for the modeled addition,
subtraction, negation and multiplication overflow predicates. Addition,
subtraction and negation use exact 65-bit intermediates. The multiplication
check assumes correct signed high and low halves and covers every pair of
halves. The model does not prove compiler instruction selection. The
freestanding ABI suite separately exercises emitted machine code.
