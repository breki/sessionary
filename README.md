# Sessionary

**Find where you left off.**

A local inventory of Codex and Claude Code conversations, with searchable,
sortable HTML reports showing activity and unfinished Git work.

## Use

Requires stable Rust and Git for repository inspection. No model API key,
account, daemon, Node.js or application server is needed to run Sessionary.

```bash
cargo install --path crates/sessionary --locked
sessionary list
sessionary list --json
sessionary list --provider codex
sessionary report
sessionary report --output sessions.html --force
```

Open `sessions.html` directly in a browser. It contains all its assets and
works offline. Use search, provider and uncommitted-work filters; activate
column headings with the keyboard to sort. Existing files are replaced only
with `--force`. New report files are owner-readable/writable on Unix.

Use `--no-git` to skip repository checks. Store roots can be overridden with
`--codex-home` and `--claude-home`, before or after a subcommand. Defaults
honor `CODEX_HOME`, `CLAUDE_CONFIG_DIR` and the user's home directory.
`report --output -` emits HTML to stdout.

## What it shows

- Provider, session ID and provider title; unnamed sessions remain explicit.
- Last observed conversation activity, normalized to UTC in text/JSON and
  shown in the browser's local timezone in HTML.
- Created date, conversation-file size and separate user/assistant counts.
- Working directory, current worktree/branch and historical recorded branch.
- Staged, modified, untracked and conflicted file counts.
- Ahead/behind counts against locally recorded upstream refs. No fetch runs.
- Archived Codex sessions, missing directories and partial-scan diagnostics.
- Copyable resume commands for safe provider IDs; nothing is executed by HTML.

Live process state is **unknown**. Stored history does not prove a session
is running, idle, waiting, or ended. Git counts belong to a worktree and do
not identify which session made a change. The HTML report is a snapshot.

## Discovery and limits

Reads Codex `sessions/`, `archived_sessions/` and `session_index.jsonl`, and
Claude `projects/` JSONL histories and `sessions-index.json` metadata. It
excludes subagent/sidechain histories. Titles come from metadata, not copies
of message bodies. An index timestamp is used only when no transcript
activity exists, with its source labeled explicitly.

Created is the earliest recorded conversation timestamp, or an earlier
creation timestamp from the session index. It can be later than the real
start when history is incomplete. Unknown dates remain unknown.

Session size is the logical byte size of discovered top-level conversation
files, including duplicate saved copies. It excludes shared indexes, caches,
subagent histories and external attachments; it is not filesystem block
allocation. HTML shows readable units with exact bytes on hover, and JSON
and text expose bytes directly. Message counts use the newest conversation
file for duplicate session IDs, exclude tool-only records, and deduplicate
message IDs when present. Partial scans may undercount messages.

Directory status distinguishes missing paths, inaccessible paths, paths that
are no longer directories and existing directories, even with `--no-git`.
An existing directory alone does not establish that it is a Git worktree.

Provider-owned formats can change. Malformed, unreadable, unsupported, or
oversized records produce warnings while preserving other results. JSONL
records and index files are limited to 8 MiB each; nested store directories
are bounded and internal symlinks are not followed. Missing provider stores
are treated as empty. Windows, WSL and VMs have separate stores; run inside
the environment whose sessions you want to inspect.

Exit codes: `0` complete, `1` command/output failure, `2` partial inventory.
With exit `2`, JSON and HTML still contain the collected sessions and
warnings. Git inspection failures are recorded per session.

## Privacy

All collection is local. There is no telemetry or remote aggregation. Agent
stores are read-only. Reports contain private metadata and should remain
local and outside version control. Development and browser tests use only
synthetic fixtures; real histories and machine configuration are never
committed.

## Development

### Development prerequisites

Full validation requires stable Rust with the `rustfmt`, `clippy` and
`llvm-tools-preview` components, Git, Node.js 22+ and the development tools
below. These are development prerequisites; running Sessionary needs none
of these external quality tools or Node.js.

| Tool | Version used by CI | Purpose |
| --- | --- | --- |
| cargo-llvm-cov | 0.9.1 | Rust coverage |
| code-dupes | 0.2.1 | Duplication checks |
| cargo-audit | 0.22.2 | Rust advisory checks |
| cargo-deny | 0.20.2 | License and source checks |
| Playwright / Chromium | Root package-lock.json | Browser report tests |

The existing installation commands for Rust components, coverage,
duplication and audit tools are in the **Install Rust**, **Install gate
tools** and **Install cargo-audit** steps of
[the release workflow](.github/workflows/release.yml). The **Install
cargo-deny** step of [the CI workflow](.github/workflows/ci.yml) records its
installation command. Those workflows and this table share the same pins.
Browser dependencies and Chromium are set up with the commands below.

```bash
npm ci
npx playwright install chromium
cargo xtask validate --check
```

Node.js 22+ and Playwright are development-only browser-test tools. The
runtime UI is plain embedded HTML/CSS/JavaScript. There is no Axum/Svelte
stack, deployment tooling or self-updater. Quality gates come from the
published rustbase-xtask crate. See CLAUDE.md for prerequisites and workflow.

Every commit requires Artisan, Red Team and Fresh Reader in sequence through
the canonical commit procedure. Dependency versions follow the 14-day policy
with explicit reviewed exceptions; see docs/developer/dependency-policy.md.

## Template and license

Based on the public [rustbase template](https://github.com/breki/rustbase),
with exact provenance in `.template-sync.toml`. MIT; see [LICENSE](LICENSE).
