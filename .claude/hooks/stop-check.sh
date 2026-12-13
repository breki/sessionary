#!/usr/bin/env bash
# The Rust command parses the payload and runs the fast subset:
# format, Clippy, documentation and tests. Full validation also runs
# coverage, duplication, licensing, dependency age and browser tests.
set -euo pipefail
cargo xtask stop-check || exit 2
