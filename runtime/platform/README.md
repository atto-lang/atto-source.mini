# Platform runtime

Target-specific process entry, syscall/OS adapters and ABI shims. Each target needs independent linker, startup, stack alignment, unwind/abort, TLS, filesystem and permission evidence. Current stage-0 assembly is Linux x86_64 only.
