# Cargo lockfile policy

This is a binary compiler: commit Cargo.lock after generation/review using the pinned toolchain. CI then uses --locked. Record rustc -Vv, cargo -V, target triple and lockfile SHA. Release builds must never resolve an uncommitted dependency graph.
