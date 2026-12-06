# Cranelift backend

Use cranelift-object, not cranelift-jit. Pin all Cranelift crates to one release and audit the resolved graph. Emit relocatable objects; native linking is a separate phase. Cranelift IR verification is necessary but not sufficient: verify Atto semantics before lowering and execute linked guests afterwards. Initial target: Linux x86_64.
