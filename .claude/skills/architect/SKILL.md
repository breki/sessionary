---
name: architect
description: Sessionary structure and local-only architecture
---

# Architecture

Read `CLAUDE.md` and `docs/design.md` first.

The Rust library in `crates/sessionary/src` discovers provider histories,
normalizes metadata, collects current Git status and renders reports. The
CLI is thin argument/output handling. JSON and HTML use the same inventory.

Provider parsing is separated from filesystem discovery and Git subprocesses.
The report embeds plain CSS and JavaScript; all imported data is escaped
text. It makes no external requests. There is no runtime frontend toolchain
or server. Browser tests live in `e2e/tests` and use synthetic stores.

Project tooling lives in `xtask`; shared gates are a published dependency.
Use `cargo xtask validate --check` for the complete pipeline. The Stop hook
runs only the fast subset described in `CLAUDE.md`.

Every commit requires the three reviewers through the canonical commit
procedure, even for documentation-only changes. See `CLAUDE.md` under
**Mandatory review before every commit**.
