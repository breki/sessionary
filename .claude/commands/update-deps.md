---
description: Upgrade Rust and browser-test dependencies under the cooldown
---

1. Read `CLAUDE.md` under **Dependency policy** and inspect the manifests and
   lockfiles. Scope the requested updates; do not blanket-update unrelated
   packages or change the project's architecture.
2. Query candidates with `cargo xtask dep-age cargo PACKAGE --latest-aged`
   or `cargo xtask dep-age npm PACKAGE --latest-aged`. Keep compatible
   release lines and reject yanked versions. Review any necessary exception.
3. For Rust, use scoped `cargo update -p PACKAGE --precise VERSION`; run
   `cargo xtask dep-preflight` before compiling newly resolved dependencies.
   For browser tooling, run `npm install PACKAGE@VERSION --save-dev` from
   the repository root. Non-runtime npm tools live in root package.json.
4. Check every newly resolved transitive version with `cargo xtask
   dep-age-check`, not just the direct candidates. If a necessary exception
   is new, commit and push its justified waiver through the mandatory review
   workflow first, then adopt the version in a separate reviewed commit.
   Follow the user's existing authorization before pushing.
5. Run full validation, standalone audit, and attribution generation for
   package sessionary. Fix regressions without weakening checks.
6. Use `/commit`; it runs all three reviewers. Report versions, exceptions,
   tests and any remaining advisory warnings. Do not release automatically.
