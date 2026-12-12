# Agent guidance

Read and follow CLAUDE.md before making changes.

For commits, follow `.agents/skills/commit/SKILL.md`, which uses the shared
mandatory three-reviewer procedure. This applies to every commit.

When asking the user a question, stop and wait for an explicit answer.
Never assume consent or use a timeout to choose an answer.

Use synthetic session fixtures only. Never commit local user session data,
reports, credentials, machine names, or personal filesystem paths.
