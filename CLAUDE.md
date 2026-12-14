# Sessionary agent guidance

## Project

Sessionary is a local Rust CLI that inventories Codex and Claude Code
sessions, generates standalone HTML reports, and serves a local Paths app.
Targets: Linux and Windows, with portable foundations for macOS.

- `crates/sessionary`: library, CLI, embedded HTML/CSS/JavaScript.
- `xtask`: project tooling using the published `rustbase-xtask` crate.
- `e2e/tests`: real-browser tests using synthetic session fixtures.
- Node.js and Playwright are development tools, not runtime requirements.
- Optional loopback Rust server; no Node runtime, deployment or updater.

Read `docs/design.md` for data semantics. Template provenance lives in
`.template-sync.toml`; maintain published shared libraries upstream.

## Collaboration

When asking a question, stop and wait for an explicit answer. Silence is
not consent. Never choose an answer or proceed on a timeout.

**Write plainly.** Narrate meaningful work and distinguish verified
behavior from assumptions. Preserve unrelated work and keep commits scoped.

Collection is local and read-only. Never fetch Git remotes. Only explicit
web-app removal/restore operations may move conversation files in agent
stores. A path-table or session-details Move to Trash click authorizes an
immediate move; Move selected to Trash authorizes selected sessions or the
sessions selected through overview path rows. Checkboxes and
Select Missing only change the selection.
There are no marking or removal-review workflows. Permanent deletion requires
confirmation and is restricted to Sessionary trash. Shared provider
indexes/databases and related histories must remain untouched. Never commit
real sessions, transcripts, reports, credentials, machine names, personal
home paths or Git remotes. Use synthetic fixtures.
Treat titles, paths and Git metadata as private user data. Escape metadata
in HTML and prevent terminal control sequences in human-readable output.

## Development

External tools and their CI versions are listed in
[README development prerequisites](README.md#development-prerequisites).

```bash
cargo xtask check
cargo xtask test [filter]
cargo xtask clippy
cargo xtask fmt [--check]
cargo xtask validate --check
cargo xtask coverage
cargo xtask dupes
cargo xtask doc
cargo xtask canon-check
cargo xtask records-check
cargo xtask scripts-check
cargo xtask audit
cargo xtask deny
cargo xtask e2e
```

Never use raw `cargo test` or `cargo clippy`; use xtask. The project root
is already the working directory. Do not wrap commands in a root `cd` or
use `git -C` for this repository.

First-time browser-test setup:

```bash
npm ci
npx playwright install chromium
```

Node.js 22+ is required for development browser tests only. The CLI works
without Node. `scripts/e2e.sh` and `build.ps1` are thin wrappers.

Full validation checks dependency age, formatting, canon, records, executable
scripts, duplication, Clippy, rustdoc, licenses, Rust tests, coverage, browser
interactions and security advisories. A partial run must name every skipped
gate. Keep the 90% overall and 85% per-file coverage floors, zero warnings,
6% pooled duplication and 12% per-crate duplication limits.

The Claude Stop hook parses its JSON payload through `cargo xtask stop-check`
and runs only formatting, Clippy, documentation and tests when Rust changed.
A successful stop is not full validation. Only a true stop-hook-active
Boolean suppresses a recursive run; malformed payloads fail closed.

## Coding Standards

Rust edition 2024; workspace warnings denied and unsafe code forbidden.
Use typed library errors and anyhow at the CLI boundary. Keep business
logic in the library. Document public items, prefer `&str` parameters,
use Debug formatting for arguments in diagnostics, and wrap code and prose
at 80 columns. Avoid duplicated rules; link to their canonical home.

### Test-Driven Development

For behavior, including new helpers or modules with logic, write and run a
failing test first, implement the smallest correction, then refactor green.
Only pure data declarations with derived traits and no behavior may land
with tests as one unit. Test observable behavior and consequential edges.

Use synthetic stores and temporary Git repositories. Browser tests must
exercise search, filters, keyboard sorting and inert rendering of hostile
metadata. Browser-check UI changes before calling them complete.

## Definition of Done

Relevant tests, type checking and full validation must pass. Exercise UI
changes in a real browser, inspect the diff, and complete the mandatory
three-reviewer pass before committing. Report material limitations.

## Commits and releases

Every commit follows `.agents/skills/commit/SKILL.md` for Codex or `/commit`
for Claude. The shared canonical procedure is
`.claude/commands/commit.md`. It stages only intended files, invokes the
mandatory review below, verifies the reviewed index/HEAD pair, then commits.
Use actual agent/model metadata and the configured public-safe identity.
Do not amend or push unless the task authorizes it.

### Mandatory review before every commit

Run Artisan, Red Team and Fresh Reader as separate agents, sequentially,
for every commit, including docs, workflows and release bookkeeping.
Follow `.claude/commands/review.md` for immutable staged snapshots, current
briefs, cold Fresh Reader context, fixes, validation and convergence limits.
Stop before committing if a reviewer cannot run or a blocker remains.
Self-review and a previous whole-repository audit do not replace this pass.

The code review and workflow retrospective are different. The retrospective
runs after commit through `.claude/commands/retrospect.md`; its skip rule is
canonical there. No review fix becomes a separate commit inside a pass.

`/commit` does not bump versions. `/release` owns version changes and
annotated tags and must run the same mandatory review before bookkeeping.
Version source: `crates/sessionary/Cargo.toml`. Keep a Changelog in
`CHANGELOG.md`; never mark unshipped behavior as a breaking removal.

## Dependency policy

Do not adopt a registry version younger than 14 days or a yanked version
without a stated, reviewed justification. Prefer aged compatible versions;
security repairs may require explicit exceptions. Check age before building:

```bash
cargo xtask dep-age cargo PACKAGE VERSION
cargo xtask dep-age npm PACKAGE VERSION
cargo xtask dep-preflight
cargo xtask dep-age-check
```

The normal gate checks lockfile changes against the base commit. Record
exceptions with reasons and expiry in `.dep-age-allow`, committed and pushed
on the base branch before adoption. A waiver in the adopting change cannot
waive itself. Temporary local overrides use `SESSIONARY_DEP_AGE_ALLOW`;
CI reads the same maintainer-set variable. Never silently waive a failure.
Audit timeout overrides use `SESSIONARY_AUDIT_TIMEOUT_SECS`.

Run `cargo xtask deny` for license/source restrictions and standalone
`cargo xtask audit` to confirm advisory checks completed. Inside validation,
an unavailable advisory database may degrade to a warning; do not describe
that as a clean audit. Generate attribution for the actual CLI package:

```bash
cargo xtask licenses --package sessionary --out target/licenses/
```

Follow `docs/developer/dependency-policy.md` for the bootstrap audit record.
