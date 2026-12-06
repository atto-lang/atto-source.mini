# Sealed full AOT

All admitted guest code, generic instances, dispatch targets and continuations are known at build time. Forbid eval, runtime source compilation, JIT, interpreter fallback, arbitrary code injection, unbounded reflection, unmanifested plugins and dynamic loading. Any future authenticated precompiled-module loading requires a separate ABI/capability policy and is outside this profile. Manifest source tree, compiler, target, ABI, link inputs, capabilities and artifact digest. Unsupported features fail before executable output.
