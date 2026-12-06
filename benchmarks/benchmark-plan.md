# Benchmark plan

Workloads: minimal guest startup; arithmetic-heavy kernel; branch/call kernel; allocation+cleanup; strings/collections; filesystem/stdout; optional concurrency only after implemented. Capture compiler build, compile/link time, executable bytes, cold startup distribution, RSS and throughput separately. Compare equivalent workloads and include variance. Never publish target values as measured results.
