---
description: Apply advisory-backed dependency repairs with explicit waivers
---

Run standalone `cargo xtask audit` and read each actual advisory. Establish
whether the affected code is reachable, and choose the smallest compatible
safe version. This is a local CLI with development-only browser tooling;
there is no remote deployment to inspect.

Follow `CLAUDE.md` under **Dependency policy**. Prefer an aged safe version.
If the repair is younger than 14 days, record the version, advisory, reason
and expiry in `.dep-age-allow`. A new waiver must be committed and pushed on
the base branch before its adoption change. Both commits require the full
three-reviewer pass; keep the exception visible. Respect task authorization
before any push. Never infer approval from silence.

Apply targeted Rust/npm updates, check newly resolved transitive versions,
then run full validation and standalone audit. Generate attribution for the
sessionary package. Report which findings were repaired and any remaining
warnings or limitations; never call an incomplete audit clean.
