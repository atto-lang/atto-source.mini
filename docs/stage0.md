# Stage 0 — superseded native executable witness

Stage 0 accepted only a literal-return main function. Stage 1 replaced that grammar with bounded constant expressions; Stage 2 now lowers runtime parameters and checked arithmetic. This document is retained as historical bootstrap context only. None of these narrow grammars is the canonical Atto frontend.

The current Linux x86_64 object exports `atto_mini_eval`: one i64 per source parameter followed by an output pointer, returning an i32 status. The freestanding zero-parameter startup shim passes a valid stack output slot, checks the status, then exits with the low eight bits of the result. This is a test ABI, not the final process/argument/error ABI.

The native harnesses are release gates, not certified results until exact-head CI executes them.
