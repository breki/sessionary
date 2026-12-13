---
description: Run the complete Sessionary validation pipeline
---

Run `cargo xtask validate --check` from the repository. This runs the shared
Rust gates and the project's real-browser report tests. Setup requirements
and quality thresholds are in `CLAUDE.md` under **Development**.

Read `target/validate.log` for the step summary and failed-command hint.
Repeat a failing gate directly while iterating. A changed artifact needs
its affected checks rerun; an unchanged one can reuse a verified result.
Do not describe skipped checks or an unavailable advisory database as a
complete clean validation. Do not change thresholds to make a run pass.
