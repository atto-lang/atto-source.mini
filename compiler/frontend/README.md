# Frontend

Own lexer, parser, AST, source spans, import resolution and diagnostics. Reuse canonical Atto grammar and shared frontend components; do not create a permanent Mini dialect. Enforce input/token/nesting/path budgets, deterministic diagnostics, symlink and package-boundary policy. Actor syntax and actor-dependent imports are rejected before HIR/MIR code generation.
