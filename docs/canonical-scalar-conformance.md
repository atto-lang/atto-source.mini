# Canonical scalar conformance subset

Mini accepts the canonical scalar entry syntax pub fnc main(): int and selected cases pinned from atto-lang/atto-common-source/contracts/atto-scalar-v1/cases.json. Supported cases include canonical addition, precedence, parentheses, signed i64 boundaries and compile-time rejection of constant add/subtract/multiply overflow. The manifest remains NOT_EXECUTED until exact-head Mini CI performs these tests.

Upstream cases requiring local bindings, pure function calls or multiple function declarations remain unsupported. The parser is still a bootstrap subset and is not claimed to be a reused copy of the canonical frontend. The percent operator is rejected because the upstream scalar contract removes modulo syntax.
