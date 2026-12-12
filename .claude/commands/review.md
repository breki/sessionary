---
description: Mandatory sequential Artisan, Red Team and Fresh Reader review
argument-hint: "[--staged] [base commit]"
---

Review with three separate agents, one at a time: Artisan, Red Team,
then Fresh Reader. All three run for every commit, including documentation,
workflow, generated-file, dependency and release-bookkeeping changes.
This procedure never commits, amends or pushes. `/commit` and `/release`
call it before their commit step; it can also run independently.

## Scope

The base defaults to `HEAD`. With `--staged`, review exactly the index,
including new files. Otherwise review the intended uncommitted changes;
explicitly name new paths when using `git add -N` so they enter the diff.
Never include unrelated local changes or private runtime data.

For already committed work, specify the appropriate base commit. For a
whole-repository audit, export all tracked files at the named commit and
give each reviewer that immutable tree. Clearly distinguish this audit from
the required pre-commit pass; it does not waive future commit reviews.

## Snapshot

Before each stage and round, create a new snapshot under `target/`.
Snapshots include the diff, changed-file list, complete source tree and
base/tree identifiers. Never overwrite an earlier snapshot.

For a staged review, the following captures the exact proposed tree:

```bash
BASE=HEAD
OUT=target/review-1-1
TREE=$(git write-tree)
mkdir -p "$OUT.tree"
git diff --cached "$BASE" -- > "$OUT.diff"
git diff --cached --name-only --diff-filter=d "$BASE" -- > "$OUT.files"
git archive "$TREE" | tar -xf - -C "$OUT.tree"
printf '%s\n' "$TREE" > "$OUT.index-tree"
git rev-parse "$BASE" > "$OUT.base"
git rev-parse HEAD > "$OUT.head"
```

Advance the stage/round numbers for each snapshot. Use a fresh run directory
when names already exist. For an unstaged review, capture the intended
working-tree diff and copy the corresponding full files instead. Preserve
the same base throughout the run. Reviewers read snapshot copies, never the
changing index or live working tree. Deleted files remain visible in the
diff but are omitted from the list of files Fresh Reader must open.

Pass the snapshot diff and source-tree paths to Artisan and Red Team. Pass
the file list and source-tree path to Fresh Reader, who reads whole files.
Surrounding source comes from the same complete snapshot. If a necessary
reference lies outside that tree, identify it explicitly in the report.

## Agents

The canonical briefs are `.claude/agents/artisan.md`,
`.claude/agents/red-team.md` and `.claude/agents/fresh-reader.md`.
Read them and give each reviewer its brief, the snapshot and the scope.
`.claude/commands/code-reviewers.md` describes their lanes and reports.

Claude Code uses the named subagent types. Codex uses separate agents with
those same briefs and read-only instructions. Start Fresh Reader without
conversation history; provide the brief, scope and snapshot paths only.
If the runtime cannot run a required reviewer, report that limitation and
stop before committing. Never claim self-review is a separate agent pass.

Agent files may be cached by a runtime. When changed in this session, pass
the current on-disk brief explicitly and disclose any runtime limitation.

## Run and fix

1. Run the relevant artifacts before spawning reviewers. For code, run
   `cargo xtask validate --check`; browser-check UI changes and run their
   E2E tests. For workflow/docs changes, walk the instructions against the
   current repository and run `cargo xtask canon-check`. Reuse results only
   when they still cover the exact changes under review. With partial
   staging, validate the staged tree in an isolated checkout; unrelated
   working-tree changes must not affect the result. Record each artifact
   as run, could not run, or must not run, with its reason. A required check
   that could not run blocks the commit; do not treat it as a pass.
2. Spawn Artisan alone for craftsmanship, API boundaries and maintainability.
   For prose/workflows, use its Canon and documentation category.
3. Before applying fixes, compare the live index tree and current `HEAD`
   with the stage snapshot's `.index-tree` and `.head` values. If either
   changed unexpectedly, stop and restart the review for the new scope;
   never overwrite another actor's changes. Check every finding against
   the snapshot, fix justified in-scope issues,
   re-stage intended fixes, rerun affected checks and record dispositions.
   Keep fixes uncommitted until this review completes.
   Inspect the staged diff from the stage's recorded tree to the updated
   index and verify that it contains only accepted, recorded fixes. Record
   the resulting accepted tree before taking the next stage's snapshot;
   its index and `HEAD` must still match those accepted values.
4. Re-snapshot and spawn Red Team alone for correctness and security,
   including executable workflows and false instructions in prose. Provide
   prior findings and fixes so it can identify a defective earlier fix.
5. Write a failing test before a behavior fix, then implement and validate
   it. Another Red Team round is earned only by a behavior defect that was
   fixed. Documentation-only findings do not earn another round.
6. Cap Red Team at three rounds. Stop and report if fixes repeat defects
   in the same area, or blockers remain at the cap; do not commit an
   unconverged change. A behavior defect changes program output, accepted
   input, writes/deletes, commands, or public API behavior. Treat an agent
   workflow that can wrongly commit, publish or skip checks as behavior.
7. Re-snapshot and spawn Fresh Reader alone for comprehension. It reads
   changed files whole, without the conversation history or previous
   findings biasing its reading. Relay its correctness concerns back to
   Red Team; it does not decide them itself.
8. Apply justified prose fixes and rerun affected checks. If Fresh Reader
   finds a behavior defect or its fix changes executable instructions,
   return to Red Team within the same three-round cap, then rerun Fresh
   Reader. Otherwise Fresh Reader runs once.

Before the next spawn, write each stage's findings and dispositions to
`target/review-<stage>-<round>.findings`. Include the ID, file/line, finding,
consequence, and fixed/deferred/declined status with a reason. Request a
complete reply if a finding was truncated. Do not silently drop findings.

Blocking findings are defects that make the proposed change unsafe,
incorrect or unusable, and failures of required checks. Resolve them before
committing. Log nonblocking deferred findings in the corresponding
`docs/developer/*-log.md` file with stable dated IDs and a reason. A fix
gets no backlog entry. If a material decision needs the user, stop and wait
for an explicit answer. Do not create a waiver from silence.

## Finish

Report each reviewer's findings, fixes and deferrals, Red Team round count,
validation results and remaining limitations. A missing reviewer, unresolved
blocker, or exhausted convergence cap means the pass did not complete.

For a successful staged pass, first verify that the live index and `HEAD`
still match Fresh Reader's immutable snapshot. Then apply and stage only
its accepted prose fixes. Inspect the staged diff against that snapshot's
tree; every changed line must belong to a recorded accepted fix. Unexpected
changes require a new pass, not an updated reference value.

Only after that comparison may the resulting tree be recorded as the final
reviewed tree, paired with the unchanged `HEAD`. Immediately before committing,
the caller must compare both live values with that reviewed pair and run
`git diff --cached --check`. If either changed, repeat all three stages.
Keep unrelated work out of the index and never commit inside this procedure.
