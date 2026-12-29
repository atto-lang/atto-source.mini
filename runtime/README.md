# Runtime

**No actors, no supervisors, no Atto Theatre, and no tenant VMs.**

Runtime components are optional, capability-minimal and individually linkable. A freestanding scalar guest may need no runtime. Core must not start workers or an event loop. No tracing collector, managed host, actor scheduler, mailbox, supervisor or actor transport. Process zero-GC requires instrumentation of the complete deployed process and linked dependencies.

## Scalar guest checks

CI checks the complete adopted library inventory against independently reviewed
content hashes and runs the upstream dependency closure check. When adding a
unit, review its dependencies before extending the inventory in
`ci/audit_library_profile.py`.

Before running a Linux fixture, CI inspects its unstripped ELF for dynamic
loading, unresolved symbols and definitions outside the Mini scalar ABI.
The four-argument test probe alone may include its local C helper. These
checks cover visible linkage. They cannot detect arbitrary inlined behavior
or certify process-wide zero GC.
