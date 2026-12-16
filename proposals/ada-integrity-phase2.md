# Minimal high-integrity profile

Non-normative proposal. Tracks #10. Depends on atto-lang/atto-spec#859 and atto-lang/atto-formal-verification#115.

Keep proof tooling host-side. Reuse existing Mini type system and allocation restrictions. Reject unsupported profile capabilities at compile time; do not silently downgrade.

## Acceptance matrix

| Case | Status |
|---|---|
| range-boundary | NOT_EXECUTED |
| static-contract | NOT_EXECUTED |
| fixed-point-rounding | NOT_EXECUTED |
| allocation-budget | NOT_EXECUTED |
| interrupt-admission | NOT_EXECUTED |
| no-runtime-solver | NOT_EXECUTED |

Reference: https://ada-rapporteur-group.github.io/ARM/Ada_2022/RM-D-13.html
