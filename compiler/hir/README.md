# HIR

Resolved Atto semantics after parsing and name/type resolution. Preserve source locations, nominal type identity, effects, visibility, generic substitutions, checked arithmetic and ownership intent. HIR validation is separate from parsing; backend code must never infer semantics from untyped syntax.
