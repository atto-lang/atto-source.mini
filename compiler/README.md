# Compiler

The compiler owns the source-to-object trust boundary. Mandatory order: parse -> resolve -> type/effect check -> ownership check -> typed HIR -> MIR with explicit cleanup -> verify backend IR -> emit object -> link. Sealed AOT admits only statically closed code. No runtime source compilation, JIT, interpreter fallback, eval, unbounded reflection or executable mutation. Failed validation emits no object. Current src/main.rs remains a bounded literal-return stage-0 witness; these folders describe intended ownership, not completed modules.
