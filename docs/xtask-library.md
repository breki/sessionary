# Shared quality gates

Sessionary inherits rustbase-xtask from its rustbase template snapshot.
The shared library lives in crates/rustbase-xtask. Project-specific settings
live in xtask/src/helpers.rs; command dispatch lives in xtask/src/main.rs.

Use cargo xtask check, test, clippy and validate. The inherited quality gates
cover formatting, tests, coverage, duplication, licensing, dependency age,
documentation and frontend checks. See CLAUDE.md for the full workflow.

The library retains its upstream name and license. Use .template-sync.toml
and the template-sync workflow to incorporate future upstream improvements.
