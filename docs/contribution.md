# Contribution and evidence

Follow organization AGENTS.md, branch protections, review requirements and holds. Keep PRs scoped; merge only after authenticated approval, overlap audit and exact-head material tests.

Do not bypass private-source export authorization. A carrier may test mirrored private source only after explicit authorization of exact source tree and destination. Verify every blob SHA, path, mode and root tree SHA. The carrier's own token cannot read a private source repository across organizations.

Report passed/failed/unsupported/not_executed. Zero-step jobs are not executed. Resolve conflicts semantically, preserve intended behavior, then rerun integration tests on the resolved SHA.
