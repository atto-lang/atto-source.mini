# Optional non-actor concurrency

Future opt-in capability only: OS threads, atomics, locks, futures, channels and async I/O. Mini Core starts no threads or scheduler. Requires a defined memory model, cancellation/cleanup protocol, fairness tests and model checking. Never add actor mailboxes or supervision.
