# Sessionary

**Find where you left off.**

A local inventory of Codex and Claude Code conversations, with searchable,
sortable HTML reports showing activity and unfinished Git work.

## Use

Requires stable Rust and Git for repository inspection. No model API key,
account, daemon, Node.js or application server is needed to run Sessionary.

```bash
cargo install --path crates/sessionary --locked
sessionary serve
sessionary list
sessionary list --json
sessionary list --provider codex
sessionary report
sessionary report --output sessions.html --force
```

`sessionary serve` opens a loopback-only app on the Paths overview.
The overview and each path detail page show total session counts and logical
conversation-file sizes. Filters show how many sessions are visible while
retaining overall totals. Unknown file sizes are labeled explicitly.
Open a path for a sortable session table, with current branch and local
change counts above it. Numeric columns are right-aligned, and the app and
offline report follow system light/dark settings.

Use row checkboxes or the header checkbox to select/deselect visible paths
or sessions. Select Missing checks visible missing-path rows, and Select
older than 7 days checks sessions by last activity. Adjust the selection,
then use Move selected to Trash. A row or session detail page also offers
Move to Trash. These actions move conversation files immediately; close
selected sessions in their providers first. Paths marked Missing are
rechecked before overview removal. Sessionary does not detect live processes.
There are no Keep/Review/Cleanup marks or removal-review steps. Old saved
marks are ignored and do not block removal.

Trash offers Restore and a separately confirmed Delete permanently action.
Moves update the loaded inventory without a full rescan. Only top-level
conversation files move, including duplicate saved copies. Shared provider
indexes/databases, subagent histories and attachments remain intact; provider
history menus may retain entries. This is not complete provider-side erasure.
Trash retains content and disk usage until permanently deleted. Incomplete
inventories block removal, and interrupted operations retain recovery data.

Click a session title for a dedicated page: conversation on the left,
metadata on the right, with normal page scrolling and stacked columns on
narrow screens. The default preview is the last 10 user/assistant messages;
choose 1–100. Tool output and reasoning are omitted, images use placeholders,
and shortened messages or incomplete excerpts are labeled. Text is read
locally on demand and is never added to inventory caches or reports.

Reloads/restarts reuse a private `inventory.json` snapshot in `~/.sessionary`
(override with `serve --state-dir PATH`). The app shows its scan time.
Refresh inventory discovers additions/deletions, parses only changed files,
rereads provider indexes, and refreshes directory/Git status. Loading shows
live counts and blocks controls until completion or error. Missing, damaged
or incompatible caches rebuild automatically; delete the cache while the
app is stopped to force a fresh scan. Legacy decisions files remain unused.

Paths, session details, filters, sorting and Trash support direct loads,
Back/Forward, copied links and new tabs. Older Sessions links redirect to
Paths or session details. Return links retain path filters and sorting. URLs
include a random credential in their fragment; do not share them. They
require the current server token and port, which can change on restart.
One instance may own each state/provider store. Metadata APIs require the
token; mutations additionally require same-origin JSON. No external assets
or network services are used.

Use `serve --no-open` to print the authenticated URL without opening it, or
`serve --port PORT` for a fixed loopback port. Stop with Ctrl+C.

Open `sessions.html` directly in a browser. It contains all its assets and
works offline. Use search, provider and uncommitted-work filters; activate
column headings with the keyboard to sort. Existing files are replaced only
with `--force`. New report files are owner-readable/writable on Unix.

Use `--no-git` to skip repository checks. Store roots can be overridden with
`--codex-home` and `--claude-home`, before or after a subcommand. Defaults
honor `CODEX_HOME`, `CLAUDE_CONFIG_DIR` and the user's home directory.
`report --output -` emits HTML to stdout.

## Download CI builds

Open the latest successful [CI run](https://github.com/breki/sessionary/actions/workflows/ci.yml)
and download an artifact from the run's **Artifacts** section:

| Artifact | Platform |
| --- | --- |
| `sessionary-windows-x86_64` | Windows x64, static C runtime |
| `sessionary-linux-x86_64` | Linux x64, static musl executable |
| `sessionary-macos-arm64` | Apple Silicon Mac |
| `sessionary-macos-x86_64` | Intel Mac |

Extract the artifact download, then extract the archive inside it. Each
archive includes the executable, project license, third-party notices and
this README. A SHA-256 checksum is included beside each archive. CI builds
are retained for 30 days; version tags publish archives to
[GitHub Releases](https://github.com/breki/sessionary/releases) after release
gates pass. Builds are unsigned; macOS builds are not notarized.

On Windows, open PowerShell in the extracted directory and run:

```powershell
.\sessionary.exe serve
```

On Linux or macOS, run `./sessionary serve`. No Rust, Node.js or separate
web assets are needed. A browser displays the UI; Git must be on `PATH` for
repository status, or use `--no-git` to skip it. The executables use their
platform's system APIs; Windows builds target Windows 10 or later.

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

All collection is local. There is no telemetry or remote aggregation.
Inventory/report commands are read-only. Web-app removal and restore require
explicit actions; permanent deletion requires confirmation and acts only
on trash.
Reports contain private metadata and should remain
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
runtime UI is plain embedded HTML/CSS/JavaScript. The optional Rust HTTP
server binds only to loopback. There is no deployment tooling or self-updater.
Quality gates come from the
published rustbase-xtask crate. See CLAUDE.md for prerequisites and workflow.

Every commit requires Artisan, Red Team and Fresh Reader in sequence through
the canonical commit procedure. Dependency versions follow the 14-day policy
with explicit reviewed exceptions; see docs/developer/dependency-policy.md.

## Template and license

Based on the public [rustbase template](https://github.com/breki/rustbase),
with exact provenance in `.template-sync.toml`. MIT; see [LICENSE](LICENSE).
