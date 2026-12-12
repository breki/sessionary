---
name: commit
description: Review with Artisan, Red Team and Fresh Reader, then commit
---

Read and follow `../../../.claude/commands/commit.md`, resolving that path
relative to this skill directory. It is the canonical commit procedure.

For Codex, `/commit` and `$commit` invoke this same workflow. Run the three
reviewers as separate agents, sequentially, with their current on-disk briefs
and immutable snapshots as specified in `.claude/commands/review.md`.
Use a fresh context for Fresh Reader. A self-review does not substitute for
any reviewer. Missing reviewer capability or unresolved blockers stop the
commit; report the reason instead of claiming the pass completed.

Use the actual agent/model in commit metadata. Follow the shared
`.claude/commands/retrospect.md` after the commit, including its canonical
workflow-only skip rule.
