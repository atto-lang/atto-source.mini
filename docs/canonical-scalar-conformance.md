# Canonical scalar conformance subset

Mini accepts canonical pub fnc main(): int syntax and selected hash-pinned cases from atto-lang/atto-common-source/contracts/atto-scalar-v1/cases.json. Supported scope includes addition, precedence, parentheses, signed i64 boundaries and compile-time rejection of constant add/subtract/multiply overflow. The manifest remains NOT_EXECUTED until exact-head Mini CI executes these cases.

Local bindings, pure calls and multi-function declarations remain unsupported. The percent operator is rejected because the shared scalar contract removes modulo syntax. This is a restricted bootstrap parser, not a direct copy of the complete canonical frontend.
