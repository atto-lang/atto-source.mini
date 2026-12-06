# Stage 2 — runtime-variable checked arithmetic

Accepted shape: `fnc main(a:int, b:int) -> int { return expression; }`, with up to four uniquely named i64 parameters. Expressions support parameter references, signed i64 literals, unary minus, parentheses and +, -, *, /, %. This remains a narrow bootstrap grammar, not the canonical Atto frontend.

Cranelift emits a native object exporting `atto_mini_eval`. ABI: one i64 per declared parameter followed by an i64 output pointer; return i32 status 0 success, 1 checked overflow, 2 divisor zero. The output is written only on success. `MIN / -1` is reported as overflow; `MIN % -1` returns zero without executing the trapping machine instruction.

Tests link the generated object with freestanding Linux x86_64 assembly callers. The harness passes runtime values, checks success and overflow/divisor-zero statuses and verifies failed calls leave the output sentinel unchanged. This is genuine runtime-variable native code, but not a command-line guest ABI, full Atto, ownership implementation or process-zero-GC proof.
