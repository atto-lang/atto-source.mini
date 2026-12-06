# Stage 1 — checked constant-expression AOT witness

`fnc main() -> int { return expression; }` is the only admitted function shape.

The bounded expression grammar includes signed decimal i64 constants, unary minus, parentheses, addition, subtraction, multiplication, division and remainder with conventional precedence and left associativity. Every operation is evaluated with checked signed-i64 semantics before Cranelift object emission. Overflow, division/remainder by zero, out-of-range literals, unsupported names/operators, trailing tokens and resource-budget violations fail compilation and emit no object.

The expression is compile-time evaluated and the resulting i64 is emitted as a native Cranelift object. **This is not runtime-variable arithmetic lowering** and does not establish general Atto syntax, ownership or full-language AOT. It is a bounded frontend/evaluator witness and a stepping stone toward shared typed HIR/MIR and native checked-operation lowering.

The grammar must converge on the canonical Atto frontend rather than grow into a competing dialect. Target remains Linux x86_64. The freestanding entry returns the low eight bits through the Linux process exit ABI, solely for smoke tests and not as the final Atto process/error ABI.

Run `cargo test --locked`, `cargo build --locked --release`, then `bash ci/test_stage0.sh`. Promote only after actual exact-head test execution.
