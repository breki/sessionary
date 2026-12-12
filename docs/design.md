# Initial design

Sessionary helps developers find existing AI agent conversations and the
unfinished work associated with their local repositories.

## Scope

- Discover existing Codex and Claude Code sessions without a launch wrapper,
  subscription changes, or model API calls.
- Provide a CLI inventory, JSON output and a self-contained HTML report.
- Search, sort and filter reports offline, without external assets or a CDN.
- Optionally serve a refreshing view on loopback.
- Target Linux and Windows first; retain portable foundations for macOS.
- Operate within the environment where invoked. WSL and VMs have separate
  stores; crossing those boundaries requires a future explicit option.
- No central server, fleet collector, remote session control, or dependency
  on another dashboard application.

## Collection

Provider adapters normalize stable session IDs, provider, title or fallback
preview, working directory, last conversation activity and available lifecycle
evidence. Verify storage formats against supported installed versions. Handle
unknown or malformed records without silently claiming a complete inventory.

Resolve directories to repositories and worktrees. Query each distinct
worktree once using machine-readable Git output. Collect current branch,
staged, modified, untracked and conflicted counts, and optionally ahead/behind
counts against locally recorded upstream refs. Do not fetch automatically.

## Semantics

- Git status belongs to a worktree; it does not attribute edits to sessions.
- Current branch and branch recorded with historical activity are distinct.
- Conversation activity is separate from scan time and process liveness.
- Running, waiting, idle and ended require evidence; otherwise show unknown.
- Missing or inaccessible working directories remain visible in reports.
- Every snapshot shows its generation time. Upstream counts may be stale.
- A future cache is optional; the first version requires no daemon.

## Privacy and output safety

- Read only the metadata needed; do not copy transcripts into reports or logs
  by default.
- Treat titles, previews, paths and Git remotes as private information.
- Keep runtime caches and generated reports out of version control.
- Use synthetic fixtures with generic repositories and relative paths.
- Escape untrusted strings in HTML and safely serialize embedded data.
- Bind optional web serving to loopback by default. Never expose arbitrary
  filesystem paths or execute commands from report content.
- Resume commands must be shell-aware and copied deliberately, never run
  automatically from imported session metadata.

## Implementation order

1. Define normalized metadata and synthetic fixtures.
2. Implement and test Codex and Claude discovery adapters.
3. Add repository/worktree resolution and Git status collection.
4. Implement list and JSON output with explicit partial-scan diagnostics.
5. Generate accessible, searchable and sortable standalone HTML reports.
6. Add optional local serving and incremental scanning if useful.
