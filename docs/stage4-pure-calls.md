# Stage 4 — pure scalar function calls

Mini now parses multiple top-level scalar function declarations and resolves named calls against a complete function table. Each function remains pure: its only supported statements are ordered scalar local initializers followed by a return expression. Calls have signed-i64 parameters and signed-i64 results. Unknown targets and arity mismatches are rejected in HIR.

HIR builds a call graph and rejects recursive cycles and call depth above 32. This conservative policy gives the current native stack ABI a statically bounded call depth. MIR emits `Call { function, argc }`, preserves left-to-right argument evaluation, and verifies target index, arity and operand-stack effects. Cranelift declares all functions before emission, emits the entry as `atto_mini_eval`, emits helpers with local linkage, and uses the same checked status/output-pointer ABI for every function. A failed callee propagates its exact status and leaves the caller's output unpublished.

This stage supports direct pure calls, not indirect calls, closures, function values, external FFI, recursion, exceptions or side effects. The function-depth bound is not yet a total stack-byte proof; native frame sizes and platform stack limits still need explicit budgeting.

## End-to-end guest obligations

The native gate links and executes a two-argument helper call with expected exit 42. A second guest overflows inside a helper; the callee returns status 1, each caller propagates it unchanged, and the freestanding process shim exits with its runtime-error code 99. Both cases remain NOT_EXECUTED until the exact Mini head receives a runner and the guest processes actually execute.
