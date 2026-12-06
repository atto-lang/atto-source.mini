# Runtime

Runtime components are optional, capability-minimal and individually linkable. A freestanding scalar guest may need no runtime. Core must not start workers or an event loop. No tracing collector, managed host, actor scheduler, mailbox, supervisor or actor transport. Process zero-GC requires instrumentation of the complete deployed process and linked dependencies.
