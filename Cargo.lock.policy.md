# Cargo lockfile policy

Mini is a binary compiler. Commit Cargo.lock; ordinary CI and release builds must use --locked and must never regenerate the dependency graph. Deliberate dependency updates require a reviewed lockfile diff, dependency profile audit, unit tests and linked native guest tests.

The initial committed lockfile was recovered from the exact qualified native build: Rust/Cargo 1.100.1, Linux x86_64, SHA-256 5f251fe3ed8cecffd1e6595ddda1bae356d9512fc4a537531bef84c432ce8e4b. CI records the compiler version and lockfile identity. The lockfile alone is not a reproducible-binary or zero-GC certification.
