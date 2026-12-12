# Red Team review log

Open findings from the baseline repository audit. These inherited tools
were reviewed statically; destructive cleanup and deployment were not run.

---

### rt-2026-12-12-cache-root-link

**Category:** Security / unintended deletion (P1)

`xtask/src/clean_cache.rs` checks links below the cleanup directory but not
the directory or its path components. A linked incremental directory can
redirect deletion outside the workspace. Reject linked roots/components and
add Unix symlink and Windows junction regression tests before using this
command. Open; not repaired by the dependency/workflow correction.

### rt-2026-12-12-stop-hook-boolean

**Category:** Validation bypass (P2)

`.claude/hooks/stop-check.sh` skips validation whenever the input contains
the stop-hook-active key, including a false value. Parse the Boolean and
test true, false, absent and malformed input. Open.

### rt-2026-12-12-deploy-recovery

**Category:** Failed deployment recovery (P2)

`xtask/src/deploy.rs` advertises rollback but overwrites artifacts without
retaining both previous versions through health verification. A failure only
retries starting the service. Implement real recovery or remove remote
deployment tooling from this local-only application. Open.

### rt-2026-12-12-dev-port-cleanup

**Category:** Wrong processes terminated (P2)

`scripts/kill-servers.sh` hardcodes the default development ports while the
other launchers support per-project overrides. It can stop another project's
servers. Resolve configured ports through the shared helper and test the
resolved values without terminating real processes. Open.

### rt-2026-12-12-deployment-guide

**Category:** Documentation correctness (P2)

`docs/deployment.md` expects remote HTTP access despite the service's
loopback bind, confuses soft and hard memory limits, and omits the matching
annotated release tag and clean-tree prerequisites. Align the guide with the
service and release guard, or remove unused deployment guidance. Open.
