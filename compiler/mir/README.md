# MIR

Make control flow, moves, borrows, storage lifetimes, error edges and cleanup explicit. Model early return, ? propagation, throw/raise and destructors as explicit edges. Every path leaving an ownership scope accounts for every live owned resource exactly once. Verify MIR before Cranelift lowering.
