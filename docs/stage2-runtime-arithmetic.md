# Stage 2 — runtime-variable checked arithmetic

Accepted function shape: `fnc main(a:int, b:int) -> int { return expression; }`, with up to four unique signed-i64 parameters. Expressions support parameter references, signed literals, unary minus, parentheses, addition, subtraction, multiplication, division and remainder. This is a restricted bootstrap grammar, not the canonical Atto frontend.

Cranelift emits an object exporting `atto_mini_eval`: one i64 per declared parameter followed by an i64 output pointer; return i32 status 0 success, 1 checked overflow, 2 divisor zero. The output is written only after the full expression succeeds. Signed MIN / -1 is overflow. Signed MIN % -1 returns zero without executing the trapping machine remainder instruction.

Native freestanding test callers supply runtime values and verify successful results, overflow and divisor-zero status, unchanged output sentinels on errors, multiplication overflow and the MIN % -1 edge. This is genuine runtime-variable native AOT code. It is not yet a process CLI ABI, full Atto implementation, ownership implementation or process-zero-GC proof.

## Process entry

The zero-parameter Linux smoke executable uses `runtime/linux_x86_64_start.S`. It passes a valid output pointer to `atto_mini_eval`, checks the returned status, and exits using the low eight bits of the result. Parameterized source functions are tested through freestanding assembly callers that supply runtime i64 arguments. This is a test ABI only; argument parsing, process error propagation and the portable target ABI remain future work.


See [native ABI contract](native-abi.md) for status values and required output-pointer preconditions. The current output pointer is trusted by generated code; it is not a memory-safe untrusted-caller interface.
