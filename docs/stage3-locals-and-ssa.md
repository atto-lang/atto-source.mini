# Stage 3 — ordered scalar locals and SSA MIR slots

The restricted frontend now accepts type-first local declarations (`int x = ...;`) and typed constants (`const int x = ...;`) before the final return. Initializers are evaluated in lexical declaration order. A binding becomes visible only after its initializer, so self-reference, forward-reference, duplicate names and parameter shadowing are rejected. Assignment/rebinding is not yet supported; locals are single-assignment in this stage.

AST records local references by index. HIR adds typed local declarations and lowers each initializer with only earlier locals visible. MIR emits `StoreLocal` once and `LoadLocal` only after initialization. Its verifier checks slot range, read-before-init, double initialization, stack underflow, final stack shape and resource limits. Cranelift maps the slots to SSA `Value` handles; it does not allocate guest heap objects for these locals. The existing constant folder preserves local-store order and can propagate constant initializers without losing dynamic local loads.

This is not yet ownership or borrow checking: there are no references, moves, borrows, drop glue or mutable assignment. Direct pure function calls and multiple function declarations remain unsupported.
