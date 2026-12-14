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

Provider adapters normalize stable session IDs, provider metadata titles,
working directory, last conversation activity and available lifecycle
evidence. Sessions without a metadata title remain explicitly untitled;
transcript excerpts are confined to separate on-demand conversation previews.
Verify storage formats against supported installed versions. Handle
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
- The local app saves a private metadata cache and requires no daemon.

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

## Local Paths app

The CLI inventories local histories and generates portable read-only reports.
The optional app serves Paths, dedicated session details and Trash on loopback.
It embeds one concatenated script request without a frontend build step.
There is no Sessions/triage page, marking, recommendation or removal-review
workflow. Saved decisions and notes are no longer read; their old file is
left untouched. Old mark/preview/review HTTP endpoints reject requests.
Process-state hooks and filesystem watching remain future work.

The random URL fragment token authenticates metadata APIs. Host and
Sec-Fetch-Site checks reject cross-site access; mutations also require the
matching Origin and bounded same-origin JSON. The app has no CORS, remote
binding, arbitrary filesystem-path endpoint or external assets. State and
existing provider stores are exclusively locked against other instances.
Private files/directories use 0600/0700 on Unix; Windows inherits user ACLs.
Links and parent traversal are refused on writable paths. The current OS
user is trusted not to maliciously swap path components during operations.

## Paths, totals and selections

The default page groups sessions by their exact recorded working directory,
including distinct subdirectories and an explicit unknown-directory group.
Rows show provider/counts, logical bytes, last activity, directory state
and sortable Git status. Git status counts each shared worktree once per
path, showing local changes and unpushed commits against locally recorded
upstream refs. Compact badges show changes, lowercase `clean`, and `↑N`
for unpushed commits. `↑?` means no upstream; `—` means unavailable Git
metadata. Hover text and accessible labels retain detailed change counts.
The overview summary always shows total session count and logical storage
across inventory. A path detail summary totals all sessions at that path.
Filtering adds a shown count; unknown sizes are labeled as unknown rather
than counted as known zero. Sizes exclude shared indexes, databases,
subagents and attachments, and are not allocated filesystem bytes.

Path details have sortable session tables with activity, creation, sizes,
message counts and historical branches. The current branch and staged,
modified, untracked and conflict counts appear above the table, once per
worktree, without attributing changes to particular sessions. Clean,
detached and unavailable Git states are explicit. Git state remains a
snapshot until Refresh inventory and never fetches remotes.

Both tables have row and header checkboxes. Select Missing replaces the
overview selection with visible sessions whose directory state is Missing.
Unknown, inaccessible, non-directory and available paths are skipped by the
shortcut but can be selected manually. Select older than 7 days replaces a
path's selection using last activity strictly before the seven-day cutoff;
unknown, invalid, boundary and future activity are skipped. Selection alone
never requests server mutations.

Overview row selection stores the exact provider-filtered session keys,
not a path that later expands into new sessions. Changed filters can reveal
a mixed row/header checkbox. Counts distinguish selected paths, exact
sessions to move and hidden selected items. Select/deselect visible leaves
hidden selections unchanged; Clear selection removes all choices. Sorting,
filtering and visiting details preserve overview selection. Refresh prunes
missing sessions. Individual-path selection resets when leaving that path.

## Session details and deep links

Session titles open `/session?session=PROVIDER:ID`, showing conversation on
the left and metadata on the right. Conversation uses document scrolling,
not a separate scroller; narrow screens stack the columns. User/assistant
previews default to 10 messages and allow 1–100, with the count retained in
`messages`. Reads happen on demand through an authenticated endpoint, never
through inventory or cache content. A loading/error indicator and retry
remain local to the preview. Disconnected views ignore late responses.

