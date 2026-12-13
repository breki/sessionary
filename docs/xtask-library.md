# Shared quality gates

Sessionary uses the published rustbase-xtask crate from crates.io.
The dependency is pinned in xtask/Cargo.toml. Shared-library source and its
tests belong in the upstream rustbase repository, not this workspace.
Project-specific settings live in xtask/src/helpers.rs; command dispatch
lives in xtask/src/main.rs.

Use cargo xtask check, test, clippy and validate. The inherited quality gates
cover formatting, tests, coverage, duplication, licensing, dependency age,
documentation and browser-report checks. See CLAUDE.md for the full workflow.

The unused rustbase-updater is not a dependency. Add its published crate
only when Sessionary implements a concrete self-update mechanism.

Use .template-sync.toml and the template-sync workflow to incorporate
future upstream tooling improvements. Upgrade the shared crate through the
normal dependency-update and review workflow.
