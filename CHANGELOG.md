# Changelog

## [Unreleased]

### Added

- Sessionary project scaffold based on rustbase, with local-only scope
  and privacy requirements.
- Local Codex and Claude session discovery, Git worktree snapshots, text and
  JSON inventories, and offline searchable, sortable HTML reports with
  keyboard-accessible resume commands.
- Show session storage size, earliest recorded creation date, user and assistant
  message counts, directory availability, and distinct provider badge colors.

### Changed

- Keep the runtime CLI-only with embedded report assets; remove unused web,
  deployment and cache-cleanup scaffolding, and repair the stop-hook Boolean
  guard with regression tests.