The endpoint accepts only a known session key and checks provider-root
containment, regular files, bounded identity headers and file metadata
before/after reads. It selects the copy with newest recorded activity.
Reads are bounded to the final 8 MiB per copy, discarding the initial partial
line; text is capped at 8,000 Unicode characters per message. Warnings label
truncation, malformed records and omitted earlier content. Repeated IDs and
streamed text are consolidated. Tools and reasoning are excluded; images
are placeholders. HTML and Markdown are literal textContent, never executable
markup or remote asset requests. Transcripts are not saved to reports,
inventory caches or logs. Responses use no-store headers.

Paths, session and Trash routes support direct loads, encoded query values,
Back/Forward and new tabs. `/` and old `/sessions` routes redirect to Paths;
old session-specific links redirect to the dedicated page. Return links
preserve path filters and sorting. Tokens stay in URL fragments, outside
request paths and query strings, and are retained in application-generated
links. Private URLs require the current running server port/token, which
can change on restart. Metadata is inserted as text. No URL-supplied path
becomes a mutation target; only known provider/session or trash IDs do.

## Inventory caching and progress

The private state directory stores a disposable metadata-only snapshot.
Schema, app version and exact provider roots/options must match before it
is reused. Corrupt or incompatible caches rebuild. Reloads and restarts use
the snapshot with its original scan time and an explicit refresh hint.
CLI list/report commands continue to scan fresh histories.

Refresh walks provider directories to detect added/deleted files. Per-file
parsed metadata is reused when size/mtime match, before duplicate merging
and fresh index enrichment. Directory/Git checks run anew. This is a
freshness heuristic, not content verification; edits preserving size/mtime
need cache deletion and restart for a fresh parse. Cache-save failures are
visible without discarding successful scans or file operations.

The authenticated scan endpoint streams newline-delimited progress counters
and a final view. Phases report detected sessions, files read/reused and Git
directories checked without transcript content. Controls remain blocked
until completion/error; truncated streams never present partial success.

## Trash and permanent deletion

Move to Trash on a row or details page authorizes one immediate move.
Move selected to Trash authorizes the displayed selected session keys.
There is no mark or removal-review step. Former Keep marks no longer block
removal. Details removal returns to its originating path list; failed moves
stay visible with per-session errors. Selected provider sessions must be
closed first, as the UI states; Sessionary does not detect process state.

The server validates 1–1,000 unique known session keys and a complete
inventory before any moves. Overview moves freshly recheck directories
recorded as Missing; a recreated directory rejects the selection before
moving. Explicitly selected existing paths remain valid. Internal move
preparation captures selected-file metadata. Confirmation probes bounded
identity headers in selected providers to detect added/missing copies,
without parsing unrelated bodies, indexes or Git. It fingerprints selected
contents with SHA-256 and checks metadata after hashing and before moves.
Unknown identities or incomplete stores block the operation. Providers can
race moves if left running, since they do not honor Sessionary locks.

Only discovered top-level conversation files move into their provider's
private `.sessionary-trash`. Shared provider metadata, SQLite databases,
subagent histories, attachments and project folders remain intact. This is
not complete provider-side erasure; provider menus may retain stale entries.
A private recovery manifest records original relative paths, hashes and
metadata before moves. Moves use same-filesystem renames. Restore uses
exclusive hard-link creation followed by unlink, never overwriting a file;
unsupported filesystems report errors and retain trash. Original parent
directories must still exist.

Delete permanently requires a separate confirmation listing selected trash
entries and bytes. It removes only verified numbered conversation files,
recovery manifests and empty entry directories. Unexpected contents retain
recovery data. Batch results report individual failures and successes.
Restore remains available for entries that have not been purged. Files are
unlinked, not securely overwritten, and shared provider data remains intact.

Moves/restores reconcile only affected paths and return an updated view,
without a whole-inventory refresh. Saved snapshots are invalidated before
moves and updated after the batch, so interrupted operations rebuild rather
than reuse a snapshot predating partial file moves. Interrupted entries stay
recoverable through manifests. Trash content occupies space until purged.
The app and offline report follow system light/dark settings, with numeric
columns right-aligned and tabular digits.
