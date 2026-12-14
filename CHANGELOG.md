# Changelog

## [Unreleased]

### Added

- Sortable Git status in the Paths overview, with shared worktree change
  counts and locally recorded unpushed commits in compact badges with
  detailed hover text. Prominent session storage
  totals and vibrant violet/blue system light and dark themes.

- Paths overview row/header checkboxes, Select Missing and a separate Move
  selected to Trash action. Show selected path/session counts and recheck
  directories recorded as Missing before removal.

- Immediate Move to Trash on session details, returning to the originating
  list. Path-table checkboxes, seven-day inactivity selection and bulk
  moves to recoverable Trash, retaining inventory completeness checks.

- On-demand recent conversation previews for Codex and Claude sessions,
  with adjustable counts, deep links, speaker/timestamp labels and bounded
  local reads that keep transcript text out of inventory caches.

- Private inventory snapshots for fast app reloads and restarts, with
  per-file parser reuse on refresh, current index/Git checks and cache
  reconciliation after trash/restore.

- Paths page with exact working-directory grouping, counts, sortable session
  tables and immediate per-row moves to recoverable trash.
- Deep links for pages, paths, filters, sorting and individual session/trash
  details, including direct loads, Back/Forward and authenticated fresh tabs.

- Loopback web app (`sessionary serve`) with Paths browsing and
  immediate individual/bulk conversation-file removal to recoverable private
  trash, restore without overwrite, and confirmed permanent trash deletion.
  Shared provider indexes/databases and related histories remain intact.

- Sessionary project scaffold based on rustbase, with local-only scope
  and privacy requirements.
- Local Codex and Claude session discovery, Git worktree snapshots, text and
  JSON inventories, and offline searchable, sortable HTML reports with
  keyboard-accessible resume commands.
- Show session storage size, earliest recorded creation date, user and assistant
  message counts, directory availability, and distinct provider badge colors.
- Downloadable self-contained Linux x64, Windows x64, and Apple Silicon/Intel
  macOS executables from CI, with licenses and SHA-256 checksums. Version-tagged
  builds publish to GitHub Releases after release gates pass.

### Changed

- Replace Sessions/triage, saved marks, notes and removal review with the
  Paths/Trash workflow. Show total session counts and logical bytes on
  Paths overview and detail pages, retaining totals while filtering.

- Put select/deselect-all-visible in the path table header, with a mixed
  state for partial selections.

- Default conversation previews to the last 10 user/assistant messages.

- Open sessions on a dedicated, deep-linked page with conversation on the
  left, metadata on the right and document scrolling. Stack columns
  on narrow screens and preserve list context in return links.

- Serve the local app scripts in one embedded request to avoid parallel
  deferred-script startup stalls observed in Firefox.

- Show shared current-branch and local-change stats above path session
  tables, retaining historical recorded branches per row. Right-align numeric
  table headers and cells, including session sizes.
- Follow the system light/dark setting throughout the local app and offline
  report, including live theme changes without reloading.

- Prepare moves using selected-file metadata, then confirm with scoped
  identity/content checks, and
  update affected sessions after trash/restore without a full inventory scan.

- Stream live session/file counts and Git-check progress during inventory
  loading.

- Show blocking progress during inventory loading, refreshes and mutations;
  restore controls after success or failure. Compact the local workspace by
  removing promotional copy and replacing large summary cards with counts.

- Keep the runtime CLI-only with embedded report assets; remove unused web,
  deployment and cache-cleanup scaffolding, and repair the stop-hook Boolean
  guard with regression tests.

### Fixed

- Accept canonical Windows paths in storage validation so the local app can open
  state and provider stores, while retaining symlink and traversal checks.
