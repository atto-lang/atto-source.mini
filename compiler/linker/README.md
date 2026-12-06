# Linker

Link only compiler-produced objects, explicitly selected runtime components and reviewed native libraries. Produce a manifest with source tree hash, compiler/version, target, toolchain, object hashes, linked dependencies and capabilities. Sealed AOT forbids interpreter/JIT fallback, runtime source compilation and unmanifested dynamic loading. Static linkage alone does not prove process zero-GC.
