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
- Directory status is a filesystem check independent of Git. A missing
  recorded subdirectory does not prove that the entire repository was
  deleted; an existing directory does not prove it is a Git worktree.
- Created time is the earliest observed conversation timestamp, including
  session metadata, or an earlier index creation timestamp. Never substitute
  a filesystem modification time or index last-activity time for creation.
- Size sums logical bytes of discovered top-level conversation files for
  each session ID, including duplicate saved copies. Shared indexes, caches,
  subagents and external attachments are excluded. This is not allocated
  filesystem space. An unreadable size remains unknown.
- Message counts describe the selected newest conversation file, not the
  sum of duplicate copies. Count Codex response-item messages and Claude
  user/assistant records with conversational text or image content. Exclude
  tool-only records and Codex event mirrors. Deduplicate IDs when available;
  records without IDs are counted individually. Partial reads can undercount.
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

## Implemented baseline and future work

The baseline implements local discovery, title enrichment, normalized activity,
Git snapshots, text/JSON output and accessible standalone HTML reports.
Live serving, process-state hooks and incremental scanning remain future work.
The report uses plain embedded CSS/JavaScript, not a frontend framework.
